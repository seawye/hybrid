//! Loot maps and treasure searched beside the tick are those the tick finds.

use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use hybrid_base::slot_map::{RawKey, SlotKey};
use hybrid_base::{BlockPos, Direction};
use hybrid_data::block::ids;
use hybrid_data::block::property::FACING;
use hybrid_gamedata::GameData;
use hybrid_gamedata::loot::LootTables;
use hybrid_nbt::Compound;
use hybrid_world::entity::EntityId;
use hybrid_worldgen::biome::BiomeResolver;
use hybrid_worldgen::generator::TerrainGenerator;
use hybrid_worldgen::structure::StructureId;
use hybrid_worldgen::{DimensionSpec, SharedTerrain};

use super::super::{Explorer, Maps, data_id, install_explorer};
use super::{Nearest, nearest};
use crate::block::chest_loot;
use crate::level::tests::{flat_level, tick};
use crate::state::level::Level;
use crate::state::level::generation::Generation;

/// Longer than any search here takes, on a busy machine as well.
const PATIENCE: Duration = Duration::from_secs(120);

struct Treasure;

impl Explorer for Treasure {
    fn structures(&self, terrain: &TerrainGenerator, destination: &[String]) -> Vec<StructureId> {
        assert_eq!(destination, ["#minecraft:on_treasure_maps"]);
        let id = terrain
            .structures()
            .structure_id("minecraft:buried_treasure");
        id.into_iter().collect()
    }

    fn water_on_map_outlines<'a>(
        &'a self,
        terrain: &'a TerrainGenerator,
    ) -> Box<dyn FnMut(BlockPos) -> bool + 'a> {
        let mut resolver = terrain
            .biome_source()
            .create_caching_resolver(terrain.program(), terrain.climate());
        Box::new(move |pos| {
            let biome = resolver.noise_biome(pos.x >> 2, pos.y >> 2, pos.z >> 2);
            terrain.biomes().get(biome).name.contains("ocean")
        })
    }
}

/// An overworld's generator and the loot tables of the Vanilla pack.
fn vanilla() -> &'static (SharedTerrain, Arc<LootTables>) {
    static VANILLA: OnceLock<(SharedTerrain, Arc<LootTables>)> = OnceLock::new();
    VANILLA.get_or_init(|| {
        let cache = std::env::var_os("HYBRID_CACHE").map_or_else(
            || {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/vanilla-cache")
            },
            std::path::PathBuf::from,
        );
        let jar = std::env::var_os("HYBRID_SERVER_JAR").map(std::path::PathBuf::from);
        let pack = hybrid_datapack::vanilla::ensure_vanilla_pack(&cache, jar.as_deref())
            .expect("Vanilla data pack (set HYBRID_SERVER_JAR for an offline copy)");
        let packs = hybrid_datapack::load(&[pack.as_path()]).expect("load the pack");
        let source = serde_json::json!({
            "type": "minecraft:multi_noise", "preset": "minecraft:overworld"
        });
        let terrain = TerrainGenerator::new(
            &packs,
            DimensionSpec {
                noise_settings: "minecraft:overworld",
                biome_source: &source,
                min_y: -64,
                height: 384,
                has_sky_light: true,
            },
            4_711,
        )
        .expect("overworld generator");
        let loot = LootTables::load(packs.roots());
        (terrain.into(), Arc::new(loot))
    })
}

/// A flat world whose structures are searched in an overworld's generator.
pub(crate) fn world(in_background: bool) -> Level {
    install_explorer(Box::new(Treasure));
    let mut level = flat_level();
    let (terrain, loot) = vanilla().clone();
    let data = (*hybrid_gamedata::test_support::vanilla_data()).clone();
    level.set_game_data(Some(Arc::new(GameData { loot, ..data })));
    level.set_maps(Arc::new(Maps::new(Box::new(|_| None))));
    level.generation = Some(Generation {
        shared: terrain,
        dimension: "minecraft:overworld".to_owned(),
        structures: true,
    });
    level.settings.structure_searches.in_background = in_background;
    // As a cartographer's maps: each leads to a structure of its own.
    level.settings.structure_searches.loot_maps_find_discovered = Some(false);
    level
}

/// A barrel at `pos` whose loot holds a treasure map.
pub(crate) fn map_barrel(level: &mut Level, pos: BlockPos, seed: i64) {
    level.set_block_and_update(pos, ids::BARREL.default_state());
    let nbt = hybrid_nbt::snbt::parse_compound(&format!(
        "{{id:\"minecraft:barrel\",x:{},y:{},z:{},\
         LootTable:\"minecraft:chests/shipwreck_map\",LootTableSeed:{seed}L}}",
        pos.x, pos.y, pos.z
    ))
    .expect("snbt");
    assert!(level.load_block_entity_nbt(pos, &nbt));
}

fn saved(level: &Level, pos: BlockPos) -> Compound {
    level.block_entity_nbt(pos).expect("a block entity")
}

