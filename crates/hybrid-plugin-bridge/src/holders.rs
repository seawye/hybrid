//! `hybrid.inventories` 1.6 for plugins: the slots of any holder (an entity, a block
//! container, a plugin container, a player's open menu) in one call, and merchant offers as
//! records.
//!
//! Block containers are written as a hopper writes them ([`ContainerRef::set_slots`]): one
//! `setItem` per slot, then one `setChanged`. Every write replaces stacks with the plugin's
//! copies; no item moves between holders, so no state between two steps can copy or lose one.

use hybrid_abi::inventories::{Holder, MerchantOffer, holder};
use hybrid_abi::{ItemStack as Handle, Uuid, item_stack};
use hybrid_game::block::{ContainerRef, container_items as block_items};
use hybrid_game::item::ItemStack;
use hybrid_game::level::Level;
use hybrid_game::menu;
use hybrid_gamedata::trading::{ItemCost, MerchantOffer as Offer, MerchantOffers};
use hybrid_plugin_host::api::{Error, Result};
use hybrid_world::entity::EntityId;

use super::items::Stacks;
use super::{PluginWorld, inventories};
use hybrid_command_exec::items::{self as slot_items, EntitySlot};

/// A player's inventory as Vanilla's `Inventory` numbers it: 36 items, 4 armour, the offhand.
const PLAYER_SLOTS: usize = 41;
/// The most offers of a merchant a plugin sets.
const MAX_OFFERS: usize = 1024;

/// A holder record of a plugin, checked.
pub(super) fn checked(h: &Holder) -> Result<&Holder> {
    if (h.size as usize) < size_of::<Holder>() {
        return Err(Error::invalid("the holder record is too small"));
    }
    Ok(h)
}

fn at(h: &Holder) -> hybrid_base::BlockPos {
    hybrid_base::BlockPos::new(h.pos.x, h.pos.y, h.pos.z)
}

/// The block container of a `BLOCK` or `BLOCK_ENTITY` holder.
fn block(level: &Level, h: &Holder) -> Result<ContainerRef> {
    let pos = at(h);
    let found = if h.kind == holder::BLOCK {
        ContainerRef::at(level, pos)
    } else {
        block_items(level, pos).map(|_| ContainerRef::Block(pos))
    };
    found.ok_or_else(|| Error::not_found("no loaded container block there"))
}

/// What an `ENTITY` holder names: a player, or an entity with container slots.
enum EntityHolder {
    Player(EntityId),
    Container(EntityId),
}

fn entity(level: &Level, uuid: Uuid) -> Result<EntityHolder> {
    let id = inventories::entity(&level.entities, uuid.to_u128())?;
    if level.entities.player(id).is_some() {
        Ok(EntityHolder::Player(id))
    } else if level.entities.container_items(id).is_some() {
        Ok(EntityHolder::Container(id))
    } else {
        Err(Error::invalid("the entity has no inventory"))
    }
}

fn player(level: &Level, uuid: Uuid) -> Result<EntityId> {
    level
        .entities
        .player_by_uuid(uuid.to_u128())
        .ok_or_else(|| Error::not_found("no such player in this world"))
}

/// The number of slots of a holder.
pub(super) fn size(level: &Level, stacks: &Stacks, h: &Holder) -> Result<usize> {
    Ok(match h.kind {
        holder::ENTITY => match entity(level, h.entity)? {
            EntityHolder::Player(_) => PLAYER_SLOTS,
            EntityHolder::Container(id) => ContainerRef::Entity(id).size(level),
        },
        holder::BLOCK | holder::BLOCK_ENTITY => block(level, h)?.size(level),
        holder::CONTAINER => stacks.containers.get(h.container)?.size(),
        holder::MENU => menu::open_menu_size(level, player(level, h.entity)?)
            .ok_or_else(|| Error::not_found("no such player in this world"))?,
        _ => return Err(Error::invalid("unknown holder kind")),
    })
}

/// The slots `first..first + len` of a holder; [`Error::invalid`] beyond it.
fn range(
    level: &Level,
    stacks: &Stacks,
    h: &Holder,
    first: u32,
    len: usize,
) -> Result<std::ops::Range<usize>> {
    let first = first as usize;
    let end = first
        .checked_add(len)
        .filter(|&end| end <= size(level, stacks, h).unwrap_or(0))
        .ok_or_else(|| Error::invalid("the slots go beyond the holder"))?;
    Ok(first..end)
}

