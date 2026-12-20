//! Built-in light engine: the `light-engine` slot with a breadth-first propagation that
//! reproduces Vanilla's final light levels.
//!
//! Light is the maximum over all sources of the source level minus the opacity along the
//! path, where a step into a block costs `max(1, dampening)` and faces closed by both blocks'
//! occlusion shapes stop it (Vanilla's `LightEngine`). Sky light sources are the cells at and
//! above each column's lowest sky source (`ChunkSkyLightSources`). Because light travels at
//! most 15 blocks, everything a chunk's sources reach lies within its 3 × 3 chunk area, and
//! everything that reaches a chunk comes from sources within its 5 × 5 area:
//!
//! - initial light propagates one chunk's own sources through its 3 × 3 area; results of
//!   different chunks combine by maximum, so neighbouring chunks light in parallel;
//! - after block changes, only the cells a change can reach are reset and propagated again
//!   from the sources among them and the light around them (`update`), with the same result as
//!   recomputing the 3 × 3 area around the changed chunk from all sources of its 5 × 5 area
//!   ([`BfsLightEngine::relight_area`], the reference).
//!
//! Levels are processed from 15 down in buckets, so every cell is finalised once.
//!
//! Like Vanilla, light also lives in the light sections below and above the world (layers 0 and
//! `sections + 1`), where a chunk keeps them: when a section next to them, also in a
//! neighbouring chunk, holds blocks (`LayerLightSectionStorage`). Their cells are air; a column
//! open down to the bottom of the world has sky light sources below it as well
//! (`ChunkSkyLightSources`: lowest source at negative infinity).
//!
//! Sections Vanilla keeps no light data for inside the world (none of the 27 sections around
//! them holds a block: huge empty areas far from any block) need no rule of their own. Vanilla
//! does not propagate into them, reads their sky light as the bottom row of the next data above
//! (15 above all data) and copies light leaving such a column at a section edge into the data
//! of the neighbour below (`SkyLightEngine.propagateFromEmptySections`). Every path of light
//! within 15 steps of such a section stays in air of the 3 × 3 chunk area whose columns are
//! sky sources in every row or in none, so these rules give the same levels as plain
//! propagation, cell by cell (the light sweep's sky platforms check it). Each chunk keeps the
//! layers Vanilla keeps (`kept`), so the chunk and light packets carry the same layers.
#![forbid(unsafe_code)]
#![allow(
    clippy::cast_possible_truncation,
    reason = "cell and section indices of a light region fit their packed u32 form"
)]

mod facts;
mod grid;
mod kept;
mod update;

use hybrid_base::jcast;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};

use hybrid_base::scratch::ScratchPool;
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::light::{ChunkLight, LightNibbles};
use hybrid_chunk::slots::{LightEngine, LightEngineProvider, Neighbours, WorldInfo};
use hybrid_chunk::{Chunk, ProtoChunk};

use crate::facts::LightFacts;
use crate::grid::{Grid, GridBuffers, Kept};

/// The built-in light engine of one world.
#[derive(Debug)]
pub struct BfsLightEngine {
    has_sky: bool,
    /// The lowest section (from the bottom of the world, -1 below it) the world has held light
    /// data for since it started (`SkyLightSectionStorage.currentLowestY`, per world): sky
    /// light fills empty sections only down to it.
    lowest_section: AtomicI32,
    /// The light buffers of the jobs, reused from job to job.
    buffers: ScratchPool<GridBuffers>,
}

impl BfsLightEngine {
    /// The engine of a world.
    pub fn new(world: &WorldInfo) -> Self {
        BfsLightEngine {
            has_sky: world.has_sky_light,
            lowest_section: AtomicI32::new(i32::MAX),
            buffers: ScratchPool::default(),
        }
    }

