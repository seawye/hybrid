//! The storage service (#47): one asynchronous record store per dimension on a shared group of
//! IO threads.
//!
//! - [`IoPool`] is the disk IO thread group of the server (`storage.io-threads`, default 2). Its
//!   threads only make system calls; codec work runs on the compute pool.
//! - [`RegionStore`] is the built-in `chunk-storage` slot for region files of either world
//!   format ([`WorldFormat`]): Anvil (`.mca`) or the own format (`.vwr`, [`crate::vwr`]). It
//!   is owner-agnostic: any thread may submit, results go to the requester's inbox by token.
//!
//! Open files live in a table sharded by region file. Each file has one owner at a time: the IO
//! thread that works on it takes it out of the table, so no two instances of a file allocate
//! sectors (#50) and no lock is held during IO. Writes wait in the table until they are on disk:
//! a `Get` of a key with a pending write is answered from it (read-your-writes), and a second
//! `Put` before the write replaces the first (coalescing). Reads of one file are batched: records
//! in neighbouring sectors come in one `pread`, and with read-ahead the other records of the
//! chunk's 4 × 4 tile that lie next to them are read along into a bounded record cache.
//!
//! A commit writes every `Put` submitted before it and then syncs every touched file
//! (`sync-chunk-writes`); replaced sectors are reused only after that, so the last committed
//! version of a chunk survives a power failure. Own-format files write their index at the
//! commit (and before they are closed), so a crash leaves them exactly as of the last commit.
//!
//! A write that fails (a full disk or quota, a read-only folder) is kept in the table: reads
//! still get it, and it is retried by every commit and, with a growing delay, by the store
//! itself until it is written; the pool's [`StorageHealth`] tells when that starts and ends.

use hybrid_base::jcast;
use std::collections::BinaryHeap;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::JoinHandle;

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_chunk::store::{
    ChunkStore, CompletionTarget, Priority, RecordKey, RecordMeta, StoreOp, StoreResult, Stream,
    Token,
};

use crate::format::WorldFormat;
use crate::health::{Backoff, StorageHealth};
use crate::region::{self, RegionFile};
use crate::vwr::VwrFile;
use read_cache::ReadCache;

mod blocked;
pub(crate) use blocked::{Blocked, retry};
mod compact;
mod mixed;
mod read_cache;

/// Shards of the file table of one dimension.
const SHARDS: usize = 16;

/// Settings of the stores.
#[derive(Clone, Copy, Debug)]
pub struct StoreSettings {
    /// Commits sync the touched files (`sync-chunk-writes`).
    pub sync: bool,
    /// Records next to a read one in its 4 × 4 tile are read along (`storage.read-ahead`).
    pub read_ahead: bool,
    /// Bytes of records read ahead kept per dimension (`storage.read-cache`).
    pub read_cache: usize,
    /// Region files kept open per dimension while unused (`storage.max-open-files`).
    pub max_open_files: usize,
}

impl Default for StoreSettings {
    fn default() -> Self {
        StoreSettings {
            sync: true,
            read_ahead: true,
            read_cache: 64 << 20,
            max_open_files: 256,
        }
    }
}

/// The disk IO thread group, shared by every dimension. Cheap to clone; the threads end
/// after the queued jobs once the last handle is dropped (or at [`IoPool::shutdown`]).
#[derive(Clone)]
pub struct IoPool {
    inner: Arc<PoolInner>,
    _handles: Arc<Handles>,
}

/// Shared by the [`IoPool`] handles only (the threads hold [`PoolInner`]): its drop stops
/// the threads without waiting for them.
struct Handles(Arc<PoolInner>);

impl Drop for Handles {
    fn drop(&mut self) {
        lock(&self.0.queue).stop = true;
        self.0.wake.notify_all();
    }
}

impl std::fmt::Debug for IoPool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IoPool").finish_non_exhaustive()
    }
}

struct PoolInner {
    queue: Mutex<PoolQueue>,
    wake: Condvar,
    threads: Mutex<Vec<JoinHandle<()>>>,
    /// Runs on a thread that runs out of work ([`IoPool::set_idle_hook`]).
    idle: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>>,
    health: StorageHealth,
}

#[derive(Default)]
struct PoolQueue {
    jobs: BinaryHeap<Job>,
    /// Jobs that wait for their time (retries of failed writes); dropped at a stop.
    delayed: Vec<(hybrid_platform::time::Instant, Job)>,
    seq: u64,
    stop: bool,
}

impl PoolQueue {
    /// Moves the delayed jobs that are due to the queue; returns when the next one is due.
    fn take_due(&mut self) -> Option<hybrid_platform::time::Instant> {
        let now = hybrid_platform::time::now();
        let mut next = None;
        let mut index = 0;
        while let Some(&(at, _)) = self.delayed.get(index) {
            if at <= now {
                let (_, job) = self.delayed.swap_remove(index);
                self.jobs.push(job);
            } else {
                next = Some(next.map_or(at, |n: hybrid_platform::time::Instant| n.min(at)));
                index += 1;
            }
        }
        next
    }
}

struct Job {
    priority: Priority,
    seq: u64,
    work: Work,
}

enum Work {
    /// Run the queued ops of a file.
    File(Arc<StoreInner>, FileKey),
    /// Write every put up to `upto` and sync.
    Commit {
        store: Arc<StoreInner>,
        round: u64,
        to: CompletionTarget,
        upto: u64,
    },
    /// Close the idle files and drop the read-ahead records ([`ChunkStore::release_memory`]).
    Release(Arc<StoreInner>),
    /// Retry the kept writes of a store (if it still exists).
    Retry(Weak<StoreInner>),
}

impl PartialEq for Job {
    fn eq(&self, other: &Self) -> bool {
        (self.priority, self.seq) == (other.priority, other.seq)
    }
}

impl Eq for Job {}

