use hybrid_worldgen::biome::{BiomeManager, BiomeRegistry};
use std::sync::Arc;

/// The biomes of a world as far as the simulation needs them: temperatures for freezing.
#[derive(Debug)]
pub struct Climate {
    /// The world's biomes by protocol id (the ids its chunks store).
    pub biomes: Arc<BiomeRegistry>,
    /// `BiomeManager` of the world seed.
    pub manager: BiomeManager,
    /// The dimension's sea level.
    pub sea_level: i32,
}
