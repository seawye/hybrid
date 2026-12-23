//! `LivingEntity.drop` of a player: every stack it drops alive (thrown, or what no longer fits
//! its inventory) asks Bukkit's `PlayerDropItemEvent` first. The item entity is made and the
//! handlers see it before it joins the world. Cancelled, it never joins and the stack goes back
//! into the inventory as on Paper ([`take_back_drop`]). What a dead player leaves behind is no drop
//! of this kind.

use hybrid_base::Vec3;
use hybrid_data::names;
use hybrid_world::entity::EntityId;

use crate::hooks::{Event, EventKind, LentLevel};
use crate::inventory::{Drop, PlayerInventory};
use crate::item::{self, ItemStack};
use crate::item_entity::ItemData;
use crate::state::{Entities, Level};

/// The event of `player` dropping `stack` as the item entity `item`.
pub fn drop_event(player: u128, item: u128, stack: &ItemStack) -> Event {
    Event {
        entity: player,
        player,
        other: item,
        other_type: names::entity_type::ITEM.to_owned(),
        item: crate::hooks::item_snbt(stack),
        ..Event::new(EventKind::PlayerDropItem)
    }
}

/// What became of an item entity whose event ran.
#[derive(Debug)]
pub enum Dropped {
    /// It may join the world, with this stack.
    Falls(ItemStack),
    /// A handler cancelled the drop: the entity is gone, this stack goes back to the player.
    Back(ItemStack),
    /// A handler removed the entity: nothing falls and nothing comes back.
    Gone,
}

/// Reads the item entity `id` (`uuid`) after its event. The handlers may have changed its
/// stack: that one falls or goes back, never the one it was made with.
pub fn after_drop_event(
    entities: &mut Entities,
    id: EntityId,
    uuid: u128,
    cancelled: bool,
) -> Dropped {
    if (entities.store.get(id)).is_none_or(|e| e.uuid() != uuid) {
        return Dropped::Gone;
    }
    let Some(stack) = entities.item(id).map(|data| (*data.stack).clone()) else {
        return Dropped::Gone;
    };
    if cancelled {
        entities.despawn_unspawned(id);
        return Dropped::Back(stack);
    }
    Dropped::Falls(stack)
}

/// The stack of a cancelled drop goes back as on Paper: one thrown from the hand into the empty
/// hand or onto the one stack left there, else to wherever the inventory has room. What finds
/// no room is lost (Bukkit's `addItem`), it must not fall against the plugin's word.
pub fn take_back_drop(inventory: &mut PlayerInventory, mut stack: ItemStack, thrown: bool) {
    let selected = inventory.selected;
    let held = inventory.selected_item();
    if thrown && held.is_empty() {
        inventory.set(selected, stack);
        return;
    }
    if thrown
        && stack.count == 1
        && held.count < item::max_stack_size(held)
        && held.same_item_same_components(&stack)
    {
        let grown = held.with_count(held.count.saturating_add(1));
        inventory.set(selected, grown);
        return;
    }
    inventory.add(None, &mut stack, false);
}

/// `player.drop(stack, thrown)` of a player that is in `level`: from the eyes, where it looks.
/// The item entity, `None` when nothing fell.
pub fn drop_in_level(level: &mut Level, player: EntityId, drop: Drop) -> Option<EntityId> {
    if drop.stack.is_empty() {
        return None;
    }
    let (pos, rot, owner) =
        (level.entities.store.get(player)).map(|e| (e.pos(), e.rot(), e.uuid()))?;
    let eye = super::player_eye_height(&level.entities, player);
    // `Entity.random` of the player.
    let random = &mut level.entities.player_mut(player)?.survival.random;
    let (from, velocity) = super::throw_motion(pos, eye, rot.y_rot, rot.x_rot, random);
    let thrower = drop.thrown.then_some(owner);
    let Some(hooks) = level.hooks_for(EventKind::PlayerDropItem) else {
        return crate::block::spawn_item(level, from, drop.stack, velocity, 40, thrower);
    };
    let (id, uuid) = make_item(level, from, velocity, drop.stack.clone(), thrower);
    let mut ev = drop_event(owner, uuid, &drop.stack);
    hooks.event_level(&mut LentLevel::with_entities(level), &mut ev);
    match after_drop_event(&mut level.entities, id, uuid, ev.cancelled) {
        Dropped::Falls(_) => {
            level.spawned(id, crate::hooks::codes::spawn_reason::DEFAULT, 0);
            Some(id)
        }
        Dropped::Back(stack) => {
            if let Some(p) = level.entities.player_mut(player) {
                take_back_drop(&mut p.inventory, stack, drop.thrown);
            }
            None
        }
        Dropped::Gone => None,
    }
}

/// The item entity of a player's drop, not yet announced to the world.
pub(super) fn make_item(
    level: &mut Level,
    from: Vec3,
    velocity: Vec3,
    stack: ItemStack,
    thrower: Option<u128>,
) -> (EntityId, u128) {
    let (uuid, y_rot, _, item_random) = crate::seeds::new_item_entity(&level.seeds);
    let network_id = level.network_ids().next();
    let data = ItemData::new(stack, 40, thrower, item_random);
    let id = (level.entities).spawn_item(network_id, uuid, from, velocity, y_rot, data);
    (id, uuid)
}
