use super::*;

/// A Nether's generator: netherrack up to y 31, a bedrock roof at y 127.
struct Roofed;

impl hybrid_chunk::slots::ChunkGeneratorProvider for Roofed {
    fn create(
        &self,
        world: &hybrid_chunk::slots::WorldInfo,
    ) -> Result<Arc<dyn hybrid_chunk::slots::ChunkGenerator>, String> {
        use hybrid_data::block::ids;
        let layers: Vec<_> = (world.min_y..=127)
            .map(|y| match y {
                ..32 => ids::NETHERRACK.default_state().0,
                127 => ids::BEDROCK.default_state().0,
                _ => world.air,
            })
            .collect();
        Ok(Arc::new(hybrid_chunk::slots::FlatGenerator::new(
            world, &layers,
        )))
    }
}

/// A new world of a dimension type with a ceiling (a Nether a plugin creates, Multiverse's
/// `/mv create <name> nether`) searches its spawn below the roof from the generator's spawn
/// height (`setInitialSpawn`, `hasCeiling`), as Paper does, not on the bedrock roof.
#[test]
fn a_new_nether_searches_its_spawn_below_the_roof() {
    let (dir, mut server) = start("nether-spawn", "");
    server.factory.generator = Box::new(Roofed);
    let spec = crate::worlds::WorldSpec {
        name: "Netherw".to_owned(),
        environment: Environment::Nether,
        generator: "normal".to_owned(),
        seed: Some(7),
        generate_structures: true,
        dimension_type: None,
        spawn: None,
        base: String::new(),
    };
    let nether = server.open_world_in_background(&spec, true).unwrap();
    server.step_until_loaded(nether);
    let spawn =
        hybrid_storage::level_dat::LevelData::read(&dir.join("world/dimensions/minecraft/netherw"))
            .unwrap()
            .and_then(|l| l.spawn)
            .expect("the searched spawn");
    assert_eq!(spawn.pos, [0, 32, 0]);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A move from the overworld into an extra world of the nether environment counts as entering
/// the Nether (`CraftDimensionUtil.getMainDimensionKey`): `enteredNetherPosition` is kept and
/// `changed_dimension` fires with `minecraft:the_nether` (Paper grants `story/enter_the_nether`).
#[test]
fn entering_a_plugin_nether_counts_as_entering_the_nether() {
    let (dir, mut server) = start("nether-enter", "");
    let services = server.services();
    let arena = open(&services, "Arena", world_create_flag::SEED).unwrap();
    let arena = WorldId(u16::try_from(arena.index).unwrap());
    server.step_until_loaded(arena);
    let uuid = 0x1933;
    let _inbound = server.join_unread("Traveller", uuid, None, 2);
    for _ in 0..3 {
        server.step_once();
    }
    services
        .move_to(
            &Caller::server(),
            Uuid::from_u128(uuid),
            &to(&services, arena),
        )
        .unwrap();
    server.step_until_held(arena, uuid);
    let Worlds::Sequential(worlds) = &server.worlds else {
        unreachable!("sequential test server")
    };
    let entities = worlds[arena.index()].as_ref().unwrap().entities();
    let player = entities
        .player_by_uuid(uuid)
        .and_then(|id| entities.player(id))
        .expect("the player arrived");
    assert!(player.survival.tracking.entered_nether.is_some());
    assert!(player.survival.portal.entered_nether_pos.is_some());
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// Fire lights nether portals in an extra world of the normal or the nether environment and
/// its End gateways make no exit; an extra world of the End's environment is the other way
/// round (Bukkit's `getTypeKey`, Multiverse's `/mv create <name> normal|nether|end`).
#[test]
fn plugin_worlds_take_portal_rules_from_their_environment() {
    let (dir, mut server) = start("portal-stem", "");
    let services = server.services();
    let cases = [
        ("Normalw", environment::NORMAL, true, false),
        ("Netherw", environment::NETHER, true, false),
        ("Endw", environment::THE_END, false, true),
    ];
    let mut opened = Vec::new();
    for (name, env, ..) in cases {
        let handle = open_in(&services, name, world_create_flag::SEED, env).unwrap();
        let world = WorldId(u16::try_from(handle.index).unwrap());
        server.step_until_loaded(world);
        opened.push(world);
    }
    let Worlds::Sequential(worlds) = &server.worlds else {
        unreachable!("sequential test server")
    };
    for ((name, _, portal, end), world) in cases.into_iter().zip(opened) {
        let settings = &worlds[world.index()].as_ref().unwrap().level().settings;
        assert_eq!(settings.portal_dimension, portal, "{name} lights portals");
        assert_eq!(settings.end_stem, end, "{name} is of the End's stem");
    }
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
