//! World blending (`net.minecraft.world.level.levelgen.blending`): new chunks next to chunks of
//! an older version (those with [`slots::ProtoChunk::blending`], Vanilla's `BlendingData`) blend
//! their biomes, terrain height and density into the old terrain, keep carvers out of it, and
//! the border between old and new terrain gets its fluids and leaves updated.
//!
//! The data of an old chunk ([`OldChunk`], `BlendingData.calculateData`) is computed once, the
//! first time a chunk around it needs it, and kept by the generator ([`OldChunkCache`]) like
//! Vanilla keeps it on the loaded chunk. A [`Blender`] is made per chunk only where an old
//! chunk is around; fresh worlds never make one.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_base::jcast::{self, d2f, i2f, index, len};
use hybrid_chunk::BiomeId;
use hybrid_chunk::slots::{self, ChunkStatus, Neighbours, OldGeneration};
use hybrid_data::block::{BlockState, ids};

use crate::blocks::BlockSet;
use crate::density::BlendSampler;
use crate::mth::{length2_f, length3_f};
use crate::noise::{Noise, NormalNoise, Normalization};
use crate::proto::ProtoChunk;
use crate::random::AnyRandom;
use crate::structure::long_set::LongOpenHashSet;

/// `HEIGHT_BLENDING_RANGE_CELLS`.
const HEIGHT_RANGE_CELLS: i32 = 27;
/// `HEIGHT_BLENDING_RANGE_CHUNKS`.
const HEIGHT_RANGE_CHUNKS: i32 = 7;
/// `DENSITY_BLENDING_RANGE_CHUNKS`.
const DENSITY_RANGE_CHUNKS: i32 = 1;
/// `BlendingData.NO_VALUE`.
const NO_VALUE: f32 = f32::MAX;
/// `CELL_COLUMN_COUNT`: 7 columns inside the chunk (on its north and west edges), 9 outside
/// (on the east and south edges, in the next chunks' first cells).
const COLUMNS: usize = 16;
/// `CELL_HORIZONTAL_MAX_INDEX_INSIDE`.
const MAX_INSIDE: i32 = 3;
/// `CELL_HORIZONTAL_MAX_INDEX_OUTSIDE`.
const MAX_OUTSIDE: i32 = 4;
/// `CELL_COLUMN_INSIDE_COUNT`.
const INSIDE_COUNT: i32 = 7;
/// The most old chunks an [`OldChunkCache`] keeps before it starts again.
const CACHE_CAPACITY: usize = 4096;

/// `Direction8` in declaration order, as `(dx, dz)`.
const DIRECTION8: [(i32, i32); 8] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];
const NORTH: usize = 0;
const NORTH_EAST: usize = 1;
const EAST: usize = 2;
const SOUTH_EAST: usize = 3;
const SOUTH: usize = 4;
const WEST: usize = 6;
const NORTH_WEST: usize = 7;

/// `Blender.SHIFT_NOISE`: `NoiseData.DEFAULT_SHIFT` made from `XoroshiroRandomSource(42)`.
fn shift_noise() -> &'static Noise {
    static SHIFT: OnceLock<Noise> = OnceLock::new();
    SHIFT.get_or_init(|| {
        // `NormalNoise.createParity(-3, 1, 1, 1, 0)` (`worldgen/noise/offset`).
        let parameters = NormalNoise::new(
            0.938_173_258_775_100_5,
            -3,
            4,
            Normalization::Enabled,
            vec![1.0, 1.0, 1.0, 0.0],
        );
        parameters.create(&mut AnyRandom::new(false, 42))
    })
}

/// The blocks blending reads.
#[derive(Clone, Debug, Default)]
pub struct BlendBlocks {
    /// `BlockTags.LEAVES`.
    leaves: BlockSet,
    /// Leaves, logs and mushroom blocks: never ground (`BlendingData.isGround`).
    not_ground: BlockSet,
    /// `BlendingData.SURFACE_BLOCKS`.
    surface: BlockSet,
}

