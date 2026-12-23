//! The chunk runtime of one world (architecture 9.2): chunk map, tickets and levels, the chunk
//! scheduler, block access and saving. Sending chunks to players is the game's
//! (`hybrid_game::player::chunks`); players keep their chunks loaded with tickets
//! ([`Chunks::player_ticket_level`]).
//!
//! [`Chunks`] owns the full chunks and everything the game observes: tickets and levels,
//! visibility, ticking, block and light changes, saving. The chunks below full, their loading
//! and generation and the light updates belong to the chunk system ([`system`]), which the
//! world runs at fixed points of its tick with itself as the system's port
//! ([`system::LivePort`]); a chunk changes owner when it becomes full and when it unloads.
//!
//! [`Chunks`] is owned by the world's thread. Everything slow runs as background jobs on the
//! [`Executor`] (the compute pool): decoding and encoding chunk records with the world's
//! [`ChunkCodec`], generation steps through `chunk-generator`, light through `light-engine`.
//! Jobs get snapshots (`Arc<ProtoChunk>`, sections are `Arc`s too) and send their results back
//! over a channel; [`Chunks::tick`] applies them on the world thread. A live (full) chunk is
//! changed only by the world thread, copy-on-write if a job still holds a snapshot.
//!
//! Records are read and written through the asynchronous `chunk-storage` slot
//! ([`ChunkStore`], #47): requests carry a token, results arrive in this world's inbox. The
//! store answers a load of a chunk whose save is still queued from the pending save
//! (read-your-writes); only the short window while a snapshot is encoded is covered here.
//!
//! Saving runs in rounds ([`Chunks::start_save_round`]): the changed chunks are captured after
//! the world tick from the tick's remaining time ([`Chunks::autosave_step`]), at least
//! `min_chunks_per_tick` per tick, encoded on the pool in jobs of about 1 ms, and committed once
//! all are submitted. Chunks that unload are saved at once and committed within the commit
//! interval. A chunk's owner captures it; from then on its snapshot belongs to the save pipeline
//! ([`save_pipeline`]: encoding, submitting, commits) until the store took its records.
//!
//! Scheduling follows Vanilla's generation pyramid: a chunk's level decides the status it must
//! reach; a step runs once every chunk in its requirement radius has the required status.
//! Tickets reach only the levels the game reads ([`MAX_TICKET_LEVEL`]); a chunk with a ticket
//! that must still be generated gets a generation ticket, whose levels up to [`MAX_LEVEL`] keep
//! the chunks its steps need. Those are loaded only once a step asks for them, so already
//! generated terrain keeps no pyramid in memory (#47 D3). Chunks waiting for a neighbour are parked on it and checked again only when it makes
//! progress. Steps with a block write radius (features) take their neighbours exclusively;
//! light results combine by maximum and need no exclusive access.
//!
//! Between ticks the owner may call [`Chunks::pump`] when the runtime's waker
//! ([`Chunks::set_waker`]) reports finished jobs: it applies them and starts the next steps right
//! away instead of at the next tick, so the workers never wait for the tick. Everything that
//! changes the live world (chunks becoming full, tickets, unloading) still happens in
//! [`Chunks::tick`].
//!
//! Full chunks carry their scheduled block and fluid ticks in the world's [`LevelTicks`] while
//! they are live; they go back into the chunk when it is saved or unloaded. Simulation tickets
//! (Vanilla's `SimulationChunkTracker`) decide which chunks tick.
mod cold;
mod finished;
mod guard;
mod holders;
mod idle;
#[cfg(test)]
mod left_out_tests;
pub mod levels;
mod light_change;
mod order;
mod port;
mod promote;
mod random_ticking;
mod ready;
#[cfg(test)]
mod refused_tests;
mod revisits;
mod save;
mod save_pipeline;
mod scheduled;
mod settings;
pub mod simulation;
mod spawn_counter;
#[cfg(test)]
mod stall_tests;
#[cfg(test)]
mod step_tests;
mod system;
#[cfg(test)]
mod ticking_area_tests;
mod view;
mod waste;
pub use view::ChunkView;
use view::full_blocks_in;
pub use waste::{ChunkWaste, RELOAD_WINDOW_TICKS};
mod access;
mod admission;
mod checkpoint;
pub use admission::{AdmissionKind, AdmissionResult, AdmissionStats, ChunkAdmission};
mod completion;
mod reads;
mod stored;
mod stored_status;
mod tickets;

use std::collections::VecDeque;

use cold::{Slot, ThawLog};
use holders::Holders;
use hybrid_platform::time::Duration;
pub use light_change::LightChange;
use order::{NOT_URGENT, job_priority};
pub use reads::{LoadWait, load_now};
pub use ready::ReadyChanges;
pub use save_pipeline::SaveFence;
pub use settings::{ChunkSettings, PREGEN_GROUP_SIDE, PlayerArea, SaveSettings};
use std::fmt;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
pub use stored_status::{StoredStatus, StoredStatuses};
pub use system::GroupStats;

use hybrid_platform::thread::mailbox;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use hybrid_base::hash::{FxHashMap, FxHashSet};
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::slots::{
    ChunkCodec, ChunkGenerator, ChunkStore, Completion, CompletionTarget, Decoded, DimensionId,
    LightEngine, StoreResult, WorldInfo,
};
use hybrid_chunk::{BlockStateId, ChunkStatus, ColdPacking, ProtoChunk, SectionSummary};

pub use levels::{
    BLOCK_TICKING_LEVEL, ENTITY_TICKING_LEVEL, FULL_LEVEL, LevelChange, MAX_LEVEL,
    MAX_TICKET_LEVEL, TicketArea, TicketLevels, TicketShape, required_status,
};
use levels::{generation_ticket_level, visibility_of_level};

use simulation::SimulationLevels;

/// How long a synchronous load ([`Chunks::run_blocking`]) waits without any progress (no job
/// finished, none dispatched, none run by the waiting thread) before it fails with an error:
/// well below the watchdog's limit, so a lost job shows as a failed load instead of a hang.
const STALL_LIMIT: Duration = Duration::from_secs(20);

/// The source level of a player in the natural spawn counter: `FixedPlayerDistanceChunkTracker`
/// keeps chunks up to 8 from a player, the simulation map keeps levels below 33.
const SPAWN_COUNTER_SOURCE: u8 = 33 - 9;

use crate::ticks::LevelTicks;

/// Most focus points a world orders its chunk work by ([`Chunks::set_focus`]).
pub const MAX_FOCUS: usize = 16;

