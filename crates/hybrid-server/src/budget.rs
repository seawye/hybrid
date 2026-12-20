//! The budget service: what the hardware allows, in one place (#141).
//!
//! It knows the CPU cores the server may use (cgroup quota and CPU affinity), the memory limit
//! (cgroup), and whether a tick is running. Producers of background work ask it before they
//! start a job or keep a cache:
//!
//! - The compute pool asks [`Budget::background_wait`] before every background job (chunk
//!   loading and generation, light, saving). With less than two cores ("scarce"), background
//!   jobs start only between ticks (or while the tick waits for one of them, see
//!   [`Budget::set_blocked`]), and only while the process stays below its CPU quota in the
//!   current 100 ms period, so the kernel never throttles the tick.
//! - The compute workers (one per core by default) run at a lower OS priority than the tick
//!   threads ([`Budget::worker_started`]; with two cores or more in the idle scheduling class,
//!   unless the budget is below the CPUs the process may run on): the tick wins a core whenever
//!   both want it, and generation still gets every core the tick leaves.
//! - Caches size themselves from [`Budget::cache_bytes`].
//! - Below a few hundred MiB the memory tiers ([`MemoryPlan`]) size generation and the
//!   workers smaller and start the view distance low; above them nothing changes.
//! - [`Budget::release_memory`] hands freed memory back to the system (allocator specific,
//!   registered by the binary).
//!
//! Only *when* work runs changes, never its result: the `vanilla` profile stays exact.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "statistics, timings and test data: counts and durations stay far below 2^52 and the target ranges"
)]

use hybrid_platform::time::{Duration, Instant};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use hybrid_platform as platform;
use hybrid_platform::limits::HeldMemory;
use hybrid_platform::thread::ThreadClass;

/// Below this many cores, background work runs only in the tick's spare time.
const SCARCE_CORES: f64 = 2.0;
/// [`Budget::auto_compression_level`] on weak hardware.
const CHEAP_COMPRESSION_LEVEL: i32 = 2;
/// The accounting period of the CPU quota (the kernel's default `cpu.max` period).
const PERIOD: Duration = Duration::from_millis(100);
/// What the allocator holds, in bytes; `None` where it does not tell (`hybrid memory`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AllocatorMemory {
    /// Pages in use by live blocks, with the gaps between them in partly used pages.
    pub active: Option<u64>,
    /// Freed pages kept for reuse; they go back to the system about a second after they were
    /// freed.
    pub reserve: Option<u64>,
}

/// Share of the quota background work may fill in a period before the tick's reserve.
const QUOTA_SHARE: f64 = 0.9;
/// Background work waits for a running tick at most this long.
const MAX_HOLD: Duration = Duration::from_millis(50);

const AVAILABLE_CORES: &str = "available cores";

/// The memory limit below which the tiny tier applies (the first of [`MEMORY_TIERS`]); the
/// release builds' allocator also keeps less below it (`hybrid`'s `alloc.rs`).
pub const TINY_MEMORY: u64 = 192 << 20;

/// Memory limits below which the server sizes itself smaller (#852), each with what it changes,
/// smallest first: the first tier whose limit lies above the server's applies. Without a limit
/// and from the last one up, [`MemoryPlan::NORMAL`] keeps every value. Only how much memory
/// work holds at once changes, never its result.
const MEMORY_TIERS: [(u64, MemoryPlan); 2] = [
    (
        TINY_MEMORY,
        MemoryPlan {
            tier: "tiny",
            dense_chunks: 32,
            worldgen_cache_shift: 2,
            max_workers: Some(2),
            min_unsaved_unloaded: 2 << 20,
            packet_recompression: false,
            relief_starts_low: true,
            relief_calm_margin: 5,
            min_view_distance: 2,
            release_empty_worlds: true,
        },
    ),
    (
        384 << 20,
        MemoryPlan {
            tier: "small",
            dense_chunks: 96,
            worldgen_cache_shift: 1,
            max_workers: Some(4),
            min_unsaved_unloaded: 4 << 20,
            packet_recompression: false,
            relief_starts_low: false,
            relief_calm_margin: 10,
            min_view_distance: 4,
            release_empty_worlds: true,
        },
    ),
];