impl BlendBlocks {
    /// The sets of the loaded tags.
    pub fn new(packs: &hybrid_datapack::LoadedPacks) -> Self {
        let leaves = BlockSet::from_tag(packs, hybrid_data::tags::block::LEAVES.name());
        let mut not_ground = BlockSet::from_tag(packs, hybrid_data::tags::block::LOGS.name());
        not_ground.extend(&leaves);
        not_ground.insert(ids::BROWN_MUSHROOM_BLOCK);
        not_ground.insert(ids::RED_MUSHROOM_BLOCK);
        let mut surface = BlockSet::default();
        for block in [
            ids::PODZOL,
            ids::GRAVEL,
            ids::GRASS_BLOCK,
            ids::STONE,
            ids::COARSE_DIRT,
            ids::SAND,
            ids::RED_SAND,
            ids::MYCELIUM,
            ids::SNOW_BLOCK,
            ids::TERRACOTTA,
            ids::DIRT,
        ] {
            surface.insert(block);
        }
        Self {
            leaves,
            not_ground,
            surface,
        }
    }

    /// `BlendingData.isGround`.
    fn is_ground(&self, state: BlockState) -> bool {
        !state.is_air() && !self.not_ground.contains(state) && !state.collision_shape().is_empty()
    }
}

/// The blending data of an old chunk after `calculateData`: the surface height, density and
/// biomes of the edge columns that border new chunks.
#[derive(Debug)]
pub struct OldChunk {
    /// The lowest block of the old generation.
    min_y: i32,
    /// Its sections.
    sections: i32,
    heights: [f32; COLUMNS],
    densities: [Option<Box<[f32]>>; COLUMNS],
    biomes: [Option<Box<[BiomeId]>>; COLUMNS],
}

impl OldChunk {
    /// `calculateData(chunk, newSides)` for a chunk with `old` blending data; `new_sides` per
    /// `Direction8`: whether that neighbour is not of the old generation.
    fn calculate(
        chunk: &slots::ProtoChunk,
        old: &OldGeneration,
        new_sides: [bool; 8],
        blocks: &BlendBlocks,
    ) -> Self {
        let mut data = Self {
            min_y: old.min_section * 16,
            sections: old.max_section - old.min_section,
            heights: old.heights.unwrap_or([NO_VALUE; COLUMNS]),
            densities: Default::default(),
            biomes: Default::default(),
        };
        let mut add = |index: i32, x: i32, z: i32| data.add_column(index, chunk, x, z, blocks);
        if new_sides[NORTH] || new_sides[WEST] || new_sides[NORTH_WEST] {
            add(inside_index(0, 0), 0, 0);
        }
        if new_sides[NORTH] {
            for i in 1..4 {
                add(inside_index(i, 0), 4 * i, 0);
            }
        }
        if new_sides[WEST] {
            for i in 1..4 {
                add(inside_index(0, i), 0, 4 * i);
            }
        }
        if new_sides[EAST] {
            for i in 1..4 {
                add(outside_index(MAX_OUTSIDE, i), 15, 4 * i);
            }
        }
        if new_sides[SOUTH] {
            for i in 0..4 {
                add(outside_index(i, MAX_OUTSIDE), 4 * i, 15);
            }
        }
        if new_sides[EAST] && new_sides[NORTH_EAST] {
            add(outside_index(MAX_OUTSIDE, 0), 15, 0);
        }
        if new_sides[EAST] && new_sides[SOUTH] && new_sides[SOUTH_EAST] {
            add(outside_index(MAX_OUTSIDE, MAX_OUTSIDE), 15, 15);
        }
        data
    }

    /// The highest block of the old generation.
    fn max_y(&self) -> i32 {
        self.min_y + self.sections * 16 - 1
    }

    /// `addValuesForColumn`.
    fn add_column(
        &mut self,
        index: i32,
        chunk: &slots::ProtoChunk,
        x: i32,
        z: i32,
        blocks: &BlendBlocks,
    ) {
        let index = jcast::index(index);
        if self.heights[index] == NO_VALUE {
            self.heights[index] = i2f(self.height_at(chunk, x, z, blocks));
        }
        let height = crate::mth::floor_f(self.heights[index]);
        self.densities[index] = Some(self.density_column(chunk, x, z, height, blocks));
        self.biomes[index] = Some(self.biome_column(chunk, x, z));
    }

    /// `getHeightAtXZ`: the highest surface block at or below the top of the old generation
    /// (the world generation surface of a stored chunk lies above it only by air).
    fn height_at(&self, chunk: &slots::ProtoChunk, x: i32, z: i32, blocks: &BlendBlocks) -> i32 {
        let mut y = self.max_y();
        while y > self.min_y {
            if blocks.surface.contains(block(chunk, x, y, z)) {
                return y;
            }
            y -= 1;
        }
        self.min_y
    }