/// Runs background jobs; the server's compute pool, or inline in tests.
pub trait Executor: Send + Sync {
    /// Queues a job; lower `priority` runs first.
    fn spawn(&self, priority: u32, job: Box<dyn FnOnce() + Send>);

    /// Queues a job a player waits for: a step or load of a chunk in an urgent area
    /// ([`Chunks::set_urgent`]: a join's spawn, a traveller's destination). An executor whose
    /// workers run below the tick threads' OS priority may also run it at the normal priority,
    /// so it does not wait for cores that other processes keep busy.
    fn spawn_awaited(&self, priority: u32, job: Box<dyn FnOnce() + Send>) {
        self.spawn(priority, job);
    }

    /// The owner thread starts (`true`) or stops (`false`) waiting for jobs (a synchronous
    /// load): an executor that holds background work back during ticks must run it now.
    fn blocked(&self, _blocked: bool) {}

    /// Runs one queued job that no worker has started yet on the calling thread, which waits
    /// for jobs ([`Executor::blocked`]): a waiting owner never depends on workers of a lower
    /// priority getting a core. `false` when there is none.
    fn help(&self) -> bool {
        false
    }

    /// How many jobs run at once (the workers): the chunk system bundles the generation steps
    /// of an area into one job only while at least this many are queued or running, so no
    /// worker waits for a bundle another one works through.
    fn parallelism(&self) -> usize {
        1
    }
}

/// The key of the chunk jobs of the world with these slots ([`hybrid_handover::as_job`]):
/// a synchronous load of the world declines only the calls of the generator code in these jobs;
/// generator code of other worlds' jobs waits for it. The address of the world's record store,
/// its own (worlds share their executor).
pub(crate) fn jobs_key(slots: &ChunkSlots) -> u64 {
    u64::try_from(Arc::as_ptr(&slots.store).cast::<()>().addr()).unwrap_or(u64::MAX)
}

/// Runs every job at once on the calling thread (deterministic tests, `World::headless`).
#[derive(Debug, Default)]
pub struct InlineExecutor;

impl Executor for InlineExecutor {
    fn spawn(&self, _: u32, job: Box<dyn FnOnce() + Send>) {
        job();
    }
}

/// Called from a worker when a job of the runtime finished and no wake is pending; the owner
/// then calls [`Chunks::pump`] on its thread. Must not block.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// The pending-wake flag and the owner's waker, shared with the jobs.
#[derive(Default)]
struct WakeState {
    pending: AtomicBool,
    waker: OnceLock<Waker>,
}

/// The jobs' end of the result channel: sends and wakes the owner once per pump.
#[derive(Clone)]
struct DoneSender {
    /// A mailbox: the world thread waits in it during synchronous loads, and the workers (at
    /// the idle priority) that send must not hold a lock it takes.
    tx: mailbox::Sender<Done>,
    wake: Arc<WakeState>,
}

impl WakeState {
    /// Wakes the owner unless a wake is already pending.
    fn wake(&self) {
        if let Some(waker) = self.waker.get()
            && !self.pending.swap(true, Ordering::AcqRel)
        {
            waker();
        }
    }
}

impl DoneSender {
    fn send(&self, done: impl Into<Done>) {
        // A dropped runtime does not want results any more.
        if self.tx.send(done.into()).is_ok() {
            self.wake.wake();
        }
    }
}

/// The slots one world's chunks run on.
#[derive(Clone)]
pub struct ChunkSlots {
    /// `chunk-storage`: the record store of this dimension.
    pub store: Arc<dyn ChunkStore>,
    /// Turns this world's records into chunks and back.
    pub codec: Arc<dyn ChunkCodec>,
    /// `chunk-generator`.
    pub generator: Arc<dyn ChunkGenerator>,
    /// `light-engine`.
    pub light: Arc<dyn LightEngine>,
    /// Where jobs run.
    pub executor: Arc<dyn Executor>,
}

impl fmt::Debug for ChunkSlots {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChunkSlots").finish_non_exhaustive()
    }
}

/// Receives the save round's result once its commit finishes.
pub type SavedCallback = Box<dyn FnOnce(bool) + Send + Sync>;

/// A ticket keeping chunks loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TicketId(u64);

/// A full chunk of the world: live, or waiting for its level to ask for a full chunk
/// ([`Holder::unpromoted`]). The chunks below full belong to the chunk system
/// ([`system::ProtoHolder`]).
#[derive(Debug, Default)]
struct Holder {
    /// The chunk; packed while it is cold (#298).
    chunk: Slot,
    level: u8,
    /// Blocks (everything but entities) changed since the last save; set through
    /// [`Holder::touch`].
    dirty: bool,
    /// Entities changed since the last save; set through [`Holder::touch_entities`].
    entities_dirty: bool,
    /// The chunk has an entities record in the store (an empty list deletes it).
    entities_stored: bool,
    /// The stored entities were upgraded by the data fixers when the chunk loaded. Like
    /// Vanilla, which reads an entities record only once its chunk is visible, the upgraded
    /// record is written once the game writes the chunk's entities back
    /// ([`Chunks::set_stored_entities`]), not for a chunk whose entities never load.
    entities_upgraded: bool,
    /// A player was sent the chunk since it was loaded ([`Chunks::note_sent`]).
    sent: bool,
    /// The POI changed since the last save; set through [`Holder::touch_poi`].
    poi_dirty: bool,
    /// Tick from which an unneeded chunk may be unloaded.
    unload_at: Option<u64>,
    /// The chunk's stored entities are live (`ChunkLoadStatus.LOADED`); set by the entity
    /// storage at the end of the level tick, required for scheduled ticks.
    entities_loaded: bool,
    /// Inhabited ticks (`incrementInhabitedTime`) not yet folded into the shared chunk: they
    /// are written into it when the chunk is saved, so counting never copies a chunk.
    inhabited: i64,
    /// Mirrors `Chunks::visibility` containing this position (the chunk is accessible), so
    /// [`Chunks::accessible_block`] needs one map lookup.
    accessible: bool,
    /// The tick from which the chunk counts as cold (#298): it became cold or was unpacked.
    warm_since: u64,
    /// A job packs the chunk.
    packing: bool,
    /// How many of the eight chunks around it have a holder; kept by [`Holders::insert`] and
    /// [`Holders::remove`], so [`neighbours_full`] needs no neighbour lookups.
    neighbours: u8,
    /// The last purge a tracked read of the chunk ran in ([`Holders::stamp`], #432).
    read: holders::ReadStamp,
    /// A stored full chunk loaded while its level asks for less: Vanilla keeps it a proto chunk
    /// until its level asks for a full chunk (the FULL step, `protoChunkToFullChunk`), and only
    /// then its block entities, ticks and post-processing go live (#499). [`Chunks::promote`]
    /// runs then.
    unpromoted: bool,
}

