# Items and inventories

[Plugin development](plugins.md) › Items and inventories

## Item stacks

An `ItemStack` is a handle to a stack the server keeps for the plugin; dropping the handle
releases it. Changes go to that stack only: put it into an inventory or menu to show it.

```rust
let sword = ItemStack::of("minecraft:diamond_sword", 1)?.with(
    &ItemMeta::new()
        .name(text!("<gold>Excalibur"))
        .lore([Text::plain("Pulled from a stone")])
        .enchant("minecraft:sharpness", 5)
        .unbreakable()
        .hide("minecraft:enchantments"),
)?;
```

`ItemMeta` sets data components the way Paper's `ItemMeta` does, in the form Vanilla saves them:
name, item name and lore (`Text`), enchantments and stored enchantments, glint,
`CustomModelData` (floats, flags, strings, colours), unbreakable, `AttributeModifier`s (slot
group, hidden or replaced tooltip line), a head's `Profile` (name, id or `textures` value),
`Potion` contents with `Effect`s, dye `Color`, tooltip (hide all or single components, style),
model, rarity, stack size, durability and damage, repair cost, `Food`, `Consumable` (with
`ConsumeEffect`s) and `Equippable`. `component(name, snbt)` and `remove(name)` cover any other
component. `stack.with(&meta)` or `stack.apply(&meta)` puts them on a stack; the server checks
each value as Vanilla's codec reads it.

- `kind`, `count`, `set_count`, `same` (same item and components, counts aside).
- Data components by name as SNBT: `component("minecraft:custom_name")`, `set_component`.
- Persistent data under the plugin's own keys, typed through `DataHolder` (in the prelude):
  `get_data::<i32>("uses")`, `put_data("uses", 3)`, `has_data`, `remove_data`, `data_keys`.
- `to_snbt`, `from_snbt`, `to_nbt`, `from_nbt` for import and export (files, databases).
- Since `hybrid.items` 1.2: `components` and `set_components` read and replace all
  components a stack sets or removes at once, as binary NBT in the form Vanilla saves them;
  `reset_component` puts one back to its item type's default (`set_component` with an empty
  text removes it instead).
- Since `hybrid.items` 1.3: `wire_len`, `from_wire` and `to_wire` read and write a stack in
  the network form the server sends in packets (`container_set_content` and others), for
  plugins that read or change packets.

Events lend their stacks for the call (`ItemRef`): read them, or keep a copy with `to_owned()`.

## Inventories

On the owner of a player or entity (`ctx.player(uuid)`, `ctx.entity(uuid)`):

- `slot("weapon.mainhand")`, `set_slot(..)` with the slot names of `/item`
  (`armor.head`, `container.5`, `enderchest.0`, ...).
- `give(&stack)` gives a copy (dropped when the inventory is full).

## Menus

```rust
const BUTTONS: LockedSlots = LockedSlots::top(27);

let menu = Menu::chest(3, text!("<dark_green>Shop"))
    .set(13, ItemStack::of("minecraft:diamond", 1)?);
ctx.player(uuid).open(&menu)?;

load.on::<event::InventoryClick>().handle(|_, ctx, e| {
    if e.flags() & abi::events::menu_flag::PLUGIN != 0 && e.menu_type() == "minecraft:generic_9x3" {
        BUTTONS.guard_click(e);
        // e.slot() == 13: the button was clicked.
    }
    Ok(())
})?;
```

Clicks arrive as `event::InventoryClick`, drags as `event::InventoryDrag` (cancel either to keep
the menu as it is), closing as `event::InventoryClose`. `LockedSlots` names the slots no click
may change and cancels every click or drag that would: one on a locked slot, a number key swap
with a locked hotbar slot, a shift click towards locked slots and a double click collecting
stacks. The example `shop-menu` shows a complete shop.

`Menu::new(type, title)` opens any plugin menu type, `Menu::chest(rows, title)` a chest of 1 to 6
rows, `Menu::over(type, title, &container)` a menu over a shared `Container`,
`.bound_to(pos)` binds a workstation menu to its block, and `Menu::merchant(title)` with
`.offer(Offer::new(price, result, max_uses))` opens a plugin's merchant.

