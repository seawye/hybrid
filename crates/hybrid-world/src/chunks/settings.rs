//! Tuning of the chunk runtime and of saving.

use std::time::Duration;

use hybrid_chunk::ColdCodec;
use hybrid_chunk::slots::DimensionId;

/// The single-worker [`ChunkSettings::pregen_group_side`]: 16 groups per region file.
pub const PREGEN_GROUP_SIDE: u8 = 8;

/// Tuning of the chunk runtime.
#[derive(Clone, Copy, Debug)]
pub struct ChunkSettings {
    /// Server view distance in chunks (2..=32): players load and see chunks this far.
    pub view_distance: i32,
    /// Ticks a chunk stays loaded after no ticket needs it any more.
    pub unload_delay: u64,
    /// Background jobs (loads, generation steps, light) in flight at once.
    pub max_jobs: usize,
    /// Simulation distance in chunks (2..=32): chunks this far from a player tick.
    pub simulation_distance: i32,
    /// Chunks whose light is updated in one job after block changes; the rest waits for the
    /// next job.
    pub max_relights: usize,
    /// Saving.
    pub save: SaveSettings,
    /// Every ticket's full chunks are loaded before
    /// [`Chunks::add_ticket`](super::Chunks::add_ticket) returns, like the synchronous
    /// `getChunk` with which Vanilla loads the destination of a teleport. Only for the parity
    /// harness (the exact Vanilla order): it blocks the tick.
    pub blocking_tickets: bool,
    /// Features steps follow Vanilla's order
    /// (`Chunks::decorates_before`,
    /// `performance.chunks.vanilla-feature-order`).
    pub vanilla_feature_order: bool,
    /// Packs loaded chunks that do not tick (#298, `performance.memory.cold-chunks`); `None`
    /// keeps every chunk unpacked.
    pub cold_chunks: Option<ColdCodec>,
    /// Ticks a chunk is cold before it is packed (`performance.memory.cold-after`).
    pub cold_after: u64,
    /// The chunks a player's load ticket keeps full (`performance.chunks.full-ring-shape`).
    pub player_area: PlayerArea,
    /// Side of a pregeneration group in chunks. Use 1 to run each step alone.
    pub pregen_group_side: u8,
}

/// The chunks a player's load ticket keeps full, and with them where chunks may tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlayerArea {
    /// Vanilla's square: the view distance plus two rings, so every chunk of the view's
    /// square ticks entities.
    #[default]
    Square,
    /// The chunks the client sees (the view circle, `ChunkTrackingView`) plus `rings` rings
    /// are full, and Vanilla's square of the simulation distance plus two rings, so every
    /// chunk Vanilla ticks ticks the same here; chunks tick entities two and blocks one ring
    /// inside that, so ticking never needs a chunk outside it. Only chunks beyond the
    /// simulation distance that the client merely sees are saved.
    Circle {
        /// Rings beyond the client view: 1 where chunks are sent only once their neighbours
        /// are full (Vanilla's sending), 0 where they go out once full.
        rings: u8,
    },
}

impl PlayerArea {
    /// The area of `performance.chunks.full-ring-shape`: a circle gets the ring around the
    /// client view only where a chunk is sent once its neighbours are full (`fast-view-fill`
    /// off).
    pub fn of(rules: &hybrid_config::ChunkRules) -> PlayerArea {
        match rules.full_ring_shape {
            hybrid_config::FullRingShape::Square => PlayerArea::Square,
            hybrid_config::FullRingShape::Circle => PlayerArea::Circle {
                rings: u8::from(!rules.fast_view_fill),
            },
        }
    }
}

/// Tuning of saving (`storage.*`).
#[derive(Clone, Copy, Debug)]
pub struct SaveSettings {
    /// This world's dimension in record keys.
    pub dimension: DimensionId,
    /// Most time of one tick spent capturing chunks of a save round; only the tick's remaining
    /// time is used (`storage.autosave.tick-budget`).
    pub tick_budget: Duration,
    /// Chunks captured per tick even when the tick has no time left, so a round ends
    /// (`storage.autosave.min-chunks-per-tick`).
    pub min_chunks_per_tick: usize,
    /// Ticks after which saves of unloaded chunks are committed (`storage.commit-interval`).
    pub commit_interval: u64,
    /// Bytes of saves waiting for IO above which no more saves are queued: chunks stay loaded
    /// and rounds pause (`storage.max-pending-writes`).
    pub max_backlog: usize,
    /// Bytes of unloaded chunks waiting to be encoded above which their encode jobs run before
    /// generation: otherwise generation that never catches up (explorers on one core) starves
    /// them, and every unloaded chunk stays in memory whole (#324).
    pub max_unsaved_unloaded: usize,
}

impl Default for SaveSettings {
    fn default() -> Self {
        SaveSettings {
            dimension: DimensionId(0),
            tick_budget: Duration::from_micros(500),
            min_chunks_per_tick: 16,
            commit_interval: 30 * 20,
            max_backlog: 64 << 20,
            max_unsaved_unloaded: 32 << 20,
        }
    }
}

impl Default for ChunkSettings {
    fn default() -> Self {
        ChunkSettings {
            view_distance: 10,
            unload_delay: 100,
            max_jobs: 64,
            simulation_distance: 10,
            max_relights: 1024,
            save: SaveSettings::default(),
            blocking_tickets: false,
            vanilla_feature_order: true,
            cold_chunks: None,
            cold_after: 30 * 20,
            player_area: PlayerArea::Square,
            pregen_group_side: 1,
        }
    }
}
