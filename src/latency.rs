//! Last successful or failed application-level check for each subscription node.
//! A probe owns a temporary proxy-only core and its own HTTP connection pool.
//! It never reconfigures the active session, starts TUN or writes credentials.
use crate::{
    config, runtime,
    state::{ConnectionMode, ConnectionPrefs, Engine, Server, Subscription},
    tr,
};
use rust_glass::animation::{Spring, Tuning};
use rust_glass::context::{Context, Id};
use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::io::Write;
use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub type Key = (u64, u64);
pub const ENDPOINT: &str = "https://www.gstatic.com/generate_204";
const LIMIT: usize = 2;
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reading {
    Pending,
    Ms(u32),
    Timeout,
    Core,
    Config,
    Response,
    Failed,
}
impl Reading {
    pub fn label(self) -> String {
        match self {
            Self::Pending => tr("Замер…", "Testing…").into(),
            Self::Ms(n) => format!(
                "{} {}",
                if n == 0 { "<1".into() } else { n.to_string() },
                tr("мс", "ms")
            ),
            Self::Timeout => tr("Тайм-аут", "Timeout").into(),
            Self::Core => tr("Движок", "Engine").into(),
            Self::Config => tr("Конфиг", "Config").into(),
            Self::Response => tr("Не 204", "Not 204").into(),
            Self::Failed => tr("Ошибка", "Failed").into(),
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Self::Config => tr(
                "Проверьте параметры и совместимость сервера с движком",
                "Check the configuration and engine compatibility",
            ),
            Self::Core => tr(
                "Не удалось запустить временный прокси. Проверьте движок.",
                "Temporary proxy did not start. Check the engine.",
            ),
            Self::Response => tr(
                "Проверочный адрес не вернул ожидаемый ответ 204",
                "The check endpoint did not return 204",
            ),
            Self::Failed | Self::Timeout => tr(
                "Нет ответа через прокси. Нажмите для повтора.",
                "No response through the proxy. Click to retry.",
            ),
            _ => tr(
                "GET через прокси · Keep-Alive · www.gstatic.com/generate_204",
                "GET via proxy · Keep-Alive · www.gstatic.com/generate_204",
            ),
        }
    }
}

/// Animated presentation state of one latency label.
#[derive(Clone, Debug)]
pub struct PingText {
    /// Text to draw for this frame.
    pub text: String,
    /// Opacity factor while the label enters.
    pub alpha: f32,
    /// Scale around the text centre, giving the result a soft pop.
    pub scale: f32,
    /// Vertical offset in points while the label rises into place.
    pub dy: f32,
    /// 0..1 pulse used to brighten pending dots and the icon.
    pub pulse: f32,
}

#[derive(Clone, Copy)]
struct LabelState {
    reading: Option<Reading>,
    spring: Spring,
    from_ms: f32,
    shown_ms: f32,
    moving: bool,
}

impl Default for LabelState {
    fn default() -> Self {
        Self {
            reading: None,
            spring: Spring::new(1.0),
            from_ms: 0.0,
            shown_ms: 0.0,
            moving: false,
        }
    }
}

fn format_ms(value: u32) -> String {
    format!(
        "{} {}",
        if value == 0 {
            "<1".to_string()
        } else {
            value.to_string()
        },
        tr("мс", "ms")
    )
}