impl PartialOrd for Job {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Job {
    /// The heap pops the most urgent, then the oldest job.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (other.priority, other.seq).cmp(&(self.priority, self.seq))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl IoPool {
    /// Starts `threads` IO threads (at least 1).
    pub fn new(threads: usize) -> io::Result<IoPool> {
        IoPool::with_health(threads, StorageHealth::default())
    }

    /// Starts `threads` IO threads (at least 1) whose stores report failed writes to `health`.
    pub fn with_health(threads: usize, health: StorageHealth) -> io::Result<IoPool> {
        let inner = Arc::new(PoolInner {
            queue: Mutex::new(PoolQueue::default()),
            wake: Condvar::new(),
            threads: Mutex::new(Vec::new()),
            idle: std::sync::OnceLock::new(),
            health,
        });
        for index in 0..threads.max(1) {
            let worker = Arc::clone(&inner);
            let handle = hybrid_platform::thread::named(format!("Storage IO #{index}"))
                .spawn(move || worker_loop(&worker))?;
            lock(&inner.threads).push(handle);
        }
        Ok(IoPool {
            _handles: Arc::new(Handles(Arc::clone(&inner))),
            inner,
        })
    }

    fn push(&self, priority: Priority, work: Work) {
        let mut queue = lock(&self.inner.queue);
        queue.seq += 1;
        let seq = queue.seq;
        queue.jobs.push(Job {
            priority,
            seq,
            work,
        });
        drop(queue);
        self.inner.wake.notify_one();
    }

    /// Queues `work` to run at `at` (or later), in the background.
    fn push_at(&self, at: hybrid_platform::time::Instant, work: Work) {
        let mut queue = lock(&self.inner.queue);
        queue.seq += 1;
        let seq = queue.seq;
        queue.delayed.push((
            at,
            Job {
                priority: Priority::Background,
                seq,
                work,
            },
        ));
        drop(queue);
        // A thread waiting for an earlier time keeps waiting; one waiting for nothing wakes.
        self.inner.wake.notify_one();
    }

    /// The write state its stores report to.
    pub fn health(&self) -> &StorageHealth {
        &self.inner.health
    }

    /// Sets what a thread runs, without the queue lock, each time it runs out of work and
    /// after each [`IoPool::wake_idle`] (the server's memory hand-back of the thread's
    /// allocator heap).
    pub fn set_idle_hook(&self, hook: Box<dyn Fn() + Send + Sync>) {
        let _ = self.inner.idle.set(hook);
    }

    /// Wakes the idle threads so they run the idle hook.
    pub fn wake_idle(&self) {
        let _queue = lock(&self.inner.queue);
        self.inner.wake.notify_all();
    }

    /// Runs the queued jobs to the end and stops the threads.
    pub fn shutdown(&self) {
        lock(&self.inner.queue).stop = true;
        self.inner.wake.notify_all();
        let threads = std::mem::take(&mut *lock(&self.inner.threads));
        for thread in threads {
            let _ = thread.join();
        }
    }
}

fn worker_loop(pool: &PoolInner) {
    // The idle hook ran since the last job or wake-up.
    let mut idled = false;
    loop {
        let job = {
            let mut queue = lock(&pool.queue);
            loop {
                let next = if queue.delayed.is_empty() {
                    None
                } else {
                    queue.take_due()
                };
                if let Some(job) = queue.jobs.pop() {
                    break job;
                }
                if queue.stop {
                    return;
                }
                if !idled && let Some(idle) = pool.idle.get() {
                    drop(queue);
                    idle();
                    idled = true;
                    queue = lock(&pool.queue);
                    continue;
                }
                queue = match next {
                    Some(at) => {
                        let wait = at.saturating_duration_since(hybrid_platform::time::now());
                        pool.wake
                            .wait_timeout(queue, wait)
                            .unwrap_or_else(PoisonError::into_inner)
                            .0
                    }
                    None => pool
                        .wake
                        .wait(queue)
                        .unwrap_or_else(PoisonError::into_inner),
                };
                idled = false;
            }
        };
        idled = false;
        // A panicking job must not end the IO thread; a commit still gets its answer.
        let outcome = match job.work {
            Work::File(store, key) => catch_unwind(AssertUnwindSafe(|| store.run_file(key))),
            Work::Commit {
                store,
                round,
                to,
                upto,
            } => {
                let (answer, outcome) =
                    match catch_unwind(AssertUnwindSafe(|| store.run_commit(upto))) {
                        Ok(result) => (result, Ok(())),
                        Err(payload) => (Err(io::Error::other("the commit failed")), Err(payload)),
                    };
                to.post_commit(round, answer);
                outcome
            }
            Work::Release(store) => catch_unwind(AssertUnwindSafe(|| store.release_memory())),
            Work::Retry(store) => catch_unwind(AssertUnwindSafe(|| {
                if let Some(store) = store.upgrade() {
                    store.retry();
                }
            })),
        };
        if let Err(payload) = outcome {
            let message = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            log::error!("A storage IO job failed: {message}");
        }
    }
}

/// An open region file of either format.
pub(crate) enum OpenFile {
    Anvil(Box<RegionFile>),
    Own(VwrFile),
}

impl OpenFile {
    pub(crate) fn open(
        format: WorldFormat,
        path: &std::path::Path,
        create: bool,
    ) -> io::Result<Option<Self>> {
        Ok(match format {
            WorldFormat::Anvil => {
                RegionFile::open(path, create)?.map(|f| OpenFile::Anvil(Box::new(f)))
            }
            WorldFormat::Hybrid => VwrFile::open(path, create)?.map(OpenFile::Own),
        })
    }

    pub(crate) fn name(&self) -> &str {
        match self {
            OpenFile::Anvil(file) => file.name(),
            OpenFile::Own(file) => file.name(),
        }
    }

