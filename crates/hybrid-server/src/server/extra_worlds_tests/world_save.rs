use super::*;

#[test]
fn explicit_world_saves_preserve_player_reloads_with_auto_save_off() {
    use hybrid_data::item::ids::OAK_LOG;
    use hybrid_game::inventory::PlayerInventory;
    use hybrid_game::item::ItemStack;
    use hybrid_plugin_host::GlobalWorlds;

    let (dir, mut server) = start("world-save", "[extra-worlds.lobby]\ngenerator = \"void\"\n");
    let global = server.global.clone();
    let level = &global.world.level;
    level
        .auto_save
        .store(false, std::sync::atomic::Ordering::Relaxed);
    let journal = level.writer().journal().unwrap();
    let uuid = 0x1234;
    let _inbound = server.join_unread("Traveller", uuid, None, 2);
    server.step_until_held(WorldId(0), uuid);
    let main = handle(&server.services(), WorldId(0));
    let lobby = handle(
        &server.services(),
        global.world.dimensions.world("minecraft:lobby").unwrap(),
    );
    let disk = PlayerDataStore::files(level.data.dir());
    let on_disk = || PlayerInventory::load(&disk.load(uuid).unwrap().unwrap().other).items[0].count;
    let set = |world: &mut ServerWorld, count| {
        let entities = &mut world.level_mut().entities;
        let id = entities.player_by_uuid(uuid).unwrap();
        entities.player_mut(id).unwrap().inventory.items[0] = ItemStack::new(OAK_LOG.0, count);
    };
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        let world = worlds.world(0).unwrap();
        set(world, 1);
        assert!(world.save_player_data(&global, uuid).unwrap());
        set(world, 6);
        worlds.save_now(lobby, true).unwrap();
        assert_eq!(on_disk(), 1);
        worlds.save_now(main, true).unwrap();
        assert_eq!(on_disk(), 6);
        set(worlds.world(0).unwrap(), 4);
        worlds.save_now(main, false).unwrap();
    }
    server.commit_transfers(false);
    assert!(level.writer().barrier());
    assert_eq!(on_disk(), 4);
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        set(worlds.world(0).unwrap(), 2);
        worlds.save_now(main, false).unwrap();
        journal.link(0);
        assert_eq!(worlds.save_now(main, true), Err(status::DENIED));
    }
    server.commit_transfers(false);
    assert!(level.writer().barrier());
    assert!(journal.independent(0).is_ok());
    assert_eq!(on_disk(), 2);
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        let world = worlds.world(0).unwrap();
        assert!(world.reload_player(&global, uuid).unwrap());
        let id = world.entities().player_by_uuid(uuid).unwrap();
        assert_eq!(
            world.entities().player(id).unwrap().inventory.items[0].count,
            1
        );
        set(world, 3);
        assert!(world.save_player_data(&global, uuid).unwrap());
        assert_eq!(on_disk(), 3);
        // Reading back the same stacks changes no equipment (no EntityEquipmentChangedEvent).
        let player = |world: &mut ServerWorld| {
            let entities = &mut world.level_mut().entities;
            let id = entities.player_by_uuid(uuid).unwrap();
            entities
                .player_mut(id)
                .unwrap()
                .equipment_changes(None)
                .len()
        };
        assert_eq!(player(world), 1);
        assert!(world.reload_player(&global, uuid).unwrap());
        assert_eq!(player(world), 0);
    }
    assert_eq!(
        server.player_store.load_for_reload(uuid).unwrap(),
        disk.load(uuid).unwrap()
    );
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// `PlayerList.removeAll` at the stop: an ender pearl the player owns in another world goes
/// to the player's data with it, not into that world's chunks apart from its owner.
#[test]
fn stop_saves_ender_pearls_owned_in_other_worlds() {
    use hybrid_nbt::{Compound, List, Tag};

    let (dir, mut server) = start("stop-pearls", "");
    let global = server.global.clone();
    let frame = server.frame.clone();
    let nether = global
        .world
        .dimensions
        .world("minecraft:the_nether")
        .expect("the nether");
    let uuid = 0x1234;
    let _inbound = server.join_unread("Traveller", uuid, None, 2);
    server.step_until_held(WorldId(0), uuid);
    let mut pearl = Compound::new();
    pearl.insert("id", Tag::String("minecraft:ender_pearl".to_owned()));
    pearl.insert(
        "Pos",
        Tag::List(List(vec![
            Tag::Double(0.5),
            Tag::Double(100.0),
            Tag::Double(0.5),
        ])),
    );
    pearl.insert("UUID", Tag::uuid(0x5678));
    pearl.insert("Owner", Tag::uuid(uuid));
    pearl.insert(
        hybrid_game::mob::DIMENSION_TAG,
        Tag::String("minecraft:the_nether".to_owned()),
    );
    match &mut server.worlds {
        Worlds::Sequential(worlds) => worlds[nether.index()]
            .as_mut()
            .expect("the nether is loaded")
            .load_pearls(&global, &frame, vec![pearl]),
        Worlds::Parallel(_) => unreachable!("sequential test server"),
    }
    if let Worlds::Sequential(worlds) = &server.worlds {
        let nether = worlds[nether.index()]
            .as_ref()
            .expect("the nether is loaded");
        assert_eq!(nether.level().entities.all_missiles().count(), 1);
    }
    let disk = PlayerDataStore::files(global.world.level.data.dir());
    server.shutdown();
    let data = disk.load(uuid).unwrap().expect("the player's data");
    let Some(Tag::List(pearls)) = data.other.get("ender_pearls") else {
        panic!("no ender pearls saved: {:?}", data.other);
    };
    let dimensions: Vec<_> = pearls
        .0
        .iter()
        .filter_map(Tag::as_compound)
        .map(|p| p.get(hybrid_game::mob::DIMENSION_TAG).cloned())
        .collect();
    assert_eq!(
        dimensions,
        [Some(Tag::String("minecraft:the_nether".to_owned()))]
    );
    let _ = fs::remove_dir_all(&dir);
}

