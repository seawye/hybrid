//! `ProtoChunk`: a chunk while it is being generated.
//!
//! Block and biome data live in [`hybrid_chunk::Section`]s, so a finished proto chunk turns
//! into a [`hybrid_chunk::Chunk`] without copying. Heightmaps are kept as plain `i32`s: up to
//! the terrain stage the two world generation heightmaps (`WORLD_SURFACE_WG`, `OCEAN_FLOOR_WG`)
//! follow block changes; after it they are frozen and the four final heightmaps follow instead
//! (`ChunkStatus.heightmapsAfter`).

use hybrid_base::jcast;
use std::sync::{Arc, OnceLock};

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::{
    BiomeId, Biomes, BlockBiomes, Chunk, ChunkLight, DenseBlocks, DensePool, HeightmapKind,
    PalettedContainer, Section, biome_zoom::ChunkBiomeZoom, facts,
};
use hybrid_data::block::{BlockId, BlockState};
use hybrid_nbt::Compound;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::structure::start::ChunkStarts;
use crate::structure::{LongOpenHashSet, StructureId, StructureStart};

mod plugin_writes;

/// A world generation heightmap (`Heightmap.Types.*_WG`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WgHeightmap {
    /// `WORLD_SURFACE_WG`: highest non-air block.
    WorldSurface,
    /// `OCEAN_FLOOR_WG`: highest block in `blocks_motion_in_heightmap`.
    OceanFloor,
}

impl WgHeightmap {
    /// The heightmap type.
    pub const fn kind(self) -> HeightmapKind {
        match self {
            Self::WorldSurface => HeightmapKind::WorldSurfaceWg,
            Self::OceanFloor => HeightmapKind::OceanFloorWg,
        }
    }
}

/// The heightmaps that follow block changes after the terrain stage (`Heightmap.Types` with
/// `Usage.LIVE_WORLD` and `WORLDGEN`, in `EnumSet` order).
const FINAL: [HeightmapKind; 4] = [
    HeightmapKind::WorldSurface,
    HeightmapKind::OceanFloor,
    HeightmapKind::MotionBlocking,
    HeightmapKind::MotionBlockingNoLeaves,
];

/// A tick scheduled during generation (`SavedTick` in `ProtoChunkTicks`): the delay is always 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProtoTick<T> {
    /// The block or fluid that ticks.
    pub kind: T,
    pub pos: BlockPos,
    /// `TickPriority` value (-3 extremely high .. 3 extremely low).
    pub priority: i8,
}

/// Ticks scheduled during generation, deduplicated by type and position (`ProtoChunkTicks`).
#[derive(Clone, Debug)]
pub struct ProtoTicks<T> {
    ticks: Vec<ProtoTick<T>>,
    unique: FxHashSet<(T, BlockPos)>,
}

impl<T> Default for ProtoTicks<T> {
    fn default() -> Self {
        Self {
            ticks: Vec::new(),
            unique: FxHashSet::default(),
        }
    }
}

impl<T> ProtoTicks<T> {
    /// Heap bytes of the ticks and their index.
    fn heap_bytes(&self) -> usize {
        self.ticks.capacity() * size_of::<ProtoTick<T>>()
            + self.unique.capacity() * (size_of::<(T, BlockPos)>() + 1)
    }
}

impl<T: Copy + Eq + std::hash::Hash> ProtoTicks<T> {
    /// `schedule(tick)`: ignored if a tick of the same type is already at the position.
    pub fn schedule(&mut self, kind: T, pos: BlockPos, priority: i8) {
        if self.unique.insert((kind, pos)) {
            self.ticks.push(ProtoTick {
                kind,
                pos,
                priority,
            });
        }
    }

    /// `hasScheduledTick(pos, type)`.
    pub fn has(&self, kind: T, pos: BlockPos) -> bool {
        self.unique.contains(&(kind, pos))
    }

    /// The ticks in scheduling order.
    pub fn ticks(&self) -> &[ProtoTick<T>] {
        &self.ticks
    }
}

/// The type of a scheduled fluid tick: the `minecraft:fluid` id of the ticking fluid (flowing and
/// still fluids are different types, as in Vanilla).
pub type FluidTickKind = u16;

/// A chunk during generation.
#[derive(Clone, Debug)]
pub struct ProtoChunk {
    pos: ChunkPos,
    min_y: i32,
    /// Shared with the chunk runtime's copy until written (a write copies the section).
    sections: Vec<Arc<Section>>,
    /// The noise biomes per section (Vanilla's `NoiseBiomeChunk`), from [`super::Stage::Biomes`]
    /// until the features step drops them; empty without them.
    noise_biomes: Vec<PalettedContainer<Biomes>>,
    /// First free Y above the highest matching block per column (`x + z * 16`), per heightmap,
    /// indexed by [`HeightmapKind::id`].
    heightmaps: [[i32; 256]; 6],
    /// Whether the terrain stage is done: block changes update the final heightmaps from then on.
    terrain_done: bool,
    /// Whether the final heightmaps equal a fresh `primeHeightmaps` of the blocks: true from
    /// the terrain's end until a block changes without updating them.
    final_heightmaps_exact: bool,
    /// The world generation heightmaps of a chunk past the terrain stage that came from storage
    /// ([`Self::defer_wg_heightmaps`]), in [`WgHeightmap`] order: primed at their first use.
    lazy_wg: Option<Box<[OnceLock<[i32; 256]>; 2]>>,
    /// Positions (`BlockPos.asLong` layout is not needed: x, y, z) marked for post-processing.
    post_processing: Vec<(i32, i32, i32)>,
    /// The biomes in the palettes of Vanilla's per-block biome sections
    /// (`collectBiomesInPalette`), set by the terrain stage: `None` before it, or for a chunk
    /// whose generation state came from storage.
    palette_biomes: Option<Box<[BiomeId]>>,
    /// Block entity data by position (`setBlockEntityNbt`, `DUMMY` placeholders included).
    block_entities: FxHashMap<BlockPos, Compound>,
    block_ticks: ProtoTicks<BlockId>,
    fluid_ticks: ProtoTicks<FluidTickKind>,
    /// `structureStarts`: the starts generated in this chunk, in insertion order.
    structure_starts: ChunkStarts,
    /// `structureReferences`: per structure, the start chunks (`ChunkPos.pack`) whose starts
    /// reach this chunk, in order of the first reference.
    structure_references: Vec<(StructureId, LongOpenHashSet)>,
    /// `entities`: entities added during generation (structure mobs, template entities), as
    /// their saved NBT (`id`, `Pos`, ...), in the order they were added.
    entities: Vec<Compound>,
    /// The blocks while the terrain stage builds them ([`Self::begin_dense`] to
    /// [`Self::end_dense`] or [`Self::end_terrain`]); the sections' blocks are stale meanwhile.
    columns: Option<ColumnBlocks>,
    /// The blocks from the end of the terrain stage until the chunk is packed
    /// ([`Self::end_terrain`] to [`hybrid_chunk::Chunk::pack_blocks`]); the sections hold
    /// only the biomes meanwhile (their blocks are air).
    dense: Option<DenseBlocks>,
}

