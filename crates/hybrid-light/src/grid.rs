//! Light of a square of chunk columns computed from the blocks: the propagation of
//! [`crate::BfsLightEngine::light_chunks`] (new chunks) and
//! [`crate::BfsLightEngine::relight_area`].
//!
//! Levels are kept per section of the square (16 × 16 × 16 cells in the layout of a light
//! layer), in an array the section gets when light first changes in it. A section without one
//! holds only its sky light sources (15 at and above each column's lowest source, 0 below) and
//! no block light, which follows from the sources alone: most sections of an area are like
//! that (open sky above the terrain, solid ground below it), so they are neither cleared nor
//! scanned. A cell is its section of the square and its index in the section; a step stays in
//! the section except across its faces.
#![allow(
    clippy::cast_possible_truncation,
    reason = "cells, sections and levels of a light grid fit their packed u32 and u16 forms"
)]

use std::sync::Arc;
use std::sync::atomic::Ordering;

use hybrid_base::Direction;
use hybrid_chunk::light::{ChunkLight, LightNibbles, NIBBLE_BYTES};
use hybrid_chunk::sky_sources::UNKNOWN;
use hybrid_chunk::{Chunk, SectionBlocks};

use crate::facts::LightFacts;
use crate::highest_filled_section;

/// Cells of a section.
const CELLS: usize = 4096;
/// Bits of a cell's index within its section in a packed cell.
const LOCAL_BITS: u32 = 12;
/// Neighbours of a chunk in the grid ([`Grid::sides`]).
const NORTH: u8 = 1;
const SOUTH: u8 = 2;
const WEST: u8 = 4;
const EAST: u8 = 8;

/// How [`Grid::fill_sky_sources`] finds a chunk's sky light sources.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kept {
    /// From the blocks.
    Fresh,
    /// The ones kept with the chunk, if it keeps them.
    Use,
    /// The ones kept with the chunk, which keeps them from now on.
    Keep,
}

/// Where the cells of a section of the grid take their blocks from.
#[derive(Clone, Copy, Debug)]
enum Blocks<'a> {
    /// No chunk, or a layer beyond the world the chunk keeps no light in: light stops there
    /// (Vanilla's stand-in outside loaded chunks).
    None,
    /// A layer below or above the world the chunk keeps light in: air.
    Air,
    Section(SectionBlocks<'a>),
}

impl Blocks<'_> {
    /// The state at cell `local` of the section.
    #[inline]
    fn state(self, local: usize) -> Option<u16> {
        match self {
            Blocks::None => None,
            Blocks::Air => Some(0),
            Blocks::Section(blocks) => Some(blocks.block(
                (local & 15) as u32,
                (local >> 8) as u32,
                ((local >> 4) & 15) as u32,
            )),
        }
    }
}

/// The directions in Vanilla's order with the step to the next cell in a section.
const STEPS: [(Direction, isize); 6] = [
    (Direction::Down, -256),
    (Direction::Up, 256),
    (Direction::North, -16),
    (Direction::South, 16),
    (Direction::West, -1),
    (Direction::East, 1),
];

/// The levels of one kind of light, per section of the grid.
#[derive(Debug, Default)]
struct Levels {
    /// Per section of the grid: its array in `arrays` plus one, 0 without one.
    slot: Vec<u32>,
    arrays: Vec<[u8; CELLS]>,
    /// Arrays handed out in this grid.
    used: usize,
}

impl Levels {
    fn reset(&mut self, sections: usize) {
        self.slot.clear();
        self.slot.resize(sections, 0);
        self.used = 0;
    }
}

/// The allocations of a [`Grid`], reused between grids.
#[derive(Debug, Default)]
pub(crate) struct GridBuffers {
    sky: Levels,
    block: Levels,
    lows: Vec<u16>,
    sky_queue: [Vec<u32>; 16],
    block_queue: [Vec<u32>; 16],
}