    /// Lowers [`Self::lowest_section`] to the light data the chunks keep: a section with
    /// blocks keeps light in the section below it; with `lit`, light kept below the world
    /// counts as well. Returns the new value.
    fn note_lowest<'c>(&self, chunks: impl Iterator<Item = &'c Chunk>, lit: bool) -> i32 {
        let lowest = chunks
            .filter_map(|chunk| {
                if lit && chunk.light().block().first() != Some(&LightNibbles::Absent) {
                    return Some(-1);
                }
                let filled = (0..chunk.section_count())
                    .position(|index| !chunk.section_blocks(index).is_empty())?;
                Some(jcast::len(filled) - 1)
            })
            .min()
            .unwrap_or(i32::MAX);
        let before = self.lowest_section.fetch_min(lowest, Ordering::Relaxed);
        before.min(lowest)
    }

    /// The highest section with blocks of a chunk about to be lit if a sky layer at or below
    /// it is absent: blocks went above its highest section after its light was initialised.
    fn missing_sky_layers(&self, chunk: &Chunk) -> Option<usize> {
        let top = highest_filled_section(chunk).filter(|_| self.has_sky)?;
        chunk.light().sky()[1..=top + 1]
            .contains(&LightNibbles::Absent)
            .then_some(top)
    }
}

/// Creates the missing sky layers up to the one above section `top` dark: the light computed
/// for them is merged in.
fn fill_missing_sky(chunk: &mut Chunk, top: usize) {
    for layer in &mut chunk.light_mut().sky_mut()[1..=top + 1] {
        if *layer == LightNibbles::Absent {
            *layer = LightNibbles::Uniform(0);
        }
    }
}

/// Provider of [`BfsLightEngine`].
#[derive(Debug, Default)]
pub struct BfsLightEngineProvider;

impl LightEngineProvider for BfsLightEngineProvider {
    fn create(&self, world: &WorldInfo) -> Arc<dyn LightEngine> {
        Arc::new(BfsLightEngine::new(world))
    }
}

impl LightEngine for BfsLightEngine {
    fn initialize_light(&self, targets: &mut [ProtoChunk]) {
        for target in targets {
            let chunk = &mut target.chunk;
            let highest = highest_filled_section(chunk);
            let light = chunk.light_mut();
            // The layers below and above the world start empty and take light from the
            // neighbours; the chunk's own `light_chunks` drops them where it keeps no light.
            for layer in light.block_mut().iter_mut() {
                *layer = LightNibbles::Uniform(0);
            }
            let has_sky = self.has_sky;
            for (index, layer) in light.sky_mut().iter_mut().enumerate() {
                // Light layer `index` is section `index - 1`.
                let below_top = highest.is_some_and(|h| index >= 1 && index - 1 <= h);
                *layer = if has_sky && (below_top || index == 0) {
                    LightNibbles::Uniform(0)
                } else {
                    LightNibbles::Absent
                };
            }
        }
    }

