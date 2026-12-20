//! The attribute modifiers of a player's equipment (`LivingEntity.collectEquipmentChanges`)
//! and their `update_attributes`.

use crate::actions::{Game, LocationEffects};

use hybrid_data::entity::ids;
use hybrid_protocol::packets::play::clientbound::UpdateAttributes;

use super::{player_attributes, slots};
use crate::effect::attribute::{self, Attribute};
use crate::state::PlayerData;

/// `collectEquipmentChanges` → `ItemStack.forEachModifier`: the attribute modifiers of a
/// player's equipment (item and enchantment modifiers per slot) with those of the active
/// location-based enchantments (Soul Speed).
pub fn player_equipment_modifiers(
    data: Option<&hybrid_gamedata::GameData>,
    player: &PlayerData,
) -> attribute::Modifiers {
    let mut out = attribute::Modifiers::default();
    let mut list = Vec::new();
    for slot in crate::entity_data::EQUIPMENT_SLOTS {
        item_modifiers(
            data,
            player.inventory.equipment(slot),
            slot,
            &mut out,
            &mut list,
        );
    }
    Game::location_modifiers(data, player, &mut out);
    out.take_dirty();
    out
}

/// `ItemStack.forEachModifier` of the item in `slot` into `out`.
fn item_modifiers(
    data: Option<&hybrid_gamedata::GameData>,
    stack: &crate::item::ItemStack,
    slot: crate::item::EquipmentSlot,
    out: &mut attribute::Modifiers,
    list: &mut Vec<(String, u8, f64)>,
) {
    if stack.is_empty() {
        return;
    }
    for (i, a) in hybrid_data::entity::ATTRIBUTES.iter().enumerate() {
        let Ok(id) = u8::try_from(i) else {
            break;
        };
        list.clear();
        crate::item::attribute_modifier_ids(data, stack, slot, a.name, list);
        for (key, op, amount) in list.iter() {
            let operation = match op {
                0 => crate::effect::Operation::AddValue,
                1 => crate::effect::Operation::AddMultipliedBase,
                _ => crate::effect::Operation::AddMultipliedTotal,
            };
            out.set(Attribute(id), key, *amount, operation);
        }
    }
}

/// `fresh` (the equipment's modifiers) in the order of Vanilla's `AttributeInstance`
/// (`Object2ObjectArrayMap`, insertion order): `collectEquipmentChanges` removes the
/// modifiers of the items of changed `slots` and adds them again at the end, those of the other
/// slots keep their place in `old`.
fn insertion_order(
    data: Option<&hybrid_gamedata::GameData>,
    old: &attribute::Modifiers,
    fresh: &attribute::Modifiers,
    player: &PlayerData,
    slots: &[u8],
) -> attribute::Modifiers {
    let mut readded = attribute::Modifiers::default();
    let mut list = Vec::new();
    for slot in crate::entity_data::EQUIPMENT_SLOTS {
        if slots.contains(&slot.ordinal()) {
            item_modifiers(
                data,
                player.inventory.equipment(slot),
                slot,
                &mut readded,
                &mut list,
            );
        }
    }
    let find = |list: &attribute::Modifiers, m: &attribute::Modifier| {
        list.of(m.attribute).any(|x| x.id == m.id)
    };
    let mut out = attribute::Modifiers::default();
    let kept = old.iter().filter(|m| !find(&readded, m));
    for m in kept.chain(readded.iter()).chain(fresh.iter()) {
        if find(&out, m) {
            continue;
        }
        if let Some(now) = fresh.of(m.attribute).find(|x| x.id == m.id) {
            out.set(now.attribute, &now.id, now.amount, now.operation);
        }
    }
    out.take_dirty();
    out
}

/// The `update_attributes` of a player's attributes whose equipment modifiers changed (all
/// of them when `full`, after a join or respawn), with the effect modifiers; `None` when
/// nothing changed. `slots` (ordinals) changed their item: `handleEquipmentChanges` removes
/// and adds the modifiers of their items again, which marks those attributes dirty even when
/// the modifiers stay the same (a worn item that lost durability).
pub fn player_equipment_update(
    data: Option<&hybrid_gamedata::GameData>,
    network_id: i32,
    player: &mut PlayerData,
    full: bool,
    slots: &[u8],
) -> Option<UpdateAttributes> {
    let new = insertion_order(
        data,
        &player.survival.equipment_modifiers,
        &player_equipment_modifiers(data, player),
        player,
        slots,
    );
    // A broken item's modifiers are already absent from both sets.
    let mut changed = player.survival.equipment_modifiers.take_dirty();
    let old = &player.survival.equipment_modifiers;
    if full {
        // The base values a command or plugin set (`getSyncableAttributes`).
        for (a, _) in player.survival.effects.modifiers.bases() {
            if !changed.contains(&a) {
                changed.push(a);
            }
        }
    }
    slots::touched_attributes(data, player, slots, &mut changed);
    for m in old.iter().chain(new.iter()) {
        if changed.contains(&m.attribute) {
            continue;
        }
        let a: Vec<_> = old.of(m.attribute).collect();
        let b: Vec<_> = new.of(m.attribute).collect();
        if full || a != b {
            changed.push(m.attribute);
        }
    }
    // `AttributeMap.getInstance` keeps every instance an equipment modifier touched: they stay
    // in the saved `attributes` after the item is gone.
    for m in new.iter() {
        let base = player
            .survival
            .effects
            .modifiers
            .base(m.attribute)
            .unwrap_or_else(|| m.attribute.base_of(ids::PLAYER));
        player.survival.attributes.entry(m.attribute, base);
    }
    player.survival.equipment_modifiers = new;
    player.survival.equipment_dirty = false;
    player_attributes(network_id, player, &changed)
}
