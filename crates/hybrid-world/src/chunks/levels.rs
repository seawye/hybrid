//! Tickets and chunk levels (Vanilla's `DistanceManager` and `ChunkLevel`).
//!
//! A ticket of level `L` at a chunk gives every chunk at Chebyshev distance `d` the level
//! `L + d`; a chunk's level is the lowest one any ticket gives it. Levels up to 33 mean a full
//! chunk, 34 to 44 a generation status (the pyramid around full chunks), above 44 the chunk is
//! not needed. Tickets reach only up to [`MAX_TICKET_LEVEL`]: what the game reads (full chunks
//! and the ring around them that light needs). Levels 35 to 44 come only from generation
//! tickets the scheduler places at chunks that really must be generated (#47 D3), so already
//! generated terrain keeps no pyramid in memory. Each chunk keeps a histogram of the levels its tickets give it, so adding or
//! removing a ticket costs one update per chunk in its reach and never rescans other tickets.
//!
//! A ticket may have another shape than Vanilla's square ([`TicketShape`]): a [`TicketArea`]
//! gives precomputed levels that also rise by at most one from a chunk to any of its eight
//! neighbours, so every rule Vanilla derives from the square (an entity ticking chunk has full
//! chunks two around it, a block ticking chunk one around it) holds for it as well.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "chunk levels and distances are small (below 64) and fit u8"
)]

use std::collections::VecDeque;
use std::sync::Arc;

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_chunk::ChunkStatus;
use hybrid_chunk::slots::RADIUS_AROUND_FULL;

/// Level of a full chunk (`ChunkLevel.FULL_CHUNK_LEVEL`).
pub const FULL_LEVEL: u8 = 33;
/// Highest level of a loaded chunk (`ChunkLevel.MAX_LEVEL`).
pub const MAX_LEVEL: u8 = FULL_LEVEL + RADIUS_AROUND_FULL as u8;
/// Highest level a ticket gives (`FULL_LEVEL + 1`): full chunks and the ring of chunks around
/// them that light reads. Everything above exists only to generate missing chunks.
pub const MAX_TICKET_LEVEL: u8 = FULL_LEVEL + 1;
/// The level of chunks no ticket reaches.
pub const UNLOADED: u8 = MAX_LEVEL + 1;

/// The status a chunk of this level must reach; `None` if it is not needed.
pub fn required_status(level: u8) -> Option<ChunkStatus> {
    match level {
        0..=FULL_LEVEL => Some(ChunkStatus::Full),
        _ => ChunkStatus::around_full(u32::from(level - FULL_LEVEL)),
    }
}

/// A level change of one chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelChange {
    /// The chunk.
    pub pos: ChunkPos,
    /// Level before.
    pub old: u8,
    /// Level after.
    pub new: u8,
}

/// Level of block ticking chunks (`ChunkLevel.byStatus(BLOCK_TICKING)`).
pub const BLOCK_TICKING_LEVEL: u8 = 32;
/// Level of entity ticking chunks (`ChunkLevel.byStatus(ENTITY_TICKING)`).
pub const ENTITY_TICKING_LEVEL: u8 = 31;

/// The area a ticket gives levels to.
#[derive(Clone, Debug, Default)]
pub enum TicketShape {
    /// Vanilla's square: a chunk at Chebyshev distance `d` gets `level + d`.
    #[default]
    Square,
    /// A chunk at offset `(dx, dz)` gets `level` plus the area's offset there.
    Area(Arc<TicketArea>),
}

impl TicketShape {
    /// The level this ticket of `level` gives the chunk at offset `(dx, dz)` from its centre,
    /// [`UNLOADED`] if none.
    #[inline]
    pub fn given(&self, level: u8, dx: i32, dz: i32) -> u8 {
        match self {
            TicketShape::Square => {
                let d = dx.unsigned_abs().max(dz.unsigned_abs());
                if d >= u32::from(UNLOADED - level.min(UNLOADED)) {
                    UNLOADED
                } else {
                    level + d as u8
                }
            }
            TicketShape::Area(area) => area.offset(dx, dz).map_or(UNLOADED, |offset| {
                level.saturating_add(offset).min(UNLOADED)
            }),
        }
    }