    /// `getDensityColumn`.
    fn density_column(
        &self,
        chunk: &slots::ProtoChunk,
        x: i32,
        z: i32,
        height: i32,
        blocks: &BlendBlocks,
    ) -> Box<[f32]> {
        let mut densities = vec![-1.0_f32; index(self.cell_count())];
        let mut y = self.max_y() + 1;
        // `read1`: moves down one block and reads it.
        let mut read1 = || {
            y -= 1;
            if blocks.is_ground(block(chunk, x, y, z)) {
                1.0_f32
            } else {
                -1.0
            }
        };
        // `read7`.
        let read7 = |read1: &mut dyn FnMut() -> f32| {
            let mut sum = 0.0_f32;
            for _ in 0..7 {
                sum += read1();
            }
            sum
        };
        let mut last7 = read7(&mut read1);
        for cell in (0..densities.len().saturating_sub(1)).rev() {
            let one = read1();
            let current7 = read7(&mut read1);
            densities[cell] = (last7 + one + current7) / 15.0;
            last7 = current7;
        }
        let highest = self.cell_y_index(height.div_euclid(8));
        if highest >= 0 && index(highest) < densities.len() - 1 {
            let in_cell = (i2f(height) + 0.5) % 8.0 / 8.0;
            let amplitude = (1.0 - in_cell) / in_cell;
            let max = amplitude.max(1.0) * 0.25;
            densities[index(highest) + 1] = -amplitude / max;
            densities[index(highest)] = 1.0 / max;
        }
        densities.into_boxed_slice()
    }

    /// `getBiomeColumn`: the noise biomes of the chunk if it has them, else the biomes of the
    /// blocks two in from each quart's corner.
    fn biome_column(&self, chunk: &slots::ProtoChunk, x: i32, z: i32) -> Box<[BiomeId]> {
        let min_quart = self.min_y >> 2;
        let noise = chunk.noise_biomes.as_deref();
        let sections = chunk.chunk.biome_sections();
        let min_section = chunk.chunk.min_section();
        let last = len(sections.len()) - 1;
        (0..self.sections * 4)
            .map(|i| {
                let quart_y = min_quart + i;
                if let Some(noise) = noise {
                    // `NoiseBiomeChunk.getNoiseBiome`: Y clamped to the chunk.
                    let rel = (quart_y - min_section * 4).clamp(0, (last + 1) * 4 - 1);
                    noise.get(index(rel >> 2)).map_or(0, |n| {
                        n.get_at(
                            (x >> 2).cast_unsigned(),
                            (rel & 3).cast_unsigned(),
                            (z >> 2).cast_unsigned(),
                        )
                    })
                } else {
                    let min = min_section * 16;
                    let y = ((quart_y << 2) + 2).clamp(min, min + (last + 1) * 16 - 1);
                    let section = index((y >> 4) - min_section);
                    sections.get(section).map_or(0, |s| {
                        s.biome(
                            ((x + 2) & 15).cast_unsigned(),
                            (y & 15).cast_unsigned(),
                            ((z + 2) & 15).cast_unsigned(),
                        )
                    })
                }
            })
            .collect()
    }

    /// `cellCountPerColumn`.
    fn cell_count(&self) -> i32 {
        self.sections * 2
    }

    /// `getMinY` (in cells).
    fn min_cell_y(&self) -> i32 {
        self.min_y / 16 * 2
    }

    /// `getColumnMinY`.
    fn column_min_y(&self) -> i32 {
        self.min_cell_y() + 1
    }

    /// `getCellYIndex`.
    fn cell_y_index(&self, cell_y: i32) -> i32 {
        cell_y - self.column_min_y()
    }

    /// `getHeight(cellX, cellY, cellZ)` with cells relative to the chunk.
    fn height(&self, cell_x: i32, cell_z: i32) -> f32 {
        if cell_x == MAX_OUTSIDE || cell_z == MAX_OUTSIDE {
            self.heights[index(outside_index(cell_x, cell_z))]
        } else if cell_x != 0 && cell_z != 0 {
            NO_VALUE
        } else {
            self.heights[index(inside_index(cell_x, cell_z))]
        }
    }

