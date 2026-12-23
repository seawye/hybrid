//! `WorldGenRegion`: the 3×3 chunks a feature stage step may read and write.

use hybrid_base::jcast;
use hybrid_base::random::PositionalRandomFactory;
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::{BiomeId, HeightmapKind};
use hybrid_data::block::{BlockId, BlockState};
use hybrid_data::fluid::FluidState;
use hybrid_data::names;
use hybrid_nbt::{Compound, Tag};

use crate::anchor::WorldGenerationContext;
use crate::biome::BiomeManager;
use crate::feature::mobs::{MobSite, StructureMobs};
use crate::proto::{FluidTickKind, ProtoChunk, void_air};
use crate::random::AnyRandom;
use crate::random_state::RandomState;
use crate::structure::{ReferencedStarts, StructureId, StructureRegistry};

/// `Block.UPDATE_*` flags of `setBlock`. Generation only looks at [`flags::KNOWN_SHAPE`].
pub mod flags {
    /// `UPDATE_NEIGHBORS`.
    pub const NEIGHBORS: i32 = 1;
    /// `UPDATE_CLIENTS`.
    pub const CLIENTS: i32 = 2;
    /// `UPDATE_ALL` (`UPDATE_NEIGHBORS | UPDATE_CLIENTS`), as `setBlockAndUpdate` uses.
    pub const ALL: i32 = 3;
    /// `UPDATE_INVISIBLE`.
    pub const INVISIBLE: i32 = 4;
    /// `UPDATE_KNOWN_SHAPE`: no post-processing mark.
    pub const KNOWN_SHAPE: i32 = 16;
}

/// A live world a feature places into (`ServerLevel` as the feature's level, e.g. a growing
/// sapling): writes and scheduled ticks go to the world with all their side effects.
pub trait LiveLevel {
    /// The level random when the feature uses it too, for draws by neighbour updates.
    fn shared_random(&mut self) -> Option<&mut hybrid_base::random::LegacyRandom> {
        None
    }

    /// `setBlock(pos, state, flags)` in the world, with neighbour and shape updates.
    fn set_block(&mut self, pos: BlockPos, state: BlockState, flags: i32) -> bool;
    /// `scheduleTick(pos, block, delay)`.
    fn schedule_block_tick(&mut self, pos: BlockPos, block: BlockId, delay: i32);
    /// `scheduleTick(pos, fluid, delay)`.
    fn schedule_fluid_tick(&mut self, pos: BlockPos, fluid: FluidTickKind, delay: i32);
    /// The blocks the world changed since the last call, with their states now.
    fn take_changes(&mut self, out: &mut Vec<(BlockPos, BlockState)>);
}

/// An entity added to a region whose writes are recorded ([`WorldGenRegion::take_entities`]).
#[derive(Clone, Debug)]
pub struct NewEntity {
    /// Its saved data, without `UUID`.
    pub nbt: Compound,
    /// Whether a mob gets its `finalizeSpawn`.
    pub finalize: bool,
}

/// The chunks beyond the region a features step may still read: Vanilla's step requires the
/// chunks up to [`FAR_RADIUS`] away at `structure_starts` and reads their blocks as they are,
/// e.g. a structure piece whose processors look at the whole piece (#607).
pub trait FarBlocks {
    /// The block at `pos` (in a chunk outside the region), `None` if that chunk is not there.
    fn far_block(&self, pos: BlockPos) -> Option<BlockState>;
}

/// How far (chessboard distance in chunks) a features step reads ([`FarBlocks`]).
pub const FAR_RADIUS: i32 = 8;

