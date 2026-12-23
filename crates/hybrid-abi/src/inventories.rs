//! `hybrid.inventories`: the items of entities and players and the menus plugins open.

use super::prelude::*;

decl! {
    types {}
    consts {
        /// Since 1.6. Kinds of [`Holder`]: what holds the slots.
        pub mod holder: u32 {
            /// An entity's inventory (`Holder::entity`): a player's as Vanilla's `Inventory`
            /// numbers it (0 to 35 the hotbar and main slots, 36 to 39 the armour from feet to
            /// head, 40 the offhand), a chest or hopper minecart's or a chest boat's items.
            ENTITY = 1,
            /// The container of the block at `Holder::pos` as hoppers see it
            /// (`HopperBlockEntity.getContainerAt`): a double chest is one holder of 54 slots,
            /// the half `type=right` first; chests, barrels, shulker boxes, hoppers, dispensers,
            /// droppers, crafters, furnaces, brewing stands, shelves, chiseled bookshelves,
            /// jukeboxes and decorated pots.
            BLOCK = 2,
            /// The slots of the block entity at `Holder::pos` alone (one half of a double
            /// chest, Bukkit's `Chest.getBlockInventory`); the blocks of `BLOCK`.
            BLOCK_ENTITY = 3,
            /// A container of `create_container` (`Holder::container`); any context may use it.
            CONTAINER = 4,
            /// The open menu of the player `Holder::entity`, slots numbered as `menu_slot`
            /// numbers them; for `offers` and `set_offers` its merchant menu.
            MENU = 5,
        }
    }
    structs {
        /// Since 1.6. What holds slots (`holder_size`, `slots`, `set_slots`, `offers`,
        /// `set_offers`): only the fields its `kind` names count.
        pub struct Holder {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`holder`].
            pub kind: u32,
            /// The entity (`ENTITY`) or the player (`MENU`).
            pub entity: Uuid,
            /// The block (`BLOCK`, `BLOCK_ENTITY`).
            pub pos: BlockPos,
            /// The block's world (`BLOCK`, `BLOCK_ENTITY`).
            pub world: WorldHandle,
            /// The container (`CONTAINER`).
            pub container: u64,
        }
        /// Since 1.6. A trade of a merchant (Vanilla's `MerchantOffer`, Bukkit's
        /// `MerchantRecipe`). Its stacks are new handles of the plugin in `offers` and copied
        /// by `set_offers`; a price matches stacks of its item with the components the price
        /// stack sets (`ItemCost`).
        pub struct MerchantOffer {
            /// Size of this record in bytes.
            pub size: u32,
            /// How often it was traded since the merchant restocked.
            pub uses: i32,
            /// The first price.
            pub buy: ItemStack,
            /// The second price, [`item_stack::EMPTY`] for none.
            pub buy_b: ItemStack,
            /// What it sells.
            pub sell: ItemStack,
            /// How often it can be traded before the merchant restocks.
            pub max_uses: i32,
            /// The experience a villager gains with a trade.
            pub xp: i32,
            /// How much demand and reputation change the first price.
            pub price_multiplier: f32,
            /// The demand, which raises the first price with the next restock.
            pub demand: i32,
            /// The price change of the player's reputation and effects (`specialPriceDiff`).
            pub special_price: i32,
            /// Non-zero when a trade drops experience orbs for the player.
            pub reward_exp: Bool,
        }
        /// A stack in a slot of a menu.
        pub struct SlotItem {
            /// The slot.
            pub slot: u32,
            /// The stack (the host copies it).
            pub stack: ItemStack,
        }
        /// Since 1.8. A slot of a holder as `slot_contents` reads it and `set_slot_contents`
        /// writes it: a stack without component changes by its item and count alone, any other
        /// stack as a handle.
        pub struct SlotContent {
            /// The item's protocol id in `minecraft:item`; 0 (`minecraft:air`) for an empty
            /// slot. Ignored when `stack` is a handle.
            pub item: u32,
            /// The count; with `item` 0 or a count of 0 or less the slot is empty. Writes cut
            /// counts above 99 to 99, as stacks read from NBT. Ignored when `stack` is a handle.
            pub count: i32,
            /// [`item_stack::EMPTY`] for a stack of `item` and `count` without component
            /// changes; else the whole stack: reads hand out a new handle of the plugin, writes
            /// copy it.
            pub stack: ItemStack,
        }
        /// A menu a plugin opens for a player (`open_menu`).
        pub struct MenuSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The menu type: `minecraft:generic_9x1` to `generic_9x6`, `generic_3x3`,
            /// `crafter_3x3`, `hopper`, `shulker_box`; since 1.2 also the workstations
            /// `anvil`, `crafting`, `grindstone`, `stonecutter`, `smithing`, `loom` and
            /// `cartography_table`, which work as at their block (without a `container`).
            pub menu_type: Str,
            /// The title.
            pub title: Text,
            /// The items (ignored with a `container`).
            pub items: Items<SlotItem>,
            /// Since 1.1. A container of `create_container` whose slots the menu shows and
            /// changes, shared with every other menu over it; 0: the menu's own `items`.
            pub container: u64,
            /// Since 1.3. The menu belongs to the workstation at `block` in the player's world
            /// (the workstations above and `minecraft:enchantment`): it works as one the block
            /// opened (the anvil wears and breaks with use, the enchanting table counts the
            /// bookshelves around it, the menu closes when the block is gone or the player
            /// walks away, as Vanilla's `stillValid`). Records before 1.3 end before it.
            pub bound: Bool,
            /// Since 1.3. The workstation's position with `bound`.
            pub block: BlockPos,
            /// Since 1.3. With `menu_type` `minecraft:merchant`: a plugin's merchant (Bukkit's
            /// `Server.createMerchant`) trading these offers, an SNBT list of Vanilla's
            /// `MerchantOffer` compounds (`[{buy:{id:"minecraft:emerald",count:3},sell:{...},
            /// maxUses:12,uses:0}, ...]`). Trades work as Vanilla's and count the offers' uses;
            /// no levels or experience as a villager has (`menu_offers` reads them back).
            pub offers: Str,
        }
        /// Since 1.3. The player's open merchant menu (`merchant`).
        pub struct MerchantMenuInfo {
            /// Size of this record in bytes.
            pub size: u32,
            /// The villager or wandering trader it trades with, [`Uuid::NIL`] for a plugin's
            /// merchant.
            pub entity: Uuid,
            /// The offer the player picked (`selectionHint`), -1 for none.
            pub selected: i32,
        }
        /// Since 1.2. The anvil fields of a player's open anvil menu beyond its data slot.
        pub struct AnvilState {
            /// Size of this record in bytes.
            pub size: u32,
            /// The items of the repair material the result uses (`repairItemCountCost`).
            pub repair_item_count_cost: i32,
            /// The level cost from which the anvil gives no result outside creative mode
            /// (40 in Vanilla).
            pub maximum_repair_cost: i32,
            /// Whether combined enchantments may exceed their maximum level.
            pub bypass_enchantment_level_restriction: Bool,
        }
    }
}