    /// The Chebyshev distance beyond which this ticket of `level` gives no level up to `max`.
    pub fn reach(&self, level: u8, max: u8) -> i32 {
        match self {
            TicketShape::Square => i32::from(max.saturating_sub(level)),
            // Outside the core the level rises by one per Chebyshev step from it.
            TicketShape::Area(area) => {
                let beyond = (max + area.full_level).saturating_sub(FULL_LEVEL + level);
                (area.full_radius + i32::from(beyond)).min(area.radius)
            }
        }
    }
}

/// The levels of a ticket shaped like a player's view (`performance.chunks.full-ring-shape =
/// "circle"`): the chunks a client with the view distance sees (`ChunkTrackingView`, a circle
/// instead of the square), grown by some rings, together with Vanilla's square of the chunks
/// that tick (the simulation distance plus the two rings of full chunks entity ticking needs),
/// are exactly the full chunks of a ticket at [`TicketArea::full_level`]. Outside, the level rises by one per Chebyshev step from that
/// core like around a square ticket; inside, it falls by one per step away from the core's
/// edge. So from any chunk to a neighbour the level changes by at most one.
#[derive(Debug, PartialEq, Eq)]
pub struct TicketArea {
    /// Offsets are known up to this Chebyshev distance; beyond it they exceed [`MAX_LEVEL`].
    radius: i32,
    /// The offset of every chunk within `radius`, row by row (`z`, then `x`).
    offsets: Box<[u8]>,
    /// The ticket level whose full chunks are the core.
    full_level: u8,
    /// The largest Chebyshev distance of a core chunk.
    full_radius: i32,
}

impl TicketArea {
    /// The area of a client view of `distance` chunks (`ChunkTrackingView.isWithinDistance`
    /// with the outer chunks next to the view border) grown by `rings` chunks, joined with the
    /// square of Vanilla's full chunks around the entity ticking chunks within Chebyshev
    /// distance `ticking`, so that every chunk Vanilla ticks has the same ticking level here.
    pub fn view(distance: i32, rings: i32, ticking: i32) -> TicketArea {
        let distance = i64::from(distance.clamp(1, 32));
        let buffer = 2 + rings.clamp(0, 8);
        let square = ticking.clamp(0, 32) + 2;
        let in_core = |x: i32, z: i32| {
            let dx = i64::from((x.abs() - buffer).max(0));
            let dz = i64::from((z.abs() - buffer).max(0));
            dx * dx + dz * dz < distance * distance || x.abs().max(z.abs()) <= square
        };
        let full_radius = (0..=64).find(|&r| !in_core(r + 1, 0)).unwrap_or(64);
        let radius = full_radius + i32::from(MAX_LEVEL - FULL_LEVEL);
        // One ring more than the table, so the core's edge is found inside it.
        let grid = radius + 1;
        let side = (2 * grid + 1) as usize;
        let index = |x: i32, z: i32| ((z + grid) as usize) * side + (x + grid) as usize;
        let core: Vec<bool> = (-grid..=grid)
            .flat_map(|z| (-grid..=grid).map(move |x| (x, z)))
            .map(|(x, z)| in_core(x, z))
            .collect();
        // Chebyshev distances to the core chunks (`true`) or to the chunks outside it.
        let distance_to = |to_core: bool| {
            let mut dist = vec![u8::MAX; side * side];
            let mut queue = VecDeque::new();
            for (i, &c) in core.iter().enumerate() {
                if c == to_core {
                    dist[i] = 0;
                    queue.push_back(i);
                }
            }
            while let Some(i) = queue.pop_front() {
                let at = |n: usize| i32::try_from(n).unwrap_or(i32::MAX) - grid;
                let (x, z) = (at(i % side), at(i / side));
                for (nx, nz) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (x + a, z + b))) {
                    if nx.abs() > grid || nz.abs() > grid {
                        continue;
                    }
                    let n = index(nx, nz);
                    if dist[n] == u8::MAX {
                        dist[n] = dist[i].saturating_add(1);
                        queue.push_back(n);
                    }
                }
            }
            dist
        };
        let to_core = distance_to(true);
        let to_outside = distance_to(false);
        // Level relative to full: 0 at the core's edge, below inside, above outside.
        let relative = |x: i32, z: i32| {
            let i = index(x, z);
            if core[i] {
                1 - i32::from(to_outside[i])
            } else {
                i32::from(to_core[i])
            }
        };
        let lowest = relative(0, 0);
        let offsets = (-radius..=radius)
            .flat_map(|z| (-radius..=radius).map(move |x| (x, z)))
            .map(|(x, z)| u8::try_from(relative(x, z) - lowest).unwrap_or(u8::MAX))
            .collect();
        TicketArea {
            radius,
            offsets,
            full_level: u8::try_from(i32::from(FULL_LEVEL) + lowest).unwrap_or(0),
            full_radius,
        }
    }

    /// The offset of the chunk at `(dx, dz)` from the centre; `None` beyond the area's
    /// radius.
    #[inline]
    pub fn offset(&self, dx: i32, dz: i32) -> Option<u8> {
        if dx.abs() > self.radius || dz.abs() > self.radius {
            return None;
        }
        let side = 2 * self.radius + 1;
        self.offsets
            .get(((dz + self.radius) * side + dx + self.radius) as usize)
            .copied()
    }

    /// The ticket level at which the core is exactly the full chunks.
    pub fn full_level(&self) -> u8 {
        self.full_level
    }

    /// The largest Chebyshev distance of a full chunk from the centre.
    pub fn full_radius(&self) -> i32 {
        self.full_radius
    }
}

