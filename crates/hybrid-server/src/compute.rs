//! The compute pool and the `scheduler` slot.
//!
//! There is exactly one pool. It has two queues: *urgent* jobs belong to a running tick phase
//! (fork-join, see [`Compute::scope`]) and always go first; *background* jobs (chunk generation,
//! lighting, saving, compression) run by priority, lowest number first. The built-in pool runs
//! them on separate threads: *tick helpers* at the tick threads' OS priority take only urgent
//! jobs, the *workers* (lower priority, see [`Budget::worker_started`](crate::budget::Budget::worker_started)) take background jobs.
//! A tick phase thus never waits for a part that runs at the workers' priority. Nothing else in
//! the server creates threads for computation.

use std::any::Any;
use std::marker::PhantomData;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;
use std::{fmt, io};

use hybrid_handover::Wait;
use hybrid_platform::thread::Event;

/// A unit of work.
pub type Job = Box<dyn FnOnce() + Send + 'static>;

/// The `scheduler` slot: runs jobs and owns the threads of the server.
pub trait Scheduler: Send + Sync + 'static {
    /// Number of worker threads (0 when jobs run inline).
    fn workers(&self) -> usize;

    /// Number of threads that run urgent jobs besides the thread waiting for them; a parallel
    /// tick phase splits into one part more than this.
    fn phase_helpers(&self) -> usize {
        self.workers()
    }

    /// Queues a job of a running tick phase. Urgent jobs run before any background job.
    fn spawn_urgent(&self, job: Job);

    /// [`Scheduler::spawn_urgent`] only if that would not block the calling thread (the urgent
    /// queue's lock is free); otherwise the job comes back. For a thread that waits for chunk
    /// jobs and lends the tick helpers to them: it must never wait for a lock while it waits
    /// anyway, it runs the jobs itself instead.
    fn try_spawn_urgent(&self, job: Job) -> Result<(), Job> {
        self.spawn_urgent(job);
        Ok(())
    }

    /// Queues a background job. Lower `priority` runs first; equal priorities run in
    /// submission order.
    fn spawn_background(&self, priority: u32, job: Job);

    /// Queues a background job that runs plugin code (a plugin generator's chunk work, a
    /// plugin's async task) on a thread at the normal OS priority: threads the plugin starts
    /// from it inherit that priority instead of the workers' lower one, and the plugin's
    /// threads never wait for a step that the plugin's other threads keep from the core.
    /// Without such threads it is a background job.
    fn spawn_plugin(&self, priority: u32, job: Job) {
        self.spawn_background(priority, job);
    }

    /// Whether background jobs wait for a worker: every worker is busy, or the CPU budget
    /// holds them back. Work that only pays off with spare capacity skips meanwhile.
    fn background_waits(&self) -> bool {
        false
    }

    /// Runs one queued urgent job on the calling thread. Returns `false` if there was none.
    /// Threads that wait for a fork-join scope call this instead of idling.
    fn help(&self) -> bool;

    /// Reserves up to `want` threads that are idle now for a *gang*: jobs that must all run
    /// at the same time because they wait for each other ([`Scheduler::spawn_gang`]). Returns
    /// how many it reserved (0 = none free, or no gangs in this scheduler).
    fn reserve_gang(&self, want: usize) -> usize {
        let _ = want;
        0
    }

    /// Runs `jobs` (at most as many as reserved) on the reserved threads, each at once on a
    /// thread of its own; the rest of the reservation is released.
    fn spawn_gang(&self, jobs: Vec<Job>, reserved: usize) {
        let _ = reserved;
        for job in jobs {
            self.spawn_urgent(job);
        }
    }

    /// Starts a long-running named thread (world tick threads, the watchdog).
    fn spawn_thread(&self, name: String, body: Job) -> io::Result<JoinHandle<()>>;

    /// Frees what the worker threads keep between jobs (thread-local scratch buffers and
    /// compression contexts, used stack pages). Queued and running jobs are not affected.
    fn release_memory(&self) {}

    /// Stops the workers after all queued jobs have run. Owners cancel jobs they no longer need
    /// before shutdown (the pool cannot know which ones matter).
    fn shutdown(&self);
}

