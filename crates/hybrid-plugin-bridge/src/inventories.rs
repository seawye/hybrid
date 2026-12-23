//! `hybrid.inventories` for plugins: slots of entities (as `/item` names them),
//! `/give`, plugin menus and the containers they share.

use hybrid_data::names;
use hybrid_plugin_host::lockcheck::CheckedMutex;
use std::collections::HashMap;
use std::hash::BuildHasher;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError};

use hybrid_abi::inventories::{
    AnvilState, Holder, MenuSpec, MerchantMenuInfo, MerchantOffer, SlotContent, SlotItem,
};
use hybrid_abi::{ItemStack as Handle, Key, Uuid, status};
use hybrid_data::registry::qualify;
use hybrid_game::entities::Entities;
use hybrid_game::item::ItemStack;
use hybrid_game::level::Level;
use hybrid_game::menu::{self, MenuSlots, SharedContainer};
use hybrid_plugin_host::api::{
    Caller, Error, InventoriesGlobal, InventoriesRead, InventoriesWrite, Result, generate,
};
use hybrid_protocol::packets::play::clientbound::ContainerSetSlot;
use hybrid_world::entity::EntityId;

use super::items::Stacks;
use super::{LevelView, PluginWorld, ReadWorld, holders, menu_extras};
use hybrid_command_exec::items;
use hybrid_command_exec::items::EntitySlot;
use hybrid_game::hooks::LentMenu;
use hybrid_game::inventory::PlayerInventory;

/// The longest menu title in bytes.
pub(super) const MAX_TITLE: usize = 32 * 1024;
/// The most containers plugins hold at once: plugins that never release theirs cannot grow
/// the server's memory without bound.
const MAX_CONTAINERS: usize = 1 << 16;
/// The most slots of a container (a large chest).
const MAX_CONTAINER_SLOTS: u32 = 54;

/// The containers of plugin menus (`inventories.create_container`) by handle.
#[derive(Debug, Default)]
pub struct Containers {
    /// The server drains these viewer notifications with its global tasks.
    pub clicks: std::sync::OnceLock<hybrid_platform::thread::mailbox::Sender<(u32, u128)>>,
    by_handle: CheckedMutex<HashMap<u64, Arc<SharedContainer>>>,
    last: AtomicU64,
}

impl Containers {
    fn map(
        &self,
    ) -> hybrid_plugin_host::lockcheck::CheckedMutexGuard<'_, HashMap<u64, Arc<SharedContainer>>>
    {
        self.by_handle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn create(&self, size: u32) -> Result<u64> {
        if size == 0 || size > MAX_CONTAINER_SLOTS {
            return Err(Error::invalid("a container has 1 to 54 slots"));
        }
        let mut map = self.map();
        if map.len() >= MAX_CONTAINERS {
            return Err(Error::code(status::LIMIT));
        }
        let handle = self.last.fetch_add(1, Ordering::Relaxed) + 1;
        map.insert(handle, SharedContainer::new(size as usize));
        Ok(handle)
    }

    fn release(&self, handle: u64) -> Result<()> {
        self.map()
            .remove(&handle)
            .map(drop)
            .ok_or_else(|| Error::not_found("no such container"))
    }

    pub(super) fn get(&self, handle: u64) -> Result<Arc<SharedContainer>> {
        self.map()
            .get(&handle)
            .cloned()
            .ok_or_else(|| Error::not_found("no such container"))
    }
}

/// A player or another entity of a world by UUID.
pub(super) fn entity(entities: &Entities, uuid: u128) -> Result<EntityId> {
    entities
        .store
        .by_uuid(uuid)
        .ok_or_else(|| Error::not_found("no such entity in this world"))
}

/// A player of a world by UUID.
fn player(entities: &Entities, uuid: u128) -> Result<EntityId> {
    entities
        .player_by_uuid(uuid)
        .ok_or_else(|| Error::not_found("no such player in this world"))
}

/// The slot of an entity named as `/item` names it (`SlotArgument`: one slot only).
pub(super) fn entity_slot(entities: &Entities, id: EntityId, name: &str) -> Result<EntitySlot> {
    match hybrid_command::slot_range(name).as_deref() {
        Some(&[index]) => items::entity_slot(entities, id, index)
            .ok_or_else(|| Error::invalid(format!("the entity has no slot {name}"))),
        _ => Err(Error::invalid(format!("{name} is no single slot"))),
    }
}

/// The stack in a slot of an entity (the empty stack for an empty slot).
pub(super) fn slot_stack(w: &impl ReadWorld, holder: u128, slot: &str) -> Result<ItemStack> {
    let entities = w.entities()?;
    let id = entity(entities, holder)?;
    let slot = entity_slot(entities, id, slot)?;
    Ok(items::slot_get(entities, id, slot))
}

impl PluginWorld<'_> {
    pub(super) fn link_inventory(&self) {
        self.1.plugin().item_stacks.link_inventory(self.world_id());
    }
}

/// `setItemSlot`: any stack in any slot (armour slots too, unlike `/item`);
/// [`status::INVALID_ARGUMENT`] when the entity has no such slot.
pub(super) fn set_slot_stack(
    w: &mut PluginWorld<'_>,
    holder: u128,
    slot: &str,
    stack: ItemStack,
) -> Result<()> {
    let id = entity(w.0.entities(), holder)?;
    let slot = entity_slot(w.0.entities(), id, slot)?;
    w.link_inventory();
    let level = w.0.level_mut();
    if !items::slot_put(level, id, slot, stack, false) {
        return Err(Error::invalid("the slot does not take the stack"));
    }
    hybrid_game::player::send_inventory(&mut level.entities, id);
    Ok(())
}