    fn light_chunks(&self, targets: &mut [ProtoChunk], neighbours: &mut Neighbours<'_>) {
        for target in targets {
            let center = target.pos;
            let origin = ChunkPos::new(center.x - 1, center.z - 1);
            // The layers the chunk keeps (its neighbours count once their light started), and
            // those its blocks add to its lit neighbours.
            let kept = kept::kept_layers((0..9).filter_map(|i| {
                let pos = grid_pos(origin, 3, i);
                if pos == center {
                    return Some(&target.chunk);
                }
                neighbours
                    .get(pos)
                    .filter(|c| c.status >= hybrid_chunk::ChunkStatus::InitializeLight)
                    .map(|c| &c.chunk)
            }));
            let added = kept::kept_layers([&target.chunk]);
            // Light the lit neighbours carry into the chunk is missing where its light was
            // initialised after they were lit, and in the sky layers its blocks need that it
            // did not keep when they were lit (a neighbour's features wrote blocks above its
            // highest section since): the step propagates their sources as well.
            let missing_sky = self.missing_sky_layers(&target.chunk);
            let gather = target.chunk.light().gathers_lit_neighbours();
            // An unlit neighbour misses the same layers until its own light step: the light this
            // step brings into them goes back with it (a light step next to it that runs at the
            // same time does not see this chunk lit).
            for i in (0..9).filter(|&i| i != 4) {
                if let Some(chunk) = neighbours.get_mut(grid_pos(origin, 3, i))
                    && chunk.status >= hybrid_chunk::ChunkStatus::InitializeLight
                    && !chunk.light_on
                    && let Some(top) = self.missing_sky_layers(&chunk.chunk)
                {
                    fill_missing_sky(&mut chunk.chunk, top);
                }
            }
            let mut lit = [false; 9];
            let result = {
                let mut chunks = [None; 9];
                // The chunks being generated keep their sky light sources for the light steps
                // of the chunks around them.
                let mut kept = [Kept::Use; 9];
                for (i, slot) in chunks.iter_mut().enumerate() {
                    let pos = grid_pos(origin, 3, i);
                    let proto = if pos == center {
                        Some(&*target)
                    } else {
                        neighbours.get(pos)
                    };
                    if proto.is_some_and(|c| c.status < hybrid_chunk::ChunkStatus::Full) {
                        kept[i] = Kept::Keep;
                    }
                    lit[i] = pos != center && proto.is_some_and(|c| c.light_on);
                    *slot = proto.map(|c| &c.chunk);
                }
                self.note_lowest(chunks.iter().flatten().copied(), false);
                let buffers = self.buffers.take_or(GridBuffers::default);
                let mut grid = Grid::new(3, &chunks, buffers);
                let gather_sky = gather || missing_sky.is_some();
                grid.fill_sky_sources(
                    self.has_sky,
                    |i| i == 4 || (gather_sky && lit[i]),
                    |i| kept[i],
                );
                grid.seed_block_sources(|i| i == 4 || (gather && lit[i]));
                grid.run();
                let light = grid.light();
                self.buffers.give(grid.buffers());
                light
            };
            target.chunk.light_mut().set_gathers_lit_neighbours(false);
            if let Some(top) = missing_sky {
                // Computed here, not copied from the layer above: the merge below fills them.
                fill_missing_sky(&mut target.chunk, top);
            }
            for (i, light) in result.into_iter().enumerate() {
                let Some(light) = light else { continue };
                let pos = grid_pos(origin, 3, i);
                if pos == center {
                    target.chunk.light_mut().merge_max(&light);
                } else if let Some(chunk) = neighbours.get_mut(pos) {
                    chunk.chunk.light_mut().merge_max(&light);
                    if chunk.light_on {
                        kept::fit(chunk.chunk.light_mut(), &added, self.has_sky, false);
                    }
                }
            }
            // The whole 3 × 3 area is known here: the chunk keeps exactly these layers (later
            // merges keep the others absent).
            kept::fit(target.chunk.light_mut(), &kept, self.has_sky, true);
            target.light_on = true;
        }
    }

    /// Light is a function of each state's emission, dampening and occlusion shape and of
    /// which sections are empty, so a change that keeps all of them keeps every light level.
    fn changes_light(&self, old: u16, new: u16) -> bool {
        let air =
            |state| hybrid_chunk::facts::block_flags(state) & hybrid_chunk::facts::AIR != 0;
        let facts = LightFacts::get();
        LightFacts::light(old) != LightFacts::light(new)
            || air(old) != air(new)
            || facts.shape_of(old) != facts.shape_of(new)
    }

    fn release_memory(&self) {
        self.buffers.release();
    }

    fn relight(&self, changes: &[BlockPos], area: &Neighbours<'_>) -> Vec<(ChunkPos, ChunkLight)> {
        let lowest = if self.has_sky {
            let lit = area
                .iter()
                .filter(|chunk| chunk.status >= hybrid_chunk::ChunkStatus::InitializeLight);
            self.note_lowest(lit.map(|chunk| &chunk.chunk), true)
        } else {
            i32::MAX
        };
        update::update(self.has_sky, lowest <= -1, changes, area)
    }
}

impl BfsLightEngine {
    /// Recomputes the light of the chunks within 1 of `center` from all light sources of the
    /// chunks within 2 (`area`), whatever light they hold. The reference [`LightEngine::relight`]
    /// is checked against, and the way to light chunks whose stored light is not trusted.
    pub fn relight_area(&self, center: ChunkPos, area: &mut Neighbours<'_>) {
        self.relight_within(center, 1, area);
    }

    /// [`Self::relight_area`] of `center` alone: the light of the chunk at `center` from the
    /// blocks of its 3 × 3 area (which holds every source that reaches it), the same cell by cell;
    /// the chunks around it stay as they are. Lights stored chunks whose light is not trusted
    /// once, offline (`hybrid convert`).
    pub fn relight_chunk(&self, center: ChunkPos, area: &mut Neighbours<'_>) {
        self.relight_within(center, 0, area);
    }

