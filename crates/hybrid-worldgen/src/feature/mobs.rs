//! The start values of the mobs generation places (`Mob.finalizeSpawn`): the rules are the
//! game's, which implements [`StructureMobs`] and hands it to the generator
//! ([`crate::SharedTerrain::set_structure_mobs`]).

use hybrid_base::BlockPos;
use hybrid_chunk::BiomeId;
use hybrid_nbt::Compound;

use crate::random::AnyRandom;
use crate::structure::{ReferencedStarts, StructureId, StructureRegistry};

/// `EntityType.create` and `Mob.finalizeSpawn(level, difficulty, STRUCTURE, null)` of an entity a
/// structure places, asked from many generator threads at once.
pub trait StructureMobs: Send + Sync {
    /// The saved data of what `entity` (its saved data, `id` and `Pos` at least) adds to the
    /// region: itself with its start values, riding or carrying what spawned with it, or
    /// unchanged when it is no mob. `random` is the region's (`WorldGenRegion.getRandom()`).
    fn finalize(
        &self,
        entity: Compound,
        site: &MobSite<'_>,
        random: &mut AnyRandom,
    ) -> Vec<Compound>;
}

/// Where a structure places a mob.
pub struct MobSite<'a> {
    pub(super) pos: BlockPos,
    pub(super) biome: BiomeId,
    /// The structure being placed.
    pub(super) placing: Option<StructureId>,
    pub(super) starts: &'a ReferencedStarts,
    pub(super) structures: &'a StructureRegistry,
}

impl MobSite<'_> {
    /// The mob's block.
    pub fn pos(&self) -> BlockPos {
        self.pos
    }

    /// `level.getBiome(pos)`.
    pub fn biome(&self) -> BiomeId {
        self.biome
    }

    /// `structureManager().getStructureWithPieceAt(pos, wanted)`. A mob stands in a piece of the
    /// structure that places it; of the others only the whole box counts: their pieces may be
    /// locked by another thread that waits for this one's.
    pub fn in_structure(&self, wanted: impl Fn(&str) -> bool) -> bool {
        let wanted = |id: StructureId| wanted(self.structures.structure(id).name.as_str());
        self.placing.is_some_and(wanted)
            || self
                .starts
                .all()
                .iter()
                .any(|(id, start)| start.bounding_box().is_inside(self.pos) && wanted(*id))
    }
}

impl std::fmt::Debug for MobSite<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MobSite")
            .field("pos", &self.pos)
            .field("biome", &self.biome)
            .field("placing", &self.placing)
            .finish_non_exhaustive()
    }
}
