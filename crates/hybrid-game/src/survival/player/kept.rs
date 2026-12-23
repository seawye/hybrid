//! The drops of a player's death that a plugin kept the inventory of, moved out of the parent
//! module to keep it within the file size limit.

use hybrid_base::Vec3;
use hybrid_world::entity::EntityMut;

use super::{DamageSource, Env, GameMode, PlayerData, Rule};

/// A plugin kept the inventory (Bukkit's `setKeepInventory`) while the game rule does not: as on
/// Paper, the drops of its death event still drop unless the plugin cleared them; nothing drops
/// by itself. The plugins' drops event with the inventory's stacks and where they drop from.
pub(super) fn drops_event(
    entity: &EntityMut<'_>,
    player: &PlayerData,
    env: &Env<'_>,
    source: &DamageSource,
    keep: bool,
) -> Option<(crate::hooks::Event, Vec3)> {
    if !keep
        || env.rules.bool(Rule::KEEP_INVENTORY)
        || player.game_mode == GameMode::Spectator
        || !env.hooks.wants(crate::hooks::EventKind::EntityDrops)
    {
        return None;
    }
    let pos = entity.as_ref().pos();
    let from = Vec3::new(pos.x, pos.y + f64::from(1.62_f32 - 0.3_f32), pos.z);
    let mut copy = player.inventory.clone();
    let event = crate::hooks::Event {
        entity: entity.as_ref().uuid(),
        entity_type: hybrid_data::entity::ids::PLAYER.name().to_owned(),
        key: env.types.get(source.kind).id.clone(),
        item: crate::hooks::items_snbt(&take_drops(env.data, &mut copy)),
        to: crate::hooks::Place::at(pos),
        ..crate::hooks::Event::new(crate::hooks::EventKind::EntityDrops)
    };
    Some((event, from))
}

/// What drops in the order Paper's death event lists it: the inventory's slots, where the offhand
/// comes after the armor.
pub(super) fn listed_drops(
    data: Option<&hybrid_gamedata::GameData>,
    inventory: &crate::inventory::PlayerInventory,
) -> Vec<crate::item::ItemStack> {
    let mut rest = inventory.clone();
    let offhand = std::mem::replace(&mut rest.offhand, crate::item::ItemStack::EMPTY);
    let (body, saddle) = (rest.body.clone(), rest.saddle.clone());
    (rest.body, rest.saddle) = (crate::item::ItemStack::EMPTY, crate::item::ItemStack::EMPTY);
    let mut drops = take_drops(data, &mut rest);
    (rest.offhand, rest.body, rest.saddle) = (offhand, body, saddle);
    drops.extend(take_drops(data, &mut rest));
    drops
}

/// `destroyVanishingCursedItems` + `Inventory.dropAll`: the stacks that drop, taken out of the
/// inventory, in drop order.
pub(super) fn take_drops(
    data: Option<&hybrid_gamedata::GameData>,
    inventory: &mut crate::inventory::PlayerInventory,
) -> Vec<crate::item::ItemStack> {
    let vanishing =
        |stack: &crate::item::ItemStack| data.is_some_and(|d| d.prevents_equipment_drop(stack));
    let inv = inventory;
    // The main inventory, then the equipment in `EquipmentSlot` order.
    let slots = inv
        .items
        .iter_mut()
        .chain(std::iter::once(&mut inv.offhand))
        .chain(inv.armor.iter_mut())
        .chain([&mut inv.body, &mut inv.saddle]);
    slots
        .map(|slot| std::mem::replace(slot, crate::item::ItemStack::EMPTY))
        .filter(|stack| !stack.is_empty() && !vanishing(stack))
        .collect()
}
