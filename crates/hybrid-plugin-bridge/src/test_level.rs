//! A small level for unit tests: a classic superflat world without light or storage.

use std::sync::Arc;

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::ProtoChunk;
use hybrid_chunk::light::ChunkLight;
use hybrid_chunk::slots::{
    FlatGenerator, LightEngine, Neighbours, NullCodec, NullStore, WorldInfo,
};
use hybrid_data::block::BlockState;
use hybrid_game::level::{Level, LevelSettings};
use hybrid_world::chunks::{ChunkSettings, ChunkSlots, Chunks, InlineExecutor};
use hybrid_world::entity::NetworkIds;

struct NoLight;

impl LightEngine for NoLight {
    fn initialize_light(&self, _: &mut [ProtoChunk]) {}
    fn light_chunks(&self, _: &mut [ProtoChunk], _: &mut Neighbours<'_>) {}
    fn relight(&self, _: &[BlockPos], _: &Neighbours<'_>) -> Vec<(ChunkPos, ChunkLight)> {
        Vec::new()
    }
}

/// A classic superflat level with the chunks around the origin loaded and block ticking.
pub fn flat_level() -> Level {
    hybrid_chunk::facts::install_vanilla(&[], &[], 1);
    let info = WorldInfo {
        dimension: "minecraft:overworld".to_owned(),
        dir: hybrid_platform::env::temp_dir(),
        min_y: -64,
        height: 384,
        seed: 0,
        has_sky_light: true,
        biomes: Arc::from(["minecraft:plains".to_owned()]),
        default_biome: 0,
        air: BlockState::AIR.0,
    };
    let slots = ChunkSlots {
        store: Arc::new(NullStore),
        codec: Arc::new(NullCodec),
        generator: Arc::new(FlatGenerator::classic(&info)),
        light: Arc::new(NoLight),
        executor: Arc::new(InlineExecutor),
    };
    let settings = ChunkSettings {
        view_distance: 3,
        simulation_distance: 3,
        ..ChunkSettings::default()
    };
    let mut chunks = Chunks::new(info, settings, slots);
    let level = chunks.player_ticket_level();
    chunks.add_ticket(ChunkPos::new(0, 0), level);
    let simulation = chunks.player_simulation_level();
    chunks.add_simulation_ticket(ChunkPos::new(0, 0), simulation);
    for _ in 0..4 {
        chunks.tick();
    }
    let mut level = Level::new(
        chunks,
        LevelSettings::default(),
        Arc::new(hybrid_game::block::Behaviours::vanilla()),
        Arc::new(NetworkIds::new()),
        0,
    );
    level.tick_entity_manager();
    level
}