/// `/give`: the count may go up to a hundred stacks; what does not fit drops for the player.
pub(super) fn give_stack(w: &mut PluginWorld<'_>, uuid: u128, stack: &ItemStack) -> Result<()> {
    if stack.is_empty() {
        return Err(Error::invalid("the empty stack cannot be given"));
    }
    let prototype = stack.with_count(1);
    let max = hybrid_game::item::max_stack_size(&prototype);
    if stack.count < 1 || stack.count > max.saturating_mul(100) {
        return Err(Error::invalid("the count is more than a hundred stacks"));
    }
    let id = player(w.0.entities(), uuid)?;
    w.link_inventory();
    let level = w.0.level_mut();
    items::give_to(level, id, &prototype, stack.count, max);
    Ok(())
}

/// Opens a plugin menu like `ServerPlayer.openMenu`; returns the container id. `items` holds
/// the stacks by slot.
pub(super) fn open_menu(
    w: &mut PluginWorld<'_>,
    uuid: u128,
    menu_type: &str,
    title: hybrid_plugin_host::Text<'_>,
    items: impl IntoIterator<Item = (usize, ItemStack)>,
    shared: Option<&Arc<SharedContainer>>,
) -> Result<u32> {
    if title.as_str().len() > MAX_TITLE {
        return Err(Error::invalid("the title is too long"));
    }
    let name = qualify(menu_type);
    let kind = menu::plugin_kind(&name)
        .ok_or_else(|| Error::invalid(format!("{menu_type} is no plugin menu type")))?;
    if let Some(shared) = shared {
        if kind.is_workstation() || kind == menu::MenuKind::Crafting {
            return Err(Error::invalid("a workstation menu has its own slots"));
        }
        if shared.size() != kind.container_slots() {
            return Err(Error::invalid("the container's size is not the menu's"));
        }
        let id = player(w.0.entities(), uuid)?;
        let title = super::component(title);
        let container = menu::open_shared(w.0.level_mut(), id, kind, title, shared)
            .ok_or_else(|| Error::not_found("the player cannot open a menu now"))?;
        return u32::try_from(container).map_err(|_| Error::code(status::ERROR));
    }
    let mut stacks = vec![ItemStack::EMPTY; kind.container_slots()];
    for (slot, stack) in items {
        *stacks
            .get_mut(slot)
            .ok_or_else(|| Error::invalid("a slot is outside the menu"))? = stack;
    }
    let id = player(w.0.entities(), uuid)?;
    let title = super::component(title);
    let container = menu::open_plugin(w.0.level_mut(), id, kind, title, stacks)
        .ok_or_else(|| Error::not_found("the player cannot open a menu now"))?;
    u32::try_from(container).map_err(|_| Error::code(status::ERROR))
}

/// The stack in a slot of a player's open menu.
pub(super) fn menu_stack(level: &Level, uuid: u128, slot: u32) -> Result<ItemStack> {
    let id = player(&level.entities, uuid)?;
    let slot = usize::try_from(slot).map_err(|_| Error::invalid("slot out of range"))?;
    menu::open_menu_item(level, id, slot)
        .ok_or_else(|| Error::invalid("the open menu has no such slot"))
}

/// Puts a stack into a slot of a player's open menu (`Slot.set`) and sends the slot.
pub(super) fn set_menu_stack(
    w: &mut PluginWorld<'_>,
    uuid: u128,
    slot: u32,
    stack: ItemStack,
) -> Result<()> {
    let w_data = crate::game_data_of(&*w);
    let id = player(w.0.entities(), uuid)?;
    let slot = usize::try_from(slot).map_err(|_| Error::invalid("slot out of range"))?;
    let stacks = &w.1.plugin().item_stacks;
    let world = w.world_id();
    let set = menu::with_open_menu(w.0.level_mut(), id, |slots, sink| {
        if slot >= slots.slot_count() {
            return false;
        }
        stacks.link_inventory(world);
        slots.container_set_item(w_data.as_deref(), slot, stack);
        let current = slots.item(slot).clone();
        let state = slots.state();
        state.set_remote(slot, &current);
        let state_id = state.next_state_id();
        sink.send(&ContainerSetSlot {
            container_id: state.container_id,
            state_id,
            slot: i16::try_from(slot).unwrap_or(0),
            item: current,
        });
        true
    })
    .ok_or_else(|| Error::not_found("the player has no open menu"))?;
    if !set {
        return Err(Error::invalid("the open menu has no such slot"));
    }
    // `CraftingContainer.setItem` calls `slotsChanged` at once: Bukkit's
    // `PrepareItemCraftEvent` of the new result comes within the call.
    let dimension = w.0.dimension().to_owned();
    let hooks = w.1.hooks(&dimension);
    menu::craft_prepare_now(w.0.level_mut(), id, &hooks, uuid);
    Ok(())
}

/// `AbstractContainerMenu.broadcastChanges` as a plugin asks for it: the changed slots of
/// the player's inventory are sent and fire `INVENTORY_SLOT_CHANGE` and their
/// `inventory_changed` triggers now; what they complete is awarded.
fn broadcast_changes(w: &mut PluginWorld<'_>, uuid: u128) -> Result<()> {
    let id = player(w.0.entities(), uuid)?;
    let global = w.1;
    let parts = global.parts();
    let mut env = super::player_props::env(w, &parts);
    items::sync_inventory(&mut env.level.entities, id);
    let dimension = global.parts().world.dimensions.name_or_overworld(env.world);
    global.settle_advancements(&mut env, dimension);
    Ok(())
}

