//! The order of the chunk work: focus points, urgent areas and Vanilla's order of features
//! steps.

use std::borrow::Cow;

use hybrid_base::ChunkPos;
use hybrid_chunk::ChunkStatus;
use hybrid_chunk::slots::RADIUS_AROUND_FULL;

use super::{ChunkSystem, LivePort};
use crate::chunks::MAX_FOCUS;
use crate::chunks::levels::{FULL_LEVEL, required_status};

/// Up to this many player centers are searched as they are ([`near_centers`]).
const FEW_CENTERS: usize = 4;

impl ChunkSystem {
    /// The order of a chunk within its level: its chessboard distance to the nearest focus
    /// point, 0 without any.
    pub(super) fn rank(&self, pos: ChunkPos) -> u8 {
        self.focus
            .iter()
            .map(|focus| pos.chessboard_distance(*focus))
            .min()
            .map_or(0, |distance| u8::try_from(distance).unwrap_or(u8::MAX))
    }

    /// Whether a chunk lies in an urgent area ([`Self::set_urgent`]).
    pub(super) fn is_urgent(&self, pos: ChunkPos) -> bool {
        self.urgent
            .iter()
            .any(|&(center, reach)| pos.chessboard_distance(center) <= i32::from(reach))
    }

    /// Sets the points the players' views move towards ([`crate::chunks::Chunks::set_focus`]).
    pub(in crate::chunks) fn set_focus(&mut self, focus: &[ChunkPos]) {
        self.focus.clear();
        self.focus.extend(focus.iter().take(MAX_FOCUS).copied());
    }

    /// Sets the areas whose work goes before all other chunk work
    /// ([`crate::chunks::Chunks::set_urgent`]).
    pub(in crate::chunks) fn set_urgent(&mut self, areas: &[(ChunkPos, u8)]) {
        let old = std::mem::take(&mut self.urgent);
        self.urgent
            .extend(areas.iter().take(MAX_FOCUS).map(|&(center, radius)| {
                (
                    center,
                    radius.saturating_add(u8::try_from(RADIUS_AROUND_FULL).unwrap_or(u8::MAX)),
                )
            }));
        for i in 0..self.urgent.len() {
            let area = self.urgent[i];
            if !old.contains(&area) {
                self.promote_queued(area);
            }
        }
    }

    /// Gives the chunks queued without urgency in `area` (centre, reach) their urgent place
    /// in the queue ([`ChunkSystem::set_urgent`]).
    fn promote_queued(&mut self, (center, reach): (ChunkPos, u8)) {
        let r = i32::from(reach);
        for dz in -r..=r {
            for dx in -r..=r {
                let pos = ChunkPos::new(center.x.wrapping_add(dx), center.z.wrapping_add(dz));
                let Some(queued) = self.queued.get_mut(&pos) else {
                    continue;
                };
                if queued.urgent {
                    continue;
                }
                self.check.remove(&queued.key(pos));
                queued.urgent = true;
                self.check.insert(queued.key(pos));
                if let Some(holder) = self.protos.get_mut(&pos) {
                    holder.urgent = true;
                }
            }
        }
    }

    /// The place of a chunk in Vanilla's order of features steps (#388): Vanilla decorates
    /// through the generation task of every chunk that must become full (`ChunkGenerationTask`),
    /// which runs the features of its 3×3 area x first, then z (`scheduleLayer`) once the
    /// terrain of its area is done; a chunk is decorated by the first task that reaches it.
    /// Features write into the neighbours, so the order changes the result (trees, leaf
    /// litter, ticks of fluids next to structures). Tasks go by ticket level; within a level
    /// Vanilla queues them in hash order, and the task nearer to a player finishes its area and
    /// decorates first (measured on Vanilla 26.4.1, fresh and upgraded worlds), then the lower
    /// position. A chunk no full chunk needs decorates on its own.
    pub(super) fn decoration_order(
        &self,
        pos: ChunkPos,
        port: &impl LivePort,
    ) -> (u8, u64, ChunkPos, u8) {
        self.decoration_order_near(pos, port, &near_centers(port.player_centers(), pos, 1))
    }

    /// [`Self::decoration_order`] with `centers` holding at least the player centers that can
    /// be the nearest to a chunk within 1 of `pos` ([`near_centers`]).
    fn decoration_order_near(
        &self,
        pos: ChunkPos,
        port: &impl LivePort,
        centers: &[ChunkPos],
    ) -> (u8, u64, ChunkPos, u8) {
        let mut order = (
            self.holder_level(pos, port).unwrap_or(u8::MAX),
            nearest_square(centers, pos),
            pos,
            4,
        );
        for (x, dx) in (-1..=1).enumerate() {
            for (z, dz) in (-1..=1).enumerate() {
                let task = ChunkPos::new(pos.x - dx, pos.z - dz);
                if let Some(level) = self.holder_level(task, port)
                    && level <= FULL_LEVEL
                {
                    // The index in the 3×3 area, x first: at most 8.
                    let index = u8::try_from(x * 3 + z).unwrap_or(u8::MAX);
                    order = order.min((level, nearest_square(centers, task), task, index));
                }
            }
        }
        order
    }

