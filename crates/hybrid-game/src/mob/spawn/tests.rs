use super::*;
use crate::level::tests::flat_level;
use crate::level::tiles::Phases;
use crate::level::tiles::TileRun;
use crate::level::tiles::{Fork, inline_fork};
use hybrid_data::entity::ids as e;

/// A table whose first biome (the flat test world's plains) spawns zombies and spiders.
fn table() -> SpawnTable {
    let mut plains = BiomeSpawns {
        name: "minecraft:plains".into(),
        ..BiomeSpawns::default()
    };
    let entry = |type_id, weight, min, max| SpawnEntry {
        type_id,
        weight,
        min,
        max,
        constant: min == max,
    };
    plains.by_category[Category::Monster.index()] =
        vec![entry(e::ZOMBIE, 100, 4, 4), entry(e::SPIDER, 100, 4, 4)];
    plains.by_category[Category::Creature.index()] =
        vec![entry(e::COW, 8, 4, 4), entry(e::SHEEP, 12, 4, 4)];
    SpawnTable::new(vec![plains], FxHashMap::default())
}

/// Runs `ticks` spawn rounds with one player at the origin and returns every mob's type
/// and position in spawn order, and the next value of the level's random.
fn spawned(ticks: usize, run: Option<&TileRun<'_>>) -> (Vec<(EntityTypeId, [i64; 3])>, i32) {
    let mut level = flat_level();
    let mut ids: hybrid_base::SlotMap<EntityId, ()> = hybrid_base::SlotMap::default();
    let players = [(ids.insert(()), Vec3::new(8.5, -60.0, 8.5))];
    let table = table();
    let mut spawner = Spawner::default();
    let input = SpawnInput {
        players: &players,
        spawn_point: None,
        spawn_enemies: true,
        difficulty: Difficulty::Normal,
        // Night: dark enough for monsters under the open sky.
        env: Environment {
            sky_darken: 11,
            ..Environment::default()
        },
        limits: SpawnLimits::default(),
        thunder: crate::lightning::StrikeInput {
            spawn_mobs: true,
            clock_time: 0,
        },
        due: [true; 7],
    };
    level.set_entity_seed(7);
    for _ in 0..ticks {
        level.tick_time();
        match run {
            Some(run) => tick_tiled(
                &mut level,
                &table,
                &mut spawner,
                &input,
                run,
                &Phases::INLINE,
            ),
            None => tick(&mut level, &table, &mut spawner, &input, &Phases::INLINE),
        }
    }
    let mobs = level
        .entities
        .all_mobs()
        .filter_map(|(id, _)| level.entities.store.get(id))
        .map(|entity| {
            let p = entity.pos();
            let fixed = |v: f64| (v * 16.0).round() as i64;
            (entity.kind(), [fixed(p.x), fixed(p.y), fixed(p.z)])
        })
        .collect();
    (mobs, level.random().next_int())
}

fn tiles<'a>(fork: &'a Fork<'a>) -> TileRun<'a> {
    // The test world ticks the chunks around the origin: tiles of 2 × 2 chunks.
    TileRun::new(2, 0, fork)
}

/// The round on the world itself draws from the level's random in Vanilla's order: the
/// spawns of a seeded world are those of the code without parallel chunk ticks (the values
/// were taken from it; they change only when the spawn logic itself does).
#[test]
fn the_world_round_keeps_its_spawns() {
    let (mobs, next) = spawned(60, None);
    let digest = mobs.iter().fold(0u64, |h, (kind, p)| {
        let mut h = h.wrapping_mul(0x100_0000_01B3) ^ u64::from(kind.0);
        for v in p {
            let v = *v as u64;
            h = h.wrapping_mul(0x100_0000_01B3) ^ v;
        }
        h
    });
    assert_eq!((mobs.len(), digest, next), EXPECTED_WORLD_ROUND);
}

