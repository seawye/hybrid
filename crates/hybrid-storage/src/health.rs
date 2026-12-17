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

#[derive(Default)]
struct State {
    /// Writes each source keeps.
    unwritten: FxHashMap<String, usize>,
    /// [`StorageEvent::Full`] was told and [`StorageEvent::Recovered`] not yet.
    full: bool,
}

impl State {
    fn total(&self) -> usize {
        self.unwritten.values().sum()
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
            if state.unwritten.remove(source).is_none() && !state.full {
                return;
            }
        } else {
            state.unwritten.insert(source.to_owned(), unwritten);
        }
        let total = state.total();
        let event = if total > 0 && !state.full {
            state.full = true;
            let message = error.map_or_else(|| "a write failed".to_owned(), ToString::to_string);
            log::error!(
                "Storage cannot write ({message}): {total} unsaved records stay in memory, are \
                 still served and are retried until they are written. Free disk space; \
                 stopping the server before that loses them"
            );
            Some(StorageEvent::Full {
                unwritten: total,
                message,
            })
        } else if total == 0 && state.full {
            state.full = false;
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
        self.inner.stopping.store(true, Ordering::Relaxed);
        let deadline = hybrid_platform::time::now() + limit;
        let mut state = self.state();
        if state.total() > 0 {
            log::warn!(
                "Waiting up to {} s for storage to take {} unsaved records",
                limit.as_secs(),
                state.total()
            );
        }
        while state.total() > 0 {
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
