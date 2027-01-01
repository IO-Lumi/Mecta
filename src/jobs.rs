//! Blocking work has bounded admission. Workers only send data and a window wake.
use crate::{
    background,
    state::{self, Persisted, Server},
    subscription,
};
use rust_glass::{Context, Waker};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::thread::{self, JoinHandle};

fn wake(waker: &Option<Waker>) {
    if let Some(w) = waker {
        w.wake()
    }
}

/// One outstanding job per lane. Dropping its token invalidates even a result
/// for an identical URL after switching away from and back to a profile.
pub struct Request {
    pub token: Arc<()>,
    pub queued: bool,
}
impl Default for Request {
    fn default() -> Self {
        Self {
            token: Arc::new(()),
            queued: true,
        }
    }
}
struct Fetch {
    id: u64,
    token: Weak<()>,
    url: String,
    wake: Option<Waker>,
}
pub struct Fetched {
    pub id: u64,
    pub token: Weak<()>,
    pub result: Result<Vec<Server>, String>,
}
pub struct Downloads {
    send: mpsc::SyncSender<Fetch>,
    pub results: mpsc::Receiver<Fetched>,
}
impl Downloads {
    pub fn new() -> Self {
        let n = thread::available_parallelism().map_or(2, |v| v.get().clamp(1, 3));
        let (send, input) = mpsc::sync_channel::<Fetch>(n);
        let input = Arc::new(Mutex::new(input));
        let (output, results) = mpsc::sync_channel(n);
        for _ in 0..n {
            let input = input.clone();
            let output = output.clone();
            thread::spawn(move || {
                loop {
                    // Release the receiver lock before doing network I/O.
                    let next = input.lock().unwrap().recv();
                    let Ok(job) = next else { break };
                    if job.token.strong_count() > 0 {
                        let result = subscription::load_servers(&job.url);
                        if job.token.strong_count() > 0
                            && output
                                .send(Fetched {
                                    id: job.id,
                                    token: job.token,
                                    result,
                                })
                                .is_err()
                        {
                            break;
                        }
                    }
                    wake(&job.wake);
                }
            });
        }
        Self { send, results }
    }

    pub fn submit(&self, ctx: &Context, sub: &state::Subscription, req: &mut Request) -> bool {
        let job = Fetch {
            id: sub.id,
            token: Arc::downgrade(&req.token),
            url: sub.url.clone(),
            wake: ctx.waker(),
        };
        match self.send.try_send(job) {
            Ok(()) => {
                req.queued = false;
                true
            }
            Err(mpsc::TrySendError::Full(_)) => false,
            Err(mpsc::TrySendError::Disconnected(_)) => false,
        }
    }
}

