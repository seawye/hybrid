//! The `chunk-generator` slot backed by Vanilla's noise generator.
//!
//! The chunk runtime drives the status pyramid; this adapter runs the [`Stage`](crate::Stage)s of
//! a [`TerrainGenerator`] for the statuses they produce. Blocks and biomes live in the runtime's
//! chunk between the steps; what else a [`ProtoChunk`] carries from the terrain stage on (world
//! generation heightmaps, block entity data, scheduled ticks) stays with the chunk as its
//! [`GenerationState`] until it becomes `Full`; scheduled ticks and post-processing marks are
//! also copied into the runtime's chunk after every step, where storage and the live world find
//! them.
//!
//! Structure data is kept in the chunk's stored tags ([`slots::ProtoChunk::extra`]) as Vanilla
//! saves it: `structures` (`starts` with their pieces, `References`) and the `entities` that
//! generation added. Starts are shared between the chunks they reach, and pieces remember what
//! they did while they were placed, so the generator keeps every start it made (or regenerated
//! for a chunk from storage; starts are a function of the seed) by chunk.

use hybrid_base::jcast;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hybrid_nbt::{Budget, Compound, List, Tag};
use rustc_hash::FxHashMap;

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::slots::{
    self, BlockEntityData, ChunkGenerator, ChunkStatus, FeatureSteps, GenerationState, Neighbours,
    SavedTick, TerrainChunk, TerrainHook, TerrainSteps, WorldInfo,
};
use hybrid_chunk::{Biomes, Chunk, Heightmap, HeightmapKind, PalettedContainer, Section};
use hybrid_data::block::{BlockId, BlockState};
use hybrid_data::registry::BLOCK_ENTITY_TYPE;

use crate::blending::Area;
use crate::feature::mobs::StructureMobs;
use crate::feature::region::FarBlocks;
use crate::generator::TerrainMemo;
use crate::proto::ProtoTick;
use crate::structure::long_set::LongOpenHashSet;
use crate::structure::rings::SearchControl;
use crate::structure::start::ChunkStarts;
use crate::structure::{NeighbourStarts, ReferencedStarts, StructureId, StructureRegistry};
use crate::{NeighbourBiomes, ProtoChunk, TerrainGenerator, TerrainJob};

mod in_flight;
use in_flight::{InFlight, Job};

/// Chunks whose starts the generator keeps at most; beyond, it forgets them all and regenerates
/// them when they are needed again.
const MAX_KEPT_STARTS: usize = 1 << 18;

/// How long a stopping world waits for its ring searches to end.
const STOP_WAIT: Duration = Duration::from_secs(2);

/// Builds the terrain generator of a world.
type Build = Box<dyn Fn() -> Result<TerrainGenerator, crate::Error> + Send + Sync>;

/// The terrain generator of a world, shared by the chunk generator slot and the world's
/// simulation (`/locate`, maps, jigsaw blocks).
///
/// One made with [`SharedTerrain::rebuildable`] can be [released](SharedTerrain::release) while
/// nobody needs it (an empty server frees its tables that way). The next use builds it again
/// from the same data; what the old one had searched for (spawn origin, stronghold rings) is
/// taken over, so nothing it answers changes.
#[derive(Clone)]
pub struct SharedTerrain(Arc<TerrainSlot>);

struct TerrainSlot {
    build: Option<Build>,
    /// Only held briefly: never while the generator is built, so releasing it or asking
    /// whether it is there never waits for a build (a background build runs at the workers'
    /// lower OS priority and can take long on a busy host).
    current: Mutex<Option<Arc<TerrainGenerator>>>,
    /// Held while the generator is built, so one build runs at a time and the callers of
    /// [`SharedTerrain::get`] that come meanwhile wait for it.
    building: Mutex<()>,
    /// Changes (under `current`) when what a build must start from changes
    /// ([`SharedTerrain::set_custom_biomes`]): a build that started before is not kept.
    epoch: std::sync::atomic::AtomicU64,
    memo: Mutex<TerrainMemo>,
    /// Where the memo is kept across starts ([`SharedTerrain::persist_memo`]).
    memo_file: Mutex<Option<MemoFile>>,
    /// A plugin's biome source ([`SharedTerrain::set_custom_biomes`]).
    custom_biomes: std::sync::OnceLock<Arc<dyn slots::CustomBiomes>>,
    /// The start values of the structures' mobs ([`SharedTerrain::set_structure_mobs`]).
    structure_mobs: std::sync::OnceLock<Arc<dyn StructureMobs>>,
    /// Ends the ring searches of every generator built here ([`SharedTerrain::stop_searches`]).
    control: Arc<SearchControl>,
    /// Disconnected when the thread of [`SharedTerrain::search_structures`] ended.
    searching: Mutex<Option<Receiver<()>>>,
}

impl TerrainSlot {
    fn new(build: Option<Build>, current: Option<TerrainGenerator>) -> Self {
        let control = Arc::<SearchControl>::default();
        let current = current.map(|mut generator| {
            generator.set_search_control(Arc::clone(&control));
            Arc::new(generator)
        });
        Self {
            build,
            current: Mutex::new(current),
            building: Mutex::default(),
            epoch: std::sync::atomic::AtomicU64::new(0),
            memo: Mutex::default(),
            memo_file: Mutex::default(),
            custom_biomes: std::sync::OnceLock::new(),
            structure_mobs: std::sync::OnceLock::new(),
            control,
            searching: Mutex::default(),
        }
    }
}

impl Drop for TerrainSlot {
    /// Nobody can use what a search still running finds.
    fn drop(&mut self) {
        self.control.stop();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The file a memo is kept in, the key of the generator, and how many ring positions the file
/// holds.
struct MemoFile {
    path: std::path::PathBuf,
    key: u64,
    rings: usize,
}

impl std::fmt::Debug for SharedTerrain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedTerrain")
            .field("rebuildable", &self.0.build.is_some())
            .field("built", &self.is_built())
            .finish()
    }
}

impl From<TerrainGenerator> for SharedTerrain {
    /// A generator that stays in memory.
    fn from(generator: TerrainGenerator) -> Self {
        Self(Arc::new(TerrainSlot::new(None, Some(generator))))
    }
}

impl SharedTerrain {
    /// A generator made by `build` now and again after every [`Self::release`]. `build` must
    /// return the same generator every time (same packs, dimension and seed).
    pub fn rebuildable(
        build: impl Fn() -> Result<TerrainGenerator, crate::Error> + Send + Sync + 'static,
    ) -> Result<Self, crate::Error> {
        let generator = build()?;
        let slot = TerrainSlot::new(Some(Box::new(build)), Some(generator));
        Ok(Self(Arc::new(slot)))
    }