    /// The slots that hold a record, from the header or index in memory.
    fn present(&self, base: ChunkPos) -> [u64; 16] {
        let mut bits = [0_u64; 16];
        for z in base.z..base.z + 32 {
            for x in base.x..base.x + 32 {
                let pos = ChunkPos::new(x, z);
                let held = match self {
                    OpenFile::Anvil(file) => file.contains(pos),
                    OpenFile::Own(file) => file.contains(pos),
                };
                let slot = region::slot(pos);
                if held && let Some(word) = bits.get_mut(slot / 64) {
                    *word |= 1 << (slot % 64);
                }
            }
        }
        bits
    }

    pub(crate) fn write(
        &mut self,
        pos: ChunkPos,
        meta: RecordMeta,
        record: &[u8],
    ) -> io::Result<()> {
        match self {
            OpenFile::Anvil(file) => file.write_record(pos, record),
            OpenFile::Own(file) => file.write_record(pos, meta, record),
        }
    }

    pub(crate) fn delete(&mut self, pos: ChunkPos) -> io::Result<()> {
        match self {
            OpenFile::Anvil(file) => file.delete(pos),
            OpenFile::Own(file) => file.delete(pos),
        }
    }

    pub(crate) fn read_many(
        &self,
        region: (i32, i32),
        wanted: &[usize],
        ahead: &[usize],
        out: &mut Vec<region::RecordRead>,
    ) -> (usize, usize) {
        match self {
            OpenFile::Anvil(file) => file.read_many(region, wanted, ahead, out),
            OpenFile::Own(file) => file.read_many(region, wanted, ahead, out),
        }
    }

    /// Makes the writes durable: Anvil syncs (with `sync`) and frees replaced sectors, the
    /// own format writes its index.
    pub(crate) fn commit(&mut self, sync: bool) -> io::Result<()> {
        match self {
            OpenFile::Anvil(file) if sync => file.sync(),
            OpenFile::Anvil(file) => {
                file.release_freed();
                Ok(())
            }
            OpenFile::Own(file) => file.flush(sync),
        }
    }
}

/// A region file of a stream: (stream, region x, region z).
type FileKey = (Stream, i32, i32);

fn file_key(key: &RecordKey) -> FileKey {
    let (x, z) = key.pos.region();
    (key.stream, x, z)
}

/// A record with its metadata.
type Record = (RecordMeta, Arc<[u8]>);

/// A write taken by an IO thread: slot, sequence number, record (`None` deletes).
type WriteJob = (usize, u64, Option<Record>);

/// What a read found; errors are rebuilt for every op that wanted the record.
type ReadOutcome = Result<Option<Record>, (io::ErrorKind, String)>;

/// A batch's reply address.
struct Batch {
    token: Token,
    to: CompletionTarget,
}

struct PendingRead {
    slot: usize,
    meta_only: bool,
    priority: Priority,
    batch: Arc<Batch>,
    index: usize,
}

struct PendingWrite {
    /// A later coalesced write still owes the first write its commit.
    first: u64,
    seq: u64,
    /// `None` deletes.
    record: Option<Record>,
    /// The last attempt failed (disk full, read-only): the write stays queued, out of the
    /// backlog, and is tried again by the next commit or a later put of the key.
    failed: bool,
    /// Ops answered once this key is written.
    waiters: Vec<(Arc<Batch>, usize)>,
}

impl PendingWrite {
    fn len(&self) -> usize {
        self.record.as_ref().map_or(0, |r| r.1.len())
    }
}

#[derive(Default)]
struct FileSlot {
    /// The open file; taken out while an IO thread owns it.
    region: Option<OpenFile>,
    /// An IO thread works on this file.
    busy: bool,
    /// The file does not exist (found by the last read).
    missing: bool,
    /// Priority of the job queued for it, if any.
    queued: Option<Priority>,
    reads: Vec<PendingRead>,
    writes: FxHashMap<usize, PendingWrite>,
    /// Written since the last sync.
    dirty: bool,
    last_use: u64,
    /// The slots holding a record on disk, known once the file was opened: a read of another
    /// slot without a pending write is answered at once, also while an IO thread works on it.
    present: Option<Box<[u64; 16]>>,
}

impl FileSlot {
    fn has_work(&self) -> bool {
        !self.reads.is_empty() || self.writes.values().any(|w| !w.failed)
    }

    fn best_priority(&self) -> Priority {
        self.reads
            .iter()
            .map(|r| r.priority)
            .min()
            .unwrap_or(Priority::Background)
    }

    fn idle(&self) -> bool {
        !self.busy && self.reads.is_empty() && self.writes.is_empty() && self.queued.is_none()
    }
}

#[derive(Default)]
struct ShardState {
    files: FxHashMap<FileKey, FileSlot>,
    cache: ReadCache,
}

struct Shard {
    state: Mutex<ShardState>,
    /// Signalled when a file stops being busy.
    idle: Condvar,
}

/// Counters of a store, for benchmarks and metrics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StoreStats {
    /// Read system calls on region files.
    pub reads: u64,
    /// Bytes those reads returned.
    pub bytes_read: u64,
    /// Records returned by those reads (wanted and read ahead).
    pub records_read: u64,
    /// Gets answered from the read-ahead cache.
    pub cache_hits: u64,
    /// Gets answered from a pending write.
    pub pending_hits: u64,
    /// Records written.
    pub records_written: u64,
    /// Puts that replaced a pending one before it was written.
    pub coalesced: u64,
}

#[derive(Default)]
struct Counters {
    reads: AtomicU64,
    bytes_read: AtomicU64,
    records_read: AtomicU64,
    cache_hits: AtomicU64,
    pending_hits: AtomicU64,
    records_written: AtomicU64,
    coalesced: AtomicU64,
}

