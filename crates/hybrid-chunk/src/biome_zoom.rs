//! The biome zoom of Vanilla 26.4: a chunk's biomes per block from the noise biomes (one per
//! 4×4×4 quart) of the chunk and the quarts one beyond its edges.
//!
//! Vanilla: `CachedChunkBiomeResolver` (the `biomes` generation step, retrogen of older chunks),
//! `BiomeManager.obfuscateSeed`, `getFiddle`, `LinearCongruentialGenerator`.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "indices within the 6×6 quart area of a chunk and offsets within a section: small, non-negative values"
)]

use std::cell::Cell;

use hybrid_base::ChunkPos;

use crate::container::{Biomes, BlockBiomes, PalettedContainer, Strategy};
use crate::facts::BiomeId;
use crate::slots::ProtoChunk;

/// Quarts on each side beyond the chunk.
const MARGIN: i32 = 1;
/// Quarts across the area in X and Z.
const SIZE: i32 = 4 + 2 * MARGIN;

/// The noise biomes of a chunk's area (6 × (4 per section + 2) × 6 quarts) with the zoom's
/// jitter per quart (`CachedChunkBiomeResolver`).
///
/// The jitter is a pure function of the seed and the quart; it is computed when a cell that
/// is not uniform first needs it (NaN until then), as most cells are uniform.
#[derive(Debug, Default)]
pub struct ChunkBiomeZoom {
    noise: Vec<BiomeId>,
    fiddle: Vec<Cell<[f64; 3]>>,
    y_size: i32,
    min_quart: [i32; 3],
    seed: i64,
}

impl ChunkBiomeZoom {
    /// Reads the noise biomes of the area of chunk `(chunk_x, chunk_z)` with `sections` sections
    /// from `min_section` through `noise(quart_x, quart_y, quart_z)`, in Vanilla's order (X,
    /// then Z, then Y), and prepares the jitter of the zoom seed `biome_zoom_seed`.
    pub fn new(
        chunk: (i32, i32),
        min_section: i32,
        sections: usize,
        biome_zoom_seed: i64,
        noise: impl FnMut(i32, i32, i32) -> BiomeId,
    ) -> Self {
        let mut zoom = Self::default();
        zoom.refill(chunk, min_section, sections, biome_zoom_seed, noise);
        zoom
    }

    /// [`Self::new`] into this zoom, keeping its buffers: a generator thread reuses one zoom
    /// for every chunk instead of allocating fresh memory per chunk.
    pub fn refill(
        &mut self,
        chunk: (i32, i32),
        min_section: i32,
        sections: usize,
        biome_zoom_seed: i64,
        mut noise: impl FnMut(i32, i32, i32) -> BiomeId,
    ) {
        self.refill_columns(
            chunk,
            min_section,
            sections,
            biome_zoom_seed,
            |(qx, qz), min_qy, column| {
                for (qy, biome) in (min_qy..).zip(column) {
                    *biome = noise(qx, qy, qz);
                }
            },
        );
    }

    /// [`Self::refill`] a quart column at a time: `column((quart_x, quart_z), min_quart_y,
    /// out)` writes the noise biomes of the quarts from `min_quart_y` up into `out` (the noise
    /// biomes are a pure function of the quart, so the order of the reads does not matter).
    pub fn refill_columns(
        &mut self,
        (chunk_x, chunk_z): (i32, i32),
        min_section: i32,
        sections: usize,
        biome_zoom_seed: i64,
        mut column: impl FnMut((i32, i32), i32, &mut [BiomeId]),
    ) {
        let min_quart = [
            chunk_x * 4 - MARGIN,
            min_section * 4 - MARGIN,
            chunk_z * 4 - MARGIN,
        ];
        let y_size = sections as i32 * 4 + 2 * MARGIN;
        let count = (SIZE * y_size * SIZE) as usize;
        self.y_size = y_size;
        self.min_quart = min_quart;
        self.seed = biome_zoom_seed;
        // Every entry is written below.
        self.noise.resize(count, 0);
        self.fiddle.clear();
        self.fiddle.resize(count, Cell::new([f64::NAN; 3]));
        for x in 0..SIZE {
            for z in 0..SIZE {
                let from = self.index(x, 0, z);
                column(
                    (min_quart[0] + x, min_quart[2] + z),
                    min_quart[1],
                    &mut self.noise[from..from + y_size as usize],
                );
            }
        }
    }

