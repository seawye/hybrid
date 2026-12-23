//! Every structure and structure set of the Vanilla data pack parses for all three dimensions,
//! and the structure stages (starts, references, terrain with the `Beardifier`, features with
//! structure placement) run on small areas without panicking.

mod common;

use hybrid_base::jcast;
use std::collections::HashMap;

use hybrid_base::ChunkPos;
use hybrid_chunk::slots::{
    FeatureSteps, StructureDecision, StructureHook, StructurePart, StructureTransform,
};
use hybrid_worldgen::generator::regions::Surroundings;
use hybrid_worldgen::{
    DimensionSpec, NeighbourBiomes, NeighbourStarts, ProtoChunk, ReferencedStarts,
    TerrainGenerator, TerrainJob,
};
use serde_json::json;

fn generator(dimension: &str, seed: i64) -> TerrainGenerator {
    let (biome_source, min_y, height) = match dimension {
        "minecraft:overworld" => (
            json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"}),
            -64,
            384,
        ),
        "minecraft:nether" => (
            json!({"type": "minecraft:multi_noise", "preset": "minecraft:nether"}),
            0,
            256,
        ),
        _ => (json!({"type": "minecraft:the_end"}), 0, 256),
    };
    let spec = DimensionSpec {
        noise_settings: dimension,
        biome_source: &biome_source,
        min_y,
        height,
        has_sky_light: dimension == "minecraft:overworld",
    };
    TerrainGenerator::new(common::packs(), spec, seed).expect("generator with structures")
}

/// Chunks of one dimension, generated stage by stage on demand.
struct World<'g> {
    generator: &'g TerrainGenerator,
    /// Chunks past the structure starts stage.
    starts: HashMap<ChunkPos, ProtoChunk>,
}

impl<'g> World<'g> {
    fn new(generator: &'g TerrainGenerator) -> Self {
        Self {
            generator,
            starts: HashMap::new(),
        }
    }

    /// Generates the structure starts of every chunk within `radius` of `center`.
    fn ensure_starts(&mut self, center: ChunkPos, radius: i32) {
        let mut batch = Vec::new();
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let pos = ChunkPos::new(center.x + dx, center.z + dz);
                if !self.starts.contains_key(&pos) {
                    batch.push(self.generator.new_chunk(pos));
                }
            }
        }
        self.generator.generate_structure_starts(&mut batch);
        for chunk in batch {
            self.starts.insert(chunk.pos(), chunk);
        }
    }

    /// Decorates `center` (features with structures) after generating everything it needs;
    /// returns the decorated 3×3 area.
    fn decorate(&mut self, center: ChunkPos) -> Vec<ProtoChunk> {
        self.decorate_with(center, true)
    }

    /// [`Self::decorate`], with or without placing structures (the terrain keeps its
    /// `Beardifier` either way).
    fn decorate_with(&mut self, center: ChunkPos, place_structures: bool) -> Vec<ProtoChunk> {
        self.decorate_hooked(center, place_structures, None)
    }

    /// [`Self::decorate_with`] with a plugins' structure hook.
    fn decorate_hooked(
        &mut self,
        center: ChunkPos,
        place_structures: bool,
        hook: Option<&dyn StructureHook>,
    ) -> Vec<ProtoChunk> {
        self.ensure_starts(center, 9);
        let generator = self.generator;
        // References for the 3×3 area, biomes for 5×5.
        let mut chunks: HashMap<ChunkPos, ProtoChunk> = HashMap::new();
        for dz in -2..=2 {
            for dx in -2..=2 {
                let pos = ChunkPos::new(center.x + dx, center.z + dz);
                let mut chunk = self.starts[&pos].clone();
                if dx.abs() <= 1 && dz.abs() <= 1 {
                    let starts = NeighbourStarts::collect(pos, |ox, oz| {
                        &self.starts[&ChunkPos::new(pos.x + ox, pos.z + oz)]
                    });
                    generator.generate_structure_references(&mut chunk, &starts);
                }
                chunks.insert(pos, chunk);
            }
        }
        let mut all: Vec<ProtoChunk> = chunks.into_values().collect();
        generator.generate_biomes(&mut all);
        let chunks: HashMap<ChunkPos, ProtoChunk> = all.into_iter().map(|c| (c.pos(), c)).collect();
        let mut jobs = Vec::new();
        for dz in -1..=1 {
            for dx in -1..=1 {
                let pos = ChunkPos::new(center.x + dx, center.z + dz);
                let chunk = chunks[&pos].clone();
                let neighbours = NeighbourBiomes::collect(|ox, oz| {
                    &chunks[&ChunkPos::new(pos.x + ox, pos.z + oz)]
                });
                let structures = ReferencedStarts::collect(&chunk, |p| &self.starts[&p]);
                jobs.push(TerrainJob {
                    chunk,
                    neighbours,
                    structures,
                    blender: None,
                });
            }
        }
        generator.generate_terrain(&mut jobs);
        let mut area: Vec<ProtoChunk> = jobs.into_iter().map(|j| j.chunk).collect();
        let structures = if place_structures {
            ReferencedStarts::collect(&area[4], |p| &self.starts[&p])
        } else {
            ReferencedStarts::empty()
        };
        let region: [&mut ProtoChunk; 9] = area
            .iter_mut()
            .collect::<Vec<_>>()
            .try_into()
            .expect("nine chunks");
        generator.generate_features_steps(
            region,
            &structures,
            FeatureSteps::ALL,
            Surroundings {
                hook,
                ..Surroundings::default()
            },
        );
        area
    }
}