    /// Like [`Self::rebuildable`], but not built yet: the first [`Self::get`] builds it (a
    /// server start has a worker do that while it goes on, #325), and callers that come
    /// meanwhile wait for that build.
    ///
    /// # Panics
    /// That first [`Self::get`] panics if `build` fails.
    pub fn deferred(
        build: impl Fn() -> Result<TerrainGenerator, crate::Error> + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(TerrainSlot::new(Some(Box::new(build)), None)))
    }

    /// The generator; built first if it was released (other callers wait for that build).
    ///
    /// # Panics
    /// If the build that worked before fails now (the data pack files changed below the
    /// running server).
    #[allow(
        clippy::expect_used,
        clippy::panic,
        reason = "documented: only a rebuildable generator is released, and it is rebuilt from the data that built it at startup"
    )]
    pub fn get(&self) -> Arc<TerrainGenerator> {
        use std::sync::atomic::Ordering;
        loop {
            if let Some(generator) = self.current() {
                return generator;
            }
            let _building = self
                .0
                .building
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let epoch = {
                let current = self
                    .0
                    .current
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                // Built by the caller this one waited for.
                if let Some(generator) = &*current {
                    return Arc::clone(generator);
                }
                self.0.epoch.load(Ordering::Acquire)
            };
            let build = self.0.build.as_ref().expect("only rebuildable is released");
            let generator = match build() {
                Ok(mut generator) => {
                    generator.set_search_control(Arc::clone(&self.0.control));
                    Arc::new(generator)
                }
                Err(e) => panic!("cannot build the terrain generator: {e}"),
            };
            generator.restore(&self.0.memo.lock().unwrap_or_else(PoisonError::into_inner));
            let mut current = self
                .0
                .current
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if self.0.epoch.load(Ordering::Acquire) != epoch {
                // A plugin's biomes came meanwhile: built again with them.
                continue;
            }
            if let Some(biomes) = self.0.custom_biomes.get() {
                generator.set_custom_biomes(Arc::clone(biomes));
            }
            *current = Some(Arc::clone(&generator));
            return generator;
        }
    }

    /// Makes a plugin's biomes the generator's biome source outside the biome step (Bukkit's
    /// custom biome source), once before the first chunk. What was searched with the built-in
    /// biomes (stronghold rings) is searched again and no longer kept across starts: the
    /// plugin's answers have no key.
    pub fn set_custom_biomes(&self, biomes: Arc<dyn slots::CustomBiomes>) {
        if self.0.custom_biomes.set(Arc::clone(&biomes)).is_err() {
            return;
        }
        *self.0.memo.lock().unwrap_or_else(PoisonError::into_inner) = TerrainMemo::default();
        *self
            .0
            .memo_file
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
        let mut current = self
            .0
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if self.0.build.is_some() {
            // Built again with the plugin's biomes and nothing searched yet.
            *current = None;
            self.0
                .epoch
                .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        } else if let Some(generator) = &*current {
            generator.set_custom_biomes(biomes);
        }
    }

    /// Searches the ring positions (strongholds) that are not known yet on a thread of its own,
    /// at a low OS priority, and keeps them ([`Self::persist_memo`]); nothing if that runs
    /// already. Builds the generator first if it was released.
    pub fn search_structures(&self) {
        if self.0.control.stopped() {
            return;
        }
        let terrain = self.get();
        let mut searching = lock(&self.0.searching);
        // Read under the lock: a search that just ended has restored what it found.
        let running = searching
            .as_ref()
            .is_some_and(|ended| ended.try_recv() == Err(TryRecvError::Empty));
        if running || terrain.structures_prepared() {
            return;
        }
        let slot = Arc::downgrade(&self.0);
        let (running, ended) = std::sync::mpsc::channel::<()>();
        let search = move || {
            // Dropped when the search ends, also by a panic.
            let _running = running;
            let started = hybrid_platform::time::now();
            terrain.prepare_structures();
            log::debug!(
                "structure ring searches ended after {:.0?}",
                started.elapsed()
            );
            // Gone: the world was dropped without a stop.
            if let Some(slot) = slot.upgrade() {
                Self(slot).keep_searched(&terrain);
            }
        };
        match hybrid_platform::thread::named("structure-search".to_owned()).spawn(search) {
            Ok(_) => *searching = Some(ended),
            Err(e) => log::warn!("cannot search structures ahead: {e}"),
        }
    }

    /// Waits for the search of [`Self::search_structures`], if one runs.
    pub fn finish_search(&self) {
        let ended = lock(&self.0.searching).take();
        if let Some(ended) = ended {
            // Nothing is ever sent: this returns when the thread drops its end.
            let _ = ended.recv();
        }
    }

    /// Ends the ring searches for good (the world stops) and keeps what they found so far.
    /// Generation steps that still need one end without it ([`Self::search_given_up`]). A call
    /// into a plugin cannot be broken off, and at the searches' low priority one can last long on
    /// a busy host: after [`STOP_WAIT`] it is left to end on its own, its result unused.
    pub fn stop_searches(&self) {
        self.0.control.stop();
        let ended = lock(&self.0.searching).take();
        if let Some(ended) = ended {
            let _ = ended.recv_timeout(STOP_WAIT);
        }
        if let Some(generator) = self.current() {
            self.keep_searched(&generator);
        }
        // A search left to end writes nothing into the folder of a world that is gone.
        *lock(&self.0.memo_file) = None;
    }

    /// Whether a generation step ended without a ring position it needed
    /// ([`Self::stop_searches`]).
    pub fn search_given_up(&self) -> bool {
        self.0.control.gave_up()
    }

    /// Keeps what `generator` searched for: for the generator in memory now and later ones, and
    /// in the file of [`Self::persist_memo`].
    fn keep_searched(&self, generator: &TerrainGenerator) {
        if generator.custom_biomes().is_some() != self.0.custom_biomes.get().is_some() {
            // Searched before the plugin's biomes came.
            return;
        }
        let memo = {
            let mut memo = lock(&self.0.memo);
            memo.merge(generator.memo());
            memo.clone()
        };
        if let Some(current) = self.current() {
            current.restore(&memo);
        }
        self.save_memo(&memo);
    }

    /// Gives the mobs of structures in new chunks their start values by the game's rules, once
    /// before the first chunk.
    pub fn set_structure_mobs(&self, mobs: Arc<dyn StructureMobs>) {
        let _ = self.0.structure_mobs.set(mobs);
    }

    /// Keeps what the generator searched for (stronghold rings, spawn origin) in `path` across
    /// starts, for the generator identified by `key` (it must change with anything that changes
    /// the searches' results: seed, packs, dimension, this code). Takes the file's memo over now
    /// if it was written for `key`, so the next start searches for nothing.
    pub fn persist_memo(&self, path: std::path::PathBuf, key: u64) {
        let loaded = hybrid_platform::fs::read(&path)
            .ok()
            .and_then(|bytes| TerrainMemo::decode(&bytes, key));
        let rings = loaded.as_ref().map_or(0, TerrainMemo::rings_found);
        if let Some(memo) = loaded {
            if let Some(generator) = self.current() {
                generator.restore(&memo);
            }
            *self.0.memo.lock().unwrap_or_else(PoisonError::into_inner) = memo;
        }
        *self
            .0
            .memo_file
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(MemoFile { path, key, rings });
    }

    /// Writes `memo` to the file of [`Self::persist_memo`] if it has ring positions the file
    /// does not hold yet.
    fn save_memo(&self, memo: &TerrainMemo) {
        let mut file = self
            .0
            .memo_file
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let rings = memo.rings_found();
        let Some(file) = file.as_mut().filter(|f| f.rings < rings) else {
            return;
        };
        file.rings = rings;
        let temp = file.path.with_extension("tmp");
        let written = file
            .path
            .parent()
            .map_or(Ok(()), hybrid_platform::fs::create_dir_all)
            .and_then(|()| hybrid_platform::fs::write(&temp, memo.encode(file.key)))
            .and_then(|()| hybrid_platform::fs::rename(&temp, &file.path));
        if let Err(e) = written {
            log::debug!(
                "cannot keep the generator memo in {}: {e}",
                file.path.display()
            );
        }
    }

    /// The generator if it is in memory (without building it).
    pub fn current(&self) -> Option<Arc<TerrainGenerator>> {
        self.0
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Whether the generator is in memory.
    pub fn is_built(&self) -> bool {
        self.0
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// Frees the generator if it can be built again; jobs that use it right now keep it until
    /// they end. Returns whether it was freed.
    pub fn release(&self) -> bool {
        if self.0.build.is_none() {
            return false;
        }
        let mut current = self
            .0
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(generator) = current.take() else {
            return false;
        };
        lock(&self.0.memo).merge(generator.memo());
        true
    }
}

/// Vanilla's `NoiseBasedChunkGenerator` in the `chunk-generator` slot.
#[derive(Debug)]
pub struct VanillaChunkGenerator {
    terrain: SharedTerrain,
    world: WorldInfo,
    /// `WorldOptions.generateStructures`.
    structures: bool,
    /// The structure starts of chunks past `StructureStarts`, by chunk.
    starts: Mutex<FxHashMap<ChunkPos, ChunkStarts>>,
    /// Whether the settings allow mobs at generation, read once.
    original_mobs: std::sync::OnceLock<bool>,
    /// The plugins' structure hook of the world, set once when it starts.
    structure_hook: std::sync::OnceLock<Arc<dyn slots::StructureHook>>,
    /// The jobs running and their chunk copies.
    in_flight: InFlight,
}

impl VanillaChunkGenerator {
    /// The slot implementation for one world; `generator` must be built for the same dimension
    /// height and biome registry as `world`. Structures are generated.
    pub fn new(generator: impl Into<SharedTerrain>, world: WorldInfo) -> Self {
        Self {
            terrain: generator.into(),
            world,
            structures: true,
            starts: Mutex::default(),
            original_mobs: std::sync::OnceLock::new(),
            structure_hook: std::sync::OnceLock::new(),
            in_flight: InFlight::default(),
        }
    }

    /// Whether structures are generated (`generate_structures` of the world).
    #[must_use]
    pub fn with_structures(mut self, enabled: bool) -> Self {
        self.structures = enabled;
        self
    }

    /// The wrapped generator.
    pub fn generator(&self) -> Arc<TerrainGenerator> {
        self.terrain.get()
    }

    /// The wrapped generator, shared (for `/locate` on the world's thread).
    pub fn shared(&self) -> SharedTerrain {
        self.terrain.clone()
    }

    /// `WorldOptions.generateStructures`.
    pub fn generates_structures(&self) -> bool {
        self.structures
    }
}

/// The chunks around a features area ([`FarBlocks`]): those the decorations of a group took
/// so far as they are now, the others as the job got them.
struct FarNeighbours<'n, 'a> {
    working: &'n FxHashMap<ChunkPos, ProtoChunk>,
    targets: &'n [slots::ProtoChunk],
    neighbours: &'n Neighbours<'a>,
}

impl FarBlocks for FarNeighbours<'_, '_> {
    fn far_block(&self, pos: BlockPos) -> Option<BlockState> {
        let at = ChunkPos::new(pos.x >> 4, pos.z >> 4);
        if let Some(proto) = self.working.get(&at) {
            // Outside the build height a `ProtoChunk` answers void air.
            return Some(if proto.is_outside(pos.y) {
                crate::proto::void_air()
            } else {
                proto.block(pos.x, pos.y, pos.z)
            });
        }
        let chunk = chunk_at(self.targets, self.neighbours, at)?;
        let (x, z) = ((pos.x & 15).cast_unsigned(), (pos.z & 15).cast_unsigned());
        Some(match chunk.chunk.block(x, pos.y, z) {
            Some(state) => BlockState(state),
            // Outside the build height: `LevelChunk` answers air, `ProtoChunk` void air.
            None if chunk.status == ChunkStatus::Full => BlockState::AIR,
            None => crate::proto::void_air(),
        })
    }
}

/// The chunk at `pos` among the targets of a step and their neighbours.
fn chunk_at<'c>(
    targets: &'c [slots::ProtoChunk],
    neighbours: &'c Neighbours<'_>,
    pos: ChunkPos,
) -> Option<&'c slots::ProtoChunk> {
    targets
        .iter()
        .find(|target| target.pos == pos)
        .or_else(|| neighbours.get(pos))
}

