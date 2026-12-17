//! A background thread for small file writes (player data, `level.dat`, saved data), so
//! saving never makes a tick wait for the disk. Jobs run one after another in the order they
//! were queued: the last queued write of a file wins.
//!
//! A write that fails (a full disk or quota) is kept by its key ([`FileWriter::write_or_keep`])
//! and retried on this thread with a growing delay until it works or a newer write of the same
//! key replaces it; the [`StorageHealth`] hears of both.

use std::cell::Cell;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};

use hybrid_platform::thread::mailbox::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hybrid_base::hash::FxHashMap;
use hybrid_platform::time::Instant;

use crate::health::{Backoff, StorageHealth};

/// Tracks a scope's queued and retained writes. Each write owns one reference
/// until it succeeds or is superseded, even while the writer retries it.
#[derive(Default, Debug)]
pub struct WriteGroup(Arc<AtomicU64>);

impl WriteGroup {
    /// Number of failed attempts, including those since superseded.
    pub fn failures(&self) -> u64 {
        self.0.load(Ordering::Acquire)
    }

    /// Whether a queued write or retry still owns a snapshot.
    pub fn pending(&self) -> bool {
        Arc::strong_count(&self.0) > 1
    }

    /// Submit a whole-file snapshot in writer order, retaining it on failure.
    pub fn submit(
        &self,
        writer: &FileWriter,
        key: String,
        mut write: impl FnMut() -> io::Result<()> + Send + 'static,
    ) {
        let failures = Arc::clone(&self.0);
        let owner = writer.clone();
        if !writer.enqueue(move || {
            let name = key.clone();
            let _ = owner.write_or_keep(key, move || {
                let result = attempt(&mut write);
                if let Err(e) = &result {
                    failures.fetch_add(1, Ordering::Release);
                    log::error!("Could not save {name}, retaining for retry: {e}");
                }
                result
            });
        }) {
            self.0.fetch_add(1, Ordering::Release);
            log::error!("Storage writer stopped, attempted the save on the caller");
        }
    }
}

fn attempt(write: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(write))
        .unwrap_or_else(|_| Err(io::Error::other("storage write panicked")))
}

enum Job {
    Run(Box<dyn FnOnce() + Send>),
    Barrier(mpsc::Sender<()>),
}

/// A kept write: run again until it returns `Ok`.
type KeptWrite = Box<dyn FnMut() -> io::Result<()> + Send>;

/// The name the writer reports to the health with.
const SOURCE: &str = "small files";

thread_local! {
    /// This thread is a writer thread.
    static ON_WRITER: Cell<bool> = const { Cell::new(false) };
}

#[derive(Default)]
struct KeptWrites {
    by_key: FxHashMap<String, KeptWrite>,
    backoff: Backoff,
    /// When the next retry is due; `None` while nothing is kept.
    due: Option<Instant>,
}

/// The kept writes and where they are reported, shared by the handles and the thread.
struct Kept {
    writes: Mutex<KeptWrites>,
    health: StorageHealth,
}

impl Kept {
    fn lock(&self) -> MutexGuard<'_, KeptWrites> {
        self.writes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs every kept write once; the ones that fail again stay.
    fn retry(&self) {
        let writes = std::mem::take(&mut self.lock().by_key);
        let mut error = None;
        let mut left = FxHashMap::default();
        for (key, mut write) in writes {
            if let Err(e) = attempt(&mut write) {
                error.get_or_insert(e);
                left.insert(key, write);
            }
        }
        let mut kept = self.lock();
        // Writes kept meanwhile (none: both run on the writer thread) are newer.
        for (key, write) in left {
            kept.by_key.entry(key).or_insert(write);
        }
        if kept.by_key.is_empty() {
            kept.backoff.reset();
            kept.due = None;
        } else {
            kept.due = Some(kept.backoff.next(&self.health));
        }
        let count = kept.by_key.len();
        drop(kept);
        self.health.report(SOURCE, count, error.as_ref());
    }
}

/// The handle of the writer thread. Cloned handles share the thread; it ends when the last
/// handle is dropped, after the queued jobs ran.
#[derive(Clone)]
pub struct FileWriter {
    jobs: Sender<Job>,
    kept: Arc<Kept>,
}

impl std::fmt::Debug for FileWriter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileWriter").finish_non_exhaustive()
    }
}

impl FileWriter {
    /// Starts the writer thread.
    pub fn start() -> io::Result<FileWriter> {
        FileWriter::start_with(StorageHealth::default())
    }