/// The ticket levels of one world.
#[derive(Debug)]
pub struct TicketLevels {
    /// The chunks some ticket reaches, by region of [`REGION_SIDE`] x [`REGION_SIDE`]
    /// chunks: a ticket's square is a few regions, read and written row by row.
    counts: FxHashMap<(i32, i32), Region>,
    /// Levels above this are not tracked (they read as [`UNLOADED`]).
    max: u8,
}

/// Chunks per side of a [`Region`] (a power of two).
const REGION_SIDE: i32 = 16;

/// The counts of the chunks of one region, with the number of chunks some ticket reaches; a
/// region without any is dropped.
#[derive(Debug)]
struct Region {
    cells: Box<[Counts]>,
    used: u32,
}

impl Region {
    fn new() -> Self {
        Region {
            cells: (0..REGION_SIDE * REGION_SIDE)
                .map(|_| Counts::EMPTY)
                .collect(),
            used: 0,
        }
    }
}

/// The region of a chunk and its index there.
#[inline]
fn region_of(pos: ChunkPos) -> ((i32, i32), usize) {
    let (x, z) = (pos.x & (REGION_SIDE - 1), pos.z & (REGION_SIDE - 1));
    (
        (
            pos.x >> REGION_SIDE.trailing_zeros(),
            pos.z >> REGION_SIDE.trailing_zeros(),
        ),
        (z * REGION_SIDE + x) as usize,
    )
}

/// How many tickets give a chunk each level, with a bit per level that has any.
#[derive(Debug)]
struct Counts {
    present: u64,
    counts: [u16; UNLOADED as usize],
}

impl Counts {
    const EMPTY: Counts = Counts {
        present: 0,
        counts: [0; UNLOADED as usize],
    };

    #[inline]
    fn lowest(&self) -> u8 {
        if self.present == 0 {
            UNLOADED
        } else {
            self.present.trailing_zeros() as u8
        }
    }
}

impl Default for TicketLevels {
    fn default() -> Self {
        TicketLevels::with_max(MAX_LEVEL)
    }
}