/// A burst of slider changes should only leave one pending disk write. The
/// worker never holds the slot while serializing, fsyncing or notifying UI.
type Save = (PathBuf, Persisted, Option<Waker>);
enum WriteSignal {
    Pending,
    #[cfg(test)]
    Barrier(mpsc::SyncSender<()>),
}
pub struct Writer {
    slot: Arc<Mutex<Option<Save>>>,
    signal: Option<mpsc::SyncSender<WriteSignal>>,
    worker: Option<JoinHandle<()>>,
    pub error: Arc<Mutex<Option<std::io::ErrorKind>>>,
}
impl Writer {
    pub fn new() -> Self {
        let (signal, rx) = mpsc::sync_channel(1);
        let slot = Arc::new(Mutex::new(None::<Save>));
        let error = Arc::new(Mutex::new(None));
        let pending = slot.clone();
        let status = error.clone();
        let worker = thread::spawn(move || {
            while let Ok(signal) = rx.recv() {
                match signal {
                    #[cfg(test)]
                    WriteSignal::Barrier(ack) => {
                        let _ = ack.send(());
                        continue;
                    }
                    WriteSignal::Pending => {}
                }
                let item = pending.lock().unwrap().take();
                if let Some((dir, mut snapshot, waker)) = item {
                    snapshot.sync_active_profile();
                    snapshot.normalize_prefs();
                    let failure = state::save_to_dir(&dir, &snapshot).err().map(|e| e.kind());
                    if let Some(kind) = failure {
                        eprintln!("mecta: config write failed ({kind:?})");
                    }
                    let mut previous = status.lock().unwrap();
                    if *previous != failure {
                        *previous = failure;
                        drop(previous);
                        wake(&waker);
                    }
                }
            }
        });
        Self {
            slot,
            signal: Some(signal),
            worker: Some(worker),
            error,
        }
    }
    /// Headless frames may complete before the OS even schedules the writer.
    /// Synchronize disk assertions only, never input or rendering.
    #[cfg(test)]
    pub fn wait_for_writes(&self) {
        let (ack, rx) = mpsc::sync_channel(1);
        self.signal
            .as_ref()
            .unwrap()
            .send(WriteSignal::Barrier(ack))
            .unwrap();
        rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
    }
    pub fn save(&self, state: &Persisted, waker: Option<Waker>) {
        self.submit(state::config_dir(), state, waker);
    }
    pub(super) fn submit(&self, dir: PathBuf, state: &Persisted, waker: Option<Waker>) {
        let item = (dir, state.clone(), waker);
        let replaced = self.slot.lock().unwrap().replace(item);
        drop(replaced);
        if let Err(mpsc::TrySendError::Disconnected(_)) =
            self.signal.as_ref().unwrap().try_send(WriteSignal::Pending)
        {
            *self.error.lock().unwrap() = Some(std::io::ErrorKind::BrokenPipe);
        }
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        self.signal.take();
        if self.worker.take().unwrap().join().is_err() {
            eprintln!("mecta: configuration worker stopped unexpectedly");
        }
    }
}

pub enum PhotoSource {
    File(PathBuf),
    Picker(Option<PathBuf>),
}
pub struct PhotoJob {
    pub source: PhotoSource,
    pub adopt: bool,
    pub generation: u64,
    pub wake: Option<Waker>,
}
pub struct PhotoResult {
    pub generation: u64,
    pub adopt: bool,
    pub result: Option<(PathBuf, Result<background::PreparedPhoto, String>)>,
}
#[derive(Default)]
pub struct Photos {
    pending: Option<PhotoJob>,
    current: Option<mpsc::Receiver<PhotoResult>>,
    generation: u64,
}
impl Photos {
    pub fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.pending = None;
    }
    pub fn busy(&self) -> bool {
        self.current.is_some() || self.pending.is_some()
    }
    pub fn request(&mut self, ctx: &Context, source: PhotoSource, adopt: bool) {
        self.cancel();
        self.pending = Some(PhotoJob {
            source,
            adopt,
            generation: self.generation,
            wake: ctx.waker(),
        });
        self.dispatch();
    }
    fn dispatch(&mut self) {
        if self.current.is_some() {
            return;
        }
        let Some(job) = self.pending.take() else {
            return;
        };
        let (tx, rx) = mpsc::sync_channel(1);
        self.current = Some(rx);
        thread::spawn(move || {
            let path = match job.source {
                PhotoSource::File(path) => Some(path),
                PhotoSource::Picker(dir) => {
                    let mut dialog = rfd::FileDialog::new()
                        .set_title(crate::tr("Выбрать фон", "Choose background"))
                        .add_filter(
                            crate::tr("Изображения", "Images"),
                            &background::PHOTO_EXTENSIONS,
                        );
                    if let Some(dir) = dir {
                        dialog = dialog.set_directory(dir);
                    }
                    dialog.pick_file()
                }
            };
            let result = path.map(|path| {
                let photo = background::prepare_photo(&path);
                (path, photo)
            });
            let _ = tx.send(PhotoResult {
                generation: job.generation,
                adopt: job.adopt,
                result,
            });
            wake(&job.wake);
        });
    }
    pub fn poll(&mut self) -> Option<PhotoResult> {
        let done = match self.current.as_ref()?.try_recv() {
            Ok(done) => Some(done),
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => None,
        };
        self.current = None;
        self.dispatch();
        done.filter(|d| d.generation == self.generation)
    }
}