fn state(chunk: &slots::ProtoChunk) -> Option<&ProtoChunk> {
    chunk
        .generation
        .as_ref()
        .and_then(|g| g.state.downcast_ref::<ProtoChunk>())
}

/// The stored tags of a chunk ([`slots::ProtoChunk::extra`]) as a compound.
fn extra(chunk: &slots::ProtoChunk) -> Compound {
    chunk
        .extra
        .as_ref()
        .and_then(|bytes| hybrid_nbt::read::read_network(&mut &bytes[..], &mut Budget::file()).ok())
        .and_then(|tag| match tag {
            Some(Tag::Compound(c)) => Some(c),
            _ => None,
        })
        .unwrap_or_default()
}

/// The runtime's chunk as a proto chunk: its sections plus the generation state it carries, or
/// (for chunks that come from storage) one derived from its blocks. Without the starts and
/// references of chunks from storage; [`VanillaChunkGenerator::take`] adds them. `job` counts
/// the sections' bytes (a write copies a section).
fn take(chunk: &slots::ProtoChunk, job: &Job<'_>) -> ProtoChunk {
    // A dense chunk's sections hold only its biomes; sections and dense blocks are shared
    // until written.
    let dense = chunk.chunk.dense_blocks().cloned();
    let sections: Vec<Arc<Section>> = chunk.chunk.biome_sections().to_vec();
    job.hold(sections.iter().map(|s| s.heap_bytes()).sum());
    if let Some(state) = chunk
        .generation
        .as_ref()
        .and_then(|g| g.state.downcast_ref::<ProtoChunk>())
    {
        let mut proto = state.clone();
        proto.set_sections(sections);
        proto.set_dense(dense);
        proto.set_noise_biome_sections(noise_biomes(chunk));
        if chunk.plugin_writes.blocks {
            proto.follow_heightmaps(chunk.chunk.heightmaps(), chunk.plugin_writes.terrain);
            proto.follow_block_entities(chunk.block_entities.iter().filter_map(|stored| {
                let tag = hybrid_nbt::read::read_network(&mut &stored.nbt[..], &mut Budget::file());
                match tag {
                    Ok(Some(Tag::Compound(data))) if data.get("id").is_some() => {
                        Some((stored.pos, data))
                    }
                    _ => None,
                }
            }));
        }
        // `put` left the chunk's marks equal to the state's; a plugin generator's parts
        // appended theirs since.
        for pos in chunk
            .post_processing
            .iter()
            .skip(proto.post_processing().len())
        {
            proto.mark_post_processing(pos.x, pos.y, pos.z);
        }
        proto
    } else {
        debug_assert!(dense.is_none(), "dense chunk without generation state");
        let mut proto = ProtoChunk::from_sections(
            chunk.pos,
            chunk.chunk.min_y(),
            sections,
            chunk.status >= ChunkStatus::Terrain,
        );
        if chunk.biome_retrogen {
            proto.prime_wg_heightmaps();
        } else if !chunk.plugin_writes.terrain {
            // Not a plugin's terrain of this run: its heightmaps are the ones just primed.
            proto.defer_wg_heightmaps();
        }
        proto.set_noise_biome_sections(noise_biomes(chunk));
        for tick in &chunk.block_ticks {
            proto
                .block_ticks_mut()
                .schedule(BlockId(tick.kind), tick.pos, tick.priority);
        }
        for tick in &chunk.fluid_ticks {
            proto
                .fluid_ticks_mut()
                .schedule(tick.kind, tick.pos, tick.priority);
        }
        for pos in &chunk.post_processing {
            proto.mark_post_processing(pos.x, pos.y, pos.z);
        }
        proto
    }
}