impl TicketLevels {
    pub(super) fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }

    /// Gives back the room of chunks that have no ticket any more.
    pub fn shrink_to_fit(&mut self) {
        self.counts.shrink_to_fit();
    }

    /// Levels that track only chunks up to `max` (at most [`MAX_LEVEL`]): the simulation
    /// distance needs levels up to [`BLOCK_TICKING_LEVEL`].
    pub fn with_max(max: u8) -> Self {
        TicketLevels {
            counts: FxHashMap::default(),
            max: max.min(MAX_LEVEL),
        }
    }

    /// Every tracked chunk with its level.
    pub fn iter(&self) -> impl Iterator<Item = (ChunkPos, u8)> + '_ {
        self.counts.iter().flat_map(|(&(rx, rz), region)| {
            region
                .cells
                .iter()
                .zip(0..)
                .filter_map(move |(counts, i): (&Counts, i32)| {
                    let pos = ChunkPos::new(
                        rx * REGION_SIDE + i % REGION_SIDE,
                        rz * REGION_SIDE + i / REGION_SIDE,
                    );
                    (counts.present != 0).then(|| (pos, counts.lowest()))
                })
        })
    }

    /// The level of a chunk.
    #[inline]
    pub fn level(&self, pos: ChunkPos) -> u8 {
        let (region, index) = region_of(pos);
        self.counts
            .get(&region)
            .map_or(UNLOADED, |r| r.cells[index].lowest())
    }

    /// Adds a ticket of `level` at `pos`.
    pub fn add(
        &mut self,
        pos: ChunkPos,
        level: u8,
        shape: &TicketShape,
        changes: &mut Vec<LevelChange>,
    ) {
        self.apply(None, Some(pos), level, shape, changes);
    }

    /// Removes a ticket of `level` and `shape` at `pos` that was added before.
    pub fn remove(
        &mut self,
        pos: ChunkPos,
        level: u8,
        shape: &TicketShape,
        changes: &mut Vec<LevelChange>,
    ) {
        self.apply(Some(pos), None, level, shape, changes);
    }

    /// Moves a ticket of `level` that was added before from `from` to `to`: the same result
    /// as removing and adding it, but only chunks whose given level changes are touched (for
    /// a move by one chunk the leaving and entering edges and the half of the square that
    /// gets closer or further).
    pub fn shift(
        &mut self,
        from: ChunkPos,
        to: ChunkPos,
        level: u8,
        shape: &TicketShape,
        changes: &mut Vec<LevelChange>,
    ) {
        self.apply(Some(from), Some(to), level, shape, changes);
    }

    fn apply(
        &mut self,
        from: Option<ChunkPos>,
        to: Option<ChunkPos>,
        level: u8,
        shape: &TicketShape,
        changes: &mut Vec<LevelChange>,
    ) {
        if level > self.max || from == to {
            return;
        }
        let reach = shape.reach(level, self.max);
        if let (Some(a), Some(b)) = (from, to)
            && (a.x.abs_diff(b.x) > 2 * reach.cast_unsigned()
                || a.z.abs_diff(b.z) > 2 * reach.cast_unsigned())
        {
            // The squares do not overlap: sweeping their bounding box would only waste time.
            self.sweep(Some(a), None, level, shape, reach, changes);
            self.sweep(None, Some(b), level, shape, reach, changes);
        } else {
            self.sweep(from, to, level, shape, reach, changes);
        }
    }

    /// Takes the ticket's contribution at `from` away and gives it at `to`, chunk by chunk
    /// over the bounding box of both squares.
    fn sweep(
        &mut self,
        from: Option<ChunkPos>,
        to: Option<ChunkPos>,
        level: u8,
        shape: &TicketShape,
        reach: i32,
        changes: &mut Vec<LevelChange>,
    ) {
        let (lo, hi) = match (from, to) {
            (Some(a), Some(b)) => ((a.x.min(b.x), a.z.min(b.z)), (a.x.max(b.x), a.z.max(b.z))),
            (Some(c), None) | (None, Some(c)) => ((c.x, c.z), (c.x, c.z)),
            (None, None) => return,
        };
        let max = self.max;
        let given = |center: Option<ChunkPos>, x: i32, z: i32| match center {
            Some(c) => match shape.given(level, x - c.x, z - c.z) {
                given if given > max => UNLOADED,
                given => given,
            },
            None => UNLOADED,
        };
        for z in lo.1 - reach..=hi.1 + reach {
            for x in lo.0 - reach..=hi.0 + reach {
                let old = given(from, x, z);
                let new = given(to, x, z);
                if old != new {
                    self.update(ChunkPos::new(x, z), old, new, changes);
                }
            }
        }
    }

    /// One ticket gives `pos` the level `new` instead of `old` ([`UNLOADED`]: none).
    #[inline]
    fn update(&mut self, pos: ChunkPos, old: u8, new: u8, changes: &mut Vec<LevelChange>) {
        let (key, index) = region_of(pos);
        let region = if new == UNLOADED {
            match self.counts.get_mut(&key) {
                Some(region) => region,
                None => return,
            }
        } else {
            self.counts.entry(key).or_insert_with(Region::new)
        };
        let counts = &mut region.cells[index];
        if counts.present == 0 && new == UNLOADED {
            return;
        }
        let before = counts.lowest();
        if old != UNLOADED {
            let count = &mut counts.counts[usize::from(old)];
            *count = count.saturating_sub(1);
            if *count == 0 {
                counts.present &= !(1 << old);
            }
        }
        if new != UNLOADED {
            let count = &mut counts.counts[usize::from(new)];
            *count = count.saturating_add(1);
            counts.present |= 1 << new;
        }
        let after = counts.lowest();
        if before == UNLOADED && after != UNLOADED {
            region.used += 1;
        } else if before != UNLOADED && after == UNLOADED {
            region.used -= 1;
            if region.used == 0 {
                self.counts.remove(&key);
            }
        }
        if after != before {
            changes.push(LevelChange {
                pos,
                old: before,
                new: after,
            });
        }
    }
}