/// Light of a square of `size` × `size` chunk columns.
pub(crate) struct Grid<'a> {
    size: usize,
    width: usize,
    /// Cells of the grid in y: from the bottom of the world (or of the layer below it,
    /// [`Self::bottom`]) to the section above the highest non-air section of the area (at most
    /// the layer above the world).
    height: usize,
    /// Sections of the grid in y (`height / 16`).
    layers: usize,
    /// Grid sections per chunk: `layers` rounded up to a power of two, 1 << `shift`.
    stride: usize,
    shift: u32,
    /// Cells of the layer below the world in the grid: 16 when light can get there, else 0.
    bottom: usize,
    /// Per chunk: whether it keeps light below and above the world ([`border_storage`]).
    pub(crate) store: Vec<[bool; 2]>,
    /// Sections of the world.
    sections: usize,
    chunks: &'a [Option<&'a Chunk>],
    /// Per section of the grid (`chunk * stride + layer`): its blocks.
    blocks: Vec<Blocks<'a>>,
    facts: &'static LightFacts,
    /// Per column of the grid (`chunk * 256 + x + z * 16`): its lowest sky light source in
    /// grid cells (`height`: none).
    lows: Vec<u16>,
    /// Per chunk: the lowest and the highest of its columns' [`Self::lows`].
    low_range: Vec<[u16; 2]>,
    sky: Levels,
    block: Levels,
    sky_queue: [Vec<u32>; 16],
    block_queue: [Vec<u32>; 16],
    /// The box the buffers came in, given back by [`Self::buffers`].
    spare: Box<GridBuffers>,
}

/// A cell: its section of the grid and its index in the section.
#[inline]
fn pack(section: usize, local: usize) -> u32 {
    ((section << LOCAL_BITS) | local) as u32
}

