//! The mobs chunk generation places with structures against Vanilla: `structure_mobs.json`
//! (recorded by `StructureGoldens.java`) holds what a new chunk saves of them. Every area is
//! decorated in the recorded order on fresh chunks with the server's [`GeneratedMobs`].
//!
//! Vanilla draws the start values from the region's random, which the seed fixes; what a mob
//! draws from its own random is not in the golden. `HYBRID_STRUCTURE` (e.g.
//! `minecraft:mansion`) limits the test to one structure.

#![allow(
    clippy::unwrap_used,
    reason = "tests may unwrap, index and do unchecked arithmetic on the values they build"
)]

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use hybrid_base::{ChunkPos, jcast};
use hybrid_game::mob::GeneratedMobs;
use hybrid_game::survival::Difficulty;
use hybrid_nbt::{Compound, Tag};
use hybrid_test::game_world::{GameWorld, vanilla_packs};
use hybrid_test::scenario::Scenario;
use hybrid_worldgen::feature::mobs::StructureMobs;
use hybrid_worldgen::generator::FeatureSteps;
use hybrid_worldgen::generator::regions::Surroundings;
use hybrid_worldgen::{
    DimensionSpec, NeighbourBiomes, NeighbourStarts, ProtoChunk, ReferencedStarts,
    TerrainGenerator, TerrainJob,
};
use serde_json::{Value, json};

/// Differences listed per area.
const MAX_DIFFS: usize = 25;

fn int(v: &Value) -> i32 {
    jcast::l2i(v.as_i64().unwrap())
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn generator(area: &Value) -> TerrainGenerator {
    let dimension = area["dimension"].as_str().unwrap();
    let source = match dimension {
        "minecraft:end" => json!({"type": "minecraft:the_end"}),
        "minecraft:nether" => {
            json!({"type": "minecraft:multi_noise", "preset": "minecraft:nether"})
        }
        _ => json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"}),
    };
    let spec = DimensionSpec {
        noise_settings: dimension,
        biome_source: &source,
        min_y: int(&area["min_y"]),
        height: int(&area["height"]),
        has_sky_light: dimension == "minecraft:overworld",
    };
    TerrainGenerator::new(vanilla_packs(), spec, area["seed"].as_i64().unwrap()).unwrap()
}

/// All chunks within `radius` of a chunk of `chunks`, row-major (z, then x).
fn around(chunks: &[ChunkPos], radius: i32) -> Vec<ChunkPos> {
    let mut out = BTreeSet::new();
    for c in chunks {
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                out.insert((c.z + dz, c.x + dx));
            }
        }
    }
    out.into_iter().map(|(z, x)| ChunkPos::new(x, z)).collect()
}

/// Decorates `decorated` in order on fresh chunks; returns the entities each one added.
fn decorate(
    generator: &TerrainGenerator,
    decorated: &[ChunkPos],
    mobs: &dyn StructureMobs,
) -> Vec<Vec<Compound>> {
    let by_pos = |chunks: Vec<ProtoChunk>| -> HashMap<ChunkPos, ProtoChunk> {
        chunks.into_iter().map(|c| (c.pos(), c)).collect()
    };
    let mut starts: Vec<ProtoChunk> = around(decorated, 10)
        .into_iter()
        .map(|p| generator.new_chunk(p))
        .collect();
    generator.generate_structure_starts(&mut starts);
    let starts = by_pos(starts);
    let mut biomes: Vec<ProtoChunk> = around(decorated, 2)
        .into_iter()
        .map(|p| {
            let mut chunk = starts[&p].clone();
            let neighbours =
                NeighbourStarts::collect(p, |dx, dz| &starts[&ChunkPos::new(p.x + dx, p.z + dz)]);
            generator.generate_structure_references(&mut chunk, &neighbours);
            chunk
        })
        .collect();
    generator.generate_biomes(&mut biomes);
    let biomes = by_pos(biomes);
    let mut jobs: Vec<TerrainJob> = around(decorated, 1)
        .into_iter()
        .map(|p| TerrainJob {
            chunk: biomes[&p].clone(),
            neighbours: NeighbourBiomes::collect(|dx, dz| {
                &biomes[&ChunkPos::new(p.x + dx, p.z + dz)]
            }),
            structures: ReferencedStarts::collect(&biomes[&p], |p| &starts[&p]),
            blender: None,
        })
        .collect();
    generator.generate_terrain(&mut jobs);
    let mut chunks: Vec<ProtoChunk> = jobs.into_iter().map(|j| j.chunk).collect();

    decorated
        .iter()
        .map(|center| {
            let structures = ReferencedStarts::collect(&biomes[center], |p| &starts[&p]);
            let before: Vec<usize> = chunks.iter().map(|c| c.entities().len()).collect();
            let region: [&mut ProtoChunk; 9] = chunks
                .iter_mut()
                .filter(|c| (c.pos().x - center.x).abs() <= 1 && (c.pos().z - center.z).abs() <= 1)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            let surroundings = Surroundings {
                mobs: Some(mobs),
                ..Surroundings::default()
            };
            let steps = FeatureSteps::ALL;
            generator.generate_features_steps(region, &structures, steps, surroundings);
            chunks
                .iter()
                .zip(before)
                .flat_map(|(c, n)| c.entities()[n..].iter().cloned())
                .collect()
        })
        .collect()
}