/// The noise biomes of the runtime's chunk, if it has them.
fn noise_biomes(chunk: &slots::ProtoChunk) -> Vec<PalettedContainer<Biomes>> {
    chunk
        .noise_biomes
        .as_deref()
        .map_or_else(Vec::new, <[_]>::to_vec)
}

/// Hands a proto chunk back to the runtime's chunk: the sections (light kept), its noise
/// biomes, its block entities and the rest as generation state.
fn put(chunk: &mut slots::ProtoChunk, mut proto: ProtoChunk) {
    // Generation ticks are stored with delay 0 (`ProtoChunkTicks`); the ones the chunk was
    // loaded with keep their delay (the first of a kind and position, as `ProtoChunkTicks.load`).
    fn delays(ticks: &[SavedTick]) -> FxHashMap<(u16, BlockPos), i32> {
        let mut delays = FxHashMap::default();
        if ticks.iter().any(|t| t.delay != 0) {
            for t in ticks {
                delays.entry((t.kind, t.pos)).or_insert(t.delay);
            }
        }
        delays
    }
    fn saved<T>(
        delays: &FxHashMap<(u16, BlockPos), i32>,
        kind: u16,
        tick: &ProtoTick<T>,
    ) -> SavedTick {
        SavedTick {
            kind,
            pos: tick.pos,
            delay: delays.get(&(kind, tick.pos)).copied().unwrap_or(0),
            priority: tick.priority,
        }
    }
    let noise = proto.take_noise_biomes();
    chunk.noise_biomes = (!noise.is_empty()).then(|| Arc::from(noise));
    // Heightmaps the proto chunk kept exact need no new prime from the blocks.
    let height = proto.height().cast_unsigned();
    let stored = std::array::from_fn(|id| {
        let kind = *HeightmapKind::ALL
            .iter()
            .find(|k| usize::from(k.id()) == id)?;
        let heights = proto.exact_final_heightmap(kind)?;
        let mut map = Heightmap::new(height);
        for z in 0..16 {
            for x in 0..16 {
                map.set(
                    x,
                    z,
                    (heights[(x + z * 16) as usize] - proto.min_y()).cast_unsigned(),
                );
            }
        }
        Some(map)
    });
    let (sections, dense) = proto.take_parts();
    let (min_section, light) = (chunk.chunk.min_section(), chunk.chunk.light().clone());
    chunk.chunk = match dense {
        Some(dense) => Chunk::from_dense(min_section, sections, dense, light, stored),
        None => Chunk::from_stored(min_section, sections, light, stored),
    };
    let block_entity_of = |chunk: &Chunk, pos: BlockPos| {
        chunk
            .block(
                (pos.x & 15).cast_unsigned(),
                pos.y,
                (pos.z & 15).cast_unsigned(),
            )
            .map(|state| BlockState(state).block().info().block_entity)
            .filter(|&kind| kind != u16::MAX)
    };
    for (&pos, data) in proto.block_entities() {
        let id = data.get("id").and_then(|id| id.as_str());
        // A `DUMMY` placeholder becomes a new block entity of the block's type when the chunk
        // becomes live (`LevelChunk.promotePendingBlockEntity`).
        let (kind, placeholder) = if id == Some("DUMMY") {
            let Some(kind) = block_entity_of(&chunk.chunk, pos) else {
                continue;
            };
            let Some(name) = BLOCK_ENTITY_TYPE.name(kind) else {
                continue;
            };
            let tag = Compound::new()
                .with("id", name)
                .with("x", pos.x)
                .with("y", pos.y)
                .with("z", pos.z);
            (kind, Some(tag))
        } else {
            let Some(kind) = id.and_then(|id| BLOCK_ENTITY_TYPE.id(id)) else {
                continue;
            };
            (kind, None)
        };
        let mut nbt = Vec::new();
        if hybrid_nbt::write::write_network_compound(placeholder.as_ref().unwrap_or(data), &mut nbt)
            .is_err()
        {
            continue;
        }
        chunk.block_entities.retain(|b| b.pos != pos);
        chunk.block_entities.push(BlockEntityData {
            pos,
            kind: Some(kind),
            nbt: nbt.into(),
        });
    }
    // Block entities of blocks a later write replaced (`setBlock` removed them in the proto chunk).
    chunk
        .block_entities
        .retain(|b| b.kind.is_some() && block_entity_of(&chunk.chunk, b.pos) == b.kind);
    let block_delays = delays(&chunk.block_ticks);
    chunk.block_ticks = proto
        .block_ticks()
        .ticks()
        .iter()
        .map(|t| saved(&block_delays, t.kind.0, t))
        .collect();
    let fluid_delays = delays(&chunk.fluid_ticks);
    chunk.fluid_ticks = proto
        .fluid_ticks()
        .ticks()
        .iter()
        .map(|t| saved(&fluid_delays, t.kind, t))
        .collect();
    chunk.post_processing = proto
        .post_processing()
        .iter()
        .map(|&(x, y, z)| BlockPos::new(x, y, z))
        .collect();
    chunk.generation = Some(GenerationState {
        heap_bytes: proto.state_heap_bytes(),
        state: Arc::new(proto),
    });
    chunk.plugin_writes = slots::PluginWrites::default();
}