    /// Recomputes the light of the chunks within `radius` (at most 1) of `center`.
    fn relight_within(&self, center: ChunkPos, radius: i32, area: &mut Neighbours<'_>) {
        let origin = ChunkPos::new(center.x - 2, center.z - 2);
        let result = {
            let mut chunks = [None; 25];
            for (i, slot) in chunks.iter_mut().enumerate() {
                *slot = area.get(grid_pos(origin, 5, i)).map(|c| &c.chunk);
            }
            let buffers = self.buffers.take_or(GridBuffers::default);
            let mut grid = Grid::new(5, &chunks, buffers);
            grid.fill_sky_sources(self.has_sky, |_| true, |_| Kept::Fresh);
            grid.seed_block_sources(|_| true);
            grid.run();
            let store = grid.store.clone();
            let light = grid.light();
            self.buffers.give(grid.buffers());
            (light, store)
        };
        let (result, store) = result;
        for (i, light) in result.into_iter().enumerate() {
            let pos = grid_pos(origin, 5, i);
            if pos.chessboard_distance(center) > radius {
                continue;
            }
            let kept = kept::kept_layers(
                (-1..=1)
                    .flat_map(|dz| (-1..=1).map(move |dx| ChunkPos::new(pos.x + dx, pos.z + dz)))
                    .filter_map(|p| area.get(p))
                    .map(|c| &c.chunk),
            );
            let (Some(light), Some(chunk)) = (light, area.get_mut(pos)) else {
                continue;
            };
            let highest = highest_filled_section(&chunk.chunk);
            let target = chunk.chunk.light_mut();
            let top = target.block().len() - 1;
            // The layers below and above the world: as computed where the chunk keeps light
            // there (empty if no light got there), else absent.
            let border = |index: usize, layer: &LightNibbles| {
                let kept = store[i][usize::from(index != 0)];
                match layer {
                    _ if !kept => LightNibbles::Absent,
                    LightNibbles::Absent => LightNibbles::Uniform(0),
                    layer => layer.clone(),
                }
            };
            for (index, layer) in light.block().iter().enumerate() {
                target.block_mut()[index] = if index == 0 || index == top {
                    border(index, layer)
                } else {
                    layer.clone()
                };
            }
            if self.has_sky {
                for (index, layer) in light.sky().iter().enumerate() {
                    let above_top = index > 0 && highest.is_none_or(|h| index - 1 > h);
                    target.sky_mut()[index] = if index == 0 {
                        border(index, layer)
                    } else if above_top {
                        LightNibbles::Absent
                    } else {
                        layer.clone()
                    };
                }
            }
            kept::fit(target, &kept, self.has_sky, true);
        }
    }
}

/// Position of grid cell `i` (row-major, z then x).
#[inline]
fn grid_pos(origin: ChunkPos, size: i32, i: usize) -> ChunkPos {
    let i = jcast::len(i);
    ChunkPos::new(origin.x + i % size, origin.z + i / size)
}

/// Index of the highest section with a non-air block.
pub(crate) fn highest_filled_section(chunk: &Chunk) -> Option<usize> {
    (0..chunk.section_count()).rposition(|index| !chunk.section_blocks(index).is_empty())
}

/// `ChunkSkyLightSources.findLowestSourceY` of column x/z of a chunk, in cells above the bottom
/// of the world: cells at and above it are sky sources. 0 means the whole column.
pub(crate) fn lowest_source(facts: &LightFacts, chunk: &Chunk, lx: u32, lz: u32) -> usize {
    let Some(top) = highest_filled_section(chunk) else {
        return 0;
    };
    let air = 0u16;
    let mut top_state = air;
    let mut top_y = (top + 1) * 16;
    for index in (0..=top).rev() {
        let section = chunk.section_blocks(index);
        if section.is_empty() {
            top_state = air;
            top_y = index * 16;
            continue;
        }
        for local in (0..16u32).rev() {
            let bottom = section.block(lx, local, lz);
            if facts.edge_occluded(top_state, bottom) {
                return top_y;
            }
            top_state = bottom;
            top_y = index * 16 + local as usize;
        }
    }
    0
}