/// What the memory limit allows the parts that hold the most memory per unit of work
/// ([`MEMORY_TIERS`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryPlan {
    /// The tier's name for the log.
    pub tier: &'static str,
    /// Most chunks per world whose blocks stay dense (an array per section, about 190 KiB a
    /// chunk) between the terrain step and full; further chunks generate on paletted blocks,
    /// a little slower, with the same result.
    pub dense_chunks: usize,
    /// The generators' shared caches (aquifer surface levels and statuses, carver climates;
    /// about 6 MiB per world once full) keep `1 / 2^shift` of their entries; what they drop
    /// is computed again, with the same result.
    pub worldgen_cache_shift: u32,
    /// Most compute workers for `performance.threads.compute = 0`: every worker generating
    /// keeps its own scratch (density, carvers, aquifers: about 10 MiB).
    pub max_workers: Option<usize>,
    /// Bytes of unloaded chunks waiting to be encoded per dimension from which their encode
    /// jobs run before generation, at least (1/32 of the limit above it).
    pub min_unsaved_unloaded: usize,
    /// Chunk packets are compressed again for later players
    /// (`performance.chunks.packet-recompression`): off, each job's compressor at the slow
    /// levels holds a few MiB.
    pub packet_recompression: bool,
    /// The view distance under memory pressure (`performance.overload.memory-percent`)
    /// starts at `min-view-distance` and comes back only while players are in the world: their
    /// first chunks would otherwise take more memory within seconds than the limit leaves.
    pub relief_starts_low: bool,
    /// Percentage points below `memory-percent` the memory has to stay under before memory
    /// pressure gives a chunk of view distance back: about one view step's memory. At 128 MiB
    /// a step costs about 5 MiB (4 %), so 10 points would wait for memory two steps below the
    /// share and never let the view climb to where it fits.
    pub relief_calm_margin: u8,
    /// The lowest view distance memory pressure takes a world to on weak hardware
    /// (`performance.overload.min-view-distance`).
    pub min_view_distance: u8,
    /// A world other than the spawn world frees its generator and what else it can build
    /// again (up to about 20 MiB) after a minute without players, also while players are
    /// elsewhere; a player who enters it has the generator built again ahead.
    pub release_empty_worlds: bool,
}

impl MemoryPlan {
    /// Every value as without a memory limit.
    pub const NORMAL: MemoryPlan = MemoryPlan {
        tier: "normal",
        dense_chunks: hybrid_worldgen::DENSE_CHUNKS,
        worldgen_cache_shift: 0,
        max_workers: None,
        min_unsaved_unloaded: 8 << 20,
        packet_recompression: true,
        relief_starts_low: false,
        relief_calm_margin: 10,
        min_view_distance: 4,
        release_empty_worlds: false,
    };

    /// The plan of a memory limit in bytes.
    pub fn of(memory: Option<u64>) -> MemoryPlan {
        memory
            .and_then(|limit| {
                MEMORY_TIERS
                    .iter()
                    .find(|(below, _)| limit < *below)
                    .map(|(_, plan)| *plan)
            })
            .unwrap_or(MemoryPlan::NORMAL)
    }

    /// Whether this is [`MemoryPlan::NORMAL`].
    pub fn is_normal(&self) -> bool {
        *self == MemoryPlan::NORMAL
    }
}

/// The limits the server runs under.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// CPU cores the process may use (fractional with a quota).
    pub cpu: f64,
    /// Where `cpu` comes from.
    pub cpu_source: &'static str,
    /// CPUs the process may run on (CPU affinity and cpuset), at least `cpu` rounded up.
    pub allowed_cpus: f64,
    /// Memory limit in bytes, if any.
    pub memory: Option<u64>,
    /// Where `memory` comes from.
    pub memory_source: &'static str,
}

