//! `hybrid.inventories` 1.6 for plugins: the slots of any holder (an entity, a block
//! container, a plugin container, a player's open menu) in one call, and merchant offers as
//! records.
//!
//! Block containers are written as a hopper writes them ([`ContainerRef::set_slots`]): one
//! `setItem` per slot, then one `setChanged`. Every write replaces stacks with the plugin's
//! copies; no item moves between holders, so no state between two steps can copy or lose one.

use hybrid_abi::inventories::{Holder, MerchantOffer, SlotContent, holder};
use hybrid_abi::{ItemStack as Handle, Uuid, item_stack};
use hybrid_game::block::{ContainerRef, container_items as block_items};
use hybrid_game::item::ItemStack;
use hybrid_game::level::Level;
use hybrid_game::menu;
use hybrid_gamedata::trading::{ItemCost, MerchantOffer as Offer, MerchantOffers};
use hybrid_plugin_host::api::{Error, Result};
use hybrid_world::entity::EntityId;

use super::items::Stacks;
use super::{PluginWorld, ReadWorld, inventories};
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

/// The slots `first..first + len` of a holder with `size` slots; [`Error::invalid`] beyond it.
fn range(size: usize, first: u32, len: usize) -> Result<std::ops::Range<usize>> {
    let first = first as usize;
    let end = first
        .checked_add(len)
        .filter(|&end| end <= size)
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
    let slots = range(size(level, stacks, h)?, first, count)?;
    Ok(match h.kind {
        holder::ENTITY => match entity(level, h.entity)? {
            EntityHolder::Player(id) => slots
                .map(|i| slot_items::slot_get(&level.entities, id, EntitySlot::Inventory(i)))
                .collect(),
            EntityHolder::Container(id) => slots
                .map(|i| ContainerRef::Entity(id).get(level, i))
                .collect(),
        },
        // One block entity, its slots read at once.
        holder::BLOCK_ENTITY => block_items(level, at(h))
            .and_then(|items| items.get(slots))
            .map(<[ItemStack]>::to_vec)
            .ok_or_else(|| Error::not_found("no loaded container block there"))?,
        holder::BLOCK => {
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

/// Hands stacks to the plugin as slot records: a stack without component changes by item and
/// count, any other as a new handle; none stays held when one fails.
pub(super) fn deliver_contents(
    stacks: &Stacks,
    items: Vec<ItemStack>,
    out: &mut [SlotContent],
) -> Result<()> {
    let mut items = items.into_iter();
    for i in 0..out.len() {
        let stack = items.next().unwrap_or_default();
        let mut content = SlotContent {
            item: 0,
            count: 0,
            stack: item_stack::EMPTY,
        };
        if !stack.is_empty() {
            content.item = u32::from(stack.item);
            content.count = stack.count;
            if stack.patch().is_some() {
                match stacks.insert(stack) {
                    Ok(handle) => content.stack = handle,
                    Err(e) => {
                        for held in out.iter_mut().take(i) {
                            let _ = stacks.release(held.stack);
                            held.stack = item_stack::EMPTY;
                        }
                        return Err(e);
                    }
                }
            }
        }
        if let Some(slot) = out.get_mut(i) {
            *slot = content;
        }
    }
    Ok(())
}

/// The stacks slot records name: copies of their handles' stacks, else their item and count.
pub(super) fn content_stacks(stacks: &Stacks, contents: &[SlotContent]) -> Result<Vec<ItemStack>> {
    contents
        .iter()
        .map(|c| {
            if c.stack != item_stack::EMPTY {
                return stacks.get(c.stack);
            }
            if c.item == 0 || c.count <= 0 {
                return Ok(ItemStack::EMPTY);
            }
            let item = u16::try_from(c.item)
                .ok()
                .filter(|&id| hybrid_data::registry::ITEM.name(id).is_some())
                .ok_or_else(|| Error::invalid("unknown item"))?;
            Ok(ItemStack::new(item, c.count.min(MAX_NBT_COUNT)))
        })
        .collect()
}

/// The most items of a stack read from NBT (`item_nbt::stack_from_nbt`).
const MAX_NBT_COUNT: i32 = 99;

/// The stacks of handles, copied.
pub(super) fn handle_stacks(stacks: &Stacks, handles: &[Handle]) -> Result<Vec<ItemStack>> {
    handles.iter().map(|&s| stacks.get(s)).collect()
}

/// Writes the stacks into the slots from `first` on.
pub(super) fn write(
    w: &mut PluginWorld<'_>,
    h: &Holder,
    first: u32,
    new: Vec<ItemStack>,
) -> Result<()> {
    if matches!(h.kind, holder::BLOCK | holder::BLOCK_ENTITY) {
        return write_block(w, h, first, new);
    }
    let stacks = &w.1.plugin().item_stacks;
    let slots = range(size(w.0.level(), stacks, h)?, first, new.len())?;
    if !slots.is_empty() && h.kind == holder::ENTITY {
        w.link_inventory();
    }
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
    let c = block(level, h)?;
    let slots = range(c.size(level), first, new.len())?;
    if !slots.is_empty() {
        w.stacks().link_inventory(w.world_id());
    }
    c.set_slots(w.level_mut()?, slots.start, new);
    Ok(())
}

/// The offers of a merchant holder (`ENTITY`, `MENU`). A merchant entity is read from the
/// world's entities, which an event lends apart from its level (a dying villager).
pub(super) fn offers(w: &impl ReadWorld, h: &Holder) -> Result<MerchantOffers> {
    match h.kind {
        holder::ENTITY => {
            let entities = w.entities()?;
            let id = inventories::entity(entities, h.entity.to_u128())?;
            let offers = hybrid_game::mob::offers_of(entities, id)
                .ok_or_else(|| Error::not_found("the entity is no merchant"))?;
            Ok(offers.cloned().unwrap_or_default())
        }
        holder::MENU => {
            let level = w.level()?;
            hybrid_game::menu::open_offers(level, player(level, h.entity)?)
                .cloned()
                .ok_or_else(|| Error::not_found("the player has no open merchant menu"))
        }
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

/// The container block of a holder whose slot size a plugin sets: `UNSUPPORTED` for other
/// holders and blocks without the setting.
fn sized(level: &Level, h: &Holder) -> Result<ContainerRef> {
    match h.kind {
        holder::BLOCK | holder::BLOCK_ENTITY => block(level, h),
        _ => Err(Error::unsupported()),
    }
}

/// Bukkit's `Inventory.getMaxStackSize` of a container block (`holder_max_stack`).
pub(super) fn max_stack(level: &Level, h: &Holder) -> Result<u32> {
    sized(level, h)?
        .plugin_max_stack(level)
        .ok_or_else(Error::unsupported)
}

/// Bukkit's `Inventory.setMaxStackSize` of a container block (`set_holder_max_stack`): kept
/// in memory with its block entity; no stack changes.
pub(super) fn set_max_stack(w: &mut impl super::LevelWrite, h: &Holder, max: u32) -> Result<()> {
    let c = sized(w.level()?, h)?;
    if c.set_plugin_max_stack(w.level_mut()?, max) {
        Ok(())
    } else {
        Err(Error::unsupported())
    }
}

#[test]
fn slot_contents_carry_plain_stacks_without_handles() {
    let stacks = Stacks::default();
    let stone = hybrid_data::registry::ITEM
        .id(hybrid_data::names::item::STONE)
        .expect("stone");
    let mut named = ItemStack::new(stone, 2);
    named.patch_mut().set(0, vec![1].into_boxed_slice());
    let read = vec![ItemStack::new(stone, 5), ItemStack::EMPTY, named.clone()];
    let mut out = [SlotContent {
        item: 7,
        count: 7,
        stack: item_stack::EMPTY,
    }; 4];
    deliver_contents(&stacks, read, &mut out).expect("delivered");
    assert_eq!((out[0].item, out[0].count), (u32::from(stone), 5));
    assert_eq!(out[0].stack, item_stack::EMPTY);
    assert_eq!(
        (out[1].item, out[1].count, out[1].stack),
        (0, 0, item_stack::EMPTY)
    );
    assert_eq!(
        (out[3].item, out[3].count, out[3].stack),
        (0, 0, item_stack::EMPTY)
    );
    assert_ne!(out[2].stack, item_stack::EMPTY);
    // Written back: the same stacks; a count beyond 99 as NBT reads it.
    out[1] = SlotContent {
        item: u32::from(stone),
        count: 500,
        stack: item_stack::EMPTY,
    };
    let back = content_stacks(&stacks, &out).expect("written");
    assert_eq!(back[0], ItemStack::new(stone, 5));
    assert_eq!(back[1], ItemStack::new(stone, 99));
    assert_eq!(back[2], named);
    assert!(back[3].is_empty());
    let unknown = SlotContent {
        item: u32::from(u16::MAX),
        count: 1,
        stack: item_stack::EMPTY,
    };
    assert!(content_stacks(&stacks, &[unknown]).is_err());
}
