//! The heightmaps of chunks a plugin's generator or populator writes blocks into: the four
//! final ones match the blocks of every finished chunk (recomputed from them), and the features
//! see the world generation ones of the whole terrain with the plugin's part of it, as in
//! Vanilla. A plugin written with the SDK runs through the plugin host, the generator adapter
//! and the chunk runtime.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test: a failed step fails it"
)]

#[path = "../../hybrid-worldgen/tests/common/mod.rs"]
mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::light::ChunkLight;
use hybrid_chunk::slots::{
    BuiltInChanges, ChunkGenerator, ChunkGeneratorProvider, ChunkStatus, LightEngine, Neighbours,
    NullCodec, NullStore, ProtoChunk, WorldInfo,
};
use hybrid_chunk::{Heightmap, HeightmapKind};
use hybrid_data::block::{BlockState, ids};
use hybrid_plugin::Concurrent;
use hybrid_plugin::abi::slots::{GenStepMask, gen_stage, gen_step};
use hybrid_plugin::prelude::{ConcurrentPlugin, Load, Result};
use hybrid_plugin::slots::{self, GenChunkView};
use hybrid_plugin_bridge::chunk_generator::create_named;
use hybrid_plugin_bridge::with_populators;
use hybrid_plugin_host::PluginHost;
use hybrid_world::chunks::{ChunkSettings, ChunkSlots, Chunks, InlineExecutor};
use hybrid_worldgen::generator::FlatSettings;
use hybrid_worldgen::{DimensionSpec, SharedTerrain, TerrainGenerator, VanillaChunkGenerator};
use serde_json::json;

const ALL: u32 = gen_step::BIOMES
    | gen_step::NOISE
    | gen_step::SURFACE
    | gen_step::CAVES
    | gen_step::DECORATIONS
    | gen_step::STRUCTURES;

/// The generators: (id, built-in steps, own steps).
const GENERATORS: [(&str, u32, u32); 4] = [
    // Plants, leaves and holes over the finished terrain, also in the neighbours.
    ("populate", ALL, gen_step::POPULATE),
    // Changes after each built-in terrain part.
    (
        "hooks",
        ALL,
        gen_step::NOISE | gen_step::SURFACE | gen_step::CAVES | gen_step::POPULATE,
    ),
    // Its own terrain under the built-in decorations, with and without structure starts.
    (
        "terrain",
        gen_step::BIOMES | gen_step::DECORATIONS | gen_step::STRUCTURES,
        gen_step::NOISE | gen_step::CAVES | gen_step::POPULATE,
    ),
    (
        "terrain-only",
        gen_step::BIOMES | gen_step::DECORATIONS,
        gen_step::NOISE | gen_step::CAVES,
    ),
];

struct Generator(GenStepMask);

impl slots::ChunkGenerator for Generator {
    fn steps(&self) -> GenStepMask {
        self.0
    }