    /// Starts the writer thread; it reports kept writes to `health`.
    pub fn start_with(health: StorageHealth) -> io::Result<FileWriter> {
        // A mailbox: tick threads and compute workers (idle priority) both submit, and a
        // std channel's send takes a lock while this thread sleeps in it.
        let (jobs, rx) = mailbox::channel::<Job>();
        let kept = Arc::new(Kept {
            writes: Mutex::default(),
            health,
        });
        let thread_kept = Arc::clone(&kept);
        hybrid_platform::thread::named("Storage writer".to_owned()).spawn(move || {
            ON_WRITER.with(|on| on.set(true));
            loop {
                let due = thread_kept.lock().due;
                let job = match due {
                    None => match rx.recv() {
                        Ok(job) => job,
                        Err(mpsc::RecvError) => break,
                    },
                    Some(at) => {
                        let wait = at.saturating_duration_since(hybrid_platform::time::now());
                        match rx.recv_timeout(wait) {
                            Ok(job) => job,
                            Err(RecvTimeoutError::Timeout) => {
                                thread_kept.retry();
                                continue;
                            }
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    }
                };
                match job {
                    Job::Run(job) => {
                        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).is_err() {
                            log::error!("A storage write panicked");
                        }
                    }
                    Job::Barrier(done) => {
                        let _ = done.send(());
                    }
                }
            }
            // Every handle is gone: one last try for what is kept.
            if thread_kept.lock().due.is_some() {
                thread_kept.retry();
                let left = thread_kept.lock().by_key.len();
                if left > 0 {
                    log::error!("{left} small files (player data, level.dat) could not be saved");
                }
            }
        })?;
        Ok(FileWriter { jobs, kept })
    }

    /// The write state the writer reports to.
    pub fn health(&self) -> &StorageHealth {
        &self.kept.health
    }

    /// Queues a write. Without the thread (it panicked) the job runs on the calling thread.
    pub fn submit(&self, job: impl FnOnce() + Send + 'static) {
        self.enqueue(job);
    }

    fn enqueue(&self, job: impl FnOnce() + Send + 'static) -> bool {
        if let Err(mpsc::SendError(Job::Run(job))) = self.jobs.send(Job::Run(Box::new(job))) {
            let previous = ON_WRITER.replace(true);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
            ON_WRITER.set(previous);
            if let Err(panic) = result {
                std::panic::resume_unwind(panic);
            }
            return false;
        }
        true
    }

    /// Runs `write`, the write of the file or record `key`, from a job of this writer: if it
    /// fails, it is kept and run again later (with a growing delay) until it works or the
    /// next `write_or_keep` of `key` replaces it. `write` must write the whole file each time.
    /// Returns the first attempt's result.
    pub fn write_or_keep(
        &self,
        key: impl Into<String>,
        mut write: impl FnMut() -> io::Result<()> + Send + 'static,
    ) -> io::Result<()> {
        debug_assert!(
            ON_WRITER.with(Cell::get),
            "kept writes run on the writer thread only, in the order of their jobs"
        );
        let key = key.into();
        let result = attempt(&mut write);
        let mut kept = self.kept.lock();
        let count = kept.by_key.len();
        if result.is_ok() {
            // A newer version is written: the kept one must never overwrite it.
            if kept.by_key.remove(&key).is_none() {
                return result;
            }
            if kept.by_key.is_empty() {
                kept.backoff.reset();
                kept.due = None;
            }
        } else {
            kept.by_key.insert(key, Box::new(write));
            if kept.due.is_none() {
                kept.due = Some(kept.backoff.next(&self.kept.health));
            }
        }
        let now = kept.by_key.len();
        drop(kept);
        if now != count || result.is_err() {
            self.kept.health.report(SOURCE, now, result.as_ref().err());
        }
        result
    }

    /// Waits until every write queued before this call is done.
    pub fn flush(&self) {
        let _ = self.barrier();
    }

    /// Confirms queue progress only. Callers check their own write groups for failures.
    pub fn barrier(&self) -> bool {
        let (done, wait) = mpsc::channel();
        self.jobs.send(Job::Barrier(done)).is_ok() && wait.recv().is_ok()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[test]
    fn jobs_run_in_order_and_flush_waits() {
        let writer = FileWriter::start().unwrap();
        let seen = Arc::new(AtomicUsize::new(0));
        for i in 0..100 {
            let seen = Arc::clone(&seen);
            writer.submit(move || {
                assert_eq!(seen.load(Ordering::SeqCst), i);
                seen.store(i + 1, Ordering::SeqCst);
            });
        }
        writer.flush();
        assert_eq!(seen.load(Ordering::SeqCst), 100);
    }
}
