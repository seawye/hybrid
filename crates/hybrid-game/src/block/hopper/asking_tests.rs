//! How often hoppers ask plugins about a move, when they sleep while one listens, and whom the
//! event names.

use std::sync::{Arc, Mutex};

use hybrid_base::BlockPos;
use hybrid_data::block::ids;
use hybrid_data::item::{ItemId, ids as items};

use crate::block::container::items_mut;
use crate::hooks::{Event, EventKind, GameHooks, LentLevel};
use crate::item::ItemStack;
use crate::level::tests::flat_level;
use crate::level::{BlockEntity, Level, update};

const HOPPER: BlockPos = BlockPos::new(4, -59, 4);
const BELOW: BlockPos = BlockPos::new(4, -60, 4);
const ABOVE: BlockPos = BlockPos::new(4, -58, 4);

/// A move plugins were asked about: the tick, the minecart, the other container's entity and
/// whether the source pushes.
type Asked = (i64, u128, u128, i64);

/// Notes every move plugins are asked about, and cancels it with `cancel`.
#[derive(Default)]
struct Listener {
    cancel: bool,
    asked: Mutex<Vec<Asked>>,
}

impl GameHooks for Listener {
    fn wants(&self, kind: EventKind) -> bool {
        kind == EventKind::InventoryMoveItem
    }

    fn event_level(&self, lent: &mut LentLevel<'_>, event: &mut Event) {
        let asked = (
            lent.level.game_time(),
            event.entity,
            event.source,
            event.value,
        );
        self.asked.lock().expect("asked").push(asked);
        event.cancelled = self.cancel;
    }
}

/// A flat world with a hopper and a listener.
fn listening(cancel: bool) -> (Level, Arc<Listener>) {
    let mut level = flat_level();
    place(&mut level, HOPPER, ids::HOPPER);
    let listener = Arc::new(Listener {
        cancel,
        ..Listener::default()
    });
    level.set_hooks(Arc::clone(&listener) as _);
    (level, listener)
}

fn place(level: &mut Level, pos: BlockPos, block: hybrid_data::block::BlockId) {
    level.set_block(pos, block.default_state(), update::ALL);
}

fn put(level: &mut Level, pos: BlockPos, slot: usize, item: ItemId, n: i32) {
    if let Some(s) = items_mut(level, pos).and_then(|s| s.get_mut(slot)) {
        *s = ItemStack::new(item.0, n);
    }
}

fn count(level: &Level, pos: BlockPos) -> i32 {
    crate::block::container::items(level, pos).map_or(0, |s| s.iter().map(|s| s.count).sum())
}

/// The ticks from the first of `n` in which plugins were asked.
fn asked_in(level: &mut Level, listener: &Listener, n: i64) -> Vec<i64> {
    let start = level.game_time() + 1;
    listener.asked.lock().expect("asked").clear();
    for _ in 0..n {
        level.tick_time();
        level.tick_block_entities();
    }
    let asked = listener.asked.lock().expect("asked");
    asked.iter().map(|a| a.0 - start).collect()
}

fn asleep(level: &Level) -> bool {
    matches!(level.block_entity(HOPPER), Some(BlockEntity::Hopper(h)) if h.sleep.is_asleep())
}

/// The chest below holds one dirt per slot: not full, but without room for stone.
fn dirt_below(level: &mut Level) {
    place(level, BELOW, ids::CHEST);
    for slot in 0..27 {
        put(level, BELOW, slot, items::DIRT, 1);
    }
}

#[test]
fn a_move_without_room_is_asked_about_once_per_cooldown() {
    let (mut level, listener) = listening(false);
    dirt_below(&mut level);
    put(&mut level, HOPPER, 0, items::STONE, 5);
    assert_eq!(asked_in(&mut level, &listener, 20), [0, 8, 16]);
    assert_eq!(count(&level, HOPPER), 5);

    // Room: asked and moved in the same tick, as Vanilla moves it.
    put(&mut level, BELOW, 3, items::STONE, 1);
    assert_eq!(asked_in(&mut level, &listener, 1), [0]);
    assert_eq!((count(&level, HOPPER), count(&level, BELOW)), (4, 28));

    // The same for a hopper that pulls.
    let (mut level, listener) = listening(false);
    place(&mut level, ABOVE, ids::CHEST);
    put(&mut level, ABOVE, 0, items::STONE, 3);
    place(&mut level, BELOW, ids::AIR);
    for slot in 0..5 {
        put(&mut level, HOPPER, slot, items::DIRT, 1);
    }
    assert_eq!(asked_in(&mut level, &listener, 20), [0, 8, 16]);
    put(&mut level, HOPPER, 2, items::DIRT, 0);
    assert_eq!(asked_in(&mut level, &listener, 1), [0]);
    assert_eq!((count(&level, ABOVE), count(&level, HOPPER)), (2, 5));
}

#[test]
fn a_hopper_sleeps_while_a_plugin_listens_unless_it_was_asked() {
    // Nothing to move: asleep, and awake as soon as there is something.
    let (mut level, listener) = listening(false);
    place(&mut level, ABOVE, ids::CHEST);
    place(&mut level, BELOW, ids::CHEST);
    assert_eq!(asked_in(&mut level, &listener, 2), [] as [i64; 0]);
    assert!(asleep(&level));
    put(&mut level, ABOVE, 0, items::STONE, 1);
    assert_eq!(asked_in(&mut level, &listener, 9), [0, 8]);
    assert_eq!((count(&level, ABOVE), count(&level, BELOW)), (0, 1));

    // Refused: asked again after each cooldown, never asleep.
    let (mut level, listener) = listening(true);
    place(&mut level, BELOW, ids::CHEST);
    put(&mut level, HOPPER, 0, items::STONE, 1);
    assert_eq!(asked_in(&mut level, &listener, 17), [0, 8, 16]);
    assert!(!asleep(&level));
    assert_eq!((count(&level, HOPPER), count(&level, BELOW)), (1, 0));
}

#[test]
fn the_event_names_carts_and_boats_with_a_chest() {
    let load = |level: &mut Level, id: &str, y: f64, uuid: i32, items: &str| {
        let nbt = format!(
            "{{id:\"minecraft:{id}\",Pos:[4.5d,{y}d,4.5d],UUID:[I;0,0,0,{uuid}],Items:[{items}]}}"
        );
        let nbt = hybrid_nbt::snbt::parse_compound(&nbt).expect("snbt");
        assert!(level.load_entity(nbt));
    };
    let stone = "{Slot:0b,id:\"minecraft:stone\",count:1}";
    for vehicle in ["chest_minecart", "hopper_minecart", "oak_chest_boat"] {
        let (mut level, listener) = listening(false);
        place(&mut level, BELOW, ids::AIR);
        load(&mut level, vehicle, -57.9, 7, stone);
        load(&mut level, vehicle, -59.9, 8, "");
        asked_in(&mut level, &listener, 9);
        let asked: Vec<_> = listener.asked.lock().expect("asked").clone();
        let named: Vec<_> = asked.iter().map(|a| (a.1, a.2, a.3)).collect();
        assert_eq!(named, [(0, 7, 0), (0, 8, 1)], "{vehicle}");
    }
}