/// `packStructureData`: the chunk's `structures` tag.
fn structure_data(registry: &StructureRegistry, proto: &ProtoChunk) -> Compound {
    let mut starts = Compound::new();
    for (structure, start) in proto.structure_starts() {
        starts.insert(
            registry.structure(*structure).name.as_str(),
            start.create_tag(),
        );
    }
    let mut references = Compound::new();
    for (structure, set) in proto.structure_references() {
        if !set.is_empty() {
            references.insert(
                registry.structure(*structure).name.as_str(),
                set.iter().collect::<Vec<i64>>(),
            );
        }
    }
    Compound::new()
        .with("starts", starts)
        .with("References", references)
}

/// The biomes of the 3×3 chunks around `target`, which the runtime provides at
/// [`ChunkStatus::Biomes`] or later.
fn neighbour_biomes(target: &slots::ProtoChunk, neighbours: &Neighbours<'_>) -> NeighbourBiomes {
    #[allow(
        clippy::panic,
        reason = "the scheduler runs the terrain stage only once the neighbours have biomes"
    )]
    let chunks = std::array::from_fn(|i| {
        let (dx, dz) = (jcast::len(i) % 3 - 1, jcast::len(i) / 3 - 1);
        let chunk: &slots::ProtoChunk = if (dx, dz) == (0, 0) {
            target
        } else {
            let pos = ChunkPos::new(target.pos.x + dx, target.pos.z + dz);
            neighbours
                .get(pos)
                .unwrap_or_else(|| panic!("terrain of {:?} needs biomes of {pos:?}", target.pos))
        };
        hybrid_chunk::biome_zoom::noise_sections(chunk)
    });
    NeighbourBiomes::new(target.chunk.min_section(), chunks)
}

impl VanillaChunkGenerator {
    /// [`take`] plus the starts and references of a chunk from storage.
    fn take(&self, chunk: &slots::ProtoChunk, job: &Job<'_>) -> ProtoChunk {
        let mut proto = take(chunk, job);
        let stored = state(chunk).is_none() && chunk.status >= ChunkStatus::StructureStarts;
        // [`Self::put`] writes the whole list again.
        if (stored || chunk.plugin_writes.entities)
            && let Some(Tag::List(List(entities))) = extra(chunk).remove("entities")
        {
            let compound = |entity| match entity {
                Tag::Compound(entity) => Some(entity),
                _ => None,
            };
            proto.set_entities(entities.into_iter().filter_map(compound).collect());
        }
        if stored {
            for (structure, start) in self.starts_of(chunk) {
                proto.set_start_for_structure(structure, start);
            }
            if chunk.status >= ChunkStatus::StructureReferences {
                self.read_references(chunk, &mut proto);
            }
        }
        proto
    }

    /// [`put`] plus the chunk's structure data and generation entities in its stored tags.
    fn put(&self, chunk: &mut slots::ProtoChunk, proto: ProtoChunk) {
        // References are final after their step and only starts carry pieces that change while
        // they are placed: without starts and new entities the tags an earlier step of this
        // generation stored stay as they are.
        if chunk.status >= ChunkStatus::StructureReferences
            && chunk.extra.is_some()
            && state(chunk).is_some()
            && proto.structure_starts().is_empty()
            && proto.entities().is_empty()
        {
            put(chunk, proto);
            return;
        }
        let mut tags = extra(chunk);
        tags.insert(
            "structures",
            structure_data(self.terrain.get().structures(), &proto),
        );
        if !proto.entities().is_empty() {
            let entities = proto
                .entities()
                .iter()
                .cloned()
                .map(Tag::Compound)
                .collect();
            tags.insert("entities", Tag::List(List(entities)));
        }
        let mut bytes = Vec::new();
        if hybrid_nbt::write::write_network_compound(&tags, &mut bytes).is_ok() {
            chunk.extra = Some(bytes.into());
        }
        put(chunk, proto);
    }

    /// `unpackStructureReferences`: the stored references of a chunk from storage.
    fn read_references(&self, chunk: &slots::ProtoChunk, proto: &mut ProtoChunk) {
        for (structure, keys) in self.stored_references(chunk) {
            proto.set_references(structure, LongOpenHashSet::from_array(&keys));
        }
    }

