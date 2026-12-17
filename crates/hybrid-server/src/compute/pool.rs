//! The built-in compute pool ([`ComputePool`]).
//!
//! Priority inversion: the workers run at a lowered OS priority (with `compute-idle` in the
//! idle class, `SCHED_IDLE`), where a preempted thread may wait seconds for the core on a busy
//! host. So no lock a tick thread (or a tick helper) takes is ever taken by a worker:
//! - background and plugin jobs are queued into a lock-free [`Inbox`]; only the threads that
//!   run them lock the sorted queue ([`Queue`]): the workers theirs, the plugin threads theirs;
//! - workers and plugin threads sleep on an [`Event`], which a queuing thread signals without
//!   a lock;
//! - the urgent queue's lock is taken at the tick threads' priority only (tick threads, tick
//!   helpers), by workers only in a pool without helpers, where they run the urgent jobs
//!   themselves (a debug assertion guards that, [`Shared::lock_urgent`]);
//! - stop and worker generations are atomics.

use std::cell::Cell;
use std::cmp;
use std::collections::{BinaryHeap, VecDeque};
use std::fmt;
use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use hybrid_platform::thread::{Event, Inbox, Listener};

use super::{Job, Scheduler};
use crate::budget::Budget;

/// The built-in compute pool: a fixed set of workers and tick helpers over one urgent FIFO and
/// one background priority queue.
pub struct ComputePool {
    shared: Arc<Shared>,
    threads: Mutex<Threads>,
    count: usize,
}

/// The pool's threads, for the shutdown, and the last worker generation started.
#[derive(Default)]
struct Threads {
    handles: Vec<JoinHandle<()>>,
    last_generation: u64,
}

/// What a pool thread runs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Background jobs, at the workers' priority; urgent jobs too in a pool without helpers.
    Worker,
    /// Urgent jobs only, at the priority the pool was started with.
    Helper,
    /// Jobs of [`Scheduler::spawn_plugin`] only, at the priority the pool was started with.
    Plugin,
}

impl ComputePool {
    /// Starts the plugin threads unless they run: false if they cannot, or not yet (asked
    /// from a thread at the workers' lowered priority, which they would inherit; the job
    /// runs as a background job then).
    fn start_plugin_threads(&self) -> bool {
        match self.shared.plugin_state.load(Ordering::Acquire) {
            PLUGIN_THREADS_RUNNING => return true,
            PLUGIN_THREADS_FAILED => return false,
            _ if LOWERED.get() => return false,
            _ => {}
        }
        let mut threads = self.threads.lock().unwrap_or_else(PoisonError::into_inner);
        let state = self.shared.plugin_state.load(Ordering::Acquire);
        if state != PLUGIN_THREADS_IDLE {
            return state == PLUGIN_THREADS_RUNNING;
        }
        let mut started = 0;
        for index in 0..self.shared.plugin_threads {
            // They outlive the worker generations of `release_memory`.
            match spawn_thread(&self.shared, Role::Plugin, index, 0) {
                Ok(handle) => {
                    threads.handles.push(handle);
                    started += 1;
                }
                Err(e) => {
                    log::warn!("Cannot start the plugin compute threads: {e}");
                    break;
                }
            }
        }
        let state = if started > 0 {
            PLUGIN_THREADS_RUNNING
        } else {
            PLUGIN_THREADS_FAILED
        };
        self.shared.plugin_state.store(state, Ordering::Release);
        started > 0
    }
}

impl fmt::Debug for ComputePool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ComputePool")
            .field("workers", &self.count)
            .field("helpers", &self.shared.helpers)
            .finish_non_exhaustive()
    }
}

struct Shared {
    /// Urgent and gang jobs; see [`Shared::lock_urgent`] for who may lock it.
    urgent: Mutex<Urgent>,
    /// Wakes tick helpers (urgent jobs).
    urgent_ready: Condvar,
    /// Background jobs; its event also wakes workers for urgent jobs in a pool without helpers.
    background: Queue,
    /// Jobs of [`Scheduler::spawn_plugin`] while the pool has plugin threads.
    plugin: Queue,
    /// Submission order of background and plugin jobs (equal priorities run in this order).
    next_seq: AtomicU64,
    stopping: AtomicBool,
    /// Workers of an older generation end after their job ([`Scheduler::release_memory`]).
    generation: AtomicU64,
    /// The last generation whose start failed: those of its workers that did start end at once.
    failed_generation: AtomicU64,
    /// Jobs taken since the current generation began.
    jobs_taken: AtomicU64,
    /// Plugin threads; 0 = plugin jobs are background jobs (the workers keep the normal
    /// priority, or a pool without a budget).
    plugin_threads: usize,
    /// Whether the plugin threads run: started with the first plugin job, so a server without
    /// plugin code has none ([`PLUGIN_THREADS_IDLE`] and the others).
    plugin_state: AtomicU8,
    /// Tick helpers; 0 = the workers take the urgent jobs.
    helpers: usize,
    /// Decides when background jobs may start ([`Budget::background_wait`]).
    budget: Option<Arc<Budget>>,
}

