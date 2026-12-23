//! `ChunkGeneratorStructureState`: the seed-dependent view of the structure sets a generator
//! places (possible sets, the dimension origin; ring positions are in [`super::rings`]).

use hybrid_base::ChunkPos;

use super::StructureSetId;
use crate::generator::TerrainGenerator;

/// `ChunkGeneratorStructureState` of a [`TerrainGenerator`] (`createForNormal` with the world
/// seed as level seed and concentric rings seed).
///
/// The possible structure sets are fixed when the generator is built; each ring position is
/// searched once, on first use (Vanilla computes all of them on the first query, each from its
/// own generator, so the result is the same; [`super::rings`]).
#[derive(Clone, Copy, Debug)]
pub struct StructureState<'g> {
    generator: &'g TerrainGenerator,
}

impl<'g> StructureState<'g> {
    /// The state of a generator.
    pub fn new(generator: &'g TerrainGenerator) -> Self {
        Self { generator }
    }

    /// The generator.
    pub fn generator(&self) -> &'g TerrainGenerator {
        self.generator
    }

    /// `getLevelSeed()`.
    pub fn level_seed(&self) -> i64 {
        self.generator.seed()
    }

    /// `getDimensionOrigin()`: `ChunkGenerator.getOrigin(randomState)`.
    pub fn dimension_origin(&self) -> ChunkPos {
        self.generator.origin()
    }

    /// `possibleStructureSets()`: the sets with a structure whose biomes the biome source can
    /// return, in registry order.
    pub fn possible_structure_sets(&self) -> &'g [StructureSetId] {
        self.generator.structures().possible_sets()
    }

    /// `hasStructureChunkInRange(set, sourceX, sourceZ, range)`.
    pub fn has_structure_chunk_in_range(
        &self,
        set: StructureSetId,
        x: i32,
        z: i32,
        range: i32,
    ) -> bool {
        let placement = &self.generator.structures().set(set).placement;
        for test_x in x - range..=x + range {
            for test_z in z - range..=z + range {
                if placement.is_structure_chunk(self, test_x, test_z) {
                    return true;
                }
            }
        }
        false
    }
}
