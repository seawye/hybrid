use super::*;
use hybrid_data::item::ids::{COBBLESTONE, STONE};
use hybrid_game::hooks::{Event, EventKind, GameHooks, HookWorld, LentLevel};
use hybrid_game::inventory::Drop;
use hybrid_game::item::ItemStack;
use hybrid_game::level::Level;
use hybrid_game::player::drop_in_level;
use hybrid_plugin_host::GlobalWorlds as _;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Answer {
    Pass,
    Cancel,
    /// Makes it two items, then cancels.
    ChangeAndCancel,
    RemoveItem,
}

struct Listener(Answer, Mutex<u32>);

impl Listener {
    fn answer(&self, entities: &mut hybrid_game::entities::Entities, event: &mut Event) {
        *self.1.lock().unwrap() += 1;
        let item = entities.store.by_uuid(event.other).expect("the item");
        match self.0 {
            Answer::Pass => {}
            Answer::Cancel => event.cancelled = true,
            Answer::ChangeAndCancel => {
                entities.item_mut(item).unwrap().stack.count = 2;
                event.cancelled = true;
            }
            Answer::RemoveItem => assert!(entities.remove_by_plugin(item)),
        }
    }
}

impl GameHooks for Listener {
    fn wants(&self, kind: EventKind) -> bool {
        kind == EventKind::PlayerDropItem
    }

    fn event(&self, _: HookWorld<'_>, event: &mut Event) {
        panic!("a drop lends the entities: {:?}", event.kind);
    }

    fn event_level(&self, lent: &mut LentLevel<'_>, event: &mut Event) {
        self.answer(&mut lent.level.entities, event);
    }

    fn event_entities(
        &self,
        _: Option<&Level>,
        entities: &mut hybrid_game::entities::Entities,
        event: &mut Event,
    ) {
        self.answer(entities, event);
    }
}

/// The stone in the player's inventory and on the ground.
fn stone(level: &Level, uuid: u128) -> (i32, i32) {
    let count = |s: &ItemStack| if s.item == STONE.0 { s.count } else { 0 };
    let ents = &level.entities;
    let player = ents.player(ents.player_by_uuid(uuid).unwrap()).unwrap();
    let items = ents.store.ids().filter_map(|id| ents.item(id));
    (
        player.inventory.items.iter().map(count).sum(),
        items.map(|d| count(&d.stack)).sum(),
    )
}

/// Bukkit's `PlayerDropItemEvent` holds for every stack a player drops: cancelled, nothing
/// falls and the stack goes back as far as there is room (Paper loses the rest), once.
#[test]
fn a_cancelled_drop_never_falls() {
    let (dir, mut server) = start("player-drops", "");
    let uuid = 0x51;
    let _inbound = server.join_unread("Dropper", uuid, None, 2);
    server.step_until_held(WorldId(0), uuid);
    // Room for the stack, for four of it, or for none.
    for (free, room) in [(1, 64), (0, 4), (0, 0)] {
        for thrown in [false, true] {
            for answer in [
                Answer::Pass,
                Answer::Cancel,
                Answer::ChangeAndCancel,
                Answer::RemoveItem,
            ] {
                let mut worlds = lent::LentWorlds::new(&mut server);
                worlds.lend();
                let level = worlds.world(0).unwrap().level_mut();
                let id = level.entities.player_by_uuid(uuid).unwrap();
                let items = &mut level.entities.player_mut(id).unwrap().inventory.items;
                items.fill(ItemStack::new(COBBLESTONE.0, 64));
                if free == 1 {
                    items[9] = ItemStack::default();
                } else if room > 0 {
                    items[9] = ItemStack::new(STONE.0, 64 - room);
                }
                let had = items[9].count % 64;
                let listener = Arc::new(Listener(answer, Mutex::new(0)));
                level.set_hooks(listener.clone());
                let stack = ItemStack::new(STONE.0, 5);
                let fell = drop_in_level(level, id, Drop { stack, thrown });
                let what = format!("{answer:?} room {room} thrown {thrown}");
                assert_eq!(*listener.1.lock().unwrap(), 1, "{what}");
                assert_eq!(fell.is_some(), answer == Answer::Pass, "{what}");
                let had = if free == 1 || room == 0 { 0 } else { had };
                let (back, ground) = match answer {
                    Answer::Pass => (0, 5),
                    Answer::Cancel => (room.min(5), 0),
                    Answer::ChangeAndCancel => (room.min(2), 0),
                    Answer::RemoveItem => (0, 0),
                };
                assert_eq!(stone(level, uuid), (had + back, ground), "{what}");
                if let Some(fell) = fell {
                    assert!(level.entities.remove_by_plugin(fell));
                }
            }
        }
    }
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// What `/give` finds no room for, and what an item's use leaves over (an effect of the tick),
/// fire the event too.
#[test]
fn overflow_drops_ask_the_plugins() {
    let (dir, mut server) = start("player-overflow", "");
    let uuid = 0x52;
    let _inbound = server.join_unread("Dropper", uuid, None, 2);
    server.step_until_held(WorldId(0), uuid);
    let listener = Arc::new(Listener(Answer::Cancel, Mutex::new(0)));
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        let level = worlds.world(0).unwrap().level_mut();
        let id = level.entities.player_by_uuid(uuid).unwrap();
        let items = &mut level.entities.player_mut(id).unwrap().inventory.items;
        items.fill(ItemStack::new(COBBLESTONE.0, 64));
        level.set_hooks(listener.clone());
    }
    server.run_console_command("give Dropper minecraft:stone 3");
    assert_eq!(*listener.1.lock().unwrap(), 1);
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        let world = worlds.world(0).unwrap();
        assert_eq!(stone(world.level(), uuid), (0, 0));
        let player = (uuid, hybrid_data::entity::ids::PLAYER);
        world
            .survival
            .effects
            .push(hybrid_game::survival::Effect::DropItem {
                dropper: Some(player),
                uuid: 0x9001,
                random: 1,
                pos: hybrid_base::Vec3::new(0.5, 0.0, 0.5),
                velocity: hybrid_base::Vec3::ZERO,
                y_rot: 0.0,
                pickup_delay: 40,
                stack: ItemStack::new(STONE.0, 2),
            });
    }
    server.step_once();
    assert_eq!(*listener.1.lock().unwrap(), 2);
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        let level = worlds.world(0).unwrap().level();
        assert_eq!(stone(level, uuid), (0, 0));
    }
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