/// The number of mobs, the digest of their types and positions and the level random's
/// next value after 60 rounds.
/// (#217: `checkSpawnObstruction` tests entities that block building, pack members no
/// longer spawn inside each other; #257: the player ticket makes one more chunk ring block
/// ticking and a spawn candidate; #316: without data packs the variant registries are
/// empty, so farm animals draw no variant; #355: spawning only in entity ticking chunks,
/// starts up to the first free y, constant counts and spawn rules on the level random.)
const EXPECTED_WORLD_ROUND: (usize, u64, i32) = (82, 3_054_607_125_613_649_423, 412_310_588);

/// Packs wander up to 20 blocks from their start, across the 32-block tiles of this test:
/// the mobs land in several tiles, only in ticking chunks, and the tiles together respect
/// the mob cap up to one pack per tile.
#[test]
fn tiled_spawns_cross_tile_borders_and_stay_in_ticking_chunks() {
    let fork: &Fork<'_> = &inline_fork;
    let (mobs, _) = spawned(60, Some(&tiles(fork)));
    assert!(mobs.len() > 8, "{} mobs", mobs.len());
    let level = flat_level();
    let mut seen = std::collections::BTreeSet::new();
    for (_, p) in &mobs {
        let chunk = ChunkPos::new((p[0] >> 8) as i32, (p[2] >> 8) as i32);
        assert!(level.is_block_ticking(chunk), "mob in {chunk:?}");
        seen.insert(TilePos::of(chunk, 2));
    }
    assert!(seen.len() >= 3, "tiles {seen:?}");
    // The monster cap is 70; the tiles that spawn in the same tick can overshoot it by
    // their packs (a few of the tiles over the 9 × 9 block-ticking chunks of view 3).
    assert!(mobs.len() <= 70 + 6 * 12, "{} mobs", mobs.len());
}

/// One thread or many: the same mobs at the same places.
#[test]
fn tiled_spawns_do_not_depend_on_threads() {
    let threaded = |n: usize, job: &(dyn Fn(usize) + Sync)| {
        std::thread::scope(|scope| {
            for i in 0..n {
                scope.spawn(move || job(i));
            }
        });
    };
    let inline: &Fork<'_> = &inline_fork;
    let (a, _) = spawned(60, Some(&tiles(inline)));
    let (b, _) = spawned(60, Some(&tiles(&threaded)));
    assert_eq!(a, b);
    assert!(!a.is_empty(), "empty");
}

/// With everything in one tile or too few chunks the tiled round is the world round.
#[test]
fn a_tiled_round_that_does_not_apply_is_the_world_round() {
    let fork: &Fork<'_> = &inline_fork;
    let small = TileRun::new(2, 1_000_000, fork);
    assert_eq!(spawned(60, Some(&small)), spawned(60, None));
}

/// A player's headroom split between tiles by their share of the player's spawning chunks:
/// the parts add up to the headroom, are whole lots of 4 but for one, and over the ticks each
/// tile gets its proportional part.
#[test]
fn tiles_split_a_players_headroom_by_their_chunks() {
    let tiles = [100u32, 70, 60, 59];
    let all: u32 = tiles.iter().sum();
    for headroom in [0, 1, 3, 7, 10, 70, 289, 1000] {
        let mut got = [0i64; 4];
        for time in 0..i64::from(all) {
            let mut prior = 0;
            let parts: Vec<i32> = tiles
                .iter()
                .map(|&n| {
                    let p = natural::share(headroom, prior, n, all, time);
                    prior += n;
                    p
                })
                .collect();
            assert_eq!(parts.iter().sum::<i32>(), headroom, "{headroom} at {time}");
            assert!(
                parts.iter().filter(|&&p| p % 4 != 0).count() <= 1,
                "{parts:?}"
            );
            for (&p, g) in parts.iter().zip(&mut got) {
                *g += i64::from(p);
            }
        }
        // Over a full turn every tile got its proportional part, up to the short last lot.
        for (&g, &n) in got.iter().zip(&tiles) {
            let exact = i64::from(headroom) * i64::from(n);
            assert!(
                (g - exact).abs() <= 3 * i64::from(all),
                "{headroom}: {g} vs {exact}"
            );
        }
    }
    assert_eq!(natural::share(5, 0, 0, 0, 3), 0);
    assert_eq!(natural::share(-3, 0, 5, 10, 3), 0);
}