    /// The jitter of the quart at area indices `(x, y, z)`.
    #[inline]
    fn fiddle_at(&self, x: i32, y: i32, z: i32) -> [f64; 3] {
        let cell = &self.fiddle[self.index(x, y, z)];
        let cached = cell.get();
        if !cached[0].is_nan() {
            return cached;
        }
        let seed = self.seed;
        let (qx, qy, qz) = (
            self.min_quart[0] + x,
            self.min_quart[1] + y,
            self.min_quart[2] + z,
        );
        let mut rval = prepare_fiddle_seed(seed, qx, qy, qz);
        let fx = fiddle(rval);
        rval = lcg_next(rval, seed);
        let fy = fiddle(rval);
        rval = lcg_next(rval, seed);
        let value = [fx, fy, fiddle(rval)];
        cell.set(value);
        value
    }

    #[inline]
    fn index(&self, x: i32, y: i32, z: i32) -> usize {
        ((x * SIZE + z) * self.y_size + y) as usize
    }

    #[inline]
    fn noise_at(&self, x: i32, y: i32, z: i32) -> BiomeId {
        self.noise[self.index(x, y, z)]
    }

    /// `fillSection`: the biomes of section `section_y` per block. The palette holds the noise
    /// biome of the section's first quart column and every biome its blocks get, with as many
    /// bits as the biomes of the 6×6×6 quarts around the section need.
    pub fn section(&self, section_y: i32) -> PalettedContainer<BlockBiomes> {
        let min_quart_y = section_y * 4 - self.min_quart[1];
        let mut possible: Vec<BiomeId> = Vec::with_capacity(4);
        let mut last = None;
        for x in 0..SIZE {
            for z in 0..SIZE {
                // The six quarts of the column, consecutive in the area.
                let from = self.index(x, min_quart_y - 1, z);
                for &biome in &self.noise[from..from + 6] {
                    if last != Some(biome) {
                        last = Some(biome);
                        if !possible.contains(&biome) {
                            possible.push(biome);
                        }
                    }
                }
            }
        }
        let first = self.noise_at(1, min_quart_y, 1);
        let bits = ceil_log2(possible.len());
        if possible.len() > 1
            && let Some(stored) = BlockBiomes::indirect_bits(bits)
        {
            // The palette indices straight away; the palette fills in the order the writes
            // below would fill it.
            let mut palette = vec![first];
            let mut indices = [0u8; BlockBiomes::ENTRIES];
            if self.upscaled_indices(&mut palette, 1 << stored, &mut indices, min_quart_y - 1) {
                return PalettedContainer::indirect_from_indices(stored, palette, &indices);
            }
        }
        let mut biomes = PalettedContainer::with_bits(first, bits);
        if possible.len() > 1 {
            self.fill_upscaled(&mut biomes, section_y, min_quart_y - 1);
        }
        biomes
    }

