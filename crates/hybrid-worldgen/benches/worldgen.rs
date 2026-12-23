//! World generation steps of one overworld chunk (seed 1): the noise biomes of a 3 × 3 area,
//! and the terrain stage (noise fill with aquifers and surface rules) without and with the
//! carvers; the difference of the two terrain benchmarks is the carver step. Every iteration
//! takes a chunk no earlier iteration touched, so no shared corner cache makes it cheaper.
//!
//! `terrain_plugin_densities`: `terrain_noise_surface` with `minecraft:overworld/continents` and
//! `minecraft:overworld/sloped_cheese` replaced by plugin density functions (`hybrid.slots`
//! 1.8) that compute Vanilla's values with their own program: the cost of sampling through the
//! plugin interface against Vanilla's evaluation of the same functions.
//!
//! `packet_level/<level>`: libdeflate at `<level>` on the chunk packet bodies of eight generated
//! chunks (terrain with carvers, no features and no light), as the network writers (4, the
//! default) and the background recompression (`performance.chunks.packet-recompression`) use
//! it; the compressed bytes of every level go to stderr once.
//!
//! Needs the Vanilla data pack (`$HYBRID_CACHE`, default `<workspace>/target/vanilla-cache`,
//! extracted from the pinned server jar on first use).

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;

use hybrid_base::ChunkPos;
use hybrid_chunk::facts;
use hybrid_chunk::slots::{DensitySource, PluginDensity};
use hybrid_data::block::{BlockState, STATE_COUNT};
use hybrid_datapack::LoadedPacks;
use hybrid_worldgen::density::{DensityCompiler, DensityParser, FnId, Program, SamplerContext};
use hybrid_worldgen::settings::NoiseGeneratorSettings;
use hybrid_worldgen::template::StructureTemplateManager;
use hybrid_worldgen::volume::DensityVolume;
use hybrid_worldgen::{
    DimensionSpec, NeighbourBiomes, ProtoChunk, ReferencedStarts, TerrainGenerator, TerrainJob,
    TerrainSteps,
};
use microbench::{BatchSize, Bench, bench_group, bench_main};
use serde_json::json;

fn packs() -> LoadedPacks {
    let cache = std::env::var_os("HYBRID_CACHE").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/vanilla-cache"),
        PathBuf::from,
    );
    let jar = std::env::var_os("HYBRID_SERVER_JAR").map(PathBuf::from);
    let pack = hybrid_datapack::vanilla::ensure_vanilla_pack(&cache, jar.as_deref()).unwrap();
    let packs = hybrid_datapack::load(&[pack.as_path()]).unwrap();
    let motion =
        hybrid_worldgen::blocks::BlockSet::from_tag(&packs, "minecraft:blocks_motion_in_heightmap");
    let motion_no_leaves = hybrid_worldgen::blocks::BlockSet::from_tag(
        &packs,
        "minecraft:blocks_motion_in_heightmap_no_leaves",
    );
    let flags: Vec<u8> = (0..STATE_COUNT)
        .map(|id| {
            let state = BlockState(u16::try_from(id).unwrap());
            let mut f = 0;
            if state.is_air() {
                f |= facts::AIR;
            }
            if state.random_ticks() {
                f |= facts::RANDOM_TICKING;
            }
            if !state.fluid_state().is_empty() {
                f |= facts::FLUID;
            }
            if motion.contains(state) {
                f |= facts::BLOCKS_MOTION;
            }
            if motion_no_leaves.contains(state) {
                f |= facts::BLOCKS_MOTION_NO_LEAVES;
            }
            f
        })
        .collect();
    let biome_count = packs
        .registry("minecraft:worldgen/biome")
        .map_or(0, |r| u32::try_from(r.entries().len()).unwrap());
    facts::install(facts::Tables {
        block_flags: Box::leak(flags.into_boxed_slice()),
        biome_count,
    });
    packs
}

/// The overworld's terrain generator, seed 1.
fn overworld(packs: &LoadedPacks) -> TerrainGenerator {
    overworld_with(packs, &[])
}

