//! Whether storage can write: a full disk or quota (`ENOSPC`; in the browser a write that
//! fails with `QuotaExceededError`), a read-only folder.
//!
//! Nothing is dropped when a write fails: the region stores keep the records ([`crate::service`])
//! and the [`FileWriter`](crate::writer::FileWriter) keeps the small files, both serve them to
//! reads and retry them with a growing delay ([`Backoff`]). Each of them (a source) reports how
//! many writes it keeps to the one [`StorageHealth`] of the server, which turns the reports
//! into one clear log line and one [`StorageEvent`] per change of state: [`StorageEvent::Full`]
//! when the first write is kept, [`StorageEvent::Recovered`] once every kept write is done.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};

use hybrid_base::hash::FxHashMap;
use hybrid_platform::time::{Duration, Instant};

/// A change of the storage state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StorageEvent {
    /// Writes fail: `unwritten` records and files are kept in memory and retried. `message`
    /// is the error of the first failed write.
    Full {
        /// Records and files kept so far.
        unwritten: usize,
        /// The error of the write, e.g. "No space left on device".
        message: String,
    },
    /// Every kept write is done again.
    Recovered,
}

/// What is told of every change of state; runs on a storage thread, so it must be quick and
/// must not call back into storage.
pub type StorageHook = Box<dyn Fn(&StorageEvent) + Send + Sync>;

/// What one source keeps.
struct Trouble {
    unwritten: usize,
    since: Instant,
    kind: io::ErrorKind,
    message: String,
}

impl Trouble {
    /// One line for the owner, e.g. `small files: 2 unsaved for 5 min (No space left)`.
    fn line(&self, source: &str, now: Instant) -> String {
        let since = now.saturating_duration_since(self.since).as_secs();
        let since = match since {
            0..60 => format!("{since} s"),
            60..7200 => format!("{} min", since / 60),
            _ => format!("{} h", since / 3600),
        };
        format!(
            "{source}: {} unsaved for {since} ({})",
            self.unwritten, self.message
        )
    }

    /// What the owner can do about it.
    fn advice(&self) -> &'static str {
        match self.kind {
            io::ErrorKind::StorageFull
            | io::ErrorKind::QuotaExceeded
            | io::ErrorKind::FileTooLarge => "Free disk space or raise the quota.",
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
                "Give the server the right to write there and check that the disk is not mounted \
                 read-only."
            }
            io::ErrorKind::InvalidData
            | io::ErrorKind::InvalidInput
            | io::ErrorKind::UnexpectedEof => {
                "Repair the named file or restore it from a backup, and report the error above if \
                 the file is fine."
            }
            _ => "Check the named file and the disk.",
        }
    }
}

/// How long trouble lasts before the owner is reminded, then every hour.
const REMINDERS: [Duration; 5] = [
    Duration::from_mins(1),
    Duration::from_mins(5),
    Duration::from_mins(15),
    Duration::from_mins(30),
    Duration::from_mins(60),
];

#[derive(Default)]
struct State {
    /// What each source keeps.
    sources: FxHashMap<String, Trouble>,
    /// The sources told since everything was written last.
    told: std::collections::HashSet<String>,
    /// [`StorageEvent::Full`] was told and [`StorageEvent::Recovered`] not yet.
    full: bool,
    /// Since when, and the reminders told so far.
    since: Option<Instant>,
    reminders: u32,
}

impl State {
    fn total(&self) -> usize {
        self.sources.values().map(|t| t.unwritten).sum()
    }

    /// Whether a retry can still write something: what is damaged stays so.
    fn worth_waiting(&self) -> bool {
        self.sources
            .values()
            .any(|t| t.kind != io::ErrorKind::InvalidData)
    }