/// `InventoryView.setTitle`: the open container menu's screen opens again with the title.
fn set_menu_title(
    w: &mut PluginWorld<'_>,
    uuid: u128,
    title: hybrid_plugin_host::Text<'_>,
) -> Result<()> {
    if title.as_str().len() > MAX_TITLE {
        return Err(Error::invalid("the title is too long"));
    }
    let id = player(w.0.entities(), uuid)?;
    menu::set_title(w.0.level_mut(), id, super::component(title))
        .ok_or_else(|| Error::not_found("the player has no open menu"))
}

/// `HumanEntity.setItemOnCursor`.
fn set_menu_cursor(w: &mut PluginWorld<'_>, uuid: u128, stack: ItemStack) -> Result<()> {
    let id = player(w.0.entities(), uuid)?;
    w.link_inventory();
    menu::set_cursor(w.0.level_mut(), id, stack)
        .ok_or_else(|| Error::not_found("no such player in this world"))
}

/// The stack on a player's cursor as a new handle.
fn cursor_handle(stacks: &Stacks, w: &impl ReadWorld, uuid: Uuid) -> Result<Handle> {
    let level = w.level()?;
    let id = player(&level.entities, uuid.to_u128())?;
    let stack =
        menu::cursor(level, id).ok_or_else(|| Error::not_found("no such player in this world"))?;
    stacks.insert(stack)
}

/// `ServerPlayer.closeContainer` of a player's open container menu.
pub(super) fn close_menu(w: &mut PluginWorld<'_>, uuid: u128) -> Result<()> {
    let id = player(w.0.entities(), uuid)?;
    if menu::close_any_for(w.0.level_mut(), id) {
        Ok(())
    } else {
        Err(Error::not_found("the player has no open menu"))
    }
}

/// A data slot of a player's open menu.
fn menu_data(w: &impl ReadWorld, uuid: Uuid, index: u32) -> Result<i32> {
    let level = w.level()?;
    let id = player(&level.entities, uuid.to_u128())?;
    if menu::open_container(level, id).is_none() {
        return Err(Error::not_found("the player has no open menu"));
    }
    menu::open_menu_data(level, id, index as usize)
        .ok_or_else(|| Error::invalid("the open menu has no such data slot"))
}

/// The name typed into a player's open anvil menu.
fn anvil_text(w: &impl ReadWorld, uuid: Uuid) -> Result<String> {
    let level = w.level()?;
    let id = player(&level.entities, uuid.to_u128())?;
    menu::anvil_text(level, id).ok_or_else(|| Error::not_found("the player has no open anvil"))
}

/// The anvil fields of a player's open anvil menu.
fn anvil_state(w: &impl ReadWorld, uuid: Uuid) -> Result<AnvilState> {
    let level = w.level()?;
    let id = player(&level.entities, uuid.to_u128())?;
    let f = menu::anvil_fields(level, id)
        .ok_or_else(|| Error::not_found("the player has no open anvil"))?;
    Ok(AnvilState {
        size: u32::try_from(size_of::<AnvilState>()).unwrap_or(u32::MAX),
        repair_item_count_cost: f.repair_item_count_cost,
        maximum_repair_cost: f.maximum_repair_cost,
        bypass_enchantment_level_restriction: u32::from(f.bypass_enchantment_level_restriction),
    })
}

/// A slot of an entity as a new handle.
fn slot_handle(stacks: &Stacks, w: &impl ReadWorld, holder: Uuid, slot: &str) -> Result<Handle> {
    stacks.insert(slot_stack(w, holder.to_u128(), slot)?)
}

/// A slot of a player's open menu as a new handle.
fn menu_handle(stacks: &Stacks, w: &impl ReadWorld, player: Uuid, slot: u32) -> Result<Handle> {
    stacks.insert(menu_stack(w.level()?, player.to_u128(), slot)?)
}

impl InventoriesRead for PluginWorld<'_> {
    fn slot(&self, holder: Uuid, slot: &str) -> Result<Handle> {
        slot_handle(&self.1.plugin().item_stacks, self, holder, slot)
    }

    fn menu_slot(&self, player: Uuid, slot: u32) -> Result<Handle> {
        menu_handle(&self.1.plugin().item_stacks, self, player, slot)
    }

    fn menu_cursor(&self, player: Uuid) -> Result<Handle> {
        cursor_handle(&self.1.plugin().item_stacks, self, player)
    }

    fn menu_data(&self, player: Uuid, index: u32) -> Result<i32> {
        menu_data(self, player, index)
    }

    fn anvil_text(&self, player: Uuid) -> Result<String> {
        anvil_text(self, player)
    }

    fn anvil(&self, player: Uuid) -> Result<AnvilState> {
        anvil_state(self, player)
    }

    fn menu_recipe(&self, player: Uuid) -> Result<Key> {
        menu_extras::menu_recipe(self, player)
    }

    fn merchant(&self, player: Uuid) -> Result<MerchantMenuInfo> {
        menu_extras::merchant(self, player)
    }

    fn menu_offers(&self, player: Uuid) -> Result<String> {
        menu_extras::menu_offers(self, player)
    }

    fn holder_size(&self, holder: &Holder) -> Result<u32> {
        let n = holders::size(
            self.0.level(),
            &self.1.plugin().item_stacks,
            holders::checked(holder)?,
        )?;
        u32::try_from(n).map_err(|_| Error::code(status::ERROR))
    }

    fn slots(&self, holder: &Holder, first: u32, out: &mut [Handle]) -> Result<()> {
        let stacks = &self.1.plugin().item_stacks;
        let items = holders::read(
            self.0.level(),
            stacks,
            holders::checked(holder)?,
            first,
            out.len(),
        )?;
        holders::deliver(stacks, items, out)
    }

    fn offers(&self, holder: &Holder, out: &mut dyn FnMut(&MerchantOffer)) -> Result<()> {
        let offers = holders::offers(self, holders::checked(holder)?)?;
        holders::deliver_offers(&self.1.plugin().item_stacks, &offers, out)
    }

    fn holder_max_stack(&self, holder: &Holder) -> Result<u32> {
        holders::max_stack(self.0.level(), holders::checked(holder)?)
    }

    fn slot_contents(&self, holder: &Holder, first: u32, out: &mut [SlotContent]) -> Result<()> {
        let stacks = &self.1.plugin().item_stacks;
        let items = holders::read(
            self.0.level(),
            stacks,
            holders::checked(holder)?,
            first,
            out.len(),
        )?;
        holders::deliver_contents(stacks, items, out)
    }

    fn player_stamps(&self, player: Uuid, out: &mut [u64]) -> Result<()> {
        let entities = self.0.entities();
        let id = entity(entities, player.to_u128())?;
        let player = entities
            .player(id)
            .ok_or_else(|| Error::not_found("no such player"))?;
        stamp_player(&player.inventory, |_| None, out)
    }
}