struct StoreInner {
    blocked: Arc<Blocked>,
    routes: Option<Arc<mixed::Routes>>,
    dir: PathBuf,
    format: WorldFormat,
    settings: StoreSettings,
    shards: Box<[Shard]>,
    pool: IoPool,
    /// Bytes of puts waiting for IO.
    backlog: AtomicUsize,
    put_seq: AtomicU64,
    use_clock: AtomicU64,
    open: AtomicUsize,
    counters: Counters,
    /// The delay before the next retry of the kept writes.
    backoff: Mutex<Backoff>,
    /// A retry is queued.
    retry_queued: AtomicBool,
}

/// The built-in `chunk-storage` slot: the region files of one dimension (`region/`,
/// `entities/`, `poi/`) in one world format, on the shared IO threads.
#[derive(Clone)]
pub struct RegionStore {
    staging: Option<crate::journal::Staging>,
    inner: Arc<StoreInner>,
}

impl std::fmt::Debug for RegionStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RegionStore")
            .field("dir", &self.inner.dir)
            .field("format", &self.inner.format)
            .finish_non_exhaustive()
    }
}

impl RegionStore {
    /// The store of the dimension folder `dir` in `format`.
    pub fn new(
        dir: PathBuf,
        format: WorldFormat,
        settings: StoreSettings,
        pool: IoPool,
    ) -> RegionStore {
        Self::with_routes(dir, format, settings, pool, None)
    }

    fn with_routes(
        dir: PathBuf,
        format: WorldFormat,
        settings: StoreSettings,
        pool: IoPool,
        routes: Option<Arc<mixed::Routes>>,
    ) -> Self {
        let budget = settings.read_cache / SHARDS;
        let shards = (0..SHARDS)
            .map(|_| Shard {
                state: Mutex::new(ShardState {
                    files: FxHashMap::default(),
                    cache: ReadCache::with_budget(budget),
                }),
                idle: Condvar::new(),
            })
            .collect();
        RegionStore {
            staging: None,
            inner: Arc::new(StoreInner {
                blocked: Arc::default(),
                routes,
                dir,
                format,
                settings,
                shards,
                pool,
                backlog: AtomicUsize::new(0),
                put_seq: AtomicU64::new(0),
                use_clock: AtomicU64::new(0),
                open: AtomicUsize::new(0),
                counters: Counters::default(),
                backoff: Mutex::default(),
                retry_queued: AtomicBool::new(false),
            }),
        }
    }

    /// The counters so far.
    pub fn stats(&self) -> StoreStats {
        let c = &self.inner.counters;
        StoreStats {
            reads: c.reads.load(Ordering::Relaxed),
            bytes_read: c.bytes_read.load(Ordering::Relaxed),
            records_read: c.records_read.load(Ordering::Relaxed),
            cache_hits: c.cache_hits.load(Ordering::Relaxed),
            pending_hits: c.pending_hits.load(Ordering::Relaxed),
            records_written: c.records_written.load(Ordering::Relaxed),
            coalesced: c.coalesced.load(Ordering::Relaxed),
        }
    }

    /// Region files open right now.
    pub fn open_files(&self) -> usize {
        self.inner.open.load(Ordering::Relaxed)
    }
}

impl StoreInner {
    fn shard(&self, key: FileKey) -> &Shard {
        let hash = key.1.cast_unsigned().wrapping_mul(0x9E37_79B9)
            ^ key.2.cast_unsigned().wrapping_mul(0x85EB_CA6B)
            ^ key.0 as u32;
        &self.shards[(hash >> 7) as usize % SHARDS]
    }

    fn check(&self, pos: ChunkPos) -> io::Result<()> {
        if let Some(routes) = &self.routes {
            routes.check(pos.region())?;
        }
        self.blocked.check(pos)
    }

    fn format_for(&self, key: FileKey) -> WorldFormat {
        self.routes
            .as_ref()
            .map_or(self.format, |r| r.format((key.1, key.2), self.format))
    }

    fn path(&self, key: FileKey) -> PathBuf {
        let folder = match key.0 {
            Stream::Chunk => "region",
            Stream::Entities => "entities",
            Stream::Poi => "poi",
        };
        self.dir.join(folder).join(format!(
            "r.{}.{}.{}",
            key.1,
            key.2,
            self.format_for(key).extension()
        ))
    }

    fn submit(
        self: &Arc<Self>,
        staging: Option<&crate::journal::Staging>,
        token: Token,
        ops: Vec<StoreOp>,
        priority: Priority,
        to: CompletionTarget,
    ) {
        let batch = Arc::new(Batch { token, to });
        let mut answers: Vec<(usize, StoreResult)> = Vec::new();
        let mut schedule: Vec<(FileKey, Priority)> = Vec::new();
        for (index, op) in ops.into_iter().enumerate() {
            let key = op.key();
            let fk = file_key(&key);
            if (staging.is_some() || matches!(op, StoreOp::Get(_) | StoreOp::Meta(_)))
                && let Err(e) = self.check(key.pos)
            {
                if let Some(stage) = staging
                    && matches!(op, StoreOp::Put { .. } | StoreOp::Delete(_))
                {
                    stage.abort();
                }
                answers.push((index, StoreResult::Failed(e)));
                continue;
            }
            if let Some(stage) = staging
                && stage.submit(&op, self.format_for(fk), token, index, &batch.to)
            {
                continue;
            }
            let slot_index = region::slot(key.pos);
            let mut state = lock(&self.shard(fk).state);
            let state = &mut *state;
            match op {
                StoreOp::Get(_) | StoreOp::Meta(_) => {
                    let meta_only = matches!(op, StoreOp::Meta(_));
                    let pending = state.files.get(&fk).and_then(|f| f.writes.get(&slot_index));
                    if let Some(write) = pending {
                        self.counters.pending_hits.fetch_add(1, Ordering::Relaxed);
                        answers.push((index, answer(write.record.clone(), meta_only)));
                        continue;
                    }
                    if !meta_only && let Some(record) = state.cache.take((key.stream, key.pos)) {
                        self.counters.cache_hits.fetch_add(1, Ordering::Relaxed);
                        answers.push((index, answer(Some(record), false)));
                        continue;
                    }
                    let file = state.files.entry(fk).or_default();
                    let absent = file.present.as_ref().is_some_and(|bits| {
                        bits.get(slot_index / 64)
                            .is_some_and(|w| w & (1 << (slot_index % 64)) == 0)
                    });
                    if absent || (file.missing && !file.busy) {
                        answers.push((index, StoreResult::Missing));
                        continue;
                    }
                    file.reads.push(PendingRead {
                        slot: slot_index,
                        meta_only,
                        priority,
                        batch: Arc::clone(&batch),
                        index,
                    });
                    if needs_job(file, priority) {
                        schedule.push((fk, priority));
                    }
                }
                StoreOp::Put { meta, bytes, .. } => {
                    let record = Some((meta, bytes));
                    self.queue_write(state, fk, &key, slot_index, record, &batch, index);
                    let file = state.files.entry(fk).or_default();
                    if needs_job(file, priority) {
                        schedule.push((fk, priority));
                    }
                }
                StoreOp::Delete(_) => {
                    self.queue_write(state, fk, &key, slot_index, None, &batch, index);
                    let file = state.files.entry(fk).or_default();
                    if needs_job(file, priority) {
                        schedule.push((fk, priority));
                    }
                }
            }
        }
        for (index, result) in answers {
            batch.to.post(token, index, result);
        }
        for (fk, priority) in schedule {
            self.pool.push(priority, Work::File(Arc::clone(self), fk));
        }
    }