/// The overworld's terrain generator, seed 1, sampling `densities` for what they replace.
fn overworld_with(packs: &LoadedPacks, densities: &[PluginDensity]) -> TerrainGenerator {
    let source = json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"});
    let mut settings = NoiseGeneratorSettings::load(packs, "minecraft:overworld").unwrap();
    settings.replace_densities(packs, densities).unwrap();
    TerrainGenerator::with_settings(
        packs,
        DimensionSpec {
            noise_settings: "minecraft:overworld",
            biome_source: &source,
            min_y: -64,
            height: 384,
            has_sky_light: true,
        },
        settings,
        1,
        Arc::new(StructureTemplateManager::new(packs)),
    )
    .unwrap()
}

/// A plugin density function computing a Vanilla function with its own program, as a plugin
/// computes its own: one sampling context per thread.
#[derive(Debug)]
struct Vanilla {
    program: Program,
    function: FnId,
}

impl DensitySource for Vanilla {
    fn sample(&self, min: [i32; 3], step: [i32; 3], count: [i32; 3], out: &mut [f32]) {
        thread_local! {
            static CONTEXT: RefCell<SamplerContext> = RefCell::new(SamplerContext::new(true));
        }
        let volume = DensityVolume::with_step(
            count[0], count[1], count[2], min[0], min[1], min[2], step[0], step[1], step[2],
        );
        CONTEXT.with_borrow_mut(|ctx| {
            ctx.reset();
            self.program.sample_volume(ctx, self.function, out, &volume);
        });
    }
}

/// The plugin density function replacing the Vanilla entry `id` by its own value.
fn vanilla_density(packs: &LoadedPacks, vanilla: &TerrainGenerator, id: &str) -> PluginDensity {
    let function = DensityParser::new(packs).reference(id).unwrap();
    let mut compiler = DensityCompiler::new(vanilla.random_state());
    let compiled = compiler.compile(&function);
    let mut program = compiler.finish();
    program.bind_kernels(&hybrid_worldgen::density_kernels::KERNELS);
    PluginDensity {
        target: id.to_owned(),
        function: format!("bench:{}", id.replace(':', "_")),
        min: function.range().min().max(-1e6),
        max: function.range().max().min(1e6),
        axes: function.domain_axes(),
        wraps: false,
        key: None,
        source: Arc::new(Vanilla {
            program,
            function: compiled,
        }),
    }
}

/// A plugin density function that wraps what it replaces and returns its input unchanged.
#[derive(Debug)]
struct PassThrough;

impl DensitySource for PassThrough {
    fn sample(&self, _: [i32; 3], _: [i32; 3], _: [i32; 3], _: &mut [f32]) {}
}

/// The plugin density function wrapping the Vanilla entry `id` and passing it through.
fn pass_through(id: &str) -> PluginDensity {
    PluginDensity {
        target: id.to_owned(),
        function: format!("bench:wrap_{}", id.replace([':', '/'], "_")),
        min: 0.0,
        max: 0.0,
        axes: 0,
        wraps: true,
        key: None,
        source: Arc::new(PassThrough),
    }
}

/// The 3 × 3 chunks around `center`, fresh.
fn area(generator: &TerrainGenerator, center: ChunkPos) -> Vec<ProtoChunk> {
    (0..9)
        .map(|i| generator.new_chunk(ChunkPos::new(center.x + i % 3 - 1, center.z + i / 3 - 1)))
        .collect()
}

/// The terrain job of the chunk `center`, with its neighbours' biomes.
fn job(generator: &TerrainGenerator, center: ChunkPos) -> TerrainJob {
    let mut area = area(generator, center);
    generator.generate_biomes(&mut area);
    let neighbours =
        NeighbourBiomes::collect(|dx, dz| &area[usize::try_from((dz + 1) * 3 + dx + 1).unwrap()]);
    TerrainJob {
        chunk: area.swap_remove(4),
        neighbours,
        structures: ReferencedStarts::empty(),
        blender: None,
    }
}