/// Advances the spring animation for a latency label and returns what to
/// draw this frame. Every reading change restarts a spring: milliseconds
/// count up from the previous value, errors pop in, and pending tests draw
/// animated dots.
pub fn label(
    ctx: &mut Context,
    key: impl Hash,
    reading: Option<Reading>,
    tuning: Tuning,
) -> PingText {
    let id = Id::new(("ping-label", key));
    let mut state: LabelState = ctx.try_get(id).unwrap_or_default();
    if state.reading != reading {
        let previous = match state.reading {
            Some(Reading::Ms(_)) => state.shown_ms,
            _ => 0.0,
        };
        // Keep a landing label from jumping back to zero when it is replaced
        // by a fresh result; a retest morphs from the old number.
        state.from_ms = if reading.is_some() { previous } else { 0.0 };
        state.reading = reading;
        state.spring = Spring::new(0.0);
        state.moving = true;
    }
    let time = ctx.time as f32;
    let out = match reading {
        Some(Reading::Ms(target)) => {
            if state.moving {
                state.moving = state.spring.step(1.0, tuning, ctx.dt);
                if state.moving {
                    ctx.request_repaint();
                }
            }
            let k = state.spring.value;
            let progress = k.clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - progress).powi(3);
            let shown = state.from_ms + (target as f32 - state.from_ms).max(0.0) * eased;
            state.shown_ms = shown;
            let value = shown.round().clamp(0.0, target as f32) as u32;
            PingText {
                text: format_ms(value),
                alpha: (k * 2.2).clamp(0.0, 1.0),
                scale: 0.86 + 0.14 * k.clamp(0.0, 1.35),
                dy: (1.0 - k) * 3.5,
                pulse: 0.0,
            }
        }
        Some(Reading::Pending) => {
            let dots = 1 + ((time * 2.7) as usize % 3);
            let pulse = 0.5 + 0.5 * (time * 5.2).sin();
            ctx.request_repaint_after(Duration::from_millis(32));
            PingText {
                text: format!("{}{}", tr("Замер", "Testing"), ".".repeat(dots)),
                alpha: 0.72 + 0.18 * pulse,
                scale: 1.0 + 0.015 * pulse,
                dy: 0.0,
                pulse,
            }
        }
        other => {
            if state.moving {
                state.moving = state.spring.step(1.0, tuning, ctx.dt);
                if state.moving {
                    ctx.request_repaint();
                }
            }
            let k = state.spring.value;
            PingText {
                text: other
                    .map(Reading::label)
                    .unwrap_or_else(|| tr("Пинг", "Ping").into()),
                alpha: if other.is_some() {
                    (k * 2.2).clamp(0.0, 1.0)
                } else {
                    1.0
                },
                scale: if other.is_some() {
                    0.88 + 0.12 * k.clamp(0.0, 1.3)
                } else {
                    1.0
                },
                dy: if other.is_some() {
                    (1.0 - k) * 3.0
                } else {
                    0.0
                },
                pulse: 0.0,
            }
        }
    };
    ctx.set(id, state);
    out
}

struct Job {
    key: Key,
    list: Arc<Vec<Server>>,
    index: usize,
}
#[derive(Default)]
struct Process {
    cancelled: bool,
    child: Option<Child>,
}
impl Process {
    fn stop(&mut self) {
        self.cancelled = true;
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
        }
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        self.stop();
        if let Some(mut child) = self.child.take() {
            let _ = child.wait();
        }
    }
}
struct Task {
    key: Key,
    cancelled: bool,
    child: Arc<Mutex<Process>>,
    worker: Option<JoinHandle<()>>,
    answer: mpsc::Receiver<Reading>,
}

impl Drop for Task {
    fn drop(&mut self) {
        // Only joined on shutdown or after the result was delivered.
        self.child.lock().unwrap().stop();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Default)]
pub struct Timings {
    samples: HashMap<Key, Reading>,
    queue: VecDeque<Job>,
    running: Vec<Task>,
    engine: Option<Engine>,
    total: usize,
    #[cfg(test)]
    pub endpoint: Option<String>,
}

impl Timings {
    pub fn engine(&self) -> Option<Engine> {
        self.engine
    }
    pub fn get(&self, key: Key) -> Option<Reading> {
        self.samples.get(&key).copied()
    }
    pub fn progress(&self) -> Option<(usize, usize)> {
        let pending = self.queue.len() + self.running.iter().filter(|t| !t.cancelled).count();
        (pending > 0).then(|| (self.total.saturating_sub(pending), self.total))
    }
    fn cancel(&mut self, sub: Option<u64>) {
        let matches = |key: Key| sub.is_none_or(|id| key.0 == id);
        self.queue.retain(|job| !matches(job.key));
        for task in &mut self.running {
            if matches(task.key) {
                task.cancelled = true;
            }
        }
        self.samples
            .retain(|&key, r| !matches(key) || *r != Reading::Pending);
    }
    pub fn forget(&mut self, sub: Option<u64>) {
        self.cancel(sub);
        self.samples
            .retain(|key, _| sub.is_some_and(|id| key.0 != id));
    }
    pub fn stop(&mut self) {
        self.cancel(None);
    }
    pub fn enqueue(&mut self, sub: &Subscription, index: usize) {
        let key = (sub.id, sub.servers[index].id);
        if self.get(key) == Some(Reading::Pending) {
            return;
        }
        if self.progress().is_none() {
            self.total = 0;
        }
        self.samples.insert(key, Reading::Pending);
        self.queue.push_back(Job {
            key,
            list: sub.servers.clone(),
            index,
        });
        self.total += 1;
    }
    pub fn poll(&mut self, ctx: &mut Context, engine: Engine) {
        if self.engine.replace(engine).is_some_and(|e| e != engine) {
            self.forget(None);
        }
        self.running.retain_mut(|task| {
            if task.cancelled
                && let Ok(mut slot) = task.child.try_lock()
            {
                slot.stop();
            }
            let reading = match task.answer.try_recv() {
                Ok(value) => value,
                Err(mpsc::TryRecvError::Disconnected) => Reading::Failed,
                Err(mpsc::TryRecvError::Empty) => return true,
            };
            if !task.cancelled {
                self.samples.insert(task.key, reading);
            }
            false
        });
        while self.running.len() < LIMIT {
            let Some(job) = self.queue.pop_front() else {
                break;
            };
            let key = job.key;
            let (tx, answer) = mpsc::sync_channel(1);
            let child = Arc::new(Mutex::new(Process::default()));
            let slot = child.clone();
            let wake = ctx.waker();
            #[cfg(test)]
            let endpoint = self.endpoint.clone().unwrap_or_else(|| ENDPOINT.into());
            #[cfg(not(test))]
            let endpoint = ENDPOINT.to_owned();
            let worker = thread::Builder::new()
                .name("mecta-get".into())
                .spawn(move || {
                    let result =
                        probe(engine, &job.list[job.index], &slot, &endpoint).unwrap_or_else(|r| r);
                    let mut stopped = slot.lock().unwrap().child.take();
                    if let Some(child) = stopped.as_mut() {
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                    let _ = tx.send(result);
                    if let Some(w) = wake {
                        w.wake();
                    }
                });
            match worker {
                Ok(worker) => self.running.push(Task {
                    key,
                    cancelled: false,
                    child,
                    worker: Some(worker),
                    answer,
                }),
                Err(_) => {
                    self.samples.insert(key, Reading::Core);
                }
            }
        }
        if !self.running.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(if ctx.waker().is_none() {
                40
            } else {
                500
            }));
        }
    }
}