impl Limits {
    /// The configured limits (`performance.budget`), detected where they are 0.
    pub fn detect(cpu: f64, memory_mib: u32) -> Self {
        let cores = platform::thread::cores().map_or(1, usize::from) as f64;
        let allowed = platform::limits::allowed_cpus().map_or(cores, |n| n as f64);
        let (cpu, cpu_source) = if cpu > 0.0 {
            (cpu, "performance.budget.cpu")
        } else {
            match platform::limits::cpu_quota() {
                // `available_parallelism` already rounds the quota up to whole cores.
                Some(quota) if quota <= cores => (quota, "cgroup CPU quota"),
                _ => (cores, AVAILABLE_CORES),
            }
        };
        let allowed_cpus = allowed.max(cpu.ceil());
        let (memory, memory_source) = if memory_mib > 0 {
            (
                Some(u64::from(memory_mib) << 20),
                "performance.budget.memory",
            )
        } else {
            match platform::limits::memory_limit() {
                Some((limit, source)) => (Some(limit), source),
                None => (None, "none"),
            }
        };
        Limits {
            cpu,
            cpu_source,
            allowed_cpus,
            memory,
            memory_source,
        }
    }

    /// The CPU budget is below the CPUs the process may run on (a CPU quota or
    /// `performance.budget.cpu` on a larger machine): the other cores belong to other
    /// processes, as on shared hosts and in containers.
    pub fn shares_cpus(&self) -> bool {
        self.cpu.ceil() < self.allowed_cpus
    }

    /// Network I/O threads for `performance.threads.network = 0`: one per two cores, at
    /// least 2; 1 below two cores. Connections write independently, so a crowd's traffic
    /// spreads over the cores, and the other half stays with the tick and its phases.
    pub fn default_network_threads(&self) -> usize {
        if self.cpu < SCARCE_CORES {
            1
        } else {
            ((self.cpu / 2.0).floor() as usize).max(2)
        }
    }

    /// Compute workers for `performance.threads.compute = 0`: one per core, at least one. The
    /// tick threads keep their share through the workers' lower priority
    /// (`performance.threads.compute-nice`).
    pub fn default_workers(&self) -> usize {
        (self.cpu.ceil() as usize).max(1)
    }
}

/// The budget service; shared by the server, its worlds and the compute pool.
pub struct Budget {
    limits: Limits,
    memory: MemoryPlan,
    scarce: bool,
    /// The CPU limit is a quota (not whole cores): background work is paced per period.
    paced: bool,
    /// Nice value of the compute workers.
    worker_nice: i32,
    /// The compute workers run in the idle scheduling class (`compute-idle`, not scarce).
    worker_idle: bool,
    /// A tick is running.
    in_tick: AtomicBool,
    /// When the running tick started, in nanoseconds since `epoch`.
    tick_start: AtomicU64,
    epoch: Instant,
    /// Ticks waiting for background jobs (synchronous chunk loads): those jobs must run.
    blocked: AtomicUsize,
    /// Average tick duration in nanoseconds (exponential, for the CPU reserve).
    tick_nanos: AtomicU64,
    /// Start of the current quota period and the process CPU time at its start.
    period: Mutex<(Instant, Duration)>,
    /// Wakes the compute workers when background work may run again.
    wake: OnceLock<Box<dyn Fn() + Send + Sync>>,
    /// Returns freed memory to the system (registered by the binary for its allocator).
    release: OnceLock<fn()>,
    /// Returns what the calling thread's allocator heap keeps (mimalloc: its free pages), for
    /// allocators that cannot do that for all threads at once.
    thread_release: OnceLock<fn()>,
    /// What the allocator holds (registered by the binary).
    allocator: OnceLock<fn() -> AllocatorMemory>,
    /// Gives the calling thread a heap no other thread allocates from (registered by the
    /// binary; run by idle-class compute workers, [`Budget::worker_started`]).
    worker_heap: OnceLock<fn()>,
    /// Bumped by [`Budget::release_memory`]: threads that saw an older round run
    /// `thread_release` at their next idle point ([`Budget::release_thread_memory`]).
    release_round: AtomicU64,
    /// Wake threads that sleep until work comes, so they reach their idle point.
    idle_wakers: Mutex<Vec<Box<dyn Fn() + Send + Sync>>>,
    /// Idle releases keep what is slow to build or read again ([`Budget::keep_rebuildable`]).
    keep_rebuildable: AtomicBool,
    /// Idle releases keep the program's pages ([`Budget::keep_program`]).
    keep_program: AtomicBool,
    /// [`Budget::cheap_compression`].
    cheap_compression: AtomicBool,
    /// `performance.memory.huge-pages`.
    huge_pages: huge_pages::HugePageState,
}