    /// The references a chunk stored (start chunk keys per structure, none empty).
    fn stored_references(&self, chunk: &slots::ProtoChunk) -> Vec<(StructureId, Vec<i64>)> {
        let tags = extra(chunk);
        let Some(references) = tags
            .get("structures")
            .and_then(Tag::as_compound)
            .and_then(|s| s.get("References"))
            .and_then(Tag::as_compound)
        else {
            return Vec::new();
        };
        let generator = self.terrain.get();
        let registry = generator.structures();
        let mut out = Vec::new();
        for (name, value) in references.iter() {
            let (Some(structure), Tag::LongArray(keys)) = (registry.structure_id(name), value)
            else {
                continue;
            };
            let keys: Vec<i64> = keys
                .iter()
                .copied()
                .filter(|&key| ChunkPos::from_long(key).chessboard_distance(chunk.pos) <= 8)
                .collect();
            if !keys.is_empty() {
                out.push((structure, keys));
            }
        }
        out
    }

    /// The references of a chunk past `StructureReferences`: from its generation state or as
    /// it stored them.
    fn references_of(&self, chunk: &slots::ProtoChunk) -> Vec<(StructureId, Vec<i64>)> {
        match state(chunk) {
            Some(state) => state
                .structure_references()
                .iter()
                .filter(|(_, set)| !set.is_empty())
                .map(|(structure, set)| (*structure, set.iter().collect()))
                .collect(),
            None => self.stored_references(chunk),
        }
    }

    /// The structure starts of a chunk past `StructureStarts`: from its generation state, kept
    /// from earlier, or regenerated (chunks from storage that saved starts).
    fn starts_of(&self, chunk: &slots::ProtoChunk) -> ChunkStarts {
        // Without `generateStructures` only new starts are left out: the stored ones still get
        // references and adapt the terrain around them (#774).
        if chunk.status < ChunkStatus::StructureStarts {
            return ChunkStarts::new();
        }
        if let Some(state) = state(chunk) {
            return state.structure_starts().clone();
        }
        if let Some(starts) = self.kept_starts().get(&chunk.pos) {
            return starts.clone();
        }
        let stored = extra(chunk)
            .get("structures")
            .and_then(Tag::as_compound)
            .and_then(|s| s.get("starts"))
            .and_then(Tag::as_compound)
            .is_some_and(|starts| !starts.is_empty());
        let starts = if stored {
            let generator = self.terrain.get();
            let mut proto = generator.new_chunk(chunk.pos);
            generator.generate_structure_starts(std::slice::from_mut(&mut proto));
            proto.structure_starts().clone()
        } else {
            ChunkStarts::new()
        };
        self.keep_starts(chunk.pos, starts)
    }

    fn kept_starts(&self) -> std::sync::MutexGuard<'_, FxHashMap<ChunkPos, ChunkStarts>> {
        self.starts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps the starts of a chunk; returns the kept ones (another job may have been first).
    fn keep_starts(&self, pos: ChunkPos, starts: ChunkStarts) -> ChunkStarts {
        let mut kept = self.kept_starts();
        if kept.len() >= MAX_KEPT_STARTS {
            kept.clear();
        }
        kept.entry(pos).or_insert(starts).clone()
    }

    /// The start of `structure` in the chunk at `pos`, which is one of the targets or one of
    /// the neighbours.
    fn start_at(
        &self,
        targets: &[slots::ProtoChunk],
        neighbours: &Neighbours<'_>,
        pos: ChunkPos,
        structure: crate::structure::StructureId,
    ) -> Option<Arc<crate::structure::StructureStart>> {
        self.starts_of(chunk_at(targets, neighbours, pos)?)
            .into_iter()
            .find(|(s, _)| *s == structure)
            .map(|(_, start)| start)
    }
}

impl ChunkGenerator for VanillaChunkGenerator {
    fn new_chunk(&self, pos: ChunkPos) -> slots::ProtoChunk {
        slots::ProtoChunk::empty(pos, &self.world)
    }

    fn release_memory(&self) {
        self.terrain.release();
        // Starts are a function of the seed and of what the chunks store: forgotten ones are
        // made again when a chunk needs them (as beyond `MAX_KEPT_STARTS`).
        *self.kept_starts() = FxHashMap::default();
    }

    fn tables_in_memory(&self) -> bool {
        self.terrain.is_built()
    }

    fn jobs_in_flight(&self) -> (usize, usize) {
        self.in_flight.get()
    }

    fn trim_idle(&self) {
        if let Some(terrain) = self.terrain.current() {
            terrain.release_scratch();
        }
    }

    fn spawns_original_mobs(&self) -> bool {
        *self
            .original_mobs
            .get_or_init(|| !self.terrain.get().settings().disable_mob_generation)
    }

    fn prepare(&self) {
        if self.structures {
            self.terrain.search_structures();
        } else {
            self.terrain.get();
        }
    }

    fn stop(&self) {
        self.terrain.stop_searches();
    }

    fn failed(&self) -> bool {
        self.terrain.search_given_up()
    }

    fn generate(
        &self,
        status: ChunkStatus,
        targets: &mut [slots::ProtoChunk],
        neighbours: &mut Neighbours<'_>,
    ) {
        match status {
            ChunkStatus::Biomes => {
                let terrain = self.terrain.get();
                for target in targets.iter_mut() {
                    let job = self.in_flight.start();
                    let mut chunk = take(target, &job);
                    let blender = terrain.blender(&Area {
                        center: target,
                        neighbours,
                    });
                    terrain.generate_biomes_blended(&mut chunk, blender.as_deref());
                    target.noise_biomes = Some(Arc::from(chunk.take_noise_biomes()));
                    let sections = chunk.take_sections();
                    target.chunk = Chunk::from_sections(
                        target.chunk.min_section(),
                        sections,
                        target.chunk.light().clone(),
                    );
                }
            }
            ChunkStatus::StructureStarts => {
                for target in targets.iter_mut() {
                    let job = self.in_flight.start();
                    let mut proto = self.take(target, &job);
                    if self.structures {
                        self.terrain
                            .get()
                            .generate_structure_starts(std::slice::from_mut(&mut proto));
                        let starts = proto.structure_starts().clone();
                        if !starts.is_empty() {
                            self.keep_starts(target.pos, starts);
                        }
                    }
                    self.put(target, proto);
                }
            }
            ChunkStatus::StructureReferences => {
                for target in targets.iter_mut() {
                    let center = target.pos;
                    let starts = NeighbourStarts::from_starts(center, |dx, dz| {
                        let pos = ChunkPos::new(center.x + dx, center.z + dz);
                        match (dx, dz) {
                            (0, 0) => self.starts_of(target),
                            _ => neighbours
                                .get(pos)
                                .map_or_else(ChunkStarts::new, |chunk| self.starts_of(chunk)),
                        }
                    });
                    let job = self.in_flight.start();
                    let mut proto = self.take(target, &job);
                    self.terrain
                        .get()
                        .generate_structure_references(&mut proto, &starts);

                    self.put(target, proto);
                }
            }
            ChunkStatus::Terrain => self.terrain_step(targets, neighbours, None),
            ChunkStatus::Features => self.decorate(targets, neighbours, FeatureSteps::ALL),
            _ => {}
        }
    }