`ctx.player(uuid).menu()` is the player's open menu, whichever opened it: `slot`, `set_slot`,
`contents`, `set_contents`, `cursor`, `set_cursor`, `set_title`, `data`, `set_data`,
`broadcast_changes`, `close`, an anvil's `anvil_text`, `anvil` and `set_anvil`, a merchant's
`merchant`, `offers` and `set_offers`, and the `recipe` of a crafting result.
`merchant_offers` and `set_merchant_offers` read and replace a villager's trades.

`Container::new(size)` is the SDK's handle to `create_container` below: `slot`, `set`, `clear`,
`version`, `contents`, `set_contents` and `take_from` (moves items from an entity's slot into it in
one step, so nothing is copied or lost); dropping it releases it.

`MenuTarget` opens a live menu over a real holder (Bukkit's `openInventory` with a block's,
another player's or a merchant's inventory, `hybrid.menu_targets`): `MenuTarget::block`,
`double_chest`, `player`, `ender_chest`, `trader` or `station`, then `open(ctx, player, &title)`.
It shows the holder's own slots and closes when the block entity is replaced; each target has
its own session, so `close` never closes a menu opened later.

Since `hybrid.inventories` 1.1:

- `create_container(size)` makes a container of up to 54 slots that lives outside any world
  until `release_container`. A menu opened over it (`MenuSpec::container`) shows its slots;
  all players looking at it share them, as on Paper with one inventory opened for several
  players, and what players put in stays when they close the menu. `container_slot` and
  `set_container_slot` read and change it from any thread, also inside events;
  `container_version` changes with every change, so a plugin can tell when to read again.
- `set_menu_title` changes the title of an open menu (`InventoryView.setTitle`).
- `menu_cursor` and `set_menu_cursor` read and set the stack on the player's cursor.

Since `hybrid.inventories` 1.2:

- `open_menu` also opens the workstations `anvil`, `crafting`, `grindstone`, `stonecutter`,
  `smithing`, `loom` and `cartography_table` without their block: they work as at the block
  and give their inputs back when they close (they take no `container`).
- `menu_data` and `set_menu_data` read and change the data slots of any open menu
  (`ContainerData`: a furnace's burn and cook times, an anvil's level cost, an enchanting table's
  costs, seed and offers, a beacon's levels and powers, a lectern's page, ...). Menus of a block
  change the block itself. `anvil_text` is the name typed into an open anvil; `anvil` and
  `set_anvil` read and change its repair item count, the level cost from which it gives no result
  (40 by default) and whether combined enchantments may exceed their maximum level.

## Slots of any holder

Since `hybrid.inventories` 1.6 one `Holder` record names whatever holds slots, and
`holder_size`, `slots` and `set_slots` read or write a whole run of its slots in one call:

- `ENTITY`: a player's inventory as Vanilla's `Inventory` numbers it (0–35 items, 36–39 armour
  from feet to head, 40 the offhand, as Bukkit's `PlayerInventory`), or a chest or hopper
  minecart's or chest boat's items.
- `BLOCK`: the container of a block as hoppers see it; a double chest is one holder of 54 slots
  (the `type=right` half first). `BLOCK_ENTITY`: the block entity's own slots only (one half,
  Bukkit's `Chest.getBlockInventory`). Chests, barrels, shulker boxes, hoppers, dispensers,
  droppers, crafters, furnaces, brewing stands, shelves, chiseled bookshelves, jukeboxes and
  decorated pots.
- `CONTAINER`: a container of `create_container`, from any context.
- `MENU`: a player's open menu, slots numbered as `menu_slot` numbers them.

`set_slots` writes a block container as a hopper does: `setItem` per slot (a chest with a loot
table rolls it first, a stack is cut to its maximum size), then one `setChanged`, so comparators
read the container again and the chunk saves it. `slots` gives new stack handles the plugin
releases. During an event only the acting player's inventory and open menu can be written.

Since 1.7 `holder_max_stack` and `set_holder_max_stack` read and set the most items of one slot
of a chest, barrel, shulker box, dispenser or dropper (`BLOCK`, `BLOCK_ENTITY`; Bukkit's
`Inventory.getMaxStackSize` and `setMaxStackSize`, 99 by default). It limits `setItem`, the
slots of menus over the container and the comparator signal; hoppers still merge up to the
item's own size, and lowering it shortens no stack. It lives in memory only and is gone when the
block entity unloads. Other holders give `UNSUPPORTED`.

Since 1.8 `slot_contents` and `set_slot_contents` read and write the same slots as `slots` and
`set_slots` with one `SlotContent` record per slot: a stack without component changes is its
item's protocol id and count alone, so it costs no handle, no text and no release; any other
stack comes and goes as a handle.

`offers` and `set_offers` read and replace a merchant's trades as `MerchantOffer` records (price
stacks, result, uses, demand, ...): a villager's or wandering trader's (`ENTITY`), or those of a
player's open merchant menu (`MENU`, a plugin merchant to change them). Players trading with it
see the new offers at once.

