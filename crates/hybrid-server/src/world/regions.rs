//! Resolve plugin region subjects on the world thread without changing dispatch.

use hybrid_abi::{Owner, WorldHandle, owner};
use hybrid_base::BlockPos;
use hybrid_world::regions::{RegionId, ThreadedRegionizer};

use super::ServerWorld;

/// One world's region plan. The borrow keeps the world from being ticked or
/// unloaded while positions are resolved against this snapshot.
pub struct WorldRegions<'world> {
    world: &'world ServerWorld,
    generation: u32,
    regions: ThreadedRegionizer,
}

impl std::fmt::Debug for WorldRegions<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorldRegions")
            .field("world", &self.world.id())
            .field("generation", &self.generation)
            .field("region_count", &self.regions.region_count())
            .finish()
    }
}

impl ServerWorld {
    /// Whether independent tick work is scheduled by region in this world.
    pub(crate) fn regional(&self) -> bool {
        self.rules.threading.mode == hybrid_config::ThreadingMode::Regional
    }

    /// Plan regions only when requested. A world without a registered generation
    /// cannot resolve plugin owners.
    pub fn regions(&self) -> Option<WorldRegions<'_>> {
        let generation = self.frame.global.world.dimensions.generation(self.id)?;
        Some(WorldRegions {
            world: self,
            generation,
            regions: ThreadedRegionizer::snapshot(self.chunks()),
        })
    }
}

impl WorldRegions<'_> {
    /// The partition of full chunks at this barrier.
    pub fn partition(&self) -> &ThreadedRegionizer {
        &self.regions
    }

    /// Resolve a region callback's subject. The world queue still executes it.
    pub fn resolve(&self, subject: &Owner) -> Option<RegionId> {
        let handle = WorldHandle {
            index: u32::from(self.world.id().0),
            generation: self.generation,
        };
        resolve(&self.regions, handle, subject)
    }
}

fn resolve(regions: &ThreadedRegionizer, handle: WorldHandle, subject: &Owner) -> Option<RegionId> {
    if subject.kind != owner::REGION
        || subject.world.index != handle.index
        || subject.world.generation != handle.generation
    {
        return None;
    }
    let pos = subject.pos;
    regions.owner(BlockPos::new(pos.x, pos.y, pos.z).chunk())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_base::ChunkPos;

    #[test]
    fn region_subject_requires_current_world_and_loaded_chunk() {
        let chunk = ChunkPos::new(-1, 1);
        let regions = ThreadedRegionizer::from_iter([chunk]);
        let handle = WorldHandle {
            index: 3,
            generation: 8,
        };
        let mut subject = Owner {
            kind: owner::REGION,
            world: handle,
            pos: hybrid_abi::BlockPos { x: -1, y: 0, z: 16 },
            entity: hybrid_abi::Uuid::from_u128(0),
        };
        assert!(resolve(&regions, handle, &subject).is_some());
        subject.pos.x = 0;
        assert_eq!(resolve(&regions, handle, &subject), None);
        subject.pos.x = -1;
        subject.world.generation -= 1;
        assert_eq!(resolve(&regions, handle, &subject), None);
        subject.world = handle;
        subject.world.index += 1;
        assert_eq!(resolve(&regions, handle, &subject), None);
        subject.world = handle;
        subject.kind = owner::WORLD;
        assert_eq!(resolve(&regions, handle, &subject), None);
    }
}
