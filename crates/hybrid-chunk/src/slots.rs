//! Contracts for chunk generation, lighting and persistence: chunk statuses with Vanilla's
//! generation pyramid, proto-chunks and the world-scoped slots `chunk-storage`,
//! `chunk-generator` and `light-engine` (architecture 5.2).
//!
//! The chunk scheduler in `hybrid-world` drives the slots; the built-in implementations live
//! in `hybrid-storage`, `hybrid-worldgen` and `hybrid-light`. All slot calls are batch
//! shaped and run on the compute pool, so implementations are `Send + Sync` and shared per world.
//! The storage slot is the asynchronous record store of [`crate::store`].

use hybrid_data::names;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use hybrid_base::{BlockPos, ChunkPos};

use crate::chunk::Chunk;
use crate::container::{Biomes, PalettedContainer};
use crate::facts::{BiomeId, BlockStateId};
use crate::light::ChunkLight;

pub use crate::store::{
    ChunkCodec, ChunkStore, ChunkStoreProvider, Completion, CompletionTarget, Decoded, DimensionId,
    InboxWaker, MemoryStore, NullCodec, NullStore, Priority, RecordKey, RecordMeta, RoundView,
    StoreOp, StoreResult, Stream, Token, TooOldRecord,
};

/// Vanilla's `ChunkStatus`, in generation order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ChunkStatus {
    /// Nothing generated.
    Empty,
    /// Structure starts placed.
    StructureStarts,
    /// Structure references collected.
    StructureReferences,
    /// Noise biomes filled (Vanilla 26.4 `noise_biomes`; the biomes per block follow at the
    /// start of the terrain step, Vanilla's `biomes` step).
    Biomes,
    /// Noise, aquifers, ore veins, surface rules and carvers (one step since 26.x).
    Terrain,
    /// Features and structure pieces.
    Features,
    /// Light sources prepared.
    InitializeLight,
    /// Initial light propagated.
    Light,
    /// Initial mobs spawned.
    Spawn,
    /// A live chunk of the world.
    Full,
}

/// Distance from a full chunk up to which the generation pyramid reaches (Vanilla's
/// `ChunkLevel.RADIUS_AROUND_FULL_CHUNK`).
pub const RADIUS_AROUND_FULL: u32 = 11;

impl ChunkStatus {
    /// All statuses in order.
    pub const ALL: [Self; 10] = [
        Self::Empty,
        Self::StructureStarts,
        Self::StructureReferences,
        Self::Biomes,
        Self::Terrain,
        Self::Features,
        Self::InitializeLight,
        Self::Light,
        Self::Spawn,
        Self::Full,
    ];