/// Copies of the stacks of the slots `first..first + count` of a holder.
pub(super) fn read(
    level: &Level,
    stacks: &Stacks,
    h: &Holder,
    first: u32,
    count: usize,
) -> Result<Vec<ItemStack>> {
    // The holder's existence first: a missing one is `NOT_FOUND`, not a range error.
    size(level, stacks, h)?;
    let slots = range(level, stacks, h, first, count)?;
    Ok(match h.kind {
        holder::ENTITY => match entity(level, h.entity)? {
            EntityHolder::Player(id) => slots
                .map(|i| slot_items::slot_get(&level.entities, id, EntitySlot::Inventory(i)))
                .collect(),
            EntityHolder::Container(id) => slots
                .map(|i| ContainerRef::Entity(id).get(level, i))
                .collect(),
        },
        holder::BLOCK | holder::BLOCK_ENTITY => {
            let c = block(level, h)?;
            slots.map(|i| c.get(level, i)).collect()
        }
        holder::CONTAINER => {
            let shared = stacks.containers.get(h.container)?;
            slots.map(|i| shared.get(i).unwrap_or_default()).collect()
        }
        _ => {
            let id = player(level, h.entity)?;
            slots
                .map(|i| menu::open_menu_item(level, id, i).unwrap_or_default())
                .collect()
        }
    })
}

/// Hands copies of stacks to the plugin as new handles; none stays held when one fails.
pub(super) fn deliver(stacks: &Stacks, items: Vec<ItemStack>, out: &mut [Handle]) -> Result<()> {
    let mut items = items.into_iter();
    for i in 0..out.len() {
        let stack = items.next().unwrap_or_default();
        match stacks.insert(stack) {
            Ok(handle) => {
                if let Some(slot) = out.get_mut(i) {
                    *slot = handle;
                }
            }
            Err(e) => {
                for held in out.iter_mut().take(i) {
                    let _ = stacks.release(*held);
                    *held = item_stack::EMPTY;
                }
                return Err(e);
            }
        }
    }
    Ok(())
}

/// Writes copies of the stacks into the slots from `first` on.
pub(super) fn write(
    w: &mut PluginWorld<'_>,
    h: &Holder,
    first: u32,
    handles: &[Handle],
) -> Result<()> {
    let stacks = &w.1.plugin().item_stacks;
    let new = handles
        .iter()
        .map(|&s| stacks.get(s))
        .collect::<Result<Vec<_>>>()?;
    size(w.0.level(), stacks, h)?;
    let slots = range(w.0.level(), stacks, h, first, new.len())?;
    match h.kind {
        holder::ENTITY => match entity(w.0.level(), h.entity)? {
            EntityHolder::Player(id) => {
                let level = w.0.level_mut();
                for (i, stack) in slots.zip(new) {
                    slot_items::slot_put(level, id, EntitySlot::Inventory(i), stack, false);
                }
                hybrid_game::player::send_inventory(&mut level.entities, id);
            }
            EntityHolder::Container(id) => {
                ContainerRef::Entity(id).set_slots(w.0.level_mut(), slots.start, new);
            }
        },
        holder::BLOCK | holder::BLOCK_ENTITY => {
            write_block(w, h, first, new)?;
        }
        holder::CONTAINER => {
            let shared = stacks.containers.get(h.container)?;
            for (i, stack) in slots.zip(new) {
                shared.set(i, stack);
            }
        }
        _ => {
            for (i, stack) in slots.zip(new) {
                let slot = u32::try_from(i).map_err(|_| Error::invalid("slot out of range"))?;
                inventories::set_menu_stack(w, h.entity.to_u128(), slot, stack)?;
            }
        }
    }
    Ok(())
}

/// Writes `new` into the slots of a block container holder (`BLOCK`, `BLOCK_ENTITY`) from
/// `first` on: for tasks and for events whose hook site lends its level writable.
pub(super) fn write_block(
    w: &mut impl super::LevelWrite,
    h: &Holder,
    first: u32,
    new: Vec<ItemStack>,
) -> Result<()> {
    let level = w.level()?;
    size(level, w.stacks(), h)?;
    let slots = range(level, w.stacks(), h, first, new.len())?;
    let c = block(level, h)?;
    c.set_slots(w.level_mut()?, slots.start, new);
    Ok(())
}