/// The chunks around a centre chunk during the features stage, with Vanilla's
/// `WorldGenRegion` semantics: reads anywhere in the region, writes within the write radius,
/// `VOID_AIR` outside the build height.
pub struct WorldGenRegion<'a> {
    center: ChunkPos,
    radius: i32,
    write_radius: i32,
    /// Chunks row-major (`dz` outer, `dx` inner) over `-radius..=radius`.
    chunks: Vec<&'a mut ProtoChunk>,
    seed: i64,
    sea_level: i32,
    min_y: i32,
    height: i32,
    biome_manager: BiomeManager,
    random: AnyRandom,
    generation_context: WorldGenerationContext,
    has_sky_light: bool,
    /// The structure starts the centre chunk references (Vanilla reads them through the
    /// region's `StructureManager`).
    structure_starts: ReferencedStarts,
    /// The rules of the mobs' start values and the names of the structures
    /// ([`Self::set_structure_mobs`]).
    mobs: Option<(&'a dyn StructureMobs, &'a StructureRegistry)>,
    /// The structure whose pieces are being placed.
    placing: Option<StructureId>,
    /// Every successful `setBlock` in call order (position, state, flags), when recorded.
    journal: Option<Vec<(BlockPos, BlockState, i32)>>,
    /// The entities added while the writes are recorded, in call order.
    entity_journal: Vec<NewEntity>,
    /// Live mode: the world the writes go to; the chunks mirror its blocks.
    live: Option<Box<dyn LiveLevel + 'a>>,
    /// Scratch list of the live world's changes.
    live_changes: Vec<(BlockPos, BlockState)>,
    /// The chunks up to [`FAR_RADIUS`] away, for reads.
    far: Option<&'a dyn FarBlocks>,
    /// The writes of the structure part being placed, recorded for the plugins' transformers
    /// ([`Self::record_structure_writes`]).
    structure_writes: Option<StructureWrites>,
    /// The slots of finished chunks, as bits ([`Self::set_read_only`]).
    read_only: u64,
    /// The blocks written into read-only chunks past `setBlock` ([`Self::take_read_only_writes`]).
    read_only_writes: Vec<(BlockPos, BlockState)>,
}

impl<'a> WorldGenRegion<'a> {
    /// A region over `chunks` (row-major, `dz` outer, `dx` inner, side `2 * radius + 1`) around
    /// the middle chunk. The features stage uses radius 1 and write radius 1.
    pub fn new(
        chunks: Vec<&'a mut ProtoChunk>,
        radius: i32,
        write_radius: i32,
        random_state: &RandomState,
        sea_level: i32,
    ) -> Self {
        let side = jcast::index(2 * radius + 1);
        assert_eq!(chunks.len(), side * side, "region needs (2r+1)² chunks");
        let middle = &chunks[chunks.len() / 2];
        let center = middle.pos();
        let (min_y, height) = (middle.min_y(), middle.height());
        let seed = random_state.seed();
        let random = random_state
            .random_factory("minecraft:worldgen_region_random")
            .at(center.min_block_x(), 0, center.min_block_z());
        Self {
            center,
            radius,
            write_radius,
            chunks,
            seed,
            sea_level,
            min_y,
            height,
            biome_manager: BiomeManager::for_world_seed(seed),
            random,
            generation_context: WorldGenerationContext::new(min_y, height, sea_level),
            has_sky_light: true,
            structure_starts: ReferencedStarts::empty(),
            mobs: None,
            placing: None,
            journal: None,
            entity_journal: Vec::new(),
            live: None,
            live_changes: Vec::new(),
            far: None,
            structure_writes: None,
            read_only: 0,
            read_only_writes: Vec::new(),
        }
    }

    /// Makes a finished chunk of the region read-only, as Vanilla's `ImposterProtoChunk`
    /// without writes (a chunk stored or promoted as `full`): `setBlock` there still succeeds
    /// but changes nothing, and the ticks, entities and post-processing marks it is given are
    /// dropped. Its sections are its real ones (`getSection` goes through `getSections`): what
    /// ores write into them stays ([`Self::take_read_only_writes`]).
    pub fn set_read_only(&mut self, chunk_x: i32, chunk_z: i32) {
        if let Some(slot) = self.slot(chunk_x, chunk_z).filter(|&slot| slot < 64) {
            self.read_only |= 1 << slot;
        }
    }

    /// Notes a block written straight into a section of a read-only chunk.
    pub(crate) fn note_read_only_write(&mut self, pos: BlockPos, state: BlockState) {
        self.read_only_writes.push((pos, state));
    }

    /// The blocks written into the sections of read-only chunks, in order.
    pub fn take_read_only_writes(&mut self) -> Vec<(BlockPos, BlockState)> {
        std::mem::take(&mut self.read_only_writes)
    }

    /// Whether the chunk in a slot ([`Self::writable_chunk`]) is read-only.
    #[inline]
    pub(crate) fn is_read_only_slot(&self, slot: usize) -> bool {
        slot < 64 && (self.read_only >> slot) & 1 != 0
    }

    /// Whether the chunk holding `pos` is read-only ([`Self::set_read_only`]).
    #[inline]
    pub(crate) fn is_read_only(&self, pos: BlockPos) -> bool {
        self.read_only != 0
            && self
                .slot(pos.x >> 4, pos.z >> 4)
                .is_some_and(|slot| self.is_read_only_slot(slot))
    }