    /// `getDensity(cellX, cellY, cellZ)` with cells relative to the chunk.
    fn density(&self, cell_x: i32, cell_y: i32, cell_z: i32) -> f32 {
        if cell_y == self.min_cell_y() {
            0.1
        } else if cell_x == MAX_OUTSIDE || cell_z == MAX_OUTSIDE {
            self.column_density(outside_index(cell_x, cell_z), cell_y)
        } else if cell_x != 0 && cell_z != 0 {
            NO_VALUE
        } else {
            self.column_density(inside_index(cell_x, cell_z), cell_y)
        }
    }

    /// `getDensity(densityColumn, cellY)`.
    fn column_density(&self, index: i32, cell_y: i32) -> f32 {
        let Some(column) = self
            .densities
            .get(jcast::index(index))
            .and_then(Option::as_ref)
        else {
            return NO_VALUE;
        };
        usize::try_from(self.cell_y_index(cell_y))
            .ok()
            .and_then(|i| column.get(i))
            .map_or(NO_VALUE, |&d| d * 0.1)
    }
}

/// `getInsideIndex`.
const fn inside_index(x: i32, z: i32) -> i32 {
    MAX_INSIDE - x + z
}

/// `getOutsideIndex`.
const fn outside_index(x: i32, z: i32) -> i32 {
    INSIDE_COUNT + x + MAX_OUTSIDE - z
}

/// `zeroIfNegative`.
const fn zero_if_negative(value: i32) -> i32 {
    value & !(value >> 31)
}

/// `getX(index)`.
const fn column_x(index: i32) -> i32 {
    if index < INSIDE_COUNT {
        zero_if_negative(MAX_INSIDE - index)
    } else {
        MAX_OUTSIDE - zero_if_negative(MAX_OUTSIDE - (index - INSIDE_COUNT))
    }
}

/// `getZ(index)`.
const fn column_z(index: i32) -> i32 {
    if index < INSIDE_COUNT {
        zero_if_negative(index - MAX_INSIDE)
    } else {
        MAX_OUTSIDE - zero_if_negative(index - INSIDE_COUNT - MAX_OUTSIDE)
    }
}

/// The block of a stored chunk at local `x`, `z` (air outside its height, as `getBlockState`
/// answers there).
fn block(chunk: &slots::ProtoChunk, x: i32, y: i32, z: i32) -> BlockState {
    chunk
        .chunk
        .block(x.cast_unsigned(), y, z.cast_unsigned())
        .map_or(BlockState::AIR, BlockState)
}

/// The data of the old chunks the generator computed, by position (Vanilla keeps it on the
/// loaded chunk).
#[derive(Debug, Default)]
pub struct OldChunkCache {
    chunks: Mutex<FxHashMap<ChunkPos, Arc<OldChunk>>>,
}

impl OldChunkCache {
    /// Forgets everything (computed again when needed).
    pub fn clear(&self) {
        *self.lock() = FxHashMap::default();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, FxHashMap<ChunkPos, Arc<OldChunk>>> {
        self.chunks.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `getOrUpdateBlendingData(region, x, z)`: the data of the old chunk at `pos`, `None` for a
    /// chunk that is not old or has no noise biomes yet.
    fn get(
        &self,
        area: &Area<'_, '_>,
        pos: ChunkPos,
        blocks: &BlendBlocks,
    ) -> Option<Arc<OldChunk>> {
        let chunk = area.get(pos)?;
        let old = chunk.blending.as_deref()?;
        if chunk.status < ChunkStatus::Biomes {
            return None;
        }
        if let Some(data) = self.lock().get(&pos) {
            return Some(Arc::clone(data));
        }
        let new_sides = DIRECTION8.map(|(dx, dz)| !area.is_old(pos.x + dx, pos.z + dz));
        let data = Arc::new(OldChunk::calculate(chunk, old, new_sides, blocks));
        let mut chunks = self.lock();
        if chunks.len() >= CACHE_CAPACITY {
            chunks.clear();
        }
        Some(Arc::clone(chunks.entry(pos).or_insert(data)))
    }
}

/// The chunks around a chunk being generated (Vanilla's `WorldGenRegion`).
#[allow(
    missing_debug_implementations,
    reason = "a view of the scheduler's snapshots, never printed"
)]
pub struct Area<'a, 'n> {
    /// The chunk being generated.
    pub center: &'a slots::ProtoChunk,
    /// The chunks around it.
    pub neighbours: &'a Neighbours<'n>,
}