    fn generate_terrain_steps(
        &self,
        targets: &mut [slots::ProtoChunk],
        neighbours: &mut Neighbours<'_>,
        steps: TerrainSteps,
        hook: TerrainHook<'_>,
    ) {
        self.terrain_step(targets, neighbours, Some((steps, hook)));
    }

    fn set_structure_hook(&self, hook: Arc<dyn slots::StructureHook>) {
        let _ = self.structure_hook.set(hook);
    }

    fn set_custom_biomes(&self, biomes: Arc<dyn slots::CustomBiomes>) {
        self.terrain.set_custom_biomes(biomes);
    }

    fn structure_pieces(
        &self,
        center: ChunkPos,
        radius: u32,
        targets: &[slots::ProtoChunk],
        neighbours: &Neighbours<'_>,
        out: &mut Vec<(BlockPos, BlockPos)>,
    ) {
        let r = i32::try_from(radius).unwrap_or(i32::MAX / 32);
        let [min_x, min_z] = [center.x - r, center.z - r].map(|c| c * 16);
        let [max_x, max_z] = [center.x + r, center.z + r].map(|c| c * 16 + 15);
        let world_min = self.world.min_y;
        let world_max = world_min + i32::try_from(self.world.height).unwrap_or(0) - 1;
        let mut seen: Vec<(StructureId, i64)> = Vec::new();
        let area = (-r..=r)
            .flat_map(|dz| (-r..=r).map(move |dx| ChunkPos::new(center.x + dx, center.z + dz)));
        for pos in area {
            let Some(chunk) = chunk_at(targets, neighbours, pos)
                .filter(|c| c.status >= ChunkStatus::StructureReferences)
            else {
                continue;
            };
            for (structure, keys) in self.references_of(chunk) {
                for key in keys {
                    if seen.contains(&(structure, key)) {
                        continue;
                    }
                    seen.push((structure, key));
                    let at = ChunkPos::from_long(key);
                    let Some(start) = self.start_at(targets, neighbours, at, structure) else {
                        continue;
                    };
                    for piece in start.pieces().iter() {
                        let b = piece.bounding_box();
                        if !b.intersects_xz(min_x, min_z, max_x, max_z) {
                            continue;
                        }
                        // A piece whose height is not settled may end up at any height.
                        let (bottom, top) = if piece.height_settled() {
                            (b.min_y(), b.max_y())
                        } else {
                            (world_min, world_max)
                        };
                        out.push((
                            BlockPos::new(b.min_x(), bottom, b.min_z()),
                            BlockPos::new(b.max_x(), top, b.max_z()),
                        ));
                    }
                }
            }
        }
    }

    fn generate_features_steps(
        &self,
        targets: &mut [slots::ProtoChunk],
        neighbours: &mut Neighbours<'_>,
        steps: FeatureSteps,
    ) {
        self.decorate(targets, neighbours, steps);
    }

    fn generates_groups(&self) -> bool {
        true
    }
}

/// A chunk of the terrain step as the slot's hook sees it.
struct HookChunk<'a>(&'a mut ProtoChunk);

impl TerrainChunk for HookChunk<'_> {
    fn pos(&self) -> ChunkPos {
        self.0.pos()
    }

    fn read_blocks(&self, out: &mut [u32]) {
        // The terrain stage's column blocks: copied layer by layer, no lookup per block.
        if let Some((states, height)) = self.0.terrain_columns() {
            let air = u32::from(BlockState::AIR.0);
            for (y, layer) in out.chunks_mut(256).enumerate() {
                for (column, slot) in layer.iter_mut().enumerate() {
                    *slot = if y < height {
                        u32::from(states[column * height + y])
                    } else {
                        air
                    };
                }
            }
            return;
        }
        let (min_y, base) = (self.0.min_y(), self.0.pos());
        let (bx, bz) = (base.x << 4, base.z << 4);
        for (i, slot) in out.iter_mut().enumerate() {
            let (x, z, y) = (
                jcast::len(i % 16),
                jcast::len((i / 16) % 16),
                jcast::len(i / 256),
            );
            *slot = u32::from(self.0.block(bx + x, min_y + y, bz + z).0);
        }
    }

    fn write_blocks(&mut self, blocks: &[u32]) {
        // The terrain stage's column blocks: only the entries that differ are set (a hook
        // changes few of them).
        let Some((states, height)) = self.0.terrain_columns() else {
            for (i, &state) in blocks.iter().enumerate() {
                self.write_block(i, state);
            }
            return;
        };
        let mut changed = Vec::new();
        for (y, layer) in blocks.as_chunks::<256>().0.iter().take(height).enumerate() {
            let columns = states.chunks_exact(height);
            for (column, (&state, old)) in layer.iter().zip(columns).enumerate() {
                if state != u32::from(old[y]) {
                    changed.push((y << 8) | column);
                }
            }
        }
        for i in changed {
            self.write_block(i, blocks[i]);
        }
    }

    fn read_biomes(&self, out: &mut [u32]) {
        let (qmin, base) = (self.0.min_y() >> 2, self.0.pos());
        let (qx0, qz0) = (base.x << 2, base.z << 2);
        for (i, slot) in out.iter_mut().enumerate() {
            let (x, z, y) = (
                jcast::len(i % 4),
                jcast::len((i / 4) % 4),
                jcast::len(i / 16),
            );
            *slot = u32::from(self.0.noise_biome(qx0 + x, qmin + y, qz0 + z));
        }
    }

    fn mark_post_processing(&mut self, pos: BlockPos) {
        self.0.mark_post_processing(pos.x, pos.y, pos.z);
    }
}

impl HookChunk<'_> {
    /// Sets entry `i` of a hook's blocks (`TerrainChunk::write_blocks`) to `state` unless it is
    /// no valid state or already there.
    fn write_block(&mut self, i: usize, state: u32) {
        let Ok(id) = u16::try_from(state) else {
            return;
        };
        let state = BlockState(id);
        if !state.is_valid() {
            return;
        }
        let (min_y, base) = (self.0.min_y(), self.0.pos());
        let (x, z, y) = (
            jcast::len(i % 16),
            jcast::len((i / 16) % 16),
            jcast::len(i / 256),
        );
        let (x, y, z) = ((base.x << 4) + x, min_y + y, (base.z << 4) + z);
        if self.0.block(x, y, z) != state {
            self.0.set_block(x, y, z, state);
        }
    }
}