impl Holder {
    /// Marks the chunk changed; the first change since the last save queues it for the next
    /// save round.
    fn touch(&mut self, pos: ChunkPos, changed: &mut Vec<ChunkPos>) {
        if !self.dirty {
            if !self.entities_dirty && !self.poi_dirty {
                changed.push(pos);
            }
            self.dirty = true;
        }
    }

    /// Marks the chunk's entities changed, like [`Holder::touch`].
    fn touch_entities(&mut self, pos: ChunkPos, changed: &mut Vec<ChunkPos>) {
        if !self.entities_dirty {
            if !self.dirty && !self.poi_dirty {
                changed.push(pos);
            }
            self.entities_dirty = true;
        }
    }

    /// Marks the chunk's POI changed, like [`Holder::touch`].
    fn touch_poi(&mut self, pos: ChunkPos, changed: &mut Vec<ChunkPos>) {
        if !self.poi_dirty {
            if !self.dirty && !self.entities_dirty {
                changed.push(pos);
            }
            self.poi_dirty = true;
        }
    }

    /// Whether anything is unsaved.
    fn unsaved(&self) -> bool {
        self.dirty || self.entities_dirty || self.poi_dirty
    }
}

/// A full chunk taken by [`Chunks::checkpoint`]: the shared chunk and what a save writes into it.
#[derive(Debug)]
pub struct CheckpointChunk {
    chunk: Arc<ProtoChunk>,
    block_ticks: Vec<hybrid_chunk::slots::SavedTick>,
    fluid_ticks: Vec<hybrid_chunk::slots::SavedTick>,
    inhabited_time: i64,
    last_update: i64,
}

impl CheckpointChunk {
    /// The chunk as a save writes it (packed blocks, scheduled ticks relative to the
    /// checkpoint); copies the shared chunk, so call it off the world thread.
    pub fn into_chunk(self) -> Arc<ProtoChunk> {
        let mut shared = self.chunk;
        let chunk = Arc::make_mut(&mut shared);
        if chunk.chunk.is_dense() {
            chunk.chunk.pack_blocks();
        }
        chunk.block_ticks = self.block_ticks;
        chunk.fluid_ticks = self.fluid_ticks;
        chunk.inhabited_time = self.inhabited_time;
        chunk.last_update = self.last_update;
        shared
    }
}

/// A chunk captured for a reader on another thread ([`Chunks::capture_for_reader`]).
pub enum ChunkCapture {
    /// A full chunk in memory as it is now; [`CheckpointChunk::into_chunk`] completes it.
    Live(CheckpointChunk),
    /// A chunk that is not full in memory: its record, read from the store where the capture
    /// is completed.
    Stored {
        store: Arc<dyn ChunkStore>,
        codec: Arc<dyn ChunkCodec>,
        dimension: DimensionId,
        pos: ChunkPos,
    },
}

impl fmt::Debug for ChunkCapture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChunkCapture::Live(live) => f.debug_tuple("Live").field(&live.chunk.pos).finish(),
            ChunkCapture::Stored { pos, .. } => f.debug_tuple("Stored").field(pos).finish(),
        }
    }
}

/// What the world thread let go and a job frees ([`Chunks::free_dead`]).
#[derive(Default)]
struct Dead {
    chunks: Vec<Arc<ProtoChunk>>,
    other: Vec<Box<dyn Send + Sync>>,
}

impl Dead {
    /// A chunk version the world thread lets go: kept for the job if this is the last
    /// reference (a shared one only loses a count, and must not stay shared: a writer would
    /// copy it).
    fn chunk(&mut self, chunk: Arc<ProtoChunk>) {
        if Arc::strong_count(&chunk) == 1 {
            self.chunks.push(chunk);
        }
    }
}

/// A chunk captured for saving and the records to write.
#[derive(Clone)]
struct Snapshot {
    chunk: Arc<ProtoChunk>,
    /// Write the chunk record.
    blocks: bool,
    /// Write the entities record (delete it if the list is empty).
    entities: bool,
    /// Write the POI record (delete it if there is none).
    poi: bool,
}

/// The stored entities and POI of a loaded chunk.
pub(super) type LoadedRecords = (
    io::Result<Option<Decoded<Vec<Arc<[u8]>>>>>,
    io::Result<Option<Decoded<Option<Arc<[u8]>>>>>,
);

/// A chunk read between ticks with its stored entities, waiting for the next tick.
pub(super) type LoadedChunk = (ChunkPos, Decoded<Box<ProtoChunk>>, LoadedRecords);

/// A finished background job.
enum Done {
    /// A job of the chunk system.
    System(system::SystemDone),
    /// A cold chunk was packed (`None`: too little to gain), from `chunk` as it was.
    Packed {
        chunk: Arc<ProtoChunk>,
        packing: Option<ColdPacking>,
    },
    /// An encode job submitted its records.
    Encoded {
        /// Captured for the save round.
        round: bool,
        chunks: Vec<Snapshot>,
        errors: Vec<(ChunkPos, io::Error)>,
        /// The streams of each chunk that could not be encoded.
        failed: Vec<Snapshot>,
    },
}

impl From<system::SystemDone> for Done {
    fn from(done: system::SystemDone) -> Self {
        Done::System(done)
    }
}