impl<'a> Area<'a, '_> {
    fn get(&self, pos: ChunkPos) -> Option<&'a slots::ProtoChunk> {
        if pos == self.center.pos {
            Some(self.center)
        } else {
            self.neighbours.get(pos)
        }
    }

    /// `isOldNoiseGeneration()` of the chunk at `x`, `z`.
    fn is_old(&self, x: i32, z: i32) -> bool {
        self.get(ChunkPos::new(x, z))
            .is_some_and(|c| c.blending.is_some())
    }

    /// Whether any chunk of the area is old: else nothing blends (`isOldChunkAround`).
    fn any_old(&self) -> bool {
        self.center.blending.is_some() || self.neighbours.iter().any(|c| c.blending.is_some())
    }
}

/// An old chunk the blender reads, with its first cell.
#[derive(Debug)]
struct Entry {
    cell_x: i32,
    cell_z: i32,
    data: Arc<OldChunk>,
}

/// `Blender` of a chunk with old chunks around.
#[derive(Debug)]
pub struct Blender {
    /// `heightAndBiomeBlendingData` in the map's iteration order.
    height_and_biome: Vec<Entry>,
    /// The same by position.
    by_pos: FxHashMap<ChunkPos, Arc<OldChunk>>,
    /// `densityBlendingData` in the map's iteration order.
    density: Vec<Entry>,
    /// `carvingFilter`.
    carving: Option<CarvingFilter>,
    /// `blendOffsetAndFactor` of the cells of the chunk (`OutputBuffer`): first cell, size.
    grid: (i32, i32, i32),
    alphas: Vec<f32>,
    offsets: Vec<f32>,
}

impl Blender {
    /// `Blender.of(region)` for `area`'s center; `None` for Vanilla's empty blender.
    pub fn of(area: &Area<'_, '_>, cache: &OldChunkCache, blocks: &BlendBlocks) -> Option<Self> {
        if !area.any_old() {
            return None;
        }
        let center = area.center.pos;
        let max_dist_sq = (HEIGHT_RANGE_CHUNKS + 1) * (HEIGHT_RANGE_CHUNKS + 1);
        let mut height_keys = LongOpenHashSet::new();
        let mut density_keys = LongOpenHashSet::new();
        let mut by_pos = FxHashMap::default();
        for dx in -HEIGHT_RANGE_CHUNKS..=HEIGHT_RANGE_CHUNKS {
            for dz in -HEIGHT_RANGE_CHUNKS..=HEIGHT_RANGE_CHUNKS {
                if dx * dx + dz * dz > max_dist_sq {
                    continue;
                }
                let pos = ChunkPos::new(center.x + dx, center.z + dz);
                let Some(data) = cache.get(area, pos, blocks) else {
                    continue;
                };
                height_keys.insert(pos.as_long());
                if dx.abs() <= DENSITY_RANGE_CHUNKS && dz.abs() <= DENSITY_RANGE_CHUNKS {
                    density_keys.insert(pos.as_long());
                }
                by_pos.insert(pos, data);
            }
        }
        let carving = CarvingFilter::around(area);
        if by_pos.is_empty() && carving.is_none() {
            return None;
        }
        let entries = |keys: &LongOpenHashSet| -> Vec<Entry> {
            keys.iter()
                .filter_map(|key| {
                    let pos = ChunkPos::from_long(key);
                    by_pos.get(&pos).map(|data| Entry {
                        cell_x: pos.x << 2,
                        cell_z: pos.z << 2,
                        data: Arc::clone(data),
                    })
                })
                .collect()
        };
        let height_and_biome = entries(&height_keys);
        let density = entries(&density_keys);
        let mut blender = Self {
            height_and_biome,
            by_pos,
            density,
            carving,
            grid: (center.x << 2, center.z << 2, 5),
            alphas: Vec::new(),
            offsets: Vec::new(),
        };
        // `blendOffsetAndFactor(volume)` over the chunk's cells and one more on each high side.
        let (min_x, min_z, count) = blender.grid;
        for cell_z in 0..count {
            for cell_x in 0..count {
                let (alpha, offset) = blender.offset_and_factor(min_x + cell_x, min_z + cell_z);
                blender.alphas.push(alpha);
                blender.offsets.push(offset);
            }
        }
        Some(blender)
    }