impl VanillaChunkGenerator {
    /// The terrain step of a batch; with `hook` only its parts, the hook after each part.
    fn terrain_step(
        &self,
        targets: &mut [slots::ProtoChunk],
        neighbours: &mut Neighbours<'_>,
        hook: Option<(TerrainSteps, TerrainHook<'_>)>,
    ) {
        let terrain = self.terrain.get();
        let job = self.in_flight.start();
        let mut batch: Vec<TerrainJob> = targets
            .iter()
            .map(|target| {
                let chunk = self.take(target, &job);
                let structures = ReferencedStarts::collect_with(&chunk, |pos, s| {
                    self.start_at(std::slice::from_ref(target), neighbours, pos, s)
                });
                TerrainJob {
                    chunk,
                    neighbours: neighbour_biomes(target, neighbours),
                    structures,
                    blender: terrain.blender(&Area {
                        center: target,
                        neighbours,
                    }),
                }
            })
            .collect();
        match hook {
            None => self.terrain.get().generate_terrain(&mut batch),
            Some((steps, hook)) => {
                self.terrain
                    .get()
                    .generate_terrain_steps(&mut batch, steps, &mut |step, chunk| {
                        hook(step, &mut HookChunk(chunk));
                    });
            }
        }
        for (target, job) in targets.iter_mut().zip(batch) {
            self.put(target, job.chunk);
        }
    }

    /// `applyBiomeDecoration` for every target in order, each with its 3×3 area (only the
    /// parts of `steps`). A chunk is taken into the generator's working form once, by the first
    /// decoration that writes into it, and put back once after the last: the targets of a group
    /// share their areas, and a target sees what the decorations before it wrote.
    fn decorate(
        &self,
        targets: &mut [slots::ProtoChunk],
        neighbours: &mut Neighbours<'_>,
        steps: FeatureSteps,
    ) {
        // `shouldGenerateStructures`: the pieces of stored starts are not placed without it.
        let steps = FeatureSteps {
            structures: steps.structures && self.structures,
            ..steps
        };
        let job = self.in_flight.start();
        let mut working: FxHashMap<ChunkPos, ProtoChunk> = FxHashMap::default();
        for index in 0..targets.len() {
            let into_finished =
                self.decorate_one(index, targets, neighbours, &mut working, &job, steps);
            // What went straight into the sections of finished chunks (ores) stays there.
            for (pos, state) in into_finished {
                if let Some(chunk) = neighbours.get_mut(ChunkPos::new(pos.x >> 4, pos.z >> 4)) {
                    let (x, z) = ((pos.x & 15).cast_unsigned(), (pos.z & 15).cast_unsigned());
                    let _ = chunk.chunk.set_block(x, pos.y, z, state.0);
                }
            }
        }
        if working.is_empty() {
            return;
        }
        let mut working: Vec<(ChunkPos, ProtoChunk)> = working.into_iter().collect();
        working.sort_unstable_by_key(|(pos, _)| *pos);
        for (pos, proto) in working {
            if let Some(target) = targets.iter_mut().find(|t| t.pos == pos) {
                self.put(target, proto);
            } else if let Some(chunk) = neighbours.get_mut(pos) {
                self.put(chunk, proto);
            }
        }
    }

    /// The decoration of `targets[index]`: its area comes from `working` or is taken, and goes
    /// back into `working` (but finished neighbours, which only read). Returns the blocks
    /// written straight into finished chunks.
    fn decorate_one(
        &self,
        index: usize,
        targets: &mut [slots::ProtoChunk],
        neighbours: &mut Neighbours<'_>,
        working: &mut FxHashMap<ChunkPos, ProtoChunk>,
        job: &Job<'_>,
        steps: FeatureSteps,
    ) -> Vec<(BlockPos, BlockState)> {
        let target = &targets[index];
        let center = target.pos;
        let positions: [ChunkPos; 9] = std::array::from_fn(|i| {
            ChunkPos::new(
                center.x + jcast::len(i) % 3 - 1,
                center.z + jcast::len(i) / 3 - 1,
            )
        });
        #[allow(
            clippy::panic,
            reason = "the scheduler runs the features stage only once the neighbours are there"
        )]
        let mut area: [ProtoChunk; 9] = std::array::from_fn(|i| {
            working.remove(&positions[i]).unwrap_or_else(|| {
                let chunk = chunk_at(targets, neighbours, positions[i])
                    .unwrap_or_else(|| panic!("features of {center:?} need {:?}", positions[i]));
                self.take(chunk, job)
            })
        });
        // `dropNoiseBiomes`: the chunk's biomes per block are final.
        area[4].take_noise_biomes();
        let structures = ReferencedStarts::collect_with(&area[4], |pos, s| {
            self.start_at(targets, neighbours, pos, s)
        });
        // Finished neighbours are read-only, as in Vanilla (`ImposterProtoChunk` of a chunk
        // stored or promoted as `full`, #774): nothing of the decoration lands in them.
        let finished: [bool; 9] = std::array::from_fn(|i| {
            i != 4
                && neighbours
                    .get(positions[i])
                    .is_some_and(|chunk| chunk.status == ChunkStatus::Full)
        });
        let [a0, a1, a2, a3, a4, a5, a6, a7, a8] = &mut area;
        let far = FarNeighbours {
            working,
            targets,
            neighbours,
        };
        let generator = self.terrain.get();
        let into_finished = generator.generate_features_steps(
            [a0, a1, a2, a3, a4, a5, a6, a7, a8],
            &structures,
            steps,
            crate::generator::regions::Surroundings {
                far: Some(&far),
                hook: self.structure_hook.get().map(|h| &**h),
                mobs: self.terrain.0.structure_mobs.get().map(|m| &**m),
                finished,
            },
        );
        if target.blending.is_some() {
            let area_of = Area {
                center: target,
                neighbours,
            };
            self.terrain
                .get()
                .generate_border_ticks(&area_of, &mut area[4]);
        }
        for (i, proto) in area.into_iter().enumerate() {
            if finished[i] {
                continue;
            }
            if targets.len() > 1 {
                working.insert(positions[i], proto);
            } else if i == 4 {
                self.put(&mut targets[index], proto);
            } else if let Some(chunk) = neighbours.get_mut(positions[i]) {
                self.put(chunk, proto);
            }
        }
        into_finished
    }
}