    /// Index in [`Self::ALL`].
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The registry name, e.g. `minecraft:terrain`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Empty => names::chunk_status::EMPTY,
            Self::StructureStarts => names::chunk_status::STRUCTURE_STARTS,
            Self::StructureReferences => names::chunk_status::STRUCTURE_REFERENCES,
            Self::Biomes => names::chunk_status::NOISE_BIOMES,
            Self::Terrain => names::chunk_status::TERRAIN,
            Self::Features => names::chunk_status::FEATURES,
            Self::InitializeLight => names::chunk_status::INITIALIZE_LIGHT,
            Self::Light => names::chunk_status::LIGHT,
            Self::Spawn => names::chunk_status::SPAWN,
            Self::Full => names::chunk_status::FULL,
        }
    }

    /// The status of a registry name, with or without the `minecraft:` namespace. Vanilla's
    /// `biomes` (noise biomes zoomed to blocks) is [`Self::Biomes`]: the terrain step zooms again.
    pub fn by_name(name: &str) -> Option<Self> {
        let path = name.strip_prefix("minecraft:").unwrap_or(name);
        if path == "biomes" {
            return Some(Self::Biomes);
        }
        Self::ALL
            .into_iter()
            .find(|status| &status.name()["minecraft:".len()..] == path)
    }

    /// The previous status; `Empty` for `Empty`.
    #[must_use]
    pub const fn parent(self) -> Self {
        match self {
            Self::Empty | Self::StructureStarts => Self::Empty,
            Self::StructureReferences => Self::StructureStarts,
            Self::Biomes => Self::StructureReferences,
            Self::Terrain => Self::Biomes,
            Self::Features => Self::Terrain,
            Self::InitializeLight => Self::Features,
            Self::Light => Self::InitializeLight,
            Self::Spawn => Self::Light,
            Self::Full => Self::Spawn,
        }
    }

    /// The next status; `None` after `Full`.
    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Empty => Some(Self::StructureStarts),
            Self::StructureStarts => Some(Self::StructureReferences),
            Self::StructureReferences => Some(Self::Biomes),
            Self::Biomes => Some(Self::Terrain),
            Self::Terrain => Some(Self::Features),
            Self::Features => Some(Self::InitializeLight),
            Self::InitializeLight => Some(Self::Light),
            Self::Light => Some(Self::Spawn),
            Self::Spawn => Some(Self::Full),
            Self::Full => None,
        }
    }

    /// What the step to this status needs besides the chunk itself at the parent status:
    /// `(status, radius)` pairs of Vanilla's `GENERATION_PYRAMID`.
    pub const fn requirements(self) -> &'static [(Self, u32)] {
        match self {
            Self::StructureReferences | Self::Biomes => &[(Self::StructureStarts, 8)],
            Self::Terrain => &[(Self::StructureStarts, 8), (Self::Biomes, 1)],
            Self::Features => &[(Self::StructureStarts, 8), (Self::Terrain, 1)],
            Self::Light => &[(Self::InitializeLight, 1)],
            Self::Spawn => &[(Self::Biomes, 1)],
            _ => &[],
        }
    }

    /// Radius around the chunk in which the step to this status writes blocks
    /// (`blockStateWriteRadius`; 0 for steps that write nothing outside the chunk).
    pub const fn write_radius(self) -> u32 {
        match self {
            Self::Features => 1,
            _ => 0,
        }
    }

    /// The status the step to this status needs at `distance` (direct requirements, the
    /// chunk itself at the parent status), `None` beyond its reach.
    pub fn direct_requirement_at(self, distance: u32) -> Option<Self> {
        let mut required = (distance == 0 && self != Self::Empty).then(|| self.parent());
        for &(status, radius) in self.requirements() {
            if distance <= radius {
                required = Some(required.map_or(status, |r| r.max(status)));
            }
        }
        required
    }

    /// Radius of the direct requirements.
    pub fn requirement_radius(self) -> u32 {
        self.requirements()
            .iter()
            .map(|&(_, radius)| radius)
            .max()
            .unwrap_or(0)
    }

    /// The accumulated dependencies of the step to this status by distance (Vanilla's
    /// `ChunkStep.accumulatedDependencies`): what every chunk at that distance must reach before
    /// the whole chain up to this status can finish.
    pub fn accumulated(self) -> &'static [Self] {
        static TABLE: OnceLock<[Vec<ChunkStatus>; 10]> = OnceLock::new();
        &TABLE.get_or_init(|| {
            let mut table: [Vec<ChunkStatus>; 10] = Default::default();
            for status in Self::ALL {
                let direct: Vec<Self> = (0..=status.requirement_radius())
                    .map_while(|d| status.direct_requirement_at(d))
                    .collect();
                if status == Self::Empty {
                    continue;
                }
                let parent = &table[status.parent().index()];
                let parent_radius = direct
                    .iter()
                    .rposition(|&s| s >= status.parent())
                    .unwrap_or(0);
                let len = (parent_radius + parent.len()).max(direct.len());
                let accumulated = (0..len)
                    .map(|distance| {
                        let in_parent = distance
                            .checked_sub(parent_radius)
                            .and_then(|d| parent.get(d).copied());
                        match (direct.get(distance).copied(), in_parent) {
                            (Some(a), Some(b)) => a.max(b),
                            (Some(a), None) => a,
                            (None, Some(b)) => b,
                            (None, None) => Self::Empty,
                        }
                    })
                    .collect();
                table[status.index()] = accumulated;
            }
            table
        })[self.index()]
    }

    /// The farthest distance at which a chunk on its way to full needs a chunk at this status
    /// (the largest `d` with [`ChunkStatus::around_full`]`(d)` at least this status): the step
    /// to this status is waited for by chunks up to this far away.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "`RADIUS_AROUND_FULL` is 11"
    )]
    pub const fn reach(self) -> u8 {
        match self {
            Self::Empty | Self::StructureStarts => RADIUS_AROUND_FULL as u8,
            Self::StructureReferences | Self::Biomes => 3,
            Self::Terrain => 2,
            Self::Features | Self::InitializeLight => 1,
            Self::Light | Self::Spawn | Self::Full => 0,
        }
    }

    /// The status a chunk at `distance` from a full chunk must reach
    /// (`ChunkStatus.getStatusAroundFullChunk`); `None` beyond [`RADIUS_AROUND_FULL`].
    pub fn around_full(distance: u32) -> Option<Self> {
        if distance == 0 {
            return Some(Self::Full);
        }
        Self::Full
            .accumulated()
            .get(usize::try_from(distance).ok()?)
            .copied()
    }
}

/// A block entity as stored with its chunk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockEntityData {
    /// Position in the world.
    pub pos: BlockPos,
    /// Block entity type id (`minecraft:block_entity_type`), `None` if unknown.
    pub kind: Option<u16>,
    /// The stored compound as binary network NBT, passed through unchanged.
    pub nbt: Arc<[u8]>,
}

/// A scheduled block or fluid tick as stored with its chunk (Vanilla's `SavedTick`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedTick {
    /// Block id (`minecraft:block`) of a block tick, fluid id (`minecraft:fluid`) of a fluid
    /// tick.
    pub kind: u16,
    /// Position in the world.
    pub pos: BlockPos,
    /// Ticks until it runs, relative to the game time it was saved at.
    pub delay: i32,
    /// `TickPriority` value (-3 extremely high ..= 3 extremely low).
    pub priority: i8,
}

