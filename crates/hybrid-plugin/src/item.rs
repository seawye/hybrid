//! Item stacks: [`ItemStack`] handles owned by the plugin, with their components and data.

use hybrid_abi::{self as abi, DataValue};

use crate::error::Result;
use crate::key::Key;
use crate::raw;
use crate::text::Text;

mod meta;
pub use meta::{
    AttributeModifier, Consumable, ConsumeEffect, CustomModelData, Effect, Equippable, Food,
    ItemMeta, Operation, Potion, Profile, Rarity, SlotGroup, UseAnimation,
};

/// An item stack the host keeps for this plugin; dropping it releases it. Changes go to this
/// stack only: put it into an inventory or a menu to show it.
#[derive(Debug, PartialEq, Eq)]
pub struct ItemStack(abi::ItemStack);

impl ItemStack {
    /// A stack of `count` items of a type.
    pub fn new(kind: Key, count: u32) -> Result<ItemStack> {
        raw::items::create(kind.raw(), count).map(ItemStack)
    }

    /// A stack of a type by name: `ItemStack::of("minecraft:cookie", 3)`.
    pub fn of(kind: &str, count: u32) -> Result<ItemStack> {
        ItemStack::new(Key::of(kind)?, count)
    }

    /// A stack from SNBT (`{id:"minecraft:cookie",count:1}`), for import.
    pub fn from_snbt(snbt: &str) -> Result<ItemStack> {
        raw::items::from_snbt(snbt).map(ItemStack)
    }

    /// A stack from binary NBT, for import.
    pub fn from_nbt(nbt: &[u8]) -> Result<ItemStack> {
        raw::items::from_nbt(nbt).map(ItemStack)
    }

    /// A copy of a stack the host lent (an event's item).
    pub(crate) fn copy_of(handle: abi::ItemStack) -> Result<ItemStack> {
        raw::items::copy(handle).map(ItemStack)
    }

    /// Takes over a handle the host handed out (a stack of an inventory slot).
    pub fn from_handle(handle: abi::ItemStack) -> ItemStack {
        ItemStack(handle)
    }

    /// Its handle, valid while `self` lives.
    pub fn handle(&self) -> abi::ItemStack {
        self.0
    }

    /// Whether it is no item.
    pub fn is_empty(&self) -> bool {
        self.0 == abi::item_stack::EMPTY
    }

    /// Its item type.
    pub fn kind(&self) -> Result<Key> {
        raw::items::kind(self.0).map(Key::from_raw)
    }

    /// Its count.
    pub fn count(&self) -> Result<u32> {
        raw::items::count(self.0)
    }

    /// Sets its count.
    pub fn set_count(&self, count: u32) -> Result<()> {
        raw::items::set_count(self.0, count)
    }

    /// Whether two stacks are the same item with the same components (counts aside).
    pub fn same(&self, other: &ItemStack) -> Result<bool> {
        raw::items::same(self.0, other.0)
    }

    /// A data component as SNBT (`minecraft:custom_name`); `NotFound` when it has none.
    pub fn component(&self, name: &str) -> Result<String> {
        raw::items::component(self.0, name)
    }

    /// Sets a data component from SNBT; empty removes it.
    pub fn set_component(&self, name: &str, snbt: &str) -> Result<()> {
        raw::items::set_component(self.0, name, snbt)
    }

    /// Sets its custom name.
    pub fn with_name(self, name: &Text) -> Result<ItemStack> {
        self.set_component("minecraft:custom_name", &meta::text_snbt(name))?;
        Ok(self)
    }

    /// Puts components on it ([`ItemMeta`]) and gives it back.
    pub fn with(self, meta: &ItemMeta) -> Result<ItemStack> {
        self.apply(meta)?;
        Ok(self)
    }

    /// Puts components on it ([`ItemMeta`]), in order; stops at the first the host rejects.
    pub fn apply(&self, meta: &ItemMeta) -> Result<()> {
        for (name, snbt) in meta.components() {
            self.set_component(&name, &snbt)?;
        }
        Ok(())
    }

    /// A value of its persistent data (`namespace:key`); `None` without one. Typed:
    /// [`DataHolder::get_data`](crate::DataHolder::get_data).
    pub fn data(&self, key: &str) -> Result<Option<(u32, Vec<u8>)>> {
        crate::data_holder::found(|out| raw::items::data(self.0, key, out))
    }

    /// Sets a value of its persistent data (`kind` from [`abi::data_type`], the bytes as it
    /// says: little-endian numbers, UTF-8 strings). Typed:
    /// [`DataHolder::put_data`](crate::DataHolder::put_data).
    pub fn set_data(&self, key: &str, kind: u32, bytes: &[u8]) -> Result<()> {
        raw::items::set_data(
            self.0,
            key,
            &DataValue {
                kind,
                bytes: abi::Bytes::new(bytes),
            },
        )
    }

    /// Removes a value of its persistent data.
    pub fn remove_data(&self, key: &str) -> Result<()> {
        raw::items::remove_data(self.0, key)
    }

    /// The keys of its persistent data.
    pub fn data_keys(&self) -> Result<Vec<String>> {
        raw::strings(|out| raw::items::data_keys(self.0, out))
    }

    /// The stack as SNBT, for export.
    pub fn to_snbt(&self) -> Result<String> {
        raw::items::to_snbt(self.0)
    }

    /// The stack as binary NBT, for export.
    pub fn to_nbt(&self) -> Result<Vec<u8>> {
        raw::items::to_nbt(self.0)
    }

    /// A copy.
    pub fn try_clone(&self) -> Result<ItemStack> {
        ItemStack::copy_of(self.0)
    }

    /// Gives up ownership: the handle is the caller's to release.
    pub fn into_handle(self) -> abi::ItemStack {
        let handle = self.0;
        std::mem::forget(self);
        handle
    }
}

impl Drop for ItemStack {
    fn drop(&mut self) {
        if self.0 != abi::item_stack::EMPTY {
            let _ = raw::items::release(self.0);
        }
    }
}