/// The stacks of a player that `player_stamps` reads, in its order.
pub(crate) const STAMPED: usize = PLAYER_INVENTORY_SLOTS + 1 + 4 + 27;

/// The stamps of a player's stacks; `lent` answers a slot that an event lends elsewhere.
pub(crate) fn stamp_player<'a>(
    inventory: &'a PlayerInventory,
    lent: impl Fn(EntitySlot) -> Option<&'a ItemStack>,
    out: &mut [u64],
) -> Result<()> {
    if out.len() > STAMPED {
        return Err(Error::invalid("a player has 73 stamped slots"));
    }
    for (i, stamp) in out.iter_mut().enumerate() {
        let slot = match i {
            0..PLAYER_INVENTORY_SLOTS => EntitySlot::Inventory(i),
            PLAYER_INVENTORY_SLOTS => EntitySlot::Cursor,
            42..46 => EntitySlot::Craft(i - 42),
            _ => EntitySlot::EnderChest(i - 46),
        };
        let stack = lent(slot)
            .or_else(|| items::player_slot_ref(inventory, slot))
            .unwrap_or(&ItemStack::EMPTY);
        *stamp = hybrid_base::hash::FxBuildHasher.hash_one(stack).max(1);
    }
    Ok(())
}

impl InventoriesWrite for PluginWorld<'_> {
    fn set_slot(&mut self, holder: Uuid, slot: &str, stack: Handle) -> Result<()> {
        let stack = self.1.plugin().item_stacks.get(stack)?;
        set_slot_stack(self, holder.to_u128(), slot, stack)
    }

    fn give(&mut self, player: Uuid, stack: Handle) -> Result<()> {
        let stack = self.1.plugin().item_stacks.get(stack)?;
        give_stack(self, player.to_u128(), &stack)
    }

    fn open_menu(&mut self, player: Uuid, spec: &MenuSpec) -> Result<u32> {
        let size = spec.size as usize;
        if size < std::mem::offset_of!(MenuSpec, container) {
            return Err(Error::invalid("the menu record is too small"));
        }
        // 2.0 records end before the container.
        let handle = if size >= std::mem::offset_of!(MenuSpec, bound) {
            spec.container
        } else {
            0
        };
        let shared = match handle {
            0 => None,
            h => Some(self.1.plugin().item_stacks.containers.get(h)?),
        };
        // Since 1.3: a workstation bound to its block, a plugin merchant.
        if size >= size_of::<MenuSpec>() {
            // SAFETY: the plugin's strings are valid for the call.
            let (menu_type, title, offers) = unsafe {
                (
                    generate::str_arg(spec.menu_type)?,
                    generate::text_arg(spec.title)?,
                    generate::str_arg(spec.offers)?,
                )
            };
            let name = qualify(menu_type);
            if title.as_str().len() > MAX_TITLE {
                return Err(Error::invalid("the title is too long"));
            }
            if spec.bound != 0 {
                let title = super::component(title);
                return menu_extras::open_bound(self, player.to_u128(), &name, title, spec.block);
            }
            if name == names::menu::MERCHANT {
                let title = super::component(title);
                return menu_extras::open_merchant(self, player.to_u128(), title, offers);
            }
        }
        // SAFETY: the plugin's strings and items are valid for the call.
        let (menu_type, title, items) = unsafe {
            (
                generate::str_arg(spec.menu_type)?,
                generate::text_arg(spec.title)?,
                spec.items.as_slice(),
            )
        };
        let stacks = &self.1.plugin().item_stacks;
        let items = items
            .iter()
            .map(|&SlotItem { slot, stack }| {
                let slot =
                    usize::try_from(slot).map_err(|_| Error::invalid("slot out of range"))?;
                Ok((slot, stacks.get(stack)?))
            })
            .collect::<Result<Vec<_>>>()?;
        open_menu(
            self,
            player.to_u128(),
            menu_type,
            title,
            items,
            shared.as_ref(),
        )
    }

    fn set_menu_slot(&mut self, player: Uuid, slot: u32, stack: Handle) -> Result<()> {
        let stack = self.1.plugin().item_stacks.get(stack)?;
        set_menu_stack(self, player.to_u128(), slot, stack)
    }

    fn close_menu(&mut self, player: Uuid) -> Result<()> {
        close_menu(self, player.to_u128())
    }

    fn set_menu_title(&mut self, player: Uuid, title: hybrid_plugin_host::Text<'_>) -> Result<()> {
        set_menu_title(self, player.to_u128(), title)
    }

    fn set_menu_cursor(&mut self, player: Uuid, stack: Handle) -> Result<()> {
        let stack = self.1.plugin().item_stacks.get(stack)?;
        set_menu_cursor(self, player.to_u128(), stack)
    }

    fn set_menu_data(&mut self, player: Uuid, index: u32, value: i32) -> Result<()> {
        let id = self::player(self.0.entities(), player.to_u128())?;
        match menu::set_open_menu_data(self.0.level_mut(), id, index as usize, value) {
            Some(true) => Ok(()),
            Some(false) => Err(Error::invalid("the open menu has no such data slot")),
            None => Err(Error::not_found("the player has no open menu")),
        }
    }

    fn broadcast_changes(&mut self, player: Uuid) -> Result<()> {
        broadcast_changes(self, player.to_u128())
    }

    fn move_slot(&mut self, holder: Uuid, from: &str, to: &str, count: u32) -> Result<u32> {
        super::slot_moves::move_slot(self, holder.to_u128(), from, to, count)
    }

    fn swap_slots(&mut self, holder: Uuid, a: &str, b: &str) -> Result<()> {
        super::slot_moves::swap_slots(self, holder.to_u128(), a, b)
    }

    fn take_into(
        &mut self,
        holder: Uuid,
        slot: &str,
        container: u64,
        container_slot: u32,
        count: u32,
    ) -> Result<u32> {
        let global = self.1;
        super::slot_moves::take_into(
            self,
            &global.plugin().item_stacks,
            holder.to_u128(),
            slot,
            (container, container_slot),
            count,
        )
    }

    fn set_slots(&mut self, holder: &Holder, first: u32, stacks: &[Handle]) -> Result<()> {
        let new = holders::handle_stacks(&self.1.plugin().item_stacks, stacks)?;
        holders::write(self, holders::checked(holder)?, first, new)
    }

    fn set_slot_contents(
        &mut self,
        holder: &Holder,
        first: u32,
        contents: &[SlotContent],
    ) -> Result<()> {
        let new = holders::content_stacks(&self.1.plugin().item_stacks, contents)?;
        holders::write(self, holders::checked(holder)?, first, new)
    }

    fn set_offers(&mut self, holder: &Holder, offers: &[MerchantOffer]) -> Result<()> {
        holders::set_offers(self, holders::checked(holder)?, offers)
    }

    fn set_holder_max_stack(&mut self, holder: &Holder, max: u32) -> Result<()> {
        holders::set_max_stack(self, holders::checked(holder)?, max)
    }

    fn set_anvil(&mut self, player: Uuid, state: &AnvilState) -> Result<()> {
        if (state.size as usize) < size_of::<AnvilState>() {
            return Err(Error::invalid("the anvil record is too small"));
        }
        let id = self::player(self.0.entities(), player.to_u128())?;
        let fields = menu::AnvilFields {
            repair_item_count_cost: state.repair_item_count_cost,
            maximum_repair_cost: state.maximum_repair_cost,
            bypass_enchantment_level_restriction: state.bypass_enchantment_level_restriction != 0,
        };
        menu::set_anvil_fields(self.0.level_mut(), id, fields)
            .ok_or_else(|| Error::not_found("the player has no open anvil"))
    }
}