/// A chunk with everything stored with it: blocks, light, heightmaps, its generation status and
/// the data the runtime does not interpret yet. One type serves generation (statuses before
/// `Full`), storage and the live world (`Full`).
#[derive(Clone, Debug)]
pub struct ProtoChunk {
    /// Position.
    pub pos: ChunkPos,
    /// Generation status reached.
    pub status: ChunkStatus,
    /// Blocks, biomes, light and heightmaps.
    pub chunk: Chunk,
    /// Block entities.
    pub block_entities: Vec<BlockEntityData>,
    /// Ticks players spent near this chunk (`InhabitedTime`).
    pub inhabited_time: i64,
    /// The game time of the last save (`LastUpdate`).
    pub last_update: i64,
    /// Whether the stored light is complete and trusted (`isLightOn`).
    pub light_on: bool,
    /// Scheduled block ticks of a chunk that is not live: a live chunk's ticks are run by the
    /// world and put back here when it is saved.
    pub block_ticks: Vec<SavedTick>,
    /// Scheduled fluid ticks, like [`Self::block_ticks`].
    pub fluid_ticks: Vec<SavedTick>,
    /// Positions generation marked for post-processing (`PostProcessing`); the world handles
    /// them when the chunk becomes live.
    pub post_processing: Vec<BlockPos>,
    /// The entities of a chunk that is not live, as stored in its entities record (Vanilla's
    /// `entities/`): one binary network-NBT compound per entity, in stored order. A live
    /// chunk's entities are run by the world and put back here when it is saved.
    pub entities: Vec<Arc<[u8]>>,
    /// The points of interest record of the chunk (Vanilla's `poi/`) as binary network NBT of
    /// its root compound without `DataVersion` (`Sections` and unknown tags); `None` without
    /// a record. A live chunk's POI are run by the world and put back here when it is saved.
    pub poi: Option<Arc<[u8]>>,
    /// The rest of the stored chunk (structures, …) as binary network NBT of a compound,
    /// written back unchanged. `None` for new chunks.
    pub extra: Option<Arc<[u8]>>,
    /// What the chunk generator keeps between its steps while the chunk is generated; not
    /// stored, dropped when the chunk becomes `Full`.
    pub generation: Option<GenerationState>,
    /// What plugins changed that [`Self::generation`] does not know yet; not stored.
    pub plugin_writes: PluginWrites,
    /// The noise biomes (one per 4×4×4 quart, bottom section first) of a chunk being generated
    /// (Vanilla's `NoiseBiomeChunk`): set by [`ChunkStatus::Biomes`], read by the terrain steps
    /// of the chunk and its neighbours, dropped by the features step (a chunk loaded with
    /// [`Self::biome_retrogen`] keeps them until it is full). Stored as `noise_biomes`.
    pub noise_biomes: Option<Arc<[PalettedContainer<Biomes>]>>,
    /// The noise biomes a chunk loaded with [`Self::biome_retrogen`] had when it became full,
    /// for neighbours whose own retrogen is still to come: Vanilla zooms every such chunk
    /// before a neighbour can be full, so it always reads their noise biomes, never their
    /// biomes per block. Read by [`crate::biome_zoom::retrogen`] only, not stored, dropped once
    /// no loaded neighbour waits for its retrogen.
    pub retrogen_noise_biomes: Option<Arc<[PalettedContainer<Biomes>]>>,
    /// The biomes per block still have to be zoomed from [`Self::noise_biomes`] and the noise
    /// biomes around (a chunk stored before biomes were kept per block, Vanilla's
    /// `MoveNoiseBiomesFix` retrogen); the next step with neighbours does it.
    pub biome_retrogen: bool,
    /// The stored block entities are pending (Vanilla's `ProtoChunk.pendingBlockEntities`):
    /// the chunk was stored at a status before `Full`, so when it becomes live they are
    /// created in the order of a `java.util.HashMap` rather than of the chunk's fastutil map.
    pub block_entities_pending: bool,
    /// The chunk was generated by an older version (Vanilla's `BlendingData`, stored as
    /// `blending_data`): new chunks around it blend their terrain and biomes into it. Its tag
    /// stays in [`Self::extra`] as stored.
    pub blending: Option<Arc<OldGeneration>>,
}

/// The stored `blending_data` of a chunk of an older version (`BlendingData.Packed`).
#[derive(Clone, Debug, PartialEq)]
pub struct OldGeneration {
    /// The lowest section of the old generation.
    pub min_section: i32,
    /// The section above the highest one of the old generation.
    pub max_section: i32,
    /// The surface heights of the 16 edge columns Vanilla computed (`Float.MAX_VALUE` where
    /// none is computed yet), if it stored them.
    pub heights: Option<[f32; 16]>,
}

/// What plugins changed in a chunk being generated since its generator last put it back. The
/// generator's own state of the chunk ([`ProtoChunk::generation`]) knows nothing of it: the
/// generator brings it up to date when it takes the chunk again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PluginWrites {
    /// Blocks or block entities. [`Chunk::heightmaps`] already follow them.
    pub blocks: bool,
    /// Blocks inside the terrain step: they are part of the terrain the world generation
    /// heightmaps are taken from.
    pub terrain: bool,
    /// Entities in the stored tags ([`ProtoChunk::extra`]).
    pub entities: bool,
}

impl PluginWrites {
    /// Whether there are any.
    pub fn any(self) -> bool {
        self.blocks || self.terrain || self.entities
    }
}

/// Generator-private data of a chunk being generated (e.g. Vanilla's world generation
/// heightmaps, block entity data and scheduled ticks), shared between snapshots.
#[derive(Clone)]
pub struct GenerationState {
    /// The generator's own state of the chunk.
    pub state: Arc<dyn std::any::Any + Send + Sync>,
    /// Its heap bytes as the generator counts them (`/hybrid memory`).
    pub heap_bytes: usize,
}

impl std::fmt::Debug for GenerationState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GenerationState")
    }
}

impl ProtoChunk {
    /// A plugin's part of a generation step wrote blocks or block entities into the chunk
    /// (whose status is still the one before the step).
    pub fn note_plugin_blocks(&mut self) {
        // The generator takes finished chunks only to read them.
        if self.status < ChunkStatus::Full {
            self.plugin_writes.blocks = true;
            self.plugin_writes.terrain |= self.status < ChunkStatus::Terrain;
        }
    }

    /// Heap bytes of what the chunk carries for storage besides its blocks, light and
    /// heightmaps ([`Chunk::heap_bytes`]): stored block entities, entities, POI and other tags,
    /// ticks and post-processing marks (`/hybrid memory`; shared parts count in each chunk).
    pub fn stored_heap_bytes(&self) -> usize {
        let blob = |b: &Option<Arc<[u8]>>| b.as_ref().map_or(0, |b| b.len());
        self.block_entities.capacity() * size_of::<BlockEntityData>()
            + self
                .block_entities
                .iter()
                .map(|b| b.nbt.len())
                .sum::<usize>()
            + self.entities.capacity() * size_of::<Arc<[u8]>>()
            + self.entities.iter().map(|e| e.len()).sum::<usize>()
            + blob(&self.poi)
            + blob(&self.extra)
            + (self.block_ticks.capacity() + self.fluid_ticks.capacity()) * size_of::<SavedTick>()
            + self.post_processing.capacity() * size_of::<BlockPos>()
    }