    /// Lets block and height reads beyond the region go to `far` (see [`FarBlocks`]).
    pub fn set_far_blocks(&mut self, far: Option<&'a dyn FarBlocks>) {
        self.far = far;
    }

    /// Records every following successful `setBlock` (`/place` replays them on a live world).
    pub fn record_writes(&mut self) {
        self.journal = Some(Vec::new());
    }

    /// The recorded writes in call order: position, state and update flags.
    pub fn take_writes(&mut self) -> Vec<(BlockPos, BlockState, i32)> {
        self.journal.take().unwrap_or_default()
    }

    /// The entities added while the writes were recorded, in call order.
    pub fn take_entities(&mut self) -> Vec<NewEntity> {
        std::mem::take(&mut self.entity_journal)
    }

    /// Live mode: features write into `live` (no write zone, no placeholders, no
    /// post-processing marks) and the chunks, copies of the world's, follow every block the
    /// world changes, so later reads see the world as it is.
    pub fn set_live(&mut self, live: Box<dyn LiveLevel + 'a>) {
        self.live = Some(live);
    }

    /// The live world in live mode.
    pub fn live_level(&mut self) -> Option<&mut (dyn LiveLevel + 'a)> {
        self.live.as_deref_mut()
    }

    /// Writes the blocks the live world changed into the copies.
    fn mirror_live(&mut self) {
        let Some(live) = self.live.as_deref_mut() else {
            return;
        };
        let mut changes = std::mem::take(&mut self.live_changes);
        changes.clear();
        live.take_changes(&mut changes);
        for &(pos, state) in &changes {
            if self.has_chunk(pos.x >> 4, pos.z >> 4) {
                self.chunk_mut(pos).set_block(pos.x, pos.y, pos.z, state);
            }
        }
        self.live_changes = changes;
    }

    /// Sets the structure starts the centre chunk references.
    pub fn set_structure_starts(&mut self, starts: ReferencedStarts) {
        self.structure_starts = starts;
    }

    /// `StructureManager.startsForStructure(sectionPos, ...)` of the centre chunk: the starts it
    /// references.
    pub fn structure_starts(&self) -> &ReferencedStarts {
        &self.structure_starts
    }

    /// Gives the mobs of structures their start values by `mobs` (generation into chunks).
    pub fn set_structure_mobs(
        &mut self,
        mobs: Option<&'a dyn StructureMobs>,
        structures: &'a StructureRegistry,
    ) {
        self.mobs = mobs.map(|mobs| (mobs, structures));
    }

    /// Whether [`Self::add_entity`] draws a mob's start values from [`Self::random`].
    pub(crate) fn has_structure_mobs(&self) -> bool {
        self.mobs.is_some()
    }

    /// The structure whose pieces are placed from now on.
    pub(crate) fn set_placing(&mut self, structure: Option<StructureId>) {
        self.placing = structure;
    }

    /// Sets whether the dimension has sky light (`dimensionType().hasSkyLight()`); default true.
    pub fn set_has_sky_light(&mut self, has_sky_light: bool) {
        self.has_sky_light = has_sky_light;
    }

    /// `dimensionType().hasSkyLight()`.
    pub fn has_sky_light(&self) -> bool {
        self.has_sky_light
    }

    /// Sets the generator's `WorldGenerationContext` (by default the level's height range and
    /// the sea level, which is right whenever the generator covers the whole level).
    pub fn set_generation_context(&mut self, context: WorldGenerationContext) {
        self.generation_context = context;
    }

    /// `WorldGenerationContext.of(level)`: the generator's height range clamped to the level's,
    /// and the generator's sea level.
    pub fn generation_context(&self) -> WorldGenerationContext {
        self.generation_context
    }

    /// The centre chunk position.
    pub fn center(&self) -> ChunkPos {
        self.center
    }

    /// The world seed (`getSeed`).
    pub fn seed(&self) -> i64 {
        self.seed
    }

    /// The generator's sea level (`ChunkGenerator.getSeaLevel`).
    pub fn sea_level(&self) -> i32 {
        self.sea_level
    }

    /// `getMinY()`.
    pub fn min_y(&self) -> i32 {
        self.min_y
    }

    /// `getHeight()`.
    pub fn height(&self) -> i32 {
        self.height
    }

    /// `getMaxY()`.
    pub fn max_y(&self) -> i32 {
        self.min_y + self.height - 1
    }

