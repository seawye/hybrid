//! Read-only region planning for a single world's full chunks.
//!
//! Each occupied 8 by 8 chunk section belongs to exactly one connected component.
//! Edge and corner contact both merge components. Separate components therefore
//! have at least one empty section between them. Rebuilding at a world barrier
//! handles splits and merges together, without changing the simulation's tick order.
//! A region describes locality only. It grants no right to mutate a world.

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;

/// The least occupied section of a region, scoped to one world snapshot.
/// Re-resolve positions after a topology change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RegionId {
    /// Section X, measured in groups of eight chunks.
    pub x: i32,
    /// Section Z, measured in groups of eight chunks.
    pub z: i32,
}

fn section(pos: ChunkPos) -> RegionId {
    RegionId {
        x: pos.x >> 3,
        z: pos.z >> 3,
    }
}

fn bit(pos: ChunkPos) -> u64 {
    1 << ((pos.x & 7) + 8 * (pos.z & 7))
}

/// Immutable ownership index. Each section carries an exact occupancy mask,
/// so a hole inside a region never resolves to a loaded chunk.
#[derive(Debug, Default)]
pub struct ThreadedRegionizer {
    sections: FxHashMap<RegionId, (u64, RegionId)>,
    regions: usize,
}

impl ThreadedRegionizer {
    /// Capture the world's full chunk set on demand, in expected linear time.
    pub fn snapshot(chunks: &crate::chunks::Chunks) -> Self {
        let mut pending = FxHashMap::default();
        chunks.for_each_full(&mut |pos| {
            *pending.entry(section(pos)).or_default() |= bit(pos);
        });
        Self::partition(pending)
    }

    fn partition(mut pending: FxHashMap<RegionId, u64>) -> Self {
        let mut result = Self::default();
        let mut component = Vec::new();
        for seed in pending.keys().copied().collect::<Vec<_>>() {
            let Some(mask) = pending.remove(&seed) else {
                continue;
            };
            component.push((seed, mask));
            let mut owner = seed;
            let mut cursor = 0;
            while cursor < component.len() {
                let (here, _) = component[cursor];
                cursor += 1;
                // Section coordinates are shifted by three, leaving room for +/- 1.
                for x in here.x - 1..=here.x + 1 {
                    for z in here.z - 1..=here.z + 1 {
                        let next = RegionId { x, z };
                        if let Some(mask) = pending.remove(&next) {
                            owner = owner.min(next);
                            component.push((next, mask));
                        }
                    }
                }
            }
            for (key, mask) in component.drain(..) {
                result.sections.insert(key, (mask, owner));
            }
            result.regions += 1;
        }
        result
    }

    /// Number of disconnected regions.
    pub fn region_count(&self) -> usize {
        self.regions
    }

    /// Region of this exact full chunk at capture time.
    pub fn owner(&self, pos: ChunkPos) -> Option<RegionId> {
        let &(mask, owner) = self.sections.get(&section(pos))?;
        (mask & bit(pos) != 0).then_some(owner)
    }
}

impl FromIterator<ChunkPos> for ThreadedRegionizer {
    fn from_iter<T: IntoIterator<Item = ChunkPos>>(chunks: T) -> Self {
        let mut pending = FxHashMap::default();
        for pos in chunks {
            *pending.entry(section(pos)).or_default() |= bit(pos);
        }
        Self::partition(pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_merges_and_removal_splits() {
        let a = ChunkPos::new(-1, -1);
        let bridge = ChunkPos::new(0, 0);
        let b = ChunkPos::new(8, 8);
        let split = ThreadedRegionizer::from_iter([a, b]);
        assert_eq!(split.region_count(), 2);
        assert_ne!(split.owner(a), split.owner(b));
        for order in [[a, bridge, b], [b, bridge, a]] {
            let merged = ThreadedRegionizer::from_iter(order);
            assert_eq!(merged.region_count(), 1);
            for pos in order {
                assert_eq!(merged.owner(pos), Some(RegionId { x: -1, z: -1 }));
            }
        }
        assert_eq!(split.owner(bridge), None);
    }

    #[test]
    fn occupancy_handles_duplicates_holes_and_limits() {
        let low = ChunkPos::new(i32::MIN, i32::MIN);
        let high = ChunkPos::new(i32::MAX, i32::MAX);
        let corner = ChunkPos::new(i32::MIN + 7, i32::MIN + 7);
        let regions = ThreadedRegionizer::from_iter([low, low, high, corner]);
        assert_eq!(regions.region_count(), 2);
        assert_eq!(regions.owner(low), Some(section(low)));
        assert_eq!(regions.owner(corner), regions.owner(low));
        assert_eq!(regions.owner(high), Some(section(high)));
        assert_eq!(regions.owner(ChunkPos::new(i32::MIN, i32::MIN + 7)), None);
        assert_eq!(ThreadedRegionizer::from_iter([]).region_count(), 0);
    }
}