    /// Heap bytes of what generation keeps with the chunk until it is full: the generator's
    /// state and the noise biomes (`/hybrid memory`).
    pub fn generation_heap_bytes(&self) -> usize {
        let biomes = |b: &Option<Arc<[PalettedContainer<Biomes>]>>| {
            b.as_deref().map_or(0, |b| {
                size_of_val(b) + b.iter().map(PalettedContainer::heap_bytes).sum::<usize>()
            })
        };
        self.generation.as_ref().map_or(0, |g| g.heap_bytes)
            + biomes(&self.noise_biomes)
            + biomes(&self.retrogen_noise_biomes)
    }

    /// An empty chunk at status `Empty`.
    pub fn empty(pos: ChunkPos, world: &WorldInfo) -> Self {
        ProtoChunk {
            pos,
            status: ChunkStatus::Empty,
            chunk: Chunk::new(world.min_y, world.height, world.default_biome, world.air),
            block_entities: Vec::new(),
            inhabited_time: 0,
            last_update: 0,
            light_on: false,
            block_ticks: Vec::new(),
            fluid_ticks: Vec::new(),
            post_processing: Vec::new(),
            entities: Vec::new(),
            poi: None,
            extra: None,
            generation: None,
            plugin_writes: PluginWrites::default(),
            noise_biomes: None,
            retrogen_noise_biomes: None,
            biome_retrogen: false,
            block_entities_pending: false,
            blending: None,
        }
    }
}

/// What the slots of one world know about it.
#[derive(Clone, Debug)]
pub struct WorldInfo {
    /// Dimension key, e.g. `minecraft:overworld`.
    pub dimension: String,
    /// The dimension's folder (contains `region/`); the overworld's is the world folder.
    pub dir: PathBuf,
    /// Lowest block Y; a multiple of 16.
    pub min_y: i32,
    /// Height in blocks; a multiple of 16.
    pub height: u32,
    /// World seed.
    pub seed: i64,
    /// Whether the dimension has sky light.
    pub has_sky_light: bool,
    /// Biome names by biome id (registry order).
    pub biomes: Arc<[String]>,
    /// Biome of new, empty chunks (`minecraft:plains`).
    pub default_biome: BiomeId,
    /// The air block state.
    pub air: BlockStateId,
}

/// Snapshots of the chunks around a batch, sorted by position. Chunks within the write radius
/// of the step may be changed; the scheduler takes those changes over, all others are dropped.
#[derive(Debug)]
pub struct Neighbours<'a> {
    chunks: &'a mut [Arc<ProtoChunk>],
}

impl<'a> Neighbours<'a> {
    /// Wraps snapshots; sorts them by position.
    pub fn new(chunks: &'a mut [Arc<ProtoChunk>]) -> Self {
        chunks.sort_unstable_by_key(|chunk| chunk.pos);
        Neighbours { chunks }
    }

    #[inline]
    fn find(&self, pos: ChunkPos) -> Option<usize> {
        self.chunks
            .binary_search_by_key(&pos, |chunk| chunk.pos)
            .ok()
    }

    /// The chunk at `pos`, if it is part of the area.
    #[inline]
    pub fn get(&self, pos: ChunkPos) -> Option<&ProtoChunk> {
        self.find(pos).map(|index| &*self.chunks[index])
    }

    /// The chunk at `pos` for writing (copied on first write if the snapshot is shared).
    #[inline]
    pub fn get_mut(&mut self, pos: ChunkPos) -> Option<&mut ProtoChunk> {
        let index = self.find(pos)?;
        Some(Arc::make_mut(&mut self.chunks[index]))
    }

    /// All chunks, sorted by position.
    pub fn iter(&self) -> impl Iterator<Item = &ProtoChunk> {
        self.chunks.iter().map(|chunk| &**chunk)
    }

    /// Number of chunks.
    pub fn len(&self) -> usize {
        self.chunks.len()
    }

    /// No chunks.
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
}

/// The three parts of [`ChunkStatus::Terrain`], in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TerrainStep {
    /// `doFill`: final density and aquifers.
    Noise,
    /// `buildSurface`: material rules (surface, bedrock, ore veins, underground bands).
    Surface,
    /// `generateCarvers` and `applyCarvingMask`.
    Carvers,
}

/// Which parts of [`ChunkStatus::Terrain`] a generator runs (all of them for Vanilla).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerrainSteps {
    /// The terrain shape.
    pub noise: bool,
    /// The surface rules.
    pub surface: bool,
    /// The carvers.
    pub carvers: bool,
}

impl TerrainSteps {
    /// Every part.
    pub const ALL: Self = Self {
        noise: true,
        surface: true,
        carvers: true,
    };

    /// Whether any part runs.
    pub fn any(self) -> bool {
        self.noise || self.surface || self.carvers
    }
}

/// Which parts of [`ChunkStatus::Features`] a generator runs (both for Vanilla).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeatureSteps {
    /// The biomes' features.
    pub features: bool,
    /// The pieces of structures.
    pub structures: bool,
}

impl FeatureSteps {
    /// Both parts.
    pub const ALL: Self = Self {
        features: true,
        structures: true,
    };
}

