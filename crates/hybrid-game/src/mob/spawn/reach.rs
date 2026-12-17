//! `performance.spawning.skip-out-of-reach`: natural spawn attempts that cannot place a mob
//! are left out.
//!
//! An attempt places most mobs only within the despawn distance of a player
//! (`isValidSpawnPostitionForType`), at a height between the bottom of the world and the
//! surface of a column of its chunk, at most a few steps of up to 5 blocks away from the
//! chunk. When no player comes that close to any position the attempts of a chunk can reach
//! (players flying high above the terrain), they fail in Vanilla after drawing their random
//! numbers and looking up their spawn lists; with the rule they are skipped. Only the types
//! that may spawn far from players (animals, ocelots) lose these rare far spawns.

#![allow(
    clippy::cast_possible_truncation,
    reason = "cell coordinates of block positions inside the world"
)]

use super::{Category, SpawnTable};
use hybrid_base::hash::FxHashMap;
use hybrid_base::{ChunkPos, Vec3};
use hybrid_chunk::ProtoChunk;

/// Edge of a cell of the player index: 8 chunks (128 blocks).
const CELL_SHIFT: i32 = 3;
const CELL_BLOCKS: f64 = 128.0;

/// A spawn cell.
type Cell = (i32, i32);

fn cell_of_chunk(chunk: ChunkPos) -> Cell {
    (chunk.x >> CELL_SHIFT, chunk.z >> CELL_SHIFT)
}

/// The distance from `v` to the range `min..=max` (0 inside).
fn axis_gap(v: f64, min: f64, max: f64) -> f64 {
    (min - v).max(v - max).max(0.0)
}

/// Blocks the positions of a category's attempts can lie outside their chunk: 5 per step,
/// at most the larger of 4 and the largest group count of its spawn list `entries`.
pub(super) fn walk_of<'e>(entries: impl Iterator<Item = &'e super::SpawnEntry>) -> i32 {
    entries
        .fold(4, |steps, e| steps.max(e.min).max(e.max))
        .saturating_mul(5)
}

/// The players of a tick by cell, for [`ReachMemo`].
#[derive(Debug, Default)]
pub(super) struct ReachIndex {
    cells: FxHashMap<Cell, Vec<Vec3>>,
    /// Horizontal blocks from a chunk within which players count: the largest despawn
    /// distance plus the walk.
    range: f64,
    /// The walk of the table's categories ([`walk_of`]), the largest.
    walk: f64,
    /// Whether the rule is on this tick.
    pub on: bool,
}

impl ReachIndex {
    /// The tick's players; `on` = the rule is on.
    pub(super) fn update(
        &mut self,
        on: bool,
        players: impl Iterator<Item = Vec3>,
        table: &SpawnTable,
        despawn: impl Fn(Category) -> i32,
    ) {
        self.cells.clear();
        self.on = on;
        if !on {
            return;
        }
        let walk = Category::ALL
            .into_iter()
            .map(|c| table.walk(c))
            .max()
            .unwrap_or(0);
        let despawn = Category::ALL.into_iter().map(despawn).max().unwrap_or(0);
        self.walk = f64::from(walk);
        self.range = f64::from(despawn) + self.walk;
        for p in players {
            let cell = (
                (p.x.floor() as i32) >> (4 + CELL_SHIFT),
                (p.z.floor() as i32) >> (4 + CELL_SHIFT),
            );
            self.cells.entry(cell).or_default().push(p);
        }
    }
}

/// A round's memo of the players near each cell (the world's round, or a tile's).
#[derive(Debug, Default)]
pub(super) struct ReachMemo {
    near: FxHashMap<Cell, Vec<Vec3>>,
}

impl ReachMemo {
    /// Gathers, for the cells of `chunks`, the players that may be in reach of them; the
    /// cells of the last tick are forgotten. Nothing while the rule is off.
    pub(super) fn prepare(&mut self, index: &ReachIndex, chunks: &[ChunkPos]) {
        self.near.clear();
        if !index.on {
            return;
        }
        let r = (index.range / CELL_BLOCKS).ceil() as i32;
        for &chunk in chunks {
            let cell = cell_of_chunk(chunk);
            if self.near.contains_key(&cell) {
                continue;
            }
            let (x0, z0) = (
                f64::from(cell.0) * CELL_BLOCKS,
                f64::from(cell.1) * CELL_BLOCKS,
            );
            let mut out = Vec::new();
            for dx in -r..=r {
                for dz in -r..=r {
                    let Some(players) = index.cells.get(&(cell.0 + dx, cell.1 + dz)) else {
                        continue;
                    };
                    out.extend(players.iter().copied().filter(|p| {
                        axis_gap(p.x, x0, x0 + CELL_BLOCKS) <= index.range
                            && axis_gap(p.z, z0, z0 + CELL_BLOCKS) <= index.range
                    }));
                }
            }
            self.near.insert(cell, out);
        }
    }

    /// The categories (bit [`Category::index`]) whose attempts in `chunk` cannot place a
    /// mob: no player within the category's despawn distance of any position they reach.
    /// None while the rule is off or for a chunk [`Self::prepare`] did not see.
    pub(super) fn unreachable(
        &self,
        index: &ReachIndex,
        despawn: impl Fn(Category) -> i32,
        chunk: ChunkPos,
        here: Option<&ProtoChunk>,
        min_y: i32,
    ) -> u8 {
        if !index.on {
            return 0;
        }
        let Some(near) = self.near.get(&cell_of_chunk(chunk)) else {
            return 0;
        };
        // The highest start: the top of the highest section with blocks (`WORLD_SURFACE`
        // lies below it); without a chunk an attempt ends at its start.
        let max_y = here.map_or(min_y, |c| {
            c.chunk
                .top_non_air_section()
                .map_or(min_y, |i| min_y + 16 * (i as i32 + 1))
        });
        let (min_y, max_y) = (f64::from(min_y), f64::from(max_y));
        let (x, z) = (f64::from(chunk.x) * 16.0, f64::from(chunk.z) * 16.0);
        let walk = index.walk;
        let distance = near
            .iter()
            .map(|p| {
                let dx = axis_gap(p.x, x - walk, x + 16.0 + walk);
                let dy = axis_gap(p.y, min_y, max_y);
                let dz = axis_gap(p.z, z - walk, z + 16.0 + walk);
                dx * dx + dy * dy + dz * dz
            })
            .fold(f64::INFINITY, f64::min);
        Category::ALL.into_iter().fold(0, |mask, c| {
            let d = f64::from(despawn(c));
            if distance > d * d {
                mask | 1 << c.index()
            } else {
                mask
            }
        })
    }
}
