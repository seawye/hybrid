//! A plugin's slot writes into block containers ([`ContainerRef::set_slots`]).

use hybrid_base::{BlockPos, Direction};
use hybrid_data::block::ids;
use hybrid_data::block::property::{CHEST_TYPE, FACING};
use hybrid_data::block::values::ChestType;
use hybrid_data::item::ids as items;

use super::ContainerRef;
use crate::item::ItemStack;
use crate::level::tests::{flat_level, tick};
use crate::level::update;

/// A double chest is one holder of 54 slots (the `type=right` half first): a write across
/// both halves lands in each, a stack is cut to its maximum, nothing else changes (no item
/// appears twice or goes missing), and the comparator at the first half reads the change.
#[test]
fn set_slots_writes_a_double_chest_like_a_hopper() {
    let mut level = flat_level();
    let y = -60;
    let (first, second) = (BlockPos::new(0, y, 0), BlockPos::new(0, y, 1));
    let chest = ids::CHEST.default_state().set(FACING, Direction::West);
    assert!(level.set_block(first, chest.set(CHEST_TYPE, ChestType::Right), update::ALL));
    assert!(level.set_block(second, chest.set(CHEST_TYPE, ChestType::Left), update::ALL));
    let comparator = ids::COMPARATOR.default_state().set(FACING, Direction::West);
    assert!(level.set_block(BlockPos::new(1, y, 0), comparator, update::ALL));
    level.neighbor_changed(BlockPos::new(1, y, 0), ids::STONE);
    tick(&mut level);
    tick(&mut level);
    assert_eq!(level.comparator_output(BlockPos::new(1, y, 0)), 0);

    let holder = ContainerRef::at(&level, second).expect("double chest");
    assert_eq!(holder, ContainerRef::Double(first, second));
    assert_eq!(holder.size(&level), 54);
    let diamonds = ItemStack::new(items::DIAMOND.0, 100);
    let stone = ItemStack::new(items::STONE.0, 1);
    assert!(holder.set_slots(&mut level, 26, vec![diamonds, stone.clone()]));
    assert!(!holder.set_slots(&mut level, 54, vec![stone.clone()]));

    assert_eq!(ContainerRef::Block(first).get(&level, 26).count, 64);
    assert_eq!(ContainerRef::Block(second).get(&level, 0), stone);
    let total: i32 = (0..54).map(|i| holder.get(&level, i).count).sum();
    assert_eq!(total, 65);
    tick(&mut level);
    tick(&mut level);
    assert_eq!(level.comparator_output(BlockPos::new(1, y, 0)), 1);
}

/// A plugin's slot size of a chest (Bukkit's `Inventory.setMaxStackSize`, Paper's transient
/// `maxStack`): `setItem` cuts to it, lowering it shortens no stack already there, and the
/// comparator reads the fill against it. Hoppers and entities have none.
#[test]
fn plugin_max_stack_limits_set_item_and_the_comparator() {
    let mut level = flat_level();
    let y = -60;
    let pos = BlockPos::new(0, y, 0);
    assert!(level.set_block(
        pos,
        ids::CHEST.default_state().set(FACING, Direction::West),
        update::ALL
    ));
    let comparator = ids::COMPARATOR.default_state().set(FACING, Direction::West);
    assert!(level.set_block(BlockPos::new(1, y, 0), comparator, update::ALL));
    level.neighbor_changed(BlockPos::new(1, y, 0), ids::STONE);
    let chest = ContainerRef::Block(pos);
    assert_eq!(chest.plugin_max_stack(&level), Some(99));
    assert!(chest.set_slots(&mut level, 0, vec![ItemStack::new(items::STONE.0, 10)]));
    assert!(chest.set_plugin_max_stack(&mut level, 1));
    assert_eq!(chest.plugin_max_stack(&level), Some(1));
    assert_eq!(chest.get(&level, 0).count, 10);
    assert!(chest.set_slots(&mut level, 1, vec![ItemStack::new(items::STONE.0, 5)]));
    assert_eq!(chest.get(&level, 1).count, 1);
    tick(&mut level);
    tick(&mut level);
    // (10 / 1 + 1 / 1) / 27 of the way: floor(0.407 * 14) + 1.
    assert_eq!(level.comparator_output(BlockPos::new(1, y, 0)), 6);

    let hopper = BlockPos::new(3, y, 0);
    assert!(level.set_block(hopper, ids::HOPPER.default_state(), update::ALL));
    assert_eq!(ContainerRef::Block(hopper).plugin_max_stack(&level), None);
    assert!(!ContainerRef::Block(hopper).set_plugin_max_stack(&mut level, 1));
}