/// The level of the generation ticket of a chunk with this ticket level: the pyramid of a
/// full chunk (or of the ring around full chunks); `None` above [`MAX_TICKET_LEVEL`].
pub(super) fn generation_ticket_level(ticket: u8) -> Option<u8> {
    (ticket <= MAX_TICKET_LEVEL).then_some(ticket.max(FULL_LEVEL))
}

/// The visibility of a full chunk at `level`.
pub(super) fn visibility_of_level(level: u8) -> super::Visibility {
    if level <= ENTITY_TICKING_LEVEL {
        super::Visibility::Ticking
    } else if level <= FULL_LEVEL {
        super::Visibility::Tracked
    } else {
        super::Visibility::Hidden
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_base::jcast;

    #[test]
    fn levels_follow_tickets() {
        let mut levels = TicketLevels::default();
        let mut changes = Vec::new();
        levels.add(ChunkPos::new(0, 0), 31, &TicketShape::Square, &mut changes);
        assert_eq!(changes.len(), 27 * 27);
        assert_eq!(levels.level(ChunkPos::new(2, -1)), 33);
        levels.add(ChunkPos::new(1, 0), 30, &TicketShape::Square, &mut changes);
        assert_eq!(levels.level(ChunkPos::new(2, -1)), 31);
        changes.clear();
        levels.remove(ChunkPos::new(1, 0), 30, &TicketShape::Square, &mut changes);
        assert_eq!(levels.level(ChunkPos::new(2, -1)), 33);
        levels.remove(ChunkPos::new(0, 0), 31, &TicketShape::Square, &mut changes);
        assert_eq!(levels.level(ChunkPos::new(0, 0)), UNLOADED);
        assert!(levels.counts.is_empty());
        assert_eq!(required_status(34), Some(ChunkStatus::InitializeLight));
        assert_eq!(required_status(45), None);
    }

    /// Random adds, removes and moves (by one chunk, a few chunks and far) of square and
    /// view-shaped tickets give the same levels as computing them from scratch, and the
    /// reported changes are exactly the chunks whose level changed.
    #[test]
    fn moves_equal_full_recompute() {
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = move |bound: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            jcast::l2i((seed % u64::from(bound)).cast_signed())
        };
        let area = TicketShape::Area(Arc::new(TicketArea::view(3, 0, 0)));
        for max in [MAX_LEVEL, MAX_TICKET_LEVEL, BLOCK_TICKING_LEVEL] {
            let mut levels = TicketLevels::with_max(max);
            let mut tickets: Vec<(ChunkPos, u8, TicketShape)> = Vec::new();
            let mut changes = Vec::new();
            for _ in 0..600 {
                let before = expected(&tickets, max);
                changes.clear();
                match next(4) {
                    0 | 1 if !tickets.is_empty() => {
                        let i = jcast::index(next(tickets.len() as u32));
                        let (from, level, shape) = tickets[i].clone();
                        let step = [1, 1, 1, 3, 60][jcast::index(next(5))];
                        let to = ChunkPos::new(
                            from.x + next(2 * step + 1) - step.cast_signed(),
                            from.z + next(2 * step + 1) - step.cast_signed(),
                        );
                        levels.shift(from, to, level, &shape, &mut changes);
                        tickets[i].0 = to;
                    }
                    2 if !tickets.is_empty() => {
                        let (pos, level, shape) =
                            tickets.swap_remove(jcast::index(next(tickets.len() as u32)));
                        levels.remove(pos, level, &shape, &mut changes);
                    }
                    _ => {
                        let pos = ChunkPos::new(next(40) - 20, next(40) - 20);
                        let level = 18 + next(30) as u8;
                        let shape = if next(3) == 0 {
                            area.clone()
                        } else {
                            TicketShape::Square
                        };
                        let level = match &shape {
                            TicketShape::Area(a) => a.full_level() + next(3) as u8,
                            TicketShape::Square => level,
                        };
                        levels.add(pos, level, &shape, &mut changes);
                        tickets.push((pos, level, shape));
                    }
                }
                let after = expected(&tickets, max);
                let mut want: Vec<LevelChange> = before
                    .keys()
                    .chain(after.keys())
                    .filter_map(|&pos| {
                        let old = before.get(&pos).copied().unwrap_or(UNLOADED);
                        let new = after.get(&pos).copied().unwrap_or(UNLOADED);
                        (old != new).then_some(LevelChange { pos, old, new })
                    })
                    .collect();
                want.sort_by_key(|c| (c.pos.x, c.pos.z));
                want.dedup();
                changes.sort_by_key(|c| (c.pos.x, c.pos.z));
                assert_eq!(changes, want);
                let mut got: Vec<(ChunkPos, u8)> = levels.iter().collect();
                got.sort_by_key(|&(pos, _)| (pos.x, pos.z));
                let mut all: Vec<(ChunkPos, u8)> = after.into_iter().collect();
                all.sort_by_key(|&(pos, _)| (pos.x, pos.z));
                assert_eq!(got, all);
            }
        }
    }

    /// Levels from scratch: the lowest level any ticket gives (`level + distance` for a
    /// square, `level + offset` for an area), up to `max`.
    fn expected(tickets: &[(ChunkPos, u8, TicketShape)], max: u8) -> FxHashMap<ChunkPos, u8> {
        let mut out = FxHashMap::default();
        for (c, level, shape) in tickets {
            let level = *level;
            if level > max {
                continue;
            }
            let reach = shape.reach(level, max);
            for z in c.z - reach..=c.z + reach {
                for x in c.x - reach..=c.x + reach {
                    let given = match shape {
                        TicketShape::Square => {
                            u32::from(level) + c.x.abs_diff(x).max(c.z.abs_diff(z))
                        }
                        TicketShape::Area(a) => a
                            .offset(x - c.x, z - c.z)
                            .map_or(u32::MAX, |o| u32::from(level) + u32::from(o)),
                    };
                    if given > u32::from(max) {
                        continue;
                    }
                    let entry = out.entry(ChunkPos::new(x, z)).or_insert(UNLOADED);
                    *entry = (*entry).min(given as u8);
                }
            }
        }
        out
    }

    /// `ChunkTrackingView.isWithinDistance` with the outer chunks next to the view border.
    fn client_sees(distance: i32, dx: i32, dz: i32) -> bool {
        let x = i64::from((dx.abs() - 2).max(0));
        let z = i64::from((dz.abs() - 2).max(0));
        x * x + z * z < i64::from(distance) * i64::from(distance)
    }

    /// A view-shaped ticket at its full level makes exactly the chunks a client sees full
    /// (grown by `rings`), not the square's corners, and only chunks next to full ones are lit.
    #[test]
    fn view_area_is_the_client_view() {
        for distance in 2..=32 {
            for rings in 0..=1 {
                let area = TicketArea::view(distance, rings, 0);
                let shape = TicketShape::Area(Arc::new(TicketArea::view(distance, rings, 0)));
                let reach = distance + 20;
                let grown = |dx: i32, dz: i32| {
                    (-rings..=rings)
                        .any(|a| (-rings..=rings).any(|b| client_sees(distance, dx + a, dz + b)))
                };
                let mut full = 0;
                for dz in -reach..=reach {
                    for dx in -reach..=reach {
                        let level = shape.given(area.full_level(), dx, dz);
                        assert_eq!(
                            level <= FULL_LEVEL,
                            grown(dx, dz),
                            "{distance} {rings} {dx} {dz}"
                        );
                        if level <= FULL_LEVEL {
                            full += 1;
                            assert!(dx.abs().max(dz.abs()) <= area.full_radius());
                        }
                        let lit = (-1..=1).any(|a| (-1..=1).any(|b| grown(dx + a, dz + b)));
                        assert_eq!(
                            level <= MAX_TICKET_LEVEL,
                            lit,
                            "{distance} {rings} {dx} {dz}"
                        );
                    }
                }
                let square = (2 * distance + 5) * (2 * distance + 5);
                if rings == 0 {
                    assert!(full < square, "{distance}: {full} of {square}");
                }
            }
        }
        // View distance 10: 473 of Vanilla's 625 full chunks.
        let area = TicketArea::view(10, 0, 0);
        let full = (-12..=12)
            .flat_map(|z| (-12..=12).map(move |x| (x, z)))
            .filter(|&(x, z)| {
                area.offset(x, z)
                    .is_some_and(|o| area.full_level() + o <= FULL_LEVEL)
            })
            .count();
        assert_eq!(full, 473);
    }

    /// From any chunk to one of its eight neighbours a view-shaped ticket's level changes by
    /// at most one, like a square's: so a chunk at entity ticking level has full chunks two
    /// around it and one at block ticking level one around it, and an entity or a block
    /// change at the edge of the ticking chunks never reaches a chunk that is not loaded.
    #[test]
    fn view_area_levels_step_by_one() {
        let cases =
            (2..=32).flat_map(|d| (0..=1).flat_map(move |r| [0, d / 2, d].map(move |t| (d, r, t))));
        for (distance, rings, ticking) in cases {
            let area = TicketArea::view(distance, rings, ticking);
            let shape = TicketShape::Area(Arc::new(TicketArea::view(distance, rings, ticking)));
            let level = area.full_level();
            let reach = area.radius + 2;
            for dz in -reach..=reach {
                for dx in -reach..=reach {
                    let here = shape.given(level, dx, dz);
                    for (a, b) in [(1, 0), (0, 1), (1, 1), (1, -1)] {
                        let there = shape.given(level, dx + a, dz + b);
                        if here.min(there) < MAX_LEVEL {
                            assert!(here.abs_diff(there) <= 1, "{distance} {dx} {dz}");
                        }
                    }
                    if here <= ENTITY_TICKING_LEVEL {
                        for (a, b) in (-2..=2).flat_map(|a| (-2..=2).map(move |b| (a, b))) {
                            assert!(shape.given(level, dx + a, dz + b) <= FULL_LEVEL);
                        }
                    }
                }
            }
            // Nearer chunks never get a higher level than farther ones on the axes, so
            // they load first.
            assert!(shape.given(level, 0, 0) < shape.given(level, distance, 0));
        }
    }
}
