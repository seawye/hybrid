//! Durability of a mob's equipment (`hurtAndBreak`).

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// `hurtAndBreak(amount, mob, slot)` of a mob's equipment: the `item_damage` effects
/// (Unbreaking) from the level random, and the slot's break event when it breaks.
pub fn hurt_equipment(t: &mut Tick<'_, '_>, slot: crate::item::EquipmentSlot, amount: i32) {
    let mut s = t.mob_ref().equipment.get(slot).clone();
    let hooks = t
        .level
        .hooks()
        .filter(|h| crate::gameplay_events::wants_item(&***h));
    let owner = hooks.and_then(|h| {
        crate::gameplay_events::ItemOwner::of(
            t.ents,
            &**h,
            crate::hooks::HookWorld::split(t.level, t.ents),
            t.id,
        )
    });
    let change = crate::durability::change_by(
        t.level.game_data(),
        &s,
        amount,
        false,
        &mut *t.env.random,
        owner,
    );
    if change == 0 {
        return;
    }
    let d = crate::item::damage(&s) + change;
    let broke = crate::durability::apply(&mut s, d);
    t.mob().equipment.set(slot, s);
    if broke {
        let id = t.id;
        entity_event(t, id, crate::durability::break_event(slot));
    }
    crate::mob::equipment::broadcast(t);
}
