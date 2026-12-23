//! Durability of weapons and equipment hit in combat (`hurtAndBreak`).

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// `ItemStack.hurtAndBreak(amount, player, slot)` of the stack at `index` of a player's
/// inventory.
pub(crate) fn hurt_inventory_item(
    ents: &mut Entities,
    env: &mut Env<'_>,
    owner: EntityId,
    index: usize,
    amount: i32,
) {
    let Some(p) = ents.player(owner) else {
        return;
    };
    let creative = p.game_mode == hybrid_config::GameMode::Creative;
    let slot = inventory_slot(p.inventory.selected, index);
    let stack = p.inventory.get(index).clone();
    let item_owner = crate::gameplay_events::ItemOwner::of(ents, env.hooks, env.hook_world, owner);
    let damage =
        crate::durability::change_by(env.data, &stack, amount, creative, env.random, item_owner);
    if damage == 0 {
        return;
    }
    let Some(p) = ents.player_mut(owner) else {
        return;
    };
    let crate::state::PlayerData {
        inventory,
        advancements,
        stats,
        ..
    } = p;
    let Some(s) = inventory.get_mut(index) else {
        return;
    };
    let d = item::damage(s).saturating_add(damage);
    let before = crate::gameplay_events::before_break(env.hooks, s);
    let broke = crate::advancements::view::apply_damage(Some(advancements), Some(stats), s, d);
    crate::gameplay_events::broke_in(ents, env.hooks, env.hook_world, owner, before, broke);
    if broke {
        crate::durability::broken_in_env(ents, env, owner, slot);
    }
}

/// `ItemStack.hurtAndBreak(amount, mob, slot)` of a mob's equipment: the `item_damage`
/// effects (Unbreaking) from the level random, then `onEquippedItemBroken` (the slot's break
/// entity event) when it breaks.
pub(super) fn hurt_mob_equipment(
    ents: &mut Entities,
    env: &mut Env<'_>,
    owner: EntityId,
    slot: EquipmentSlot,
    amount: i32,
) {
    let Some(m) = ents.mob(owner) else {
        return;
    };
    let mut stack = m.equipment.get(slot).clone();
    let item_owner = crate::gameplay_events::ItemOwner::of(ents, env.hooks, env.hook_world, owner);
    let damage =
        crate::durability::change_by(env.data, &stack, amount, false, env.random, item_owner);
    if damage == 0 {
        return;
    }
    let d = item::damage(&stack).saturating_add(damage);
    let broken = crate::durability::apply(&mut stack, d);
    let Some(m) = ents.mob_mut(owner) else {
        return;
    };
    m.equipment.set(slot, stack);
    ents.equipment_updates.push(owner);
    if broken {
        crate::mob::animal::entity_event(ents, env, owner, crate::durability::break_event(slot));
    }
}