    /// [`fill_upscaled`](Self::fill_upscaled) as palette indices into `indices`, with the
    /// palette growing as the writes there grow it. False (the indices half done) when the
    /// palette would need more than `capacity` entries: the container then grows on a write.
    fn upscaled_indices(
        &self,
        palette: &mut Vec<BiomeId>,
        capacity: usize,
        indices: &mut [u8; BlockBiomes::ENTRIES],
        below: i32,
    ) -> bool {
        let mut id_of = |biome: BiomeId| match palette.iter().position(|&b| b == biome) {
            Some(id) => Some(id as u8),
            None if palette.len() < capacity => {
                palette.push(biome);
                Some((palette.len() - 1) as u8)
            }
            None => None,
        };
        let cell = |q: i32| ((q * 4 - 2).max(0), (q * 4 + 2).min(16) - 1);
        for qx in 0..5 {
            let (from_x, to_x) = cell(qx);
            for qz in 0..5 {
                let (from_z, to_z) = cell(qz);
                for qy in 0..5 {
                    let (from_y, to_y) = cell(qy);
                    if let Some(biome) = self.uniform_cell(qx, below + qy, qz) {
                        let Some(id) = id_of(biome) else {
                            return false;
                        };
                        for z in from_z..=to_z {
                            for y in from_y..=to_y {
                                let row = BlockBiomes::index(0, y as u32, z as u32);
                                indices[row + from_x as usize..=row + to_x as usize].fill(id);
                            }
                        }
                        continue;
                    }
                    let zoom = CellZoom::new(self, [qx, below + qy, qz]);
                    let mut put = |x: i32, y: i32, z: i32, id: u8| {
                        indices[BlockBiomes::index(x as u32, y as u32, z as u32)] = id;
                    };
                    let (mut last, mut last_id) = (None, 0);
                    for x in from_x..=to_x {
                        for z in from_z..=to_z {
                            for y in from_y..=to_y {
                                let biome = zoom.biome(x, y, z);
                                if last != Some(biome) {
                                    let Some(id) = id_of(biome) else {
                                        return false;
                                    };
                                    (last, last_id) = (Some(biome), id);
                                }
                                put(x, y, z, last_id);
                            }
                        }
                    }
                }
            }
        }
        true
    }

    /// `fillUpscaledBiomes`: the 5×5×5 cells between quart corners; a cell with eight equal
    /// corners takes their biome, the others are zoomed block by block.
    fn fill_upscaled(
        &self,
        biomes: &mut PalettedContainer<BlockBiomes>,
        section_y: i32,
        below: i32,
    ) {
        let cell = |q: i32| ((q * 4 - 2).max(0), (q * 4 + 2).min(16) - 1);
        let min_x = (self.min_quart[0] + MARGIN) * 4;
        let min_z = (self.min_quart[2] + MARGIN) * 4;
        let min_y = section_y * 16;
        for qx in 0..5 {
            let (from_x, to_x) = cell(qx);
            for qz in 0..5 {
                let (from_z, to_z) = cell(qz);
                for qy in 0..5 {
                    let (from_y, to_y) = cell(qy);
                    if let Some(biome) = self.uniform_cell(qx, below + qy, qz) {
                        // `fillUnchecked`: the palette entry first, then the blocks.
                        biomes.ensure_in_palette(biome);
                        for z in from_z..=to_z {
                            for y in from_y..=to_y {
                                for x in from_x..=to_x {
                                    biomes.set_at(x as u32, y as u32, z as u32, biome);
                                }
                            }
                        }
                        continue;
                    }
                    for x in from_x..=to_x {
                        for z in from_z..=to_z {
                            for y in from_y..=to_y {
                                let biome = self.biome(min_x + x, min_y + y, min_z + z);
                                biomes.set_at(x as u32, y as u32, z as u32, biome);
                            }
                        }
                    }
                }
            }
        }
    }

    /// `isUniformCell`: the biome of the eight quarts from `(x, y, z)` (area indices), if they
    /// hold one.
    fn uniform_cell(&self, x: i32, y: i32, z: i32) -> Option<BiomeId> {
        let first = self.noise_at(x, y, z);
        let same = self.noise_at(x, y, z + 1) == first
            && self.noise_at(x, y + 1, z) == first
            && self.noise_at(x, y + 1, z + 1) == first
            && self.noise_at(x + 1, y, z) == first
            && self.noise_at(x + 1, y, z + 1) == first
            && self.noise_at(x + 1, y + 1, z) == first
            && self.noise_at(x + 1, y + 1, z + 1) == first;
        same.then_some(first)
    }