/// Block states of the whole chunk as one plain array, column after column (`x + z * 16`),
/// each bottom up, with the non-air count per section: the terrain stage writes nearly every
/// block of a chunk, column by column, which is much cheaper here than in paletted sections.
#[derive(Clone, Debug)]
struct ColumnBlocks {
    states: Vec<u16>,
    non_air: Vec<u16>,
    /// Blocks per column.
    height: usize,
}

impl ColumnBlocks {
    /// The index of a position: x/z (any, the low four bits count) and `row`, the Y above the
    /// chunk's bottom (below `height`).
    #[inline]
    fn index(&self, x: i32, row: usize, z: i32) -> usize {
        ((jcast::index(z & 15) << 4) | jcast::index(x & 15)) * self.height + row
    }

    /// Sets the state at `index` of `section` and returns the previous one.
    #[inline]
    fn set(&mut self, section: usize, index: usize, state: u16) -> u16 {
        let old = std::mem::replace(&mut self.states[index], state);
        let air = BlockState::AIR.0;
        if old == air && state != air {
            self.non_air[section] += 1;
        } else if old != air && state == air {
            self.non_air[section] -= 1;
        }
        old
    }
}

impl ProtoChunk {
    /// The blocks of [`Self::begin_dense`] while the terrain stage builds them: the states
    /// column after column (`x + z * 16`), each bottom up, and the blocks per column. `None`
    /// outside the terrain stage.
    pub fn terrain_columns(&self) -> Option<(&[u16], usize)> {
        self.columns.as_ref().map(|c| (&c.states[..], c.height))
    }

