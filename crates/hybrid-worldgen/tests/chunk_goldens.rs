//! Per-stage chunk parity with Vanilla: noise biomes, per-block biomes, then the terrain stage
//! (26.4: noise, material rules and carving mask in one pass) without and with the carving mask, compared by per-section hashes recorded by
//! `ChunkGoldens.java`.
#![allow(
    clippy::cast_possible_wrap,
    reason = "test data: golden counts, indices and hashes fit the target types"
)]

mod common;

use hybrid_base::jcast;
use std::collections::HashMap;

use hybrid_base::ChunkPos;
use hybrid_base::math::java_string_hash;
use hybrid_worldgen::proto::WgHeightmap;
use hybrid_worldgen::{
    DimensionSpec, NeighbourBiomes, ProtoChunk, ReferencedStarts, TerrainGenerator, TerrainJob,
    TerrainSteps,
};
use serde_json::{Value, json};

fn biome_source(dimension: &str) -> Value {
    match dimension {
        "minecraft:nether" => {
            json!({"type": "minecraft:multi_noise", "preset": "minecraft:nether"})
        }
        "minecraft:end" => json!({"type": "minecraft:the_end"}),
        _ => json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"}),
    }
}

fn biome_hash(generator: &TerrainGenerator, chunk: &ProtoChunk) -> i64 {
    let mut hash = 0_i64;
    let pos = chunk.pos();
    let min_quart = chunk.min_y() >> 2;
    for qy in min_quart..min_quart + (chunk.height() >> 2) {
        for qz in 0..4 {
            for qx in 0..4 {
                let biome = chunk.noise_biome((pos.x << 2) + qx, qy, (pos.z << 2) + qz);
                let name = &generator.biomes().get(biome).name;
                hash = hash
                    .wrapping_mul(31)
                    .wrapping_add(i64::from(java_string_hash(name)));
            }
        }
    }
    hash
}

/// Differences between a chunk and a golden snapshot, as readable lines.
fn compare(chunk: &ProtoChunk, golden: &Value) -> Vec<String> {
    let mut packed = chunk.clone();
    packed.pack_blocks();
    let chunk = &packed;
    let mut diffs = Vec::new();
    for (index, (section, expected)) in chunk
        .sections()
        .iter()
        .zip(golden["sections"].as_array().unwrap())
        .enumerate()
    {
        let mut hash = 0_i64;
        for y in 0..16 {
            for z in 0..16 {
                for x in 0..16 {
                    hash = hash
                        .wrapping_mul(31)
                        .wrapping_add(i64::from(section.block(x, y, z)));
                }
            }
        }
        if hash != expected.as_i64().unwrap() {
            diffs.push(format!(
                "section {index} (y {})",
                chunk.min_y() + jcast::len(index) * 16
            ));
        }
    }
    for (map, key) in [
        (WgHeightmap::WorldSurface, "world_surface_wg"),
        (WgHeightmap::OceanFloor, "ocean_floor_wg"),
    ] {
        let mut hash = 0_i64;
        for z in 0..16 {
            for x in 0..16 {
                hash = hash
                    .wrapping_mul(31)
                    .wrapping_add(i64::from(chunk.height_at(map, x, z)));
            }
        }
        if hash != golden[key].as_i64().unwrap() {
            diffs.push(format!("heightmap {key}"));
        }
    }
    let mut lists: Vec<Vec<i16>> = vec![Vec::new(); chunk.sections().len()];
    for &(x, y, z) in chunk.post_processing() {
        let packed = (x & 15) | ((y & 15) << 4) | ((z & 15) << 8);
        lists[chunk.section_index(y)].push(jcast::i2s(packed));
    }
    for (index, (list, expected)) in lists
        .iter()
        .zip(golden["post_processing"].as_array().unwrap())
        .enumerate()
    {
        let hash = list
            .iter()
            .fold(0_i64, |h, &v| h.wrapping_mul(31).wrapping_add(i64::from(v)));
        if list.len() as i64 != expected[0].as_i64().unwrap()
            || hash != expected[1].as_i64().unwrap()
        {
            diffs.push(format!(
                "post processing of section {index}: {} marks, expected {}",
                list.len(),
                expected[0]
            ));
        }
    }
    diffs
}