    fn grid_index(&self, x: i32, z: i32) -> Option<usize> {
        let (min_x, min_z, count) = self.grid;
        let (rx, rz) = ((x >> 2) - min_x, (z >> 2) - min_z);
        ((0..count).contains(&rx) && (0..count).contains(&rz)).then(|| index(rx + rz * count))
    }

    /// `blendOffsetAndFactor(blockX, blockZ)` of the cell: `(alpha, offset)`.
    fn offset_and_factor(&self, cell_x: i32, cell_z: i32) -> (f32, f32) {
        let fixed = self.value_at(cell_x, 0, cell_z, |d, x, _, z| d.height(x, z));
        if fixed != NO_VALUE {
            return (0.0, d2f(height_to_offset(f64::from(fixed))));
        }
        let (mut total, mut weighted, mut closest) = (0.0_f64, 0.0_f64, f64::INFINITY);
        for entry in &self.height_and_biome {
            for (i, &height) in entry.data.heights.iter().enumerate() {
                if height == NO_VALUE {
                    continue;
                }
                let (tx, tz) = (
                    entry.cell_x + column_x(len(i)),
                    entry.cell_z + column_z(len(i)),
                );
                let distance = f64::from(length2_f(i2f(cell_x - tx), i2f(cell_z - tz)));
                if distance > f64::from(HEIGHT_RANGE_CELLS) {
                    continue;
                }
                if distance < closest {
                    closest = distance;
                }
                let weight = 1.0 / (distance * distance * distance * distance);
                weighted += f64::from(height) * weight;
                total += weight;
            }
        }
        if closest == f64::INFINITY {
            return (1.0, 0.0);
        }
        let average = weighted / total;
        let alpha = (closest / f64::from(HEIGHT_RANGE_CELLS + 1)).clamp(0.0, 1.0);
        let alpha = 3.0 * alpha * alpha - 2.0 * alpha * alpha * alpha;
        (d2f(alpha), d2f(height_to_offset(average)))
    }

    /// `blendDensity(blockX, blockY, blockZ, noiseValue)`.
    fn density_at(&self, x: i32, y: i32, z: i32, noise: f32) -> f32 {
        let (cell_x, cell_y, cell_z) = (x >> 2, y / 8, z >> 2);
        let fixed = self.value_at(cell_x, cell_y, cell_z, OldChunk::density);
        if fixed != NO_VALUE {
            return fixed;
        }
        let (mut total, mut weighted, mut closest) = (0.0_f64, 0.0_f64, f64::INFINITY);
        for entry in &self.density {
            let data = &entry.data;
            let min_cell_y = data.column_min_y();
            let from = (cell_y - 1 - min_cell_y).max(0);
            let to = data.cell_count().min(cell_y + 1 - min_cell_y);
            for (i, column) in data.densities.iter().enumerate() {
                let Some(column) = column else {
                    continue;
                };
                let (tx, tz) = (
                    entry.cell_x + column_x(len(i)),
                    entry.cell_z + column_z(len(i)),
                );
                for y_index in from..to {
                    let density = column[index(y_index)] * 0.1;
                    let ty = y_index + min_cell_y;
                    let distance = f64::from(length3_f(
                        i2f(cell_x - tx),
                        i2f((cell_y - ty) * 2),
                        i2f(cell_z - tz),
                    ));
                    if distance > 2.0 {
                        continue;
                    }
                    if distance < closest {
                        closest = distance;
                    }
                    let weight = 1.0 / (distance * distance * distance * distance);
                    weighted += f64::from(density) * weight;
                    total += weight;
                }
            }
        }
        if closest == f64::INFINITY {
            return noise;
        }
        let average = weighted / total;
        let alpha = (closest / 3.0).clamp(0.0, 1.0);
        // `Mth.lerp(alpha, average, noise)`.
        d2f(average + alpha * (f64::from(noise) - average))
    }