/// The chunk runtime of one world.
pub struct Chunks {
    info: WorldInfo,
    settings: ChunkSettings,
    slots: ChunkSlots,
    holders: Holders,
    /// Levels of the tickets, up to [`MAX_TICKET_LEVEL`].
    levels: TicketLevels,
    tickets: FxHashMap<TicketId, (ChunkPos, u8, TicketShape, tickets::Source)>,
    /// Only the pregeneration tickets, including the steps their full chunks depend on.
    /// This index never changes a chunk's level or keeps one loaded.
    pregen: TicketLevels,
    /// The chunks of the players' load tickets, one entry per ticket.
    player_centers: Vec<ChunkPos>,
    /// While a pregeneration runs: the ticks a chunk that leaves the loaded levels waits before
    /// it unloads while no player ticket is in the world ([`Chunks::set_pregen_hold`]).
    pregen_hold: Option<u64>,
    /// Whether plugins' chunk requests are open ([`Chunks::set_requests_open`]).
    requests_open: bool,
    /// Unified per-world chunk admission controller shared by plugins and pregeneration.
    admission: ChunkAdmission,
    /// While they are open (and one unload delay after) and no player ticket is in the world:
    /// how long the chunks they release are held.
    revisits: revisits::Revisits,
    /// The shape of the players' load tickets ([`ChunkSettings::player_area`] at the view
    /// and simulation distance).
    player_shape: TicketShape,
    /// The shape of the lead tickets ahead of fast players: the circle without the
    /// simulation distance's square ([`Chunks::add_lead_ticket`]).
    lead_shape: TicketShape,
    /// Levels of the generation tickets, up to [`MAX_LEVEL`]; a chunk's level is the lower of both.
    generation: TicketLevels,
    /// The generation ticket of each chunk with a ticket that is being generated.
    generation_tickets: FxHashMap<ChunkPos, u8>,
    next_ticket: u64,
    level_changes: Vec<LevelChange>,
    /// What runs while no job is in flight ([`idle`]).
    idle: idle::Idle,
    /// The chunks below full: loading, generation and light ([`system`]). Taken out while it
    /// runs with the world as its [`system::LivePort`].
    system: Option<Box<system::ChunkSystem>>,
    done_tx: DoneSender,
    done_rx: Mutex<mailbox::Receiver<Done>>,
    /// This world's inbox for store results (of the chunk system's loads and of saves).
    inbox: Mutex<Receiver<Completion>>,
    /// Encoding, submitting and committing saves.
    save: save_pipeline::SavePipeline,
    /// Chunks changed since they were last captured, in change order.
    changed: Vec<ChunkPos>,
    /// Chunk versions the world thread replaced or let go, freed by a job
    /// ([`Chunks::free_dead`]): freeing them is no work for the world thread.
    dead: Dead,
    unload_candidates: FxHashSet<ChunkPos>,
    /// Changed blocks whose light is still to update, per chunk ([`system::LivePort::relight_queue`]).
    relight: FxHashMap<ChunkPos, Vec<BlockPos>>,
    /// Sections whose sky and block light changed, per full chunk.
    light_changes: FxHashMap<ChunkPos, LightChange>,
    /// The last [`LightChange::stamp`] given out.
    light_stamp: u64,
    block_changes: Vec<BlockPos>,
    tick: u64,
    /// Simulation tickets and their levels.
    simulation: SimulationLevels,
    simulation_tickets: FxHashMap<TicketId, (ChunkPos, u8)>,
    /// `DistanceManager.naturalSpawnChunkCounter`: the chunks near a player, as levels
    /// shifted by [`SPAWN_COUNTER_SOURCE`] (same propagation and map, so the same order).
    spawn_counter: SimulationLevels,
    /// Scheduled block ticks of the live chunks.
    block_ticks: LevelTicks,
    /// Scheduled fluid ticks of the live chunks.
    fluid_ticks: LevelTicks,
    /// The world's game time, for scheduling and saving ticks.
    game_time: i64,
    /// The level's sub-tick counter (`nextSubTickCount`).
    sub_tick: i64,
    /// Live chunks with post-processing marks not handled yet, with the neighbour (index in
    /// the 3 x 3 area) that was not full at their last check: it is checked first, so a chunk
    /// still waiting costs one lookup.
    post_process: Vec<(ChunkPos, u8)>,
    /// Live chunks whose stored ticks wait for the chunk to tick (`startTickingChunk`).
    unpack_ticks: Vec<ChunkPos>,
    /// Whether a chunk became full or a level changed since [`Self::unpack_ticks`] was checked.
    ticking_changed: bool,
    /// Moves on with every change that can change [`Chunks::is_block_ticking`] of a chunk
    /// ([`Chunks::ticking_epoch`]).
    ticking_epoch: u64,
    /// Test harnesses ([`Chunks::set_defer_ticking`]): chunks start ticking only through
    /// [`Chunks::ticking_starts`].
    defer_ticking: bool,
    /// Chunks that passed the spawn step since the last [`Self::take_generated`].
    generated: Vec<ChunkPos>,
    /// Chunks that became live since the last [`Chunks::take_promoted`].
    promoted: Vec<ChunkPos>,
    /// Chunks that may have become ready to send since [`Chunks::take_ready_changes`].
    ready: ready::ReadyLog,
    /// Chunks whose generation finished since the start of the last [`Chunks::tick`]
    /// ([`Chunks::generated_now`]).
    generated_full: Vec<ChunkPos>,
    /// `ServerLevel.noSave` (`/save-off`): unneeded chunks are not unloaded.
    no_save: bool,
    /// The visibility of every chunk that is not hidden.
    visibility: FxHashMap<ChunkPos, Visibility>,
    /// Chunks to check for a visibility change at the end of the tick.
    visibility_check: Vec<ChunkPos>,
    /// Visibility changes since the last [`Chunks::take_visibility_changes`].
    visibility_changes: Vec<VisibilityChange>,
    /// The `unknown` tickets of synchronous loads ([`Chunks::load_now`], `TicketType.UNKNOWN`:
    /// level 33, timeout 1) and whether their chunk was read since the last
    /// [`Chunks::purge_stale_tickets`] (Vanilla's ticks left: 1 if read, else 0).
    ///
    /// Vanilla resets the ticket on a read that misses `ServerChunkCache.lastChunkPos`. That
    /// cache is cleared at the end of every chunk source tick (right after the purge here) and
    /// on every ticket level change, and the reads that put a chunk into it without a ticket
    /// (`getChunkNow`, collisions) are not modelled. So the first read of a chunk after the
    /// purge always misses, and later reads change nothing: whether a ticket lives on depends
    /// only on whether its chunk was read in between, not on the order of the reads. Reads may
    /// therefore run on several threads and in any order while tickets exist (#427).
    unknown: FxHashMap<ChunkPos, (TicketId, AtomicBool)>,
    /// How many `unknown` tickets were not read since the last purge. While it is 0 reads have
    /// no side effects ([`Chunks::reads_are_pure`]).
    unread: AtomicUsize,
    /// Synchronous loads that blocked the tick ([`Chunks::load_now`]).
    sync_loads: SyncLoads,
    /// The world is prepared on its own thread before it ticks ([`Chunks::set_off_tick`]).
    off_tick: bool,
    /// A synchronous load runs now ([`LoadWait`]): the chunks answer reads, no other
    /// synchronous load can start.
    loading: bool,
    /// How long a synchronous load may wait without any progress before it gives up
    /// ([`STALL_LIMIT`]).
    stall_limit: Duration,
    /// Synchronous loads now come before the entity manager of the current or next tick
    /// ([`Chunks::set_sync_loads_in_tick`]).
    sync_loads_in_tick: bool,
    /// Chunk work for nothing the world counts; the chunk system counts its own
    /// ([`Chunks::waste`]).
    waste: ChunkWaste,
    /// Chunks that may be packed from a tick on (#298), in tick order.
    cold_queue: VecDeque<(u64, ChunkPos)>,
    /// The cold chunks unpacked since the last tick.
    thaw_log: ThawLog,
}

