//! The chunk slots of the scenario server: flat generators like the recorder's and chunks in
//! memory, preloaded from the recorded snapshots.

use std::path::PathBuf;
use std::sync::Arc;

use hybrid_base::ChunkPos;
use hybrid_chunk::slots::{
    ChunkGenerator, ChunkGeneratorProvider, ChunkStore, ChunkStoreProvider, FlatGenerator,
    MemoryStore, WorldInfo,
};
use hybrid_data::block::BlockId;

use super::{END, NETHER};
use crate::scenario::{OVERWORLD, WorldSpec};

/// Keep the decorated chunks until the first visit replaces the features tickets with forced ones.
pub(super) struct PendingNether {
    pub(super) id: super::WorldId,
    pub(super) chunks: Vec<ChunkPos>,
    pub(super) tickets: Vec<hybrid_world::chunks::TicketId>,
}

pub(super) fn fresh_nether(dir: Option<&std::path::Path>) -> Result<bool, String> {
    let Some(dir) = dir else { return Ok(false) };
    for entry in std::fs::read_dir(dir.join("region")).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|ext| ext == "mca") {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Dimension keys with their flat layers (block, height), bottom first.
pub(super) type PackDimensions = Vec<(String, Vec<(String, u32)>)>;

/// The flat layers of each dimension: the scenario's overworld, the recorder's Nether and End
/// (`ParityServer.NETHER_LAYERS`, `END_LAYERS`), the data pack's own.
pub(super) struct ScenarioGenerators {
    pub(super) overworld: Vec<(String, u32)>,
    /// The biome of the flat overworld (`world.biome`).
    pub(super) overworld_biome: String,
    /// The flat layers of the scenario data pack's dimensions, by dimension key.
    pub(super) pack_dimensions: PackDimensions,
    /// The server's own generators, for the End of `"end": "normal"` and recorded dimensions.
    pub(super) built_in: Option<Box<dyn ChunkGeneratorProvider>>,
    pub(super) normal_end: bool,
    pub(super) normal_nether: bool,
    /// A snapshot world: its missing chunks come from the normal overworld generator, like the
    /// recorder's (`world.snapshot`).
    pub(super) normal_overworld: bool,
}

impl std::fmt::Debug for ScenarioGenerators {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScenarioGenerators")
            .field("overworld", &self.overworld)
            .field("pack_dimensions", &self.pack_dimensions)
            .finish_non_exhaustive()
    }
}

impl ChunkGeneratorProvider for ScenarioGenerators {
    fn create(&self, world: &WorldInfo) -> Result<Arc<dyn ChunkGenerator>, String> {
        if let Some(normal) = &self.built_in
            && ((self.normal_end && world.dimension == END)
                || (self.normal_nether && world.dimension == NETHER)
                || (self.normal_overworld && world.dimension == OVERWORLD))
        {
            return normal.create(world);
        }
        let nether = [("minecraft:bedrock", 1), ("minecraft:netherrack", 3)];
        let end = [("minecraft:bedrock", 1), ("minecraft:end_stone", 3)];
        let layers: Vec<(&str, u32)> = match world.dimension.as_str() {
            NETHER => nether.to_vec(),
            END => end.to_vec(),
            other if self.pack_dimensions.iter().any(|(d, _)| d == other) => self
                .pack_dimensions
                .iter()
                .filter(|(d, _)| d == other)
                .flat_map(|(_, layers)| layers.iter().map(|(b, h)| (b.as_str(), *h)))
                .collect(),
            _ => self
                .overworld
                .iter()
                .map(|(b, h)| (b.as_str(), *h))
                .collect(),
        };
        let mut states = Vec::new();
        for (block, height) in layers {
            let state = BlockId::by_name(block)
                .ok_or_else(|| format!("unknown layer block `{block}`"))?
                .default_state();
            states.extend(std::iter::repeat_n(state.0, height as usize));
        }
        // The recorder's flat Nether and End have their own biome (`ParityServer`).
        let biome = match world.dimension.as_str() {
            NETHER => Some("minecraft:nether_wastes"),
            END => Some("minecraft:the_end"),
            OVERWORLD => Some(self.overworld_biome.as_str()),
            _ => None,
        };
        let mut info = world.clone();
        if let Some(i) = biome
            .and_then(|b| world.biomes.iter().position(|id| id == b))
            .and_then(|i| u16::try_from(i).ok())
        {
            info.default_biome = i;
        }
        Ok(Arc::new(FlatGenerator::new(&info, &states)))
    }
}

/// Chunks in memory; a recorded dimension's start with the records of its snapshot around its
/// forced chunks (`world.snapshot` of the overworld and `world.dimensions`, with their
/// entities for `world.entities`).
#[derive(Debug)]
pub(super) struct MemoryStores {
    /// Per dimension key: the snapshot folder and the forced chunks there.
    snapshots: Vec<(String, PathBuf, Vec<hybrid_base::ChunkPos>)>,
    entities: bool,
}

impl MemoryStores {
    /// The snapshots of `spec`, each around the forced chunks of the region and the views in
    /// its dimension.
    pub(super) fn of(spec: &WorldSpec) -> MemoryStores {
        let forced_in = |dimension: &str| {
            let mut forced: Vec<ChunkPos> = Vec::new();
            if spec.dimension == dimension {
                forced.extend(&spec.forced);
            }
            for view in spec.views.iter().filter(|v| v.dimension == dimension) {
                forced.extend(&view.forced);
            }
            forced
        };
        let snapshots = spec
            .snapshot
            .iter()
            .map(|dir| (OVERWORLD.to_owned(), dir.clone()))
            .chain(spec.snapshot_dimensions.iter().cloned())
            .map(|(dimension, dir)| {
                let forced = forced_in(&dimension);
                (dimension, dir, forced)
            })
            .collect();
        MemoryStores {
            snapshots,
            entities: spec.snapshot_entities,
        }
    }
}

impl ChunkStoreProvider for MemoryStores {
    fn create(
        &self,
        world: &WorldInfo,
        dimension: hybrid_chunk::store::DimensionId,
    ) -> std::io::Result<Arc<dyn ChunkStore>> {
        let store = MemoryStore::default();
        if let Some((_, dir, forced)) = self.snapshots.iter().find(|s| s.0 == world.dimension) {
            crate::game_world::preload_snapshot(&store, dir, forced, self.entities, dimension)
                .map_err(std::io::Error::other)?;
        }
        Ok(Arc::new(store))
    }
}