    #[allow(clippy::too_many_arguments, reason = "hot path: plain inputs")]
    fn queue_write(
        &self,
        state: &mut ShardState,
        fk: FileKey,
        key: &RecordKey,
        slot_index: usize,
        record: Option<Record>,
        batch: &Arc<Batch>,
        index: usize,
    ) {
        let seq = self.put_seq.fetch_add(1, Ordering::Relaxed) + 1;
        state.cache.take((key.stream, key.pos));
        let file = state.files.entry(fk).or_default();
        if record.is_some() {
            file.missing = false;
        }
        let added = record.as_ref().map_or(0, |r| r.1.len());
        self.backlog.fetch_add(added, Ordering::Relaxed);
        match file.writes.get_mut(&slot_index) {
            Some(write) => {
                self.counters.coalesced.fetch_add(1, Ordering::Relaxed);
                if !write.failed {
                    self.backlog.fetch_sub(write.len(), Ordering::Relaxed);
                }
                write.seq = seq;
                write.record = record;
                write.failed = false;
                write.waiters.push((Arc::clone(batch), index));
            }
            None => {
                file.writes.insert(
                    slot_index,
                    PendingWrite {
                        first: seq,
                        seq,
                        record,
                        failed: false,
                        waiters: vec![(Arc::clone(batch), index)],
                    },
                );
            }
        }
    }

    fn cancel(&self, token: Token) {
        let mut cancelled = Vec::new();
        for shard in &self.shards {
            let mut state = lock(&shard.state);
            for file in state.files.values_mut() {
                file.reads.retain(|read| {
                    if read.batch.token == token {
                        cancelled.push((Arc::clone(&read.batch), read.index));
                        false
                    } else {
                        true
                    }
                });
            }
        }
        for (batch, index) in cancelled {
            batch.to.post(batch.token, index, StoreResult::Cancelled);
        }
    }