#[derive(Default)]
struct Urgent {
    jobs: VecDeque<Job>,
    /// Jobs of a gang: tick helpers take them before any other ([`Scheduler::spawn_gang`]).
    gang: VecDeque<Job>,
    /// Tick helpers waiting for work.
    idle_helpers: usize,
    /// Idle tick helpers promised to a gang (they take no urgent job meanwhile).
    reserved: usize,
}

/// A priority queue that any thread fills without a lock; only the threads that run its jobs
/// (all at one priority) lock the sorted part.
#[derive(Default)]
struct Queue {
    inbox: Inbox<BackgroundJob>,
    sorted: Mutex<BinaryHeap<BackgroundJob>>,
    /// Signalled for every queued job.
    ready: Event,
    /// Jobs queued and not taken yet.
    waiting: AtomicUsize,
}

/// What a consumer of a [`Queue`] gets.
enum Next {
    Job(Job),
    /// Jobs wait, but the budget holds them back this long at most.
    Wait(Duration),
    Empty,
}

impl Queue {
    fn push(&self, job: BackgroundJob) {
        self.waiting.fetch_add(1, Ordering::Relaxed);
        self.inbox.push(job);
        self.ready.notify_one();
    }

    fn next(&self, budget: Option<&Budget>) -> Next {
        let mut sorted = self.sorted.lock().unwrap_or_else(PoisonError::into_inner);
        self.inbox.drain(|job| sorted.push(job));
        if sorted.is_empty() {
            return Next::Empty;
        }
        if let Some(wait) = budget.and_then(Budget::background_wait) {
            return Next::Wait(wait);
        }
        sorted.pop().map_or(Next::Empty, |job| {
            self.waiting.fetch_sub(1, Ordering::Relaxed);
            Next::Job(job.job)
        })
    }
}

struct BackgroundJob {
    priority: u32,
    seq: u64,
    job: Job,
}

impl PartialEq for BackgroundJob {
    fn eq(&self, other: &Self) -> bool {
        (self.priority, self.seq) == (other.priority, other.seq)
    }
}
impl Eq for BackgroundJob {}
impl PartialOrd for BackgroundJob {
    fn partial_cmp(&self, other: &Self) -> Option<cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for BackgroundJob {
    /// `BinaryHeap` is a max-heap: the lowest priority number and then the oldest job is
    /// the greatest.
    fn cmp(&self, other: &Self) -> cmp::Ordering {
        (other.priority, other.seq).cmp(&(self.priority, self.seq))
    }
}

impl Shared {
    /// The urgent queue: locked by tick threads and tick helpers, at the tick threads'
    /// priority. A thread at the workers' lowered priority takes it only in a pool without
    /// helpers (it runs the urgent jobs then): a background job that starts a tick phase
    /// ([`super::Compute::scope`]) would hold up the tick threads whenever it is preempted.
    fn lock_urgent(&self) -> MutexGuard<'_, Urgent> {
        debug_assert!(
            self.helpers == 0 || !LOWERED.get(),
            "a compute worker at the lowered priority took the urgent queue's lock: \
             background jobs must not start tick phases (priority inversion)"
        );
        self.urgent.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn background_job(&self, priority: u32, job: Job) -> BackgroundJob {
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        BackgroundJob { priority, seq, job }
    }

    /// Whether a worker of `generation` should end.
    fn retired(&self, generation: u64) -> bool {
        let current = self.generation.load(Ordering::SeqCst);
        current > generation
            || (generation > current && self.failed_generation.load(Ordering::SeqCst) >= generation)
    }

    /// Wakes every sleeping pool thread (after a change of `stopping` or `generation`).
    fn wake_all(&self) {
        self.background.ready.notify_all();
        self.plugin.ready.notify_all();
        // Taken once after the change: a helper that checked under the lock waits already.
        drop(self.urgent.lock().unwrap_or_else(PoisonError::into_inner));
        self.urgent_ready.notify_all();
    }