#[test]
fn all_dimensions_parse_and_generate() {
    for dimension in ["minecraft:overworld", "minecraft:nether", "minecraft:end"] {
        let generator = generator(dimension, 12345);
        assert!(
            generator.structures().structures().len() >= 50,
            "{dimension}: structures missing"
        );
        assert!(
            !generator.structures().possible_sets().is_empty(),
            "{dimension}"
        );
        let mut world = World::new(&generator);
        world.decorate(ChunkPos::new(0, 0));
    }
}

/// Each ported structure type, found at a known start of a known seed, changes the blocks
/// of the chunk holding its first piece's centre when the features stage places it.
#[test]
fn ported_structures_place() {
    let cases: [(&str, i64, &str, ChunkPos, &str); 12] = [
        (
            "minecraft:overworld",
            42,
            "minecraft:desert_pyramid",
            ChunkPos::new(-86, -110),
            "minecraft:orange_terracotta",
        ),
        (
            "minecraft:overworld",
            3,
            "minecraft:jungle_pyramid",
            ChunkPos::new(-25, 1),
            "minecraft:mossy_cobblestone",
        ),
        (
            "minecraft:overworld",
            42,
            "minecraft:swamp_hut",
            ChunkPos::new(-51, -23),
            "minecraft:spruce_planks",
        ),
        (
            "minecraft:overworld",
            12345,
            "minecraft:igloo",
            ChunkPos::new(36, 41),
            "",
        ),
        (
            "minecraft:overworld",
            12345,
            "minecraft:buried_treasure",
            ChunkPos::new(46, 64),
            "minecraft:chest",
        ),
        (
            "minecraft:overworld",
            12345,
            "minecraft:shipwreck",
            ChunkPos::new(-9, 35),
            "",
        ),
        (
            "minecraft:overworld",
            42,
            "minecraft:shipwreck_beached",
            ChunkPos::new(40, 55),
            "",
        ),
        (
            "minecraft:overworld",
            12345,
            "minecraft:ocean_ruin_cold",
            ChunkPos::new(-16, 5),
            "",
        ),
        (
            "minecraft:overworld",
            1,
            "minecraft:ocean_ruin_warm",
            ChunkPos::new(-57, 48),
            "",
        ),
        (
            "minecraft:overworld",
            12345,
            "minecraft:ruined_portal",
            ChunkPos::new(-40, -59),
            "",
        ),
        (
            "minecraft:nether",
            12345,
            "minecraft:nether_fossil",
            ChunkPos::new(-32, -6),
            "minecraft:bone_block",
        ),
        (
            "minecraft:nether",
            12345,
            "minecraft:ruined_portal_nether",
            ChunkPos::new(0, -18),
            "",
        ),
    ];
    let mut generators: HashMap<(&str, i64), TerrainGenerator> = HashMap::new();
    for (dimension, seed, name, start_pos, expected) in cases {
        let generator = generators
            .entry((dimension, seed))
            .or_insert_with(|| generator(dimension, seed));
        let mut world = World::new(generator);
        world.ensure_starts(start_pos, 0);
        let id = generator
            .structures()
            .structure_id(name)
            .expect("structure");
        let start = world.starts[&start_pos]
            .start_for_structure(id)
            .unwrap_or_else(|| panic!("no {name} start in {start_pos:?} of seed {seed}"))
            .clone();
        let center = start.pieces()[0].bounding_box().center();
        let chunk = ChunkPos::new(center.x >> 4, center.z >> 4);
        let without = world.decorate_with(chunk, false);
        let with = world.decorate_with(chunk, true);
        let mut changed = Vec::new();
        let (min_y, max_y) = (with[4].min_y(), with[4].max_y());
        for y in min_y..=max_y {
            for z in chunk.min_block_z()..chunk.min_block_z() + 16 {
                for x in chunk.min_block_x()..chunk.min_block_x() + 16 {
                    let (a, b) = (without[4].block(x, y, z), with[4].block(x, y, z));
                    if a != b {
                        changed.push(b);
                    }
                }
            }
        }
        assert!(!changed.is_empty(), "{name} in {chunk:?} placed nothing");
        if !expected.is_empty() {
            assert!(
                changed.iter().any(|s| s.block().name() == expected),
                "{name} in {chunk:?} placed no {expected}"
            );
        }
    }
}