    /// Runs the queued ops of one file on this IO thread.
    fn run_file(self: &Arc<Self>, fk: FileKey) {
        let shard = self.shard(fk);
        let mut state = lock(&shard.state);
        let Some(file) = state.files.get_mut(&fk) else {
            return;
        };
        file.queued = None;
        if file.busy || !file.has_work() {
            return;
        }
        file.busy = true;
        file.last_use = self.use_clock.fetch_add(1, Ordering::Relaxed);
        let mut reads = if file.reads.len() > 128 {
            file.reads.drain(..128).collect()
        } else {
            std::mem::take(&mut file.reads)
        };
        let writes: Vec<WriteJob> = file
            .writes
            .iter()
            .filter(|(_, w)| !w.failed)
            .map(|(&slot, w)| (slot, w.seq, w.record.clone()))
            .collect();
        let region = file.region.take();
        drop(state);

        let path = self.path(fk);
        let opened = region.is_none();
        let region = self.open_file(region, &path, &writes, fk);
        let (mut region, open_error) = match region {
            Ok(region) => (region, None),
            Err(e) => (None, Some(e)),
        };
        if opened && region.is_some() {
            self.open.fetch_add(1, Ordering::Relaxed);
        }
        let error = |e: &io::Error| io::Error::new(e.kind(), format!("{}: {e}", path.display()));
        let base = ChunkPos::new(fk.1 * 32, fk.2 * 32);
        let pos_of = |slot: usize| {
            ChunkPos::new(
                base.x + jcast::len(slot & 31),
                base.z + jcast::len(slot / 32),
            )
        };

        let written = self.write_batch(&mut region, open_error.as_ref(), writes, pos_of, error);
        let deferred = if let Some(OpenFile::Own(file)) = &region {
            let n = file.batch_len(reads.iter().map(|r| r.slot));
            reads.split_off(n)
        } else {
            Vec::new()
        };
        let mut read: Vec<region::RecordRead> = Vec::new();
        if !reads.is_empty() {
            match (&region, &open_error) {
                (_, Some(e)) => {
                    for r in &reads {
                        read.push(region::RecordRead {
                            slot: r.slot,
                            ahead: false,
                            meta: RecordMeta::default(),
                            record: Err(error(e)),
                        });
                    }
                }
                (None, None) => {}
                (Some(region), None) => self.read_region(region, fk, &reads, &mut read),
            }
        }

        let mut answers: Vec<(Arc<Batch>, usize, StoreResult)> = Vec::new();
        let mut guard = lock(&shard.state);
        let state = &mut *guard;
        #[allow(
            clippy::expect_used,
            reason = "a busy file stays in the table until its worker clears `busy`"
        )]
        let file = state
            .files
            .get_mut(&fk)
            .expect("a busy file stays in the table");
        file.busy = false;
        file.reads.extend(deferred);
        file.missing = region.is_none() && open_error.is_none();
        file.present = region.as_ref().map(|r| Box::new(r.present(base)));
        file.region = region;
        let failed = self.settle_writes(file, written, &mut answers);
        let mut found: FxHashMap<usize, ReadOutcome> = FxHashMap::default();
        for r in read {
            if let Err(e) = &r.record
                && !r.ahead
                && blocked::permanent(e)
            {
                self.blocked.chunk(pos_of(r.slot), e);
            }
            let meta = r.meta;
            let record = r.record.map(|r| r.map(|bytes| (meta, Arc::from(bytes))));
            if r.ahead {
                if let Ok(Some(record)) = record
                    && !file.writes.contains_key(&r.slot)
                {
                    state.cache.insert((fk.0, pos_of(r.slot)), record);
                }
                continue;
            }
            found.insert(r.slot, record.map_err(|e| (e.kind(), e.to_string())));
        }
        for r in reads {
            let result = match found.get(&r.slot) {
                None | Some(Ok(None)) => StoreResult::Missing,
                Some(Ok(Some((meta, bytes)))) => {
                    answer(Some((*meta, Arc::clone(bytes))), r.meta_only)
                }
                Some(Err((kind, message))) => {
                    StoreResult::Failed(io::Error::new(*kind, message.clone()))
                }
            };
            answers.push((r.batch, r.index, result));
        }
        let requeue = file.has_work().then(|| file.best_priority());
        if let Some(priority) = requeue {
            file.queued = Some(priority);
        }
        drop(guard);
        shard.idle.notify_all();
        if let Some((count, e)) = failed {
            // Told once by the health for all stores; the retries would repeat it.
            log::debug!(
                "Couldn't write {count} records of {}: {e}; they stay in memory",
                path.display()
            );
            self.kept(Some(&e));
        }
        for (batch, index, result) in answers {
            batch.to.post(batch.token, index, result);
        }
        if let Some(priority) = requeue {
            self.pool.push(priority, Work::File(Arc::clone(self), fk));
        }
        if opened && self.open.load(Ordering::Relaxed) > self.settings.max_open_files {
            self.evict();
        }
    }

    /// The file of a job: the one kept open, or opened now (created if a record is written).
    fn open_file(
        &self,
        region: Option<OpenFile>,
        path: &std::path::Path,
        writes: &[WriteJob],
        fk: FileKey,
    ) -> io::Result<Option<OpenFile>> {
        if let Some(routes) = &self.routes {
            routes.check((fk.1, fk.2))?;
        }
        let format = self.format_for(fk);
        if let Some(region) = region {
            Ok(Some(region))
        } else {
            let create = writes.iter().any(|w| {
                w.2.is_some()
                    && self
                        .blocked
                        .check(ChunkPos::new(
                            fk.1 * 32 + jcast::len(w.0 & 31),
                            fk.2 * 32 + jcast::len(w.0 / 32),
                        ))
                        .is_ok()
            });
            if create && let Some(dir) = path.parent() {
                hybrid_platform::fs::create_dir_all(dir)?;
            }
            retry(|| OpenFile::open(format, path, create))
                .inspect_err(|e| {
                    if blocked::permanent(e) {
                        self.blocked.region((fk.1, fk.2), e);
                    }
                })
                .map(|mut file| {
                    if self.settings.sync
                        && let Some(OpenFile::Anvil(region)) = &mut file
                    {
                        region.order_writes();
                    }
                    file
                })
        }
    }

    /// Reads the wanted slots of a job from its open file, with the read-ahead around them.
    fn read_region(
        &self,
        region: &OpenFile,
        fk: FileKey,
        reads: &[PendingRead],
        read: &mut Vec<region::RecordRead>,
    ) {
        let mut wanted: Vec<usize> = reads.iter().map(|r| r.slot).collect();
        wanted.sort_unstable();
        wanted.dedup();
        let mut ahead = Vec::new();
        if self.settings.read_ahead && self.settings.read_cache > 0 {
            for &slot in &wanted {
                let (tx, tz) = ((slot & 31) & !3, (slot / 32) & !3);
                for dz in 0..4 {
                    for dx in 0..4 {
                        let other = tx + dx + (tz + dz) * 32;
                        if wanted.binary_search(&other).is_err() {
                            ahead.push(other);
                        }
                    }
                }
            }
            ahead.sort_unstable();
            ahead.dedup();
        }
        let (syscalls, bytes) = region.read_many((fk.1, fk.2), &wanted, &ahead, read);
        self.counters
            .reads
            .fetch_add(syscalls as u64, Ordering::Relaxed);
        self.counters
            .bytes_read
            .fetch_add(bytes as u64, Ordering::Relaxed);
        let records = read
            .iter()
            .filter(|r| matches!(r.record, Ok(Some(_))))
            .count();
        self.counters
            .records_read
            .fetch_add(records as u64, Ordering::Relaxed);
    }

    /// Settles the writes of a job in its file: answers their waiters, keeps the failed ones;
    /// returns the number of failed writes with the first error.
    fn settle_writes(
        &self,
        file: &mut FileSlot,
        written: Vec<(usize, u64, io::Result<()>)>,
        answers: &mut Vec<(Arc<Batch>, usize, StoreResult)>,
    ) -> Option<(usize, io::Error)> {
        let mut failed: Option<(usize, io::Error)> = None;
        for (slot, seq, result) in written {
            if file.writes.get(&slot).is_none_or(|w| w.seq != seq) {
                // A newer put of the key arrived meanwhile; it is written next.
                file.dirty |= result.is_ok();
                continue;
            }
            if let Err(e) = &result {
                // Kept (#167): the record is the only copy of the chunk once it unloads.
                #[allow(clippy::expect_used, reason = "the slot was looked up just above")]
                let write = file.writes.get_mut(&slot).expect("checked above");
                if !write.failed {
                    write.failed = true;
                    self.backlog.fetch_sub(write.len(), Ordering::Relaxed);
                }
                for (batch, index) in write.waiters.drain(..) {
                    let error = io::Error::new(e.kind(), e.to_string());
                    answers.push((batch, index, StoreResult::Failed(error)));
                }
                let first =
                    failed.get_or_insert_with(|| (0, io::Error::new(e.kind(), e.to_string())));
                first.0 += 1;
                continue;
            }
            let Some(write) = file.writes.remove(&slot) else {
                continue;
            };
            self.backlog.fetch_sub(write.len(), Ordering::Relaxed);
            if result.is_ok() {
                file.dirty = true;
                self.counters
                    .records_written
                    .fetch_add(1, Ordering::Relaxed);
            }
            for (batch, index) in write.waiters {
                let result = match &result {
                    Ok(()) => StoreResult::Done,
                    Err(e) => StoreResult::Failed(io::Error::new(e.kind(), e.to_string())),
                };
                answers.push((batch, index, result));
            }
        }
        failed
    }

    /// Closes the least recently used idle files until a quarter of the limit is free again.
    fn evict(self: &Arc<Self>) {
        self.evict_to(self.settings.max_open_files * 3 / 4);
    }

    /// Closes every idle file and drops the records read ahead (nobody plays in the
    /// dimension for a while).
    fn release_memory(self: &Arc<Self>) {
        self.evict_to(0);
        for shard in &self.shards {
            let mut state = lock(&shard.state);
            state.cache.clear();
            state
                .files
                .retain(|_, file| !(file.idle() && file.region.is_none() && !file.dirty));
            state.files.shrink_to_fit();
        }
    }

    /// Closes the least recently used idle files until at most `target` are open. Files
    /// with queued work or an IO thread on them stay open. A file is made durable before it
    /// leaves the table, so the next instance of it sees every write.
    fn evict_to(self: &Arc<Self>, target: usize) {
        let open = self.open.load(Ordering::Relaxed);
        if open <= target {
            return;
        }
        let mut candidates: Vec<(u64, usize, FileKey)> = Vec::new();
        for (index, shard) in self.shards.iter().enumerate() {
            let state = lock(&shard.state);
            for (&fk, file) in &state.files {
                if file.idle() && file.region.is_some() {
                    candidates.push((file.last_use, index, fk));
                }
            }
        }
        candidates.sort_unstable();
        for (_, index, fk) in candidates.into_iter().take(open - target) {
            let shard = &self.shards[index];
            let taken = {
                let mut state = lock(&shard.state);
                match state.files.get_mut(&fk) {
                    Some(file) if file.idle() => {
                        // `dirty` stays set until the commit is done: a commit round that
                        // meets the busy file waits for it instead of finishing early.
                        file.busy = true;
                        file.region.take().map(|r| (r, file.dirty))
                    }
                    _ => None,
                }
            };
            let Some((mut region, dirty)) = taken else {
                continue;
            };
            let result = if dirty {
                region.commit(self.settings.sync)
            } else {
                Ok(())
            };
            if let Err(e) = &result {
                log::error!("Couldn't sync {}: {e}", region.name());
            }
            let mut state = lock(&shard.state);
            #[allow(
                clippy::expect_used,
                reason = "a busy file stays in the table until its worker clears `busy`"
            )]
            let file = state
                .files
                .get_mut(&fk)
                .expect("a busy file stays in the table");
            file.busy = false;
            file.dirty = result.is_err();
            let requeue = if file.has_work() || result.is_err() {
                // Work arrived meanwhile, or the file must stay open to be synced again.
                file.region = Some(region);
                (file.has_work() && file.queued.is_none()).then(|| file.best_priority())
            } else {
                state.files.remove(&fk);
                self.open.fetch_sub(1, Ordering::Relaxed);
                drop(region);
                None
            };
            if let Some(priority) = requeue
                && let Some(file) = state.files.get_mut(&fk)
            {
                file.queued = Some(priority);
            }
            drop(state);
            shard.idle.notify_all();
            if let Some(priority) = requeue {
                self.pool.push(priority, Work::File(Arc::clone(self), fk));
            }
        }
    }

    /// Writes every put with a sequence number up to `upto`, then syncs the touched files.
    fn run_commit(self: &Arc<Self>, upto: u64) -> io::Result<()> {
        let mut first_error = None;
        // Files whose commit failed in this round: they stay dirty for the next round.
        let mut failed: Vec<FileKey> = Vec::new();
        // Writes that failed before are tried once more in this round.
        for shard in &self.shards {
            let mut state = lock(&shard.state);
            for file in state.files.values_mut() {
                for write in file.writes.values_mut() {
                    if write.failed && write.first <= upto {
                        write.failed = false;
                        self.backlog.fetch_add(write.len(), Ordering::Relaxed);
                    }
                }
            }
        }
        for shard in &self.shards {
            loop {
                let mut state = lock(&shard.state);
                let pending = state.files.iter().find_map(|(&fk, f)| {
                    f.writes
                        .values()
                        .any(|w| w.first <= upto && !w.failed)
                        .then_some((fk, f.busy))
                });
                if let Some((fk, busy)) = pending {
                    if busy {
                        drop(
                            shard
                                .idle
                                .wait(state)
                                .unwrap_or_else(PoisonError::into_inner),
                        );
                    } else {
                        drop(state);
                        self.run_file(fk);
                    }
                    continue;
                }
                let dirty = state
                    .files
                    .iter()
                    .find(|(fk, f)| {
                        f.dirty && (f.region.is_some() || f.busy) && !failed.contains(fk)
                    })
                    .map(|(&fk, f)| (fk, f.busy));
                let Some((fk, busy)) = dirty else {
                    break;
                };
                if busy {
                    drop(
                        shard
                            .idle
                            .wait(state)
                            .unwrap_or_else(PoisonError::into_inner),
                    );
                    continue;
                }
                // `dirty` stays set until the commit is done, so a concurrent round waits.
                #[allow(
                    clippy::expect_used,
                    reason = "found above under the same lock; `dirty` files are open"
                )]
                let file = state.files.get_mut(&fk).expect("found above");
                file.busy = true;
                #[allow(
                    clippy::expect_used,
                    reason = "found above under the same lock; `dirty` files are open"
                )]
                let mut region = file.region.take().expect("dirty files are open");
                drop(state);
                let result = region.commit(self.settings.sync);
                let ok = result.is_ok();
                if let Err(e) = result {
                    log::error!("Couldn't sync {}: {e}", self.path(fk).display());
                    first_error.get_or_insert(e);
                    failed.push(fk);
                }
                let mut state = lock(&shard.state);
                #[allow(
                    clippy::expect_used,
                    reason = "a busy file stays in the table until its worker clears `busy`"
                )]
                let file = state
                    .files
                    .get_mut(&fk)
                    .expect("a busy file stays in the table");
                file.busy = false;
                file.dirty = !ok;
                file.region = Some(region);
                let requeue =
                    (file.has_work() && file.queued.is_none()).then(|| file.best_priority());
                if let Some(priority) = requeue {
                    file.queued = Some(priority);
                }
                drop(state);
                shard.idle.notify_all();
                if let Some(priority) = requeue {
                    self.pool.push(priority, Work::File(Arc::clone(self), fk));
                }
            }
        }
        let unwritten = self.unwritten();
        if unwritten + failed.len() == 0 {
            lock(&self.backoff).reset();
            self.pool.health().report(&self.source(), 0, None);
        } else {
            self.kept(first_error.as_ref());
        }
        if unwritten > 0 && first_error.is_none() {
            first_error = Some(io::Error::other(format!(
                "{unwritten} records of {} could not be written; they stay in memory and are \
                 written again with the next save",
                self.dir.display()
            )));
        }
        first_error.map_or(Ok(()), Err)
    }
}