    /// Every source on a line of its own, the longest in trouble first.
    fn lines(&self) -> String {
        let now = hybrid_platform::time::now();
        let mut sources: Vec<_> = self.sources.iter().collect();
        sources.sort_by(|a, b| (a.1.since, a.0).cmp(&(b.1.since, b.0)));
        let mut advice: Vec<&str> = Vec::new();
        let mut lines = String::new();
        for (source, trouble) in sources {
            lines.push_str("\n  - ");
            lines.push_str(&trouble.line(source, now));
            if !advice.contains(&trouble.advice()) {
                advice.push(trouble.advice());
            }
        }
        for advice in advice {
            lines.push_str("\n  ");
            lines.push_str(advice);
        }
        lines
    }
}

#[derive(Default)]
struct Inner {
    state: Mutex<State>,
    changed: Condvar,
    hook: OnceLock<StorageHook>,
    stopping: AtomicBool,
}

/// The write state of the server's storage, shared by every source. Cheap to clone.
#[derive(Clone, Default)]
pub struct StorageHealth {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for StorageHealth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StorageHealth")
            .field("unwritten", &self.unwritten())
            .finish_non_exhaustive()
    }
}

impl StorageHealth {
    fn state(&self) -> MutexGuard<'_, State> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Sets what is told of every change of state (the first call counts).
    pub fn set_hook(&self, hook: StorageHook) {
        let _ = self.inner.hook.set(hook);
    }

    /// `source` now keeps `unwritten` writes; `error` is the one that made it keep them.
    pub fn report(&self, source: &str, unwritten: usize, error: Option<&io::Error>) {
        let mut state = self.state();
        if unwritten == 0 {
            if state.sources.remove(source).is_none() && !state.full {
                return;
            }
        } else {
            let (kind, message) = error.map_or_else(
                || (io::ErrorKind::Other, "a write failed".to_owned()),
                |e| (e.kind(), e.to_string()),
            );
            let now = hybrid_platform::time::now();
            if let Some(trouble) = state.sources.get_mut(source) {
                trouble.unwritten = unwritten;
                if error.is_some() {
                    (trouble.kind, trouble.message) = (kind, message);
                }
            } else {
                let trouble = Trouble {
                    unwritten,
                    since: now,
                    kind,
                    message,
                };
                state.since.get_or_insert(now);
                // Once until everything is written again; the reminders name every source.
                if state.full && state.told.insert(source.to_owned()) {
                    log::error!("Not saved either: {}", trouble.line(source, now));
                }
                state.sources.insert(source.to_owned(), trouble);
            }
        }
        let total = state.total();
        let event = if total > 0 && !state.full {
            state.full = true;
            state.told.insert(source.to_owned());
            let message = error.map_or_else(|| "a write failed".to_owned(), ToString::to_string);
            log::error!(
                "Storage cannot write ({message}). Everything else is saved. This stays in \
                 memory, is still served and is retried until it is written; stopping the server \
                 before that loses it:{}",
                state.lines()
            );
            Some(StorageEvent::Full {
                unwritten: total,
                message,
            })
        } else if total == 0 && state.full {
            state.full = false;
            state.told.clear();
            state.since = None;
            state.reminders = 0;
            log::info!("Storage writes again: every kept record is saved");
            Some(StorageEvent::Recovered)
        } else {
            None
        };
        // Told under the lock, so the hook sees the changes in their order.
        if let (Some(event), Some(hook)) = (event, self.inner.hook.get()) {
            hook(&event);
        }
        drop(state);
        self.inner.changed.notify_all();
    }

    /// Reminds the owner of what is still unsaved, at growing intervals. The server calls this
    /// about once a second.
    pub fn remind(&self) {
        let mut state = self.state();
        let Some(since) = state.since else {
            return;
        };
        let lasted = hybrid_platform::time::now().saturating_duration_since(since);
        let told = usize::try_from(state.reminders).unwrap_or(usize::MAX);
        let due = REMINDERS.get(told).copied().unwrap_or_else(|| {
            let hours = state.reminders + 2 - u32::try_from(REMINDERS.len()).unwrap_or_default();
            Duration::from_hours(1) * hours
        });
        if lasted < due || state.total() == 0 {
            return;
        }
        state.reminders += 1;
        log::error!(
            "STILL NOT SAVED after {} min, and lost if the server stops or crashes now:{}",
            lasted.as_secs() / 60,
            state.lines()
        );
    }

