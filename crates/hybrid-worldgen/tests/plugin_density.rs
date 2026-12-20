//! A plugin's density functions (`hybrid.slots` 1.8) stand in for named density functions of
//! the noise settings ([`NoiseGeneratorSettings::replace_densities`]): plugin functions that
//! compute exactly Vanilla's own, sampled through the batch interface (the cell corners of the
//! interpolations, the columns of functions without Y), must give Vanilla's terrain block for
//! block, and targets the settings do not have are refused.
//!
//! Seed 914, chunks -2..2 × -2..2 of the overworld, `minecraft:overworld/continents` (a column
//! function: climate, offset, factor, jaggedness) and `minecraft:overworld/sloped_cheese` (the
//! 3D terrain density inside the final density) replaced.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use hybrid_base::{ChunkPos, jcast};
use hybrid_chunk::slots::{DensitySource, PluginDensity};
use hybrid_worldgen::density::{DensityCompiler, DensityParser, FnId, Program, SamplerContext};
use hybrid_worldgen::settings::NoiseGeneratorSettings;
use hybrid_worldgen::template::StructureTemplateManager;
use hybrid_worldgen::volume::DensityVolume;
use hybrid_worldgen::{
    DimensionSpec, NeighbourBiomes, ProtoChunk, ReferencedStarts, TerrainGenerator, TerrainJob,
};
use serde_json::json;

const SEED: i64 = 914;
/// Chunks `-RADIUS..RADIUS` on both axes.
const RADIUS: i32 = 2;

/// A "plugin" density function that computes a Vanilla function with its own program.
#[derive(Debug)]
struct Vanilla {
    program: Program,
    function: FnId,
    /// Calls and points sampled.
    calls: AtomicUsize,
    points: AtomicUsize,
}

impl DensitySource for Vanilla {
    fn sample(&self, min: [i32; 3], step: [i32; 3], count: [i32; 3], out: &mut [f32]) {
        let [sx, sy, sz] = count;
        let [mx, my, mz] = min;
        let [dx, dy, dz] = step;
        let volume = DensityVolume::with_step(sx, sy, sz, mx, my, mz, dx, dy, dz);
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.points.fetch_add(out.len(), Ordering::Relaxed);
        let mut ctx = SamplerContext::new(true);
        self.program
            .sample_volume(&mut ctx, self.function, out, &volume);
    }
}

fn spec(source: &serde_json::Value) -> DimensionSpec<'_> {
    DimensionSpec {
        noise_settings: "minecraft:overworld",
        biome_source: source,
        min_y: -64,
        height: 384,
        has_sky_light: true,
    }
}

/// The overworld generator with `densities` replaced.
fn generator(densities: &[PluginDensity]) -> Result<TerrainGenerator, String> {
    let packs = common::packs();
    let source = json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"});
    let mut settings =
        NoiseGeneratorSettings::load(packs, "minecraft:overworld").map_err(|e| e.to_string())?;
    settings
        .replace_densities(packs, densities)
        .map_err(|e| e.to_string())?;
    TerrainGenerator::with_settings(
        packs,
        spec(&source),
        settings,
        SEED,
        Arc::new(StructureTemplateManager::new(packs)),
    )
    .map_err(|e| e.to_string())
}

/// A plugin density function for `target` computing the Vanilla entry `id` of `vanilla`, and
/// its source.
fn vanilla_density(
    vanilla: &TerrainGenerator,
    target: &str,
    id: &str,
) -> (PluginDensity, Arc<Vanilla>) {
    let function = DensityParser::new(common::packs())
        .reference(id)
        .expect("entry");
    let range = function.range();
    let mut compiler = DensityCompiler::new(vanilla.random_state());
    let compiled = compiler.compile(&function);
    let source = Arc::new(Vanilla {
        program: compiler.finish(),
        function: compiled,
        calls: AtomicUsize::new(0),
        points: AtomicUsize::new(0),
    });
    let density = PluginDensity {
        target: target.to_owned(),
        function: format!("test:{}", id.replace(':', "_")),
        // Vanilla's range of a function reading `blend_offset` is unbounded.
        min: range.min().max(-1e6),
        max: range.max().min(1e6),
        axes: function.domain_axes(),
        source: Arc::clone(&source) as Arc<dyn DensitySource>,
    };
    (density, source)
}

/// The terrain of the area.
fn terrain(generator: &TerrainGenerator) -> Vec<ProtoChunk> {
    let side = 2 * RADIUS + 2;
    let mut biomes: Vec<ProtoChunk> = (0..side * side)
        .map(|i| generator.new_chunk(ChunkPos::new(i % side - RADIUS - 1, i / side - RADIUS - 1)))
        .collect();
    generator.generate_biomes(&mut biomes);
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

#[test]
fn vanilla_functions_through_plugins_give_vanilla_terrain() {
    let vanilla = generator(&[]).expect("vanilla generator");
    let (continents, continents_source) = vanilla_density(
        &vanilla,
        "minecraft:overworld/continents",
        "minecraft:overworld/continents",
    );
    let (cheese, cheese_source) = vanilla_density(
        &vanilla,
        "minecraft:overworld/sloped_cheese",
        "minecraft:overworld/sloped_cheese",
    );
    assert_eq!(continents.axes, 0b101, "continents is a column function");
    let plugin = generator(&[continents, cheese]).expect("plugin generator");
    let mut differing = Vec::new();
    let mut solid = 0u64;
    for (e, a) in terrain(&vanilla).iter().zip(&terrain(&plugin)) {
        let pos = e.pos();
        for x in pos.min_block_x()..pos.min_block_x() + 16 {
            for z in pos.min_block_z()..pos.min_block_z() + 16 {
                for y in -64..320 {
                    let (want, got) = (e.block(x, y, z), a.block(x, y, z));
                    solid += u64::from(!want.is_air() && want.fluid_state().is_empty());
                    if want != got && differing.len() < 20 {
                        differing.push(format!("{x} {y} {z}: {want:?} / plugin {got:?}"));
                    }
                }
            }
        }
    }
    assert!(solid > 0, "the area has terrain");
    // Vanilla's pointwise lookups (aquifer surface levels, carver biomes) ask the column
    // function point by point; the terrain density is sampled per cell corner volume.
    assert!(continents_source.calls.load(Ordering::Relaxed) > 0);
    let calls = cheese_source.calls.load(Ordering::Relaxed);
    let points = cheese_source.points.load(Ordering::Relaxed);
    assert!(
        calls > 0 && points > calls * 100,
        "{points} points in {calls} calls"
    );
    assert!(
        differing.is_empty(),
        "terrain with plugin density functions differs (first 20):\n{}",
        differing.join("\n")
    );
}

#[test]
fn unknown_targets_are_refused() {
    let vanilla = generator(&[]).expect("vanilla generator");
    let density =
        |target: &str| vanilla_density(&vanilla, target, "minecraft:overworld/continents").0;
    for target in ["no_such_field", "minecraft:overworld/no_such_function"] {
        let error = generator(&[density(target)]).expect_err("refused");
        assert!(error.contains(target), "{target}: {error}");
    }
    let twice = [density("continents"), density("continents")];
    assert!(generator(&twice).is_err(), "a target replaced twice");
}