/// The offers of a merchant holder (`ENTITY`, `MENU`).
pub(super) fn offers(level: &Level, h: &Holder) -> Result<MerchantOffers> {
    match h.kind {
        holder::ENTITY => {
            let id = inventories::entity(&level.entities, h.entity.to_u128())?;
            let offers = hybrid_game::mob::offers_of(level, id)
                .ok_or_else(|| Error::not_found("the entity is no merchant"))?;
            Ok(offers.cloned().unwrap_or_default())
        }
        holder::MENU => hybrid_game::menu::open_offers(level, player(level, h.entity)?)
            .cloned()
            .ok_or_else(|| Error::not_found("the player has no open merchant menu")),
        _ => Err(Error::invalid("only entities and menus trade")),
    }
}

/// Hands offers to the plugin, their stacks as new handles.
pub(super) fn deliver_offers(
    stacks: &Stacks,
    offers: &MerchantOffers,
    out: &mut dyn FnMut(&MerchantOffer),
) -> Result<()> {
    for o in &offers.0 {
        let b = o
            .cost_b
            .as_ref()
            .map(ItemCost::item_stack)
            .unwrap_or_default();
        let mut handles = [item_stack::EMPTY; 3];
        deliver(
            stacks,
            vec![o.base_cost_a.item_stack(), b, o.result.clone()],
            &mut handles,
        )?;
        let [buy, buy_b, sell] = handles;
        out(&MerchantOffer {
            size: hybrid_abi::size_of::<MerchantOffer>(),
            uses: o.uses,
            buy,
            buy_b,
            sell,
            max_uses: o.max_uses,
            xp: o.xp,
            price_multiplier: o.price_multiplier,
            demand: o.demand,
            special_price: o.special_price_diff,
            reward_exp: o.reward_exp.into(),
        });
    }
    Ok(())
}

/// `ItemCost` of a price stack: its item, count and the components it sets.
fn cost(stack: ItemStack) -> Result<ItemCost> {
    if stack.is_empty() {
        return Err(Error::invalid("a price is no empty stack"));
    }
    Ok(ItemCost {
        item: stack.item,
        count: stack.count,
        components: stack.patch.map(|p| p.added).unwrap_or_default(),
    })
}

/// Offers from a plugin's records.
fn offers_of(stacks: &Stacks, records: &[MerchantOffer]) -> Result<MerchantOffers> {
    if records.len() > MAX_OFFERS {
        return Err(Error::invalid("too many offers"));
    }
    let mut out = MerchantOffers::default();
    for r in records {
        if (r.size as usize) < size_of::<MerchantOffer>() {
            return Err(Error::invalid("an offer record is too small"));
        }
        let result = stacks.get(r.sell)?;
        if result.is_empty() {
            return Err(Error::invalid("an offer sells nothing"));
        }
        let b = stacks.get(r.buy_b)?;
        out.0.push(Offer {
            base_cost_a: cost(stacks.get(r.buy)?)?,
            cost_b: if b.is_empty() { None } else { Some(cost(b)?) },
            result,
            uses: r.uses,
            max_uses: r.max_uses,
            reward_exp: r.reward_exp != 0,
            special_price_diff: r.special_price,
            demand: r.demand,
            price_multiplier: r.price_multiplier,
            xp: r.xp,
        });
    }
    Ok(out)
}

/// Replaces the offers of a merchant holder (`ENTITY`, a plugin merchant's `MENU`).
pub(super) fn set_offers(
    w: &mut PluginWorld<'_>,
    h: &Holder,
    records: &[MerchantOffer],
) -> Result<()> {
    let offers = offers_of(&w.1.plugin().item_stacks, records)?;
    let level = w.0.level_mut();
    match h.kind {
        holder::ENTITY => {
            let id = inventories::entity(&level.entities, h.entity.to_u128())?;
            if hybrid_game::mob::set_offers_in_level(level, id, offers) {
                Ok(())
            } else {
                Err(Error::not_found("the entity is no merchant"))
            }
        }
        holder::MENU => {
            let id = player(level, h.entity)?;
            menu::set_own_offers(level, id, offers)
                .ok_or_else(|| Error::not_found("the player has no open plugin merchant"))
        }
        _ => Err(Error::invalid("only entities and menus trade")),
    }
}