    /// `getBiome(x, y, z)`: the zoomed biome of a block of the chunk (world coordinates).
    pub fn biome(&self, x: i32, y: i32, z: i32) -> BiomeId {
        let (abs_x, abs_y, abs_z) = (x - 2, y - 2, z - 2);
        let parent = [
            (abs_x >> 2) - self.min_quart[0],
            (abs_y >> 2) - self.min_quart[1],
            (abs_z >> 2) - self.min_quart[2],
        ];
        let fract = [
            f64::from(abs_x & 3) / 4.0,
            f64::from(abs_y & 3) / 4.0,
            f64::from(abs_z & 3) / 4.0,
        ];
        let corner = |axis: usize, odd: bool| {
            if odd {
                (parent[axis] + 1, fract[axis] - 1.0)
            } else {
                (parent[axis], fract[axis])
            }
        };
        let mut min_i = 0;
        let mut min_distance = f64::INFINITY;
        for i in 0..8 {
            let (cx, dx) = corner(0, i & 4 != 0);
            let (cy, dy) = corner(1, i & 2 != 0);
            let (cz, dz) = corner(2, i & 1 != 0);
            let [fx, fy, fz] = self.fiddle_at(cx, cy, cz);
            let next = square(dx + fx) + square(dy + fy) + square(dz + fz);
            if min_distance > next {
                min_i = i;
                min_distance = next;
            }
        }
        self.noise_at(
            corner(0, min_i & 4 != 0).0,
            corner(1, min_i & 2 != 0).0,
            corner(2, min_i & 1 != 0).0,
        )
    }
}

impl ChunkBiomeZoom {
    /// `ChunkAccess.getBiome(x, y, z)` of the chunk whose sections [`Self::section`] filled,
    /// without the sections: the biome of the block at `(x & 15, z & 15)` of the chunk with
    /// `y` clamped to the chunk.
    pub fn block_biome(&self, x: i32, y: i32, z: i32) -> BiomeId {
        let x = (self.min_quart[0] + MARGIN) * 4 + (x & 15);
        let z = (self.min_quart[2] + MARGIN) * 4 + (z & 15);
        let min_y = (self.min_quart[1] + MARGIN) * 4;
        let max_y = min_y + (self.y_size - 2 * MARGIN) * 4 - 1;
        let y = y.clamp(min_y, max_y);
        let parent = [
            ((x - 2) >> 2) - self.min_quart[0],
            ((y - 2) >> 2) - self.min_quart[1],
            ((z - 2) >> 2) - self.min_quart[2],
        ];
        // A cell with eight equal corners has their biome everywhere.
        match self.uniform_cell(parent[0], parent[1], parent[2]) {
            Some(biome) => biome,
            None => self.biome(x, y, z),
        }
    }
}

/// [`ChunkBiomeZoom::biome`] for the blocks of one cell, whose blocks share the eight corner
/// quarts: the squared jittered distances per axis, offset and corner, summed per block in the
/// same order.
struct CellZoom {
    /// Per axis, offset `(block - 2) & 3` and corner (`i & 4`: +X, `i & 2`: +Y, `i & 1`: +Z):
    /// the eight corners of one offset side by side, so a block sums three rows.
    squares: [[[f64; 8]; 4]; 3],
    biomes: [BiomeId; 8],
}

impl CellZoom {
    /// The cell whose lower corner quart is `parent` (area indices).
    fn new(zoom: &ChunkBiomeZoom, parent: [i32; 3]) -> Self {
        let mut squares = [[[0.0; 8]; 4]; 3];
        let mut biomes = [0; 8];
        for (i, biome) in biomes.iter_mut().enumerate() {
            let odd = [i & 4 != 0, i & 2 != 0, i & 1 != 0];
            let corner: [i32; 3] = std::array::from_fn(|axis| parent[axis] + i32::from(odd[axis]));
            let fiddle = zoom.fiddle_at(corner[0], corner[1], corner[2]);
            *biome = zoom.noise_at(corner[0], corner[1], corner[2]);
            for (axis, rows) in squares.iter_mut().enumerate() {
                for (offset, row) in rows.iter_mut().enumerate() {
                    let fract = offset as f64 / 4.0;
                    let d = if odd[axis] { fract - 1.0 } else { fract };
                    row[i] = square(d + fiddle[axis]);
                }
            }
        }
        Self { squares, biomes }
    }