/// A flat generator whose chunk (0, 0) holds the start of an ocean monument over its blocks
/// below y 0, referenced from the chunks (0, 0) and (1, 0).
struct MonumentGenerator(hybrid_chunk::slots::FlatGenerator);

impl hybrid_chunk::slots::ChunkGenerator for MonumentGenerator {
    fn new_chunk(&self, pos: ChunkPos) -> hybrid_chunk::ProtoChunk {
        use hybrid_nbt::{Compound, List, Tag};
        let mut chunk = self.0.new_chunk(pos);
        if pos.z == 0 && (pos.x == 0 || pos.x == 1) {
            let mut structures = Compound::new();
            if pos.x == 0 {
                let piece = Compound::new().with("BB", vec![0, -64, 0, 15, -1, 15]);
                let start = Compound::new()
                    .with("id", "minecraft:monument")
                    .with("Children", List(vec![Tag::Compound(piece)]));
                structures.insert("starts", Compound::new().with("minecraft:monument", start));
            }
            structures.insert(
                "References",
                Compound::new().with("minecraft:monument", Tag::LongArray(vec![0])),
            );
            let tags = Compound::new().with("structures", structures);
            let mut bytes = Vec::new();
            hybrid_nbt::write::write_network_compound(&tags, &mut bytes).expect("structure tags");
            chunk.extra = Some(bytes.into());
        }
        chunk
    }

    fn generate(
        &self,
        status: hybrid_chunk::slots::ChunkStatus,
        targets: &mut [hybrid_chunk::ProtoChunk],
        n: &mut hybrid_chunk::slots::Neighbours<'_>,
    ) {
        self.0.generate(status, targets, n);
    }
}

/// `mobsAt` as it was before structures were only looked up for biome lists with mobs.
fn mobs_at_reference<'t>(
    level: &Level,
    table: &'t SpawnTable,
    index: &mut super::super::structures::StructureIndex,
    category: Category,
    pos: BlockPos,
) -> &'t [SpawnEntry] {
    let mut overridden: Option<&'t [SpawnEntry]> = None;
    index.structures_at(level, pos, |name, in_piece, in_box| {
        if overridden.is_none()
            && let Some(o) = table
                .structures
                .get(name)
                .and_then(|o| o[category.index()].as_ref())
            && (if o.piece { in_piece } else { in_box })
        {
            overridden = Some(&o.spawns);
        }
    });
    overridden.unwrap_or_else(|| {
        table
            .biome(level.biome(pos))
            .map_or(&[], |b| &b.by_category[category.index()])
    })
}