impl StoreInner {
    /// The name the store reports to the health with.
    fn source(&self) -> String {
        format!("chunks of {}", self.dir.display())
    }

    /// The kept writes (failed, waiting for a retry).
    fn unwritten(&self) -> usize {
        self.shards
            .iter()
            .map(|shard| {
                lock(&shard.state)
                    .files
                    .values()
                    .map(|f| f.writes.values().filter(|w| w.failed).count())
                    .sum::<usize>()
            })
            .sum()
    }

    /// Writes failed (or a sync, which keeps its file dirty): tells the health and queues a
    /// retry unless one is queued.
    fn kept(self: &Arc<Self>, error: Option<&io::Error>) {
        // A failed sync keeps no write but must be retried too: at least 1.
        let unwritten = self.unwritten().max(1);
        self.pool.health().report(&self.source(), unwritten, error);
        if !self.retry_queued.swap(true, Ordering::AcqRel) {
            let at = lock(&self.backoff).next(self.pool.health());
            self.pool.push_at(at, Work::Retry(Arc::downgrade(self)));
        }
    }

    /// Retries the kept writes: a commit of everything submitted so far. A failure queues
    /// the next retry, success tells the health.
    fn retry(self: &Arc<Self>) {
        self.retry_queued.store(false, Ordering::Release);
        let upto = self.put_seq.load(Ordering::Relaxed);
        if let Err(e) = self.run_commit(upto) {
            log::debug!("Retrying the kept writes of {}: {e}", self.dir.display());
        }
    }
}