/// `getBaseHeight` agrees with the world surface heightmap of the terrain stage's noise step.
#[test]
fn base_height_matches_noise_fill() {
    use hybrid_chunk::HeightmapKind;
    use hybrid_worldgen::TerrainStep;
    use hybrid_worldgen::proto::WgHeightmap;
    use hybrid_worldgen::structure::LevelHeight;
    let generator = generator("minecraft:overworld", 1);
    let level = LevelHeight {
        min_y: -64,
        height: 384,
    };
    for center in [
        ChunkPos::new(0, 0),
        ChunkPos::new(-20, 37),
        ChunkPos::new(53, 41),
    ] {
        let mut biomes: Vec<ProtoChunk> = (0..9)
            .map(|i| generator.new_chunk(ChunkPos::new(center.x + i % 3 - 1, center.z + i / 3 - 1)))
            .collect();
        generator.generate_biomes(&mut biomes);
        let neighbours =
            NeighbourBiomes::collect(|dx, dz| &biomes[jcast::index((dz + 1) * 3 + dx + 1)]);
        let mut job = TerrainJob {
            chunk: biomes[4].clone(),
            neighbours,
            structures: ReferencedStarts::empty(),
            blender: None,
        };
        let mut heights = Vec::new();
        generator.generate_terrain_observed(&mut job, |step, chunk| {
            if step == TerrainStep::Noise {
                for (x, z) in [(0, 0), (5, 11), (15, 15), (8, 3)] {
                    heights.push((
                        x,
                        z,
                        chunk.height_at(WgHeightmap::WorldSurface, x, z) + 1,
                        chunk.height_at(WgHeightmap::OceanFloor, x, z) + 1,
                    ));
                }
            }
        });
        for (x, z, surface, floor) in heights {
            let (bx, bz) = (
                center.min_block_x() + jcast::len(x),
                center.min_block_z() + jcast::len(z),
            );
            assert_eq!(
                generator.base_height(bx, bz, HeightmapKind::WorldSurfaceWg, level),
                surface,
                "surface at {bx} {bz}"
            );
            assert_eq!(
                generator.base_height(bx, bz, HeightmapKind::OceanFloorWg, level),
                floor,
                "floor at {bx} {bz}"
            );
        }
    }
}

/// What a [`Probe`] decides about every structure part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Decide {
    Place,
    Skip,
    Identity,
}

/// A plugins' structure hook that counts what it sees.
#[derive(Debug)]
struct Probe {
    decide: Decide,
    parts: std::sync::atomic::AtomicUsize,
    seen: std::sync::Arc<[std::sync::atomic::AtomicUsize; 2]>,
}

impl Probe {
    fn new(decide: Decide) -> Self {
        Probe {
            decide,
            parts: std::sync::atomic::AtomicUsize::new(0),
            seen: std::sync::Arc::new(Default::default()),
        }
    }

    fn count(&self, i: usize) -> usize {
        self.seen[i].load(std::sync::atomic::Ordering::Relaxed)
    }
}

impl StructureHook for Probe {
    fn wants(&self) -> bool {
        true
    }