    /// A chunk within 2 (the features of both write into the same chunks) that must still be
    /// decorated before `pos` in Vanilla's order ([`Self::decoration_order`]); chunks for which
    /// `decorated_first` holds (the members of the group `pos` joins, decorated before it in
    /// the same job) do not count.
    pub(super) fn decorates_before(
        &self,
        pos: ChunkPos,
        port: &impl LivePort,
        decorated_first: impl Fn(ChunkPos) -> bool,
    ) -> Option<ChunkPos> {
        let mut order = None;
        // The tasks of the chunks within 2 lie within 3.
        let centers = near_centers(port.player_centers(), pos, 3);
        for dx in -2..=2 {
            for dz in -2..=2 {
                let other = ChunkPos::new(pos.x + dx, pos.z + dz);
                if other == pos {
                    continue;
                }
                // A full chunk was decorated.
                let Some(holder) = self.protos.get(&other) else {
                    continue;
                };
                if holder.status().is_some_and(|s| s >= ChunkStatus::Features)
                    || required_status(holder.level).is_none_or(|s| s < ChunkStatus::Features)
                {
                    continue;
                }
                let own =
                    *order.get_or_insert_with(|| self.decoration_order_near(pos, port, &centers));
                if self.decoration_order_near(other, port, &centers) < own
                    && !decorated_first(other)
                {
                    return Some(other);
                }
            }
        }
        None
    }

    /// Switches Vanilla's order of features steps and returns the previous setting
    /// ([`crate::chunks::Chunks::set_vanilla_feature_order`]).
    pub(in crate::chunks) fn set_vanilla_feature_order(
        &mut self,
        on: bool,
        port: &impl LivePort,
    ) -> bool {
        let old = std::mem::replace(&mut self.settings.vanilla_feature_order, on);
        if old && !on {
            let waiting: Vec<_> = self.waiters.drain().flat_map(|(_, w)| w).collect();
            for pos in waiting {
                self.enqueue(pos, port);
            }
        }
        old
    }

    /// The level of a chunk's holder: below full here, full in the world.
    fn holder_level(&self, pos: ChunkPos, port: &impl LivePort) -> Option<u8> {
        match self.protos.get(&pos) {
            Some(holder) => Some(holder.level),
            None => port.full(pos).map(|(level, _)| level),
        }
    }
}

/// The player centers that can be the nearest to some chunk within `reach` (chessboard) of
/// `pos`, without repeats: a chunk that close is at most `r` = `reach`·√2 from `pos`, so its
/// nearest center is at most `r` farther from `pos` than the one nearest to `pos`, and no
/// center more than `2r` beyond that is the nearest to it. [`nearest_square`] over these gives
/// the same as over all centers, at the cost of one pass over them instead of one per chunk.
fn near_centers(centers: &[ChunkPos], pos: ChunkPos, reach: i32) -> Cow<'_, [ChunkPos]> {
    if centers.len() <= FEW_CENTERS {
        return Cow::Borrowed(centers);
    }
    // Rounded up (3 > 2·√2, the root plus 1): a center too many changes nothing.
    let reach = u64::from(reach.unsigned_abs());
    let limit = nearest_square(centers, pos).isqrt() + 1 + 3 * reach;
    let mut near: Vec<ChunkPos> = centers
        .iter()
        .copied()
        .filter(|&c| nearest_square(&[c], pos) <= limit * limit)
        .collect();
    near.sort_unstable();
    near.dedup();
    Cow::Owned(near)
}

/// The squared distance from `pos` to the nearest of `centers` (0 without any).
fn nearest_square(centers: &[ChunkPos], pos: ChunkPos) -> u64 {
    centers
        .iter()
        .map(|c| {
            let dx = i64::from(c.x) - i64::from(pos.x);
            let dz = i64::from(c.z) - i64::from(pos.z);
            (dx * dx + dz * dz).cast_unsigned()
        })
        .min()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::{near_centers, nearest_square};
    use hybrid_base::ChunkPos;

    /// Over the centers [`near_centers`] keeps, every chunk within the reach finds the same
    /// nearest distance as over all centers.
    #[test]
    fn near_centers_keep_every_nearest() {
        let mut seed = 0x9e37_79b9_u32;
        let mut next = |range: i32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            i32::try_from(seed % 1_000_000).unwrap_or(0) % (2 * range + 1) - range
        };
        for _ in 0..200 {
            let centers: Vec<ChunkPos> =
                (0..40).map(|_| ChunkPos::new(next(40), next(40))).collect();
            let pos = ChunkPos::new(next(50), next(50));
            for reach in [1, 3] {
                let near = near_centers(&centers, pos, reach);
                for dz in -reach..=reach {
                    for dx in -reach..=reach {
                        let at = ChunkPos::new(pos.x + dx, pos.z + dz);
                        assert_eq!(nearest_square(&near, at), nearest_square(&centers, at));
                    }
                }
            }
        }
    }
}
