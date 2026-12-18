//! Comparison of decorated chunks with the Vanilla goldens.
#![allow(
    clippy::cast_possible_wrap,
    reason = "test data: golden counts, indices and hashes fit the target types"
)]

use super::*;
use hybrid_base::jcast;
use hybrid_base::math::java_string_hash;
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::HeightmapKind;
use hybrid_nbt::{Compound, Tag};
use hybrid_worldgen::feature::region::entity_pos;
use hybrid_worldgen::proto::ProtoTick;
use hybrid_worldgen::structure::structure::StructureKind;
use hybrid_worldgen::structure::{GenerationContext, LevelHeight, StructureState};
use hybrid_worldgen::{NeighbourBiomes, ProtoChunk, TerrainGenerator, TerrainJob};
use serde_json::Value;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// The recorded heightmaps, in golden order.
const HEIGHTMAPS: [(HeightmapKind, &str); 4] = [
    (HeightmapKind::WorldSurface, "WORLD_SURFACE"),
    (HeightmapKind::OceanFloor, "OCEAN_FLOOR"),
    (HeightmapKind::MotionBlocking, "MOTION_BLOCKING"),
    (
        HeightmapKind::MotionBlockingNoLeaves,
        "MOTION_BLOCKING_NO_LEAVES",
    ),
];

/// Count and hash of ticks as `FeatureGoldens.tickHash`: type name, x, y, z, priority.
fn tick_hash<T>(ticks: &[ProtoTick<T>], name: impl Fn(&T) -> &str) -> (i64, i64) {
    let mut hash = 0_i64;
    for tick in ticks {
        for v in [
            i64::from(java_string_hash(name(&tick.kind))),
            i64::from(tick.pos.x),
            i64::from(tick.pos.y),
            i64::from(tick.pos.z),
            i64::from(tick.priority),
        ] {
            hash = hash.wrapping_mul(31).wrapping_add(v);
        }
    }
    (ticks.len() as i64, hash)
}

/// Differences of a decorated chunk to its golden entry (`feature.json` decoration format plus
/// block entities with NBT).
fn decorated_chunk_diff(chunk: &ProtoChunk, golden: &Value, out: &mut Vec<String>) {
    let mut packed = chunk.clone();
    packed.pack_blocks();
    let chunk = &packed;
    let pos = chunk.pos();
    let at = format!("chunk [{}, {}]", pos.x, pos.z);
    for (index, (section, expected)) in chunk
        .sections()
        .iter()
        .zip(list(&golden["sections"]))
        .enumerate()
    {
        if section_hash(section) != int(expected) {
            out.push(format!(
                "{at} section {index} (y {}): blocks differ",
                chunk.min_y() + jcast::len(index) * 16
            ));
        }
    }
    for (i, (kind, name)) in HEIGHTMAPS.iter().enumerate() {
        let mut hash = 0_i64;
        for z in 0..16 {
            for x in 0..16 {
                hash = hash
                    .wrapping_mul(31)
                    .wrapping_add(i64::from(chunk.heightmap(*kind, x, z)));
            }
        }
        if hash != int(&golden["heightmaps"][i]) {
            out.push(format!("{at}: heightmap {name} differs"));
        }
    }
    for (index, (actual, expected)) in post_processing(chunk)
        .iter()
        .zip(list(&golden["post_processing"]))
        .enumerate()
    {
        if *actual != (int(&expected[0]), int(&expected[1])) {
            out.push(format!(
                "{at} section {index}: post-processing marks differ ({} marks, expected {})",
                actual.0, expected[0]
            ));
        }
    }
    let pair = |v: &Value| (int(&v[0]), int(&v[1]));
    let block_ticks = tick_hash(chunk.block_ticks().ticks(), |b| b.name());
    if block_ticks != pair(&golden["block_ticks"]) {
        out.push(format!(
            "{at}: block ticks differ ({} ticks, expected {})",
            block_ticks.0, golden["block_ticks"][0]
        ));
    }
    let fluid_ticks = tick_hash(chunk.fluid_ticks().ticks(), |f| {
        hybrid_data::registry::FLUID.name(*f).unwrap_or("")
    });
    if fluid_ticks != pair(&golden["fluid_ticks"]) {
        out.push(format!(
            "{at}: fluid ticks differ ({} ticks, expected {})",
            fluid_ticks.0, golden["fluid_ticks"][0]
        ));
    }
    block_entities_diff(chunk, list(&golden["block_entities"]), &at, out);
}