/// Synchronous chunk loads that blocked the world thread (`getChunk(x, z, FULL, true)` of a
/// chunk that was not accessible), counted since the world started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncLoads {
    /// How many loads waited.
    pub count: u64,
    /// How long they waited together.
    pub waited: Duration,
}

/// Light updates after block changes, counted since the world started: the changed chunks
/// whose light was computed, and those whose computed light was thrown away and queued again
/// because a chunk it writes changed its light (or got busy) while it ran.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Relights {
    /// Changed chunks whose light was computed.
    pub computed: u64,
    /// Changed chunks whose computed light was thrown away and computed again later.
    pub discarded: u64,
    /// The time the light computations took together.
    pub time: Duration,
}

impl Relights {
    /// What was counted since `start`.
    #[must_use]
    pub fn since(self, start: Relights) -> Relights {
        Relights {
            computed: self.computed.saturating_sub(start.computed),
            discarded: self.discarded.saturating_sub(start.discarded),
            time: self.time.saturating_sub(start.time),
        }
    }
}

/// What the entities of a chunk do (Vanilla's `Visibility`, from the chunk's full status).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    /// Not accessible (level above full, or not loaded): its entities are stored.
    Hidden,
    /// Full or block ticking: its entities are loaded but do not tick.
    Tracked,
    /// Entity ticking: its entities tick.
    Ticking,
}

/// A chunk's visibility changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VisibilityChange {
    /// The chunk.
    pub pos: ChunkPos,
    /// Before.
    pub old: Visibility,
    /// Now.
    pub new: Visibility,
    /// It happened in a synchronous load (`getChunk` on the server thread) before a tick's
    /// entity manager ran, in the tick or in the tasks before it
    /// ([`Chunks::set_sync_loads_in_tick`]), not in the chunk system's own work between ticks:
    /// Vanilla's entity deserialization for it runs on the server's task queue after that tick,
    /// so the entity manager of the tick after adds them.
    pub in_tick: bool,
}

impl fmt::Debug for Chunks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Chunks")
            .field("dimension", &self.info.dimension)
            .field("holders", &self.holders.len())
            .field(
                "in_flight",
                &self.system.as_ref().map_or(0, |s| s.in_flight),
            )
            .finish_non_exhaustive()
    }
}

impl Chunks {
    /// The chunk runtime of a world.
    pub fn new(info: WorldInfo, settings: ChunkSettings, slots: ChunkSlots) -> Self {
        let (done_tx, done_rx) = mailbox::channel();
        let wake = Arc::<WakeState>::default();
        // Store results wake the owner like job results, batched by the same pending flag.
        let inbox_wake = Arc::clone(&wake);
        let (inbox_tx, inbox) = CompletionTarget::with_waker(Arc::new(move || inbox_wake.wake()));
        let settings = ChunkSettings {
            view_distance: settings.view_distance.clamp(2, 32),
            simulation_distance: settings.simulation_distance.clamp(2, 32),
            ..settings
        };
        let done_tx = DoneSender { tx: done_tx, wake };
        // Store tokens of loads and saves come from one source.
        let tokens = Arc::<AtomicU64>::default();
        let system = system::ChunkSystem::new(
            info.clone(),
            settings,
            slots.clone(),
            done_tx.clone(),
            inbox_tx.clone(),
            Arc::clone(&tokens),
        );
        let save = save_pipeline::SavePipeline::new(
            info.dimension.clone(),
            settings.save,
            slots.clone(),
            done_tx.clone(),
            inbox_tx,
            tokens,
        );
        Chunks {
            info,
            settings,
            slots,
            holders: Holders::new(),
            levels: TicketLevels::with_max(MAX_TICKET_LEVEL),
            tickets: FxHashMap::default(),
            pregen: TicketLevels::default(),
            player_centers: Vec::new(),
            pregen_hold: None,
            requests_open: false,
            admission: ChunkAdmission::default(),
            revisits: revisits::Revisits::default(),
            player_shape: player_shape(&settings, true),
            lead_shape: player_shape(&settings, false),
            generation: TicketLevels::default(),
            generation_tickets: FxHashMap::default(),
            next_ticket: 0,
            level_changes: Vec::new(),
            idle: idle::Idle::default(),
            system: Some(Box::new(system)),
            done_tx,
            done_rx: Mutex::new(done_rx),
            inbox: Mutex::new(inbox),
            save,
            changed: Vec::new(),
            dead: Dead::default(),
            unload_candidates: FxHashSet::default(),
            relight: FxHashMap::default(),
            light_changes: FxHashMap::default(),
            light_stamp: 0,
            block_changes: Vec::new(),
            tick: 0,
            simulation: {
                let mut simulation = SimulationLevels::default();
                if settings.cold_chunks.is_some() {
                    simulation.track_cooled();
                }
                simulation
            },
            simulation_tickets: FxHashMap::default(),
            spawn_counter: SimulationLevels::default(),
            block_ticks: LevelTicks::default(),
            fluid_ticks: LevelTicks::default(),
            game_time: 0,
            sub_tick: 0,
            post_process: Vec::new(),
            unpack_ticks: Vec::new(),
            ticking_changed: false,
            ticking_epoch: 0,
            defer_ticking: false,
            generated: Vec::new(),
            promoted: Vec::new(),
            ready: ready::ReadyLog::default(),
            generated_full: Vec::new(),
            no_save: false,
            visibility: FxHashMap::default(),
            visibility_check: Vec::new(),
            visibility_changes: Vec::new(),
            unknown: FxHashMap::default(),
            unread: AtomicUsize::new(0),
            sync_loads: SyncLoads::default(),
            off_tick: false,
            loading: false,
            stall_limit: STALL_LIMIT,
            sync_loads_in_tick: false,
            waste: ChunkWaste::default(),
            cold_queue: VecDeque::new(),
            thaw_log: ThawLog::default(),
        }
    }