/// A cheap, cloneable handle to the scheduler with the typed helpers.
#[derive(Clone)]
pub struct Compute {
    scheduler: Arc<dyn Scheduler>,
    /// Threads of a parallel tick phase, the calling thread included (at least 1).
    phase_threads: usize,
}

impl fmt::Debug for Compute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Compute")
            .field("workers", &self.scheduler.workers())
            .finish_non_exhaustive()
    }
}

impl Compute {
    /// Wraps a scheduler.
    pub fn new(scheduler: Arc<dyn Scheduler>) -> Self {
        let phase_threads = scheduler.phase_helpers() + 1;
        Compute {
            scheduler,
            phase_threads,
        }
    }

    /// Limits the threads of a parallel tick phase (`performance.threads.tick-phases`):
    /// 0 = the phase helpers plus the calling thread, 1 = the calling thread alone.
    #[must_use]
    pub fn with_phase_threads(mut self, threads: usize) -> Self {
        let all = self.scheduler.phase_helpers() + 1;
        self.phase_threads = if threads == 0 { all } else { threads.min(all) };
        self
    }

    /// Threads of a parallel tick phase, the calling thread included (at least 1).
    pub fn phase_threads(&self) -> usize {
        self.phase_threads
    }

    /// A parallel tick phase over `items`: splits them into at most
    /// [`Compute::phase_threads`] contiguous parts of at least `min_part` items and runs
    /// `job(offset, part)` for each, the first on the calling thread; returns when all are
    /// done. With one part (few items, one thread) it runs inline. Each part sees only its
    /// own items, so the result does not depend on how they were split.
    pub fn parts<T: Send>(
        &self,
        items: &mut [T],
        min_part: usize,
        job: impl Fn(usize, &mut [T]) + Sync,
    ) {
        let n = items.len();
        let parts = self.phase_threads.min(n.div_ceil(min_part.max(1))).max(1);
        if parts == 1 {
            job(0, items);
            return;
        }
        let per = n.div_ceil(parts);
        let job = &job;
        self.scope(|scope| {
            let mut chunks = items.chunks_mut(per).enumerate();
            let first = chunks.next();
            for (i, part) in chunks {
                scope.spawn(move || job(i * per, part));
            }
            if let Some((_, part)) = first {
                job(0, part);
            }
        });
    }

    /// [`Compute::parts`] over two lists of the same length, split alike: `job(offset, a,
    /// b)` sees the items of both at the same positions.
    pub fn parts_zip<A: Send, B: Send>(
        &self,
        a: &mut [A],
        b: &mut [B],
        min_part: usize,
        job: impl Fn(usize, &mut [A], &mut [B]) + Sync,
    ) {
        debug_assert_eq!(a.len(), b.len());
        let n = a.len().min(b.len());
        let (a, b) = (&mut a[..n], &mut b[..n]);
        let parts = self.phase_threads.min(n.div_ceil(min_part.max(1))).max(1);
        if parts == 1 {
            job(0, a, b);
            return;
        }
        let per = n.div_ceil(parts);
        let job = &job;
        self.scope(|scope| {
            let mut chunks = a.chunks_mut(per).zip(b.chunks_mut(per)).enumerate();
            let first = chunks.next();
            for (i, (a, b)) in chunks {
                scope.spawn(move || job(i * per, a, b));
            }
            if let Some((_, (a, b))) = first {
                job(0, a, b);
            }
        });
    }

    /// A scheduler that runs every job inline at submission, for deterministic tests.
    pub fn inline() -> Self {
        Compute::new(Arc::new(InlineScheduler))
    }

    /// The scheduler behind this handle.
    pub fn scheduler(&self) -> &dyn Scheduler {
        &*self.scheduler
    }

    /// See [`Scheduler::release_memory`].
    pub fn release_memory(&self) {
        self.scheduler.release_memory();
    }

    /// See [`Scheduler::background_waits`].
    pub fn background_waits(&self) -> bool {
        self.scheduler.background_waits()
    }

    /// Queues a background job; see [`Scheduler::spawn_background`].
    pub fn spawn_background(&self, priority: u32, job: impl FnOnce() + Send + 'static) {
        self.scheduler.spawn_background(priority, Self::boxed(job));
    }

