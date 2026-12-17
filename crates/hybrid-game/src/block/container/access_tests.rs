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
