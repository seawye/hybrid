use super::*;
use hybrid_data::names;

#[test]
fn plugin_transfers_recover_both_worlds_together() {
    use crate::plugins::PluginWorld;
    use hybrid_abi::{Items, Text, inventories::MenuSpec, item_stack};
    use hybrid_data::item::ids::OAK_LOG;
    use hybrid_game::{inventory::PlayerInventory, item::ItemStack, menu};
    use hybrid_plugin_host::GlobalWorlds;
    use hybrid_plugin_host::api::{InventoriesGlobal, InventoriesWrite, PlayersWrite};
    use hybrid_protocol::packets::play::serverbound::ContainerInput;
    use hybrid_storage::player_data::{PlayerFiles, PlayerRecordStore, uuid_string};

    for format in ["anvil", "hybrid"] {
        let (dir, mut server) = start(
            &format!("plugin-transfer-{format}"),
            &format!("[storage]\nworld-format = \"{format}\"\n"),
        );
        let _a = server.join_unread("Sender", 1, None, 2);
        let _b = server.join_new_at(
            "Receiver",
            2,
            None,
            2,
            (names::dimension::THE_NETHER, [0.5, 95., 0.5], [0., 0.]),
        );
        server.step_until_held(WorldId(0), 1);
        server.step_until_held(WorldId(1), 2);
        // A successful give spawns the pickup animation. Its chunk must accept entity saves.
        let chunk = hybrid_base::ChunkPos::new(0, 0);
        let deadline = Instant::now() + WAIT;
        while let Worlds::Sequential(worlds) = &server.worlds {
            if worlds[1].as_ref().unwrap().level().entities_loaded(chunk) {
                break;
            }
            assert!(Instant::now() < deadline);
            server.step_once();
        }
        let level = dir.join("world");
        let counts = |path: &Path| {
            let disk = PlayerFiles::new(path);
            [1, 2].map(|id| {
                let data = disk.read_data(id).unwrap().unwrap();
                PlayerInventory::load(&data)
                    .items
                    .iter()
                    .filter(|s| s.item == OAK_LOG.0)
                    .map(|s| s.count)
                    .sum::<i32>()
            })
        };
        let frame = server.frame.clone();
        let writer = server.global.world.level.writer().clone();
        let hooks = crate::plugins::world_hooks(&server.global, WorldId(0));
        let stack = server
            .global
            .plugin
            .item_stacks
            .insert(ItemStack::new(OAK_LOG.0, 5))
            .unwrap();
        let container = server
            .services()
            .create_container(&Caller::server(), 9)
            .unwrap();
        let [a, b] = [1, 2].map(Uuid::from_u128);
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        let mut source = PluginWorld(worlds.world(0).unwrap(), &*frame);
        source.set_slot(a, "hotbar.0", stack).unwrap();
        worlds.save_players_now().unwrap();
        assert_eq!(counts(&level), [5, 0]);

        let mut source = PluginWorld(worlds.world(0).unwrap(), &*frame);
        source.set_slot(a, "hotbar.0", item_stack::EMPTY).unwrap();
        // Shared unsaved changes: the call only requests the next joint save.
        source.save_live(a).unwrap();
        let mut target = PluginWorld(worlds.world(1).unwrap(), &*frame);
        target.give(b, stack).unwrap();
        target.save_live(b).unwrap();
        assert_eq!(counts(&level), [5, 0]);
        worlds.save_players_now().unwrap();
        assert_eq!(counts(&level), [0, 5]);

        let mut source = PluginWorld(worlds.world(1).unwrap(), &*frame);
        assert_eq!(source.take_into(b, "hotbar.0", container, 0, 5).unwrap(), 5);
        source.save_live(b).unwrap();
        let target = worlds.world(0).unwrap();
        target.level_mut().set_hooks(Arc::new(hooks));
        let spec = MenuSpec {
            size: hybrid_abi::size_of::<MenuSpec>(),
            menu_type: Str::new("generic_9x1"),
            title: Text::plain("Transfer"),
            items: Items::new(&[]),
            container,
            bound: 0,
            block: hybrid_abi::BlockPos { x: 0, y: 0, z: 0 },
            offers: Str::EMPTY,
        };
        PluginWorld(target, &*frame).open_menu(a, &spec).unwrap();
        assert!(writer.journal().unwrap().independent(0).is_ok());
        let id = target.entities().player_by_uuid(1).unwrap();
        menu::with_open_menu(target.level_mut(), id, |slots, _| {
            menu::click(
                None,
                slots,
                0,
                0,
                ContainerInput::Swap,
                menu::ClickContext { infinite: false },
                &mut Vec::new(),
            );
        })
        .unwrap();
        PluginWorld(target, &*frame).save_live(a).unwrap();
        assert_eq!(counts(&level), [0, 5]);

        // Interrupt installation after sealing. Replay just the durable log in a fresh directory.
        assert!(worlds.capture_group());
        assert!(writer.barrier());
        let player = level.join(format!("players/data/{}.dat", uuid_string(1)));
        let old = player.with_extension("before");
        fs::rename(&player, &old).unwrap();
        fs::create_dir(&player).unwrap();
        assert!(!writer.publish_now());
        let restart = dir.join("restart");
        let copy = restart.join("world");
        fs::create_dir_all(copy.join("hybrid")).unwrap();
        let redo = "hybrid/transfer.redo";
        fs::copy(level.join(redo), copy.join(redo)).unwrap();
        hybrid_storage::journal::recover(&restart, &copy).unwrap();
        assert_eq!(counts(&copy), [5, 0]);

        fs::remove_dir(&player).unwrap();
        fs::rename(old, &player).unwrap();
        assert!(writer.publish_now());
        for (index, player) in [a, b].into_iter().enumerate() {
            PluginWorld(worlds.world(index).unwrap(), &*frame)
                .save_live(player)
                .unwrap();
        }
        assert_eq!(counts(&level), [5, 0]);
        drop(worlds);
        server.shutdown();
        let _ = fs::remove_dir_all(&dir);
    }
}