#[test]
fn chunks_match_vanilla() {
    let packs = common::packs();
    let golden = common::golden("chunk");
    let mut generators: HashMap<(String, i64), TerrainGenerator> = HashMap::new();
    let mut failures = Vec::new();
    for case in golden["chunks"].as_array().unwrap() {
        let dimension = case["dimension"].as_str().unwrap();
        let seed = case["seed"].as_i64().unwrap();
        let generator = generators
            .entry((dimension.to_owned(), seed))
            .or_insert_with(|| {
                let source = biome_source(dimension);
                let spec = DimensionSpec {
                    noise_settings: dimension,
                    biome_source: &source,
                    min_y: jcast::l2i(case["min_y"].as_i64().unwrap()),
                    height: jcast::l2i(case["height"].as_i64().unwrap()),
                    has_sky_light: dimension == "minecraft:overworld",
                };
                TerrainGenerator::new(packs, spec, seed).expect("generator")
            });
        let center = ChunkPos::new(
            jcast::l2i(case["x"].as_i64().unwrap()),
            jcast::l2i(case["z"].as_i64().unwrap()),
        );
        let label = format!("{dimension} seed {seed} chunk {} {}", center.x, center.z);

        let mut area: Vec<ProtoChunk> = (0..9)
            .map(|i| generator.new_chunk(ChunkPos::new(center.x + i % 3 - 1, center.z + i / 3 - 1)))
            .collect();
        generator.generate_biomes(&mut area);
        if biome_hash(generator, &area[4]) != case["biomes"].as_i64().unwrap() {
            failures.push(format!("{label}: biomes differ"));
            continue;
        }
        let neighbours =
            NeighbourBiomes::collect(|dx, dz| &area[jcast::index((dz + 1) * 3 + dx + 1)]);
        let mut block_hash = 0_i64;
        for y in area[4].min_y()..=area[4].max_y() {
            for z in 0..16 {
                for x in 0..16 {
                    let at = ((center.x << 4) + x, y, (center.z << 4) + z);
                    let biome = generator.block_biome(&neighbours, center, at);
                    let name = &generator.biomes().get(biome).name;
                    block_hash = block_hash
                        .wrapping_mul(31)
                        .wrapping_add(i64::from(java_string_hash(name)));
                }
            }
        }
        if block_hash != case["block_biomes"].as_i64().unwrap() {
            failures.push(format!("{label}: block biomes differ"));
        }
        // The terrain stage without the carving mask, then with it, each on its own chunk.
        let mut step_failures = Vec::new();
        for (key, carvers) in [("surface", false), ("carvers", true)] {
            let mut jobs = [TerrainJob {
                chunk: area[4].clone(),
                neighbours: neighbours.clone(),
                structures: ReferencedStarts::empty(),
                blender: None,
            }];
            let steps = TerrainSteps {
                carvers,
                ..TerrainSteps::ALL
            };
            generator.generate_terrain_steps(&mut jobs, steps, &mut |_, _| {});
            for diff in compare(&jobs[0].chunk, &case[key]) {
                step_failures.push(format!("{label}: {key}: {diff}"));
            }
        }
        failures.extend(step_failures);
    }
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The `chunk-generator` slot, driven like the chunk runtime drives it (biomes for the 3×3
/// area, then terrain with the neighbours as snapshots), yields Vanilla's chunk.
#[test]
fn slot_chunk_matches_vanilla() {
    slot_chunk(false);
}

/// The same chunk built after its eight neighbours: it takes the interpolation corners on its
/// borders from what they sampled (#291) and is still Vanilla's chunk.
#[test]
fn slot_chunk_after_its_neighbours_matches_vanilla() {
    slot_chunk(true);
}

fn slot_chunk(neighbours_first: bool) {
    use hybrid_chunk::slots::{self, ChunkGenerator, ChunkStatus, Neighbours, WorldInfo};
    use hybrid_worldgen::VanillaChunkGenerator;
    use std::sync::Arc;

    let packs = common::packs();
    let golden = common::golden("chunk");
    let case = golden["chunks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["dimension"] == "minecraft:overworld" && c["seed"].as_i64() != Some(0))
        .expect("an overworld case");
    let seed = case["seed"].as_i64().unwrap();
    let (min_y, height) = (
        jcast::l2i(case["min_y"].as_i64().unwrap()),
        jcast::l2i(case["height"].as_i64().unwrap()),
    );
    let source = biome_source("minecraft:overworld");
    let spec = DimensionSpec {
        noise_settings: "minecraft:overworld",
        biome_source: &source,
        min_y,
        height,
        has_sky_light: true,
    };
    let terrain = TerrainGenerator::new(packs, spec, seed).expect("generator");
    let biomes: Arc<[String]> = terrain
        .biomes()
        .all()
        .iter()
        .map(|b| b.name.clone())
        .collect();
    let world = WorldInfo {
        dimension: "minecraft:overworld".to_owned(),
        dir: std::env::temp_dir(),
        min_y,
        height: height.cast_unsigned(),
        seed,
        has_sky_light: true,
        default_biome: terrain.biomes().id_of("minecraft:plains").unwrap(),
        biomes,
        air: 0,
    };
    let generator = VanillaChunkGenerator::new(terrain, world);
    let center = ChunkPos::new(
        jcast::l2i(case["x"].as_i64().unwrap()),
        jcast::l2i(case["z"].as_i64().unwrap()),
    );
    let mut area: Vec<slots::ProtoChunk> = (0..25)
        .map(|i| generator.new_chunk(ChunkPos::new(center.x + i % 5 - 2, center.z + i / 5 - 2)))
        .collect();
    generator.generate(
        ChunkStatus::Biomes,
        &mut area,
        &mut Neighbours::new(&mut []),
    );
    for chunk in &mut area {
        chunk.status = ChunkStatus::Biomes;
    }
    let mut target = [area.swap_remove(12)];
    let mut snapshots: Vec<Arc<slots::ProtoChunk>> = area.into_iter().map(Arc::new).collect();
    if neighbours_first {
        for i in 0..9 {
            let pos = ChunkPos::new(center.x + i % 3 - 1, center.z + i / 3 - 1);
            if pos == center {
                continue;
            }
            let at = snapshots.iter().position(|c| c.pos == pos).unwrap();
            let mut neighbour = [slots::ProtoChunk::clone(&snapshots[at])];
            let mut around: Vec<Arc<slots::ProtoChunk>> = snapshots
                .iter()
                .filter(|c| c.pos != pos)
                .cloned()
                .chain(std::iter::once(Arc::new(target[0].clone())))
                .collect();
            generator.generate(
                ChunkStatus::Terrain,
                &mut neighbour,
                &mut Neighbours::new(&mut around),
            );
        }
    }
    generator.generate(
        ChunkStatus::Terrain,
        &mut target,
        &mut Neighbours::new(&mut snapshots),
    );

    let expected = case["carvers"]["sections"].as_array().unwrap();
    // The chunk keeps its blocks dense until it is full (#291 D).
    let chunk = &target[0].chunk;
    assert!(chunk.is_dense());
    assert_eq!(chunk.section_count(), expected.len());
    for (index, expected) in expected.iter().enumerate() {
        let section = chunk.section_blocks(index);
        let mut hash = 0_i64;
        for y in 0..16 {
            for z in 0..16 {
                for x in 0..16 {
                    hash = hash
                        .wrapping_mul(31)
                        .wrapping_add(i64::from(section.block(x, y, z)));
                }
            }
        }
        assert_eq!(hash, expected.as_i64().unwrap(), "section {index}");
    }
}

/// Terrain built on several threads at once with one generator (as the chunk runtime does when
/// players move fast), in a scattered order, is the terrain each chunk gets on its own (#367).
#[test]
fn concurrent_terrain_matches_alone() {
    const SIDE: i32 = 10;
    use std::sync::Mutex;

    let packs = common::packs();
    let source = biome_source("minecraft:overworld");
    let spec = DimensionSpec {
        noise_settings: "minecraft:overworld",
        biome_source: &source,
        min_y: -64,
        height: 384,
        has_sky_light: true,
    };
    let seed = 367;
    let shared = TerrainGenerator::new(packs, spec, seed).expect("generator");
    let alone = TerrainGenerator::new(packs, spec, seed).expect("generator");
    let mut area: Vec<ProtoChunk> = (0..(SIDE + 2) * (SIDE + 2))
        .map(|i| shared.new_chunk(ChunkPos::new(i % (SIDE + 2) - 1, i / (SIDE + 2) - 1)))
        .collect();
    shared.generate_biomes(&mut area);
    let job = |x: i32, z: i32| {
        let at = |dx: i32, dz: i32| jcast::index((z + 1 + dz) * (SIDE + 2) + x + 1 + dx);
        TerrainJob {
            chunk: area[at(0, 0)].clone(),
            neighbours: NeighbourBiomes::collect(|dx, dz| &area[at(dx, dz)]),
            structures: ReferencedStarts::empty(),
            blender: None,
        }
    };
    // A scattered order: every chunk once, neighbours far apart in it.
    let mut order: Vec<(i32, i32)> = (0..SIDE * SIDE).map(|i| (i % SIDE, i / SIDE)).collect();
    let mut state = 0x9E37_79B9_u32;
    for i in (1..order.len()).rev() {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        order.swap(i, state as usize % (i + 1));
    }
    let jobs = Mutex::new(order.iter().map(|&(x, z)| job(x, z)).collect::<Vec<_>>());
    let built = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                loop {
                    let Some(job) = jobs.lock().unwrap().pop() else {
                        break;
                    };
                    let mut batch = [job];
                    shared.generate_terrain(&mut batch);
                    let [job] = batch;
                    built.lock().unwrap().push(job.chunk);
                }
            });
        }
    });
    let mut failures = Vec::new();
    for chunk in built.into_inner().unwrap() {
        let pos = chunk.pos();
        alone.release_scratch();
        let mut batch = [job(pos.x, pos.z)];
        alone.generate_terrain(&mut batch);
        let expected = &batch[0].chunk;
        let differ = (chunk.min_y()..=chunk.max_y())
            .flat_map(|y| (0..256).map(move |i| (y, i)))
            .filter(|&(y, i)| {
                let (x, z) = ((pos.x << 4) + (i & 15), (pos.z << 4) + (i >> 4));
                chunk.block(x, y, z) != expected.block(x, y, z)
            })
            .count();
        if differ > 0 {
            failures.push(format!("chunk {} {}: {differ} blocks", pos.x, pos.z));
        }
    }
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