impl InventoriesGlobal for super::Services {
    fn create_container(&self, _caller: &Caller<'_>, size: u32) -> Result<u64> {
        self.stacks.containers.create(size)
    }

    fn release_container(&self, _caller: &Caller<'_>, container: u64) -> Result<()> {
        self.stacks.containers.release(container)
    }

    fn container_slot(&self, _caller: &Caller<'_>, container: u64, slot: u32) -> Result<Handle> {
        let shared = self.stacks.containers.get(container)?;
        let stack = shared
            .get(slot as usize)
            .ok_or_else(|| Error::invalid("the container has no such slot"))?;
        self.stacks.insert(stack)
    }

    fn set_container_slot(
        &self,
        _caller: &Caller<'_>,
        container: u64,
        slot: u32,
        stack: Handle,
    ) -> Result<()> {
        let shared = self.stacks.containers.get(container)?;
        let stack = self.stacks.get(stack)?;
        if shared.set(slot as usize, stack) {
            Ok(())
        } else {
            Err(Error::invalid("the container has no such slot"))
        }
    }

    fn container_version(&self, _caller: &Caller<'_>, container: u64) -> Result<u64> {
        Ok(self.stacks.containers.get(container)?.version())
    }
}

/// The slot of a player's inventory named as `/item` names it.
fn lent_slot(inventory: &PlayerInventory, name: &str) -> Result<EntitySlot> {
    match hybrid_command::slot_range(name).as_deref() {
        Some(&[index]) => items::player_slot(inventory, index)
            .ok_or_else(|| Error::invalid(format!("the player has no slot {name}"))),
        _ => Err(Error::invalid(format!("{name} is no single slot"))),
    }
}

/// A slot index of a lent menu, checked.
fn lent_menu_slot(lent: &dyn LentMenu, slot: u32) -> Result<usize> {
    usize::try_from(slot)
        .ok()
        .filter(|&s| s < lent.slots().slot_count())
        .ok_or_else(|| Error::invalid("the open menu has no such slot"))
}

fn storage_slot(lent: &dyn LentMenu, uuid: u128, slot: &str) -> Option<usize> {
    let (owner, ender) = lent.storage_owner()?;
    if owner != uuid {
        return None;
    }
    slot.strip_prefix(if ender { "enderchest." } else { "container." })?
        .parse::<usize>()
        .ok()
        .filter(|&i| i < if ender { 27 } else { 36 })
}