output_by_pointer!(AnvilState, MerchantMenuInfo);

interface! {
    /// Items of entities and menus. Slots of entities are named as `/item` names them
    /// (`container.0`, `weapon.mainhand`, `armor.head`, `enderchest.3`, ...); slots of menus
    /// are numbered as click events report them.
    pub interface Inventories = "hybrid.inventories" (1, 9), export hybrid_inventories {
        /// A copy of the stack in a slot of an entity (the empty stack for an empty slot).
        fn slot(ctx: Ctx, holder: Uuid, slot: Str) -> ItemStack [read(holder)];
        /// Puts a copy of a stack into a slot of an entity ([`item_stack::EMPTY`] clears it).
        fn set_slot(ctx: Ctx, holder: Uuid, slot: Str, stack: ItemStack) [write(holder)];
        /// Gives a player a copy of a stack as `/give` does (what does not fit drops).
        fn give(ctx: Ctx, player: Uuid, stack: ItemStack) [write(player)];
        /// Opens a plugin menu for a player (its old menu closes) and writes the container id.
        /// Clicks fire `INVENTORY_CLICK` marked as a plugin menu; uncancelled clicks move items
        /// as in a chest.
        fn open_menu(ctx: Ctx, player: Uuid, spec: In<MenuSpec>) -> u32 [write(player)];
        /// A copy of the stack in a slot of the player's open menu (any menu).
        fn menu_slot(ctx: Ctx, player: Uuid, slot: u32) -> ItemStack [read(player)];
        /// Puts a copy of a stack into a slot of the player's open menu.
        fn set_menu_slot(ctx: Ctx, player: Uuid, slot: u32, stack: ItemStack) [write(player)];
        /// Closes the player's open menu.
        fn close_menu(ctx: Ctx, player: Uuid) [write(player)];
        /// Since 1.1. Creates a container of `size` empty slots (at most 54) that plugin menus
        /// show (`MenuSpec::container`): every viewer's menu shows and changes the same slots,
        /// and they stay when the menus close. Returns its handle; it lives until released.
        fn create_container(plugin: PluginId, size: u32) -> u64 [global];
        /// Since 1.1. Releases a container: menus open over it keep it until they close.
        fn release_container(plugin: PluginId, container: u64) [global];
        /// Since 1.1. A copy of the stack in a slot of a container.
        fn container_slot(plugin: PluginId, container: u64, slot: u32) -> ItemStack [global];
        /// Since 1.1. Puts a copy of a stack into a slot of a container; the menus over it show
        /// it with their next tick. Callable from any thread and inside events.
        fn set_container_slot(plugin: PluginId, container: u64, slot: u32, stack: ItemStack) [global];
        /// Since 1.1. The version of a container's slots: it changes with every change, by
        /// plugins or by clicks.
        fn container_version(plugin: PluginId, container: u64) -> u64 [global];
        /// Since 1.1. Changes the title of the player's open menu (`InventoryView.setTitle`):
        /// the screen opens again with it and keeps its slots and cursor.
        fn set_menu_title(ctx: Ctx, player: Uuid, title: Text) [write(player)];
        /// Since 1.1. A copy of the stack on the player's cursor (in its open menu or its own
        /// inventory).
        fn menu_cursor(ctx: Ctx, player: Uuid) -> ItemStack [read(player)];
        /// Since 1.1. Puts a copy of a stack on the player's cursor and sends it.
        fn set_menu_cursor(ctx: Ctx, player: Uuid, stack: ItemStack) [write(player)];
        /// Since 1.2. A data slot of the player's open menu as its screen shows it
        /// (`ContainerData`: a furnace's burn and cook times, an anvil's level cost, an
        /// enchanting table's costs and seed, a beacon's levels and powers, ...).
        fn menu_data(ctx: Ctx, player: Uuid, index: u32) -> i32 [read(player)];
        /// Since 1.2. Changes a data slot of the player's open menu as `ContainerData.set`
        /// does (a furnace's or brewing stand's times, a lectern's page, ... go to the block)
        /// and sends it with the next tick.
        fn set_menu_data(ctx: Ctx, player: Uuid, index: u32, value: i32) [write(player)];
        /// Since 1.2. The name typed into the player's open anvil menu.
        fn anvil_text(ctx: Ctx, player: Uuid) -> Str [read(player)];
        /// Since 1.2. The anvil fields of the player's open anvil menu.
        fn anvil(ctx: Ctx, player: Uuid) -> AnvilState [read(player)];
        /// Since 1.2. Changes the anvil fields of the player's open anvil menu; they count from
        /// its next result.
        fn set_anvil(ctx: Ctx, player: Uuid, state: In<AnvilState>) [write(player)];
        /// Since 1.3. The recipe the result of the player's open crafting table, smithing
        /// table or stonecutter comes from (Bukkit's `CraftingInventory.getRecipe`);
        /// [`status::NOT_FOUND`] without one.
        fn menu_recipe(ctx: Ctx, player: Uuid) -> Key [read(player)];
        /// Since 1.3. The player's open merchant menu; [`status::NOT_FOUND`] without one.
        fn merchant(ctx: Ctx, player: Uuid) -> MerchantMenuInfo [read(player)];
        /// Since 1.3. The offers of the player's open plugin merchant (`MenuSpec::offers`) as
        /// they are now, uses included, as an SNBT list; [`status::NOT_FOUND`] without one.
        fn menu_offers(ctx: Ctx, player: Uuid) -> Str [read(player)];
        /// Since 1.4. `AbstractContainerMenu.broadcastChanges` of the player's open menu (its
        /// own inventory without one) now: the changed slots of its inventory fire
        /// `INVENTORY_SLOT_CHANGE` and their `inventory_changed` triggers within the call
        /// instead of with the player's next tick, which then does not report them again.
        /// Nothing changed: no events. [`status::NOT_FOUND`] for a player not in the world.
        fn broadcast_changes(ctx: Ctx, player: Uuid) [write(player)];
        /// Since 1.5. Moves up to `count` items from slot `from` to slot `to` of an entity in
        /// one step and writes how many moved: into an empty slot, or onto a stack of the same
        /// item and components up to its maximum stack size; 0 when nothing fits. Nothing can
        /// see or interrupt a state between the two slots, so items are never copied or lost
        /// (prefer it to `slot` and `set_slot`, which a failure between the calls can turn into
        /// a copy). [`status::INVALID_ARGUMENT`] for one slot twice or a slot the entity lacks.
        fn move_slot(ctx: Ctx, holder: Uuid, from: Str, to: Str, count: u32) -> u32 [write(holder)];
        /// Since 1.5. Swaps the stacks of two slots of an entity in one step.
        fn swap_slots(ctx: Ctx, holder: Uuid, a: Str, b: Str) [write(holder)];
        /// Since 1.5. Moves up to `count` items from a slot of an entity into a slot of a
        /// container of `create_container` in one step, as `move_slot` does, and writes how many
        /// moved. The container is locked meanwhile: no click of a menu over it sees a state
        /// between the two.
        fn take_into(ctx: Ctx, holder: Uuid, slot: Str, container: u64, container_slot: u32, count: u32) -> u32 [write(holder)];
        /// Since 1.6. The number of slots of a holder; [`status::NOT_FOUND`] when it is gone
        /// (or, for `BLOCK` and `BLOCK_ENTITY`, its block is no container or not loaded).
        fn holder_size(ctx: Ctx, holder: In<Holder>) -> u32 [read(holder)];
        /// Since 1.6. Copies of the stacks of the slots `first` to `first + out.len - 1` of a
        /// holder, as new handles of the plugin ([`item_stack::EMPTY`] for an empty slot) in
        /// one call. Block containers read as they are: a chest whose loot table was not
        /// rolled yet reads empty. [`status::INVALID_ARGUMENT`] for slots beyond the holder.
        fn slots(ctx: Ctx, holder: In<Holder>, first: u32, out: ItemsMut<ItemStack>) [read(holder)];
        /// Since 1.6. Puts copies of `stacks` into the slots from `first` on in one call, as
        /// Vanilla's `Container.setItem` does: a block container first rolls its loot table,
        /// a stack is cut to its maximum size, a furnace's input restarts its cooking, a
        /// jukebox plays its record, a bookshelf changes its state; then the container
        /// `setChanged`s once (comparators read it again, the chunk saves it), as a hopper's
        /// transfer. A player's slots and menus are sent. No events.
        /// [`status::INVALID_ARGUMENT`] for slots beyond the holder.
        fn set_slots(ctx: Ctx, holder: In<Holder>, first: u32, stacks: Items<ItemStack>) [write(holder)];
        /// Since 1.6. The offers of a merchant: a villager's or wandering trader's (`ENTITY`,
        /// as it holds them: none before a player first traded with it) or those of the
        /// player's open merchant menu (`MENU`, uses counted as they are now).
        /// [`status::NOT_FOUND`] for no merchant.
        fn offers(ctx: Ctx, holder: In<Holder>) -> Each<MerchantOffer> [read(holder)];
        /// Since 1.6. Replaces the offers of a villager or wandering trader (`ENTITY`) or of the
        /// player's open plugin merchant (`MENU`, `MenuSpec::offers`); players trading with it
        /// see the new offers at once, and the result slot of their menu is made again from
        /// them. At most 1024 offers.
        fn set_offers(ctx: Ctx, holder: In<Holder>, offers: Items<MerchantOffer>) [write(holder)];
        /// Since 1.7. The most items of one slot of a container block (`BLOCK`,
        /// `BLOCK_ENTITY`; Vanilla's `Container.getMaxStackSize`, Bukkit's
        /// `Inventory.getMaxStackSize`): what a plugin set, else 99. A double chest reads its
        /// first half. [`status::UNSUPPORTED`] for other holders and for block entities
        /// without the setting (hoppers, furnaces, brewing stands, crafters, ...).
        fn holder_max_stack(ctx: Ctx, holder: In<Holder>) -> u32 [read(holder)];
        /// Since 1.7. Sets it (Bukkit's `Inventory.setMaxStackSize`, any value): it limits
        /// `setItem`, the slots of menus over the container and the comparator signal, as
        /// Paper's; hoppers still merge up to the item's own size. Lowering it shortens no
        /// stack. Kept in memory only: it is gone when the block entity unloads. Both halves of
        /// a double chest. [`status::UNSUPPORTED`] as for [`holder_max_stack`](Self::holder_max_stack).
        fn set_holder_max_stack(ctx: Ctx, holder: In<Holder>, max: u32) [write(holder)];
        /// Since 1.8. The slots `first` to `first + out.len - 1` of a holder as
        /// [`slots`](Self::slots) reads them, in one call: a stack without component changes
        /// costs no handle (and no release).
        fn slot_contents(ctx: Ctx, holder: In<Holder>, first: u32, out: ItemsMut<SlotContent>) [read(holder)];
        /// Since 1.8. Writes the slots from `first` on as [`set_slots`](Self::set_slots) does.
        /// [`status::INVALID_ARGUMENT`] for an unknown item.
        fn set_slot_contents(ctx: Ctx, holder: In<Holder>, first: u32, contents: Items<SlotContent>) [write(holder)];
        /// Since 1.9. A stamp of each stack of a player, without copying one: equal stamps of a
        /// slot are equal stacks, so a plugin that keeps a copy of them reads only the slots
        /// whose stamp changed. `out[0..41]` are the slots of the inventory (`container.0` to
        /// `35`, the armour from the feet up, the off hand), then the cursor, the 4 slots of the
        /// crafting grid and the 27 of the ender chest; `out` may be shorter. 0 for a slot that
        /// a queued write changes (read it with `slot`). [`status::INVALID_ARGUMENT`] for a
        /// longer `out`.
        fn player_stamps(ctx: Ctx, player: Uuid, out: ItemsMut<u64>) [read(player)];
    }
}

unit!(Inventories);
