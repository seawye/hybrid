//! Every feature and placed feature of the Vanilla data pack parses, for all three dimensions,
//! and one area of each dimension decorates without panicking.

mod common;

use hybrid_base::ChunkPos;
use hybrid_base::jcast;
use hybrid_worldgen::{
    DimensionSpec, FlatSettings, NeighbourBiomes, ProtoChunk, ReferencedStarts, TerrainGenerator,
    TerrainJob,
};
use serde_json::json;

fn generator(
    noise_settings: &str,
    biome_source: &serde_json::Value,
    min_y: i32,
    height: i32,
) -> TerrainGenerator {
    let spec = DimensionSpec {
        noise_settings,
        biome_source,
        min_y,
        height,
        has_sky_light: noise_settings == "minecraft:overworld",
    };
    TerrainGenerator::new(common::packs(), spec, 12345).expect("generator with features")
}

/// Generates the 5×5 chunks around `center` up to terrain and decorates the middle chunk.
fn decorate_one(generator: &TerrainGenerator, center: ChunkPos) {
    let mut biomes: Vec<ProtoChunk> = (0..49)
        .map(|i| generator.new_chunk(ChunkPos::new(center.x + i % 7 - 3, center.z + i / 7 - 3)))
        .collect();
    generator.generate_biomes(&mut biomes);
    let at = |dx: i32, dz: i32| jcast::index((dz + 3) * 7 + dx + 3);
    let mut terrain = Vec::new();
    for dz in -1..=1 {
        for dx in -1..=1 {
            let neighbours = NeighbourBiomes::collect(|ox, oz| &biomes[at(dx + ox, dz + oz)]);
            terrain.push(TerrainJob {
                chunk: biomes[at(dx, dz)].clone(),
                neighbours,
                structures: ReferencedStarts::empty(),
                blender: None,
            });
        }
    }
    generator.generate_terrain(&mut terrain);
    let mut chunks: Vec<ProtoChunk> = terrain.into_iter().map(|j| j.chunk).collect();
    let area: [&mut ProtoChunk; 9] = chunks
        .iter_mut()
        .collect::<Vec<_>>()
        .try_into()
        .expect("nine chunks");
    generator.generate_features(area, &ReferencedStarts::empty());
}

#[test]
fn all_dimensions_parse_and_decorate() {
    let overworld = generator(
        "minecraft:overworld",
        &json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"}),
        -64,
        384,
    );
    decorate_one(&overworld, ChunkPos::new(0, 0));
    let nether = generator(
        "minecraft:nether",
        &json!({"type": "minecraft:multi_noise", "preset": "minecraft:nether"}),
        0,
        256,
    );
    decorate_one(&nether, ChunkPos::new(0, 0));
    let end = generator(
        "minecraft:end",
        &json!({"type": "minecraft:the_end"}),
        0,
        256,
    );
    decorate_one(&end, ChunkPos::new(0, 0));
}

/// A flat world whose layers start with air (an old flat world upgraded by Vanilla adds 64 air
/// layers below it) builds: the air layers become `fill_layer` features.
#[test]
fn flat_with_air_layers_builds() {
    let packs = common::packs();
    let settings = FlatSettings::from_json(&json!({
        "biome": "minecraft:plains",
        "layers": [
            {"block": "minecraft:air", "height": 64},
            {"block": "minecraft:bedrock", "height": 1},
            {"block": "minecraft:grass_block", "height": 1},
        ],
    }))
    .expect("flat settings");
    TerrainGenerator::flat_with_templates(
        packs,
        &settings,
        -64,
        384,
        true,
        12345,
        std::sync::Arc::new(hybrid_worldgen::template::StructureTemplateManager::new(
            packs,
        )),
    )
    .expect("flat generator with air layers");
}

#[test]
fn flat_layers_require_noise_but_plugin_hooks_always_run() {
    use hybrid_data::block::{BlockState, ids};
    use hybrid_worldgen::{TerrainStep, TerrainSteps};
    let packs = common::packs();
    let settings = FlatSettings::from_json(&json!({
        "biome": "minecraft:plains",
        "layers": [{"block": "minecraft:bedrock", "height": 1}],
    }))
    .expect("flat settings");
    let terrain = TerrainGenerator::flat_with_templates(
        packs,
        &settings,
        -64,
        384,
        true,
        12345,
        std::sync::Arc::new(hybrid_worldgen::template::StructureTemplateManager::new(
            packs,
        )),
    )
    .expect("flat generator");
    let mut chunk = terrain.new_chunk(ChunkPos::new(0, 0));
    terrain.generate_biomes(std::slice::from_mut(&mut chunk));
    for (noise, surface, carvers) in [
        (false, true, false),
        (false, false, true),
        (true, false, false),
    ] {
        let mut job = TerrainJob {
            chunk: chunk.clone(),
            neighbours: NeighbourBiomes::collect(|_, _| &chunk),
            structures: ReferencedStarts::empty(),
            blender: None,
        };
        let mut steps = Vec::new();
        terrain.generate_terrain_steps(
            std::slice::from_mut(&mut job),
            TerrainSteps {
                noise,
                surface,
                carvers,
            },
            &mut |step, _| steps.push(step),
        );
        assert_eq!(
            steps,
            [
                TerrainStep::Noise,
                TerrainStep::Surface,
                TerrainStep::Carvers
            ]
        );
        let expected = if noise {
            ids::BEDROCK.default_state()
        } else {
            BlockState::AIR
        };
        assert_eq!(job.chunk.block(0, -64, 0), expected);
    }
}