impl InventoriesRead for LevelView<'_> {
    fn slot(&self, holder: Uuid, slot: &str) -> Result<Handle> {
        if let Some((_, lent)) = &self.lent
            && let Some(i) = storage_slot(&**lent, holder.to_u128(), slot)
        {
            return self.stacks.insert(lent.slots().item(i).clone());
        }
        if let Some(inventory) = self.player_inventory(holder.to_u128()) {
            let slot = lent_slot(inventory, slot)?;
            return self.stacks.insert(items::player_slot_get(inventory, slot));
        }
        slot_handle(self.stacks, self, holder, slot)
    }

    fn menu_slot(&self, player: Uuid, slot: u32) -> Result<Handle> {
        if let Some(lent) = self.lent_ref(player.to_u128()) {
            let slot = lent_menu_slot(lent, slot)?;
            return self.stacks.insert(lent.slots().item(slot).clone());
        }
        if let Some(inventory) = self.menu_inventory(player.to_u128())
            && inventory.container.is_none()
        {
            let slot = usize::try_from(slot)
                .ok()
                .filter(|&s| s < inventory.slot_count())
                .ok_or_else(|| Error::invalid("the open menu has no such slot"))?;
            return self.stacks.insert(inventory.item(slot).clone());
        }
        menu_handle(self.stacks, self, player, slot)
    }

    fn menu_cursor(&self, player: Uuid) -> Result<Handle> {
        if let Some(lent) = self.lent_ref(player.to_u128()) {
            return self.stacks.insert(lent.slots().state_ref().carried.clone());
        }
        if let Some(inventory) = self.menu_inventory(player.to_u128()) {
            return self.stacks.insert(inventory.carried().clone());
        }
        // Events of a player whose data is in its world, some without the level.
        if let Ok(entities) = self.entities()
            && let Some(id) = entities.player_by_uuid(player.to_u128())
            && let Some(data) = entities.player(id)
        {
            return self.stacks.insert(data.inventory.carried().clone());
        }
        cursor_handle(self.stacks, self, player)
    }

    fn menu_data(&self, player: Uuid, index: u32) -> Result<i32> {
        menu_data(self, player, index)
    }

    fn anvil_text(&self, player: Uuid) -> Result<String> {
        anvil_text(self, player)
    }

    fn anvil(&self, player: Uuid) -> Result<AnvilState> {
        anvil_state(self, player)
    }

    fn menu_recipe(&self, player: Uuid) -> Result<Key> {
        menu_extras::menu_recipe(self, player)
    }

    fn merchant(&self, player: Uuid) -> Result<MerchantMenuInfo> {
        menu_extras::merchant(self, player)
    }

    fn menu_offers(&self, player: Uuid) -> Result<String> {
        if let Some(lent) = self.lent_ref(player.to_u128()) {
            return Ok(menu_extras::offers_text(menu_extras::lent_offers(lent)?));
        }
        menu_extras::menu_offers(self, player)
    }

    fn holder_size(&self, holder: &Holder) -> Result<u32> {
        let holder = holders::checked(holder)?;
        let n = match self.lent_holder(holder) {
            Some(Lent::Inventory(_)) => PLAYER_INVENTORY_SLOTS,
            Some(Lent::Menu(lent)) => lent.slots().slot_count(),
            None => holders::size(self.level()?, self.stacks, holder)?,
        };
        u32::try_from(n).map_err(|_| Error::code(status::ERROR))
    }

    fn slots(&self, holder: &Holder, first: u32, out: &mut [Handle]) -> Result<()> {
        let items = self.holder_stacks(holder, first, out.len())?;
        holders::deliver(self.stacks, items, out)
    }

    fn slot_contents(&self, holder: &Holder, first: u32, out: &mut [SlotContent]) -> Result<()> {
        let items = self.holder_stacks(holder, first, out.len())?;
        holders::deliver_contents(self.stacks, items, out)
    }

    fn player_stamps(&self, player: Uuid, out: &mut [u64]) -> Result<()> {
        let uuid = player.to_u128();
        let entities = self.entities();
        let inventory = if let Some(inventory) = self.player_inventory(uuid) {
            inventory
        } else {
            let entities = entities?;
            let id = entity(entities, uuid)?;
            &entities
                .player(id)
                .ok_or_else(|| Error::not_found("no such player"))?
                .inventory
        };
        // A menu over a player's storage holds its slots itself while an event lends it.
        let storage = self.lent.as_ref().and_then(|(_, lent)| {
            let (owner, ender) = lent.storage_owner()?;
            (owner == uuid).then(|| (lent.slots(), ender))
        });
        stamp_player(
            inventory,
            |slot| match (slot, storage) {
                (EntitySlot::Inventory(i @ 0..36), Some((slots, false)))
                | (EntitySlot::EnderChest(i), Some((slots, true))) => Some(slots.item(i)),
                _ => None,
            },
            out,
        )
    }

    fn offers(&self, holder: &Holder, out: &mut dyn FnMut(&MerchantOffer)) -> Result<()> {
        let holder = holders::checked(holder)?;
        if let Some(Lent::Menu(lent)) = self.lent_holder(holder) {
            return holders::deliver_offers(self.stacks, menu_extras::lent_offers(lent)?, out);
        }
        let offers = holders::offers(self, holder)?;
        holders::deliver_offers(self.stacks, &offers, out)
    }

    fn holder_max_stack(&self, holder: &Holder) -> Result<u32> {
        holders::max_stack(self.level()?, holders::checked(holder)?)
    }
}