thread_local! {
    /// The last [`Budget::release_round`] this thread handed back.
    static RELEASED_ROUND: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

impl std::fmt::Debug for Budget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Budget")
            .field("limits", &self.limits)
            .field("scarce", &self.scarce)
            .finish_non_exhaustive()
    }
}

impl Budget {
    /// A budget for `limits` whose compute workers run at nice value `worker_nice`, and in
    /// the idle scheduling class with `worker_idle` unless the cores are scarce or shared
    /// ([`Limits::shares_cpus`]): idle-class threads lose their core to every runnable
    /// thread of the machine, and their group's share of each core shrinks with their weight,
    /// so on a busy shared host the workers would get far less than the budget.
    pub fn new(limits: Limits, worker_nice: u8, worker_idle: bool) -> Self {
        Budget {
            memory: MemoryPlan::of(limits.memory),
            worker_nice: i32::from(worker_nice),
            worker_idle: worker_idle && limits.cpu >= SCARCE_CORES && !limits.shares_cpus(),
            scarce: limits.cpu < SCARCE_CORES,
            paced: limits.cpu_source != AVAILABLE_CORES,
            limits,
            in_tick: AtomicBool::new(false),
            tick_start: AtomicU64::new(0),
            epoch: hybrid_platform::time::now(),
            blocked: AtomicUsize::new(0),
            tick_nanos: AtomicU64::new(0),
            period: Mutex::new((
                hybrid_platform::time::now(),
                platform::limits::process_cpu(),
            )),
            wake: OnceLock::new(),
            release: OnceLock::new(),
            thread_release: OnceLock::new(),
            allocator: OnceLock::new(),
            worker_heap: OnceLock::new(),
            release_round: AtomicU64::new(0),
            idle_wakers: Mutex::new(Vec::new()),
            keep_rebuildable: AtomicBool::new(false),
            keep_program: AtomicBool::new(false),
            cheap_compression: AtomicBool::new(false),
            huge_pages: huge_pages::HugePageState::default(),
        }
    }

    /// Transparent huge pages of the process (`performance.memory.huge-pages`).
    pub(crate) fn huge_pages(&self) -> &huge_pages::HugePageState {
        &self.huge_pages
    }

    /// Weak hardware with a slow core: the releases of an empty server keep what is slow to
    /// build or read again there: the world generators (seconds of a slow core at the next
    /// join) and the program's pages (read back at random from slow storage such as SD cards;
    /// the system still reclaims them when it needs the memory).
    pub fn keep_rebuildable(&self) {
        self.keep_rebuildable.store(true, Ordering::Relaxed);
    }

    /// Whether [`Budget::keep_rebuildable`] is on.
    pub fn keeps_rebuildable(&self) -> bool {
        self.keep_rebuildable.load(Ordering::Relaxed)
    }

    /// Weak hardware with `network.compression-level = "auto"`: packets get the cheaper
    /// level 2 instead of 4; a slow link still gets its slower levels, as far as this CPU
    /// compresses well ahead of the link.
    pub fn use_cheap_compression(&self) {
        self.cheap_compression.store(true, Ordering::Relaxed);
    }

    /// The level `network.compression-level = "auto"` starts from: 2 with
    /// [`Budget::use_cheap_compression`], else `default`.
    pub fn auto_compression_level(&self, default: i32) -> i32 {
        if self.cheap_compression.load(Ordering::Relaxed) {
            CHEAP_COMPRESSION_LEVEL
        } else {
            default
        }
    }

    /// A small memory tier in a cgroup that counts the program's pages: the releases of an
    /// empty server keep the program's pages. Paged out, the ticks of the empty server read
    /// most of them back at once, and they count against the server's own small limit from
    /// then on (where they counted elsewhere or not at all before).
    pub fn keep_program(&self) {
        self.keep_program.store(true, Ordering::Relaxed);
    }

