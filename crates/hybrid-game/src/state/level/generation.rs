//! The terrain generator of a world.

use std::sync::Arc;

/// The terrain generator of a world (`getChunkSource().getGenerator()`).
#[derive(Clone)]
pub struct Generation {
    /// Released while the server is empty; [`Generation::terrain`] builds it again.
    pub shared: hybrid_worldgen::SharedTerrain,
    /// The dimension it generates.
    pub dimension: String,
    /// `WorldOptions.generateStructures`.
    pub structures: bool,
}

impl Generation {
    /// The generator.
    pub fn terrain(&self) -> Arc<hybrid_worldgen::generator::TerrainGenerator> {
        self.shared.get()
    }
}

impl std::fmt::Debug for Generation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Generation")
            .field("structures", &self.structures)
            .finish_non_exhaustive()
    }
}