    /// Sets the waker that asks the owner to call [`Chunks::pump`] between ticks (once; later
    /// calls are ignored). Without a waker, finished jobs are applied in [`Chunks::tick`].
    pub fn set_waker(&mut self, waker: Waker) {
        let _ = self.done_tx.wake.waker.set(waker);
    }

    /// A waker for another inbox of the owner (its own store lookups): a posted result asks
    /// for [`Chunks::pump`] like a finished job, batched by the same pending wake.
    pub fn inbox_waker(&self) -> hybrid_chunk::slots::InboxWaker {
        let wake = Arc::clone(&self.done_tx.wake);
        Arc::new(move || wake.wake())
    }

    /// Runs `f` with the chunk system and the world as its port ([`system::LivePort`]).
    /// `None` only if the system runs already (a port method never calls back into it).
    fn with_system<R>(
        &mut self,
        f: impl FnOnce(&mut system::ChunkSystem, &mut Self) -> R,
    ) -> Option<R> {
        let mut system = self.system.take()?;
        let result = f(&mut system, self);
        self.system = Some(system);
        Some(result)
    }

    /// Applies finished jobs and starts the next steps between ticks. Chunks only make progress
    /// towards full here: steps to [`ChunkStatus::Spawn`] and [`ChunkStatus::Full`] and loaded
    /// full chunks wait for the next [`Chunks::tick`], so the live world only changes in ticks
    /// (light of full chunks excepted, it is sent with the next tick's light changes).
    pub fn pump(&mut self) {
        self.done_tx.wake.pending.store(false, Ordering::Release);
        self.with_system(|system, world| {
            system.set_between_ticks(true);
            for _ in 0..1024 {
                let progress = world.drain_done(system) | system.dispatch(world);
                if !progress {
                    break;
                }
            }
            system.set_between_ticks(false);
        });
        self.free_dead();
    }

    /// Hands the chunk versions let go since the last call to a job that frees them.
    fn free_dead(&mut self) {
        if let Some(system) = &mut self.system {
            system.free_dead();
        }
        if self.dead.chunks.is_empty() && self.dead.other.is_empty() {
            return;
        }
        let dead = std::mem::take(&mut self.dead);
        self.slots
            .executor
            .spawn(job_priority(0, 0, 0), Box::new(move || drop(dead)));
    }

    /// Moves the chunks that started waiting for the next tick to go live since the last call
    /// to `out` (their spawn or full step, or a loaded full chunk): the candidates for
    /// [`Chunks::promote_between_ticks`].
    pub fn take_due(&mut self, out: &mut Vec<ChunkPos>) {
        if let Some(system) = &mut self.system {
            system.take_due(out);
        }
    }

    /// Lets those of `chunks` that wait for the next tick to go live go live now, between
    /// ticks, through the same steps as in [`Chunks::tick`] (Vanilla's main thread promotes
    /// chunks to full while it waits for the next tick, too), so a chunk a player waits for
    /// can be sent before the next tick. Only on the world's thread after a tick and before
    /// the next: then nothing reads or writes the world in between, and it is the same as if
    /// it ran at the start of the next tick. The chunks that went live are in
    /// [`Chunks::take_promoted`] and their visibility changes in
    /// [`Chunks::take_visibility_changes`]; returns whether any went live.
    pub fn promote_between_ticks(&mut self, chunks: &[ChunkPos]) -> bool {
        let before = self.promoted.len();
        self.with_system(|system, world| system.promote_between_ticks(chunks, world));
        if self.promoted.len() == before {
            return false;
        }
        self.check_visibility(false);
        true
    }

    /// What the slots know about this world.
    pub fn info(&self) -> &WorldInfo {
        &self.info
    }

    /// Chunks whose light is recomputed per tick (config reload).
    pub fn set_max_relights(&mut self, max: usize) {
        self.settings.max_relights = max;
        if let Some(system) = &mut self.system {
            system.settings_mut().max_relights = max;
        }
    }

    /// Changes the view distance ([`Chunks::player_ticket_level`]); the caller moves the
    /// players' tickets.
    pub fn set_view_distance(&mut self, distance: i32) {
        self.settings.view_distance = distance.clamp(2, 32);
        self.player_shape = player_shape(&self.settings, true);
        self.lead_shape = player_shape(&self.settings, false);
    }

    /// Changes the shape of the players' load tickets
    /// ([`ChunkSettings::player_area`], [`Chunks::add_player_ticket`]); the caller moves the
    /// players' tickets.
    pub fn set_player_area(&mut self, area: PlayerArea) {
        self.settings.player_area = area;
        self.player_shape = player_shape(&self.settings, true);
        self.lead_shape = player_shape(&self.settings, false);
    }

    /// Sets the simulation distance (2 to 32 chunks) for the simulation tickets added from now
    /// on ([`Self::player_simulation_level`]) and the players' load tickets (the circle keeps
    /// the simulation distance's square full); the caller moves the players' tickets to the
    /// new levels (`DistanceManager.updateSimulationDistance`).
    pub fn set_simulation_distance(&mut self, distance: i32) {
        self.settings.simulation_distance = distance.clamp(2, 32);
        self.player_shape = player_shape(&self.settings, true);
    }

    /// While a pregeneration runs (`None` when it ends): chunks that leave the loaded levels
    /// while no player ticket is in the world unload after `ticks` instead of the unload delay
    /// (at most that, at least one tick): the pregeneration releases them faster than players
    /// do, and holds them only until its order comes back to their neighbours. Their saves are
    /// encoded before generation then.
    pub fn set_pregen_hold(&mut self, ticks: Option<u64>) {
        self.pregen_hold = ticks;
    }

    /// Whether plugins' chunk requests are open (a plugin's pregeneration), set every tick:
    /// while no player ticket is in the world, the saves of unloaded chunks are encoded before
    /// generation, as during a pregeneration, so they do not pile up in memory behind the
    /// requested work, and the chunks the requests release are held only as long as the
    /// requests take to come back to them ([`revisits`]).
    pub fn set_requests_open(&mut self, open: bool) {
        self.requests_open = open;
        self.revisits
            .requests(open, self.tick, self.settings.unload_delay);
    }

