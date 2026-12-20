//! The atomic slot operations of `hybrid.inventories` 1.5: `move_slot`, `swap_slots` and
//! `take_into`. Each reads both slots, computes both results and writes them within one call
//! on the owner of the entity, so no event, tick or other plugin sees a state between the two
//! writes. When the second write is refused, the first slot gets its old stack back: the call
//! changes both slots or neither, and the items in them are never copied or lost.

use hybrid_data::names;
use hybrid_game::item::ItemStack;
use hybrid_game::level::Level;
use hybrid_plugin_host::api::{Error, Result};
use hybrid_world::entity::EntityId;

use super::PluginWorld;
use super::inventories::{entity, entity_slot};
use super::items::Stacks;
use hybrid_command_exec::items::{self, EntitySlot};

/// How many items of `from` go onto `to`, at most `count`: into an empty slot up to the
/// maximum stack size, onto a stack of the same item and components as many as fit, none onto
/// another item.
fn movable(from: &ItemStack, to: &ItemStack, count: u32) -> i32 {
    if from.is_empty() {
        return 0;
    }
    let wanted = i32::try_from(count).unwrap_or(i32::MAX).min(from.count);
    if to.is_empty() {
        return wanted.min(hybrid_game::item::max_stack_size(from));
    }
    if !to.same_item_same_components(from) {
        return 0;
    }
    wanted.min((hybrid_game::item::max_stack_size(to) - to.count).max(0))
}

/// The stacks of both slots after `n` items of `from` went onto `to`.
fn moved(from: &ItemStack, to: &ItemStack, n: i32) -> (ItemStack, ItemStack) {
    let target = if to.is_empty() {
        from.with_count(n)
    } else {
        to.with_count(to.count + n)
    };
    (from.with_count(from.count - n), target)
}

fn refused() -> Error {
    Error::invalid("the slot does not take the stack")
}

/// Puts `new_a` into `a`, then `new_b` into `b`; when `b` refuses, `a` gets `old_a` back (it
/// held it a moment ago, so it takes it again).
fn put_both(
    level: &mut Level,
    id: EntityId,
    (a, new_a, old_a): (EntitySlot, ItemStack, ItemStack),
    (b, new_b): (EntitySlot, ItemStack),
) -> Result<()> {
    if !items::slot_put(level, id, a, new_a, false) {
        return Err(refused());
    }
    if !items::slot_put(level, id, b, new_b, false) {
        let restored = items::slot_put(level, id, a, old_a, false);
        debug_assert!(restored, "a slot takes back the stack it held");
        return Err(refused());
    }
    Ok(())
}

/// The entity and two different slots of it.
fn two_slots(
    w: &PluginWorld<'_>,
    holder: u128,
    a: &str,
    b: &str,
) -> Result<(EntityId, EntitySlot, EntitySlot)> {
    let entities = w.0.entities();
    let id = entity(entities, holder)?;
    let (a, b) = (entity_slot(entities, id, a)?, entity_slot(entities, id, b)?);
    if a == b {
        return Err(Error::invalid("the two slots are the same"));
    }
    Ok((id, a, b))
}

/// The source stays intact while the spawn event runs. After it returns, both
/// the slot and the new entity must still hold the stacks we checked.
pub(super) struct SlotDrop {
    source: ItemStack,
    item: ItemStack,
}

impl SlotDrop {
    pub(super) fn prepare(
        source: ItemStack,
        expected: &ItemStack,
        count: u32,
        nbt: &hybrid_nbt::Compound,
    ) -> Result<Self> {
        let n = i32::try_from(count).map_err(|_| refused())?;
        if n <= 0
            || n > source.count
            || source.count != expected.count
            || !source.same_item_same_components(expected)
        {
            return Err(refused());
        }
        let Some(hybrid_nbt::Tag::Compound(stack)) = nbt.get("Item") else {
            return Err(refused());
        };
        let item = hybrid_game::inventory::stack_from_nbt(stack);
        if item.count != n || !source.same_item_same_components(&item) {
            return Err(refused());
        }
        Ok(Self { source, item })
    }