/// Block entities: positions and type ids, then the NBT where the golden has it
/// (`saveWithoutMetadata`; empty default compounds and lists of Vanilla are not required).
fn block_entities_diff(chunk: &ProtoChunk, golden: &[Value], at: &str, out: &mut Vec<String>) {
    let mut actual: Vec<(BlockPos, &Compound)> = chunk
        .block_entities()
        .iter()
        .map(|(p, t)| (*p, t))
        .collect();
    actual.sort_by_key(|(p, _)| (p.y, p.z, p.x));
    let id = |tag: &Compound| match tag.get("id") {
        Some(Tag::String(id)) => id.clone(),
        _ => String::new(),
    };
    let mut expected: HashMap<BlockPos, &Value> = golden
        .iter()
        .map(|e| {
            (
                BlockPos::new(
                    jcast::l2i(int(&e[0])),
                    jcast::l2i(int(&e[1])),
                    jcast::l2i(int(&e[2])),
                ),
                e,
            )
        })
        .collect();
    for (pos, tag) in &actual {
        let at_pos = format!("{at}: block entity at {} {} {}", pos.x, pos.y, pos.z);
        let Some(e) = expected.remove(pos) else {
            out.push(format!("{at_pos} ({}) not expected", id(tag)));
            continue;
        };
        let expected_id = e[3].as_str().unwrap_or_default();
        if id(tag) != expected_id {
            out.push(format!(
                "{at_pos}: type {}, expected {expected_id}",
                id(tag)
            ));
            continue;
        }
        if !e[4].is_null() {
            let mut diffs = Vec::new();
            compound_diff(
                "",
                tag,
                &e[4],
                true,
                &["id", "x", "y", "z", "keepPacked"],
                &mut diffs,
            );
            out.extend(
                diffs
                    .into_iter()
                    .map(|d| format!("{at_pos} ({expected_id}): {d}")),
            );
        }
    }
    let mut missing: Vec<(&BlockPos, &&Value)> = expected.iter().collect();
    missing.sort_by_key(|(p, _)| (p.y, p.z, p.x));
    for (pos, e) in missing {
        out.push(format!(
            "{at}: block entity at {} {} {} missing, expected {}",
            pos.x, pos.y, pos.z, e[3]
        ));
    }
}

/// Unported structures that may reach the decorated area: for chunks within `radius` of
/// `center` whose placement selects a set with an unported structure that may have a valid
/// biome in that chunk's middle column. Hybrid has no starts for them, so it cannot know
/// their extent; this is only used to label mismatches.
fn unported_nearby(generator: &TerrainGenerator, center: ChunkPos, radius: i32) -> Vec<String> {
    let registry = generator.structures();
    let state = StructureState::new(generator);
    let level = LevelHeight {
        min_y: generator.min_y(),
        height: generator.gen_depth(),
    };
    let mut found = Vec::new();
    for &set_id in registry.possible_sets() {
        let set = registry.set(set_id);
        let unported: Vec<_> = set
            .structures
            .iter()
            .filter(|(id, _)| !registry.structure(*id).kind.is_ported())
            .collect();
        if unported.is_empty() {
            continue;
        }
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let pos = ChunkPos::new(center.x + dx, center.z + dz);
                if !set.placement.is_structure_chunk(&state, pos.x, pos.z) {
                    continue;
                }
                for (id, _) in &unported {
                    let structure = registry.structure(*id);
                    // Mineshafts stay within 80 blocks of their start; the rest within the
                    // reference range.
                    let reach = if matches!(structure.kind, StructureKind::Mineshaft(_)) {
                        6
                    } else {
                        radius
                    };
                    if dx.abs() > reach + 2 || dz.abs() > reach + 2 {
                        continue;
                    }
                    let ctx =
                        GenerationContext::new(generator, pos, level, &structure.settings.biomes);
                    let (x, z) = (pos.min_block_x() + 8, pos.min_block_z() + 8);
                    if ctx.could_structure_exist_in_column(x, z, level.min_y, level.max_y()) {
                        found.push(format!("{} at [{}, {}]", structure.name, pos.x, pos.z));
                    }
                }
            }
        }
    }
    found
}

/// An entity added during decoration: decorated chunk index (0–8), type id and position.
#[derive(Clone, Debug, PartialEq, PartialOrd)]
struct Entity {
    index: i64,
    kind: String,
    pos: [f64; 3],
}

impl Entity {
    fn of(index: i64, tag: &Compound) -> Self {
        let kind = match tag.get("id") {
            Some(Tag::String(id)) => id.clone(),
            _ => String::new(),
        };
        Self {
            index,
            kind,
            pos: entity_pos(tag),
        }
    }

    fn from_golden(v: &Value) -> Self {
        let f = |v: &Value| v.as_f64().expect("entity coordinate");
        Self {
            index: int(&v[0]),
            kind: v[1].as_str().unwrap_or_default().to_owned(),
            pos: [f(&v[2]), f(&v[3]), f(&v[4])],
        }
    }

    fn text(&self) -> String {
        format!(
            "{} at {} {} {} (decorating chunk {})",
            self.kind, self.pos[0], self.pos[1], self.pos[2], self.index
        )
    }
}