    /// Wakes a thread for a new urgent job.
    fn wake_urgent(&self) {
        if self.helpers == 0 {
            self.background.ready.notify_one();
        } else {
            self.urgent_ready.notify_one();
        }
    }
}

impl ComputePool {
    /// Starts a pool with `workers` threads (at least one) that also run the urgent jobs.
    pub fn new(workers: usize) -> io::Result<ComputePool> {
        Self::start(workers, 0, None)
    }

    /// Starts a pool whose background jobs wait for `budget` ([`Budget::background_wait`]) and
    /// run at its worker priority, with `helpers` tick helpers for the urgent jobs (0 = the
    /// workers run them).
    pub fn with_budget(
        workers: usize,
        helpers: usize,
        budget: Arc<Budget>,
    ) -> io::Result<ComputePool> {
        Self::start(workers, helpers, Some(budget))
    }

    fn start(
        workers: usize,
        helpers: usize,
        budget: Option<Arc<Budget>>,
    ) -> io::Result<ComputePool> {
        let count = workers.max(1);
        // As many plugin threads as workers, at the normal priority (see
        // `start_plugin_threads`).
        let plugin_threads = if budget.as_ref().is_some_and(|b| b.lowers_workers()) {
            count
        } else {
            0
        };
        let shared = Arc::new(Shared {
            urgent: Mutex::new(Urgent::default()),
            urgent_ready: Condvar::new(),
            background: Queue::default(),
            plugin: Queue::default(),
            next_seq: AtomicU64::new(0),
            stopping: AtomicBool::new(false),
            generation: AtomicU64::new(0),
            failed_generation: AtomicU64::new(0),
            jobs_taken: AtomicU64::new(0),
            plugin_threads,
            plugin_state: AtomicU8::new(PLUGIN_THREADS_IDLE),
            helpers,
            budget,
        });
        if let Some(budget) = &shared.budget {
            let weak = Arc::downgrade(&shared);
            budget.set_wake(Box::new(move || {
                if let Some(shared) = weak.upgrade() {
                    shared.background.ready.notify_all();
                    shared.plugin.ready.notify_all();
                }
            }));
            let weak = Arc::downgrade(&shared);
            budget.add_idle_waker(Box::new(move || {
                if let Some(shared) = weak.upgrade() {
                    shared.wake_all();
                }
            }));
        }
        let handles = spawn_threads(&shared, count, 0).inspect_err(|_| {
            shared.stopping.store(true, Ordering::SeqCst);
            shared.wake_all();
        })?;
        Ok(ComputePool {
            shared,
            threads: Mutex::new(Threads {
                handles,
                last_generation: 0,
            }),
            count,
        })
    }
}

/// No plugin job came yet: the plugin threads are not started.
const PLUGIN_THREADS_IDLE: u8 = 0;
/// The plugin threads run.
const PLUGIN_THREADS_RUNNING: u8 = 1;
/// The plugin threads could not start: plugin jobs are background jobs.
const PLUGIN_THREADS_FAILED: u8 = 2;

thread_local! {
    /// Whether this thread runs at the workers' lowered priority: threads it starts would
    /// inherit it, and it must not take the tick threads' locks.
    static LOWERED: Cell<bool> = const { Cell::new(false) };
    /// Whether this thread is a tick helper of the pool.
    static TICK_HELPER: Cell<bool> = const { Cell::new(false) };
}

/// Whether the calling thread is a tick helper (at the tick threads' OS priority).
pub(crate) fn on_tick_helper() -> bool {
    TICK_HELPER.get()
}

/// Whether the calling thread is a compute worker at the lowered priority.
pub(crate) fn on_lowered_worker() -> bool {
    LOWERED.get()
}

/// Starts the `workers` workers and the tick helpers of `generation`.
fn spawn_threads(
    shared: &Arc<Shared>,
    workers: usize,
    generation: u64,
) -> io::Result<Vec<JoinHandle<()>>> {
    let roles = (0..workers)
        .map(|index| (Role::Worker, index))
        .chain((0..shared.helpers).map(|index| (Role::Helper, index)));
    roles
        .map(|(role, index)| spawn_thread(shared, role, index, generation))
        .collect()
}

/// Starts thread `index` of `role` and `generation`.
fn spawn_thread(
    shared: &Arc<Shared>,
    role: Role,
    index: usize,
    generation: u64,
) -> io::Result<JoinHandle<()>> {
    let shared = Arc::clone(shared);
    let name = match role {
        Role::Worker => format!("Compute #{index}"),
        Role::Helper => format!("Tick helper #{index}"),
        Role::Plugin => format!("Plugin compute #{index}"),
    };
    hybrid_platform::thread::named(name).spawn(move || match role {
        Role::Worker => {
            if let Some(budget) = &shared.budget {
                budget.worker_started();
                LOWERED.set(budget.lowers_workers());
            }
            worker(&shared, generation);
        }
        Role::Helper => {
            TICK_HELPER.set(true);
            helper(&shared, generation);
        }
        Role::Plugin => plugin_worker(&shared),
    })
}

/// A tick helper: runs gang jobs and urgent jobs as they come. While helpers are reserved
/// for a gang, it takes urgent jobs only if enough other helpers stay idle for the gang.
fn helper(shared: &Shared, generation: u64) {
    let mut urgent = shared.lock_urgent();
    loop {
        if shared.retired(generation) {
            return;
        }
        let job = match urgent.gang.pop_front() {
            Some(job) => Some(job),
            None if urgent.idle_helpers >= urgent.reserved => urgent.jobs.pop_front(),
            None => None,
        };
        match job {
            Some(job) => {
                drop(urgent);
                shared.jobs_taken.fetch_add(1, Ordering::Relaxed);
                run_job(job);
                urgent = shared.lock_urgent();
            }
            None if shared.stopping.load(Ordering::SeqCst) => return,
            None if release_due(shared) => {
                drop(urgent);
                release_thread_memory(shared);
                urgent = shared.lock_urgent();
            }
            None => {
                urgent.idle_helpers += 1;
                urgent = shared
                    .urgent_ready
                    .wait(urgent)
                    .unwrap_or_else(PoisonError::into_inner);
                urgent.idle_helpers -= 1;
            }
        }
    }
}

/// A worker: background jobs by priority (and urgent jobs first in a pool without helpers).
fn worker(shared: &Shared, generation: u64) {
    let mut listening = None;
    loop {
        if shared.retired(generation) {
            // Replaced by a fresh thread: ending this one frees what it kept.
            return;
        }
        let urgent = if shared.helpers == 0 {
            shared.lock_urgent().jobs.pop_front()
        } else {
            None
        };
        let next = match urgent {
            Some(job) => Next::Job(job),
            None => shared.background.next(shared.budget.as_deref()),
        };
        if !take(shared, next, &shared.background.ready, &mut listening) {
            return;
        }
    }
}

/// A plugin thread: runs the jobs of [`Scheduler::spawn_plugin`] when the budget lets
/// background jobs start, like a worker but at the normal priority.
fn plugin_worker(shared: &Shared) {
    let mut listening = None;
    loop {
        let next = shared.plugin.next(shared.budget.as_deref());
        if !take(shared, next, &shared.plugin.ready, &mut listening) {
            return;
        }
    }
}

/// One step of a worker or plugin thread with what its queue gave: runs the job, or sleeps on
/// `ready`. A thread sleeps only after it registered (`listening`) and then found nothing, so
/// no job queued in between is missed. False when the thread should end.
fn take<'a>(
    shared: &Shared,
    next: Next,
    ready: &'a Event,
    listening: &mut Option<Listener<'a>>,
) -> bool {
    let sleep = match next {
        Next::Job(job) => {
            drop(listening.take());
            shared.jobs_taken.fetch_add(1, Ordering::Relaxed);
            run_job(job);
            return true;
        }
        Next::Wait(wait) => Some(wait),
        Next::Empty if shared.stopping.load(Ordering::SeqCst) => return false,
        Next::Empty if release_due(shared) => {
            drop(listening.take());
            release_thread_memory(shared);
            return true;
        }
        Next::Empty => None,
    };
    match listening.take() {
        Some(listener) => listener.wait(sleep),
        None => *listening = Some(ready.listen()),
    }
    true
}