#[test]
fn spawn_lists_skip_structures_only_where_no_override_can_matter() {
    let level = crate::level::tests::level_with(crate::block::Behaviours::vanilla(), |info| {
        std::sync::Arc::new(MonumentGenerator(
            hybrid_chunk::slots::FlatGenerator::classic(info),
        ))
    });
    let entry = |type_id| SpawnEntry {
        type_id,
        weight: 1,
        min: 1,
        max: 1,
        constant: true,
    };
    let empty = |piece| StructureOverride {
        piece,
        spawns: Vec::new(),
    };
    // The monument empties axolotls and ambient spawns and spawns guardians.
    let mut overrides: [Option<StructureOverride>; 7] = Default::default();
    overrides[Category::Axolotls.index()] = Some(empty(false));
    overrides[Category::Ambient.index()] = Some(empty(true));
    overrides[Category::Monster.index()] = Some(StructureOverride {
        piece: false,
        spawns: vec![entry(e::GUARDIAN)],
    });
    let mut structures = FxHashMap::default();
    structures.insert(Box::from("minecraft:monument"), overrides);
    for axolotls in [false, true] {
        let mut plains = BiomeSpawns {
            name: "minecraft:plains".into(),
            ..BiomeSpawns::default()
        };
        if axolotls {
            plains.by_category[Category::Axolotls.index()] = vec![entry(e::AXOLOTL)];
        }
        plains.by_category[Category::Monster.index()] = vec![entry(e::ZOMBIE)];
        plains.by_category[Category::Creature.index()] = vec![entry(e::COW)];
        let table = SpawnTable::new(vec![plains], structures.clone());
        let (mut fast, mut full) = Default::default();
        let mut emptied = 0;
        for c in [
            Category::Axolotls,
            Category::Ambient,
            Category::Monster,
            Category::Creature,
            Category::WaterAmbient,
        ] {
            for x in (-8..40).step_by(3) {
                for y in [-64, -40, -2, -1, 0, 20] {
                    for z in (-8..24).step_by(5) {
                        let pos = BlockPos::new(x, y, z);
                        let got = natural::mobs_at(&level, &table, &mut fast, c, pos, None);
                        let want = mobs_at_reference(&level, &table, &mut full, c, pos);
                        assert_eq!(got, want, "{c:?} at {pos:?} (axolotls {axolotls})");
                        // With the chunk at hand the index answers the same.
                        let near = level.chunks.chunk(pos.chunk()).map(|c| &**c);
                        let got = natural::mobs_at(&level, &table, &mut fast, c, pos, near);
                        assert_eq!(got, want, "{c:?} at {pos:?} with its chunk");
                        emptied +=
                            usize::from(c == Category::Axolotls && axolotls && got.is_empty());
                    }
                }
            }
        }
        // With axolotls in the biome, the monument's box still empties their list.
        assert_eq!(emptied > 0, axolotls);
    }
}

#[test]
fn spawn_costs_read_the_biome_only_for_types_some_biome_charges() {
    let level = flat_level();
    let mut biomes = table().biomes;
    biomes[0].spawn_costs = vec![(e::ZOMBIE, 0.7, 0.15)];
    let table = SpawnTable::new(biomes, FxHashMap::default());
    for t in [e::ZOMBIE, e::SPIDER, e::COW, e::GHAST] {
        for pos in [
            BlockPos::new(0, -61, 0),
            BlockPos::new(37, 0, -20),
            BlockPos::new(-300, 80, 500),
        ] {
            let full = table
                .biome(rough_biome(&level, pos))
                .and_then(|b| b.spawn_cost(t));
            assert_eq!(spawn_cost(&level, &table, t, pos), full, "{t:?} at {pos:?}");
        }
    }
    assert!(spawn_cost(&level, &table, e::ZOMBIE, BlockPos::new(0, -61, 0)).is_some());
}

/// The first pack of a fresh chunk's animals (`spawnMobsForChunkGeneration`) when the chunk
/// has exactly one: its start column, from the chunk's decoration random.
fn only_pack_start(seed: i64, chunk: ChunkPos, probability: f32, total: i32) -> Option<(i32, i32)> {
    let mut random = LegacyRandom::new(seed);
    let a = random.next_long() | 1;
    let c = random.next_long() | 1;
    random.set_seed(
        i64::from(chunk.x * 16)
            .wrapping_mul(a)
            .wrapping_add(i64::from(chunk.z * 16).wrapping_mul(c))
            ^ seed,
    );
    if random.next_float() >= probability {
        return None;
    }
    let _ = random.next_int_bounded(total);
    let x = chunk.x * 16 + random.next_int_bounded(16);
    let z = chunk.z * 16 + random.next_int_bounded(16);
    // A pack stuck on its start draws nothing more: the next roll ends the chunk.
    (random.next_float() >= probability).then_some((x, z))
}

/// The classic flat world with, if given, dirt instead of grass in one column, and its
/// ground heightmaps filled (the test block facts know no motion blocking blocks).
struct GroundGenerator(hybrid_chunk::slots::FlatGenerator, Option<(i32, i32)>);

