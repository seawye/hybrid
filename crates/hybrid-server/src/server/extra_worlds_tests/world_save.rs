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
    let frame = server.frame.clone();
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
        assert!(world.reload_player(&global, &frame, uuid).unwrap());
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
        assert!(world.reload_player(&global, &frame, uuid).unwrap());
        assert_eq!(player(world), 0);
    }
    assert_eq!(
        server.player_store.load_for_reload(uuid).unwrap(),
        disk.load(uuid).unwrap()
    );
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