    /// `getBlendingDataValue(cellX, cellY, cellZ, getter)`: the value of the old chunk the cell
    /// lies in, or for a cell on a chunk's low edge of the old chunks west, north-west or
    /// north of it.
    fn value_at(
        &self,
        cell_x: i32,
        cell_y: i32,
        cell_z: i32,
        get: impl Fn(&OldChunk, i32, i32, i32) -> f32,
    ) -> f32 {
        let (chunk_x, chunk_z) = (cell_x >> 2, cell_z >> 2);
        let (min_x, min_z) = (cell_x.trailing_zeros() >= 2, cell_z.trailing_zeros() >= 2);
        let value_in = |chunk_x: i32, chunk_z: i32| {
            self.by_pos
                .get(&ChunkPos::new(chunk_x, chunk_z))
                .map_or(NO_VALUE, |data| {
                    get(
                        data,
                        cell_x - (chunk_x << 2),
                        cell_y,
                        cell_z - (chunk_z << 2),
                    )
                })
        };
        let mut value = value_in(chunk_x, chunk_z);
        if value == NO_VALUE {
            if min_x && min_z {
                value = value_in(chunk_x - 1, chunk_z - 1);
            }
            if value == NO_VALUE {
                if min_x {
                    value = value_in(chunk_x - 1, chunk_z);
                }
                if value == NO_VALUE && min_z {
                    value = value_in(chunk_x, chunk_z - 1);
                }
            }
        }
        value
    }

    /// `getBiomeResolver(resolver)`'s blended biome at a quart, `None` where the resolver's
    /// biome stays (`blendBiome`).
    pub fn blend_biome(&self, quart_x: i32, quart_y: i32, quart_z: i32) -> Option<BiomeId> {
        let mut closest = f32::INFINITY;
        let mut biome = None;
        for entry in &self.height_and_biome {
            let data = &entry.data;
            let min_quart = data.min_y >> 2;
            if quart_y < min_quart || quart_y > data.max_y() >> 2 {
                continue;
            }
            let index = index(quart_y - min_quart);
            for (i, column) in data.biomes.iter().enumerate() {
                let Some(column) = column else {
                    continue;
                };
                let (tx, tz) = (
                    entry.cell_x + column_x(len(i)),
                    entry.cell_z + column_z(len(i)),
                );
                let distance = length2_f(i2f(quart_x - tx), i2f(quart_z - tz));
                if distance > i2f(HEIGHT_RANGE_CELLS) {
                    continue;
                }
                if distance < closest {
                    biome = column.get(index).copied();
                    closest = distance;
                }
            }
        }
        if closest == f32::INFINITY {
            return None;
        }
        let shift = shift_noise().get(f64::from(quart_x), 0.0, f64::from(quart_z)) * 12.0;
        let alpha = ((closest + shift) / i2f(HEIGHT_RANGE_CELLS + 1)).clamp(0.0, 1.0);
        if alpha > 0.5 { None } else { biome }
    }

    /// `getCarvingFilter()`.
    pub fn carving_filter(&self) -> Option<&CarvingFilter> {
        self.carving.as_ref()
    }
}

impl BlendSampler for Blender {
    fn alpha(&self, x: i32, z: i32) -> f32 {
        match self.grid_index(x, z) {
            Some(i) => self.alphas[i],
            None => self.offset_and_factor(x >> 2, z >> 2).0,
        }
    }

    fn offset(&self, x: i32, z: i32) -> f32 {
        match self.grid_index(x, z) {
            Some(i) => self.offsets[i],
            None => self.offset_and_factor(x >> 2, z >> 2).1,
        }
    }

    fn blend_density(&self, x: i32, y: i32, z: i32, noise: f32) -> f32 {
        self.density_at(x, y, z, noise)
    }
}

/// `heightToOffset(height)`.
fn height_to_offset(height: f64) -> f64 {
    let target_y = height + 0.5;
    let m = (target_y % 8.0 + 8.0) % 8.0;
    1.0 * (32.0 * (target_y - 128.0) - 3.0 * (target_y - 120.0) * m + 3.0 * m * m)
        / (128.0 * (32.0 - 3.0 * m))
}

/// `createAroundOldChunksCarvingMaskFilter`: carvers do not cut within 4 blocks (shifted by
/// noise) of the old generation of the chunk and its eight neighbours.
#[derive(Debug)]
pub struct CarvingFilter {
    /// Per old chunk: x and z offset of its center from the chunk's, its half height and
    /// center Y.
    cubes: Vec<(f64, f64, f64, f64)>,
}