    fn step(&self, step: u32, chunks: &mut [GenChunkView<'_>]) -> Result<()> {
        for chunk in chunks {
            if step == gen_step::NOISE && self.0.built_in & gen_step::NOISE == 0 {
                let layer = chunk.width() * chunk.width();
                let blocks = chunk.blocks();
                blocks[..layer * 130].fill(state(ids::STONE.default_state()));
                blocks[layer * 130..layer * 131].fill(state(ids::GRASS_BLOCK.default_state()));
            } else {
                change_columns(chunk, step);
            }
        }
        Ok(())
    }
}

fn state(state: BlockState) -> u32 {
    u32::from(state.0)
}

/// Changes the top of some columns, others in each call: a plant, a tree top of leaves, a solid
/// block, or a hole down to a block below. Only every third area changes in the chunks around
/// its centre: a later write into a chunk would make its heightmaps anew.
fn change_columns(chunk: &mut GenChunkView<'_>, salt: u32) {
    let (w, height) = (chunk.width(), chunk.height() as usize);
    let seed = chunk
        .x()
        .wrapping_mul(31)
        .wrapping_add(chunk.z())
        .unsigned_abs()
        + salt;
    let around = (chunk.x() + chunk.z()).rem_euclid(3) == 0;
    let margin = if around { 0 } else { (w - 16) / 2 };
    let inside = margin..w - margin;
    let blocks = chunk.blocks();
    for column in 0..w * w {
        if !inside.contains(&(column % w)) || !inside.contains(&(column / w)) {
            continue;
        }
        let place = u32::try_from(column).unwrap() + seed;
        let hash = place.wrapping_mul(0x9E37_79B1) >> 16;
        if !hash.is_multiple_of(7) {
            continue;
        }
        let Some(top) = (0..height)
            .rev()
            .find(|y| blocks[y * w * w + column] != state(BlockState::AIR))
        else {
            continue;
        };
        let (from, count, block) = match (hash / 7) % 4 {
            0 => (top + 1, 1, ids::SHORT_GRASS),
            1 => (top + 3, 2, ids::OAK_LEAVES),
            2 => (top + 1, 1, ids::STONE),
            _ => (top.saturating_sub(5), 6, ids::AIR),
        };
        for y in (from..from + count).filter(|&y| y < height) {
            blocks[y * w * w + column] = state(block.default_state());
        }
    }
}

struct Heights;

impl ConcurrentPlugin for Heights {
    fn load(_load: &mut Load<Self, Concurrent>) -> Result<Self> {
        for (name, built_in, plugin) in GENERATORS {
            slots::Generator::named(name).register(move |_| {
                Ok(Box::new(Generator(GenStepMask {
                    size: hybrid_plugin::record_size::<GenStepMask>(),
                    built_in,
                    plugin,
                })))
            })?;
        }
        for stage in [gen_stage::AFTER_SURFACE, gen_stage::AFTER_FEATURES] {
            slots::populator(stage, move |_, chunks| {
                for chunk in chunks {
                    change_columns(chunk, 100 + stage);
                }
                Ok(())
            })?;
        }
        Ok(Heights)
    }
}

const MANIFEST: &str = r#"
id = "heights"
name = "heights"
version = "1.0.0"
api = "1.0"
library = "heights"
threading = "concurrent"
"#;

extern "C" fn entry() -> *const hybrid_plugin::abi::PluginInfo {
    hybrid_plugin::__private::info::<hybrid_plugin::__private::AsConcurrent<Heights>>()
}

/// The server's built-in generators.
struct BuiltIn(SharedTerrain);

impl ChunkGeneratorProvider for BuiltIn {
    fn create(&self, world: &WorldInfo) -> std::result::Result<Arc<dyn ChunkGenerator>, String> {
        Ok(Arc::new(VanillaChunkGenerator::new(
            self.0.clone(),
            world.clone(),
        )))
    }

    fn create_with(
        &self,
        world: &WorldInfo,
        _: &BuiltInChanges,
    ) -> std::result::Result<Arc<dyn ChunkGenerator>, String> {
        self.create(world)
    }
}

/// `inner`, noting after each features step the world generation heightmaps that are not those
/// of the chunk's blocks at the end of the terrain step.
struct Checked {
    inner: Arc<dyn ChunkGenerator>,
    terrain: Mutex<HashMap<ChunkPos, [Heightmap; 2]>>,
    wrong: Mutex<Vec<String>>,
}

impl ChunkGenerator for Checked {
    fn new_chunk(&self, pos: ChunkPos) -> ProtoChunk {
        self.inner.new_chunk(pos)
    }

