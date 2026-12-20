//! A plugin's biome source (`CustomBiomes`, Bukkit's `BiomeProvider`) must shape the terrain
//! exactly as a Vanilla biome source with the same biomes: the terrain stage reads biomes in the
//! carving mask (each source chunk's carvers), the material rules and the surface extensions,
//! and none of them may take the world's own biome source while a plugin's is set.
//!
//! Seed 914, chunks -4..=3 × -4..=3 (the plugin generator comparison's desert world): the
//! overworld's multi-noise source with a custom source of one biome, its noise biomes replaced
//! by the plugin's (as the plugin generator's biome step does), against `minecraft:fixed` with
//! that biome, block for block: deserts (their own material rules) and `the_void` (no carvers,
//! unlike every multi-noise overworld biome). The fixed desert world's blocks are pinned to Vanilla
//! 26.4's (a world with a datapack overworld of `fixed` deserts without features and
//! structures, counted after `forceload`); Paper 26.4 with a desert `BiomeProvider` generates the
//! same blocks.

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use hybrid_base::{ChunkPos, jcast};
use hybrid_chunk::{BiomeId, Biomes, PalettedContainer};
use hybrid_worldgen::{
    DimensionSpec, NeighbourBiomes, ProtoChunk, ReferencedStarts, TerrainGenerator, TerrainJob,
};
use serde_json::json;

/// A plugin's biome source with one biome everywhere.
#[derive(Debug)]
struct Only(BiomeId);

impl hybrid_chunk::slots::CustomBiomes for Only {
    fn biomes(&self, _quarts: &[[i32; 3]], out: &mut [BiomeId]) {
        out.fill(self.0);
    }
}

const SEED: i64 = 914;
/// Chunks `-RADIUS..RADIUS` on both axes.
const RADIUS: i32 = 4;

fn generator(source: &serde_json::Value) -> TerrainGenerator {
    TerrainGenerator::new(
        common::packs(),
        DimensionSpec {
            noise_settings: "minecraft:overworld",
            biome_source: source,
            min_y: -64,
            height: 384,
            has_sky_light: true,
        },
        SEED,
    )
    .expect("generator")
}

/// The terrain of the area; `plugin_biomes` replaces every noise biome after the biome step.
fn terrain(generator: &TerrainGenerator, plugin_biomes: Option<BiomeId>) -> Vec<ProtoChunk> {
    let side = 2 * RADIUS + 2;
    let mut biomes: Vec<ProtoChunk> = (0..side * side)
        .map(|i| generator.new_chunk(ChunkPos::new(i % side - RADIUS - 1, i / side - RADIUS - 1)))
        .collect();
    generator.generate_biomes(&mut biomes);
    if let Some(biome) = plugin_biomes {
        for chunk in &mut biomes {
            let sections = chunk.noise_biome_sections().len();
            chunk.set_noise_biome_sections(vec![PalettedContainer::<Biomes>::new(biome); sections]);
        }
    }
    let at = |x: i32, z: i32| jcast::index((z + RADIUS + 1) * side + x + RADIUS + 1);
    let mut jobs = Vec::new();
    for z in -RADIUS..RADIUS {
        for x in -RADIUS..RADIUS {
            jobs.push(TerrainJob {
                chunk: biomes[at(x, z)].clone(),
                neighbours: NeighbourBiomes::collect(|ox, oz| &biomes[at(x + ox, z + oz)]),
                structures: ReferencedStarts::empty(),
                blender: None,
            });
        }
    }
    generator.generate_terrain(&mut jobs);
    jobs.into_iter().map(|job| job.chunk).collect()
}

/// The terrain with a plugin's source of `biome` against `minecraft:fixed` with it; returns the
/// block counts of the fixed one (air and fluids together).
fn compare(biome: &str) -> BTreeMap<&'static str, u64> {
    let fixed = generator(&json!({"type": "minecraft:fixed", "biome": biome}));
    let plugin =
        generator(&json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"}));
    let id = plugin.biomes().id_of(biome).expect("biome");
    plugin.set_custom_biomes(Arc::new(Only(id)));
    let expected = terrain(&fixed, None);
    let actual = terrain(&plugin, Some(id));

    let mut counts: BTreeMap<&'static str, u64> = BTreeMap::new();
    let mut differing = Vec::new();
    for (e, a) in expected.iter().zip(&actual) {
        let pos = e.pos();
        for x in pos.min_block_x()..pos.min_block_x() + 16 {
            for z in pos.min_block_z()..pos.min_block_z() + 16 {
                for y in -64..320 {
                    let (want, got) = (e.block(x, y, z), a.block(x, y, z));
                    let state = want.block();
                    let key = if want.is_air() || !want.fluid_state().is_empty() {
                        "air or fluid"
                    } else {
                        state.name()
                    };
                    *counts.entry(key).or_default() += 1;
                    if want != got && differing.len() < 20 {
                        differing.push(format!("{x} {y} {z}: {want:?} / plugin {got:?}"));
                    }
                }
            }
        }
    }
    assert!(
        differing.is_empty(),
        "{biome}: plugin biome source terrain differs (first 20):\n{}",
        differing.join("\n")
    );
    counts
}

#[test]
fn plugin_biome_source_shapes_terrain_like_a_vanilla_source() {
    compare("minecraft:the_void");
    let counts = compare("minecraft:desert");
    let vanilla: BTreeMap<&str, u64> = [
        ("air or fluid", 4_516_673),
        ("minecraft:bedrock", 49_164),
        ("minecraft:copper_ore", 963),
        ("minecraft:deepslate", 788_422),
        ("minecraft:deepslate_iron_ore", 20),
        ("minecraft:granite", 5_422),
        ("minecraft:gravel", 2_601),
        ("minecraft:raw_copper_block", 18),
        ("minecraft:raw_iron_block", 2),
        ("minecraft:sand", 47_501),
        ("minecraft:sandstone", 146_176),
        ("minecraft:stone", 733_428),
        ("minecraft:tuff", 1_066),
    ]
    .into_iter()
    .collect();
    assert_eq!(
        counts, vanilla,
        "fixed desert terrain differs from Vanilla 26.4"
    );
}