fn probe(
    engine: Engine,
    server: &Server,
    slot: &Mutex<Process>,
    endpoint: &str,
) -> Result<Reading, Reading> {
    let bin = runtime::find_engine(engine).map_err(|_| Reading::Core)?;
    let reservation = TcpListener::bind(("127.0.0.1", 0)).map_err(|_| Reading::Core)?;
    let port = reservation.local_addr().map_err(|_| Reading::Core)?.port();
    let prefs = ConnectionPrefs {
        engine,
        mode: ConnectionMode::Proxy,
        port: port - u16::from(engine == Engine::Xray),
        ..Default::default()
    };
    let mut config = config::generate_config(server, &prefs).map_err(|_| Reading::Config)?;
    // Keep only the HTTP listener. Do not bind a neighbouring SOCKS port.
    if engine == Engine::Xray {
        config["inbounds"]
            .as_array_mut()
            .unwrap()
            .retain(|v| v["protocol"] == "http");
    } else {
        config["inbounds"][0]["type"] = "http".into();
    }
    let bytes = serde_json::to_vec(&config).map_err(|_| Reading::Config)?;
    let input = if engine == Engine::Xray {
        "stdin:"
    } else {
        "stdin"
    };
    drop(reservation);
    let mut child = Command::new(bin)
        .args(["run", "-c", input])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Reading::Core)?;
    let mut stdin = child.stdin.take().unwrap();
    {
        let mut state = slot.lock().unwrap();
        state.child = Some(child);
        if state.cancelled {
            return Err(Reading::Failed);
        }
    }
    stdin.write_all(&bytes).map_err(|_| Reading::Core)?;
    drop(stdin);
    let proxy = ureq::Proxy::new(&format!("http://127.0.0.1:{port}")).map_err(|_| Reading::Core)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(Some(proxy))
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(TIMEOUT))
        .timeout_connect(Some(Duration::from_secs(2)))
        .build()
        .into();
    let get = || {
        agent
            .get(endpoint)
            .header("Connection", "keep-alive")
            .header("Cache-Control", "no-cache")
            .call()
    };
    // Retry only while the local engine is starting. Never fall back to a
    // direct request if either the engine or the proxy fails.
    let startup = Instant::now();
    loop {
        if slot
            .lock()
            .unwrap()
            .child
            .as_mut()
            .unwrap()
            .try_wait()
            .map_err(|_| Reading::Core)?
            .is_some()
        {
            return Err(Reading::Core);
        }
        match get() {
            Err(ureq::Error::Io(e)) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                if startup.elapsed() >= Duration::from_secs(2) {
                    return Err(Reading::Core);
                }
                thread::sleep(Duration::from_millis(25));
            }
            result => {
                accept(result)?;
                break;
            }
        }
    }
    if slot.lock().unwrap().cancelled {
        return Err(Reading::Failed);
    }
    let start = Instant::now();
    accept(get())?;
    Ok(Reading::Ms(start.elapsed().as_millis() as u32))
}

fn accept(result: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<(), Reading> {
    let mut response = result.map_err(|e| {
        if matches!(e, ureq::Error::Timeout(_)) {
            Reading::Timeout
        } else {
            Reading::Failed
        }
    })?;
    if response.status().as_u16() != 204 {
        return Err(Reading::Response);
    }
    response
        .body_mut()
        .with_config()
        .limit(1024)
        .read_to_vec()
        .map_err(|_| Reading::Failed)?;
    Ok(())
}