impl<'a> Grid<'a> {
    pub(crate) fn new(
        size: usize,
        chunks: &'a [Option<&'a Chunk>],
        mut buffers: Box<GridBuffers>,
    ) -> Self {
        let sections = chunks
            .iter()
            .flatten()
            .next()
            .map_or(0, |c| c.section_count());
        // Above the highest non-air section of the area every cell is a sky source and no block
        // light reaches past the section above it: the grid ends there.
        let top = chunks
            .iter()
            .flatten()
            .filter_map(|c| highest_filled_section(c))
            .max();
        let store = border_storage(chunks, size);
        let bottom = if chunks
            .iter()
            .zip(&store)
            .any(|(chunk, store)| store[0] && chunk.is_some_and(bottom_open))
        {
            16
        } else {
            0
        };
        let height = bottom + top.map_or(0, |t| (t + 2).min(sections + 1)) * 16;
        let layers = height / 16;
        let stride = layers.max(1).next_power_of_two();
        let width = size * 16;
        let below = bottom / 16;
        let mut blocks = Vec::with_capacity(chunks.len() * stride);
        for (chunk, store) in chunks.iter().zip(&store) {
            blocks.extend((0..stride).map(|layer| {
                let Some(chunk) = chunk.filter(|_| layer < layers) else {
                    return Blocks::None;
                };
                let border = |kept: bool| if kept { Blocks::Air } else { Blocks::None };
                match layer.checked_sub(below) {
                    None => border(store[0]),
                    Some(section) if section >= chunk.section_count() => border(store[1]),
                    Some(section) => Blocks::Section(chunk.section_blocks(section)),
                }
            }));
        }
        buffers.sky.reset(blocks.len());
        buffers.block.reset(blocks.len());
        let mut lows = std::mem::take(&mut buffers.lows);
        lows.clear();
        lows.resize(chunks.len() * 256, height as u16);
        Grid {
            size,
            width,
            height,
            layers,
            stride,
            shift: stride.trailing_zeros(),
            bottom,
            store,
            sections,
            chunks,
            blocks,
            facts: LightFacts::get(),
            lows,
            low_range: vec![[height as u16; 2]; chunks.len()],
            sky: std::mem::take(&mut buffers.sky),
            block: std::mem::take(&mut buffers.block),
            sky_queue: std::mem::take(&mut buffers.sky_queue),
            block_queue: std::mem::take(&mut buffers.block_queue),
            spare: buffers,
        }
    }

    /// The grid's allocations, for the next grid.
    pub(crate) fn buffers(self) -> Box<GridBuffers> {
        let mut spare = self.spare;
        spare.sky = self.sky;
        spare.block = self.block;
        spare.lows = self.lows;
        spare.sky_queue = self.sky_queue;
        spare.block_queue = self.block_queue;
        spare
    }

    /// The cell at grid coordinates.
    #[inline]
    fn cell(&self, x: usize, y: usize, z: usize) -> u32 {
        let chunk = (z >> 4) * self.size + (x >> 4);
        pack(
            (chunk << self.shift) + (y >> 4),
            ((y & 15) << 8) | ((z & 15) << 4) | (x & 15),
        )
    }

    /// The column at grid coordinates in [`Self::lows`].
    #[inline]
    fn column_at(&self, x: usize, z: usize) -> usize {
        (((z >> 4) * self.size + (x >> 4)) << 8) | ((z & 15) << 4) | (x & 15)
    }

    /// The column of a cell in [`Self::lows`].
    #[inline]
    fn column(&self, section: usize, local: usize) -> usize {
        ((section >> self.shift) << 8) | (local & 255)
    }

    /// The lowest sky light sources of the columns of a chunk.
    #[inline]
    fn chunk_lows(&self, chunk: usize) -> &[u16; 256] {
        let (lows, _) = self.lows[chunk << 8..][..256].as_chunks::<256>();
        &lows[0]
    }

    /// The level of a cell (`sky`: of sky light, else of block light).
    #[inline]
    fn level(&self, levels: &Levels, sky: bool, section: usize, local: usize) -> u8 {
        match levels.slot[section] {
            0 if sky => {
                let y = (section & (self.stride - 1)) * 16 + (local >> 8);
                if y >= usize::from(self.lows[self.column(section, local)]) {
                    15
                } else {
                    0
                }
            }
            0 => 0,
            slot => levels.arrays[slot as usize - 1][local],
        }
    }

    /// The levels of a section, made when it has none yet: its sky light sources for sky light,
    /// dark for block light.
    #[inline]
    fn array<'l>(&self, levels: &'l mut Levels, sky: bool, section: usize) -> &'l mut [u8; CELLS] {
        let slot = match levels.slot[section] {
            0 => self.new_array(levels, sky, section),
            slot => slot as usize,
        };
        &mut levels.arrays[slot - 1]
    }

    /// Gives a section its array ([`Self::array`]); returns its slot.
    #[cold]
    fn new_array(&self, levels: &mut Levels, sky: bool, section: usize) -> usize {
        if levels.used == levels.arrays.len() {
            levels.arrays.push([0; CELLS]);
        }
        let array = &mut levels.arrays[levels.used];
        if sky {
            let y0 = (section & (self.stride - 1)) * 16;
            sources(self.chunk_lows(section >> self.shift), y0, array);
        } else {
            array.fill(0);
        }
        levels.used += 1;
        levels.slot[section] = levels.used as u32;
        levels.used
    }

    /// Block state of a cell; `None` where light stops (see [`Blocks`]).
    #[inline]
    fn state(&self, section: usize, local: usize) -> Option<u16> {
        self.blocks[section].state(local)
    }

    /// The cell next to a cell in direction `dir`, if it is in the grid; `sides` tells which
    /// neighbours of the cell's chunk are in the grid ([`Self::sides`]).
    #[inline]
    fn step(
        &self,
        section: usize,
        local: usize,
        sides: u8,
        dir: Direction,
    ) -> Option<(usize, usize)> {
        let (x, z, y) = (local & 15, (local >> 4) & 15, local >> 8);
        let layer = section & (self.stride - 1);
        let row = self.size << self.shift;
        match dir {
            Direction::Down if y > 0 => Some((section, local - 256)),
            Direction::Down => (layer > 0).then(|| (section - 1, local + 15 * 256)),
            Direction::Up if y < 15 => Some((section, local + 256)),
            Direction::Up => (layer + 1 < self.layers).then(|| (section + 1, local - 15 * 256)),
            Direction::North if z > 0 => Some((section, local - 16)),
            Direction::North => (sides & NORTH != 0).then(|| (section - row, local + 240)),
            Direction::South if z < 15 => Some((section, local + 16)),
            Direction::South => (sides & SOUTH != 0).then(|| (section + row, local - 240)),
            Direction::West if x > 0 => Some((section, local - 1)),
            Direction::West => (sides & WEST != 0).then(|| (section - self.stride, local + 15)),
            Direction::East if x < 15 => Some((section, local + 1)),
            Direction::East => (sides & EAST != 0).then(|| (section + self.stride, local - 15)),
        }
    }

    /// Which neighbours of chunk `chunk` are in the grid.
    fn sides(&self, chunk: usize) -> u8 {
        let (x, z) = (chunk % self.size, chunk / self.size);
        let mut sides = 0;
        if z > 0 {
            sides |= NORTH;
        }
        if z + 1 < self.size {
            sides |= SOUTH;
        }
        if x > 0 {
            sides |= WEST;
        }
        if x + 1 < self.size {
            sides |= EAST;
        }
        sides
    }

    /// `ChunkSkyLightSources.findLowestSourceY` of every column of `chunk` (`x + z * 16`), in
    /// cells above the bottom of the world: cells at and above it are sky sources. 0 means the
    /// whole column.
    ///
    /// Every column whose value `known` does not hold ([`UNKNOWN`]) is walked down from the
    /// highest non-air section until sky light cannot pass from one block into the next,
    /// section by section over all those columns at once.
    fn lowest_sources(&self, chunk: &Chunk, known: &[u16; 256]) -> [usize; 256] {
        let mut lowest = [0; 256];
        let mut open = [0u8; 256];
        let mut count = 0;
        for (column, &value) in known.iter().enumerate() {
            if value == UNKNOWN {
                open[count] = column as u8;
                count += 1;
            } else {
                lowest[column] = usize::from(value);
            }
        }
        let Some(top) = highest_filled_section(chunk) else {
            for &column in &open[..count] {
                lowest[usize::from(column)] = 0;
            }
            return lowest;
        };
        let air = 0u16;
        // Per column still open: the block above the next one and the Y it would return.
        let mut top_state = [air; 256];
        let mut top_y = [(top + 1) * 16; 256];
        let facts = self.facts;
        let mut blocks = [air; CELLS];
        for index in (0..=top).rev() {
            if count == 0 {
                break;
            }
            let section = chunk.section_blocks(index);
            if section.is_empty() {
                for &column in &open[..count] {
                    top_state[usize::from(column)] = air;
                    top_y[usize::from(column)] = index * 16;
                }
                continue;
            }
            let mut kept = 0;
            if let Some(state) = section.single() {
                // A section of one state: its top block below the column's last block, then
                // 15 times the state below itself.
                let within = facts.edge_occluded(state, state);
                for n in 0..count {
                    let column = usize::from(open[n]);
                    if facts.edge_occluded(top_state[column], state) {
                        lowest[column] = top_y[column];
                    } else if within {
                        lowest[column] = index * 16 + 15;
                    } else {
                        top_state[column] = state;
                        top_y[column] = index * 16;
                        open[kept] = open[n];
                        kept += 1;
                    }
                }
                count = kept;
                continue;
            }
            // The states of a column: in a dense array bottom up at `column << 4`, else in a
            // section's entry order (`(y << 8) | (z << 4) | x`).
            let dense = chunk
                .dense_blocks()
                .map(|dense| dense.section_states(index));
            let (states, column_shift, y_shift) = if let Some(states) = dense {
                (states, 4, 0)
            } else {
                section.copy_to(&mut blocks);
                (&blocks, 0, 8)
            };
            'columns: for n in 0..count {
                let column = usize::from(open[n]);
                let mut above = top_state[column];
                // Air into air always passes: in a dense array the air on top of a column below
                // air is skipped at once.
                let mut start = 15;
                if above == air
                    && let Some(states) = dense
                {
                    let cells = &states[column << 4..][..16];
                    if cells.iter().fold(air, |any, &state| any | state) == air {
                        top_y[column] = index * 16;
                        open[kept] = open[n];
                        kept += 1;
                        continue;
                    }
                    start = cells.iter().rposition(|&state| state != air).unwrap_or(15);
                }
                for local in (0..=start).rev() {
                    // Air into air always passes.
                    let below = states[(column << column_shift) | (local << y_shift)];
                    if (above | below) != air && facts.edge_occluded(above, below) {
                        lowest[column] = if local == 15 {
                            top_y[column]
                        } else {
                            index * 16 + local + 1
                        };
                        continue 'columns;
                    }
                    above = below;
                }
                top_state[column] = above;
                top_y[column] = index * 16;
                open[kept] = open[n];
                kept += 1;
            }
            count = kept;
        }
        // Columns open down to the bottom are sources all the way: 0.
        lowest
    }

    /// [`Self::lowest_sources`] of a chunk, kept with the chunk ([`Chunk::sky_sources`]) as
    /// `kept` says.
    fn kept_lowest_sources(&self, chunk: &Chunk, kept: Kept) -> [usize; 256] {
        let values = match kept {
            Kept::Fresh => None,
            Kept::Use => chunk.sky_sources().get(),
            Kept::Keep => Some(chunk.sky_sources().get_or_init()),
        };
        let Some(values) = values else {
            return self.lowest_sources(chunk, &[UNKNOWN; 256]);
        };
        let known = values.each_ref().map(|value| value.load(Ordering::Relaxed));
        if !known.contains(&UNKNOWN) {
            return known.map(usize::from);
        }
        // Only the columns a block change made unknown are walked again.
        let sources = self.lowest_sources(chunk, &known);
        for ((value, &source), &was) in values.iter().zip(&sources).zip(&known) {
            if was == UNKNOWN {
                // At most the cells of the world plus one section: below `UNKNOWN`.
                value.store(source as u16, Ordering::Relaxed);
            }
        }
        sources
    }

    /// Finds the sky sources of all present chunks (kept with chunk `i` as `kept(i)` says) and
    /// queues those of the chunks `seed(i)` selects, where light can leave them (Vanilla's
    /// `propagateLightSources`).
    pub(crate) fn fill_sky_sources(
        &mut self,
        has_sky: bool,
        seed: impl Fn(usize) -> bool,
        kept: impl Fn(usize) -> Kept,
    ) {
        if !has_sky || self.height == 0 {
            return;
        }
        let width = self.width;
        for (i, chunk) in self.chunks.iter().enumerate() {
            let Some(chunk) = chunk else { continue };
            let sources = self.kept_lowest_sources(chunk, kept(i));
            // In grid cells; a column open to the bottom also has sources below the world where
            // the chunk keeps light there.
            let below = if self.store[i][0] { 0 } else { self.bottom };
            let mut range = [u16::MAX, 0];
            for (low, &source) in self.lows[i << 8..][..256].iter_mut().zip(&sources) {
                *low = if source == 0 {
                    below
                } else {
                    source + self.bottom
                } as u16;
                range = [range[0].min(*low), range[1].max(*low)];
            }
            self.low_range[i] = range;
        }
        let mut queue = std::mem::take(&mut self.sky_queue);
        for z in 0..width {
            for x in 0..width {
                if !seed((z >> 4) * self.size + (x >> 4)) {
                    continue;
                }
                let low = usize::from(self.lows[self.column_at(x, z)]);
                // A missing neighbour column counts as having sources everywhere
                // below the world (no sideways propagation into it).
                let side = |dx: isize, dz: isize| {
                    let nx = x.checked_add_signed(dx).filter(|&v| v < width);
                    let nz = z.checked_add_signed(dz).filter(|&v| v < width);
                    match (nx, nz) {
                        (Some(nx), Some(nz))
                            if self.chunks[(nz >> 4) * self.size + (nx >> 4)].is_some() =>
                        {
                            usize::from(self.lows[self.column_at(nx, nz)])
                        }
                        _ => 0,
                    }
                };
                let neighbour_low = side(-1, 0).max(side(1, 0)).max(side(0, -1)).max(side(0, 1));
                // Queued: the lowest source and those a neighbour column has none beside, bottom
                // up.
                for y in low..self.height.min(neighbour_low.max(low + 1)) {
                    queue[15].push(self.cell(x, y, z));
                }
            }
        }
        self.sky_queue = queue;
    }

    /// Sets and queues the block light sources of the chunks `seed(i)` selects.
    pub(crate) fn seed_block_sources(&mut self, seed: impl Fn(usize) -> bool) {
        let mut levels = std::mem::take(&mut self.block);
        let mut queue = std::mem::take(&mut self.block_queue);
        let below = self.bottom / 16;
        // Entry `(y << 8) | (z << 4) | x`, the order of the cells in a light layer.
        let mut states = [0u16; CELLS];
        for i in 0..self.chunks.len() {
            let Some(chunk) = self.chunks[i] else {
                continue;
            };
            if !seed(i) {
                continue;
            }
            for index in 0..chunk.section_count() {
                let section = chunk.section_blocks(index);
                if section.is_empty()
                    || !section.may_contain(|state| LightFacts::light(state).0 > 0)
                {
                    continue;
                }
                let grid_section = (i << self.shift) + below + index;
                // Most sections emit nothing: one pass without branches finds out (over the
                // dense array of a chunk being generated, without unpacking it).
                if let Some(dense) = chunk.dense_blocks()
                    && !self.facts.any_emits(dense.section_states(index))
                {
                    continue;
                }
                section.copy_to(&mut states);
                if chunk.dense_blocks().is_none() && !self.facts.any_emits(&states) {
                    continue;
                }
                for (local, &state) in states.iter().enumerate() {
                    let emission = LightFacts::light(state).0;
                    if emission == 0 {
                        continue;
                    }
                    let array = self.array(&mut levels, false, grid_section);
                    if array[local] < emission {
                        array[local] = emission;
                        // Level 1 goes nowhere.
                        if emission > 1 {
                            queue[usize::from(emission)].push(pack(grid_section, local));
                        }
                    }
                }
            }
        }
        self.block = levels;
        self.block_queue = queue;
    }

    pub(crate) fn run(&mut self) {
        let mut sky = std::mem::take(&mut self.sky);
        let mut queue = std::mem::take(&mut self.sky_queue);
        self.propagate(&mut sky, &mut queue, true);
        self.sky = sky;
        self.sky_queue = queue;
        let mut block = std::mem::take(&mut self.block);
        let mut queue = std::mem::take(&mut self.block_queue);
        self.propagate(&mut block, &mut queue, false);
        self.block = block;
        self.block_queue = queue;
    }

    /// Propagates queued levels, highest first (`propagateIncrease`); every level's cells are
    /// taken last in, first out.
    ///
    /// Sky light that crosses into another chunk from the bottom row of the world, where the
    /// chunk it leaves keeps no light below the world, also fills the column below the world of
    /// the chunk it enters if that one keeps light there (`SkyLightEngine
    /// .propagateFromEmptySections`: the missing layer reads as the bottom row above it).
    fn propagate(&self, light: &mut Levels, queue: &mut [Vec<u32>; 16], sky: bool) {
        // The bottom row of the world is the first row of grid layer 1.
        let fill_below = sky && self.bottom > 0;
        let sides: Vec<u8> = (0..self.chunks.len()).map(|i| self.sides(i)).collect();
        for level in (2..=15u8).rev() {
            while let Some(cell) = queue[usize::from(level)].pop() {
                let (section, local) = ((cell >> LOCAL_BITS) as usize, cell as usize & (CELLS - 1));
                if self.level(light, sky, section, local) != level {
                    continue;
                }
                let Some(from) = self.state(section, local) else {
                    continue;
                };
                if self.spread_inside(light, queue, section, local, from, level) {
                    continue;
                }
                let chunk = section >> self.shift;
                let bottom_row = fill_below && section & (self.stride - 1) == 1 && local >> 8 == 0;
                for dir in Direction::ALL {
                    let Some((to_section, to_local)) = self.step(section, local, sides[chunk], dir)
                    else {
                        continue;
                    };
                    let current = self.level(light, sky, to_section, to_local);
                    if level - 1 <= current {
                        continue;
                    }
                    let Some(to) = self.state(to_section, to_local) else {
                        continue;
                    };
                    let new = level.saturating_sub(LightFacts::opacity(to));
                    if new <= current || self.facts.occludes(from, to, dir) {
                        continue;
                    }
                    self.array(light, sky, to_section)[to_local] = new;
                    if new > 1 {
                        queue[usize::from(new)].push(pack(to_section, to_local));
                    }
                    let to_chunk = to_section >> self.shift;
                    if bottom_row
                        && to_chunk != chunk
                        && !self.store[chunk][0]
                        && self.store[to_chunk][0]
                    {
                        self.fill_below(light, queue, to_chunk << self.shift, to_local, new);
                    }
                }
            }
        }
    }

    /// Spreads `level` from a cell whose neighbours all lie in its own section and which has
    /// levels of its own, as [`Self::propagate`] does; false (nothing done) for other cells.
    #[inline]
    fn spread_inside(
        &self,
        light: &mut Levels,
        queue: &mut [Vec<u32>; 16],
        section: usize,
        local: usize,
        from: u16,
        level: u8,
    ) -> bool {
        let inner = |v: usize| (1..15).contains(&v);
        let slot = light.slot[section] as usize;
        if slot == 0 || !inner(local & 15) || !inner((local >> 4) & 15) || !inner(local >> 8) {
            return false;
        }
        let blocks = self.blocks[section];
        let array = &mut light.arrays[slot - 1];
        for (dir, offset) in STEPS {
            let to_local = local.wrapping_add_signed(offset) & (CELLS - 1);
            let current = array[to_local];
            if level - 1 <= current {
                continue;
            }
            let Some(to) = blocks.state(to_local) else {
                continue;
            };
            let new = level.saturating_sub(LightFacts::opacity(to));
            if new <= current || self.facts.occludes(from, to, dir) {
                continue;
            }
            array[to_local] = new;
            if new > 1 {
                queue[usize::from(new)].push(pack(section, to_local));
            }
        }
        true
    }

    /// Raises the column below the world at `local & 255` of grid section `section` (layer 0)
    /// to `new`.
    fn fill_below(
        &self,
        light: &mut Levels,
        queue: &mut [Vec<u32>; 16],
        section: usize,
        local: usize,
        new: u8,
    ) {
        for y in 0..16 {
            let below = (y << 8) | (local & 255);
            if self.level(light, true, section, below) < new {
                self.array(light, true, section)[below] = new;
                if new > 1 {
                    queue[usize::from(new)].push(pack(section, below));
                }
            }
        }
    }

    /// The computed light per present chunk, in the chunk's layout (layer `i + 1` is section
    /// `i`). Sections without light are `Uniform(0)`; above the grid sky light is absent (full)
    /// and block light 0. The border layers are absent unless the chunk keeps light there and
    /// the grid holds them; the sky layer above the world stays absent.
    pub(crate) fn light(&self) -> Vec<Option<ChunkLight>> {
        let below = self.bottom / 16;
        let top = below + self.sections;
        (0..self.chunks.len())
            .map(|i| {
                self.chunks[i]?;
                let mut light = ChunkLight::new(self.sections);
                for section in 0..self.sections {
                    let layer = below + section;
                    if layer < self.layers {
                        light.sky_mut()[section + 1] = self.layer(&self.sky, true, i, layer);
                        light.block_mut()[section + 1] = self.layer(&self.block, false, i, layer);
                    } else {
                        light.block_mut()[section + 1] = LightNibbles::Uniform(0);
                    }
                }
                if self.bottom > 0 && self.store[i][0] {
                    light.sky_mut()[0] = self.layer(&self.sky, true, i, 0);
                    light.block_mut()[0] = self.layer(&self.block, false, i, 0);
                }
                if top < self.layers && self.store[i][1] {
                    light.block_mut()[self.sections + 1] = self.layer(&self.block, false, i, top);
                }
                Some(light)
            })
            .collect()
    }

    /// Grid layer `layer` of chunk `chunk`.
    fn layer(&self, levels: &Levels, sky: bool, chunk: usize, layer: usize) -> LightNibbles {
        match levels.slot[(chunk << self.shift) + layer] {
            0 if sky => self.source_layer(chunk, layer),
            0 => LightNibbles::Uniform(0),
            slot => nibbles(&levels.arrays[slot as usize - 1]),
        }
    }

    /// A layer holding only its sky light sources.
    fn source_layer(&self, chunk: usize, layer: usize) -> LightNibbles {
        let y0 = layer * 16;
        let [min, max] = self.low_range[chunk];
        if usize::from(max) <= y0 {
            return LightNibbles::Uniform(15);
        }
        if usize::from(min) >= y0 + 16 {
            return LightNibbles::Uniform(0);
        }
        let mut levels = [0; CELLS];
        sources(self.chunk_lows(chunk), y0, &mut levels);
        nibbles(&levels)
    }
}