/// Whether this thread, out of work, should first hand back what its allocator heap keeps
/// ([`Budget::release_thread_memory`]).
fn release_due(shared: &Shared) -> bool {
    shared
        .budget
        .as_ref()
        .is_some_and(|budget| budget.thread_release_due())
}

/// See [`release_due`]; runs without any queue lock.
fn release_thread_memory(shared: &Shared) {
    if let Some(budget) = &shared.budget {
        budget.release_thread_memory();
    }
}

fn run_job(job: Job) {
    if panic::catch_unwind(AssertUnwindSafe(job)).is_err() {
        log::error!("A compute job panicked; the job was dropped");
    }
}

impl Scheduler for ComputePool {
    fn workers(&self) -> usize {
        self.count
    }

    fn phase_helpers(&self) -> usize {
        match self.shared.helpers {
            0 => self.count,
            helpers => helpers,
        }
    }

    fn spawn_urgent(&self, job: Job) {
        self.shared.lock_urgent().jobs.push_back(job);
        self.shared.wake_urgent();
    }

    fn try_spawn_urgent(&self, job: Job) -> Result<(), Job> {
        debug_assert!(
            self.shared.helpers == 0 || !LOWERED.get(),
            "a compute worker at the lowered priority queued an urgent job"
        );
        match self.shared.urgent.try_lock() {
            Ok(mut urgent) => urgent.jobs.push_back(job),
            Err(std::sync::TryLockError::Poisoned(poisoned)) => {
                poisoned.into_inner().jobs.push_back(job);
            }
            Err(std::sync::TryLockError::WouldBlock) => return Err(job),
        }
        self.shared.wake_urgent();
        Ok(())
    }

