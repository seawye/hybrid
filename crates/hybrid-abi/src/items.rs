//! `hybrid.items`: item stacks as handles owned by the host: creating and releasing them,
//! their type and count, data components, persistent data, and SNBT or NBT for import and
//! export.
//!
//! A stack handle refers to one mutable stack. Handles a plugin creates or gets as results are
//! its own until it calls `release`; handles in event records are borrowed for the call, and
//! changing such a stack changes the event's stack where the event allows it. `copy` makes an
//! independent stack. All functions are thread-safe; one stack must not be changed from two
//! threads at once.

use super::prelude::*;

interface! {
    /// Item stacks.
    pub interface Items = "hybrid.items" (1, 3), export hybrid_items {
        /// A new stack of an item type; [`status::NOT_FOUND`] for an unknown item.
        fn create(plugin: PluginId, kind: Key, count: u32) -> ItemStack [global];
        /// A stack from SNBT as `/give` writes it (`{id:"minecraft:stone",count:3}`); checked
        /// as Vanilla's codec reads it.
        fn from_snbt(plugin: PluginId, snbt: Str) -> ItemStack [global];
        /// A stack as SNBT.
        fn to_snbt(plugin: PluginId, stack: ItemStack) -> Str [global];
        /// A stack from binary NBT (an uncompressed compound with an empty name, as Vanilla
        /// saves stacks).
        fn from_nbt(plugin: PluginId, nbt: Bytes) -> ItemStack [global];
        /// A stack as binary NBT.
        fn to_nbt(plugin: PluginId, stack: ItemStack) -> Bytes [global];
        /// An independent copy of a stack.
        fn copy(plugin: PluginId, stack: ItemStack) -> ItemStack [global];
        /// Releases a stack the plugin owns.
        fn release(plugin: PluginId, stack: ItemStack) [global];
        /// The item type ([`key::NONE`] for the empty stack).
        fn kind(plugin: PluginId, stack: ItemStack) -> Key [global];
        /// The count (0 for the empty stack).
        fn count(plugin: PluginId, stack: ItemStack) -> u32 [global];
        /// Sets the count; 0 empties the stack.
        fn set_count(plugin: PluginId, stack: ItemStack, count: u32) [global];
        /// Whether two stacks are of the same item with the same components (counts aside).
        fn same(plugin: PluginId, a: ItemStack, b: ItemStack) -> Bool [global];
        /// A data component as SNBT, e.g. `minecraft:custom_name`, defaults of the item type
        /// included; [`status::NOT_FOUND`] when the stack has none.
        fn component(plugin: PluginId, stack: ItemStack, name: Str) -> Str [global];
        /// Sets a data component from SNBT (empty removes it, also a default); the value is
        /// checked as Vanilla's codec reads it.
        fn set_component(plugin: PluginId, stack: ItemStack, name: Str, snbt: Str) [global];
        /// A persistent data value (one element), stored in `minecraft:custom_data`
        /// (`PublicBukkitValues`); [`status::NOT_FOUND`] when there is none. Keys as for
        /// entities.
        fn data(plugin: PluginId, stack: ItemStack, key: Str) -> Each<DataValue> [global];
        /// Sets a persistent data value.
        fn set_data(plugin: PluginId, stack: ItemStack, key: Str, value: In<DataValue>) [global];
        /// Removes a persistent data value; OK when there is none.
        fn remove_data(plugin: PluginId, stack: ItemStack, key: Str) [global];
        /// The persistent data keys.
        fn data_keys(plugin: PluginId, stack: ItemStack) -> Each<Str> [global];
        /// Since 1.1. A copy of `stack` enchanted as an enchanting table at `levels` levels
        /// does (`EnchantmentHelper.enchantItem`: a book becomes an enchanted book) with a
        /// random of `seed`; `treasure` draws from every enchantment, else from
        /// `#minecraft:in_enchanting_table`. An item that takes no enchantment stays as it is.
        fn enchant_with_levels(plugin: PluginId, stack: ItemStack, levels: i32, treasure: Bool, seed: i64) -> ItemStack [global];
        /// Since 1.1. A copy of `stack` damaged by `amount` as `hurtAndBreak` damages it: the
        /// enchantments' `item_damage` effects (Unbreaking) first, the empty stack when it
        /// breaks; `infinite` for an owner with infinite materials (creative players), which
        /// damages nothing.
        fn damage_item(plugin: PluginId, stack: ItemStack, amount: i32, infinite: Bool) -> ItemStack [global];
        /// Since 1.1. The ticks a furnace burns the stack as fuel (`FuelValues.burnDuration`),
        /// 0 for no fuel.
        fn fuel_ticks(plugin: PluginId, stack: ItemStack) -> i32 [global];
        /// Since 1.2. The components the stack sets or removes against its item type's
        /// defaults, as binary NBT (an uncompressed compound with an empty name) as Vanilla
        /// saves a stack's `components`: a removed default as an empty compound under
        /// `!name`. An empty compound for a stack with only defaults.
        fn components(plugin: PluginId, stack: ItemStack) -> Bytes [global];
        /// Since 1.2. Replaces all components the stack sets or removes with those of `nbt`
        /// (as `components` writes them); checked as Vanilla's codec reads them, nothing
        /// changes on an error.
        fn set_components(plugin: PluginId, stack: ItemStack, nbt: Bytes) [global];
        /// Since 1.2. Puts a component back to its item type's default (set or removed
        /// before); `set_component` with an empty text removes it instead.
        fn reset_component(plugin: PluginId, stack: ItemStack, name: Str) [global];
        /// Since 1.3. The length in bytes of the stack at the start of `wire` in the network
        /// form the server sends (`ItemStack.OPTIONAL_STREAM_CODEC`: count, item, component
        /// patch); [`status::INVALID`] when `wire` starts with no such stack.
        fn wire_len(plugin: PluginId, wire: Bytes) -> u32 [global];
        /// Since 1.3. A stack from its network form (`wire` holds exactly one stack, as
        /// `wire_len` measures it); the empty stack for count 0.
        fn from_wire(plugin: PluginId, wire: Bytes) -> ItemStack [global];
        /// Since 1.3. A stack in the network form the server sends.
        fn to_wire(plugin: PluginId, stack: ItemStack) -> Bytes [global];
    }
}

decl! {
    types {}
    consts {}
    structs {}
}

unit!(Items);