/// The sky light sources of a section whose bottom row is grid row `y0`: 15 at and above each
/// column's lowest source (`lows`, `x + z * 16`), else 0.
fn sources(lows: &[u16; 256], y0: usize, levels: &mut [u8; CELLS]) {
    for (y, row) in levels.as_chunks_mut::<256>().0.iter_mut().enumerate() {
        let y = (y0 + y) as u16;
        for (level, &low) in row.iter_mut().zip(lows) {
            *level = if y >= low { 15 } else { 0 };
        }
    }
}

/// The layer of the levels of a section: one value if all cells hold it.
fn nibbles(levels: &[u8; CELLS]) -> LightNibbles {
    let first = levels[0];
    let uniform = u64::from_le_bytes([first; 8]);
    let (words, _) = levels.as_chunks::<8>();
    if words.iter().all(|w| u64::from_le_bytes(*w) == uniform) {
        return LightNibbles::Uniform(first);
    }
    let mut bytes = [0u8; NIBBLE_BYTES];
    for (out, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        // Each pair of levels (at most 15 each) into one byte, then the four bytes of the
        // pairs together.
        let levels = u64::from_le_bytes(*word);
        let pairs = (levels | (levels >> 4)) & 0x00FF_00FF_00FF_00FF;
        let pairs = (pairs | (pairs >> 8)) & 0x0000_FFFF_0000_FFFF;
        *out = ((pairs | (pairs >> 16)) as u32).to_le_bytes();
    }
    LightNibbles::Data(Arc::new(bytes))
}