    pub(super) fn commit(
        self,
        level: &mut Level,
        uuid: u128,
        replace: impl FnOnce(&mut Level, &ItemStack, ItemStack) -> bool,
    ) -> Result<u128> {
        let drop = entity(&level.entities, uuid)?;
        let rest = self.source.with_count(self.source.count - self.item.count);
        if level
            .entities
            .item(drop)
            .is_none_or(|d| *d.stack != self.item)
            || !replace(level, &self.source, rest)
        {
            level.entities.despawn_unspawned(drop);
            return Err(refused());
        }
        Ok(uuid)
    }
}

pub(super) fn drop_slot(
    w: &mut PluginWorld<'_>,
    player: u128,
    slot: u32,
    expected: &ItemStack,
    count: u32,
    pos: [f64; 3],
    nbt: &hybrid_nbt::Compound,
) -> Result<u128> {
    let entities = w.0.entities();
    let id = entity(entities, player)?;
    if slot > 42 || entities.player(id).is_none() {
        return Err(refused());
    }
    let slot = EntitySlot::Inventory(slot as usize);
    let source = items::slot_get(entities, id, slot);
    let drop = SlotDrop::prepare(source, expected, count, nbt)?;
    let uuid = super::entity_ops::spawn_entity(w, names::entity_type::ITEM, pos, nbt, true)
        .map_err(Error::code)?;
    let level = w.0.level_mut();
    drop.commit(level, uuid, |level, source, rest| {
        items::slot_get(&level.entities, id, slot) == *source
            && items::slot_put(level, id, slot, rest, false)
    })?;
    hybrid_game::player::send_inventory(&mut level.entities, id);
    Ok(uuid)
}

/// `move_slot`: moves up to `count` items between two slots of an entity.
pub(super) fn move_slot(
    w: &mut PluginWorld<'_>,
    holder: u128,
    from: &str,
    to: &str,
    count: u32,
) -> Result<u32> {
    let (id, a, b) = two_slots(w, holder, from, to)?;
    let level = w.0.level_mut();
    let source = items::slot_get(&level.entities, id, a);
    let target = items::slot_get(&level.entities, id, b);
    let n = movable(&source, &target, count);
    if n == 0 {
        return Ok(0);
    }
    let (rest, target) = moved(&source, &target, n);
    put_both(level, id, (a, rest, source), (b, target))?;
    hybrid_game::player::send_inventory(&mut level.entities, id);
    Ok(n.unsigned_abs())
}

/// `swap_slots`: swaps the stacks of two slots of an entity.
pub(super) fn swap_slots(w: &mut PluginWorld<'_>, holder: u128, a: &str, b: &str) -> Result<()> {
    let (id, a, b) = two_slots(w, holder, a, b)?;
    let level = w.0.level_mut();
    let first = items::slot_get(&level.entities, id, a);
    let second = items::slot_get(&level.entities, id, b);
    put_both(level, id, (a, second, first.clone()), (b, first))?;
    hybrid_game::player::send_inventory(&mut level.entities, id);
    Ok(())
}

/// `take_into`: moves up to `count` items from a slot of an entity into a slot of a plugin
/// container, with the container locked from reading its slot to writing it.
pub(super) fn take_into(
    w: &mut PluginWorld<'_>,
    stacks: &Stacks,
    holder: u128,
    slot: &str,
    (container, container_slot): (u64, u32),
    count: u32,
) -> Result<u32> {
    let shared = stacks.containers.get(container)?;
    let entities = w.0.entities();
    let id = entity(entities, holder)?;
    let a = entity_slot(entities, id, slot)?;
    let mut guard = shared.lock();
    let owner = entities.player_row(id).map(|_| holder);
    let cell = guard
        .items
        .get(container_slot as usize)
        .ok_or_else(|| Error::invalid("the container has no such slot"))?;
    let source = items::slot_get(entities, id, a);
    let n = movable(&source, cell, count);
    if n == 0 {
        return Ok(0);
    }
    let (rest, target) = moved(&source, cell, n);
    w.link_inventory();
    let level = w.0.level_mut();
    // The equip sound and game event reach plugins: emitted once the container is unlocked.
    let Some(equipped) = items::slot_write(level, id, a, rest, false) else {
        return Err(refused());
    };
    guard.deposit(container_slot as usize, target, owner);
    drop(guard);
    equipped.emit(level, id);
    hybrid_game::player::send_inventory(&mut level.entities, id);
    Ok(n.unsigned_abs())
}
