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

/// A plugin that puts `.0` in place of the moved item.
struct Replace(ItemStack);

impl GameHooks for Replace {
    fn wants(&self, kind: EventKind) -> bool {
        kind == EventKind::InventoryMoveItem
    }

    fn event_level(&self, _: &mut LentLevel<'_>, event: &mut Event) {
        event.item_out = Some(crate::hooks::item_snbt(&self.0));
    }
}

/// A changed item goes into the target; a hopper gives one item for it, also when it pulls, and
/// a dropper keeps its own.
#[test]
fn a_changed_item_arrives_in_place_of_the_moved_one() {
    let stacks = |level: &Level, pos| -> Vec<ItemStack> {
        let items = crate::block::container::items(level, pos).expect("container");
        items.iter().filter(|s| !s.is_empty()).cloned().collect()
    };
    let stone = |n| ItemStack::new(items::STONE.0, n);
    let logs = |n| ItemStack::new(items::OAK_LOG.0, n);

    let mut level = hopper_over_chest(5, |_| {});
    level.set_hooks(Arc::new(Replace(logs(2))));
    tick(&mut level);
    assert_eq!(stacks(&level, HOPPER), [stone(4)]);
    assert_eq!(stacks(&level, BELOW), [logs(2)]);

    let mut level = flat_level();
    place(&mut level, ABOVE, ids::CHEST);
    place(&mut level, HOPPER, ids::HOPPER);
    put(&mut level, ABOVE, 0, 3);
    level.set_hooks(Arc::new(Replace(logs(2))));
    tick(&mut level);
    assert_eq!(stacks(&level, ABOVE), [stone(2)]);
    assert_eq!(stacks(&level, HOPPER), [logs(2)]);

    let mut level = flat_level();
    place(&mut level, BELOW, ids::CHEST);
    let facing_down = ids::DROPPER.default_state().with(FACING, Direction::Down);
    level.set_block(HOPPER, facing_down.expect("state"), update::ALL);
    put(&mut level, HOPPER, 0, 5);
    level.set_hooks(Arc::new(Replace(logs(2))));
    assert!(crate::block::dispenser::dispense_from(&mut level, HOPPER));
    assert_eq!(stacks(&level, HOPPER), [stone(5)]);
    assert_eq!(stacks(&level, BELOW), [logs(2)]);
}

/// More of the same item than fits: what is left stays in the hopper, and nothing is made or
/// lost when nothing fits.
#[test]
fn a_changed_stack_that_does_not_fit_stays() {
    for (free, hopper, chest) in [(2, 7, 27 * 64), (0, 5, 27 * 64)] {
        let mut level = hopper_over_chest(5, |_| {});
        for slot in 0..27 {
            put(
                &mut level,
                BELOW,
                slot,
                if slot == 0 { 64 - free } else { 64 },
            );
        }
        // A plugin that adds four items to the one moved.
        level.set_hooks(Arc::new(Replace(ItemStack::new(items::STONE.0, 5))));
        tick(&mut level);
        assert_eq!(
            (count(&level, HOPPER), count(&level, BELOW)),
            (hopper, chest)
        );
    }
}

#[test]
fn partial_pickup_by_hoppers_syncs_the_remainder_even_in_vanilla() {
    use crate::block::container::ContainerRef;
    use crate::hooks::HookWorld;
    use crate::item_entity::ItemData;
    use crate::minecart::{self, MinecartData, MinecartKind};
    use hybrid_base::Vec3;
    use hybrid_world::entity::{EntityFlags, NetworkIds, Rotation};

    struct Cancel(bool);

    impl GameHooks for Cancel {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::InventoryPickupItem
        }
        fn event(&self, _: HookWorld<'_>, event: &mut Event) {
            event.cancelled = self.0;
        }
    }

    let mut level = flat_level();
    place(&mut level, HOPPER, ids::HOPPER);
    let net = NetworkIds::new();
    let pos = Vec3::new(4.5, -58.0, 4.5);
    let cart = minecart::spawn(
        &mut level.entities,
        &net,
        1,
        pos,
        Rotation::default(),
        MinecartData::new(MinecartKind::Hopper, 0),
    );
    let logs = |n| ItemStack::new(items::OAK_LOG.0, n);
    for into in [ContainerRef::Block(HOPPER), ContainerRef::Entity(cart)] {
        for slot in 0..into.size(&level) {
            into.set(&mut level, slot, logs(if slot == 0 { 59 } else { 64 }));
        }
        let drop = level.entities.spawn_item(
            net.next(),
            2,
            pos,
            Vec3::ZERO,
            0.0,
            ItemData::new(logs(6), 0, None, 0),
        );
        level
            .entities
            .store
            .get_mut(drop)
            .unwrap()
            .set_flags(EntityFlags::DATA_DIRTY, false);
        for cancel in [true, false] {
            level.set_hooks(Arc::new(Cancel(cancel)));
            assert!(!super::add_item_entity(&mut level, into, drop));
            assert_eq!(into.get(&level, 0), logs(if cancel { 59 } else { 64 }));
            assert_eq!(
                *level.entities.item(drop).unwrap().stack,
                logs(if cancel { 6 } else { 1 })
            );
            assert_eq!(
                level
                    .entities
                    .store
                    .get(drop)
                    .unwrap()
                    .flags()
                    .contains(EntityFlags::DATA_DIRTY),
                !cancel
            );
        }
        into.set(&mut level, 0, logs(63));
        assert!(super::add_item_entity(&mut level, into, drop));
        assert_eq!(into.get(&level, 0), logs(64));
        assert!(level.entities.item(drop).is_none());
    }
}

/// A full chest stays full after lowering its stack limit, even with an existing larger stack.
#[test]
fn hopper_respects_lowered_limit() {
    let mut level = hopper_over_chest(5, |_| {});
    let chest = super::ContainerRef::Block(BELOW);
    for slot in 0..chest.size(&level) {
        put(&mut level, BELOW, slot, if slot == 0 { 7 } else { 2 });
    }
    assert!(chest.set_plugin_max_stack(&mut level, 2));
    tick(&mut level);
    assert_eq!((count(&level, HOPPER), count(&level, BELOW)), (5, 59));
}

/// The same insertion path also accepts batches from crafters. Return anything that did not fit.
#[test]
fn batch_insertion_respects_lowered_limit() {
    let mut level = hopper_over_chest(5, |_| {});
    let chest = super::ContainerRef::Block(BELOW);
    assert!(chest.set_plugin_max_stack(&mut level, 2));
    put(&mut level, BELOW, 0, 1);
    let rest = super::add_item(
        &mut level,
        None,
        chest,
        ItemStack::new(items::STONE.0, 60),
        Some(Direction::Up),
    );
    assert_eq!(rest, ItemStack::new(items::STONE.0, 7));
    assert!((0..chest.size(&level)).all(|i| chest.get(&level, i).count == 2));
}