impl std::fmt::Debug for Grid<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Grid")
            .field("size", &self.size)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// Per chunk of a square of `size` chunks: whether it keeps light in its layers below and above
/// the world, a bottom (top) section with blocks in its 3 × 3 chunk area (Vanilla keeps light
/// data for sections within one section of a non-empty one). Missing chunks count as empty;
/// chunks outside the square as filled, so light can pass the border layers of the square's
/// outer chunks (each chunk drops the layers it does not keep when it is lit itself).
fn border_storage(chunks: &[Option<&Chunk>], size: usize) -> Vec<[bool; 2]> {
    let filled: Vec<[bool; 2]> = chunks
        .iter()
        .map(|chunk| {
            chunk.map_or([false; 2], |c| {
                let count = c.section_count();
                [
                    count > 0 && !c.section_blocks(0).is_empty(),
                    count > 0 && !c.section_blocks(count - 1).is_empty(),
                ]
            })
        })
        .collect();
    (0..chunks.len())
        .map(|i| {
            let (x, z) = ((i % size).cast_signed(), (i / size).cast_signed());
            let mut store = [false; 2];
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let (nx, nz) = (x + dx, z + dz);
                    if (0..size.cast_signed()).contains(&nx)
                        && (0..size.cast_signed()).contains(&nz)
                    {
                        let f = filled[nz.cast_unsigned() * size + nx.cast_unsigned()];
                        store[0] |= f[0];
                        store[1] |= f[1];
                    } else {
                        store = [true; 2];
                    }
                }
            }
            store
        })
        .collect()
}

/// Whether light can get from the bottom row of the world into the layer below it: a cell
/// there that lets light through or emits it.
fn bottom_open(chunk: &Chunk) -> bool {
    if chunk.section_count() == 0 {
        return false;
    }
    let section = chunk.section_blocks(0);
    let passes = |state: u16| LightFacts::opacity(state) < 15 || LightFacts::light(state).0 > 0;
    if let Some(state) = section.single() {
        return passes(state);
    }
    (0..16).any(|z| (0..16).any(|x| passes(section.block(x, 0, z))))
}