    fn generate(
        &self,
        status: ChunkStatus,
        targets: &mut [ProtoChunk],
        neighbours: &mut Neighbours<'_>,
    ) {
        self.inner.generate(status, targets, neighbours);
        for target in targets {
            let mut kept = self.terrain.lock().unwrap();
            if status == ChunkStatus::Terrain {
                let maps = recomputed(target);
                let maps = [HeightmapKind::WorldSurface, HeightmapKind::OceanFloor]
                    .map(|kind| maps.chunk.heightmaps().get(kind).unwrap().clone());
                kept.insert(target.pos, maps);
            } else if status == ChunkStatus::Features {
                let state = target.generation.as_ref().expect("a decorated chunk");
                let state = state
                    .state
                    .downcast_ref::<hybrid_worldgen::proto::ProtoChunk>()
                    .unwrap();
                let kinds = [HeightmapKind::WorldSurfaceWg, HeightmapKind::OceanFloorWg];
                for (kind, expected) in kinds.into_iter().zip(&kept[&target.pos]) {
                    let min_y = target.chunk.min_y();
                    let count = (0u32..)
                        .zip(state.heights(kind))
                        .filter(|&(c, h)| h - min_y != expected.get(c & 15, c >> 4).cast_signed())
                        .count();
                    if count > 0 {
                        let at = target.pos;
                        let text = format!("{kind:?} of {at:?}: {count} columns");
                        self.wrong.lock().unwrap().push(text);
                    }
                }
            }
        }
    }
}

/// The chunk with heightmaps made anew from its blocks.
fn recomputed(chunk: &ProtoChunk) -> ProtoChunk {
    let mut chunk = chunk.clone();
    chunk.chunk.prime_heightmaps();
    chunk
}

struct NoLight;

impl LightEngine for NoLight {
    fn initialize_light(&self, _: &mut [ProtoChunk]) {}
    fn light_chunks(&self, _: &mut [ProtoChunk], _: &mut Neighbours<'_>) {}
    fn relight(&self, _: &[BlockPos], _: &Neighbours<'_>) -> Vec<(ChunkPos, ChunkLight)> {
        Vec::new()
    }
}

/// Generates 4×4 chunks and names the columns whose final heightmaps do not match the blocks.
fn wrong_columns(name: &str, info: &WorldInfo, generator: Arc<dyn ChunkGenerator>) -> Vec<String> {
    let generator = Arc::new(Checked {
        inner: generator,
        terrain: Mutex::default(),
        wrong: Mutex::default(),
    });
    let slots = ChunkSlots {
        store: Arc::new(NullStore),
        codec: Arc::new(NullCodec),
        generator: generator.clone(),
        light: Arc::new(NoLight),
        executor: Arc::new(InlineExecutor),
    };
    let mut chunks = Chunks::new(info.clone(), ChunkSettings::default(), slots);
    let area = || (0..4).flat_map(|x| (0..4).map(move |z| ChunkPos::new(x, z)));
    for pos in area() {
        chunks.add_ticket(pos, 31);
    }
    for _ in 0..50 {
        chunks.tick();
        chunks.end_tick();
    }
    let mut wrong = std::mem::take(&mut *generator.wrong.lock().unwrap());
    for pos in area() {
        let chunk = chunks.chunk(pos).expect("a finished chunk");
        let expected = recomputed(chunk);
        for kind in HeightmapKind::LIVE {
            let map = chunk.chunk.heightmaps().get(kind).unwrap();
            let expected = expected.chunk.heightmaps().get(kind).unwrap();
            let count = (0u32..256)
                .filter(|c| map.get(c & 15, c >> 4) != expected.get(c & 15, c >> 4))
                .count();
            if count > 0 {
                wrong.push(format!("{kind:?} of {pos:?}: {count} columns"));
            }
        }
    }
    wrong.iter().map(|text| format!("{name}: {text}")).collect()
}

fn terrains() -> (Vec<(&'static str, SharedTerrain)>, WorldInfo) {
    let packs = common::packs();
    let source = json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"});
    let spec = DimensionSpec {
        noise_settings: "minecraft:overworld",
        biome_source: &source,
        min_y: -64,
        height: 384,
        has_sky_light: true,
    };
    let noise = TerrainGenerator::new(packs, spec, 372).expect("generator");
    let templates = Arc::new(hybrid_worldgen::template::StructureTemplateManager::new(
        packs,
    ));
    let settings = FlatSettings {
        features: true,
        ..FlatSettings::classic()
    };
    let flat =
        TerrainGenerator::flat_with_templates(packs, &settings, -64, 384, true, 372, templates)
            .expect("flat generator");
    let info = WorldInfo {
        dimension: "minecraft:overworld".to_owned(),
        dir: std::env::temp_dir(),
        min_y: -64,
        height: 384,
        seed: 372,
        has_sky_light: true,
        default_biome: noise.biomes().id_of("minecraft:plains").unwrap(),
        biomes: noise
            .biomes()
            .all()
            .iter()
            .map(|b| b.name.clone())
            .collect(),
        air: 0,
    };
    (vec![("noise", noise.into()), ("flat", flat.into())], info)
}

#[test]
fn heightmaps_match_the_blocks_plugins_write_while_chunks_generate() {
    let host = PluginHost::empty();
    host.load_linked(MANIFEST, entry).expect("the plugin loads");
    let (terrains, info) = terrains();
    let mut generators = Vec::new();
    for (world, terrain) in terrains {
        for (name, ..) in GENERATORS {
            let named = host.named_generator(name).expect("registered");
            let built_in = BuiltIn(terrain.clone());
            let generator = create_named(&named, &info, ("world", 1), "", &built_in).unwrap();
            generators.push((format!("{world} {name}"), generator));
        }
        let populators = host.chunk_populators();
        assert_eq!(populators.len(), 2);
        let provider = with_populators(Box::new(BuiltIn(terrain)), populators);
        generators.push((
            format!("{world} populators"),
            provider.create(&info).unwrap(),
        ));
    }
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let runs: Vec<_> = generators
            .into_iter()
            .map(|(name, generator)| {
                let info = &info;
                scope.spawn(move || wrong_columns(&name, info, generator))
            })
            .collect();
        runs.into_iter()
            .flat_map(|run| run.join().unwrap())
            .collect()
    });
    assert_eq!(host.generator_failures().len(), 0);
    // The SDK's panic hook writes to the plugin log: the list goes to the test's output.
    println!("{}", wrong.join("\n"));
    assert!(wrong.is_empty(), "wrong heightmaps, see above");
}