    /// Moves the blocks into a dense buffer until [`Self::end_dense`]: block reads and writes
    /// are much cheaper there. [`Self::sections`] must not be read for blocks meanwhile.
    /// `spare` is a reused allocation for the buffer (taken; [`Self::end_dense`] gives it back).
    #[allow(
        clippy::cast_possible_truncation,
        reason = "registry, table and node indices stay far below the id type's range"
    )]
    pub fn begin_dense(&mut self, spare: &mut Vec<u16>) {
        if self.columns.is_some() || self.dense.is_some() {
            return;
        }
        let air = BlockState::AIR.0;
        let height = self.sections.len() << 4;
        let mut states = std::mem::take(spare);
        states.clear();
        states.resize(height << 8, air);
        let mut non_air = Vec::with_capacity(self.sections.len());
        let mut unpacked = [0u16; 4096];
        for (index, section) in self.sections.iter().enumerate() {
            let blocks = section.blocks();
            if blocks.single() == Some(air) {
                non_air.push(0);
                continue;
            }
            // Entry `(y << 8) | column` of the section.
            blocks.copy_to(&mut unpacked);
            for (column, states) in states.chunks_exact_mut(height).enumerate() {
                for (y, slot) in states[index << 4..][..16].iter_mut().enumerate() {
                    *slot = unpacked[(y << 8) | column];
                }
            }
            non_air.push(unpacked.iter().filter(|&&s| s != air).count() as u16);
        }
        self.columns = Some(ColumnBlocks {
            states,
            non_air,
            height,
        });
    }

    /// Packs the dense buffer of [`Self::begin_dense`] back into the sections and leaves its
    /// allocation in `spare`.
    pub fn end_dense(&mut self, spare: &mut Vec<u16>) {
        let Some(dense) = self.columns.take() else {
            return;
        };
        for (index, section) in self.sections.iter_mut().enumerate() {
            let biomes = take_biomes(section);
            *section = Arc::new(if dense.non_air[index] == 0 {
                Section::from_containers(PalettedContainer::new(BlockState::AIR.0), biomes)
            } else {
                let (states, bottom) = (&dense.states, index << 4);
                Section::from_columns(
                    |c| {
                        #[allow(clippy::expect_used, reason = "16 states of one column")]
                        states[c * dense.height + bottom..][..16]
                            .try_into()
                            .expect("16 states")
                    },
                    biomes,
                )
            });
        }
        *spare = dense.states;
    }

    /// The end of the terrain stage: moves the blocks of [`Self::begin_dense`] into dense
    /// section arrays from `pool`, where they stay until the chunk is packed (the features and
    /// the light read and write them much cheaper there), or packs them into the sections if
    /// the pool has no room. Leaves the buffer's allocation in `spare`.
    pub fn end_terrain(&mut self, spare: &mut Vec<u16>, pool: &Arc<DensePool>) {
        let Some(columns) = &self.columns else {
            return;
        };
        let Some(dense) = pool.from_columns(&columns.states, columns.height, |section| {
            columns.non_air[section] == 0
        }) else {
            self.end_dense(spare);
            return;
        };
        #[allow(clippy::expect_used, reason = "`columns` was read just above")]
        let columns = self.columns.take().expect("column blocks");
        *spare = columns.states;
        for section in &mut self.sections {
            let biomes = take_biomes(section);
            *section = Arc::new(Section::from_containers(
                PalettedContainer::new(BlockState::AIR.0),
                biomes,
            ));
        }
        self.dense = Some(dense);
    }

    /// Packs dense blocks of either kind into the sections.
    pub fn pack_blocks(&mut self) {
        self.end_dense(&mut Vec::new());
        let Some(dense) = self.dense.take() else {
            return;
        };
        for (index, section) in self.sections.iter_mut().enumerate() {
            let biomes = take_biomes(section);
            *section = Arc::new(dense.pack_section(index, biomes));
        }
    }

    /// The dense blocks of a chunk that stays dense across stages (handed to the runtime with
    /// [`Self::take_parts`]).
    pub fn dense_blocks(&self) -> Option<&DenseBlocks> {
        self.dense.as_ref()
    }

    /// Puts dense blocks taken over from the runtime's chunk back.
    pub fn set_dense(&mut self, dense: Option<DenseBlocks>) {
        self.dense = dense;
    }

    /// An empty chunk of air with every biome set to `biome`.
    pub fn new(pos: ChunkPos, min_y: i32, height: i32, biome: BiomeId) -> Self {
        assert!(
            min_y % 16 == 0 && height % 16 == 0 && height > 0,
            "unaligned chunk height"
        );
        let air = BlockState::AIR.0;
        Self {
            pos,
            min_y,
            sections: (0..height / 16)
                .map(|_| Arc::new(Section::new(air, biome)))
                .collect(),
            noise_biomes: (0..height / 16)
                .map(|_| PalettedContainer::new(biome))
                .collect(),
            heightmaps: [[min_y; 256]; 6],
            terrain_done: false,
            final_heightmaps_exact: false,
            lazy_wg: None,
            post_processing: Vec::new(),
            palette_biomes: None,
            block_entities: FxHashMap::default(),
            block_ticks: ProtoTicks::default(),
            fluid_ticks: ProtoTicks::default(),
            structure_starts: Vec::new(),
            structure_references: Vec::new(),
            entities: Vec::new(),
            columns: None,
            dense: None,
        }
    }

    /// A chunk taken over from the chunk runtime between two stages: its sections, with the
    /// world generation heightmaps computed from the blocks; with `terrain_done` (a chunk past
    /// the terrain stage) the final heightmaps are primed too.
    pub fn from_sections(
        pos: ChunkPos,
        min_y: i32,
        sections: Vec<Arc<Section>>,
        terrain_done: bool,
    ) -> Self {
        assert!(min_y % 16 == 0 && !sections.is_empty(), "unaligned chunk");
        let mut chunk = Self {
            pos,
            min_y,
            sections,
            noise_biomes: Vec::new(),
            heightmaps: [[min_y; 256]; 6],
            terrain_done: false,
            final_heightmaps_exact: false,
            lazy_wg: None,
            post_processing: Vec::new(),
            palette_biomes: None,
            block_entities: FxHashMap::default(),
            block_ticks: ProtoTicks::default(),
            fluid_ticks: ProtoTicks::default(),
            structure_starts: Vec::new(),
            structure_references: Vec::new(),
            entities: Vec::new(),
            columns: None,
            dense: None,
        };
        chunk.prime(&[
            WgHeightmap::WorldSurface.kind(),
            WgHeightmap::OceanFloor.kind(),
        ]);
        if terrain_done {
            chunk.finish_terrain();
        }
        chunk
    }

    /// Takes the sections out to hand them to the chunk runtime; the chunk keeps everything
    /// else (heightmaps, block entities, ticks) and must get sections back with
    /// [`Self::set_sections`] before it is used again.
    pub fn take_sections(&mut self) -> Vec<Arc<Section>> {
        self.pack_blocks();
        std::mem::take(&mut self.sections)
    }

    /// Heap bytes of what the chunk keeps besides its sections and dense blocks (heightmaps,
    /// ticks, block entities, structure data, entities; nested tags shallowly): the state a
    /// chunk carries between its generation steps (`/hybrid memory`).
    pub fn state_heap_bytes(&self) -> usize {
        size_of::<Self>()
            + self.noise_biomes.capacity() * size_of::<PalettedContainer<Biomes>>()
            + self
                .noise_biomes
                .iter()
                .map(PalettedContainer::heap_bytes)
                .sum::<usize>()
            + self
                .lazy_wg
                .as_ref()
                .map_or(0, |_| 2 * size_of::<OnceLock<[i32; 256]>>())
            + self.post_processing.capacity() * size_of::<(i32, i32, i32)>()
            + self
                .palette_biomes
                .as_ref()
                .map_or(0, |b| size_of_val(&**b))
            + self.block_entities.capacity() * (size_of::<(BlockPos, Compound)>() + 1)
            + self.block_ticks.heap_bytes()
            + self.fluid_ticks.heap_bytes()
            + self.structure_starts.capacity() * size_of::<(StructureId, Arc<StructureStart>)>()
            + self
                .structure_references
                .iter()
                .map(|(_, set)| size_of::<(StructureId, LongOpenHashSet)>() + set.heap_bytes())
                .sum::<usize>()
            + self.entities.capacity() * size_of::<Compound>()
            + self.columns.as_ref().map_or(0, |c| {
                c.states.capacity() * size_of::<u16>() + c.non_air.capacity() * size_of::<u16>()
            })
    }

    /// [`Self::take_sections`] without packing dense section arrays: the sections and the
    /// dense blocks, if any (then the sections hold only the biomes).
    pub fn take_parts(&mut self) -> (Vec<Arc<Section>>, Option<DenseBlocks>) {
        self.end_dense(&mut Vec::new());
        (std::mem::take(&mut self.sections), self.dense.take())
    }

    /// The sections for their biomes (while the blocks are dense, their blocks are air).
    pub fn biome_sections(&self) -> &[Arc<Section>] {
        &self.sections
    }

    /// Puts the chunk's sections back (see [`Self::take_sections`]); they must hold the blocks
    /// they held when taken, as the heightmaps are kept.
    pub fn set_sections(&mut self, sections: Vec<Arc<Section>>) {
        self.sections = sections;
    }

    /// The chunk position.
    pub fn pos(&self) -> ChunkPos {
        self.pos
    }

    /// Lowest block Y (`getMinY`).
    pub fn min_y(&self) -> i32 {
        self.min_y
    }

    /// Number of block rows (`getHeight`).
    pub fn height(&self) -> i32 {
        jcast::len(self.sections.len()) * 16
    }

    /// Highest block Y (`getMaxY`).
    pub fn max_y(&self) -> i32 {
        self.min_y + self.height() - 1
    }

    /// `isOutsideBuildHeight(y)`.
    #[inline]
    #[allow(
        clippy::cast_possible_truncation,
        reason = "registry, table and node indices stay far below the id type's range"
    )]
    pub fn is_outside(&self, y: i32) -> bool {
        y.wrapping_sub(self.min_y).cast_unsigned() >= (self.sections.len() << 4) as u32
    }

    /// `getSectionIndex(y)`.
    #[inline]
    pub fn section_index(&self, y: i32) -> usize {
        jcast::index((y >> 4) - (self.min_y >> 4))
    }

    /// Sections, bottom first.
    pub fn sections(&self) -> &[Arc<Section>] {
        debug_assert!(
            self.columns.is_none() && self.dense.is_none(),
            "sections read in dense mode"
        );
        &self.sections
    }

    /// Mutable section by index.
    pub fn section_mut(&mut self, index: usize) -> &mut Section {
        self.pack_blocks();
        self.final_heightmaps_exact = false;
        Arc::make_mut(&mut self.sections[index])
    }

    /// `getHighestFilledSectionIndex()`: the highest section with a non-air block, or -1.
    pub fn highest_filled_section_index(&self) -> i32 {
        if let Some(dense) = &self.columns {
            return dense
                .non_air
                .iter()
                .rposition(|&n| n > 0)
                .map_or(-1, jcast::len);
        }
        if let Some(dense) = &self.dense {
            return (0..dense.sections())
                .rposition(|i| dense.non_air(i) > 0)
                .map_or(-1, jcast::len);
        }
        self.sections
            .iter()
            .rposition(|s| !s.summary().is_empty())
            .map_or(-1, jcast::len)
    }

    /// `getBlockState(x, y, z)` with world coordinates; air outside the height.
    #[inline]
    pub fn block(&self, x: i32, y: i32, z: i32) -> BlockState {
        if self.is_outside(y) {
            return BlockState::AIR;
        }
        self.block_inside(x, y, z)
    }

    /// [`Self::block`] of a block within the height: the dense blocks of the features stage
    /// are read in place, the other storages through a call (the features stage reads blocks
    /// of its region one by one, mostly from dense chunks).
    #[inline(always)]
    pub(crate) fn block_inside(&self, x: i32, y: i32, z: i32) -> BlockState {
        if self.columns.is_none()
            && let Some(dense) = &self.dense
        {
            return BlockState(dense.get(dense.index(x, jcast::index(y - self.min_y), z)));
        }
        self.stored_block(x, y, z)
    }

    /// [`Self::block_inside`] from the column blocks of the terrain stage or the sections.
    #[inline(never)]
    fn stored_block(&self, x: i32, y: i32, z: i32) -> BlockState {
        if let Some(dense) = &self.columns {
            return BlockState(dense.states[dense.index(x, jcast::index(y - self.min_y), z)]);
        }
        if let Some(dense) = &self.dense {
            return BlockState(dense.get(dense.index(x, jcast::index(y - self.min_y), z)));
        }
        BlockState(self.sections[self.section_index(y)].block(
            (x & 15).cast_unsigned(),
            (y & 15).cast_unsigned(),
            (z & 15).cast_unsigned(),
        ))
    }

    /// Appends the states of the column at world `x`, `z` from `min_y` to `max_y` (inclusive,
    /// bottom up) to `out`; air outside the height.
    pub fn column_states(&self, x: i32, z: i32, min_y: i32, max_y: i32, out: &mut Vec<BlockState>) {
        let Some(dense) = &self.columns else {
            if let Some(dense) = &self.dense {
                Self::dense_column_states(dense, self.min_y, x, z, min_y, max_y, out);
            } else {
                out.extend((min_y..=max_y).map(|y| self.block(x, y, z)));
            }
            return;
        };
        let (bottom, top) = (self.min_y, self.max_y());
        let (from, to) = (min_y.max(bottom), max_y.min(top));
        out.extend((min_y..from.min(max_y + 1)).map(|_| BlockState::AIR));
        if from <= to {
            let start = dense.index(x, jcast::index(from - bottom), z);
            let count = jcast::index(to - from + 1);
            out.extend(
                dense.states[start..start + count]
                    .iter()
                    .map(|&state| BlockState(state)),
            );
        }
        out.extend((to.max(min_y - 1) + 1..=max_y).map(|_| BlockState::AIR));
    }

    /// [`Self::column_states`] of dense section arrays: section by section.
    fn dense_column_states(
        dense: &DenseBlocks,
        bottom: i32,
        x: i32,
        z: i32,
        min_y: i32,
        max_y: i32,
        out: &mut Vec<BlockState>,
    ) {
        let top = bottom + jcast::len(dense.height()) - 1;
        let (from, to) = (min_y.max(bottom), max_y.min(top));
        out.extend((min_y..from.min(max_y + 1)).map(|_| BlockState::AIR));
        if from <= to {
            let column = jcast::index(((z & 15) << 4) | (x & 15)) << 4;
            let (mut row, end) = (jcast::index(from - bottom), jcast::index(to - bottom) + 1);
            while row < end {
                let section = row >> 4;
                let stop = ((section + 1) << 4).min(end);
                let states = &dense.section_states(section)[column..column + 16];
                out.extend(
                    states[(row & 15)..=((stop - 1) % 16)]
                        .iter()
                        .map(|&state| BlockState(state)),
                );
                row = stop;
            }
        }
        out.extend((to.max(min_y - 1) + 1..=max_y).map(|_| BlockState::AIR));
    }

    /// Writes a whole column of a chunk that is still empty, while the terrain is built in the
    /// dense buffer: `states` are the blocks at world `x`, `z` from `min_y` up. Sets the two
    /// world generation heightmaps of the column from its highest matching blocks, as the
    /// block-by-block updates of an empty column do. Returns `false` (nothing done) if the
    /// chunk is not in that state or the column does not fit.
    pub(crate) fn write_empty_column(
        &mut self,
        x: i32,
        z: i32,
        min_y: i32,
        states: &[BlockState],
    ) -> bool {
        let Some(dense) = &mut self.columns else {
            return false;
        };
        let column = (jcast::index(z & 15) << 4) | jcast::index(x & 15);
        let bottom = min_y - self.min_y;
        if self.terrain_done
            || bottom < 0
            || jcast::index(bottom) + states.len() > dense.height
            || self.heightmaps[HeightmapKind::WorldSurfaceWg.id() as usize][column] != self.min_y
            || self.heightmaps[HeightmapKind::OceanFloorWg.id() as usize][column] != self.min_y
        {
            return false;
        }
        let air = BlockState::AIR;
        let bottom = jcast::index(bottom);
        let start = dense.index(x, bottom, z);
        let target = &mut dense.states[start..start + states.len()];
        // The column must still be air (then the counts below are right).
        if target.iter().any(|&state| state != air.0) {
            return false;
        }
        // Section by section: copied and counted in one pass.
        let mut row = 0;
        while row < states.len() {
            let section = (bottom + row) >> 4;
            let end = (((section + 1) << 4) - bottom).min(states.len());
            let mut count = 0u16;
            for (slot, state) in target[row..end].iter_mut().zip(&states[row..end]) {
                *slot = state.0;
                count += u16::from(state.0 != air.0);
            }
            dense.non_air[section] += count;
            row = end;
        }
        let (mut surface, mut ocean_floor) = (None, None);
        for (row, &state) in states.iter().enumerate().rev() {
            if state == air {
                continue;
            }
            let y = bottom + row;
            let flags = facts::block_flags(state.0);
            surface = surface.or(HeightmapKind::WorldSurfaceWg.matches(flags).then_some(y));
            ocean_floor = HeightmapKind::OceanFloorWg.matches(flags).then_some(y);
            if ocean_floor.is_some() {
                break;
            }
        }
        for (kind, top) in [
            (HeightmapKind::WorldSurfaceWg, surface),
            (HeightmapKind::OceanFloorWg, ocean_floor),
        ] {
            if let Some(y) = top {
                self.heightmaps[kind.id() as usize][column] = self.min_y + jcast::len(y) + 1;
            }
        }
        true
    }

    /// Replaces `old`, the block at a position inside the height, by `state` if that cannot
    /// change a heightmap or a block count: while the terrain is built in the dense buffer and
    /// both are non-air blocks matching the same world generation heightmaps (the heightmaps
    /// already cover `old`). Returns whether it did; otherwise use [`Self::set_block`].
    #[inline]
    pub(crate) fn replace_solid(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        old: BlockState,
        state: BlockState,
    ) -> bool {
        const HEIGHTMAPS: u8 = facts::AIR | facts::BLOCKS_MOTION | facts::FLUID;
        let (old_flags, flags) = (facts::block_flags(old.0), facts::block_flags(state.0));
        let Some(dense) = &mut self.columns else {
            return false;
        };
        if self.terrain_done
            || old_flags & (facts::AIR | facts::FLUID) != 0
            || (old_flags ^ flags) & HEIGHTMAPS != 0
            || y < self.min_y
            || jcast::index(y - self.min_y) >= dense.height
        {
            return false;
        }
        let index = dense.index(x, jcast::index(y - self.min_y), z);
        match dense.states.get_mut(index) {
            Some(slot) if *slot == old.0 => {
                *slot = state.0;
                true
            }
            _ => false,
        }
    }

    /// [`Self::replace_solid`] for the run of blocks of column `x`, `z` from `from_y` up, whose
    /// current blocks are `olds`: replaces all of them by `state` if it can replace each one,
    /// otherwise none. Returns whether it did.
    pub(crate) fn replace_solid_run(
        &mut self,
        x: i32,
        z: i32,
        from_y: i32,
        olds: &[BlockState],
        state: BlockState,
    ) -> bool {
        const HEIGHTMAPS: u8 = facts::AIR | facts::BLOCKS_MOTION | facts::FLUID;
        let flags = facts::block_flags(state.0);
        let Some(dense) = &mut self.columns else {
            return false;
        };
        if self.terrain_done || from_y < self.min_y {
            return false;
        }
        let row = jcast::index(from_y - self.min_y);
        if row + olds.len() > dense.height {
            return false;
        }
        let start = dense.index(x, row, z);
        let slots = &mut dense.states[start..start + olds.len()];
        let mut checked = None;
        for (&slot, old) in slots.iter().zip(olds) {
            if slot != old.0 {
                return false;
            }
            if checked != Some(slot) {
                let old_flags = facts::block_flags(slot);
                if old_flags & (facts::AIR | facts::FLUID) != 0
                    || (old_flags ^ flags) & HEIGHTMAPS != 0
                {
                    return false;
                }
                checked = Some(slot);
            }
        }
        slots.fill(state.0);
        true
    }

    /// `getBlockState(pos)` with Vanilla's `VOID_AIR` outside the build height.
    #[inline]
    pub fn block_or_void(&self, x: i32, y: i32, z: i32) -> BlockState {
        if self.is_outside(y) {
            return void_air();
        }
        self.block(x, y, z)
    }

    /// `ProtoChunk.setBlockState(pos, state)` before `INITIALIZE_LIGHT`: sets the block and
    /// updates the heightmaps of the current status. Returns the old state (`VOID_AIR` outside
    /// the build height).
    #[inline]
    pub fn set_block(&mut self, x: i32, y: i32, z: i32, state: BlockState) -> BlockState {
        if self.is_outside(y) {
            return void_air();
        }
        let index = self.section_index(y);
        let (lx, lz) = ((x & 15).cast_unsigned(), (z & 15).cast_unsigned());
        let old = if let Some(dense) = &mut self.columns {
            if dense.non_air[index] == 0 && state == BlockState::AIR {
                return state;
            }
            let at = dense.index(x, jcast::index(y - self.min_y), z);
            BlockState(dense.set(index, at, state.0))
        } else if let Some(dense) = &mut self.dense {
            if dense.non_air(index) == 0 && state == BlockState::AIR {
                return state;
            }
            let at = dense.index(x, jcast::index(y - self.min_y), z);
            BlockState(dense.set(index, at, state.0))
        } else {
            let section = &mut self.sections[index];
            if section.summary().is_empty() && state == BlockState::AIR {
                return state;
            }
            BlockState(Arc::make_mut(section).set_block(lx, (y & 15).cast_unsigned(), lz, state.0))
        };
        let (lx, lz) = (lx as usize, lz as usize);
        if self.terrain_done {
            for kind in FINAL {
                self.update_kind(kind, lx, y, lz, state);
            }
        } else {
            self.update_kind(HeightmapKind::WorldSurfaceWg, lx, y, lz, state);
            self.update_kind(HeightmapKind::OceanFloorWg, lx, y, lz, state);
        }
        old
    }

    /// A chunk past the terrain stage from storage: Vanilla saves only the final heightmaps then
    /// (`ChunkStatus.heightmapsAfter`), so its `ProtoChunk.getHeight` primes a world generation
    /// heightmap from the blocks at its first use and keeps it (block changes update only the
    /// final ones). Features placed in the meantime count, the trees before the grass of the
    /// same decoration (#499).
    pub fn defer_wg_heightmaps(&mut self) {
        if self.terrain_done {
            self.lazy_wg = Some(Box::default());
        }
    }

    /// A chunk past the terrain stage from storage that Vanilla loads at an earlier status (a
    /// chunk of an older version, `MoveNoiseBiomesFix` retrogen): `heightmapsAfter` of that
    /// status are the world generation heightmaps, so they are primed from the blocks when it
    /// loads, before anything is placed in it.
    pub fn prime_wg_heightmaps(&mut self) {
        self.lazy_wg = None;
        self.prime(&[HeightmapKind::WorldSurfaceWg, HeightmapKind::OceanFloorWg]);
    }

    /// Ends the terrain stage: primes the final heightmaps from the blocks
    /// (`Heightmap.primeHeightmaps`) and copies them into the world generation ones; from now on block changes update them instead of the
    /// world generation heightmaps.
    pub fn finish_terrain(&mut self) {
        self.terrain_done = true;
        self.prime(&FINAL);
        self.final_heightmaps_exact = true;
        self.copy_wg_heightmaps();
    }

    /// Forgets the post-processing marks (to record them again in another order).
    pub fn take_post_processing(&mut self) -> Vec<(i32, i32, i32)> {
        std::mem::take(&mut self.post_processing)
    }

    /// The final heightmap `kind` (first free Y per column `x + z * 16`) when it is known to
    /// equal a fresh prime of the blocks (`Heightmap.primeHeightmaps`).
    pub fn exact_final_heightmap(&self, kind: HeightmapKind) -> Option<&[i32; 256]> {
        (self.terrain_done && self.final_heightmaps_exact && FINAL.contains(&kind))
            .then(|| &self.heightmaps[kind.id() as usize])
    }

    /// Notes a block change that bypassed the heightmaps.
    #[inline]
    fn note_unmapped_change(&mut self, old: u16, new: u16) {
        if self.terrain_done && old != new {
            let (old, new) = (facts::block_flags(old), facts::block_flags(new));
            if FINAL
                .iter()
                .any(|kind| kind.matches(old) != kind.matches(new))
            {
                self.final_heightmaps_exact = false;
            }
        }
    }

    /// `Heightmap.primeHeightmaps` for `kinds`: each column's highest matching block.
    fn prime(&mut self, kinds: &[HeightmapKind]) {
        let top = (self.highest_filled_section_index() + 1) * 16 + self.min_y;
        for column in 0..256 {
            let (x, z) = (jcast::len(column & 15), jcast::len(column >> 4));
            for kind in kinds {
                self.heightmaps[kind.id() as usize][column] = self.min_y;
            }
            let mut remaining = kinds.len();
            let mut done = [false; 6];
            for y in (self.min_y..top).rev() {
                let state = self.block(x, y, z);
                if state == BlockState::AIR {
                    continue;
                }
                let flags = facts::block_flags(state.0);
                for (i, kind) in kinds.iter().enumerate() {
                    if !done[i] && kind.matches(flags) {
                        done[i] = true;
                        remaining -= 1;
                        self.heightmaps[kind.id() as usize][column] = y + 1;
                    }
                }
                if remaining == 0 {
                    break;
                }
            }
        }
    }

    /// Whether [`Self::finish_terrain`] ran.
    pub fn terrain_done(&self) -> bool {
        self.terrain_done
    }

    /// `LevelChunkSection.setBlockState` without heightmap updates (as `doFill` writes).
    #[inline]
    pub fn set_block_raw(&mut self, x: i32, y: i32, z: i32, state: BlockState) {
        let index = self.section_index(y);
        let old = if let Some(dense) = &mut self.columns {
            let at = dense.index(x, jcast::index(y - self.min_y), z);
            dense.set(index, at, state.0)
        } else if let Some(dense) = &mut self.dense {
            let at = dense.index(x, jcast::index(y - self.min_y), z);
            dense.set(index, at, state.0)
        } else {
            Arc::make_mut(&mut self.sections[index]).set_block(
                (x & 15).cast_unsigned(),
                (y & 15).cast_unsigned(),
                (z & 15).cast_unsigned(),
                state.0,
            )
        };
        self.note_unmapped_change(old, state.0);
    }

    /// `getHeight(type, x, z)` of a world generation heightmap: the highest matching block Y,
    /// or `min_y - 1`. Local x/z.
    #[inline]
    pub fn height_at(&self, map: WgHeightmap, x: usize, z: usize) -> i32 {
        self.heightmap(map.kind(), x, z)
    }

    /// `getHeight(type, x, z)`: the highest matching block Y, or `min_y - 1`. Local x/z. The
    /// final heightmaps are only valid after [`Self::finish_terrain`].
    #[inline]
    pub fn heightmap(&self, kind: HeightmapKind, x: usize, z: usize) -> i32 {
        self.heights(kind)[x + z * 16] - 1
    }

    /// The heights of every column of a heightmap (`x + z * 16`): [`Self::heightmap`] + 1.
    #[inline]
    pub fn heights(&self, kind: HeightmapKind) -> &[i32; 256] {
        if let Some(lazy) = &self.lazy_wg {
            let map = match kind {
                HeightmapKind::WorldSurfaceWg => Some(&lazy[0]),
                HeightmapKind::OceanFloorWg => Some(&lazy[1]),
                _ => None,
            };
            if let Some(map) = map {
                return map.get_or_init(|| self.primed(kind));
            }
        }
        &self.heightmaps[kind.id() as usize]
    }

    /// `Heightmap.primeHeightmaps` of one heightmap without keeping it.
    #[cold]
    fn primed(&self, kind: HeightmapKind) -> [i32; 256] {
        let top = (self.highest_filled_section_index() + 1) * 16 + self.min_y;
        let mut map = [self.min_y; 256];
        // Column order `x | z << 4`: z outer, x inner.
        let columns = (0..16).flat_map(|z| (0..16).map(move |x| (x, z)));
        for (height, (x, z)) in map.iter_mut().zip(columns) {
            *height = (self.min_y..top)
                .rev()
                .find(|&y| {
                    let state = self.block(x, y, z);
                    state != BlockState::AIR && kind.matches(facts::block_flags(state.0))
                })
                .map_or(self.min_y, |y| y + 1);
        }
        map
    }

    /// `Heightmap.update(x, y, z, state)` of a world generation heightmap with local x/z and
    /// world y.
    pub fn update_heightmap(
        &mut self,
        map: WgHeightmap,
        x: usize,
        y: i32,
        z: usize,
        state: BlockState,
    ) {
        self.update_kind(map.kind(), x, y, z, state);
    }

    #[inline]
    fn update_kind(&mut self, kind: HeightmapKind, x: usize, y: i32, z: usize, state: BlockState) {
        // Below the top block of the column nothing changes: the common case.
        if y <= self.heightmaps[kind.id() as usize][x + z * 16] - 2 {
            return;
        }
        self.update_kind_at_top(kind, x, y, z, state);
    }

    /// [`Self::update_kind`] at or above the column's top block.
    #[inline(never)]
    fn update_kind_at_top(
        &mut self,
        kind: HeightmapKind,
        x: usize,
        y: i32,
        z: usize,
        state: BlockState,
    ) {
        let index = kind.id() as usize;
        let column = x + z * 16;
        let first_available = self.heightmaps[index][column];
        if kind.matches(facts::block_flags(state.0)) {
            if y >= first_available {
                self.heightmaps[index][column] = y + 1;
            }
        } else if first_available - 1 == y {
            let mut found = self.min_y;
            for below in (self.min_y..y).rev() {
                if kind.matches(facts::block_flags(
                    self.block(jcast::len(x), below, jcast::len(z)).0,
                )) {
                    found = below + 1;
                    break;
                }
            }
            self.heightmaps[index][column] = found;
        }
    }

    /// Block entity data at a position.
    pub fn block_entity(&self, pos: BlockPos) -> Option<&Compound> {
        self.block_entities.get(&pos)
    }

    /// Mutable block entity data at a position.
    pub fn block_entity_mut(&mut self, pos: BlockPos) -> Option<&mut Compound> {
        self.block_entities.get_mut(&pos)
    }

    /// `setBlockEntityNbt`: replaces the block entity data at a position.
    pub fn set_block_entity(&mut self, pos: BlockPos, data: Compound) {
        self.block_entities.insert(pos, data);
    }

    /// `removeBlockEntity(pos)`.
    pub fn remove_block_entity(&mut self, pos: BlockPos) {
        self.block_entities.remove(&pos);
    }

    /// All block entities.
    pub fn block_entities(&self) -> &FxHashMap<BlockPos, Compound> {
        &self.block_entities
    }

    /// `addEntity(tag)`: stores an entity added during generation.
    pub fn add_entity(&mut self, entity: Compound) {
        self.entities.push(entity);
    }

    /// The entities added during generation, in order.
    pub fn entities(&self) -> &[Compound] {
        &self.entities
    }

    /// Scheduled block ticks.
    pub fn block_ticks(&self) -> &ProtoTicks<BlockId> {
        &self.block_ticks
    }

    /// Scheduled block ticks, mutable.
    pub fn block_ticks_mut(&mut self) -> &mut ProtoTicks<BlockId> {
        &mut self.block_ticks
    }

    /// Scheduled fluid ticks.
    pub fn fluid_ticks(&self) -> &ProtoTicks<FluidTickKind> {
        &self.fluid_ticks
    }

    /// Scheduled fluid ticks, mutable.
    pub fn fluid_ticks_mut(&mut self) -> &mut ProtoTicks<FluidTickKind> {
        &mut self.fluid_ticks
    }

    /// The block at world `x`, `z` and `y` inside section `section` (`y` within the build
    /// height), for bulk writers that look the section up once per row.
    #[inline]
    pub(crate) fn section_block(&self, section: usize, x: i32, y: i32, z: i32) -> BlockState {
        if let Some(dense) = &self.columns {
            return BlockState(dense.states[dense.index(x, jcast::index(y - self.min_y), z)]);
        }
        if let Some(dense) = &self.dense {
            return BlockState(dense.get(dense.index(x, jcast::index(y - self.min_y), z)));
        }
        BlockState(self.sections[section].block(
            (x & 15).cast_unsigned(),
            (y & 15).cast_unsigned(),
            (z & 15).cast_unsigned(),
        ))
    }

    /// [`Self::set_block_in_section`] with the section index of `y` already known.
    #[inline]
    pub(crate) fn set_section_block(
        &mut self,
        section: usize,
        x: i32,
        y: i32,
        z: i32,
        state: BlockState,
    ) {
        let old = if let Some(dense) = &mut self.columns {
            let at = dense.index(x, jcast::index(y - self.min_y), z);
            dense.set(section, at, state.0)
        } else if let Some(dense) = &mut self.dense {
            let at = dense.index(x, jcast::index(y - self.min_y), z);
            dense.set(section, at, state.0)
        } else {
            Arc::make_mut(&mut self.sections[section]).set_block(
                (x & 15).cast_unsigned(),
                (y & 15).cast_unsigned(),
                (z & 15).cast_unsigned(),
                state.0,
            )
        };
        self.note_unmapped_change(old, state.0);
    }

    /// [`Self::set_section_block`] for the blocks of column `x`, `z` from `y_min` to `y_max`
    /// (inside the build height), bottom up: `replace` gets each block and returns its
    /// replacement, if any. Dense sections are made their own once per section (at their first
    /// change) instead of on every write. Returns the replacements.
    pub(crate) fn replace_in_column(
        &mut self,
        (x, z): (i32, i32),
        (y_min, y_max): (i32, i32),
        mut replace: impl FnMut(BlockState) -> Option<BlockState>,
    ) -> i32 {
        let min_y = self.min_y;
        let check = self.terrain_done && self.final_heightmaps_exact;
        let Some(dense) = &mut self.dense else {
            let mut placed = 0;
            for y in y_min..=y_max {
                let section = jcast::index(y - min_y) >> 4;
                if let Some(state) = replace(self.section_block(section, x, y, z)) {
                    self.set_section_block(section, x, y, z, state);
                    placed += 1;
                }
            }
            return placed;
        };
        let flags = facts::block_flag_table();
        let flag = |state: u16| flags.get(usize::from(state)).copied().unwrap_or(0);
        // `note_unmapped_change` for all writes: whether one changes a final heightmap.
        let mut exact = true;
        let mut placed = 0;
        let (mut row, last) = (jcast::index(y_min - min_y), jcast::index(y_max - min_y));
        while row <= last {
            let section = row >> 4;
            let end = last.min((section << 4) | 15);
            let first = dense.index(x, row, z);
            let count = end - row + 1;
            // Read until the first change: a section nothing changes in stays shared.
            let states = dense.section_states(section);
            let mut change = None;
            for i in 0..count {
                let old = states[(first + i) & 4095];
                if let Some(state) = replace(BlockState(old)) {
                    placed += 1;
                    if state.0 != old {
                        change = Some((i, state.0));
                        break;
                    }
                }
            }
            if let Some((at, state)) = change {
                let mut writer = dense.section_writer(section);
                let mut next = Some(state);
                for i in at..count {
                    let state = match next.take() {
                        Some(state) => state,
                        None => match replace(BlockState(writer.get(first + i))) {
                            Some(state) => {
                                placed += 1;
                                state.0
                            }
                            None => continue,
                        },
                    };
                    let old = writer.set(first + i, state);
                    if check && exact && old != state {
                        let (old, new) = (flag(old), flag(state));
                        exact = FINAL
                            .iter()
                            .all(|kind| kind.matches(old) == kind.matches(new));
                    }
                }
            }
            row = end + 1;
        }
        if !exact {
            self.final_heightmaps_exact = false;
        }
        placed
    }

    /// Sets a block in its section only, as `BulkSectionAccess` writes (no heightmap updates).
    #[inline]
    pub fn set_block_in_section(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        state: BlockState,
    ) -> BlockState {
        let index = self.section_index(y);
        let old = if let Some(dense) = &mut self.columns {
            let at = dense.index(x, jcast::index(y - self.min_y), z);
            dense.set(index, at, state.0)
        } else if let Some(dense) = &mut self.dense {
            let at = dense.index(x, jcast::index(y - self.min_y), z);
            dense.set(index, at, state.0)
        } else {
            Arc::make_mut(&mut self.sections[index]).set_block(
                (x & 15).cast_unsigned(),
                (y & 15).cast_unsigned(),
                (z & 15).cast_unsigned(),
                state.0,
            )
        };
        self.note_unmapped_change(old, state.0);
        BlockState(old)
    }

    /// `markPosForPostProcessing(pos)`; positions outside the build height are ignored.
    pub fn mark_post_processing(&mut self, x: i32, y: i32, z: i32) {
        if !self.is_outside(y) {
            self.post_processing.push((x, y, z));
        }
    }

    /// The biomes in the palettes of Vanilla's per-block biome sections, once the terrain
    /// stage set them ([`Self::set_palette_biomes`]).
    pub fn palette_biomes(&self) -> Option<&[BiomeId]> {
        self.palette_biomes.as_deref()
    }

    /// Sets [`Self::palette_biomes`].
    pub fn set_palette_biomes(&mut self, biomes: Vec<BiomeId>) {
        self.palette_biomes = Some(biomes.into_boxed_slice());
    }

    /// Positions marked for post-processing, in marking order (duplicates possible).
    pub fn post_processing(&self) -> &[(i32, i32, i32)] {
        &self.post_processing
    }

    /// Noise biome at quart coordinates of this chunk: y is clamped to the chunk, x and z are
    /// taken modulo the chunk. Without noise biomes (dropped by the features step, or a chunk
    /// from storage) the biome of the quart's first block, as Vanilla's biome step reads a
    /// neighbour without them.
    pub fn noise_biome(&self, quart_x: i32, quart_y: i32, quart_z: i32) -> BiomeId {
        let min_quart = self.min_y >> 2;
        let max_quart = min_quart + (self.height() >> 2) - 1;
        let qy = quart_y.clamp(min_quart, max_quart);
        let section = self.section_index(qy << 2);
        match self.noise_biomes.get(section) {
            Some(biomes) => biomes.get_at(
                (quart_x & 3).cast_unsigned(),
                (qy & 3).cast_unsigned(),
                (quart_z & 3).cast_unsigned(),
            ),
            None => self.block_biome(quart_x << 2, quart_y << 2, quart_z << 2),
        }
    }

    /// `getBiome(x, y, z)`: the biome of a block of this chunk (y clamped to the chunk, x and z
    /// taken modulo the chunk).
    pub fn block_biome(&self, x: i32, y: i32, z: i32) -> BiomeId {
        let y = y.clamp(self.min_y, self.max_y());
        self.sections[self.section_index(y)].biome(
            (x & 15).cast_unsigned(),
            (y & 15).cast_unsigned(),
            (z & 15).cast_unsigned(),
        )
    }

    /// Sets the noise biome at quart coordinates inside the chunk.
    pub fn set_noise_biome(&mut self, quart_x: i32, quart_y: i32, quart_z: i32, biome: BiomeId) {
        let section = self.section_index(quart_y << 2);
        if self.noise_biomes.len() != self.sections.len() {
            self.noise_biomes = vec![PalettedContainer::new(0); self.sections.len()];
        }
        self.noise_biomes[section].set_at(
            (quart_x & 3).cast_unsigned(),
            (quart_y & 3).cast_unsigned(),
            (quart_z & 3).cast_unsigned(),
            biome,
        );
    }

    /// Sets the noise biomes of the section at `index` (0: the bottom one).
    pub fn set_noise_biome_section(&mut self, index: usize, biomes: PalettedContainer<Biomes>) {
        if self.noise_biomes.len() != self.sections.len() {
            self.noise_biomes = vec![PalettedContainer::new(0); self.sections.len()];
        }
        self.noise_biomes[index] = biomes;
    }

    /// The noise biomes per section, bottom first; empty without them.
    pub fn noise_biome_sections(&self) -> &[PalettedContainer<Biomes>] {
        &self.noise_biomes
    }

    /// The noise biomes per section; for a chunk without them, the biome of each quart's first
    /// block (Vanilla's biome step reads such a neighbour with `getBiome`).
    pub fn noise_biomes_or_blocks(&self) -> Vec<PalettedContainer<Biomes>> {
        if self.noise_biomes.len() == self.sections.len() {
            return self.noise_biomes.clone();
        }
        let mut values = [0u16; 64];
        self.sections
            .iter()
            .map(|section| {
                if let Some(single) = section.biomes().single() {
                    return PalettedContainer::new(single);
                }
                for (value, i) in values.iter_mut().zip(0u32..) {
                    let (x, z, y) = (i & 3, (i >> 2) & 3, i >> 4);
                    *value = section.biome(x << 2, y << 2, z << 2);
                }
                PalettedContainer::from_values(&values)
            })
            .collect()
    }

    /// Puts noise biomes back (one per section, or none).
    pub fn set_noise_biome_sections(&mut self, noise_biomes: Vec<PalettedContainer<Biomes>>) {
        self.noise_biomes = noise_biomes;
    }

    /// Takes the noise biomes out (`dropNoiseBiomes` when they are not needed any more).
    pub fn take_noise_biomes(&mut self) -> Vec<PalettedContainer<Biomes>> {
        std::mem::take(&mut self.noise_biomes)
    }

    /// `ChunkAccess.fillBiomes` with a `CachedChunkBiomeResolver`: the biomes per block of every
    /// section from `zoom`, and [`Self::palette_biomes`] from their palettes
    /// (`collectBiomesInPalette`).
    pub fn fill_block_biomes(&mut self, zoom: &ChunkBiomeZoom) {
        let min_section = self.min_y >> 4;
        let mut palette: Vec<BiomeId> = Vec::new();
        for (section, section_y) in self.sections.iter_mut().zip(min_section..) {
            let biomes = zoom.section(section_y);
            biomes.for_each_in_palette(|biome| {
                if !palette.contains(&biome) {
                    palette.push(biome);
                }
            });
            *Arc::make_mut(section).biomes_mut() = biomes;
        }
        self.palette_biomes = Some(palette.into_boxed_slice());
    }

    /// `getStartForStructure(structure)`.
    pub fn start_for_structure(&self, structure: StructureId) -> Option<&Arc<StructureStart>> {
        self.structure_starts
            .iter()
            .find(|(s, _)| *s == structure)
            .map(|(_, start)| start)
    }

    /// `setStartForStructure(structure, start)`: replaces an earlier start of the structure.
    pub fn set_start_for_structure(&mut self, structure: StructureId, start: Arc<StructureStart>) {
        match self
            .structure_starts
            .iter_mut()
            .find(|(s, _)| *s == structure)
        {
            Some(entry) => entry.1 = start,
            None => self.structure_starts.push((structure, start)),
        }
    }

    /// `getAllStarts()`.
    pub fn structure_starts(&self) -> &ChunkStarts {
        &self.structure_starts
    }

    /// `addReferenceForStructure(structure, reference)`: `reference` is the start chunk's
    /// `ChunkPos.pack`.
    pub fn add_reference(&mut self, structure: StructureId, reference: i64) {
        let index = if let Some(index) = self
            .structure_references
            .iter()
            .position(|(s, _)| *s == structure)
        {
            index
        } else {
            self.structure_references
                .push((structure, LongOpenHashSet::new()));
            self.structure_references.len() - 1
        };
        self.structure_references[index].1.insert(reference);
    }

    /// `setReferencesForStructure(structure, references)` (references read from storage).
    pub fn set_references(&mut self, structure: StructureId, references: LongOpenHashSet) {
        match self
            .structure_references
            .iter_mut()
            .find(|(s, _)| *s == structure)
        {
            Some(entry) => entry.1 = references,
            None => self.structure_references.push((structure, references)),
        }
    }

    /// `getReferencesForStructure(structure)`.
    pub fn references_for_structure(&self, structure: StructureId) -> Option<&LongOpenHashSet> {
        self.structure_references
            .iter()
            .find(|(s, _)| *s == structure)
            .map(|(_, references)| references)
    }

    /// `getAllReferences()`.
    pub fn structure_references(&self) -> &[(StructureId, LongOpenHashSet)] {
        &self.structure_references
    }

    /// The finished chunk; its heightmaps are primed from the blocks.
    pub fn into_chunk(mut self) -> Chunk {
        self.pack_blocks();
        let count = self.sections.len();
        Chunk::from_sections(self.min_y >> 4, self.sections, ChunkLight::new(count))
    }
}