    /// `isOutsideBuildHeight(y)`.
    pub fn is_outside_build_height(&self, y: i32) -> bool {
        y < self.min_y || y > self.max_y()
    }

    /// `getRandom()`: the region's own generator, seeded from the centre chunk.
    pub fn random(&mut self) -> &mut AnyRandom {
        &mut self.random
    }

    #[inline]
    fn index(&self, chunk_x: i32, chunk_z: i32) -> usize {
        match self.slot(chunk_x, chunk_z) {
            Some(index) => index,
            None => self.unavailable(chunk_x, chunk_z),
        }
    }

    /// The index of chunk `(chunk_x, chunk_z)` in [`Self::chunks`], `None` outside the region.
    #[inline]
    fn slot(&self, chunk_x: i32, chunk_z: i32) -> Option<usize> {
        let side = (2 * self.radius + 1).cast_unsigned();
        let column = (chunk_x
            .wrapping_sub(self.center.x)
            .wrapping_add(self.radius))
        .cast_unsigned();
        let row = (chunk_z
            .wrapping_sub(self.center.z)
            .wrapping_add(self.radius))
        .cast_unsigned();
        (column < side && row < side).then(|| (row * side + column) as usize)
    }

    /// A block of a chunk outside the region ([`FarBlocks`]); like Vanilla, the request fails
    /// beyond [`FAR_RADIUS`] or without the chunk.
    #[cold]
    #[inline(never)]
    fn far_block(&self, pos: BlockPos) -> BlockState {
        let (chunk_x, chunk_z) = (pos.x >> 4, pos.z >> 4);
        let distance = (chunk_x - self.center.x)
            .abs()
            .max((chunk_z - self.center.z).abs());
        match self.far.filter(|_| distance <= FAR_RADIUS) {
            Some(far) => far
                .far_block(pos)
                .unwrap_or_else(|| self.unavailable(chunk_x, chunk_z)),
            None => self.unavailable(chunk_x, chunk_z),
        }
    }

    /// `getHeight(type, x, z)` of a chunk outside the region: what `ProtoChunk.getHeight` primes
    /// from the blocks.
    #[cold]
    #[inline(never)]
    fn far_height(&self, kind: HeightmapKind, x: i32, z: i32) -> i32 {
        (self.min_y..=self.max_y())
            .rev()
            .find(|&y| {
                let state = self.far_block(BlockPos::new(x, y, z));
                kind.matches(hybrid_chunk::facts::block_flags(state.0))
            })
            .map_or(self.min_y, |y| y + 1)
    }