/// A chunk between the parts of its terrain step, for the hook of
/// [`ChunkGenerator::generate_terrain_steps`]. Arrays are dense: blocks
/// `((y - min_y) * 16 + z) * 16 + x`, noise biomes of the 4×4×4 cells `((qy * 4) + qz) * 4 + qx`.
pub trait TerrainChunk {
    /// Position.
    fn pos(&self) -> ChunkPos;
    /// Copies the block state ids out (`16 * 16 * height` entries).
    fn read_blocks(&self, out: &mut [u32]);
    /// Writes the entries that differ back; ids that name no block state are ignored.
    fn write_blocks(&mut self, blocks: &[u32]);
    /// Copies the noise biome ids out (`4 * 4 * height / 4` entries).
    fn read_biomes(&self, out: &mut [u32]);
    /// Marks a block of the chunk for post-processing (`ProtoChunk.markPosForPostProcessing`).
    fn mark_post_processing(&mut self, pos: BlockPos);
}

/// What [`ChunkGenerator::generate_terrain_steps`] calls after each part of the terrain step.
pub type TerrainHook<'a> = &'a mut dyn FnMut(TerrainStep, &mut dyn TerrainChunk);

impl TerrainChunk for ProtoChunk {
    fn pos(&self) -> ChunkPos {
        self.pos
    }

    fn read_blocks(&self, out: &mut [u32]) {
        let min_y = self.chunk.min_y();
        for (slot, i) in out.iter_mut().zip(0u32..) {
            let (x, z, y) = (i % 16, (i / 16) % 16, (i / 256).cast_signed());
            *slot = self.chunk.block(x, min_y + y, z).map_or(0, u32::from);
        }
    }

    fn write_blocks(&mut self, blocks: &[u32]) {
        let min_y = self.chunk.min_y();
        for (&state, i) in blocks.iter().zip(0u32..) {
            let Ok(id) = u16::try_from(state) else {
                continue;
            };
            if !hybrid_data::block::BlockState(id).is_valid() {
                continue;
            }
            let (x, z, y) = (i % 16, (i / 16) % 16, (i / 256).cast_signed());
            self.chunk.set_block(x, min_y + y, z, id);
        }
    }

    fn read_biomes(&self, out: &mut [u32]) {
        let Some(noise) = self.noise_biomes.as_deref() else {
            return;
        };
        for (s, biomes) in noise.iter().enumerate() {
            for i in 0..64 {
                let (x, z, y) = (i % 4, (i / 4) % 4, i / 16);
                if let Some(slot) = out.get_mut(s * 64 + i as usize) {
                    *slot = u32::from(biomes.get_at(x, y, z));
                }
            }
        }
    }

    fn mark_post_processing(&mut self, pos: BlockPos) {
        self.post_processing.push(pos);
    }
}

/// The `chunk-generator` slot: produces the generation statuses up to `Features`.
pub trait ChunkGenerator: Send + Sync {
    /// A new chunk at status `Empty`.
    fn new_chunk(&self, pos: ChunkPos) -> ProtoChunk;

    /// Runs the step to `status` for every target; all targets are at `status.parent()`, the
    /// scheduler sets their status afterwards. `neighbours` holds every chunk within the
    /// step's requirement radius at its required status, except the targets; targets are never
    /// within each other's requirement radius, unless the generator [takes
    /// groups](Self::generates_groups).
    fn generate(
        &self,
        status: ChunkStatus,
        targets: &mut [ProtoChunk],
        neighbours: &mut Neighbours<'_>,
    );

    /// Precomputes what the first steps would otherwise compute on demand (Vanilla's
    /// `ensureStructuresGenerated` when a level loads). Runs as a job when players are about to
    /// need the generator (after the start, a login); `generate` must work without it. What
    /// takes long goes on in the background after it returned, until [`Self::stop`].
    fn prepare(&self) {}

    /// The world stops: ends the background work of [`Self::prepare`] and keeps what it found
    /// for the next start. A generation step that cannot be finished without it may be given
    /// up; the generator then has [failed](Self::failed), so the step is dropped.
    fn stop(&self) {}

    /// Frees what the generator can make again when it is needed (tables, caches). Called
    /// when the server has been empty for a while; what `generate` produces must not change.
    fn release_memory(&self) {}

    /// Frees the buffers the generator reuses from job to job. Called when no generation step
    /// has run for a while (30 s) while players are online; must not change what `generate`
    /// produces.
    fn trim_idle(&self) {}

    /// Whether the generator's tables are in memory ([`ChunkGenerator::release_memory`] frees
    /// them), for `hybrid memory`; generators without such tables say `false`.
    fn tables_in_memory(&self) -> bool {
        false
    }

    /// The generation jobs running now and the heap bytes of the chunk copies they work on,
    /// for `hybrid memory`; generators that keep no such count say `(0, 0)`.
    fn jobs_in_flight(&self) -> (usize, usize) {
        (0, 0)
    }

    /// Whether chunks get their first animals when they pass the spawn step
    /// (`ChunkGenerator.spawnOriginalMobs`): Vanilla's noise generator does unless its settings
    /// disable mob generation; flat and debug worlds do not.
    fn spawns_original_mobs(&self) -> bool {
        true
    }

    /// The column a new world's spawn search starts at, when the generator chooses it
    /// (`ChunkGenerator.getOrigin`): its chunk is searched first, then the chunks around it.
    /// `None` leaves the origin to the server. Asked once, before the search.
    fn spawn_origin(&self) -> Option<BlockPos> {
        None
    }

    /// Whether [`Self::generate`] takes a group of targets that lie within each other's
    /// requirement and write radius (the chunks of one area that wait for the same step, one
    /// job instead of one each). The targets are then generated in the given order, each one
    /// seeing what the ones before it wrote. For a step that writes nothing outside its target
    /// ([`ChunkStatus::write_radius`] 0), `neighbours` also holds the other targets as they were
    /// before the step; for one that does, it holds none of them. Without it the scheduler
    /// keeps every target's requirement radius free of other targets.
    fn generates_groups(&self) -> bool {
        false
    }