    /// The tick a chunk that leaves the loaded levels now unloads at.
    pub(super) fn unload_at(&self) -> u64 {
        let mut delay = self.settings.unload_delay;
        if self.player_centers.is_empty() {
            if let Some(hold) = self.pregen_hold {
                delay = delay.min(hold);
            }
            if let Some(hold) = self.revisits.hold() {
                delay = delay.min(hold);
            }
        }
        self.tick + delay.max(1)
    }

    /// Unified per-world chunk admission controller (read-only view).
    pub fn admission(&self) -> &ChunkAdmission {
        &self.admission
    }

    /// Unified per-world chunk admission controller (mutable view).
    pub fn admission_mut(&mut self) -> &mut ChunkAdmission {
        &mut self.admission
    }

    /// The settings.
    pub fn settings(&self) -> &ChunkSettings {
        &self.settings
    }

    /// Number of chunks in memory (all statuses).
    pub fn loaded(&self) -> usize {
        self.holders.len() + self.system.as_ref().map_or(0, |s| s.protos.len())
    }

    /// Number of full chunks (`/hybrid status`).
    pub fn full(&self) -> usize {
        self.holders.len()
    }

    /// Whether the world generator's tables are in memory (`/hybrid memory`).
    pub fn generator_in_memory(&self) -> bool {
        self.slots.generator.tables_in_memory()
    }

    /// The column the generator starts a new world's spawn search at, when it chooses one
    /// ([`hybrid_chunk::slots::ChunkGenerator::spawn_origin`]).
    pub fn generator_spawn_origin(&self) -> Option<hybrid_base::BlockPos> {
        self.slots.generator.spawn_origin()
    }

    /// The generator's jobs running now and the heap bytes of the chunk copies they work on
    /// (`/hybrid memory`).
    pub fn generator_jobs(&self) -> (usize, usize) {
        self.slots.generator.jobs_in_flight()
    }

    /// The generation steps that ran grouped so far (#1348, benchmarks).
    pub fn group_stats(&self) -> GroupStats {
        self.system
            .as_ref()
            .map_or_else(GroupStats::default, |s| s.groups.stats())
    }

    /// Heap bytes of the loaded chunks' block, light and heightmap data (`/hybrid
    /// memory`); walks every chunk, only on demand.
    pub fn memory_bytes(&self) -> usize {
        self.holders
            .values()
            .map(|h| size_of::<Holder>() + h.chunk.heap_bytes())
            .sum::<usize>()
            + self.system.as_ref().map_or(0, |s| s.memory_bytes())
            + self.save.unloaded_bytes()
    }

    /// Heap bytes of what the loaded chunks carry besides blocks, light and heightmaps: for
    /// storage (stored tags, ticks) and for their generation (the generator's state, noise
    /// biomes); `/hybrid memory`, walks every chunk, only on demand.
    pub fn carried_memory_bytes(&self) -> (usize, usize) {
        let (s, g) = self
            .system
            .as_ref()
            .map_or((0, 0), |s| s.carried_memory_bytes());
        self.holders
            .values()
            .map(|h| h.chunk.carried_heap_bytes())
            .fold((s, g), |(s, g), (hs, hg)| (s + hs, g + hg))
    }

    // --- Tickets -------------------------------------------------------------------------

    /// `TicketStorage.purgeStaleTickets` for the `unknown` tickets of synchronous loads: each
    /// counts down and goes once below zero, so a ticket lives through two purges. Runs once
    /// per world tick at the start of the chunk source tick while the game runs normally.
    /// A ticket read since the last purge (ticks left 1) stays, the others go.
    pub fn purge_stale_tickets(&mut self) {
        self.holders.next_purge();
        if self.unknown.is_empty() {
            return;
        }
        let mut expired = Vec::new();
        self.unknown.retain(|_, (id, read)| {
            if std::mem::replace(read.get_mut(), false) {
                true
            } else {
                expired.push(*id);
                false
            }
        });
        *self.unread.get_mut() = self.unknown.len();
        for id in expired {
            self.remove_ticket(id);
        }
    }

    // --- Tick ----------------------------------------------------------------------------

    /// Applies finished jobs and ticket changes, starts new jobs and unloads unneeded chunks.
    /// With an inline executor this runs until nothing can make progress.
    pub fn tick(&mut self) {
        Self::tick_runtime(self, |chunks| chunks, true, |_, _| {});
    }

    /// [`Chunks::tick`] while the server prepares its levels (`prepareLevels`, before the first
    /// tick): chunks load and become full, but start ticking only with the first tick, like
    /// Vanilla's ticking chunks, so their stored ticks join the queues at its game time.
    pub fn prepare_tick(&mut self) {
        Self::tick_runtime(self, |chunks| chunks, false, |_, _| {});
    }

    /// Like [`Chunks::tick`], lending the owning level read-only while the chunks selected
    /// for removal are still live. The callback sees the same batch the runtime removes.
    pub fn tick_with_unloads<L>(
        level: &mut L,
        chunks: fn(&mut L) -> &mut Self,
        before_unload: impl FnOnce(&L, &[ChunkPos]),
    ) {
        Self::tick_runtime(level, chunks, true, before_unload);
    }

    fn tick_runtime<L>(
        level: &mut L,
        chunks: fn(&mut L) -> &mut Self,
        start_ticking: bool,
        before_unload: impl FnOnce(&L, &[ChunkPos]),
    ) {
        let runtime = chunks(level);
        runtime.tick += 1;
        runtime.generated_full.clear();
        let batch = runtime.with_system(|system, world| {
            // Everything waiting goes live now.
            system.start_tick(world);
            for _ in 0..1024 {
                let mut progress = world.drain_done(system);
                world.apply_level_changes(system);
                progress |= system.dispatch(world);
                if !progress {
                    break;
                }
            }
            if start_ticking {
                world.start_ticking();
            }
            // What changed since the last tick ended (tasks between ticks).
            system.start_relights(world);
            world.ready_to_unload(system)
        });
        if let Some(Some((save_allowed, ready))) = batch {
            if !ready.is_empty() {
                before_unload(level, &ready);
            }
            chunks(level).with_system(|system, world| world.unload(system, save_allowed, ready));
        }
        let runtime = chunks(level);
        runtime.check_visibility(false);
        runtime.note_cooled();
        runtime.run_cold();
        runtime.trim_when_idle();
        runtime.free_dead();
    }

    /// The visibility of a chunk (`ChunkMap.onFullChunkStatusChange`): hidden unless it is
    /// full with a level up to full.
    pub fn visibility(&self, pos: ChunkPos) -> Visibility {
        self.visibility
            .get(&pos)
            .copied()
            .unwrap_or(Visibility::Hidden)
    }