    /// The biome of the block at chunk-local `(x, z)` and section-local `y` of the cell: that of
    /// the first corner with the smallest distance (distances are never NaN).
    #[inline]
    fn biome(&self, x: i32, y: i32, z: i32) -> BiomeId {
        let [x, y, z] = [(x - 2) & 3, (y - 2) & 3, (z - 2) & 3].map(|o| o as usize);
        let (dx, dy, dz) = (
            &self.squares[0][x],
            &self.squares[1][y],
            &self.squares[2][z],
        );
        let distances: [f64; 8] = std::array::from_fn(|i| dx[i] + dy[i] + dz[i]);
        let lower = |a: f64, b: f64| if b < a { b } else { a };
        let half: [f64; 4] = std::array::from_fn(|i| lower(distances[i], distances[i + 4]));
        let min = lower(lower(half[0], half[2]), lower(half[1], half[3]));
        let at_min = (0..8).fold(0_u32, |bits, i| {
            bits | (u32::from(distances[i] == min) << i)
        });
        self.biomes[at_min.trailing_zeros() as usize & 7]
    }
}

/// The biomes per block of `chunk` zoomed again from its noise biomes and those around it
/// (Vanilla's `biomes` step for an upgraded chunk, `MoveNoiseBiomesFix`): a neighbour with
/// noise biomes gives them, one without gives the biome of each quart's first block, a missing
/// one (`neighbour` returns `None`) counts as the nearest quarts of `chunk`. Clears
/// [`ProtoChunk::biome_retrogen`]; the noise biomes stay for the neighbours' retrogen (Vanilla
/// drops them once the chunk is full).
pub fn retrogen<'a>(
    chunk: &mut ProtoChunk,
    biome_zoom_seed: i64,
    neighbour: impl Fn(ChunkPos) -> Option<&'a ProtoChunk>,
) {
    let pos = chunk.pos;
    let min_section = chunk.chunk.min_section();
    let sections = chunk.chunk.section_count();
    let zoom = ChunkBiomeZoom::new(
        (pos.x, pos.z),
        min_section,
        sections,
        biome_zoom_seed,
        |qx, qy, qz| {
            let at = ChunkPos::new(qx >> 2, qz >> 2);
            match (at != pos).then(|| neighbour(at)).flatten() {
                Some(other) => noise_biome(other, qx, qy, qz),
                None => noise_biome(
                    chunk,
                    qx.clamp(pos.x * 4, pos.x * 4 + 3),
                    qy,
                    qz.clamp(pos.z * 4, pos.z * 4 + 3),
                ),
            }
        },
    );
    for index in 0..sections {
        *chunk.chunk.biomes_mut(index) = zoom.section(min_section + index as i32);
    }
    chunk.biome_retrogen = false;
}

/// Zooms the biomes of a chunk still waiting for [`retrogen`] from its own noise biomes alone,
/// so its blocks have biomes until the world zooms them with its neighbours; the noise biomes and
/// the mark stay.
pub fn provisional(chunk: &mut ProtoChunk, biome_zoom_seed: i64) {
    retrogen(chunk, biome_zoom_seed, |_| None);
    chunk.biome_retrogen = true;
}

/// The noise biomes of a chunk per section (`NoiseBiomeResolver` of the `biomes` step): its
/// noise biomes, or without them the biome of each quart's first block.
pub fn noise_sections(chunk: &ProtoChunk) -> Vec<PalettedContainer<Biomes>> {
    let sections = chunk.chunk.biome_sections();
    if let Some(noise) = chunk.noise_biomes.as_deref()
        && noise.len() == sections.len()
    {
        return noise.to_vec();
    }
    let mut values = [0u16; 64];
    sections
        .iter()
        .map(|section| {
            if let Some(single) = section.biomes().single() {
                return PalettedContainer::new(single);
            }
            for (i, value) in values.iter_mut().enumerate() {
                let (x, z, y) = (i as u32 & 3, (i as u32 >> 2) & 3, i as u32 >> 4);
                *value = section.biome(x << 2, y << 2, z << 2);
            }
            PalettedContainer::from_values(&values)
        })
        .collect()
}

