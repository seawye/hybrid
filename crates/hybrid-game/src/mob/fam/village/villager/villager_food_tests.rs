use super::*;

/// `itemStack.get(VILLAGER_FOOD)` (I6-35 of #272): the stack's own value counts.
#[test]
fn patched_villager_food() {
    use hybrid_protocol::components::ids::VILLAGER_FOOD;
    let mut bread = ItemStack::new(items::BREAD.0, 1);
    assert_eq!(stack_villager_food(&bread), Some(4));
    bread.patch_mut().set(VILLAGER_FOOD, vec![7u8].into());
    assert_eq!(stack_villager_food(&bread), Some(7));
    let mut potato = ItemStack::new(items::POTATO.0, 1);
    potato.remove_component(VILLAGER_FOOD);
    assert_eq!(stack_villager_food(&potato), None);
    let mut stick = ItemStack::new(items::STICK.0, 1);
    assert_eq!(stack_villager_food(&stick), None);
    stick.patch_mut().set(VILLAGER_FOOD, vec![2u8].into());
    assert_eq!(stack_villager_food(&stick), Some(2));
}