    fn spawn_background(&self, priority: u32, job: Job) {
        let job = self.shared.background_job(priority, job);
        self.shared.background.push(job);
    }

    fn background_waits(&self) -> bool {
        self.shared.background.waiting.load(Ordering::Relaxed) > 0
    }

    fn spawn_plugin(&self, priority: u32, job: Job) {
        if self.shared.plugin_threads == 0 || !self.start_plugin_threads() {
            self.spawn_background(priority, job);
            return;
        }
        let job = self.shared.background_job(priority, job);
        self.shared.plugin.push(job);
    }

    fn reserve_gang(&self, want: usize) -> usize {
        if self.shared.helpers == 0 {
            return 0;
        }
        let mut urgent = self.shared.lock_urgent();
        let free = urgent
            .idle_helpers
            .saturating_sub(urgent.reserved + urgent.gang.len());
        let granted = want.min(free);
        urgent.reserved += granted;
        granted
    }

    fn spawn_gang(&self, jobs: Vec<Job>, reserved: usize) {
        let mut urgent = self.shared.lock_urgent();
        urgent.reserved = urgent.reserved.saturating_sub(reserved);
        let mut overflow = Vec::new();
        for (i, job) in jobs.into_iter().enumerate() {
            if i < reserved {
                urgent.gang.push_back(job);
            } else {
                overflow.push(job);
            }
        }
        let overflowed = !overflow.is_empty();
        urgent.jobs.extend(overflow);
        drop(urgent);
        self.shared.urgent_ready.notify_all();
        if overflowed && self.shared.helpers == 0 {
            self.shared.background.ready.notify_all();
        }
    }

    fn help(&self) -> bool {
        let job = self.shared.lock_urgent().jobs.pop_front();
        match job {
            Some(job) => {
                // Scope jobs catch their own panics; this only guards foreign urgent jobs.
                run_job(job);
                true
            }
            None => false,
        }
    }

    fn spawn_thread(&self, name: String, body: Job) -> io::Result<JoinHandle<()>> {
        hybrid_platform::thread::named(name).spawn(body)
    }

    fn release_memory(&self) {
        let mut threads = self.threads.lock().unwrap_or_else(PoisonError::into_inner);
        let shared = &self.shared;
        if shared.jobs_taken.load(Ordering::Relaxed) == 0 || shared.stopping.load(Ordering::SeqCst)
        {
            // Fresh threads keep nothing.
            return;
        }
        // Fresh workers first (they run alongside until the generation changes); the old
        // ones are only retired once all of them exist, and end after the job they run.
        threads.last_generation += 1;
        let generation = threads.last_generation;
        match spawn_threads(shared, self.count, generation) {
            Ok(fresh) => {
                shared.jobs_taken.store(0, Ordering::Relaxed);
                shared.generation.store(generation, Ordering::SeqCst);
                threads.handles.retain(|thread| !thread.is_finished());
                threads.handles.extend(fresh);
            }
            Err(e) => {
                // Those that did start end at once.
                shared.failed_generation.store(generation, Ordering::SeqCst);
                log::warn!("Cannot replace the compute workers: {e}");
            }
        }
        drop(threads);
        shared.wake_all();
    }

    fn shutdown(&self) {
        self.shared.stopping.store(true, Ordering::SeqCst);
        self.shared.wake_all();
        let handles = std::mem::take(
            &mut self
                .threads
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .handles,
        );
        for handle in handles {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
#[path = "pool_tests.rs"]
mod tests;