    #[cold]
    #[inline(never)]
    #[allow(
        clippy::panic,
        reason = "Vanilla raises the same error: features stay within the 3x3 chunk area"
    )]
    fn unavailable(&self, chunk_x: i32, chunk_z: i32) -> ! {
        panic!(
            "requested chunk [{chunk_x}, {chunk_z}] unavailable while generating {:?}",
            self.center
        );
    }

    /// `hasChunk(x, z)`.
    pub fn has_chunk(&self, chunk_x: i32, chunk_z: i32) -> bool {
        (chunk_x - self.center.x).abs() <= self.radius
            && (chunk_z - self.center.z).abs() <= self.radius
    }

    /// The slot ([`Self::chunk_at`]) of chunk `(chunk_x, chunk_z)` if blocks may be written
    /// there (`ensureCanWrite`), for loops that touch many blocks of few chunks.
    pub(crate) fn writable_chunk(&self, chunk_x: i32, chunk_z: i32) -> Option<usize> {
        ((chunk_x - self.center.x).abs() <= self.write_radius
            && (chunk_z - self.center.z).abs() <= self.write_radius)
            .then(|| self.index(chunk_x, chunk_z))
    }

    /// The chunk in a slot of [`Self::writable_chunk`].
    pub(crate) fn chunk_at(&self, slot: usize) -> &ProtoChunk {
        self.chunks[slot]
    }

    /// The chunk in a slot of [`Self::writable_chunk`], mutable.
    pub(crate) fn chunk_at_mut(&mut self, slot: usize) -> &mut ProtoChunk {
        self.chunks[slot]
    }

    /// The chunk containing a block.
    pub fn chunk(&self, pos: BlockPos) -> &ProtoChunk {
        self.chunks[self.index(pos.x >> 4, pos.z >> 4)]
    }

    /// The chunk containing a block, mutable.
    pub fn chunk_mut(&mut self, pos: BlockPos) -> &mut ProtoChunk {
        let index = self.index(pos.x >> 4, pos.z >> 4);
        self.chunks[index]
    }

    /// `getBlockState(pos)`.
    #[inline]
    pub fn block(&self, pos: BlockPos) -> BlockState {
        let Some(index) = self.slot(pos.x >> 4, pos.z >> 4) else {
            return self.far_block(pos);
        };
        let chunk = &self.chunks[index];
        if chunk.is_outside(pos.y) {
            // A read-only chunk is a `LevelChunk`: air outside the build height.
            return if self.is_read_only_slot(index) {
                BlockState::AIR
            } else {
                void_air()
            };
        }
        chunk.block_inside(pos.x, pos.y, pos.z)
    }

    /// `getFluidState(pos)`.
    #[inline]
    pub fn fluid(&self, pos: BlockPos) -> FluidState {
        self.block(pos).fluid_state()
    }

    /// `isEmptyBlock(pos)`: the block is air (any air).
    #[inline]
    pub fn is_empty_block(&self, pos: BlockPos) -> bool {
        self.block(pos).is_air()
    }

    /// `isStateAtPosition(pos, predicate)`.
    #[inline]
    pub fn is_state_at(&self, pos: BlockPos, predicate: impl FnOnce(BlockState) -> bool) -> bool {
        predicate(self.block(pos))
    }

    /// `getHeight(type, x, z)`: the first free Y above the highest matching block.
    pub fn height_at(&self, kind: HeightmapKind, x: i32, z: i32) -> i32 {
        match self.slot(x >> 4, z >> 4) {
            Some(index) => {
                self.chunks[index].heightmap(kind, jcast::index(x & 15), jcast::index(z & 15)) + 1
            }
            None => self.far_height(kind, x, z),
        }
    }

    /// Whether [`Self::height_at`] is at least `y` in some column of the box from `min` to `max`
    /// (x, z; inclusive). Answers as the columns tested one by one in any order when the
    /// region holds every chunk of the box (`height_at` has no side effects there); otherwise
    /// they are tested in x, then z order.
    pub fn any_height_at_least(
        &self,
        kind: HeightmapKind,
        min: (i32, i32),
        max: (i32, i32),
        y: i32,
    ) -> bool {
        let chunks_x = (min.0 >> 4)..=(max.0 >> 4);
        let chunks_z = (min.1 >> 4)..=(max.1 >> 4);
        let all_held = chunks_x
            .clone()
            .all(|cx| chunks_z.clone().all(|cz| self.slot(cx, cz).is_some()));
        if !all_held {
            return (min.0..=max.0)
                .any(|x| (min.1..=max.1).any(|z| y <= self.height_at(kind, x, z)));
        }
        for cz in chunks_z {
            let (z0, z1) = (min.1.max(cz << 4), max.1.min((cz << 4) + 15));
            for cx in chunks_x.clone() {
                let Some(slot) = self.slot(cx, cz) else {
                    continue;
                };
                let local = |v: i32| (v & 15).cast_unsigned() as usize;
                let (x0, x1) = (local(min.0.max(cx << 4)), local(max.0.min((cx << 4) + 15)));
                let heights = self.chunks[slot].heights(kind);
                for z in z0..=z1 {
                    let row = local(z) * 16;
                    if heights[row + x0..=row + x1].iter().any(|&h| y <= h) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// `getHeightmapPos(type, pos)`.
    pub fn heightmap_pos(&self, kind: HeightmapKind, pos: BlockPos) -> BlockPos {
        BlockPos::new(pos.x, self.height_at(kind, pos.x, pos.z), pos.z)
    }

    /// `getNoiseBiome(quartX, quartY, quartZ)` from the chunk holding the quart.
    pub fn noise_biome(&self, quart_x: i32, quart_y: i32, quart_z: i32) -> BiomeId {
        self.chunks[self.index(quart_x >> 2, quart_z >> 2)].noise_biome(quart_x, quart_y, quart_z)
    }

    /// `getBiome(pos)`: the per-block biome of the chunk holding `pos` at the Y clamped to the
    /// chunk's height (`ChunkAccess.getBiome`), else the zoomed noise biome.
    pub fn biome(&self, pos: BlockPos) -> BiomeId {
        if self.has_chunk(pos.x >> 4, pos.z >> 4) {
            return self.chunks[self.index(pos.x >> 4, pos.z >> 4)]
                .block_biome(pos.x, pos.y, pos.z);
        }
        self.biome_manager
            .get_biome(pos.x, pos.y, pos.z, &mut |qx, qy, qz| {
                self.noise_biome(qx, qy, qz)
            })
    }

    /// `isWithinWriteZone(pos)`.
    pub fn is_within_write_zone(&self, pos: BlockPos) -> bool {
        ((pos.x >> 4) - self.center.x).abs() <= self.write_radius
            && ((pos.z >> 4) - self.center.z).abs() <= self.write_radius
    }

    /// `ensureCanWrite(pos)`.
    pub fn ensure_can_write(&self, pos: BlockPos) -> bool {
        self.is_within_write_zone(pos)
    }

    /// `setBlock(pos, state, flags)`: writes the block and its heightmaps, creates (unless a
    /// block entity was already created there) or removes the block entity placeholder and, unless `flags` has [`flags::KNOWN_SHAPE`], marks the
    /// state's post-processing position. Returns `false` outside the write zone.
    pub fn set_block(&mut self, pos: BlockPos, state: BlockState, update_flags: i32) -> bool {
        if let Some(live) = self.live.as_deref_mut() {
            let changed = live.set_block(pos, state, update_flags);
            self.mirror_live();
            return changed;
        }
        if !self.ensure_can_write(pos) {
            return false;
        }
        if self.is_read_only(pos) {
            // `ImposterProtoChunk.setBlockState` writes nothing; the post-processing mark still
            // goes to the chunk of its position.
            if update_flags & flags::KNOWN_SHAPE == 0
                && let Some(post) = hybrid_block::post_process_pos(self, state, pos)
            {
                self.mark_post_processing(post);
            }
            return true;
        }
        if self.structure_writes.is_some() {
            let world = self.block(pos);
            if let Some(writes) = &mut self.structure_writes {
                writes.blocks.push((pos, state, world, update_flags));
            }
        }
        let chunk = self.chunk_mut(pos);
        let old = chunk.set_block(pos.x, pos.y, pos.z, state);
        let outside = chunk.is_outside(pos.y);
        if has_block_entity(state) {
            // `ChunkAccess.setBlockEntityNbt`: the placeholder is only stored where no block
            // entity was created yet (a created one stays, whatever the new block is).
            let created = chunk.block_entity(pos).is_some_and(
                |tag| !matches!(tag.get("id"), Some(Tag::String(id)) if id == "DUMMY"),
            );
            if !outside && !created {
                let mut tag = Compound::new();
                tag.insert("x", Tag::Int(pos.x));
                tag.insert("y", Tag::Int(pos.y));
                tag.insert("z", Tag::Int(pos.z));
                tag.insert("id", Tag::String("DUMMY".into()));
                chunk.set_block_entity(pos, tag);
            }
        } else if has_block_entity(old) {
            chunk.remove_block_entity(pos);
        }
        if update_flags & flags::KNOWN_SHAPE == 0
            && let Some(post) = hybrid_block::post_process_pos(self, state, pos)
        {
            self.mark_post_processing(post);
        }
        if let Some(journal) = &mut self.journal {
            journal.push((pos, state, update_flags));
        }
        true
    }

    /// `setBlockAndUpdate(pos, state)`: [`Self::set_block`] with [`flags::ALL`].
    pub fn set_block_and_update(&mut self, pos: BlockPos, state: BlockState) -> bool {
        self.set_block(pos, state, flags::ALL)
    }

    /// `removeBlock(pos, false)`: the region sets plain air (no fluid kept).
    pub fn remove_block(&mut self, pos: BlockPos) -> bool {
        self.set_block(pos, BlockState::AIR, flags::ALL)
    }

    /// `destroyBlock(pos, false)`: the region sets plain air and drops nothing.
    pub fn destroy_block(&mut self, pos: BlockPos) -> bool {
        if self.block(pos).is_air() {
            return false;
        }
        self.set_block(pos, BlockState::AIR, flags::ALL)
    }

    /// `addFreshEntity(entity)`: stores the entity (its saved NBT with `id` and `Pos`, see
    /// [`entity_tag`]) in the chunk holding its block position.
    pub fn add_fresh_entity(&mut self, entity: Compound) -> bool {
        self.add_entity(entity, false)
    }

    /// [`Self::add_fresh_entity`] of an entity a structure places. `finalize`: Vanilla runs
    /// `finalizeSpawn` on it first if it is a mob. Recorded entities ([`Self::record_writes`])
    /// carry that on to the live world; in a chunk it runs here ([`StructureMobs`]), drawing
    /// from [`Self::random`].
    pub fn add_entity(&mut self, entity: Compound, finalize: bool) -> bool {
        if finalize
            && self.journal.is_none()
            && let Some((mobs, structures)) = self.mobs
        {
            let [x, y, z] = entity_pos(&entity);
            let pos = BlockPos::containing(x, y, z);
            let site = MobSite {
                pos,
                biome: self.biome(pos),
                placing: self.placing,
                starts: &self.structure_starts,
                structures,
            };
            for entity in mobs.finalize(entity, &site, &mut self.random) {
                self.add_entity(entity, false);
            }
            return true;
        }
        if let Some(writes) = &mut self.structure_writes {
            writes.entities.push(NewEntity {
                nbt: entity,
                finalize,
            });
            return true;
        }
        if self.journal.is_some() {
            // Into the live world, wherever it is (a template's entity may be beyond its blocks).
            self.entity_journal.push(NewEntity {
                nbt: entity,
                finalize,
            });
            return true;
        }
        let [x, _, z] = entity_pos(&entity);
        let pos = BlockPos::new(jcast::d2i(x.floor()), 0, jcast::d2i(z.floor()));
        if !self.is_read_only(pos) {
            self.chunk_mut(pos).add_entity(entity);
        }
        true
    }

    /// Starts recording the writes of a structure part for the plugins' transformers: its
    /// blocks are written as the part places them and its entities held back until
    /// [`Self::apply_transform`]. The part is placed under the lock of its structure's pieces,
    /// which other generation threads wait for; plugin code must not run under it.
    pub fn record_structure_writes(&mut self) {
        self.structure_writes = Some(StructureWrites::default());
    }

    /// Ends the recording of [`Self::record_structure_writes`] and runs the recorded writes
    /// through the plugins' transformers, outside the pieces' lock: each block write in the
    /// order the part made it (`world` the block there before it, as the transformers changed
    /// it), the last one per position placed, then the held-back entities. The part itself
    /// read its own writes untransformed.
    pub fn apply_transform(&mut self, transform: &mut dyn hybrid_chunk::slots::StructureTransform) {
        crate::structure::start::assert_no_pieces_held("a structure transformer");
        let Some(writes) = self.structure_writes.take() else {
            return;
        };
        let mut placed: rustc_hash::FxHashMap<BlockPos, (usize, BlockState)> =
            rustc_hash::FxHashMap::default();
        let mut out = Vec::with_capacity(writes.blocks.len());
        for (i, &(pos, state, before, _)) in writes.blocks.iter().enumerate() {
            let world = placed.get(&pos).map_or(before, |&(_, s)| s);
            let new = transform.block(pos, state, world);
            placed.insert(pos, (i, new));
            out.push(new);
        }
        for (i, &(pos, state, _, update_flags)) in writes.blocks.iter().enumerate() {
            let new = out[i];
            if new != state && placed.get(&pos).is_some_and(|&(last, _)| last == i) {
                self.set_block(pos, new, update_flags);
                self.retype_block_entity(pos, new);
            }
        }
        for NewEntity { nbt, finalize } in writes.entities {
            if let Some(entity) = transformed_entity(transform, nbt) {
                // A mob of a chunk has its start values already.
                self.add_entity(entity, finalize && self.journal.is_some());
            }
        }
    }

    /// A block entity the part created for the block a transformer replaced takes the new
    /// block's type (its data, such as a loot table, stays).
    fn retype_block_entity(&mut self, pos: BlockPos, state: BlockState) {
        let Some(kind) = block_entity_type(state) else {
            return;
        };
        if let Some(tag) = self.chunk_mut(pos).block_entity_mut(pos)
            && !matches!(tag.get("id"), Some(Tag::String(id)) if id == "DUMMY" || id == kind)
        {
            tag.insert("id", Tag::String(kind.into()));
        }
    }

    /// `ChunkAccess.markPosForPostProcessing(pos)` on the chunk holding `pos`.
    pub fn mark_post_processing(&mut self, pos: BlockPos) {
        if self.is_read_only(pos) {
            return;
        }
        self.chunk_mut(pos)
            .mark_post_processing(pos.x, pos.y, pos.z);
    }

    /// A created entity survives a write of another entity block until chunk promotion.
    pub(crate) fn block_entity_id(&mut self, pos: BlockPos) -> Option<&str> {
        self.block_entity_mut(pos)?.get("id")?.as_str()
    }

    /// `getBlockEntity(pos)`: the block entity data, created from a placeholder on first access
    /// (`DUMMY` becomes the block's block entity type).
    pub fn block_entity_mut(&mut self, pos: BlockPos) -> Option<&mut Compound> {
        let state = self.block(pos);
        let chunk = self.chunk_mut(pos);
        let tag = chunk.block_entity_mut(pos)?;
        if matches!(tag.get("id"), Some(Tag::String(id)) if id == "DUMMY") {
            let kind = block_entity_type(state)?;
            tag.insert("id", Tag::String(kind.into()));
            if kind == names::block_entity_type::END_GATEWAY {
                tag.insert("Age", Tag::Long(0));
            }
        }
        Some(tag)
    }

    /// `scheduleTick(pos, block, 0)` (the delay of generation ticks is always 0).
    pub fn schedule_block_tick(&mut self, pos: BlockPos, block: BlockId) {
        if let Some(live) = self.live.as_deref_mut() {
            return live.schedule_block_tick(pos, block, 0);
        }
        if self.is_read_only(pos) {
            return;
        }
        self.chunk_mut(pos)
            .block_ticks_mut()
            .schedule(block, pos, 0);
    }

    /// `scheduleTick(pos, fluid, 0)`; `fluid` is the fluid's source block (water or lava).
    pub fn schedule_fluid_tick(&mut self, pos: BlockPos, fluid: FluidTickKind) {
        if let Some(live) = self.live.as_deref_mut() {
            return live.schedule_fluid_tick(pos, fluid, 0);
        }
        if self.is_read_only(pos) {
            return;
        }
        self.chunk_mut(pos)
            .fluid_ticks_mut()
            .schedule(fluid, pos, 0);
    }
}

/// The writes of a structure part recorded for the plugins' transformers.
#[derive(Debug, Default)]
struct StructureWrites {
    /// Position, state written, the block there before and the update flags, in call order.
    blocks: Vec<(BlockPos, BlockState, BlockState, i32)>,
    /// The entities the part adds, held back.
    entities: Vec<NewEntity>,
}

/// Whether the state's block has a block entity (`BlockState.hasBlockEntity`).
pub fn has_block_entity(state: BlockState) -> bool {
    state.block().info().block_entity != u16::MAX
}

/// The block entity type id of the state's block.
pub fn block_entity_type(state: BlockState) -> Option<&'static str> {
    let id = state.block().info().block_entity;
    if id == u16::MAX {
        return None;
    }
    hybrid_data::registry::Registry::by_name(names::registry::BLOCK_ENTITY_TYPE)
        .and_then(|r| r.name(id))
}

impl std::fmt::Debug for WorldGenRegion<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorldGenRegion")
            .field("center", &self.center)
            .field("radius", &self.radius)
            .finish_non_exhaustive()
    }
}