impl LevelView<'_> {
    /// Copies of the stacks of `len` slots of a holder from `first` on.
    fn holder_stacks(&self, holder: &Holder, first: u32, len: usize) -> Result<Vec<ItemStack>> {
        let holder = holders::checked(holder)?;
        let start = first as usize;
        let slots = start..start.saturating_add(len);
        Ok(match self.lent_holder(holder) {
            Some(Lent::Inventory(inventory)) if slots.end <= PLAYER_INVENTORY_SLOTS => slots
                .map(|i| items::player_slot_get(inventory, EntitySlot::Inventory(i)))
                .collect(),
            Some(Lent::Menu(lent)) if slots.end <= lent.slots().slot_count() => {
                slots.map(|i| lent.slots().item(i).clone()).collect()
            }
            Some(_) => return Err(Error::invalid("the slots go beyond the holder")),
            None => holders::read(self.level()?, self.stacks, holder, first, len)?,
        })
    }

    /// Writes the stacks into `new.len()` slots of a holder from `first` on.
    fn write_holder_stacks(
        &mut self,
        holder: &Holder,
        first: u32,
        new: Vec<ItemStack>,
    ) -> Result<()> {
        let data_arc = crate::game_data_of(self);
        let data = data_arc.as_deref();
        let holder = holders::checked(holder)?;
        let start = first as usize;
        let end = start.saturating_add(new.len());
        let (store, world) = (self.stacks, self.id);
        let uuid = holder.entity.to_u128();
        match holder.kind {
            hybrid_abi::inventories::holder::ENTITY => {
                let inventory = self.event_inventory(uuid)?;
                if end > PLAYER_INVENTORY_SLOTS {
                    return Err(Error::invalid("the slots go beyond the holder"));
                }
                if !new.is_empty() {
                    store.link_inventory(world);
                }
                for (i, stack) in (start..end).zip(new) {
                    items::player_slot_set(inventory, EntitySlot::Inventory(i), stack, false);
                }
                Ok(())
            }
            hybrid_abi::inventories::holder::MENU => {
                let lent = self
                    .lent_menu(uuid)
                    .ok_or_else(|| Error::code(status::WRONG_OWNER))?;
                let slots = lent.slots_mut();
                if end > slots.slot_count() {
                    return Err(Error::invalid("the slots go beyond the holder"));
                }
                if !new.is_empty() {
                    store.link_inventory(world);
                }
                for (i, stack) in (start..end).zip(new) {
                    slots.container_set_item(data, i, stack);
                }
                Ok(())
            }
            // A block container, when the hook site lends its level writable.
            hybrid_abi::inventories::holder::BLOCK
            | hybrid_abi::inventories::holder::BLOCK_ENTITY => {
                holders::write_block(self, holder, first, new)
            }
            _ => Err(Error::code(status::WRONG_OWNER)),
        }
    }
}

/// The slots of a player's inventory as Vanilla's `Inventory` numbers them.
const PLAYER_INVENTORY_SLOTS: usize = 41;

/// A holder an event lends with its acting player.
enum Lent<'a> {
    Inventory(&'a PlayerInventory),
    Menu(&'a dyn LentMenu),
}

impl LevelView<'_> {
    /// The lent inventory (`ENTITY`) or menu (`MENU`) of the event's acting player.
    fn lent_holder(&self, holder: &Holder) -> Option<Lent<'_>> {
        let uuid = holder.entity.to_u128();
        match holder.kind {
            hybrid_abi::inventories::holder::ENTITY => {
                self.player_inventory(uuid).map(Lent::Inventory)
            }
            hybrid_abi::inventories::holder::MENU => self.lent_ref(uuid).map(Lent::Menu),
            _ => None,
        }
    }

    // Block picks lend the inventory separately, entity picks lend the entity store.
    fn menu_inventory(&self, player: u128) -> Option<&PlayerInventory> {
        if self.entities().is_ok_and(Entities::menu_out) {
            return None;
        }
        self.player_inventory(player).or_else(|| {
            if self.picker != Some(player) {
                return None;
            }
            let entities = self.entities().ok()?;
            Some(&entities.player(entities.player_by_uuid(player)?)?.inventory)
        })
    }

    fn pick_menu(&mut self, player: u128) -> Result<&mut PlayerInventory> {
        if self.picker != Some(player) {
            return Err(Error::wrong_owner());
        }
        let inventory = self.event_inventory(player)?;
        if inventory.container.is_some() {
            return Err(Error::wrong_owner());
        }
        Ok(inventory)
    }

    fn event_inventory(&mut self, player: u128) -> Result<&mut PlayerInventory> {
        if self.lent.is_some() {
            return self
                .lent_menu(player)
                .map(LentMenu::inventory_mut)
                .ok_or_else(Error::wrong_owner);
        }
        if self.lent_play(player).is_some() {
            return Ok(self.acting_player(player)?.inventory_mut());
        }
        let entities = self.event_entities()?;
        let id = entities
            .player_by_uuid(player)
            .ok_or_else(Error::wrong_owner)?;
        entities
            .player_mut(id)
            .map(|p| &mut p.inventory)
            .ok_or_else(Error::wrong_owner)
    }
}