    /// Runs `job` at once on a thread of its own at the calling thread's OS priority (inline
    /// when this scheduler runs jobs inline): rare, short work a waiting player needs. As a
    /// background job it would queue behind the others and run at the workers' lower
    /// priority, which gets almost no CPU time on a busy host. Without a thread it becomes a
    /// background job.
    pub fn spawn_prompt(&self, name: &str, job: impl FnOnce() + Send + 'static) {
        let job = Self::boxed(job);
        if self.scheduler.workers() == 0 {
            job();
            return;
        }
        let slot = Arc::new(Mutex::new(Some(job)));
        let taken = Arc::clone(&slot);
        let body: Job = Box::new(move || {
            let job = taken.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(job) = job {
                job();
            }
        });
        if let Err(e) = self.scheduler.spawn_thread(name.to_owned(), body) {
            log::debug!("Cannot start the thread {name}, running it as a background job: {e}");
            let job = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(job) = job {
                self.scheduler.spawn_background(0, job);
            }
        }
    }

    /// Queues a background job that runs plugin code; see [`Scheduler::spawn_plugin`].
    pub fn spawn_plugin(&self, priority: u32, job: impl FnOnce() + Send + 'static) {
        self.scheduler.spawn_plugin(priority, Self::boxed(job));
    }

    /// `job` as a scheduler job.
    fn boxed(job: impl FnOnce() + Send + 'static) -> Job {
        Box::new(job)
    }

    /// Runs `job(0)`, …, `job(n - 1)` on [`Compute::phase_threads`] threads (the calling
    /// thread included) and returns when all are done. The indices are handed out one by one,
    /// so uneven jobs balance out.
    pub fn for_each(&self, n: usize, job: &(dyn Fn(usize) + Sync)) {
        let workers = self.phase_threads - 1;
        if n <= 1 || workers == 0 {
            for i in 0..n {
                job(i);
            }
            return;
        }
        let next = AtomicUsize::new(0);
        let run = || {
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                job(i);
            }
        };
        self.scope(|scope| {
            for _ in 0..workers.min(n - 1) {
                scope.spawn(run);
            }
            run();
        });
    }

    /// Fork-join: jobs spawned on the scope may borrow from the caller and all of them have
    /// finished when `scope` returns. The calling thread helps with urgent jobs while it waits,
    /// so a scope never deadlocks, even with one worker. A panic in a job is re-raised here.
    pub fn scope<'env, F, T>(&self, f: F) -> T
    where
        F: for<'scope> FnOnce(&'scope Scope<'scope, 'env>) -> T,
    {
        let scope = Scope {
            compute: self,
            state: Arc::new(ScopeState::default()),
            _invariant: PhantomData,
            _env: PhantomData,
        };
        // The calling thread runs a part itself (H: a part never waits for a world).
        let result =
            panic::catch_unwind(AssertUnwindSafe(|| hybrid_handover::as_part(|| f(&scope))));
        scope.wait();
        let job_panic = scope
            .state
            .panic
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        match (result, job_panic) {
            (Err(payload), _) | (Ok(_), Some(payload)) => panic::resume_unwind(payload),
            (Ok(value), None) => value,
        }
    }
}

/// A fork-join scope; see [`Compute::scope`].
pub struct Scope<'scope, 'env: 'scope> {
    compute: &'scope Compute,
    state: Arc<ScopeState>,
    _invariant: PhantomData<&'scope mut &'scope ()>,
    _env: PhantomData<&'env mut &'env ()>,
}

impl fmt::Debug for Scope<'_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scope")
            .field("pending", &self.state.pending.load(Ordering::Relaxed))
            .finish()
    }
}

#[derive(Default)]
struct ScopeState {
    pending: AtomicUsize,
    panic: Mutex<Option<Box<dyn Any + Send>>>,
    /// Signalled when `pending` reaches zero, without a lock: in a pool without tick helpers
    /// the jobs run on workers at a lowered priority.
    done: Event,
}