    /// Whether [`Budget::release_idle_memory`] drops the program's pages.
    fn pages_out_program(&self) -> bool {
        !self.keeps_rebuildable() && !self.keep_program.load(Ordering::Relaxed)
    }

    /// The limits.
    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    /// What the memory limit allows ([`MemoryPlan`]).
    pub fn memory_plan(&self) -> &MemoryPlan {
        &self.memory
    }

    /// Compute workers for `performance.threads.compute = 0`: one per core
    /// ([`Limits::default_workers`]), at most [`MemoryPlan::max_workers`].
    pub fn default_workers(&self) -> usize {
        let workers = self.limits.default_workers();
        self.memory
            .max_workers
            .map_or(workers, |max| workers.min(max))
    }

    /// Whether the hardware is scarce (less than two cores): background work then runs only
    /// in the tick's spare time.
    pub fn scarce(&self) -> bool {
        self.scarce
    }

    /// Bytes a cache of `share` (fraction of the memory limit) may keep, between `min` and
    /// `max`; `max` without a memory limit.
    pub fn cache_bytes(&self, share: f64, min: usize, max: usize) -> usize {
        match self.limits.memory {
            Some(limit) => ((limit as f64 * share) as usize).clamp(min, max),
            None => max,
        }
    }

    /// The compute pool's wake-up for [`Budget::leave_tick`] and [`Budget::set_blocked`].
    pub(crate) fn set_wake(&self, wake: Box<dyn Fn() + Send + Sync>) {
        let _ = self.wake.set(wake);
    }

    /// Registers the allocator's way to return freed memory to the system.
    pub fn set_memory_release(&self, release: fn()) {
        let _ = self.release.set(release);
    }

    /// Registers the allocator's way to return what the calling thread keeps: then every
    /// [`Budget::release_memory`] has each thread run it once at its next idle point.
    pub fn set_thread_memory_release(&self, release: fn()) {
        let _ = self.thread_release.set(release);
    }

    /// Registers the allocator's way to give a thread a heap of its own
    /// ([`crate::ServerBuilder::worker_heap`]).
    pub fn set_worker_heap(&self, heap: fn()) {
        let _ = self.worker_heap.set(heap);
    }

    /// Registers the allocator's way to tell what it holds.
    pub fn set_allocator_memory(&self, memory: fn() -> AllocatorMemory) {
        let _ = self.allocator.set(memory);
    }

    /// What the allocator holds, as far as it tells.
    pub fn allocator_memory(&self) -> AllocatorMemory {
        self.allocator
            .get()
            .map_or_else(AllocatorMemory::default, |memory| memory())
    }

    /// The per-thread release ([`Budget::set_thread_memory_release`]).
    pub fn thread_release(&self) -> Option<fn()> {
        self.thread_release.get().copied()
    }

    /// Registers a wake-up for threads that sleep until work comes (they then call
    /// [`Budget::release_thread_memory`] and sleep again).
    pub fn add_idle_waker(&self, wake: Box<dyn Fn() + Send + Sync>) {
        self.idle_wakers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(wake);
    }

    /// Returns freed memory to the system, if the allocator supports it. With a per-thread
    /// release ([`Budget::set_thread_memory_release`]) every thread hands back its part too.
    pub fn release_memory(&self) {
        if let Some(release) = self.release.get() {
            release();
        }
        if self.thread_release.get().is_some() {
            let round = self.release_round.fetch_add(1, Ordering::Relaxed) + 1;
            RELEASED_ROUND.set(round);
            for wake in self
                .idle_wakers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
            {
                wake();
            }
        }
    }

    /// Called by long-lived threads where they are idle (before they sleep, between ticks):
    /// hands back what this thread's allocator heap keeps, once per [`Budget::release_memory`].
    /// Otherwise one atomic load.
    #[inline]
    pub fn release_thread_memory(&self) {
        if self.thread_release_due()
            && let Some(release) = self.thread_release.get()
        {
            RELEASED_ROUND.set(self.release_round.load(Ordering::Relaxed));
            release_thread_caches();
            release();
        }
    }

    /// Whether [`Budget::release_thread_memory`] would hand back memory on this thread.
    #[inline]
    pub fn thread_release_due(&self) -> bool {
        let round = self.release_round.load(Ordering::Relaxed);
        round != 0 && RELEASED_ROUND.get() != round
    }