/// Only a click lends a container. Picks can change the player's own cursor and crafting inputs.
impl InventoriesWrite for LevelView<'_> {
    fn set_slot(&mut self, holder: Uuid, slot: &str, stack: Handle) -> Result<()> {
        let stack = self.stacks.get(stack)?;
        if let Some((_, lent)) = &mut self.lent
            && let Some(i) = storage_slot(&**lent, holder.to_u128(), slot)
        {
            self.stacks.link_inventory(self.id);
            let slots = lent.slots_mut();
            slots.container_set_item(None, i, stack);
            return Ok(());
        }
        let uuid = holder.to_u128();
        let Some(stack) = self.set_dying_slot(uuid, slot, stack)? else {
            return Ok(());
        };
        let allow_menu_slots = self.picker.is_none() && self.player_inventory(uuid).is_some();
        let inventory = self.event_inventory(uuid)?;
        let slot = lent_slot(inventory, slot)?;
        if !allow_menu_slots && matches!(slot, EntitySlot::Cursor | EntitySlot::Craft(_)) {
            return Err(Error::wrong_owner());
        }
        if items::player_slot_set(inventory, slot, stack, false) {
            self.stacks.link_inventory(self.id);
            Ok(())
        } else {
            Err(Error::invalid("the slot does not take the stack"))
        }
    }

    fn set_menu_slot(&mut self, player: Uuid, slot: u32, stack: Handle) -> Result<()> {
        let game_data_arc = crate::game_data_of(self);
        let game_data = game_data_arc.as_deref();
        let stack = self.stacks.get(stack)?;
        let (stacks, world) = (self.stacks, self.id);
        let (slots, slot): (&mut dyn MenuSlots, usize) = if self.picker.is_some() {
            if !(1..=4).contains(&slot) {
                return Err(Error::wrong_owner());
            }
            (self.pick_menu(player.to_u128())?, slot as usize)
        } else {
            let lent = self
                .lent_menu(player.to_u128())
                .ok_or_else(Error::wrong_owner)?;
            let slot = lent_menu_slot(lent, slot)?;
            (lent.slots_mut(), slot)
        };
        stacks.link_inventory(world);
        slots.container_set_item(game_data, slot, stack);
        Ok(())
    }

    fn set_menu_cursor(&mut self, player: Uuid, stack: Handle) -> Result<()> {
        let stack = self.stacks.get(stack)?;
        if let Some(lent) = self.lent_menu(player.to_u128()) {
            lent.slots_mut().state().carried = stack;
        } else {
            *self.pick_menu(player.to_u128())?.carried_mut() = stack;
        }
        self.stacks.link_inventory(self.id);
        Ok(())
    }

    fn set_slots(&mut self, holder: &Holder, first: u32, stacks: &[Handle]) -> Result<()> {
        let new = holders::handle_stacks(self.stacks, stacks)?;
        self.write_holder_stacks(holder, first, new)
    }

    fn set_slot_contents(
        &mut self,
        holder: &Holder,
        first: u32,
        contents: &[SlotContent],
    ) -> Result<()> {
        let new = holders::content_stacks(self.stacks, contents)?;
        self.write_holder_stacks(holder, first, new)
    }

    fn set_holder_max_stack(&mut self, holder: &Holder, max: u32) -> Result<()> {
        holders::set_max_stack(self, holders::checked(holder)?, max)
    }

    fn move_slot(&mut self, _holder: Uuid, _from: &str, _to: &str, _count: u32) -> Result<u32> {
        Err(Error::code(status::WRONG_OWNER))
    }

    fn swap_slots(&mut self, _holder: Uuid, _a: &str, _b: &str) -> Result<()> {
        Err(Error::code(status::WRONG_OWNER))
    }

    fn take_into(
        &mut self,
        _holder: Uuid,
        _slot: &str,
        _container: u64,
        _container_slot: u32,
        _count: u32,
    ) -> Result<u32> {
        Err(Error::code(status::WRONG_OWNER))
    }
}

#[test]
fn pick_writes_only_the_pickers_cursor_and_crafting_inputs() {
    use hybrid_base::Vec3;
    use hybrid_data::item::ids::{COAL, DIAMOND};
    use hybrid_game::hooks::{DamageWorld, HookWorld};
    use hybrid_game::player::PlayerData;
    use hybrid_protocol::text::Component;
    use hybrid_world::entity::Rotation;

    let mut level = crate::test_level::flat_level();
    let ids = Arc::clone(level.network_ids_arc());
    let [_, second] = [1, 2].map(|uuid| {
        level.entities.spawn_player(
            &ids,
            uuid,
            Vec3::ZERO,
            Rotation::default(),
            PlayerData::placeholder(),
        )
    });
    let stacks = Stacks::default();
    let coal = ItemStack::new(COAL.0, 2);
    let diamonds = ItemStack::new(DIAMOND.0, 3);
    let cursor = stacks.insert(coal.clone()).expect("cursor");
    let input = stacks.insert(diamonds.clone()).expect("input");
    let picker = Uuid::from_u128(1);
    let other = Uuid::from_u128(2);
    {
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.damage = Some(DamageWorld::Split(None, &mut *level.entities));
        view.picker = Some(1);
        view.set_menu_cursor(picker, cursor).expect("set cursor");
        view.set_menu_slot(picker, 1, input).expect("set input");
        assert!(view.set_menu_cursor(other, cursor).is_err());
        assert!(view.set_menu_slot(other, 1, input).is_err());
        for slot in [0, 5, 36] {
            assert!(view.set_menu_slot(picker, slot, input).is_err());
        }
        for slot in [
            "horse.chest",
            "horse.0",
            "player.cursor",
            "player.crafting.0",
        ] {
            assert!(view.set_slot(picker, slot, input).is_err());
        }
        let held = view.menu_cursor(picker).expect("read cursor");
        let grid = view.menu_slot(picker, 1).expect("read input");
        assert_eq!(stacks.get(held).expect("held"), coal);
        assert_eq!(stacks.get(grid).expect("grid"), diamonds);
    }
    menu::open_plugin(
        &mut level,
        second,
        menu::MenuKind::Hopper,
        Component::text("Test"),
        vec![],
    )
    .expect("open menu");
    let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
    view.damage = Some(DamageWorld::Split(None, &mut *level.entities));
    view.picker = Some(2);
    assert!(view.set_menu_cursor(other, cursor).is_err());
    assert!(view.set_menu_slot(other, 1, input).is_err());
}
