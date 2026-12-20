//! [`Container`]: slots that live outside any world and that menus of several players share.

use hybrid_abi::inventories::{Holder, holder};
use hybrid_abi::{self as abi, BlockPos, Uuid, WorldHandle};

use crate::ctx::Ctx;
use crate::error::Result;
use crate::item::ItemStack;
use crate::raw;

/// A container of up to 54 slots the host keeps for this plugin (Bukkit's
/// `Server.createInventory`): every menu over it ([`Menu::over`](crate::Menu::over)) shows and
/// changes the same slots, and what players put in stays when they close the menu. Its calls
/// work from any thread and inside events. Dropping it releases it; menus open over it keep it
/// until they close.
#[derive(Debug, PartialEq, Eq)]
pub struct Container {
    handle: u64,
    size: u32,
}

impl Container {
    /// A container of `size` empty slots (at most 54).
    pub fn new(size: u32) -> Result<Container> {
        raw::inventories::create_container(size).map(|handle| Container { handle, size })
    }

    /// Its handle, valid while `self` lives.
    pub fn handle(&self) -> u64 {
        self.handle
    }

    /// Its number of slots.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// A copy of the stack in a slot.
    pub fn slot(&self, slot: u32) -> Result<ItemStack> {
        raw::inventories::container_slot(self.handle, slot).map(ItemStack::from_handle)
    }

    /// Puts a copy of a stack into a slot; the menus over it show it with their next tick.
    pub fn set(&self, slot: u32, stack: &ItemStack) -> Result<()> {
        raw::inventories::set_container_slot(self.handle, slot, stack.handle())
    }

    /// Empties a slot.
    pub fn clear(&self, slot: u32) -> Result<()> {
        raw::inventories::set_container_slot(self.handle, slot, abi::item_stack::EMPTY)
    }

    /// The version of its slots: it changes with every change, by plugins or by clicks, so a
    /// plugin can tell when to read them again.
    pub fn version(&self) -> Result<u64> {
        raw::inventories::container_version(self.handle)
    }

    /// Copies of all its stacks in one call (empty stacks for empty slots).
    pub fn contents(&self, ctx: &Ctx<'_>) -> Result<Vec<ItemStack>> {
        read_slots(ctx, &self.holder(), self.size)
    }

    /// Puts copies of `stacks` into the slots from `first` on in one call.
    pub fn set_contents<'s>(
        &self,
        ctx: &Ctx<'_>,
        first: u32,
        stacks: impl IntoIterator<Item = &'s ItemStack>,
    ) -> Result<()> {
        let handles: Vec<abi::ItemStack> = stacks.into_iter().map(ItemStack::handle).collect();
        raw::inventories::set_slots(ctx, &self.holder(), first, &handles)
    }

    /// Moves up to `count` items from a slot of an entity on the context's owner (`/item`
    /// names: `container.5`, `weapon.mainhand`, ...) into slot `into` in one step, so no click
    /// sees a state between the two and nothing is copied or lost; how many moved.
    pub fn take_from(
        &self,
        ctx: &Ctx<'_>,
        entity: Uuid,
        slot: &str,
        into: u32,
        count: u32,
    ) -> Result<u32> {
        raw::inventories::take_into(ctx, entity, slot, self.handle, into, count)
    }

    fn holder(&self) -> Holder {
        holder_record(holder::CONTAINER, Uuid::NIL, self.handle)
    }
}

impl Drop for Container {
    fn drop(&mut self) {
        let _ = raw::inventories::release_container(self.handle);
    }
}

/// A holder record of a container or an entity's (player's) slots.
pub(crate) fn holder_record(kind: u32, entity: Uuid, container: u64) -> Holder {
    Holder {
        size: abi::size_of::<Holder>(),
        kind,
        entity,
        pos: BlockPos { x: 0, y: 0, z: 0 },
        world: WorldHandle {
            index: 0,
            generation: 0,
        },
        container,
    }
}

/// Copies of `count` stacks of a holder from its first slot on.
pub(crate) fn read_slots(ctx: &Ctx<'_>, holder: &Holder, count: u32) -> Result<Vec<ItemStack>> {
    let mut out = vec![abi::item_stack::EMPTY; count as usize];
    raw::inventories::slots(ctx, holder, 0, &mut out)?;
    Ok(out.into_iter().map(ItemStack::from_handle).collect())
}