    /// Whether the steps call plugin code (a plugin's generator): the world's chunk work then
    /// runs on threads at the normal OS priority, below which the compute workers may run.
    /// A plugin's threads, started from a step, inherit the priority, and steps of the world
    /// that ran at the workers' priority would wait behind them.
    fn runs_plugin_code(&self) -> bool {
        false
    }

    /// Whether plugins write blocks in the steps (a plugin's generator, chunk populators).
    /// Builds up to 0.1.0-beta.36 stored the chunks of such a world with heightmaps that miss
    /// some of those blocks: they are made anew when a chunk is loaded.
    fn plugins_write_blocks(&self) -> bool {
        self.runs_plugin_code()
    }

    /// Whether the generator failed for good (a plugin's generator returned an error, or a step
    /// was given up because the world [stops](Self::stop)): the
    /// world starts no more generation steps (chunks that need one wait; stored chunks still
    /// load) and drops a step that ran while it failed, so no chunk is kept or saved with a
    /// step missing. The other worlds go on.
    fn failed(&self) -> bool {
        false
    }

    /// The terrain step with only the parts of `steps`, calling `hook` with each target after
    /// each part (also after a part that does not run). For plugin generators that run their
    /// own steps between the built-in ones (Bukkit's `shouldGenerate*`). The default runs the
    /// whole step when any part is asked for, then the hook.
    fn generate_terrain_steps(
        &self,
        targets: &mut [ProtoChunk],
        neighbours: &mut Neighbours<'_>,
        steps: TerrainSteps,
        hook: TerrainHook<'_>,
    ) {
        if steps.any() {
            self.generate(ChunkStatus::Terrain, targets, neighbours);
        }
        for target in targets {
            for step in [
                TerrainStep::Noise,
                TerrainStep::Surface,
                TerrainStep::Carvers,
            ] {
                hook(step, target);
            }
        }
    }

    /// Gives the generator the plugins' structure hook of its world, once when the world
    /// starts; generators without structures (and wrappers that pass it on) keep the default.
    fn set_structure_hook(&self, _hook: Arc<dyn StructureHook>) {}

    /// Pushes the box (lowest and highest block) of every structure piece that reaches the
    /// chunks within `radius` of `center` to `out`: what the features step places there, also
    /// in those chunks it has not decorated yet; a piece that settles on the ground only when it
    /// is placed (a temple, an igloo) reaches over the world's whole height until then. For a
    /// step past [`ChunkStatus::StructureReferences`]; `targets` and `neighbours` are the
    /// step's, and the pieces of starts in chunks outside them are left out. Generators without
    /// structures keep the default (none).
    fn structure_pieces(
        &self,
        _center: ChunkPos,
        _radius: u32,
        _targets: &[ProtoChunk],
        _neighbours: &Neighbours<'_>,
        _out: &mut Vec<(BlockPos, BlockPos)>,
    ) {
    }

    /// Makes `biomes` the generator's biome source where it asks one beyond a chunk's own
    /// biomes (structure biome checks, carvers, `/locate biome`): Bukkit's custom biome source
    /// of a plugin generator. Once before the first chunk; other generators keep the default.
    fn set_custom_biomes(&self, _biomes: Arc<dyn CustomBiomes>) {}

    /// The features step with only the parts of `steps`. The default runs the whole step when
    /// any part is asked for.
    fn generate_features_steps(
        &self,
        targets: &mut [ProtoChunk],
        neighbours: &mut Neighbours<'_>,
        steps: FeatureSteps,
    ) {
        if steps.features || steps.structures {
            self.generate(ChunkStatus::Features, targets, neighbours);
        }
    }
}

/// A plugin's biome source ([`ChunkGenerator::set_custom_biomes`]): its biomes at single
/// 4×4×4 cells, on any thread.
pub trait CustomBiomes: Send + Sync + std::fmt::Debug {
    /// Writes the biome of each cell `quarts` names (quart X, Y, Z: block coordinates / 4) to
    /// `out`, which has one entry per cell.
    fn biomes(&self, quarts: &[[i32; 3]], out: &mut [BiomeId]);
}

/// A structure about to place its part in a generating chunk ([`StructureHook::placing`]).
#[derive(Clone, Copy, Debug)]
pub struct StructurePart<'a> {
    /// The structure's key, e.g. `minecraft:village_plains`.
    pub structure: &'a str,
    /// The chunk being generated.
    pub chunk: ChunkPos,
    /// The box of the whole structure: its lowest and highest block.
    pub bounds: (BlockPos, BlockPos),
}

/// What plugins decided about a structure's part ([`StructureHook::placing`]).
pub enum StructureDecision {
    /// Placed as always.
    Place,
    /// Left out of the chunk.
    Skip,
    /// Placed through these transformers.
    Transform(Box<dyn StructureTransform>),
}

impl std::fmt::Debug for StructureDecision {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            StructureDecision::Place => "Place",
            StructureDecision::Skip => "Skip",
            StructureDecision::Transform(_) => "Transform",
        })
    }
}

/// Plugins' changes to what a structure's part places (Bukkit's block and entity
/// transformers), on the generator thread that places it; only the part's own writes go
/// through them.
pub trait StructureTransform {
    /// The block to place at `pos` instead of `state`; `world` is the block there now.
    fn block(
        &mut self,
        pos: BlockPos,
        state: hybrid_data::block::BlockState,
        world: hybrid_data::block::BlockState,
    ) -> hybrid_data::block::BlockState;
    /// Whether the entity the part is about to add (`data`: its SNBT with `id` and `Pos`) is
    /// added; may change `data`.
    fn entity(&mut self, data: &mut String) -> bool;
}

