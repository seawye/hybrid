//! Plugin handlers of `INVENTORY_MOVE_ITEM` that write the world through the lent level
//! ([`crate::hooks::GameHooks::event_level`]): a hopper or dropper move goes on only on what
//! is still there, and never puts a stack copied before the event back.

use hybrid_base::{BlockPos, Direction};
use hybrid_data::block::property::FACING;
use std::sync::Arc;

use hybrid_data::block::ids;
use hybrid_data::item::ids as items;

use crate::block::container::items_mut;
use crate::hooks::{Event, EventKind, GameHooks, LentLevel};
use crate::item::ItemStack;
use crate::level::tests::flat_level;
use crate::level::{Level, update};

/// The hopper (facing down), the chest below and the chest above it.
const HOPPER: BlockPos = BlockPos::new(4, -59, 4);
const BELOW: BlockPos = BlockPos::new(4, -60, 4);
const ABOVE: BlockPos = BlockPos::new(4, -58, 4);
/// A block no container reads.
const ELSEWHERE: BlockPos = BlockPos::new(1, -59, 1);

/// A plugin that runs `write` on the lent level in every `INVENTORY_MOVE_ITEM` handler,
/// counting it as a plugin write (as the server's write path does).
struct OnMove(fn(&mut Level));

impl GameHooks for OnMove {
    fn wants(&self, kind: EventKind) -> bool {
        kind == EventKind::InventoryMoveItem
    }

    fn event_level(&self, lent: &mut LentLevel<'_>, _: &mut Event) {
        (self.0)(lent.level);
        lent.level.note_plugin_write();
    }
}

fn place(level: &mut Level, pos: BlockPos, block: hybrid_data::block::BlockId) {
    level.set_block(pos, block.default_state(), update::ALL);
}

fn put(level: &mut Level, pos: BlockPos, slot: usize, n: i32) {
    if let Some(s) = items_mut(level, pos).and_then(|s| s.get_mut(slot)) {
        *s = ItemStack::new(items::STONE.0, n);
    }
}

fn count(level: &Level, pos: BlockPos) -> i32 {
    crate::block::container::items(level, pos).map_or(0, |s| s.iter().map(|s| s.count).sum())
}

/// A hopper holding `n` stone above a chest, with the plugin `write`.
fn hopper_over_chest(n: i32, write: fn(&mut Level)) -> Level {
    let mut level = flat_level();
    place(&mut level, BELOW, ids::CHEST);
    place(&mut level, HOPPER, ids::HOPPER);
    put(&mut level, HOPPER, 0, n);
    level.set_hooks(Arc::new(OnMove(write)));
    level
}

fn tick(level: &mut Level) {
    level.tick_time();
    level.tick_block_entities();
}

/// A handler that empties the hopper's slot: nothing arrives in the chest (no item out of
/// the copy taken before the event).
#[test]
fn emptied_source_moves_nothing() {
    let mut level = hopper_over_chest(5, |level| put(level, HOPPER, 0, 0));
    tick(&mut level);
    assert_eq!((count(&level, HOPPER), count(&level, BELOW)), (0, 0));
}

/// A handler that removes the target chest: the hopper keeps its items.
#[test]
fn removed_target_keeps_the_item() {
    let mut level = hopper_over_chest(5, |level| {
        level.set_block(BELOW, ids::AIR.default_state(), update::ALL);
    });
    tick(&mut level);
    assert_eq!(count(&level, HOPPER), 5);
    assert!(crate::block::container::items(&level, BELOW).is_none());
}

/// A handler that writes a block no container reads: the move goes on as without the write.
#[test]
fn unrelated_write_moves_on() {
    let mut level = hopper_over_chest(5, |level| place(level, ELSEWHERE, ids::STONE));
    tick(&mut level);
    assert_eq!((count(&level, HOPPER), count(&level, BELOW)), (4, 1));
}

/// A handler that empties the chest a hopper sucks from: nothing arrives in the hopper.
#[test]
fn emptied_suck_source_moves_nothing() {
    let mut level = flat_level();
    place(&mut level, ABOVE, ids::CHEST);
    place(&mut level, HOPPER, ids::HOPPER);
    put(&mut level, ABOVE, 0, 3);
    level.set_hooks(Arc::new(OnMove(|level| put(level, ABOVE, 0, 0))));
    tick(&mut level);
    assert_eq!((count(&level, ABOVE), count(&level, HOPPER)), (0, 0));
}

/// A dropper whose move handler empties its slot: the slot stays empty (the copy from before
/// the event does not come back) and nothing arrives in the chest.
#[test]
fn dropper_keeps_what_the_handler_left() {
    let mut level = flat_level();
    place(&mut level, BELOW, ids::CHEST);
    let facing_down = ids::DROPPER.default_state().with(FACING, Direction::Down);
    level.set_block(HOPPER, facing_down.expect("state"), update::ALL);
    put(&mut level, HOPPER, 0, 5);
    level.set_hooks(Arc::new(OnMove(|level| put(level, HOPPER, 0, 0))));
    assert!(crate::block::dispenser::dispense_from(&mut level, HOPPER));
    assert_eq!((count(&level, HOPPER), count(&level, BELOW)), (0, 0));
}