/// The saved NBT of a new entity of type `id` at `x, y, z` (`id` and `Pos`; generation only
/// records what it needs of entities).
pub fn entity_tag(id: &str, x: f64, y: f64, z: f64) -> Compound {
    Compound::new().with("id", id).with(
        "Pos",
        hybrid_nbt::List(vec![Tag::Double(x), Tag::Double(y), Tag::Double(z)]),
    )
}

/// The `Pos` of an entity tag (0, 0, 0 if missing).
pub fn entity_pos(entity: &Compound) -> [f64; 3] {
    let mut out = [0.0; 3];
    if let Some(Tag::List(list)) = entity.get("Pos") {
        for (slot, tag) in out.iter_mut().zip(&list.0) {
            if let Tag::Double(v) = tag {
                *slot = *v;
            }
        }
    }
    out
}

/// An entity a structure part adds as the transformers leave it (its SNBT through them);
/// `None` when they keep it out. An SNBT they made unreadable keeps the entity as it was.
fn transformed_entity(
    transform: &mut dyn hybrid_chunk::slots::StructureTransform,
    entity: Compound,
) -> Option<Compound> {
    let before = hybrid_nbt::snbt::to_string(&Tag::Compound(entity.clone()));
    let mut data = before.clone();
    if !transform.entity(&mut data) {
        return None;
    }
    if data == before {
        return Some(entity);
    }
    Some(hybrid_nbt::snbt::parse_compound(&data).unwrap_or(entity))
}