/// Plugins' say in the structures of a world's features step (Paper's
/// `AsyncStructureSpawnEvent`, Bukkit's `AsyncStructureGenerateEvent`), held per world
/// generator ([`ChunkGenerator::set_structure_hook`]) and asked from many generator threads at
/// once.
pub trait StructureHook: Send + Sync + std::fmt::Debug {
    /// Whether a plugin listens now; without one every part is placed as always.
    fn wants(&self) -> bool;
    /// Before a structure places its part in a chunk: what to do with it.
    fn placing(&self, part: &StructurePart<'_>) -> StructureDecision;
}

/// Creates the generator of each world.
pub trait ChunkGeneratorProvider: Send + Sync {
    /// The generator of one world.
    fn create(&self, world: &WorldInfo) -> Result<Arc<dyn ChunkGenerator>, String>;

    /// The generator of one world with a plugin's `changes` to its built-in parts (the built-in
    /// parts of a plugin generator). The default takes none.
    fn create_with(
        &self,
        world: &WorldInfo,
        changes: &BuiltInChanges,
    ) -> Result<Arc<dyn ChunkGenerator>, String> {
        if changes.is_empty() {
            self.create(world)
        } else {
            Err(format!(
                "the generator of {} cannot take a plugin's changes",
                world.dimension
            ))
        }
    }
}

/// What a plugin generator changes in the built-in parts of its world's generator
/// ([`ChunkGeneratorProvider::create_with`]).
#[derive(Clone, Debug, Default)]
pub struct BuiltInChanges {
    /// Density functions sampled instead of the named density functions they replace.
    pub densities: Vec<PluginDensity>,
    /// Rules for the placed features of the features step, in order.
    pub features: Vec<FeatureRule>,
    /// The per-chunk factors of the feature and carver rules that have one
    /// ([`FeatureRule::factor`], [`CarverRule::factor`]).
    pub feature_factors: Option<Arc<dyn FeatureFactors>>,
    /// Rules for the carvers of the carvers step, in order.
    pub carvers: Vec<CarverRule>,
}

impl BuiltInChanges {
    /// Whether it changes nothing.
    pub fn is_empty(&self) -> bool {
        self.densities.is_empty() && self.features.is_empty() && self.carvers.is_empty()
    }
}

/// How often the carvers step starts the carvers a key or tag names
/// ([`BuiltInChanges::carvers`]); a later rule overrides an earlier one.
#[derive(Clone, Debug, PartialEq)]
pub struct CarverRule {
    /// A `worldgen/carver` key (`minecraft:cave`) or `#` and a tag of them.
    pub carver: String,
    /// Its start probability compared to Vanilla: 0 never, 1 Vanilla's, 2 twice as often.
    pub scale: f32,
    /// The index of the per-chunk factor ([`FeatureFactors`]) of the chunk a carver starts in
    /// that the scale is multiplied by; `None`: the scale holds everywhere.
    pub factor: Option<u32>,
}

/// How often the features step places the placed features a key or tag names
/// ([`BuiltInChanges::features`]); a later rule overrides an earlier one.
#[derive(Clone, Debug, PartialEq)]
pub struct FeatureRule {
    /// A `worldgen/placed_feature` key or `#` and a tag of them.
    pub feature: String,
    /// Placements compared to Vanilla: 0 none, 1 Vanilla's, 0.5 each with probability one
    /// half, 2.5 two runs and a third with probability one half.
    pub scale: f32,
    /// The index of the per-chunk factor ([`FeatureFactors`]) the scale is multiplied by in
    /// each decorated chunk; `None`: the scale holds everywhere.
    pub factor: Option<u32>,
}

/// What computes the per-chunk factors of feature rules ([`BuiltInChanges::feature_factors`]),
/// from many generator threads at once.
pub trait FeatureFactors: Send + Sync + std::fmt::Debug {
    /// Writes the factors for decorating the chunk `chunk` to `out` (one per index, prefilled
    /// with 1). Each factor is a pure function of the chunk. When the plugin fails, `out` holds
    /// anything and its world's generator fails ([`ChunkGenerator::failed`]).
    fn factors(&self, chunk: ChunkPos, out: &mut [f32]);
}

/// A density function a plugin computes for a world's built-in generator in place of a named
/// density function of its noise settings ([`BuiltInChanges::densities`]).
#[derive(Clone, Debug)]
pub struct PluginDensity {
    /// What it replaces: a noise router field (`final_density`, `depth`, ...) or a
    /// `worldgen/density_function` key (`minecraft:overworld/offset`).
    pub target: String,
    /// Its type, `<plugin>:<name>`.
    pub function: String,
    /// The least value it can have.
    pub min: f32,
    /// The greatest value it can have.
    pub max: f32,
    /// The axes its value depends on: bit 1 X, 2 Y, 4 Z.
    pub axes: u8,
    /// Whether it wraps what it replaces: its source gets the replaced function's values at
    /// the points it samples and returns its own. Its values then lie within its bounds or the
    /// replaced function's, and depend on the axes of both.
    pub wraps: bool,
    /// Identifies what it computes across starts: the plugin's code and the settings its
    /// values depend on. `None` when the plugin does not tell: nothing derived from its values
    /// may be kept for the next start.
    pub key: Option<u64>,
    /// Computes its values.
    pub source: Arc<dyn DensitySource>,
}

/// What computes a [`PluginDensity`], from many generator threads at once.
pub trait DensitySource: Send + Sync + std::fmt::Debug {
    /// Writes the values at `count` points per axis (X, Y, Z) from the block `min` in steps of
    /// `step` blocks to `out`, Y fastest, then X, then Z. Each value is a pure function of its
    /// position (and, when it wraps ([`PluginDensity::wraps`]), of the replaced function's
    /// value there, which `out` holds on entry). When the plugin fails, `out` holds anything
    /// and its world's generator fails ([`ChunkGenerator::failed`]).
    fn sample(&self, min: [i32; 3], step: [i32; 3], count: [i32; 3], out: &mut [f32]);

