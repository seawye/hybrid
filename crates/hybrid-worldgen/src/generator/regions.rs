//! The `WorldGenRegion`s a generator hands to features and structure pieces, and the features
//! stage that runs in them; the plugin rules for features and carvers.

use std::sync::Arc;

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::slots::{CarverRule, FeatureFactors, StructureHook};
use hybrid_data::block::BlockState;
use hybrid_datapack::LoadedPacks;

use super::{FeatureSteps, TerrainGenerator};
use crate::Error;
use crate::carver::CarverRules;
use crate::feature::WorldGenRegion;
use crate::feature::mobs::StructureMobs;
use crate::feature::region::FarBlocks;
use crate::proto::ProtoChunk;
use crate::structure::{PieceContext, ReferencedStarts};
use crate::template::BoundingBox;

/// What decorates a chunk besides the generator itself; the default is none of it.
#[derive(Clone, Copy, Default)]
pub struct Surroundings<'a> {
    /// The area's surroundings.
    pub far: Option<&'a dyn FarBlocks>,
    /// The plugins' hook
    /// ([`StructureStart::place_hooked`](crate::structure::StructureStart::place_hooked)).
    pub hook: Option<&'a dyn StructureHook>,
    /// The start values of the structures' mobs ([`WorldGenRegion::add_entity`]).
    pub mobs: Option<&'a dyn StructureMobs>,
    /// Which chunks of the area are finished (read-only, [`WorldGenRegion::set_read_only`]).
    pub finished: [bool; 9],
}

impl std::fmt::Debug for Surroundings<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Surroundings")
            .field("finished", &self.finished)
            .finish_non_exhaustive()
    }
}

impl TerrainGenerator {
    /// The parsed features, to apply a plugin's feature rules
    /// ([`FeatureSet::apply_rules`](crate::feature::FeatureSet::apply_rules)).
    pub fn features_mut(&mut self) -> &mut crate::feature::FeatureSet {
        &mut self.features
    }

    /// Makes the carvers that `rules` name start as often as their scale says, times the
    /// per-chunk factor of `factors` a rule names in the chunk a carver starts in, a later
    /// rule overriding an earlier one ([`CarverRules::new`]).
    pub fn apply_carver_rules(
        &mut self,
        packs: &LoadedPacks,
        rules: &[CarverRule],
        factors: Option<Arc<dyn FeatureFactors>>,
    ) -> Result<(), Error> {
        let rules = CarverRules::new(&self.carvers, packs, rules, factors)?;
        self.carver_plans.set_rules(rules);
        Ok(())
    }

    /// The `WorldGenRegion` of the features stage over `chunks` (3×3, row-major, `dz` outer),
    /// set up for this dimension.
    pub fn feature_region<'a>(&self, chunks: Vec<&'a mut ProtoChunk>) -> WorldGenRegion<'a> {
        self.region(chunks, 1)
    }

    /// A `WorldGenRegion` over `chunks` (`2 * radius + 1` square, row-major, `dz` outer) that
    /// may write anywhere in it, set up for this dimension.
    pub fn region<'a>(&self, chunks: Vec<&'a mut ProtoChunk>, radius: i32) -> WorldGenRegion<'a> {
        let mut region = WorldGenRegion::new(
            chunks,
            radius,
            radius,
            &self.random_state,
            self.settings.sea_level,
        );
        region.set_generation_context(self.features.env.context);
        region.set_has_sky_light(self.has_sky_light);
        region
    }

    /// [`Stage::Features`](super::Stage::Features) for one chunk (`applyBiomeDecoration`):
    /// `area` holds the 3×3 chunks around it (row-major, `dz` outer, `dx` inner, the chunk to
    /// decorate in the middle), all past [`Stage::Terrain`](super::Stage::Terrain). Features
    /// write into the neighbours too, so two chunks whose areas overlap must not be decorated at
    /// the same time, and the order in which neighbouring chunks are decorated changes the
    /// result at chunk borders, exactly as in Vanilla.
    ///
    /// `structures` are the starts the middle chunk references ([`ReferencedStarts::collect`]);
    /// their pieces are placed before the features of their decoration step. With
    /// [`ReferencedStarts::empty`] this is decoration with structures disabled.
    pub fn generate_features(&self, area: [&mut ProtoChunk; 9], structures: &ReferencedStarts) {
        self.generate_features_steps(area, structures, FeatureSteps::ALL, Surroundings::default());
    }

    /// [`Self::generate_features`] with only the parts of `steps` (the others stay bit-equal), the
    /// area's `surroundings`. Returns the blocks written into the sections of finished chunks
    /// ([`WorldGenRegion::take_read_only_writes`]).
    pub fn generate_features_steps<'a>(
        &'a self,
        area: [&'a mut ProtoChunk; 9],
        structures: &ReferencedStarts,
        steps: FeatureSteps,
        surroundings: Surroundings<'a>,
    ) -> Vec<(BlockPos, BlockState)> {
        let Surroundings {
            far,
            hook,
            mobs,
            finished,
        } = surroundings;
        let read_only: Vec<_> = area
            .iter()
            .zip(finished)
            .filter(|(_, finished)| *finished)
            .map(|(chunk, _)| chunk.pos())
            .collect();
        let mut region = self.feature_region(area.into());
        for pos in read_only {
            region.set_read_only(pos.x, pos.z);
        }
        region.set_far_blocks(far);
        region.set_structure_starts(structures.clone());
        region.set_structure_mobs(mobs, &self.structures);
        let center = region.center();
        let (min_y, height) = (region.min_y(), region.height());
        self.features.decorate(
            &mut region,
            steps.features,
            &mut |region, random, decoration_seed, step| {
                if !steps.structures {
                    return;
                }
                for (index, &structure) in self.structures.by_step(step).iter().enumerate() {
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_possible_wrap,
                        reason = "a step has few structures, there are 11 steps"
                    )]
                    let (index, step) = (index as i32, step as i32);
                    random.set_feature_seed(decoration_seed, index, step);
                    for start in structures.for_structure(structure) {
                        // `getWritableArea(chunk)`, fresh for every start.
                        let mut chunk_bb = writable_area(center, min_y, height);
                        let mut ctx = PieceContext {
                            level: region,
                            random,
                            generator: self,
                            keep_jigsaws: false,
                        };
                        start.place_hooked(&self.structures, hook, &mut ctx, &mut chunk_bb, center);
                    }
                }
            },
        );
        region.take_read_only_writes()
    }
}

/// `ChunkGenerator.getWritableArea(chunk)`: the chunk's columns from one above the lowest Y.
fn writable_area(pos: ChunkPos, min_y: i32, height: i32) -> BoundingBox {
    let (x, z) = (pos.min_block_x(), pos.min_block_z());
    BoundingBox::new(x, min_y + 1, z, x + 15, min_y + height - 1, z + 15)
}