/// Whether a file needs a new job for an op of `priority`; marks it queued.
fn needs_job(file: &mut FileSlot, priority: Priority) -> bool {
    if file.busy {
        // The IO thread requeues the file when it is done.
        return false;
    }
    match file.queued {
        Some(queued) if queued <= priority => false,
        _ => {
            file.queued = Some(priority);
            true
        }
    }
}

fn answer(record: Option<Record>, meta_only: bool) -> StoreResult {
    match record {
        None => StoreResult::Missing,
        Some((meta, bytes)) => {
            if meta_only {
                StoreResult::Meta(meta)
            } else {
                StoreResult::Record(meta, bytes)
            }
        }
    }
}

impl ChunkStore for RegionStore {
    fn submit(&self, token: Token, ops: Vec<StoreOp>, priority: Priority, to: CompletionTarget) {
        self.inner
            .submit(self.staging.as_ref(), token, ops, priority, to);
    }

    fn cancel(&self, token: Token) {
        self.inner.cancel(token);
    }

    fn commit(&self, round: u64, to: CompletionTarget) {
        if let Some(stage) = &self.staging {
            return stage.commit(round, to);
        }
        let upto = self.inner.put_seq.load(Ordering::Relaxed);
        self.inner.pool.push(
            Priority::Background,
            Work::Commit {
                store: Arc::clone(&self.inner),
                round,
                to,
                upto,
            },
        );
    }

    fn backlog(&self) -> usize {
        self.staging
            .as_ref()
            .map_or(0, crate::journal::Staging::backlog)
            + self.inner.backlog.load(Ordering::Relaxed)
    }

    fn release_memory(&self) {
        self.inner
            .pool
            .push(Priority::Background, Work::Release(Arc::clone(&self.inner)));
    }

    fn compact(&self, stream: Stream, region: (i32, i32)) -> io::Result<Option<(u64, u64)>> {
        self.inner.compact(stream, region).map(Some)
    }
}

pub use mixed::RegionStoreProvider;
pub(crate) use mixed::{INVENTORY, check_groups};

#[cfg(test)]
mod tests;