    /// Whether a call failed so far: what was computed since may be wrong.
    fn failed(&self) -> bool {
        false
    }
}

/// The built-in stand-in generator until Vanilla's noise generator fills the slot: flat
/// layers from the bottom of the world (no layers: a void world), the default biome.
#[derive(Debug)]
pub struct FlatGenerator {
    world: WorldInfo,
    template: Chunk,
}

impl FlatGenerator {
    /// Vanilla's classic superflat layers: bedrock, two dirt, grass block.
    pub fn classic(world: &WorldInfo) -> Self {
        use hybrid_data::block::ids;
        Self::new(
            world,
            &[
                ids::BEDROCK.default_state().0,
                ids::DIRT.default_state().0,
                ids::DIRT.default_state().0,
                ids::GRASS_BLOCK.default_state().0,
            ],
        )
    }

    /// A generator with these layers, bottom first.
    pub fn new(world: &WorldInfo, layers: &[BlockStateId]) -> Self {
        let mut template = Chunk::new(world.min_y, world.height, world.default_biome, world.air);
        for (y, &state) in (world.min_y..).zip(layers) {
            for z in 0..16 {
                for x in 0..16 {
                    template.set_block(x, y, z, state);
                }
            }
        }
        FlatGenerator {
            world: world.clone(),
            template,
        }
    }
}

impl ChunkGenerator for FlatGenerator {
    fn new_chunk(&self, pos: ChunkPos) -> ProtoChunk {
        ProtoChunk {
            chunk: self.template.clone(),
            ..ProtoChunk::empty(pos, &self.world)
        }
    }

    fn generate(&self, _: ChunkStatus, _: &mut [ProtoChunk], _: &mut Neighbours<'_>) {}

    fn spawns_original_mobs(&self) -> bool {
        false
    }
}

/// Provider of [`FlatGenerator`] with the classic layers.
#[derive(Debug, Default)]
pub struct FlatGeneratorProvider;

impl ChunkGeneratorProvider for FlatGeneratorProvider {
    fn create(&self, world: &WorldInfo) -> Result<Arc<dyn ChunkGenerator>, String> {
        Ok(Arc::new(FlatGenerator::classic(world)))
    }
}

/// The `light-engine` slot. Results of initial light are combined by taking the maximum of
/// every light level, so jobs of neighbouring chunks may run at the same time.
pub trait LightEngine: Send + Sync {
    /// Prepares the light layers of the targets (the step to `InitializeLight`): sky light
    /// layers at and below the highest non-empty section and all block light layers start at
    /// 0; sky light layers above stay absent, which means full sky light.
    fn initialize_light(&self, targets: &mut [ProtoChunk]);

    /// Initial light of the targets (the step to `Light`): propagates the targets' own light
    /// sources through them and their neighbours within 1 chunk. Neighbours are at
    /// `InitializeLight` or later; light written into them is kept.
    fn light_chunks(&self, targets: &mut [ProtoChunk], neighbours: &mut Neighbours<'_>);

    /// Updates the light after the block changes at `changes`. `area` holds the chunks within 1
    /// of every changed chunk (light travels 15 blocks) with the blocks after the changes and
    /// the light before them, which was right for the blocks before. Chunks before
    /// `InitializeLight` have no light layers and take no light. Returns the new light of every
    /// chunk whose light changes; the runtime applies it unless the light of one of them
    /// changed meanwhile, in which case it asks again.
    fn relight(&self, changes: &[BlockPos], area: &Neighbours<'_>) -> Vec<(ChunkPos, ChunkLight)>;

    /// Whether changing a block from `old` to `new` can change any light level. The runtime
    /// only recomputes the light around changes where this is `true` (the default).
    fn changes_light(&self, old: BlockStateId, new: BlockStateId) -> bool {
        let _ = (old, new);
        true
    }

    /// Frees the buffers the engine reuses from job to job. Called when no chunk job has run
    /// for a while and when the server is empty; light results must not change.
    fn release_memory(&self) {}
}

/// Creates the light engine of each world.
pub trait LightEngineProvider: Send + Sync {
    /// The light engine of one world.
    fn create(&self, world: &WorldInfo) -> Arc<dyn LightEngine>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pyramid_matches_vanilla() {
        use ChunkStatus::*;
        // `GENERATION_PYRAMID.getStepTo(FULL).accumulatedDependencies()`.
        let full = Full.accumulated();
        assert_eq!(full.len(), RADIUS_AROUND_FULL as usize + 1);
        assert_eq!(&full[..4], [Spawn, InitializeLight, Terrain, Biomes]);
        assert!(full[4..].iter().all(|&s| s == StructureStarts));
        assert_eq!(ChunkStatus::around_full(1), Some(InitializeLight));
        assert_eq!(ChunkStatus::around_full(12), None);
        for status in ChunkStatus::ALL {
            let reach = (0..=RADIUS_AROUND_FULL)
                .rev()
                .find(|&d| ChunkStatus::around_full(d).is_some_and(|s| s >= status));
            assert_eq!(reach, Some(u32::from(status.reach())), "{status:?}");
        }
        assert_eq!(ChunkStatus::by_name("terrain"), Some(Terrain));
    }
}