impl CarvingFilter {
    fn around(area: &Area<'_, '_>) -> Option<Self> {
        let center = area.center.pos;
        let mut cubes = Vec::new();
        let mut add = |old: &OldGeneration, dx: i32, dz: i32| {
            let radius = f64::from((old.max_section - old.min_section) * 16) / 2.0;
            let center_y = f64::from(old.min_section * 16) + radius;
            cubes.push((f64::from(dx * 16), f64::from(dz * 16), radius, center_y));
        };
        if let Some(old) = area.center.blending.as_deref() {
            add(old, 0, 0);
        }
        for (dx, dz) in DIRECTION8 {
            if let Some(old) = area
                .get(ChunkPos::new(center.x + dx, center.z + dz))
                .and_then(|c| c.blending.as_deref())
            {
                add(old, dx, dz);
            }
        }
        (!cubes.is_empty()).then_some(Self { cubes })
    }

    /// `Filter.test(x, y, z)`: whether the carvers may cut the block (`x`, `z` relative to
    /// the chunk).
    pub fn test(&self, x: i32, y: i32, z: i32) -> bool {
        let noise = shift_noise();
        let (fx, fy, fz) = (f64::from(x), f64::from(y), f64::from(z));
        let sx = fx + 0.5 + f64::from(noise.get(fx, fy, fz) * 4.0);
        let sy = fy + 0.5 + f64::from(noise.get(fy, fz, fx) * 4.0);
        let sz = fz + 0.5 + f64::from(noise.get(fz, fx, fy) * 4.0);
        let mut closest = f64::INFINITY;
        for &(off_x, off_z, radius_y, center_y) in &self.cubes {
            let distance = distance_to_cube(
                sx - 8.0 - off_x,
                sy - center_y,
                sz - 8.0 - off_z,
                (8.0, radius_y, 8.0),
            );
            if distance < closest {
                closest = distance;
            }
        }
        closest < 4.0
    }
}

/// `distanceToCube`.
fn distance_to_cube(x: f64, y: f64, z: f64, (rx, ry, rz): (f64, f64, f64)) -> f64 {
    let dx = (x.abs() - rx).max(0.0);
    let dy = (y.abs() - ry).max(0.0);
    let dz = (z.abs() - rz).max(0.0);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// `Blender.generateBorderTicks(region, chunk)` at the end of the features step of a chunk
/// with blending data: the leaves and fluids on the old generation's top and bottom (an old
/// chunk) and along the sides to chunks of the other generation are post-processed.
pub fn generate_border_ticks(area: &Area<'_, '_>, chunk: &mut ProtoChunk, blocks: &BlendBlocks) {
    let Some(old) = area.center.blending.as_deref() else {
        return;
    };
    let pos = chunk.pos();
    let (x0, z0) = (pos.x << 4, pos.z << 4);
    let old_min_y = old.min_section * 16;
    let old_max_y = old.max_section * 16 - 1;
    let tick = |chunk: &mut ProtoChunk, x: i32, y: i32, z: i32| {
        let state = chunk.block(x, y, z);
        if blocks.leaves.contains(state) {
            chunk.mark_post_processing(x, y, z);
        }
        if !state.fluid_state().is_empty() {
            chunk.mark_post_processing(x, y, z);
        }
    };
    // The chunk is old itself (`isOldNoiseGeneration`).
    for x in 0..16 {
        for z in 0..16 {
            for y in [old_min_y - 1, old_min_y, old_max_y, old_max_y + 1] {
                tick(chunk, x0 + x, y, z0 + z);
            }
        }
    }
    // `Direction.Plane.HORIZONTAL`: north, east, south, west.
    for (dx, dz) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
        if area.is_old(pos.x + dx, pos.z + dz) {
            continue;
        }
        let (min_x, max_x) = (if dx == 1 { 15 } else { 0 }, if dx == -1 { 0 } else { 15 });
        let (min_z, max_z) = (if dz == 1 { 15 } else { 0 }, if dz == -1 { 0 } else { 15 });
        for x in min_x..=max_x {
            for z in min_z..=max_z {
                let top = chunk.heightmap(
                    hybrid_chunk::HeightmapKind::MotionBlocking,
                    index(x),
                    index(z),
                );
                for y in old_min_y..=old_max_y.min(top) {
                    tick(chunk, x0 + x, y, z0 + z);
                }
            }
        }
    }
}