/// The biomes of `section`, moved out unless the section is shared.
fn take_biomes(section: &mut Arc<Section>) -> PalettedContainer<BlockBiomes> {
    match Arc::get_mut(section) {
        Some(own) => std::mem::replace(own.biomes_mut(), PalettedContainer::new(0)),
        None => section.biomes().clone(),
    }
}

/// `Blocks.VOID_AIR.defaultBlockState()`.
pub fn void_air() -> BlockState {
    use std::sync::OnceLock;
    static VOID_AIR: OnceLock<BlockState> = OnceLock::new();
    *VOID_AIR.get_or_init(|| hybrid_data::block::ids::VOID_AIR.default_state())
}

#[cfg(test)]
mod tests {
    use hybrid_base::ChunkPos;

    use super::{ProtoChunk, WgHeightmap};
    use crate::blocks::default_state;
    use crate::test_support::packs;

    /// A chunk past the terrain stage from storage primes `WORLD_SURFACE_WG` at its first use
    /// and keeps it, like Vanilla's `ProtoChunk.getHeight` (#499): a block placed before counts,
    /// one placed after does not.
    #[test]
    fn stored_chunk_primes_world_generation_heightmaps_at_first_use() {
        let _ = packs();
        let stone = default_state("minecraft:stone");
        let mut chunk = ProtoChunk::new(ChunkPos::new(0, 0), -64, 384, 0);
        for y in -64..64 {
            chunk.set_block(0, y, 0, stone);
        }
        chunk.finish_terrain();
        let sections = chunk.take_sections();
        let mut stored = ProtoChunk::from_sections(ChunkPos::new(0, 0), -64, sections, true);
        stored.defer_wg_heightmaps();
        stored.set_block(0, 70, 0, stone);
        assert_eq!(stored.height_at(WgHeightmap::WorldSurface, 0, 0), 70);
        stored.set_block(0, 80, 0, stone);
        assert_eq!(stored.height_at(WgHeightmap::WorldSurface, 0, 0), 70);
    }
}