    fn current_visibility(&self, pos: ChunkPos) -> Visibility {
        self.holders
            .get(&pos)
            .map_or(Visibility::Hidden, |h| visibility_of_level(h.level))
    }

    /// Records the visibility changes of the chunks touched this tick
    /// ([`VisibilityChange::in_tick`]), by x, then z: the entities of chunks that become entity
    /// ticking together start ticking in that order. Vanilla changes the chunks' full status in
    /// the order of an identity hash set (`DistanceManager.chunksToUpdateFutures`), which
    /// changes from run to run; the parity recorder fixes it to this order.
    fn check_visibility(&mut self, in_tick: bool) {
        let mut check = std::mem::take(&mut self.visibility_check);
        check.sort_unstable_by_key(|p| (p.x, p.z));
        for &pos in &check {
            let new = self.current_visibility(pos);
            let old = if new == Visibility::Hidden {
                self.visibility.remove(&pos)
            } else {
                self.visibility.insert(pos, new)
            }
            .unwrap_or(Visibility::Hidden);
            if let Some(holder) = self.holders.map_mut().get_mut(&pos) {
                holder.accessible = new != Visibility::Hidden;
            }
            if old != new {
                self.visibility_changes.push(VisibilityChange {
                    pos,
                    old,
                    new,
                    in_tick,
                });
            }
            self.note_cold(pos);
        }
        self.visibility_check = check;
        self.visibility_check.clear();
    }

    /// Visibility changes since the last call, in order
    /// (`PersistentEntitySectionManager.updateChunkStatus`). A chunk becomes hidden before it
    /// unloads, at least one [`Chunks::tick`] earlier.
    pub fn take_visibility_changes(&mut self, out: &mut Vec<VisibilityChange>) {
        out.append(&mut self.visibility_changes);
    }

    /// Whether no job, load, save or unload is pending: the chunks are as their tickets say.
    pub fn is_idle(&self) -> bool {
        self.system.as_ref().is_none_or(|s| s.is_idle())
            && self.save.is_idle()
            && (self.defer_ticking || !self.ticking_changed || self.unpack_ticks.is_empty())
            && self.unload_candidates.is_empty()
            && self.visibility_changes.is_empty()
    }

    /// The chunks whose ticket level asks for a full chunk that is not full yet
    /// (`ChunkLoadCounter.pendingChunks`); ticket changes count from the next [`Chunks::tick`].
    /// Chunks stalled on refused records stop counting once no further progress is possible.
    pub fn pending_full(&self) -> usize {
        self.system
            .as_ref()
            .map_or(0, |s| s.pending_full(!self.level_changes.is_empty()))
    }

    /// Whether a chunk is accessible as a full chunk (`hasChunk`: level up to full).
    pub fn is_accessible(&self, pos: ChunkPos) -> bool {
        self.visibility.contains_key(&pos)
    }

    /// `DistanceManager.inEntityTickingRange`: entities in this chunk tick by simulation distance.
    pub fn in_entity_ticking_range(&self, pos: ChunkPos) -> bool {
        self.simulation.level(pos) <= ENTITY_TICKING_LEVEL
    }

    /// Gives a chunk with a ticket that is being generated its generation ticket: it keeps the
    /// chunks its steps need while no ticket reaches them. Chunks without a ticket are needed
    /// only within such a pyramid, which already reaches everything they need.
    fn add_generation_ticket(&mut self, pos: ChunkPos) {
        let ticket = self.levels.level(pos);
        if ticket <= MAX_TICKET_LEVEL {
            self.set_generation_ticket(pos, generation_ticket_level(ticket));
        }
    }
}

/// The shape of the players' load tickets: the one place that decides which chunks around a
/// player are loaded fully and how far they tick ([`ChunkSettings::player_area`]). Without
/// `ticking`, the circle alone (lead tickets, which never tick).
fn player_shape(settings: &ChunkSettings, ticking: bool) -> TicketShape {
    match settings.player_area {
        PlayerArea::Square => TicketShape::Square,
        // Vanilla's chunks tick entities within the simulation distance, and only where the
        // load ticket of the view distance makes them entity ticking.
        PlayerArea::Circle { rings } => TicketShape::Area(Arc::new(TicketArea::view(
            settings.view_distance,
            i32::from(rings),
            if ticking {
                settings.simulation_distance.min(settings.view_distance)
            } else {
                0
            },
        ))),
    }
}

/// [`Chunks::is_block_ticking`] over the fields, for use while the tick queues are borrowed.
fn tick_check(
    holders: &FxHashMap<ChunkPos, Holder>,
    simulation: &SimulationLevels,
    pos: ChunkPos,
) -> bool {
    simulation.level(pos) <= BLOCK_TICKING_LEVEL
        && holders.get(&pos).is_some_and(|h| {
            h.entities_loaded
                && h.level <= BLOCK_TICKING_LEVEL
                && holder_neighbours_full(holders, h, pos)
        })
}

/// Whether the eight chunks around `pos` are full (`ChunkMap.prepareTickingChunk` waits for
/// the 3 × 3 area at `FULL` before a chunk ticks). A ticking chunk's neighbours are within the
/// accessible level, so a block change next to it never has to load a chunk synchronously.
fn neighbours_full(holders: &FxHashMap<ChunkPos, Holder>, pos: ChunkPos) -> bool {
    match holders.get(&pos) {
        Some(holder) => holder_neighbours_full(holders, holder, pos),
        None => look_up_neighbours(holders, pos),
    }
}

/// [`neighbours_full`] of the chunk of `holder` at `pos`, from its neighbour count.
#[inline]
fn holder_neighbours_full(
    holders: &FxHashMap<ChunkPos, Holder>,
    holder: &Holder,
    pos: ChunkPos,
) -> bool {
    let full = holder.neighbours == 8;
    debug_assert_eq!(
        full,
        look_up_neighbours(holders, pos),
        "{pos:?}: the neighbour count is off"
    );
    full
}

/// [`neighbours_full`] by looking every neighbour up.
fn look_up_neighbours(holders: &FxHashMap<ChunkPos, Holder>, pos: ChunkPos) -> bool {
    (-1..=1).all(|dz| {
        (-1..=1).all(|dx| {
            (dx == 0 && dz == 0)
                || holders
                    .get(&ChunkPos::new(pos.x + dx, pos.z + dz))
                    .is_some()
        })
    })
}