impl<'scope> Scope<'scope, '_> {
    /// Runs `job` as an urgent job of this scope.
    pub fn spawn(&self, job: impl FnOnce() + Send + 'scope) {
        let job = self.wrap(job);
        self.compute.scheduler.spawn_urgent(job);
    }

    /// Wraps `job` as a job of this scope: counted, its panic kept.
    fn wrap(&self, job: impl FnOnce() + Send + 'scope) -> Job {
        self.state.pending.fetch_add(1, Ordering::AcqRel);
        let state = Arc::clone(&self.state);
        let job: Box<dyn FnOnce() + Send + 'scope> = Box::new(move || {
            if let Err(payload) =
                panic::catch_unwind(AssertUnwindSafe(|| hybrid_handover::as_part(job)))
            {
                let mut slot = state.panic.lock().unwrap_or_else(PoisonError::into_inner);
                slot.get_or_insert(payload);
            }
            if state.pending.fetch_sub(1, Ordering::AcqRel) == 1 {
                state.done.notify_all();
            }
        });
        // SAFETY: `Compute::scope` does not return (not even by unwinding) before `pending` is
        // back to zero, i.e. before this job has run to completion. Everything the job borrows
        // for `'scope` therefore outlives it, so erasing the lifetime is sound.
        unsafe { std::mem::transmute::<Box<dyn FnOnce() + Send + 'scope>, Job>(job) }
    }

    fn wait(&self) {
        let mut waiting = None;
        while self.state.pending.load(Ordering::Acquire) != 0 {
            if self.compute.scheduler.help() {
                continue;
            }
            let listener = self.state.done.listen();
            if self.state.pending.load(Ordering::Acquire) == 0 {
                break;
            }
            // An owner's wait serves the worlds it holds (H).
            waiting
                .get_or_insert_with(|| hybrid_handover::PollingWait::new(Wait::Join))
                .serve();
            // Short timeout: new urgent jobs we could help with do not signal this event.
            listener.wait(Some(Duration::from_micros(200)));
        }
    }
}

impl<'scope, 'env> Scope<'scope, 'env> {
    /// Reserves up to `want` threads for a gang of this scope ([`Scheduler::reserve_gang`]):
    /// the jobs given to [`Gang::spawn`] run at the same time, each on a thread of its own,
    /// so they may wait for each other. A gang of 0 threads runs nothing in parallel.
    pub fn gang(&self, want: usize) -> Gang<'_, 'scope, 'env> {
        Gang {
            scope: self,
            reserved: self.compute.scheduler.reserve_gang(want),
        }
    }
}

/// Threads reserved for a gang of a scope ([`Scope::gang`]); dropped unused, they are free
/// again.
pub struct Gang<'g, 'scope, 'env: 'scope> {
    scope: &'g Scope<'scope, 'env>,
    reserved: usize,
}

impl<'scope> Gang<'_, 'scope, '_> {
    /// The threads reserved.
    pub fn threads(&self) -> usize {
        self.reserved
    }

    /// Runs `jobs` (at most [`Self::threads`]) at the same time, each on a reserved thread.
    pub fn spawn(mut self, jobs: Vec<Box<dyn FnOnce() + Send + 'scope>>) {
        let jobs = jobs.into_iter().map(|job| self.scope.wrap(job)).collect();
        let reserved = std::mem::take(&mut self.reserved);
        self.scope.compute.scheduler.spawn_gang(jobs, reserved);
    }
}

impl Drop for Gang<'_, '_, '_> {
    fn drop(&mut self) {
        if self.reserved > 0 {
            self.scope
                .compute
                .scheduler
                .spawn_gang(Vec::new(), std::mem::take(&mut self.reserved));
        }
    }
}

impl fmt::Debug for Gang<'_, '_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Gang")
            .field("reserved", &self.reserved)
            .finish()
    }
}

/// Runs every job inline in submission order: deterministic, no threads (test mode).
#[derive(Debug)]
pub struct InlineScheduler;

impl Scheduler for InlineScheduler {
    fn workers(&self) -> usize {
        0
    }
    fn spawn_urgent(&self, job: Job) {
        job();
    }
    fn spawn_background(&self, _priority: u32, job: Job) {
        job();
    }
    fn help(&self) -> bool {
        false
    }
    fn spawn_thread(&self, name: String, body: Job) -> io::Result<JoinHandle<()>> {
        hybrid_platform::thread::named(name).spawn(body)
    }
    fn shutdown(&self) {}
}

mod pool;
pub use pool::ComputePool;
pub(crate) use pool::{on_lowered_worker, on_tick_helper};