/// `getNoiseBiome` of a stored chunk (Y clamped to it): its noise biomes (also those it kept
/// for its neighbours' retrogen), or without them the biome of the quart's first block.
fn noise_biome(chunk: &ProtoChunk, qx: i32, qy: i32, qz: i32) -> BiomeId {
    let min_quart = chunk.chunk.min_section() * 4;
    let count = chunk.chunk.section_count() as i32;
    let qy = qy.clamp(min_quart, min_quart + count * 4 - 1);
    let index = ((qy >> 2) - chunk.chunk.min_section()) as usize;
    let noise = chunk
        .noise_biomes
        .as_deref()
        .or(chunk.retrogen_noise_biomes.as_deref());
    match noise.and_then(|n| n.get(index)) {
        Some(noise) => noise.get_at((qx & 3) as u32, (qy & 3) as u32, (qz & 3) as u32),
        None => chunk.chunk.biome_sections()[index].biome(
            ((qx & 3) << 2) as u32,
            ((qy & 3) << 2) as u32,
            ((qz & 3) << 2) as u32,
        ),
    }
}

/// `Mth.ceillog2`.
fn ceil_log2(n: usize) -> u8 {
    u8::try_from(n.max(1).saturating_sub(1).bit_width()).unwrap_or(u8::MAX)
}

#[inline]
fn square(d: f64) -> f64 {
    d * d
}

/// `BiomeManager.prepareFiddleSeed`.
#[inline]
fn prepare_fiddle_seed(seed: i64, x: i32, y: i32, z: i32) -> i64 {
    let (x, y, z) = (i64::from(x), i64::from(y), i64::from(z));
    let mut rval = lcg_next(seed, x);
    rval = lcg_next(rval, y);
    rval = lcg_next(rval, z);
    rval = lcg_next(rval, x);
    rval = lcg_next(rval, y);
    lcg_next(rval, z)
}

/// `getFiddle(rval)`.
#[inline]
pub fn fiddle(rval: i64) -> f64 {
    let uniform = (rval >> 24).rem_euclid(1024) as f64 / 1024.0;
    (uniform - 0.5) * 0.9
}

/// `LinearCongruentialGenerator.next(rval, c)`.
#[inline]
pub fn lcg_next(rval: i64, c: i64) -> i64 {
    let rval = rval.wrapping_mul(
        rval.wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407),
    );
    rval.wrapping_add(c)
}

/// `BiomeManager.obfuscateSeed(seed)`: the first 8 bytes (little endian) of the SHA-256 of the
/// seed's 8 little-endian bytes (Guava's `Hashing.sha256().hashLong(seed).asLong()`).
pub fn obfuscate_seed(seed: i64) -> i64 {
    let [b0, b1, b2, b3, b4, b5, b6, b7, ..] = sha256(&seed.to_le_bytes());
    i64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7])
}

/// SHA-256 (FIPS 180-4) of a short message.
#[expect(
    clippy::many_single_char_names,
    reason = "the working variables a..h of FIPS 180-4"
)]
fn sha256(message: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut padded = message.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&((message.len() as u64) * 8).to_be_bytes());
    for block in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (state, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *state = state.wrapping_add(v);
        }
    }
    let mut out = [0u8; 32];
    for (chunk, v) in out.as_chunks_mut::<4>().0.iter_mut().zip(h) {
        *chunk = v.to_be_bytes();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vectors() {
        let hex = |d: [u8; 32]| {
            d.iter().fold(String::new(), |mut out, b| {
                use std::fmt::Write as _;
                let _ = write!(out, "{b:02x}");
                out
            })
        };
        assert_eq!(
            hex(sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sections_match_block_zoom() {
        // Three biomes in patches of a few quarts, so most sections mix them.
        let zoom = ChunkBiomeZoom::new((5, -3), -4, 24, 1_234_567, |x, y, z| {
            ((x / 2 + y / 3 * 3 + z / 2 * 7).rem_euclid(3)) as BiomeId
        });
        for section_y in -4..20 {
            let biomes = zoom.section(section_y);
            for (x, y, z) in
                (0..16).flat_map(|x| (0..16).flat_map(move |y| (0..16).map(move |z| (x, y, z))))
            {
                let expected = zoom.biome(5 * 16 + x, section_y * 16 + y, -3 * 16 + z);
                assert_eq!(
                    biomes.get_at(x as u32, y as u32, z as u32),
                    expected,
                    "{x} {y} {z} in {section_y}"
                );
            }
        }
    }

    #[test]
    fn ceil_log2_matches_mth() {
        assert_eq!([1, 2, 3, 4, 5, 8, 9].map(ceil_log2), [0, 1, 2, 2, 3, 3, 4]);
    }
}