## What one player sees

Since `hybrid.players` 1.4 a plugin can show a single player something else than the world
holds, as Paper's `Player.send…Change` methods do. Nothing of it changes the world: the next
real change, or the chunk sent again, shows the world's state again.
In the Rust SDK these are methods of `PlayerView` ([Client views](plugins-packets.md#client-views)):
`block`/`blocks`, `sign` (`view::Sign`), `equipment` (`view::Equipment`), and
`Player::set_list_name`/`set_list_order`.

- `send_block_changes` shows other block states (up to 4096 per call, grouped per section);
  `send_sign` shows a sign's text, front and back, colour and glow, also on a sign that only
  `send_block_changes` put there (`sign_flag::HANGING` for hanging signs).
- `send_equipment` shows other equipment of an entity, by its network id
  (`entities::prop::NETWORK_ID`).
- `push_resource_pack` and `pop_resource_pack` load and unload resource packs; the client's
  answers arrive as `PLAYER_RESOURCE_PACK` events.
- `set_list_name` and `set_list_order` change the player's entry in everyone's player list,
  also for players that join later. A player hidden with `set_entity_hidden` also leaves the
  viewer's player list.
- `cooldown` and `set_cooldown` read and set item cooldowns by group (the `use_cooldown`
  group or the item id, e.g. `minecraft:ender_pearl`).
- `open_book` opens a book's screen without touching the player's items; `open_sign` opens
  the sign editor: on a real sign the edit is applied with the `SIGN_CHANGE` event, elsewhere
  only packet listeners see it.

## Known players

Since `hybrid.players` 1.15, `known` lists every player with saved data in the default world
(Bukkit's `getOfflinePlayers`) with the name the user cache, operator, whitelist or ban lists
know, in one call. Since 1.21 each entry also says when the server last saw the player: now
for an online one, else its last login the user cache keeps (a month), 0 when unknown.
`find_known` finds one player by name the same way (Bukkit's `getOfflinePlayerIfCached`):
online players first, then the user cache, operator, whitelist and ban lists, without a request
to Mojang. The Rust SDK has both as `OfflinePlayer::all` and `OfflinePlayer::find`.

## Profiles and skins

Since `hybrid.players` 1.21, `lookup_profile` completes the profile of any player by name,
UUID or both (Paper's `PlayerProfile.complete`) and answers it as the session server's JSON
object `{"id", "name", "properties"}`, the format `set_profile` takes. Online players and the
user cache answer first. In online mode the account service resolves an unknown name and the
session server an unknown UUID and, with `profile_flag::TEXTURES`, the skin (`textures`). In
offline mode a name gets its offline UUID and nothing is requested. The server caches the answers
(six hours, ten minutes for unknown accounts) and rate-limits the requests of all plugins
together (`LIMIT` when exceeded). A lookup waits for Mojang, so it is called from a background
task or a plugin's own thread; elsewhere it fails with `WRONG_OWNER`, unless
`profile_flag::CACHED` restricts it to what the server knows already. In the Rust SDK:
`OfflinePlayer::lookup(name, flags)` and `OfflinePlayer::profile(flags)`.

## When players played

Since `hybrid.players` 1.5, `play_times` tells when a player, online or offline, first
joined, was last saved, last joined and was last seen (Bukkit's `hasPlayedBefore`,
`getFirstPlayed`, `getLastPlayed`, `getLastLogin`, `getLastSeen`). The server keeps them in the
player's data file where `storage.extra-data` says: under the keys Paper uses (`paper`, the
default: `bukkit.firstPlayed`, `lastPlayed`, `lastKnownName`, `Paper.LastLogin`, `LastSeen`),
only Spigot's `bukkit` keys (`spigot`), or Hybrid's own compound `hybrid` (`hybrid`,
the vanilla profile's), so a Vanilla world holds nothing Vanilla does not write. It reads all of
these keys, so worlds moved from or to such a server keep them.
