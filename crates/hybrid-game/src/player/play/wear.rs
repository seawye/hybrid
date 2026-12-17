//! Durability of the acting player's items (`hurtAndBreak`) with Bukkit's item events.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// `ItemStack.hurtAndBreak(amount, player, hand)`: the item in `hand` loses durability (the
/// unbreaking enchantment may save each point); creative players' items do not.
pub(super) fn hurt_and_break(ctx: &mut PlayContext<'_>, hand: Hand, amount: i32) {
    let stack = match hand {
        Hand::MainHand => ctx.inventory.selected_item().clone(),
        Hand::OffHand => ctx.inventory.offhand.clone(),
    };
    let damage = crate::durability::change(
        Some(ctx.data),
        &stack,
        amount,
        ctx.actor.creative(),
        &mut LevelRandom(&mut *ctx.level),
    );
    let creative = ctx.actor.creative();
    let damage = item_damage_event(ctx, &stack, damage, amount, creative);
    let slot = match hand {
        Hand::MainHand => ctx.inventory.selected_item_mut(),
        Hand::OffHand => Some(&mut ctx.inventory.offhand),
    };
    let Some(tool) = slot else {
        return;
    };
    if damage == 0 {
        return;
    }
    let new_damage = item::damage(tool).saturating_add(damage);
    let before = break_event_stack(ctx.hooks, tool);
    let broke = crate::advancements::view::apply_damage(
        ctx.advancements.as_deref_mut(),
        ctx.stats.as_mut().map(|s| &mut **s.get_mut()),
        tool,
        new_damage,
    );
    if broke {
        item_break_event(ctx, before);
        equipment_broken(ctx, hand);
    }
}

/// Bukkit's `PlayerItemDamageEvent` of the acting player for `stack` losing `damage`
/// (`original` before Unbreaking): the damage to apply.
pub(super) fn item_damage_event(
    ctx: &PlayContext<'_>,
    stack: &ItemStack,
    damage: i32,
    original: i32,
    infinite: bool,
) -> i32 {
    if infinite
        || original <= 0
        || stack.is_empty()
        || !item::is_damageable(stack)
        || !ctx.hooks.wants(crate::hooks::EventKind::ItemDamage)
    {
        return damage;
    }
    let owner =
        crate::gameplay_events::ItemOwner::player(ctx.hooks, ctx.hook_world(), ctx.actor.uuid);
    crate::gameplay_events::item_damage(Some(owner), stack, damage, original)
}

/// The stack before it may break while a plugin listens to `PlayerItemBreakEvent`.
pub(super) fn break_event_stack(
    hooks: &dyn crate::hooks::GameHooks,
    stack: &ItemStack,
) -> Option<ItemStack> {
    hooks
        .wants(crate::hooks::EventKind::ItemBreak)
        .then(|| stack.clone())
}

/// `PlayerItemBreakEvent` of the acting player with the stack [`break_event_stack`] kept.
pub(super) fn item_break_event(ctx: &PlayContext<'_>, before: Option<ItemStack>) {
    if let Some(before) = before {
        let owner =
            crate::gameplay_events::ItemOwner::player(ctx.hooks, ctx.hook_world(), ctx.actor.uuid);
        crate::gameplay_events::item_break(owner, &before);
    }
}

/// `LivingEntity.onEquippedItemBroken`: entity event 47 (main hand) or 48 (off hand), the
/// break sound and particles for the player and everyone tracking it.
pub(super) fn equipment_broken(ctx: &mut PlayContext<'_>, hand: Hand) {
    let slot = match hand {
        Hand::MainHand => crate::item::EquipmentSlot::MainHand,
        Hand::OffHand => crate::item::EquipmentSlot::OffHand,
    };
    let (network_id, pos) = (ctx.actor.network_id, ctx.actor.pos);
    if let Some(level) = ctx.level.level_mut() {
        let packet = crate::durability::break_packet(network_id, slot);
        level.output().push_nearby((pos, 128.0, packet));
    }
}
