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
use crate::journal::{GROUPS, Published};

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
    attempted(write)
}

fn attempted<T>(write: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(write)).unwrap_or_else(|_| {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "storage write panicked",
        ))
    })
}

fn stopped() -> io::Error {
    io::Error::other("storage writer stopped")
}

enum Job {
    Run(WriterJob),
    /// A write or read of a staged record: joins the cut the writer waits for.
    Record(WriterJob),
    /// [`FileWriter::publish_when`]: waits until the first holds, then runs the second.
    Cut(Box<dyn Fn() -> bool + Send>, WriterJob),
    Barrier(mpsc::Sender<()>),
}

fn run(job: WriterJob) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).is_err() {
        log::error!("A storage write panicked");
    }
}

/// The writer thread: runs the jobs in queue order. While a cut waits for its records, they
/// run as they come and every other job waits in `later` until the cut is complete.
fn serve(rx: &mailbox::Receiver<Job>, kept: &Kept) {
    let mut later = std::collections::VecDeque::new();
    loop {
        let job = if let Some(job) = later.pop_front() {
            job
        } else {
            let due = kept.lock().due;
            match due {
                None => match rx.recv() {
                    Ok(job) => job,
                    Err(mpsc::RecvError) => break,
                },
                Some(at) => {
                    let wait = at.saturating_duration_since(hybrid_platform::time::now());
                    match rx.recv_timeout(wait) {
                        Ok(job) => job,
                        Err(RecvTimeoutError::Timeout) => {
                            kept.retry();
                            continue;
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
            }
        };
        match job {
            Job::Run(job) | Job::Record(job) => run(job),
            Job::Barrier(done) => {
                let _ = done.send(());
            }
            Job::Cut(drained, finish) => {
                let mut take = |job| match job {
                    Job::Record(job) => run(job),
                    job => later.push_back(job),
                };
                while !drained() {
                    match rx.recv_timeout(std::time::Duration::from_millis(1)) {
                        Ok(job) => take(job),
                        Err(RecvTimeoutError::Timeout) => {}
                        // Not while `finish` holds a handle.
                        Err(RecvTimeoutError::Disconnected) => {
                            hybrid_platform::thread::sleep(std::time::Duration::from_millis(1));
                        }
                    }
                }
                // Every job of the cut has queued its records: later ones run after it.
                while let Ok(job) = rx.try_recv() {
                    take(job);
                }
                run(finish);
            }
        }
    }
}

/// A kept write: run again until it returns `Ok`.
struct KeptWrite {
    write: Box<dyn FnMut() -> io::Result<()> + Send>,
    /// The record belongs to the open group, which is not complete without it.
    joint: bool,
}

/// Whether a failed record can never be staged as it is: its group goes on without it, while
/// a full disk keeps the group open.
fn hopeless(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::InvalidData
}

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

impl KeptWrites {
    /// Whether the open group still waits for a record.
    fn incomplete(&self) -> bool {
        self.by_key.values().any(|kept| kept.joint)
    }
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
            if let Err(e) = attempt(&mut write.write) {
                write.joint &= !hopeless(&e);
                error.get_or_insert_with(|| io::Error::new(e.kind(), format!("{key}: {e}")));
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

/// A job run on the writer thread.
type WriterJob = Box<dyn FnOnce() + Send>;

/// Runs a job of a stopped writer (it panicked) on the calling thread.
fn on_caller(job: WriterJob) {
    let previous = ON_WRITER.replace(true);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
    ON_WRITER.set(previous);
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// The handle of the writer thread. Cloned handles share the thread; it ends when the last
/// handle is dropped, after the queued jobs ran.
#[derive(Clone)]
pub struct FileWriter {
    journal: Option<Arc<crate::journal::Journal>>,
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
            serve(&rx, &thread_kept);
            // Every handle is gone: one last try for what is kept.
            if thread_kept.lock().due.is_some() {
                thread_kept.retry();
                let left = thread_kept.lock().by_key.len();
                if left > 0 {
                    log::error!(
                        "{left} small files could not be saved:{}",
                        thread_kept.health.unsaved()
                    );
                }
            }
        })?;
        Ok(FileWriter {
            jobs,
            kept,
            journal: None,
        })
    }

    /// Enable joint commits when both storage slots belong to this server.
    pub fn enable_journal(&mut self, base: &std::path::Path, level: &std::path::Path) {
        let journal = crate::journal::Journal::new(base, level);
        self.journal = Some(Arc::new(journal.with_health(self.kept.health.clone())));
    }

    /// Joint commit state for the built-in stores.
    pub fn journal(&self) -> Option<&Arc<crate::journal::Journal>> {
        self.journal.as_ref()
    }

    /// Close the current group behind its writes. A later write always belongs to the next group.
    pub fn publish(&self, done: impl FnOnce(bool) + Send + 'static) {
        let sequence = self.journal().map_or(0, |j| j.sequence());
        let writer = self.clone();
        self.submit(move || done(writer.close_group(sequence)));
    }

    /// [`FileWriter::publish`] of a cut whose records are still being encoded: until `drained`
    /// holds, the records queued with [`FileWriter::submit_record`] run in this group ahead of
    /// every job queued after this call. Then `complete` runs, after which
    /// records go to the next group again, and the group closes.
    pub fn publish_when(
        &self,
        drained: impl Fn() -> bool + Send + 'static,
        complete: impl FnOnce() + Send + 'static,
        done: impl FnOnce(bool) + Send + 'static,
    ) {
        let sequence = self.journal().map_or(0, |j| j.sequence());
        let writer = self.clone();
        let finish = Box::new(move || {
            complete();
            done(writer.close_group(sequence));
        });
        // No lock: the writer thread alone decides which records join the cut, in queue order.
        if let Err(mpsc::SendError(job)) = self.jobs.send(Job::Cut(Box::new(drained), finish)) {
            let Job::Cut(drained, finish) = job else {
                return;
            };
            // Without the thread the records ran on their callers.
            while !drained() {
                hybrid_platform::thread::sleep(std::time::Duration::from_millis(1));
            }
            on_caller(finish);
        }
    }

    /// Seals and installs the open group on the writer thread. A failed small
    /// file (statistics, saved data) does not keep the group back, nor does a record that can
    /// never be stored; only a record its log could not take yet does.
    fn close_group(&self, sequence: u64) -> bool {
        if self.kept.lock().due.is_some() {
            self.kept.retry();
        }
        let Some(j) = self.journal() else {
            return self.kept.lock().by_key.is_empty();
        };
        if self.kept.lock().incomplete() {
            j.tried(false);
            log::debug!("Incomplete world save, keeping the previous recovery point");
            return false;
        }
        match attempted(|| j.publish()) {
            Ok(published) => {
                j.tried(true);
                j.committed(sequence);
                matches!(published, Published::Installed)
            }
            Err(e) => {
                j.tried(false);
                self.kept.health.report(GROUPS, 1, Some(&e));
                false
            }
        }
    }

    /// Queues a write or read of a staged record like [`FileWriter::submit`]; while
    /// [`FileWriter::publish_when`] waits for its cut, the record joins that cut.
    /// Never takes a lock: idle-priority encoders submit records, and a tick waits for none of them.
    pub fn submit_record(&self, job: impl FnOnce() + Send + 'static) {
        if let Err(mpsc::SendError(Job::Record(job))) = self.jobs.send(Job::Record(Box::new(job))) {
            on_caller(job);
        }
    }

    /// Publish an independent world before a synchronous plugin operation returns.
    pub fn publish_local(&self, world: u16, dimension: String) -> io::Result<()> {
        self.publish_dimension(world, dimension, false, true)
    }

    /// Save a single world. Unlike a player commit, a clean world needs no records.
    pub fn publish_world(&self, world: u16, dimension: String, flush: bool) -> io::Result<()> {
        self.publish_dimension(world, dimension, true, flush)
    }

    /// Behind every queued write: installs what the open group still holds of a world that
    /// closes, so no later write touches its folder. Without records nothing is written.
    /// [`io::ErrorKind::WouldBlock`]: they need a joint save with the worlds they are linked to.
    pub fn settle_world(&self, world: u16, dimension: String) -> io::Result<()> {
        let Some(j) = self.journal().cloned() else {
            return self.barrier().then_some(()).ok_or_else(stopped);
        };
        let writer = self.clone();
        let (send, wait) = mpsc::channel();
        self.submit(move || {
            let result = if !j.holds_dimension(&dimension) {
                Ok(())
            } else if !writer.kept.lock().incomplete() {
                attempt(|| j.publish_local(world, &dimension, true)).and_then(|()| {
                    if j.holds_dimension(&dimension) {
                        return Err(io::Error::other("records left behind"));
                    }
                    Ok(())
                })
            } else {
                Err(io::Error::other("unsaved records"))
            };
            let _ = send.send(result);
        });
        wait.recv().map_err(|_| stopped())?
    }

    fn publish_dimension(
        &self,
        world: u16,
        dimension: String,
        allow_empty: bool,
        flush: bool,
    ) -> io::Result<()> {
        let Some(j) = self.journal().cloned() else {
            return Ok(());
        };
        let writer = self.clone();
        let (send, wait) = mpsc::channel();
        let queued = self.enqueue(move || {
            let result = if writer.kept.lock().incomplete() {
                Err(io::Error::other("unsaved records"))
            } else {
                attempt(|| j.publish_local(world, &dimension, allow_empty))
            };
            if flush {
                let _ = send.send(result);
            } else if let Err(e) = result {
                if e.kind() != io::ErrorKind::WouldBlock {
                    log::error!("Failed to save {dimension}, requesting a joint save: {e}");
                }
                j.request_explicit();
            }
        });
        if flush {
            wait.recv().map_err(io::Error::other)?
        } else if queued {
            Ok(())
        } else {
            Err(stopped())
        }
    }

    /// Wait for a complete group, including region commits and player renames.
    pub fn publish_now(&self) -> bool {
        let (send, wait) = mpsc::channel();
        self.publish(move |ok| {
            let _ = send.send(ok);
        });
        wait.recv().unwrap_or(false)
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
            on_caller(job);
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
        write: impl FnMut() -> io::Result<()> + Send + 'static,
    ) -> io::Result<()> {
        self.keep(key.into(), false, write)
    }

    /// [`FileWriter::write_or_keep`] of a record of the open group: the group is not published
    /// before the record is in its log.
    pub(crate) fn stage_or_keep(
        &self,
        key: impl Into<String>,
        write: impl FnMut() -> io::Result<()> + Send + 'static,
    ) -> io::Result<()> {
        self.keep(key.into(), true, write)
    }

    /// Runs the kept writes again now, on the writer thread.
    pub(crate) fn retry_kept(&self) {
        let writer = self.clone();
        self.submit(move || {
            if writer.kept.lock().due.is_some() {
                writer.kept.retry();
            }
        });
    }

    fn keep(
        &self,
        key: String,
        joint: bool,
        mut write: impl FnMut() -> io::Result<()> + Send + 'static,
    ) -> io::Result<()> {
        debug_assert!(
            ON_WRITER.with(Cell::get),
            "kept writes run on the writer thread only, in the order of their jobs"
        );
        let result = attempt(&mut write);
        let named = result
            .as_ref()
            .err()
            .map(|e| (hopeless(e), io::Error::new(e.kind(), format!("{key}: {e}"))));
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
            let hopeless = named.as_ref().is_some_and(|(hopeless, _)| *hopeless);
            kept.by_key.insert(
                key,
                KeptWrite {
                    write: Box::new(write),
                    joint: joint && !hopeless,
                },
            );
            if kept.due.is_none() {
                kept.due = Some(kept.backoff.next(&self.kept.health));
            }
        }
        let now = kept.by_key.len();
        drop(kept);
        if now != count || result.is_err() {
            let error = named.as_ref().map(|(_, e)| e);
            self.kept.health.report(SOURCE, now, error);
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

    /// The records of a cut still being encoded close its group ahead of jobs queued after it.
    #[test]
    fn records_of_a_pending_cut_join_its_group() {
        let writer = FileWriter::start().unwrap();
        let drained = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let order = Arc::new(Mutex::new(Vec::new()));
        let log = |name: &'static str| {
            let order = Arc::clone(&order);
            move || order.lock().unwrap().push(name)
        };
        let ready = Arc::clone(&drained);
        let publish = log("publish");
        writer.publish_when(
            move || ready.load(Ordering::SeqCst),
            || {},
            move |ok| {
                assert!(ok);
                publish();
            },
        );
        writer.submit(log("later"));
        writer.submit_record(log("record"));
        drained.store(true, Ordering::SeqCst);
        writer.flush();
        writer.submit_record(log("next"));
        writer.flush();
        assert_eq!(
            *order.lock().unwrap(),
            ["record", "publish", "later", "next"]
        );
    }
}