/// Whether two numbers are the same in the tag's type.
fn same_number(tag: &Tag, golden: &Value) -> bool {
    match tag {
        Tag::Float(v) => golden.as_f64().is_some_and(|g| jcast::d2f(g) == *v),
        Tag::Double(v) => golden.as_f64() == Some(*v),
        Tag::Byte(v) => golden.as_i64() == Some(i64::from(*v)),
        Tag::Short(v) => golden.as_i64() == Some(i64::from(*v)),
        Tag::Int(v) => golden.as_i64() == Some(i64::from(*v)),
        Tag::Long(v) => golden.as_i64() == Some(*v),
        _ => false,
    }
}

fn diff(path: &str, tag: &Tag, golden: &Value, out: &mut Vec<String>) {
    let ints = |values: &mut dyn Iterator<Item = i64>| {
        list(golden).iter().map(Value::as_i64).eq(values.map(Some))
    };
    let same = match tag {
        Tag::String(v) => golden.as_str() == Some(v.as_str()),
        Tag::ByteArray(v) => ints(&mut v.iter().map(|&b| i64::from(b))),
        Tag::IntArray(v) => ints(&mut v.iter().map(|&b| i64::from(b))),
        Tag::LongArray(v) => ints(&mut v.iter().copied()),
        Tag::List(items) if golden.is_array() && items.0.len() == list(golden).len() => {
            for (i, (t, g)) in items.0.iter().zip(list(golden)).enumerate() {
                diff(&format!("{path}[{i}]"), t, g, out);
            }
            return;
        }
        Tag::Compound(compound) if golden.is_object() => {
            compound_diff(path, compound, golden, out);
            return;
        }
        number => same_number(number, golden),
    };
    if !same {
        out.push(format!("{path}: {tag:?}, expected {golden}"));
    }
}

/// Attributes that a tick or a load of the mob creates (`Piglin.setBaby`, `removeFrost`): a mob
/// that was never in a world may lack them.
fn created_later(mob: &str, attribute: &str) -> bool {
    attribute == "minecraft:movement_speed"
        || attribute == "minecraft:attack_damage" && mob.contains("hoglin")
}

/// The attributes of a mob by name: their order follows a hash map in Vanilla.
fn attributes(golden: &Value) -> HashMap<&str, &Value> {
    list(golden)
        .iter()
        .map(|a| (a["id"].as_str().unwrap(), a))
        .collect()
}

fn compound_diff(path: &str, compound: &Compound, golden: &Value, out: &mut Vec<String>) {
    let expected = golden.as_object().unwrap();
    for (key, value) in compound.iter() {
        let at = format!("{path}.{key}");
        match (expected.get(key), value) {
            (Some(g), Tag::List(ours)) if key == "attributes" => {
                let mut g = attributes(g);
                for a in ours.0.iter().filter_map(Tag::as_compound) {
                    let id = a.get("id").and_then(Tag::as_str).unwrap();
                    match g.remove(id) {
                        Some(g) => compound_diff(&format!("{at}[{id}]"), a, g, out),
                        None if created_later(path, id) => {}
                        None => out.push(format!("{at}[{id}]: {a:?} not expected")),
                    }
                }
                g.retain(|id, _| !created_later(path, id));
                out.extend(g.iter().map(|(id, g)| format!("{at}[{id}]: missing, {g}")));
            }
            (Some(g), _) => diff(&at, value, g, out),
            (None, _) => out.push(format!("{at}: {value:?} not expected")),
        }
    }
    for (key, g) in expected.iter().filter(|(k, _)| compound.get(k).is_none()) {
        out.push(format!("{path}.{key}: missing, expected {g}"));
    }
}

/// The kind and position of a saved mob.
fn site(mob: &Value) -> String {
    format!("{} {}", mob["id"], mob["Pos"])
}

fn site_of(mob: &Compound) -> String {
    let id = mob.get("id").and_then(Tag::as_str).unwrap_or_default();
    format!(
        "{} {}",
        json!(id),
        json!(hybrid_worldgen::feature::region::entity_pos(mob))
    )
}