/// Paper's `Player.loadData` (`Entity.load`): the saved position and game mode replace the live
/// ones without a word to the client, so its next move puts the player back where it stands.
#[test]
fn a_reload_moves_no_client() {
    use hybrid_base::Vec3;
    use hybrid_config::GameMode;
    use hybrid_game::item::ItemStack;
    use hybrid_plugin_host::GlobalWorlds;

    let (dir, mut server) = start("reload-position", "");
    let global = server.global.clone();
    let uuid = 0x4321;
    let _inbound = server.join_unread("Reloaded", uuid, None, 2);
    server.step_until_held(WorldId(0), uuid);
    let mut worlds = lent::LentWorlds::new(&mut server);
    worlds.lend();
    let world = worlds.world(0).unwrap();
    let id = world.entities().player_by_uuid(uuid).unwrap();
    let saved = world.entities().store.get(id).unwrap().pos();
    let saved_mode = world.entities().player(id).unwrap().game_mode;
    assert!(world.save_player_data(&global, uuid).unwrap());

    let entities = &mut world.level_mut().entities;
    let moved = Vec3::new(saved.x + 5.0, saved.y, saved.z);
    entities.store.get_mut(id).unwrap().set_pos(moved);
    let player = entities.player_mut(id).unwrap();
    player.game_mode = GameMode::Spectator;
    let teleport = player.connection.movement.pending_teleport().map(|t| t.0);
    let carried = ItemStack::new(hybrid_data::item::ids::OAK_LOG.0, 7);
    player.inventory.menu.carried = carried.clone();
    assert!(world.reload_player(&global, uuid).unwrap());

    let entities = world.entities();
    assert_eq!(entities.store.get(id).unwrap().pos(), saved);
    let player = entities.player(id).unwrap();
    assert_eq!(player.game_mode, saved_mode);
    assert_eq!(player.inventory.menu.carried, carried);
    let pending = player.connection.movement.pending_teleport().map(|t| t.0);
    assert_eq!(pending, teleport, "the reload teleports the client");
    drop(worlds);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn failed_save_keeps_a_lent_world_and_its_generation() {
    use hybrid_plugin_host::GlobalWorlds;

    let (dir, mut server) = start(
        "save-failure",
        "[performance.tick]\nparallel-dimensions = true\n\n[extra-worlds.lobby]\ngenerator = \"void\"\n\n[extra-worlds.other]\ngenerator = \"void\"\n",
    );
    let dims = server.global.world.dimensions.clone();
    let other = dims.world("minecraft:other").unwrap();
    let other = WorldHandle {
        index: u32::from(other.0),
        generation: dims.generation(other).unwrap(),
    };
    let id = dims.world("minecraft:lobby").unwrap();
    let generation = dims.generation(id).unwrap();
    let handle = WorldHandle {
        index: u32::from(id.0),
        generation,
    };
    let level = &server.global.world.level;
    let path = level.data.dir().join("level.dat");
    level.writer().flush();
    if path.exists() {
        fs::remove_file(&path).unwrap();
    }
    fs::create_dir_all(&path).unwrap();
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        assert_eq!(worlds.unload_now(handle, true), Err(status::ERROR));
        assert!(dims.is_loaded(id));
        assert_eq!(dims.generation(id), Some(generation));
        // Without a save the failed file, which is not the world's, does not keep it.
        assert_eq!(worlds.unload_now(other, false), Ok(()));
    }
    assert!(server.handle().run_in_world(id, |_| {}));
    fs::remove_dir(&path).unwrap();
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        worlds.save_players_now().unwrap();
        worlds.save_now(handle, false).unwrap();
        worlds.unload_now(handle, true).unwrap();
        assert!(!dims.is_loaded(id));
        assert_ne!(dims.generation(id), Some(generation));
        assert_eq!(worlds.save_now(handle, true), Err(status::NOT_FOUND));
    }
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
