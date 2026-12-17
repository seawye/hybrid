# Items and inventories

[Plugin development](plugins.md) › Items and inventories

## Item stacks

An `ItemStack` is a handle to a stack the server keeps for the plugin; dropping the handle
releases it. Changes go to that stack only: put it into an inventory or menu to show it.

```rust
let coin = ItemStack::of("minecraft:gold_nugget", 5)?
    .with_name(&text!("<yellow>Coin"))?;
coin.set_component("minecraft:enchantment_glint_override", "true")?;
```

- `kind`, `count`, `set_count`, `same` (same item and components, counts aside).
- Data components by name as SNBT: `component("minecraft:custom_name")`, `set_component`.
- Persistent data under the plugin's own keys: `data`, `set_data`, `remove_data`, `data_keys`.
- `to_snbt`, `from_snbt`, `to_nbt`, `from_nbt` for import and export (files, databases).
- Since `hybrid.items` 1.2: `components` and `set_components` read and replace all
  components a stack sets or removes at once, as binary NBT in the form Vanilla saves them;
  `reset_component` puts one back to its item type's default (`set_component` with an empty
  text removes it instead).

Events lend their stacks for the call (`ItemRef`): read them, or keep a copy with `to_owned()`.

## Inventories

On the owner of a player or entity (`ctx.player(uuid)`, `ctx.entity(uuid)`):

- `slot("weapon.mainhand")`, `set_slot(..)` with the slot names of `/item`
  (`armor.head`, `container.5`, `enderchest.0`, ...).
- `give(&stack)` gives a copy (dropped when the inventory is full).

## Menus

```rust
let menu = Menu::new("minecraft:generic_9x3", text!("<dark_green>Shop"))
    .set(13, ItemStack::of("minecraft:diamond", 1)?);
ctx.player(uuid).open(&menu)?;
```

Clicks arrive as `event::InventoryClick` (cancel to keep the menu as it is), closing as
`event::InventoryClose`. `menu_slot`, `set_menu_slot` and `close_menu` change an open menu.
The example `shop-menu` shows a complete shop.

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

`offers` and `set_offers` read and replace a merchant's trades as `MerchantOffer` records (price
stacks, result, uses, demand, ...): a villager's or wandering trader's (`ENTITY`), or those of a
player's open merchant menu (`MENU`, a plugin merchant to change them). Players trading with it
see the new offers at once.

## What one player sees

Since `hybrid.players` 1.4 a plugin can show a single player something else than the world
holds, as Paper's `Player.send…Change` methods do. Nothing of it changes the world: the next
real change, or the chunk sent again, shows the world's state again.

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
know, in one call.

## When players played

Since `hybrid.players` 1.5, `play_times` tells when a player, online or offline, first
joined, was last saved, last joined and was last seen (Bukkit's `hasPlayedBefore`,
`getFirstPlayed`, `getLastPlayed`, `getLastLogin`, `getLastSeen`). The server keeps them in the
player's data file where `storage.extra-data` says: under the keys Paper uses (`paper`, the
default: `bukkit.firstPlayed`, `lastPlayed`, `lastKnownName`, `Paper.LastLogin`, `LastSeen`),
only Spigot's `bukkit` keys (`spigot`), or Hybrid's own compound `hybrid` (`hybrid`,
the vanilla profile's), so a Vanilla world holds nothing Vanilla does not write. It reads all of
these keys, so worlds moved from or to such a server keep them.