/// A quit handler of the joint input phase moves the leaving player to another world
/// (`server/joint_input.rs`): the player is saved and removed once, where the handler left it,
/// with its items, and no world keeps it.
#[test]
fn player_moved_while_quitting_is_saved_once_where_it_ends() {
    use crate::players::Leave;
    use crate::plugins::PluginWorld;
    use hybrid_data::item::ids::OAK_LOG;
    use hybrid_game::{inventory::PlayerInventory, item::ItemStack};
    use hybrid_plugin_host::GlobalWorlds;
    use hybrid_plugin_host::api::InventoriesWrite;
    use hybrid_protocol::text::Component;
    use hybrid_storage::player_data::{PlayerFiles, PlayerRecordStore};

    let (dir, mut server) = start("quit-move", "");
    let _a = server.join_unread("Leaver", 1, None, 2);
    let _b = server.join_new_at(
        "Stayer",
        2,
        None,
        2,
        (names::dimension::THE_NETHER, [0.5, 95., 0.5], [0., 0.]),
    );
    server.step_until_held(WorldId(0), 1);
    server.step_until_held(WorldId(1), 2);
    let nether = handle(&server.services(), WorldId(1));
    let frame = server.frame.clone();
    let global = Arc::clone(&server.global);
    let stack = global
        .plugin
        .item_stacks
        .insert(ItemStack::new(OAK_LOG.0, 5))
        .unwrap();
    let a = Uuid::from_u128(1);
    let mut worlds = lent::LentWorlds::new(&mut server);
    worlds.lend();
    PluginWorld(worlds.world(0).unwrap(), &*frame)
        .set_slot(a, "hotbar.0", stack)
        .unwrap();

    let reason = Box::new(Component::text("bye"));
    let leaving = worlds
        .world(0)
        .unwrap()
        .leave_start(&global, 1, Leave::Kick(reason))
        .unwrap();
    // The quit handler moves it (every world is lent, no player borrowed).
    let to = Location {
        world: nether,
        pos: Vec3 {
            x: 0.5,
            y: 95.,
            z: 0.5,
        },
        yaw: 0.,
        pitch: 0.,
    };
    worlds.move_player_now(1, &to).unwrap();
    assert!(!worlds.world(0).unwrap().holds_player(1));
    worlds.world(1).unwrap().leave_end(&global, leaving, None);
    assert!(!worlds.world(1).unwrap().holds_player(1));
    assert!(worlds.world(1).unwrap().holds_player(2));
    drop(worlds);
    // The server lists it as gone at the end of the tick; then a joint save writes the rest.
    server.step_once();
    assert_eq!(server.world_of(1), None);
    let mut worlds = lent::LentWorlds::new(&mut server);
    worlds.lend();
    worlds.save_players_now().unwrap();

    let data = PlayerFiles::new(&dir.join("world"))
        .read_data(1)
        .unwrap()
        .unwrap();
    let logs: i32 = PlayerInventory::load(&data)
        .items
        .iter()
        .filter(|s| s.item == OAK_LOG.0)
        .map(|s| s.count)
        .sum();
    assert_eq!(logs, 5);
    assert_eq!(
        data.get("Dimension").and_then(hybrid_nbt::Tag::as_str),
        Some(names::dimension::THE_NETHER)
    );
    drop(worlds);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