/// Leaves out what the golden leaves out (`StructureGoldens.stripOwnRandom`).
fn strip_own_random(mob: &mut Compound) {
    const ZOMBIES: [&str; 5] = [
        "minecraft:zombie",
        "minecraft:zombie_villager",
        "minecraft:husk",
        "minecraft:drowned",
        "minecraft:zombified_piglin",
    ];
    mob.remove("UUID");
    mob.remove("EggLayTime");
    let id = mob.get("id").and_then(Tag::as_str).unwrap_or_default();
    if ZOMBIES.contains(&id) {
        mob.remove("Health");
        mob.remove("CanBreakDoors");
        if let Some(Tag::List(attributes)) = mob.get_mut("attributes") {
            attributes.0.retain(|a| {
                let id = a.as_compound().and_then(|a| a.get("id")?.as_str());
                !matches!(
                    id,
                    Some(
                        "minecraft:knockback_resistance"
                            | "minecraft:spawn_reinforcements"
                            | "minecraft:max_health"
                    )
                )
            });
            for a in &mut attributes.0 {
                if let Tag::Compound(a) = a
                    && let Some(Tag::List(modifiers)) = a.get_mut("modifiers")
                {
                    modifiers.0.retain(|m| {
                        let id = m.as_compound().and_then(|m| m.get("id")?.as_str());
                        id == Some("minecraft:random_spawn_bonus")
                    });
                }
            }
        }
    }
    if let Some(Tag::List(passengers)) = mob.get_mut("Passengers") {
        for p in &mut passengers.0 {
            if let Tag::Compound(p) = p {
                strip_own_random(p);
            }
        }
    }
}

/// The differences of one area and its number of mobs.
fn area_diff(area: &Value) -> (Vec<String>, usize) {
    let scenario = Scenario::parse(
        "structure_mobs",
        r#"{"region": [[0, -61, 0], [15, -55, 15]], "ticks": 1}"#,
    )
    .unwrap();
    let mut world = GameWorld::new(&scenario.world).unwrap();
    let level = world.level();
    level.settings.difficulty = match area["difficulty"].as_str() {
        Some("hard") => Difficulty::Hard,
        _ => Difficulty::Easy,
    };
    level.settings.overworld_clock_time = area["clock"].as_i64().unwrap();
    level.settings.moon_brightness = 1.0;
    level.set_game_time(0);
    let dimension = match area["dimension"].as_str() {
        Some("minecraft:nether") => "minecraft:the_nether",
        Some("minecraft:end") => "minecraft:the_end",
        _ => "minecraft:overworld",
    };
    let rules = GeneratedMobs::new(level, dimension);
    let decorated: Vec<ChunkPos> = list(&area["decorated"])
        .iter()
        .map(|p| ChunkPos::new(int(&p[0]), int(&p[1])))
        .collect();
    let mut added = decorate(&generator(area), &decorated, &*rules);
    let mut out = Vec::new();
    let finalized = area["structure"].as_str() != Some("minecraft:igloo");
    let golden = list(&area["mobs"]);
    for entry in golden {
        let (chunk, mob) = (
            &mut added[usize::try_from(int(&entry[0])).unwrap()],
            &entry[1],
        );
        let Some(at) = chunk.iter().position(|m| site_of(m) == site(mob)) else {
            out.push(format!("{} not added", site(mob)));
            continue;
        };
        let mut ours = chunk.remove(at);
        strip_own_random(&mut ours);
        // The mobs of igloos get no start values: Hybrid keeps the template's data, the load
        // into the world fills in the rest.
        let expected = mob.as_object().unwrap();
        if !finalized {
            let mut stored = Compound::new();
            for (key, value) in ours.iter().filter(|(k, _)| expected.contains_key(*k)) {
                // The template's trades have their defaults written out.
                if key != "Offers" {
                    stored.insert(key, value.clone());
                }
            }
            ours = stored;
            let kept = expected.iter().filter(|(k, _)| ours.get(k).is_some());
            let kept: Value = kept.map(|(k, v)| (k.clone(), v.clone())).collect();
            compound_diff(&site(mob), &ours, &kept, &mut out);
            continue;
        }
        compound_diff(&site(mob), &ours, mob, &mut out);
    }
    (out, golden.len())
}

#[test]
fn structure_mobs_start_like_vanilla() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../hybrid-worldgen/tests/goldens/structure_mobs.json"
    );
    let golden: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let only = std::env::var("HYBRID_STRUCTURE").ok();
    let areas: Vec<&Value> = list(&golden["areas"])
        .iter()
        .filter(|a| only.is_none() || a["structure"].as_str() == only.as_deref())
        .collect();
    vanilla_packs();
    let (next, results) = (AtomicUsize::new(0), Mutex::new((0, 0, String::new())));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get().min(8)) {
            s.spawn(|| {
                while let Some(area) = areas.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let (diffs, mobs) = area_diff(area);
                    let mut results = results.lock().unwrap();
                    results.0 += mobs;
                    results.1 += diffs.len();
                    if !diffs.is_empty() {
                        let name = format!("{} on {}", area["structure"], area["difficulty"]);
                        writeln!(results.2, "{name}: {} differences", diffs.len()).unwrap();
                        for d in diffs.iter().take(MAX_DIFFS) {
                            writeln!(results.2, "    {d}").unwrap();
                        }
                    }
                }
            });
        }
    });
    let (mobs, differences, text) = results.into_inner().unwrap();
    println!("{mobs} mobs in {} areas\n{text}", areas.len());
    assert!(mobs > 0, "no golden area selected");
    assert_eq!(differences, 0, "differences to Vanilla:\n{text}");
}