fn worldgen(c: &mut Bench) {
    let mut group = c.benchmark_group("worldgen");
    let packs = packs();
    let generator = overworld(&packs);
    let densities = [
        "minecraft:overworld/continents",
        "minecraft:overworld/sloped_cheese",
    ]
    .map(|id| vanilla_density(&packs, &generator, id));
    let plugin = overworld_with(&packs, &densities);
    let caves = [
        "minecraft:overworld/caves/entrances",
        "minecraft:overworld/caves/pillars",
        "minecraft:overworld/caves/noodle",
        "minecraft:overworld/caves/spaghetti_2d",
    ]
    .map(pass_through);
    let wrapped = overworld_with(&packs, &caves);
    // Chunks three apart share no border; every iteration takes the next one.
    let mut next = 0;
    let mut fresh = || {
        next += 3;
        ChunkPos::new(next, 7)
    };
    group.bench_function("biomes_3x3", |b| {
        b.iter_batched_ref(
            || area(&generator, fresh()),
            |area| generator.generate_biomes(area),
            BatchSize::SmallInput,
        );
    });
    for (name, carvers) in [
        ("terrain_noise_surface", false),
        ("terrain_with_carvers", true),
    ] {
        let steps = TerrainSteps {
            carvers,
            ..TerrainSteps::ALL
        };
        group.bench_function(name, |b| {
            b.iter_batched_ref(
                || [job(&generator, fresh())],
                |jobs| generator.generate_terrain_steps(jobs, steps, &mut |_, _| {}),
                BatchSize::SmallInput,
            );
        });
    }
    let steps = TerrainSteps {
        carvers: false,
        ..TerrainSteps::ALL
    };
    group.bench_function("terrain_plugin_densities", |b| {
        b.iter_batched_ref(
            || [job(&plugin, fresh())],
            |jobs| plugin.generate_terrain_steps(jobs, steps, &mut |_, _| {}),
            BatchSize::SmallInput,
        );
    });
    group.bench_function("terrain_wrapped_cave_densities", |b| {
        b.iter_batched_ref(
            || [job(&wrapped, fresh())],
            |jobs| wrapped.generate_terrain_steps(jobs, steps, &mut |_, _| {}),
            BatchSize::SmallInput,
        );
    });
    group.finish();
}

/// The chunk packet bodies of eight generated chunks.
fn packet_bodies(packs: &LoadedPacks) -> Vec<Vec<u8>> {
    let generator = overworld(packs);
    (0..8)
        .map(|i| {
            let pos = ChunkPos::new(3 * i, -11);
            let mut jobs = [job(&generator, pos)];
            generator.generate_terrain_steps(&mut jobs, TerrainSteps::ALL, &mut |_, _| {});
            let [job] = jobs;
            let chunk = job.chunk.into_chunk();
            let mut body = Vec::new();
            hybrid_chunk::packet::encode_chunk_with_light(&mut body, pos.x, pos.z, &chunk, &[]);
            body
        })
        .collect()
}

fn packet_levels(c: &mut Bench) {
    let mut group = c.benchmark_group("packet_level");
    let bodies = packet_bodies(&packs());
    let raw: usize = bodies.iter().map(Vec::len).sum();
    let mut out = Vec::with_capacity(raw);
    for level in [4, 6, 9, 10, 11] {
        let mut codec = hybrid_protocol::compress::Codec::owned(level);
        let mut bytes = 0;
        for body in &bodies {
            out.clear();
            codec.compress(body, &mut out).unwrap();
            bytes += out.len();
        }
        eprintln!("packet_level/{level}: {bytes} bytes of {raw}");
        group.bench_function(level.to_string(), |b| {
            b.iter(|| {
                for body in &bodies {
                    out.clear();
                    codec.compress(body, &mut out).unwrap();
                }
                out.len()
            });
        });
    }
    group.finish();
}

bench_group!(benches, worldgen, packet_levels);
bench_main!(benches);