    /// [`Budget::release_memory`] for a server nobody plays on: the program's own code and
    /// constant tables leave memory as well. The system reads them from the program file
    /// again when they are used, so this is not for a busy server. Not with
    /// [`Budget::keep_rebuildable`] or [`Budget::keep_program`].
    pub fn release_idle_memory(&self) {
        self.release_memory();
        if self.pages_out_program() {
            platform::limits::page_out_program();
        }
    }

    /// A tick starts.
    pub fn enter_tick(&self) {
        self.tick_start
            .store(self.nanos_since_epoch(), Ordering::Relaxed);
        self.in_tick.store(true, Ordering::Release);
    }

    /// The tick ended after `nanos`.
    pub fn leave_tick(&self, nanos: u64) {
        let avg = self.tick_nanos.load(Ordering::Relaxed);
        self.tick_nanos
            .store(avg - avg / 8 + nanos / 8, Ordering::Relaxed);
        self.in_tick.store(false, Ordering::Release);
        if self.scarce {
            self.wake();
        }
    }

    /// The tick waits for background jobs (`true`) or stops waiting (`false`): while it waits,
    /// background work runs even during the tick.
    pub fn set_blocked(&self, blocked: bool) {
        if blocked {
            self.blocked.fetch_add(1, Ordering::AcqRel);
            if self.scarce {
                self.wake();
            }
        } else {
            self.blocked.fetch_sub(1, Ordering::AcqRel);
        }
    }