/// Entities by decorated chunk, type and position (within one decorated chunk the order of
/// Vanilla's `addFreshEntity` calls is not compared: Hybrid stores entities per chunk).
fn entities_diff(actual: &[Entity], golden: &[Value], out: &mut Vec<String>) {
    let sort = |list: &mut Vec<Entity>| {
        list.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    };
    let mut actual = actual.to_vec();
    let mut expected: Vec<Entity> = golden.iter().map(Entity::from_golden).collect();
    sort(&mut actual);
    sort(&mut expected);
    for e in &expected {
        if let Some(i) = actual.iter().position(|a| a == e) {
            actual.remove(i);
        } else {
            out.push(format!("entity {} not added", e.text()));
        }
    }
    for a in actual {
        out.push(format!("entity {} added, Vanilla has none", a.text()));
    }
}

/// The chunks of `chunks` (a row-major area) within one chunk of `center`, row-major.
fn region_chunks(chunks: &mut [ProtoChunk], center: ChunkPos) -> Vec<&mut ProtoChunk> {
    chunks
        .iter_mut()
        .filter(|c| (c.pos().x - center.x).abs() <= 1 && (c.pos().z - center.z).abs() <= 1)
        .collect()
}

#[test]
fn decoration_matches_vanilla() {
    let golden = common::golden("structure_decoration");
    let filter = structure_filter();
    let mut generators = Generators::default();
    let mut summary = Summary::new("decorated areas");
    for area in list(&golden["areas"]) {
        let structure = area["structure"].as_str().expect("structure");
        if !selected(filter.as_deref(), structure) {
            continue;
        }
        let generator = generators.get(area);
        let center = ChunkPos::new(jcast::l2i(int(&area["x"])), jcast::l2i(int(&area["z"])));
        let item = format!("around chunk [{}, {}]", center.x, center.z);
        let mut diffs = Vec::new();

        // Fresh chunks: starts within 10, references within 2, biomes within 3, terrain
        // within 2 (row-major, z outer), then the features of the 3×3 chunks in row-major
        // order.
        let mut starts = Starts::new(generator);
        starts.ensure(center, 10);
        let mut biomes: Vec<ProtoChunk> = Vec::with_capacity(49);
        for dz in -3..=3 {
            for dx in -3..=3 {
                let pos = ChunkPos::new(center.x + dx, center.z + dz);
                biomes.push(if dx.abs() <= 2 && dz.abs() <= 2 {
                    starts.with_references(pos)
                } else {
                    starts.get(pos).clone()
                });
            }
        }
        generator.generate_biomes(&mut biomes);
        let at = |dx: i32, dz: i32| jcast::index((dz + 3) * 7 + dx + 3);
        let mut jobs = Vec::with_capacity(25);
        for dz in -2..=2 {
            for dx in -2..=2 {
                let chunk = biomes[at(dx, dz)].clone();
                let structures = starts.referenced(&chunk);
                let neighbours = NeighbourBiomes::collect(|ox, oz| &biomes[at(dx + ox, dz + oz)]);
                jobs.push(TerrainJob {
                    chunk,
                    neighbours,
                    structures,
                    blender: None,
                });
            }
        }
        generator.generate_terrain(&mut jobs);
        let mut chunks: Vec<ProtoChunk> = jobs.into_iter().map(|j| j.chunk).collect();

        // Entities added while decorating each of the 3×3 chunks (row-major index 0–8).
        let mut added: Vec<Entity> = Vec::new();
        'decorate: for dz in -1..=1 {
            for dx in -1..=1 {
                let pos = ChunkPos::new(center.x + dx, center.z + dz);
                let index = jcast::index((dz + 2) * 5 + dx + 2);
                let before: Vec<usize> = chunks.iter().map(|c| c.entities().len()).collect();
                let structures = starts.referenced(&chunks[index]);
                let outcome = catch_unwind(AssertUnwindSafe(|| {
                    let region: [&mut ProtoChunk; 9] = region_chunks(&mut chunks, pos)
                        .try_into()
                        .expect("nine chunks");
                    generator.generate_features(region, &structures);
                }));
                if let Err(payload) = outcome {
                    diffs.push(format!(
                        "decorating chunk [{}, {}] panicked: {}",
                        pos.x,
                        pos.z,
                        panic_message(&*payload)
                    ));
                    break 'decorate;
                }
                let decorated = i64::from((dz + 1) * 3 + dx + 1);
                for (chunk, before) in chunks.iter().zip(&before) {
                    added.extend(
                        chunk.entities()[*before..]
                            .iter()
                            .map(|e| Entity::of(decorated, e)),
                    );
                }
            }
        }
        if diffs.is_empty() {
            for (chunk, expected) in chunks.iter().zip(list(&area["chunks"])) {
                decorated_chunk_diff(chunk, expected, &mut diffs);
            }
            entities_diff(&added, list(&area["entities"]), &mut diffs);
        }

        let mut unported = Vec::new();
        if !is_ported(generator, structure) {
            unported.push(format!("{structure} is not ported"));
        } else if !diffs.is_empty() {
            unported = unported_nearby(generator, center, 10);
        }
        let note = (!unported.is_empty()).then(|| {
            format!(
                "unported structures may reach the area: {}",
                unported.join(", ")
            )
        });
        summary.record(structure, unported.is_empty(), item, diffs, note);
    }
    summary.finish("structure decoration");
}
