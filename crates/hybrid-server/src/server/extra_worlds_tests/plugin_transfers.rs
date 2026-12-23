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
        // The other player's file is written already; only what is missing waits in the log.
        let other = format!("players/data/{}.dat", uuid_string(2));
        fs::create_dir_all(copy.join("players/data")).unwrap();
        fs::copy(level.join(&other), copy.join(&other)).unwrap();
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

/// Takes the item in the first inventory slot when a menu closes.
#[derive(Default)]
struct TakesOnClose(std::sync::atomic::AtomicUsize);

impl hybrid_game::hooks::GameHooks for TakesOnClose {
    fn wants(&self, kind: hybrid_game::hooks::EventKind) -> bool {
        kind == hybrid_game::hooks::EventKind::InventoryClose
    }

    fn event_lent(
        &self,
        _: hybrid_game::hooks::HookWorld<'_>,
        _: &mut hybrid_game::hooks::Event,
        _: u128,
        menu: &mut dyn hybrid_game::hooks::LentMenu,
    ) {
        menu.inventory_mut().items[0] = hybrid_game::item::ItemStack::default();
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The close event of a menu comes before the quit event, once, and what it takes is not saved.
#[test]
fn an_open_menu_closes_before_its_player_quits() {
    use crate::players::Leave;
    use hybrid_data::item::ids::OAK_LOG;
    use hybrid_game::{inventory::PlayerInventory, item::ItemStack, menu};
    use hybrid_plugin_host::GlobalWorlds;
    use hybrid_protocol::text::Component;
    use hybrid_storage::player_data::{PlayerFiles, PlayerRecordStore};
    use std::sync::atomic::Ordering::Relaxed;

    let (dir, mut server) = start("quit-menu", "");
    let _a = server.join_unread("Leaver", 1, None, 2);
    server.step_until_held(WorldId(0), 1);
    let global = Arc::clone(&server.global);
    let hooks = Arc::new(TakesOnClose::default());
    let mut worlds = lent::LentWorlds::new(&mut server);
    worlds.lend();
    let world = worlds.world(0).unwrap();
    let level = world.level_mut();
    level.set_hooks(hooks.clone());
    let id = level.entities.player_by_uuid(1).unwrap();
    let items = &mut level.entities.player_mut(id).unwrap().inventory.items;
    items[0] = ItemStack::new(OAK_LOG.0, 5);
    items[1] = ItemStack::new(OAK_LOG.0, 3);
    let kind = menu::MenuKind::Generic { rows: 1 };
    let stacks = vec![ItemStack::default(); 9];
    menu::open_plugin(level, id, kind, Component::text("shop"), stacks).unwrap();
    let leaving = world.leave_start(&global, 1, Leave::Disconnected).unwrap();
    assert_eq!(hooks.0.load(Relaxed), 1, "closed before the quit event");
    world.leave_end(&global, leaving, None);
    assert_eq!(hooks.0.load(Relaxed), 1);
    drop(worlds);
    // The server lists it as gone at the end of the tick; then a joint save writes the rest.
    server.step_once();
    let mut worlds = lent::LentWorlds::new(&mut server);
    worlds.lend();
    worlds.save_players_now().unwrap();
    drop(worlds);
    let data = PlayerFiles::new(&dir.join("world"));
    let saved = PlayerInventory::load(&data.read_data(1).unwrap().unwrap());
    let counts = [0, 1].map(|slot: usize| saved.items[slot].count);
    assert_eq!(counts, [0, 3]);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A plugin's teleport of a vehicle to another world (`entities.move_now`): the whole stack is
/// there once when it returns, rides again and stands still; with the velocity flags it keeps
/// its motion. A refused move leaves it as it is.
/// Cancels every spawn and vehicle creation but dropped items; counts the entities added to a world.
#[derive(Default)]
struct NoSpawns(std::sync::atomic::AtomicUsize);

impl hybrid_game::hooks::GameHooks for NoSpawns {
    fn wants(&self, kind: hybrid_game::hooks::EventKind) -> bool {
        use hybrid_game::hooks::EventKind as k;
        matches!(
            kind,
            k::EntitySpawn | k::VehicleCreate | k::EntityWorldChange
        )
    }

    fn event(&self, _: hybrid_game::hooks::HookWorld<'_>, event: &mut hybrid_game::hooks::Event) {
        use hybrid_game::hooks::codes::gameplay_action::ADD_TO_WORLD;
        if event.kind != hybrid_game::hooks::EventKind::EntityWorldChange {
            event.cancelled = !event.entity_type.ends_with("item");
        } else if event.flags >> 24 == ADD_TO_WORLD {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// Moving between worlds is no spawn: a plugin that cancels every spawn loses no entity.
#[test]
fn entities_move_to_another_world_with_their_passengers() {
    use hybrid_abi::entities::teleport_flag as flag;
    use hybrid_plugin_host::GlobalWorlds;

    let (dir, mut server) = start("entity-move", "");
    let _a = server.join_unread("Rider", 9, None, 2);
    server.step_until_held(WorldId(0), 9);
    let mut there = to(&server.services(), WorldId(1));
    there.pos.y = 95.0;
    let mut back = to(&server.services(), WorldId(0));
    back.pos.y = 95.0;
    let mut worlds = lent::LentWorlds::new(&mut server);
    worlds.lend();
    let level = worlds.world(0).unwrap().level_mut();
    let at = {
        let id = level.entities.player_by_uuid(9).unwrap();
        level.entities.store.get(id).unwrap().pos()
    };
    let mut ids = Vec::new();
    for (uuid, kind) in [(1, "minecart"), (2, "pig"), (3, "chicken")] {
        let data = hybrid_nbt::snbt::parse_compound(&format!(
            "{{id:\"minecraft:{kind}\",Pos:[{}d,{}d,{}d],Motion:[0.3d,0.2d,-0.1d],NoAI:1b}}",
            at.x, at.y, at.z
        ))
        .unwrap()
        .with("UUID", hybrid_nbt::Tag::uuid(uuid));
        assert!(level.load_entity(data));
        ids.push(level.entities.store.by_uuid(uuid).unwrap());
    }
    level.entities.add_passenger(ids[1], ids[0], false);
    level.entities.add_passenger(ids[2], ids[1], false);
    let player = level.entities.player_by_uuid(9).unwrap();
    level.entities.add_passenger(player, ids[1], true);

    let holds = |worlds: &mut lent::LentWorlds<'_>, world: usize| {
        let entities = worlds.world(world).unwrap().entities();
        [1, 2, 3, 9].map(|uuid| {
            let store = &entities.store;
            store
                .ids()
                .filter(|&id| store.get(id).is_some_and(|e| e.uuid() == uuid))
                .count()
        })
    };
    let mut stale = there;
    stale.world.generation += 1;
    assert_eq!(worlds.move_entity_now(1, &stale, 0), Err(status::NOT_FOUND));
    let mut outside = there;
    outside.pos.x = 4.0e7;
    assert_eq!(
        worlds.move_entity_now(1, &outside, 0),
        Err(status::INVALID_ARGUMENT)
    );
    assert_eq!(holds(&mut worlds, 0), [1; 4]);

    let hooks = Arc::new(NoSpawns::default());
    for world in [0, 1] {
        let level = worlds.world(world).unwrap().level_mut();
        level.set_hooks(hooks.clone());
    }
    let keep = flag::VELOCITY_X | flag::VELOCITY_Y | flag::VELOCITY_Z;
    for (from, target, to, flags) in [(0, 1, &there, keep), (1, 0, &back, 0)] {
        worlds.move_entity_now(1, to, flags).unwrap();
        assert_eq!(holds(&mut worlds, from), [0; 4]);
        assert_eq!(holds(&mut worlds, target), [1; 4]);
        let entities = worlds.world(target).unwrap().entities();
        let id = |uuid| entities.store.by_uuid(uuid);
        let player = entities.player_by_uuid(9).unwrap();
        assert_eq!(entities.vehicle_of(id(2).unwrap()), id(1));
        assert_eq!(entities.vehicle_of(id(3).unwrap()), id(2));
        assert_eq!(entities.vehicle_of(player), id(2));
        let motion = if flags == keep {
            hybrid_base::Vec3::new(0.3, 0.2, -0.1)
        } else {
            hybrid_base::Vec3::ZERO
        };
        for uuid in [1, 2, 3] {
            let e = entities.store.get(id(uuid).unwrap()).unwrap();
            assert_eq!(e.velocity(), motion, "{uuid}");
        }
        let pos = entities.store.get(id(1).unwrap()).unwrap().pos();
        assert_eq!((pos.x, pos.y, pos.z), (to.pos.x, to.pos.y, to.pos.z));
        let height = |uuid| entities.store.get(id(uuid).unwrap()).unwrap().pos().y;
        assert!(height(3) > height(2) && height(2) > height(1));
        let added = hooks.0.swap(0, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(added, 3, "cart, pig and chicken");
    }
    // A passenger alone gets off first; what rides it comes along, its lead stays.
    let entities = worlds.world(0).unwrap().entities_mut();
    let [cart, pig] = [1, 2].map(|uuid| entities.store.by_uuid(uuid).unwrap());
    entities.set_leash(pig, cart);
    worlds.move_entity_now(2, &there, 0).unwrap();
    assert_eq!(holds(&mut worlds, 0), [1, 0, 0, 0]);
    assert_eq!(holds(&mut worlds, 1), [0, 1, 1, 1]);
    assert!(!worlds.world(1).unwrap().entities().any_leashes());
    drop(worlds);
    server.step_once();
    assert_eq!(server.world_of(9), Some(WorldId(1)));
    let mut worlds = lent::LentWorlds::new(&mut server);
    worlds.lend();
    let store = &worlds.world(0).unwrap().entities().store;
    let item = hybrid_data::entity::ids::ITEM;
    let leads = store
        .ids()
        .filter(|&id| store.get(id).is_some_and(|e| e.kind() == item))
        .count();
    assert_eq!(leads, 1);
    drop(worlds);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