    fn nanos_since_epoch(&self) -> u64 {
        u64::try_from(self.epoch.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }

    fn wake(&self) {
        if let Some(wake) = self.wake.get() {
            wake();
        }
    }

    /// Whether a compute worker may start a background job now: `None` if it may, else how
    /// long to wait at most before asking again (a wake-up may come earlier).
    pub(crate) fn background_wait(&self) -> Option<Duration> {
        if !self.scarce || self.blocked.load(Ordering::Acquire) > 0 {
            return None;
        }
        if self.in_tick.load(Ordering::Acquire) {
            // The end of the tick wakes the workers. A tick that runs long may be waiting for
            // background work somewhere: it is held back at most `MAX_HOLD`.
            let running = self
                .nanos_since_epoch()
                .saturating_sub(self.tick_start.load(Ordering::Relaxed));
            let left = MAX_HOLD.saturating_sub(Duration::from_nanos(running));
            if !left.is_zero() {
                return Some(left);
            }
        }
        if !self.paced {
            return None;
        }
        // Keep the process below its quota in this period, with the tick's reserve.
        let now = hybrid_platform::time::now();
        let cpu = platform::limits::process_cpu();
        let mut period = self.period.lock().unwrap_or_else(PoisonError::into_inner);
        let elapsed = now.duration_since(period.0);
        if elapsed >= PERIOD {
            *period = (now, cpu);
            return None;
        }
        let used = cpu.saturating_sub(period.1);
        let reserve = Duration::from_nanos(self.tick_nanos.load(Ordering::Relaxed) * 2);
        let allowed = PERIOD
            .mul_f64(self.limits.cpu * QUOTA_SHARE)
            .saturating_sub(reserve);
        if used < allowed {
            None
        } else {
            Some(PERIOD.saturating_sub(elapsed))
        }
    }

    /// Whether the compute workers run below the normal priority (`compute-nice`,
    /// `compute-idle`): plugin code then runs on threads of its own ([`ComputePool`]'s plugin
    /// threads).
    ///
    /// [`ComputePool`]: crate::compute::ComputePool
    pub(crate) fn lowers_workers(&self) -> bool {
        platform::thread::CLASSES && (self.worker_nice > 0 || self.worker_idle)
    }

    /// Called by every compute worker when it starts: lower OS priority, so the tick threads
    /// win the core whenever both want it. In the idle class it also takes a heap of its own
    /// ([`Budget::set_worker_heap`]): an idle-class worker preempted while it holds a lock of
    /// the allocator may not get a core again for hundreds of milliseconds, and a tick thread
    /// that allocated from the same heap waited that long.
    pub(crate) fn worker_started(&self) {
        if self.worker_idle
            && let Some(heap) = self.worker_heap.get()
        {
            heap();
        }
        if self.worker_nice > 0 {
            lower_thread_priority(self.worker_nice);
        }
        if self.worker_idle
            && let Err(e) = platform::thread::set_class(ThreadClass::Idle)
        {
            log::debug!("Compute worker scheduling class unchanged: {e}");
        }
    }

    /// One line for the log.
    pub fn describe(&self) -> String {
        let memory = match self.limits.memory {
            Some(bytes) => format!("{} MiB ({})", bytes >> 20, self.limits.memory_source),
            None => "no memory limit".to_owned(),
        };
        let tier = if self.memory.is_normal() {
            String::new()
        } else {
            format!(" ({} memory tier)", self.memory.tier)
        };
        format!(
            "{:.2} CPU cores ({}), {memory}{tier}{}",
            self.limits.cpu,
            self.limits.cpu_source,
            if self.scarce {
                "; background work runs between ticks"
            } else {
                ""
            }
        )
    }
}

/// The memory the server holds itself as its memory limit counts it: with a cgroup memory
/// limit what the cgroup holds besides droppable file pages, on WebAssembly the live heap (the
/// budget there is the linear memory's maximum less the code, data and thread stacks), else
/// the process's own resident memory without file pages. Linux reports the process's counters
/// per CPU and approximately (on hosts with many CPUs tens of MiB too high), the cgroup's
/// exactly.
pub(crate) fn held_memory() -> Option<HeldMemory> {
    platform::limits::limited_memory().or_else(|| {
        let own = hybrid_platform::embed::allocated_memory().or_else(|| {
            let process = hybrid_platform::limits::process();
            process.owned.or(process.rss)
        })?;
        Some(HeldMemory { own, mapped: 0 })
    })
}

/// Lowers the calling thread's scheduling priority (raising the nice value needs no rights).
fn lower_thread_priority(nice: i32) {
    if let Err(e) = platform::thread::set_class(ThreadClass::Nice(nice)) {
        // Not allowed here (a sandbox or seccomp filter): the worker keeps the default priority.
        log::debug!("Compute worker priority unchanged: {e}");
    }
}

mod huge_pages;
pub use huge_pages::{HUGE_PAGES_MIN_MEMORY, huge_pages_off_at_start};

/// Frees what the calling thread keeps for compression (packet, cold chunk and storage
/// contexts, a few hundred KiB to a few MiB each); the next use makes them again, which costs
/// far less than the work it serves. Runs with every per-thread release
/// ([`Budget::release_thread_memory`]).
pub(crate) fn release_thread_caches() {
    hybrid_protocol::compress::release_thread_compressors();
    hybrid_chunk::cold::release_thread_contexts();
    hybrid_storage::compression::release_thread_contexts();
}

/// Has the storage IO threads and the file writer thread hand back what they keep with every
/// [`Budget::release_memory`] ([`Budget::release_thread_memory`]).
pub(crate) fn hook_storage_threads(
    budget: &Arc<Budget>,
    io: &hybrid_storage::service::IoPool,
    writer: &hybrid_storage::writer::FileWriter,
) {
    let Some(release) = budget.thread_release() else {
        return;
    };
    // Weak: the budget keeps the pool's idle waker (a pool handle), so a strong reference
    // from the pool's hook would keep the pool, its threads and the budget alive for good.
    let hook = Arc::downgrade(budget);
    io.set_idle_hook(Box::new(move || {
        if let Some(budget) = hook.upgrade() {
            budget.release_thread_memory();
        }
    }));
    let wake = io.clone();
    budget.add_idle_waker(Box::new(move || wake.wake_idle()));
    let writer = writer.clone();
    budget.add_idle_waker(Box::new(move || {
        writer.submit(move || {
            release_thread_caches();
            release();
        });
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits(cpu: f64, memory: Option<u64>) -> Limits {
        Limits {
            cpu,
            cpu_source: "test",
            allowed_cpus: cpu.ceil(),
            memory,
            memory_source: "test",
        }
    }

    #[test]
    fn memory_tiers() {
        // Without a limit and from the largest tier up every value stays as it was.
        for memory in [
            None,
            Some(384 << 20),
            Some(512 << 20),
            Some(1 << 30),
            Some(64 << 30),
        ] {
            assert_eq!(MemoryPlan::of(memory), MemoryPlan::NORMAL);
        }
        assert_eq!(
            MemoryPlan::NORMAL.dense_chunks,
            hybrid_worldgen::DENSE_CHUNKS
        );
        assert_eq!(MemoryPlan::NORMAL.min_unsaved_unloaded, 8 << 20);
        assert_eq!(MemoryPlan::of(Some(383 << 20)).tier, "small");
        assert_eq!(MemoryPlan::of(Some(256 << 20)).tier, "small");
        assert_eq!(MemoryPlan::of(Some(191 << 20)).tier, "tiny");
        assert_eq!(MemoryPlan::of(Some(128 << 20)).tier, "tiny");
        assert!(MemoryPlan::of(Some(128 << 20)).relief_starts_low);
        assert_eq!(MemoryPlan::of(Some(128 << 20)).min_view_distance, 2);
        assert!(MemoryPlan::of(Some(256 << 20)).release_empty_worlds);
        assert!(!MemoryPlan::of(None).release_empty_worlds);
        assert_eq!(MEMORY_TIERS[0].0, TINY_MEMORY);
        // Smaller limits never allow more.
        let mut plans: Vec<MemoryPlan> = MEMORY_TIERS.iter().map(|(_, plan)| *plan).collect();
        plans.push(MemoryPlan::NORMAL);
        for pair in plans.windows(2) {
            let (small, large) = (pair[0], pair[1]);
            assert!(small.dense_chunks <= large.dense_chunks);
            assert!(small.min_unsaved_unloaded <= large.min_unsaved_unloaded);
            let most = |v: Option<usize>| v.unwrap_or(usize::MAX);
            assert!(most(small.max_workers) <= most(large.max_workers));
        }
        assert!(MEMORY_TIERS.windows(2).all(|t| t[0].0 < t[1].0));
    }

    #[test]
    fn workers_follow_the_memory_tier() {
        for memory in [None, Some(1 << 30)] {
            assert_eq!(
                Budget::new(limits(8.0, memory), 0, false).default_workers(),
                8
            );
        }
        let budget = Budget::new(limits(8.0, Some(128 << 20)), 0, false);
        assert_eq!(budget.default_workers(), 2);
        assert_eq!(
            Budget::new(limits(1.0, Some(128 << 20)), 0, false).default_workers(),
            1
        );
    }

    /// Idle-class workers on a shared machine got about 20 % fewer cores than their budget
    /// under host load: with a budget below the CPUs the process may run on, they keep the
    /// normal class (and `compute-nice`).
    #[test]
    fn workers_keep_the_normal_class_on_shared_cpus() {
        let alone = limits(2.0, None);
        let shared = Limits {
            allowed_cpus: 8.0,
            ..alone
        };
        assert!(!alone.shares_cpus());
        assert!(shared.shares_cpus());
        assert!(Budget::new(alone, 10, true).worker_idle);
        assert!(!Budget::new(shared, 10, true).worker_idle);
        assert_eq!(Budget::new(shared, 10, true).worker_nice, 10);
        assert!(!Budget::new(limits(1.0, None), 10, true).worker_idle);
        let fractional = Limits {
            cpu: 2.5,
            allowed_cpus: 3.0,
            ..alone
        };
        assert!(!fractional.shares_cpus());
    }

    /// Without a limit and under a generous one the empty server pages out its program (about
    /// 30 MiB of code); only a small tier in a cgroup keeps it.
    #[test]
    fn idle_release_pages_out_the_program_unless_kept() {
        for memory in [None, Some(1 << 30)] {
            assert!(Budget::new(limits(8.0, memory), 0, false).pages_out_program());
        }
        let small = Budget::new(limits(8.0, Some(128 << 20)), 0, false);
        small.keep_program();
        assert!(!small.pages_out_program());
        let slow = Budget::new(limits(8.0, None), 0, false);
        slow.keep_rebuildable();
        assert!(!slow.pages_out_program());
    }
}