    fn placing(&self, part: &StructurePart<'_>) -> StructureDecision {
        assert!(
            part.structure.starts_with("minecraft:"),
            "{}",
            part.structure
        );
        assert!(part.bounds.0.x <= part.bounds.1.x && part.bounds.0.y <= part.bounds.1.y);
        self.parts
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        match self.decide {
            Decide::Place => StructureDecision::Place,
            Decide::Skip => StructureDecision::Skip,
            Decide::Identity => {
                StructureDecision::Transform(Box::new(Identity(std::sync::Arc::clone(&self.seen))))
            }
        }
    }
}

/// Transformers that change nothing: they count the blocks and entities they see.
struct Identity(std::sync::Arc<[std::sync::atomic::AtomicUsize; 2]>);

impl StructureTransform for Identity {
    fn block(
        &mut self,
        _: hybrid_base::BlockPos,
        state: hybrid_data::block::BlockState,
        _: hybrid_data::block::BlockState,
    ) -> hybrid_data::block::BlockState {
        self.0[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        state
    }

    fn entity(&mut self, data: &mut String) -> bool {
        assert!(data.contains("id:"), "{data}");
        self.0[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        true
    }
}

/// The blocks, block entities and entities of two decorated areas are the same.
fn assert_same(a: &[ProtoChunk], b: &[ProtoChunk], what: &str) {
    for (a, b) in a.iter().zip(b) {
        let pos = a.pos();
        for y in a.min_y()..=a.max_y() {
            for z in pos.min_block_z()..pos.min_block_z() + 16 {
                for x in pos.min_block_x()..pos.min_block_x() + 16 {
                    assert_eq!(a.block(x, y, z), b.block(x, y, z), "{what}: {x} {y} {z}");
                }
            }
        }
        assert_eq!(a.block_entities(), b.block_entities(), "{what}: {pos:?}");
        assert_eq!(a.entities(), b.entities(), "{what}: {pos:?}");
    }
}

/// A structure hook that cancels nothing and changes nothing leaves the world bit-equal (also
/// with transformers that keep every block and entity); one that cancels every part leaves the
/// structure out.
#[test]
fn structure_hook_without_changes_keeps_the_world() {
    // The swamp hut of seed 42: blocks and a witch, in every chunk its box covers.
    let generator = generator("minecraft:overworld", 42);
    let mut world = World::new(&generator);
    let start_pos = ChunkPos::new(-51, -23);
    world.ensure_starts(start_pos, 0);
    let id = generator
        .structures()
        .structure_id("minecraft:swamp_hut")
        .expect("structure");
    let start = world.starts[&start_pos]
        .start_for_structure(id)
        .expect("swamp hut start")
        .clone();
    let bb = start.bounding_box();
    let (place, identity, skip) = (
        Probe::new(Decide::Place),
        Probe::new(Decide::Identity),
        Probe::new(Decide::Skip),
    );
    let entities = |area: &[ProtoChunk]| area.iter().map(|c| c.entities().len()).sum::<usize>();
    let (mut placed_entities, mut skipped_entities) = (0, 0);
    for cx in bb.min_x() >> 4..=bb.max_x() >> 4 {
        for cz in bb.min_z() >> 4..=bb.max_z() >> 4 {
            let chunk = ChunkPos::new(cx, cz);
            // A fresh world each time: a placed piece remembers its entities (`spawnedWitch`).
            let decorate = |hook: Option<&dyn StructureHook>| {
                World::new(&generator).decorate_hooked(chunk, true, hook)
            };
            let plain = decorate(None);
            let placed = decorate(Some(&place));
            assert_same(&plain, &placed, "placed");
            let transformed = decorate(Some(&identity));
            assert_same(&plain, &transformed, "transformed");
            let skipped = decorate(Some(&skip));
            placed_entities += entities(&plain);
            skipped_entities += entities(&skipped);
        }
    }
    assert!(place.parts.load(std::sync::atomic::Ordering::Relaxed) > 0);
    assert!(
        identity.count(0) > 0,
        "no block went through the transformer"
    );
    assert!(
        identity.count(1) > 0,
        "no entity went through the transformer"
    );
    assert!(
        skipped_entities < placed_entities,
        "the swamp hut's witch came without its part"
    );
}

/// Lets the transformers of one structure's parts in two chunks meet: each waits (up to
/// `WAIT`) until the other one runs.
#[derive(Debug, Default)]
struct Meeting {
    arrived: std::sync::Mutex<u32>,
    all: std::sync::Condvar,
}

const WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// The hook that gives each part of the structure with the box `bounds` a [`Meet`]
/// transformer.
#[derive(Debug)]
struct MeetingHook(
    std::sync::Arc<Meeting>,
    (hybrid_base::BlockPos, hybrid_base::BlockPos),
);

impl StructureHook for MeetingHook {
    fn wants(&self) -> bool {
        true
    }

    fn placing(&self, part: &StructurePart<'_>) -> StructureDecision {
        if part.bounds == self.1 {
            StructureDecision::Transform(Box::new(Meet(Some(std::sync::Arc::clone(&self.0)))))
        } else {
            StructureDecision::Place
        }
    }
}

/// A transformer that waits for the other chunk's at its first block.
struct Meet(Option<std::sync::Arc<Meeting>>);

impl StructureTransform for Meet {
    fn block(
        &mut self,
        _: hybrid_base::BlockPos,
        state: hybrid_data::block::BlockState,
        _: hybrid_data::block::BlockState,
    ) -> hybrid_data::block::BlockState {
        if let Some(meeting) = self.0.take() {
            let mut arrived = meeting.arrived.lock().unwrap();
            *arrived += 1;
            meeting.all.notify_all();
            let (arrived, timeout) = meeting
                .all
                .wait_timeout_while(arrived, WAIT, |n| *n < 2)
                .unwrap();
            assert!(
                !timeout.timed_out() && *arrived >= 2,
                "the transformer of the other chunk never ran: a generation thread holds the \
                 structure's pieces while the plugins' transformers run"
            );
        }
        state
    }

    fn entity(&mut self, _: &mut String) -> bool {
        true
    }
}

/// The chunks a box covers.
fn chunks_of(bb: &hybrid_worldgen::template::BoundingBox) -> Vec<ChunkPos> {
    (bb.min_x() >> 4..=bb.max_x() >> 4)
        .flat_map(|cx| (bb.min_z() >> 4..=bb.max_z() >> 4).map(move |cz| ChunkPos::new(cx, cz)))
        .collect()
}

/// The plugins' transformers run outside the lock of the structure's pieces: two generation
/// threads placing the same structure in two chunks run their transformers at the same time
/// (a transformer that waits for the other thread, as a plugin may, deadlocked under the lock).
#[test]
fn structure_transformers_of_one_structure_run_on_two_threads_at_once() {
    let generator = generator("minecraft:overworld", 42);
    let mut world = World::new(&generator);
    world.ensure_starts(ChunkPos::new(0, 0), 8);
    // A start whose pieces reach into two chunks.
    let (bb, chunks) = world
        .starts
        .values()
        .flat_map(|chunk| chunk.structure_starts().iter())
        .find_map(|(_, start)| {
            let mut chunks: Vec<ChunkPos> = start
                .pieces()
                .iter()
                .flat_map(|piece| chunks_of(piece.bounding_box()))
                .collect();
            chunks.sort_by_key(|c| (c.x, c.z));
            chunks.dedup();
            (chunks.len() >= 2).then(|| (start.bounding_box(), chunks))
        })
        .expect("a structure in two chunks near the origin");
    for &chunk in &chunks[..2] {
        world.ensure_starts(chunk, 9);
    }
    // Both worlds share the starts (and so the pieces) of their chunks.
    let worlds = [chunks[0], chunks[1]].map(|chunk| {
        let mut copy = World::new(&generator);
        copy.starts = world.starts.clone();
        (copy, chunk)
    });
    let bounds = (
        hybrid_base::BlockPos::new(bb.min_x(), bb.min_y(), bb.min_z()),
        hybrid_base::BlockPos::new(bb.max_x(), bb.max_y(), bb.max_z()),
    );
    let meeting = std::sync::Arc::new(Meeting::default());
    std::thread::scope(|scope| {
        for (mut world, chunk) in worlds {
            let hook = MeetingHook(std::sync::Arc::clone(&meeting), bounds);
            scope.spawn(move || world.decorate_hooked(chunk, true, Some(&hook)));
        }
    });
    assert_eq!(*meeting.arrived.lock().unwrap(), 2);
}