impl hybrid_chunk::slots::ChunkGenerator for GroundGenerator {
    fn new_chunk(&self, pos: ChunkPos) -> hybrid_chunk::ProtoChunk {
        use hybrid_chunk::HeightmapKind;
        let mut chunk = self.0.new_chunk(pos);
        if let Some((x, z)) = self.1
            && ChunkPos::new(x >> 4, z >> 4) == pos
        {
            let dirt = hybrid_data::block::ids::DIRT.default_state().0;
            chunk.chunk.set_block(
                (x & 15).cast_unsigned(),
                -61,
                (z & 15).cast_unsigned(),
                dirt,
            );
        }
        for kind in [
            HeightmapKind::MotionBlocking,
            HeightmapKind::MotionBlockingNoLeaves,
        ] {
            if let Some(map) = chunk.chunk.heightmaps_mut().get_mut(kind) {
                for z in 0..16 {
                    for x in 0..16 {
                        map.set(x, z, 4);
                    }
                }
            }
        }
        chunk
    }

    fn generate(
        &self,
        status: hybrid_chunk::slots::ChunkStatus,
        targets: &mut [hybrid_chunk::ProtoChunk],
        n: &mut hybrid_chunk::slots::Neighbours<'_>,
    ) {
        self.0.generate(status, targets, n);
    }
}

/// Chunk generation tries a blocked spot or one that fails the spawn rules again instead of
/// moving on (Vanilla's `continue` skips the step): a pack that starts off grass spawns no
/// animal at all, although grass surrounds its start.
#[test]
fn chunk_generation_packs_stay_on_a_failed_start() {
    let mut table = table();
    let probability = 0.1;
    if let Some(b) = table.biomes.first_mut() {
        b.creature_probability = probability;
    }
    let seed = 20_261_218;
    let (chunk, start) = (-2..=2)
        .flat_map(|cx| (-2..=2).map(move |cz| ChunkPos::new(cx, cz)))
        .find_map(|c| only_pack_start(seed, c, probability, 20).map(|s| (c, s)))
        .expect("a chunk with one pack");
    let run = |dirt: Option<(i32, i32)>| {
        let mut level =
            crate::level::tests::level_with(crate::block::Behaviours::vanilla(), |info| {
                std::sync::Arc::new(GroundGenerator(
                    hybrid_chunk::slots::FlatGenerator::classic(info),
                    dirt,
                ))
            });
        spawn_for_chunk_generation(
            &mut level,
            &table,
            &Environment::default(),
            chunk,
            (seed, &super::region_random_factory(seed, false)),
            Difficulty::Normal,
        );
        level.entities.all_mobs().count()
    };
    assert!(run(None) > 0, "the pack spawns on grass");
    assert_eq!(run(Some(start)), 0, "the pack stays on its start");
}

/// Chunk generation spawns draw from Vanilla's `WorldGenRegion.getRandom()`, in the nether its
/// legacy positional random as it is: a strider's jockey roll matches Vanilla's (values of
/// Vanilla 26.4.1 for seed 462, chunk (3, 1)).
#[test]
fn chunk_generation_draws_from_the_legacy_region_random() {
    use hybrid_base::random::RandomSource;
    let mut r = super::region_random(&super::region_random_factory(462, true), 48, 16);
    assert_eq!(
        (
            r.next_int_bounded(30),
            r.next_int_bounded(10),
            r.next_long()
        ),
        (5, 1, 5_581_171_794_195_259_300)
    );
}

/// A new monster missing from `NOT_IN_PEACEFUL` would spawn and stay on Peaceful. Only these two
/// monsters are built without `notInPeaceful()` in Vanilla.
#[test]
fn the_peaceful_list_names_every_monster_of_the_families() {
    use super::super::{Family, Kind, fam};
    let differing: Vec<Kind> = Kind::ALL
        .iter()
        .copied()
        .filter(|k| k.family() != Family::Classic)
        .filter(|&k| k.allowed_in_peaceful() != fam::allowed_in_peaceful(k))
        .collect();
    assert_eq!(differing.len(), 2, "{differing:?}");
    assert!(differing.contains(&Kind::Piglin) && differing.contains(&Kind::Shulker));
    assert!(!allowed_in_peaceful("frostbite"));
}