    /// What is unsaved, one source per line with what the owner can do; empty if all is saved.
    pub fn unsaved(&self) -> String {
        let state = self.state();
        if state.sources.is_empty() {
            String::new()
        } else {
            state.lines()
        }
    }

    /// Whether a retry may still write something of what is unsaved: what is damaged stays so.
    pub fn worth_waiting(&self) -> bool {
        self.state().worth_waiting()
    }

    /// The server stops: retries come every second from now on.
    pub fn stop(&self) {
        self.inner.stopping.store(true, Ordering::Relaxed);
    }

    /// Writes kept by all sources.
    pub fn unwritten(&self) -> usize {
        self.state().total()
    }

    /// Whether the server stops: retries come quickly now ([`Backoff`]).
    pub fn stopping(&self) -> bool {
        self.inner.stopping.load(Ordering::Relaxed)
    }

    /// The server stops: waits up to `limit` until every kept write is done (the sources
    /// retry every second meanwhile). Returns the writes still kept, which are lost when
    /// the process ends; the files on disk keep their last written version.
    pub fn wait_written(&self, limit: Duration) -> usize {
        self.stop();
        let deadline = hybrid_platform::time::now() + limit;
        let mut state = self.state();
        if state.worth_waiting() && limit > Duration::from_secs(1) {
            log::warn!(
                "Waiting up to {} s for storage to take {} unsaved records",
                limit.as_secs(),
                state.total()
            );
        }
        while state.worth_waiting() {
            let left = deadline.saturating_duration_since(hybrid_platform::time::now());
            if left.is_zero() {
                break;
            }
            state = self
                .inner
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        state.total()
    }
}

/// The delay between retries of kept writes: 1 s, doubled after each failed retry up to
/// 15 s; 1 s while the server stops.
#[derive(Debug)]
pub(crate) struct Backoff {
    delay: Duration,
}

impl Default for Backoff {
    fn default() -> Self {
        Backoff { delay: FIRST }
    }
}

const FIRST: Duration = Duration::from_secs(1);
const MAX: Duration = Duration::from_secs(15);

impl Backoff {
    /// When the next retry is due.
    pub(crate) fn next(&mut self, health: &StorageHealth) -> Instant {
        let delay = if health.stopping() { FIRST } else { self.delay };
        self.delay = (self.delay * 2).min(MAX);
        hybrid_platform::time::now() + delay
    }

    /// A retry worked: the next failure starts at 1 s again.
    pub(crate) fn reset(&mut self) {
        self.delay = FIRST;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_is_named_with_its_reason() {
        let health = StorageHealth::default();
        assert_eq!(health.unsaved(), "");
        health.report("a", 1, Some(&io::Error::from(io::ErrorKind::StorageFull)));
        health.report("b", 2, Some(&io::Error::other("broken")));
        health.report("b", 3, None);
        let text = health.unsaved();
        assert!(text.contains("a: 1 unsaved"), "{text}");
        assert!(text.contains("b: 3 unsaved"), "{text}");
        assert!(text.contains("broken"), "{text}");
        assert!(text.contains("Free disk space"), "{text}");
        health.report("a", 0, None);
        assert!(!health.unsaved().contains("a: "));
    }

    #[test]
    fn events_only_on_changes_of_state() {
        let health = StorageHealth::default();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        health.set_hook(Box::new(move |e| log.lock().unwrap().push(e.clone())));
        let full = io::Error::from(io::ErrorKind::StorageFull);
        health.report("a", 0, None);
        health.report("a", 3, Some(&full));
        health.report("b", 2, Some(&full));
        health.report("a", 0, None);
        assert_eq!(health.unwritten(), 2);
        health.report("b", 0, None);
        health.report("b", 0, None);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2, "{seen:?}");
        assert!(matches!(seen[0], StorageEvent::Full { unwritten: 3, .. }));
        assert_eq!(seen[1], StorageEvent::Recovered);
        assert_eq!(health.wait_written(Duration::ZERO), 0);
    }
}
