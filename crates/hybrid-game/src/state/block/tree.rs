use hybrid_base::hash::FxHashMap;
use hybrid_worldgen::feature::{FeatureEnv, FeatureId, PlacedFeatureId};
use hybrid_worldgen::random_state::RandomState;

/// The tree features of a world, parsed once.
#[derive(Debug)]
pub struct TreeFeatures {
    pub(crate) env: FeatureEnv,
    pub(crate) random_state: RandomState,
    /// The parsed features by key: the saplings' and bone meal's, and every tree-like one
    /// ([`PLUGIN_FEATURE_TYPES`]) plugins place.
    pub(crate) ids: FxHashMap<Box<str>, FeatureId>,
    pub(crate) sea_level: i32,
    /// `VegetationPlacements.GRASS_BONEMEAL`.
    pub(crate) grass_bonemeal: Option<PlacedFeatureId>,
    /// `getBoneMealFeatures()` of each biome by protocol id: the features of its placed
    /// features in `#can_spawn_from_bone_meal` (the flowers grass grows).
    pub(crate) biome_flowers: Vec<Vec<FeatureId>>,
}