fn map(level: &Level, id: i32) -> Compound {
    let map = level.maps_shared().expect("maps").get(id);
    map.unwrap_or_else(|| panic!("no {}", data_id(id))).save()
}

/// Two containers with a map each: nothing changes in them while the searches run, and then the
/// containers hold and the maps show what a roll in the tick makes. The second map leads past
/// the structure the first one took, although both searches started before.
#[test]
fn loot_waits_for_its_map_and_is_the_one_of_the_tick() {
    let barrels = [BlockPos::new(3, -50, 3), BlockPos::new(6, -50, 3)];
    let mut vanilla = world(false);
    let started = Instant::now();
    for (pos, seed) in barrels.into_iter().zip(1..) {
        map_barrel(&mut vanilla, pos, seed);
        chest_loot::unpack(&mut vanilla, pos, None);
    }
    println!("two maps in the tick: {:?}", started.elapsed());

    let mut level = world(true);
    for (pos, seed) in barrels.into_iter().zip(1..) {
        map_barrel(&mut level, pos, seed);
        let before = saved(&level, pos);
        assert!(!chest_loot::unpack_when_ready(&mut level, pos));
        assert_eq!(saved(&level, pos), before, "nothing changes before the map");
    }
    let started = Instant::now();
    let mut longest = Duration::ZERO;
    while barrels.iter().any(|&pos| chest_loot::has_loot(&level, pos)) {
        assert!(started.elapsed() < PATIENCE, "the maps never come");
        let tick_started = Instant::now();
        tick(&mut level);
        longest = longest.max(tick_started.elapsed());
        std::thread::sleep(Duration::from_millis(1));
    }
    println!(
        "two maps beside it: {:?}, longest tick {longest:?}",
        started.elapsed()
    );
    for pos in barrels {
        assert_eq!(saved(&level, pos), saved(&vanilla, pos));
    }
    let maps = [0, 1].map(|id| map(&level, id));
    assert_eq!(maps, [0, 1].map(|id| map(&vanilla, id)));
    assert_ne!(maps[0], maps[1], "each map leads to its own structure");
    assert_eq!(
        level.structure_refs().to_nbt(),
        vanilla.structure_refs().to_nbt()
    );
}

/// A hopper under a waiting container takes its items once they are there, although it found
/// nothing to do before.
#[test]
fn a_hopper_takes_from_a_container_that_waited() {
    let mut level = world(true);
    let barrel = BlockPos::new(3, -50, 3);
    let hopper = barrel.relative(Direction::Down);
    let down = ids::HOPPER.default_state().set(FACING, Direction::Down);
    level.set_block_and_update(hopper, down);
    map_barrel(&mut level, barrel, 1);
    let started = Instant::now();
    while saved(&level, hopper)
        .get("Items")
        .is_none_or(|items| matches!(items, hybrid_nbt::Tag::List(list) if list.0.is_empty()))
    {
        assert!(started.elapsed() < PATIENCE, "the hopper sleeps on");
        tick(&mut level);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(!chest_loot::has_loot(&level, barrel));
}

/// A container that breaks while its map is searched drops it all the same.
#[test]
fn a_container_that_cannot_wait_gets_its_map_in_the_tick() {
    let pos = BlockPos::new(3, -50, 3);
    let [vanilla, level] = [false, true].map(|in_background| {
        let mut level = world(in_background);
        map_barrel(&mut level, pos, 1);
        chest_loot::unpack_when_ready(&mut level, pos);
        chest_loot::unpack(&mut level, pos, None);
        level
    });
    assert_eq!(saved(&level, pos), saved(&vanilla, pos));
    assert_eq!(map(&level, 0), map(&vanilla, 0));
    assert_eq!(
        level.structure_refs().to_nbt(),
        vanilla.structure_refs().to_nbt()
    );
}

#[test]
fn a_dolphin_finds_the_treasure_of_the_tick() {
    const WANTED: &[&str] = &["minecraft:shipwreck", "minecraft:ocean_ruin_cold"];
    let level = world(true);
    let at = BlockPos::new(100, 62, -300);
    let id = EntityId::from_raw(RawKey::from_bits(1 << 32).expect("live key"));
    let started = Instant::now();
    let found = loop {
        assert!(started.elapsed() < PATIENCE, "the treasure never comes");
        match nearest(&level, id, WANTED, at, 50) {
            Nearest::Searching => std::thread::sleep(Duration::from_millis(1)),
            Nearest::Found(found) => break found,
            Nearest::InTick => panic!("not searched beside the tick"),
        }
    };
    let none = crate::hooks::HookWorld::NONE;
    let started = Instant::now();
    let in_tick = crate::locate::nearest_named(&level, none, WANTED, at, 50);
    println!("treasure in the tick: {:?}", started.elapsed());
    assert_eq!(found, in_tick);
    assert!(found.is_some());
}
