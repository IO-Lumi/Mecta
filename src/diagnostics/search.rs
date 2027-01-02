//! Session-only search acceleration. The UI never waits for a job, even when
//! switching profiles. No query, password or configuration is sent to disk.
use crate::{
    state::{Server, Subscription},
    widgets::server_name_without_country,
};
use std::sync::{Arc, Weak, mpsc};

type Source = Arc<Vec<Server>>;
const MIN_SERVERS: usize = 256;

struct Entry {
    name: String,
    // Most hosts are already lowercase. Borrow those from the live list.
    folded_host: Option<String>,
}

pub(crate) struct Group {
    source: Weak<Vec<Server>>,
    entries: Vec<Entry>,
    pub alphabetical: Vec<usize>,
}

impl Group {
    fn build(source: &Source) -> Self {
        let entries = source
            .iter()
            .map(|server| Entry {
                name: server.name.to_lowercase(),
                folded_host: server
                    .host
                    .chars()
                    .any(char::is_uppercase)
                    .then(|| server.host.to_lowercase()),
            })
            .collect();
        let mut alphabetical: Vec<_> = (0..source.len()).collect();
        alphabetical
            .sort_by_cached_key(|&j| server_name_without_country(&source[j].name).to_lowercase());
        Self {
            source: Arc::downgrade(source),
            entries,
            alphabetical,
        }
    }

    pub fn matches(&self, j: usize, server: &Server, needle: &str) -> bool {
        let entry = &self.entries[j];
        needle.is_empty()
            || entry.name.contains(needle)
            || entry
                .folded_host
                .as_deref()
                .unwrap_or(&server.host)
                .contains(needle)
            || server
                .kind
                .label()
                .as_bytes()
                .windows(needle.len())
                .any(|part| part.eq_ignore_ascii_case(needle.as_bytes()))
    }
}

#[derive(Default)]
pub(crate) struct Index {
    groups: Vec<Group>,
    pending: Option<mpsc::Receiver<Vec<Group>>>,
    failed: bool,
}

impl Index {
    pub fn group(&self, i: usize, source: &Source) -> Option<&Group> {
        // Weak prevents an old allocation address being reused, including
        // after Arc::make_mut. A stale result can never select another server.
        self.groups
            .get(i)
            .filter(|g| std::ptr::eq(g.source.as_ptr(), Arc::as_ptr(source)))
    }

    pub fn sync(&mut self, subs: &[Subscription]) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(groups) => self.groups = groups,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => self.failed = true,
            }
            self.pending = None;
        }
        if self.failed
            || (self.groups.len() == subs.len()
                && subs
                    .iter()
                    .enumerate()
                    .all(|(i, s)| self.group(i, &s.servers).is_some()))
        {
            return;
        }
        self.groups.clear();
        if subs.iter().map(|s| s.servers.len()).sum::<usize>() < MIN_SERVERS {
            return;
        }
        let sources: Vec<_> = subs.iter().map(|s| Arc::downgrade(&s.servers)).collect();
        let (tx, rx) = mpsc::channel();
        let job = std::thread::Builder::new()
            .name("mecta-search".into())
            .spawn(move || {
                let groups: Option<Vec<_>> = sources
                    .iter()
                    .map(|s| s.upgrade().map(|v| Group::build(&v)))
                    .collect();
                // The next input or frame picks this up. No redraw just to publish a cache.
                let _ = tx.send(groups.unwrap_or_default());
            });
        if job.is_ok() {
            self.pending = Some(rx);
        } else {
            self.failed = true;
        }
    }

    pub fn failed(&self) -> bool {
        self.failed
    }
}
