# Changelog

The changes of each Hybrid release for players and server owners; the GitHub release of a
version shows its section.

## Unreleased

### Worlds

- Large chunks and players are saved: a chunk, its entities or a player may take up to 1 GiB
  uncompressed instead of 100 MiB.
- Saved items keep every value: single item components above 2 MiB and bundles nested up to 17
  levels deep in a shulker box, as in Vanilla.
- If something cannot be saved, everything else is. The console says what is missing, since when
  and what you can do, and repeats it at growing intervals. `stop` lists what is not saved and ends
  with exit code 1 then. More in [Worlds](docs/worlds.md#saving).
- What does not fit into a saved chunk or player any more (above 1 GiB) still goes to a file in
  `set-aside/`, and now it is back in its place when the chunk or player is loaded again. Keep that
  folder with the world. Files written there by earlier versions are not read on their own.
- Restoring a backup reads and checks the whole backup and the free disk space first. If something
  is wrong with it, nothing is changed. A restore that was interrupted is noticed at the next
  start: the server does not open the half restored world and says what to do.
- A backup that is scheduled for a restore is no longer deleted by `backup.keep`.
- Backups keep extra worlds apart whose folders have the same name, and they include extra worlds
  that were unloaded since the start.
- After a crash, a world that was in the middle of a tick is no longer saved: it keeps its last
  save, together with all other worlds and the players. Before, with `parallel-dimensions = false`
  its animals, item frames and dropped items could be missing. The console names what is not saved.
- A world copied to another server with an unfinished `hybrid/transfer.redo` no longer changes
  the other worlds of that server: the start stops with an explanation. The same happens once for
  a server with extra worlds that was killed on an older version: the message names the file to
  copy.
- A world folder with symbolic links is refused before anything is written into it.
- Broken data packs are reported instead of stopping the server: very long chains of density
  functions or advancements, and flat worlds with layers above the height limit.
- A chest boat or mount whose chunk unloads while exactly one player rides it no longer disappears.
- Creating a world (for example with Multiverse) no longer stops the server while a slow disk writes
  its files. If the power fails in that moment, the next start creates what is missing again.
- `save-all` and backups wait up to ten seconds while a player or an entity is on its way between two
  worlds, instead of failing at once.
- Loot chests with a treasure map, cartographers and fed dolphins no longer stop the server while a
  structure is searched: such a chest opens a moment later, once the search is done. The structures
  are the same as before. `in-background = false` under `[performance.structure-searches]` searches
  like Vanilla, which the profile `vanilla` does.
- `/data get entity <player>` also shows `Dimension`, `Paper.SpawnReason` and `Paper.Origin`, like
  Paper.
- Each world can have its own game rules, weather, time and difficulty, like on Paper. The new
  option `separate-values` under `[worlds]` in `hybrid.toml` decides: with `"auto"` (default)
  all worlds share them as in Vanilla, and as soon as there are Java plugins in `plugins/` each
  world has its own. `true` or `false` always win. `separate-time = false` keeps the time shared.
  - **Servers with Java plugins switch with this update.** Each world starts with the values the
    server used until now, so nothing changes at first.
  - After that `/gamerule`, `/weather`, `/time`, `/difficulty` and `/setworldspawn` change only the
    world they run in. In the console that is the main world. For another world write
    `execute in minecraft:the_nether run gamerule keep_inventory true`.
  - The world a player dies in decides whether the inventory is kept.
  - A server that comes from Paper with Java plugins keeps the values of each world.
  - More in [Worlds](docs/worlds.md#game-rules-weather-time-and-difficulty).

### Plugins

- The commands of a WebAssembly plugin work as soon as it is loaded with `/wasm grant`,
  `/wasm approve` or `/wasm reload`, also in the suggestions of players who are online, without a
  restart.
- Choose plugins your server must not run without, for example your land protection:
  `required = ["WorldGuard"]` under `[plugins]` in `hybrid.toml`, for native, WebAssembly and Java
  plugins. While one of them is missing, crashed or disabled, only operators can join; the console
  says which one and why, and everyone can join again as soon as it runs. Players who are online
  stay. Without the setting nothing changes. More in
  [Plugins](docs/plugins.md#required-plugins).
- **Changed for native plugins:** a panic in an event handler no longer switches the plugin off until
  the next restart. The plugin stays enabled, and the action the event is about is cancelled, so a
  protection plugin with a bug keeps protecting. An error a handler returns changes nothing, as
  before. The exceptions are in [Events](docs/plugins-events.md#when-a-handler-panics).
- Bundles the WebAssembly plugin layer 0.1.2.
- Plugins read the plain address a player connected to again: Minecraft 26.4 clients append what
  the player typed when it leads to another address (`localhost?_o=127.0.0.1%3A25565`), and that
  no longer shows in `virtual_host` and the `hostname` of the login and server list ping events.
  The new `handshake_host` has the address as the client sent it (plugin ABI `hybrid.events`
  1.46, `hybrid.players` 1.23).
- What piglins, allays and horses with a chest carry is part of their death's drops: plugins see
  it in the drops event and can change or clear it, and it no longer drops beside the event.
- Bukkit plugins read and change the inventory of pillagers and piglins, as on Paper. Prism logs
  their deaths again instead of showing an error.
- `mob.inventory.<n>` reaches a piglin's inventory, in `/item` and for plugins, as in Vanilla. A
  piglin drops its inventory only while the `mob_drops` game rule is on.
- When a player leaves with a menu open, plugins get the close event of that menu, before the quit
  event, as on Paper. What the plugin changes in the player's inventory there is saved.
- Plugins that listen to structures being generated (`AsyncStructureGenerateEvent`,
  `AsyncStructureSpawnEvent`), chunk generators and populators can always ask the worlds for blocks,
  players and entities. Before, such a call sometimes failed while the server waited for the chunk.
- Plugins can read and write the persistent data of a player or an entity on their own threads. The
  server refused every key there, so HuskSync could not save a player who had such data.
- Tab list plugins such as TAB show the names and prefixes they set to players who just joined, and
  keep them up to date: a joining player gets the tab list after the plugins' join event, like on
  Paper. Before, plugins often did not see the entries go out and left the plain names there.
- An entity a plugin teleports keeps the yaw it was given (180 stays 180 instead of -180), and an
  item frame keeps the sign of a stored item rotation, like in Vanilla.
- Plugins can offer a player resource packs while it connects: the client loads them before the
  player is in the world, like with Paper's `AsyncPlayerConnectionConfigureEvent`
  (`event::PlayerConfigure`, plugin ABI `hybrid.events` 1.44). The server waits for the client's
  answer with a time limit and disconnects players who decline a required pack.
- Plugins read the server's Minecraft version and software (`server::version`), the message of the
  day as it is now, also after another plugin changed it (`server::motd`), and a player's display
  name and player list name (`Player::display_name`, `Player::list_name`), from any thread. The
  Rust SDK also sets the display name (`Player::set_display_name`). Plugin ABI `hybrid.server`
  1.11, `hybrid.players` 1.24.
- Plugins can show how much memory and CPU the server uses, for example in the tab list: the memory
  and its limit, the cores in use and the cores it may use (`server::resources`). This works on
  Linux, Windows and macOS. More in
  [Tick times, memory and CPU use](docs/plugins-items.md#tick-times-memory-and-cpu-use). Plugin ABI
  `hybrid.server` 1.12.
- Native and WebAssembly plugins can schedule tasks on any entity: a task on a mob, display or
  item runs in the world the entity is in, also after a portal, and ends when the entity is gone.
  Before, only players worked and every other entity was "not found".
- Rust SDK: `vehicle()` and `target()` answer `None` for an entity that rides or targets nothing
  instead of the error "not found" (rebuild the plugin with the new SDK).
- Flying through blocks works with Axiom (No Clip): a plugin that lets a failed move through
  (`PlayerFailMoveEvent`) can read the player and its world in the event. Before, it failed with
  "the context does not own the subject" and the player was set back at the wall.
- `PlayerFailMoveEvent` has Paper's reasons `CLIPPED_INTO_BLOCK` and `MOVED_INTO_UNLOADED_CHUNK`
  and the player's yaw and pitch (`fail_move_flag`, plugin ABI `hybrid.events` 1.47). Moves
  that only end in a block no longer log "moved wrongly", like on Paper.
- Plugins can choose where a player respawns, also in another world, before anybody sees the
  player and before the client gets the place: after a death and out of the End
  (`PLAYER_RESPAWN_LOCATION`, plugin ABI events 1.45).
- Plugins can set up an extra world before its first chunk: spawn limits and flags, distances and
  the border (`event::WorldInit`, plugin ABI `hybrid.events` 1.47). Bukkit plugins can set
  everything in `WorldInitEvent` as on Paper, also for worlds with their own generator; before,
  calls like `World.setSpawnLimit` failed there.
- Plugins hear of more: the armour a joining player wears, the lock
  of a container before it opens (also when a plugin opens it), the results of a crafter's menu,
  what hopper minecarts search, every removed beacon, and the cause of entities removed by `/kill`.
- **Changed for native plugins:** `ShootBowEvent.force` is a bow's draw from 0 to 1, as documented
  and as on Paper. Before, it was the arrow's speed: 0 to 3 for a player, 1.6 for a skeleton. A
  plugin that worked around it (a full draw at 3.0, or a division by 3) has to drop that; one that
  runs on older servers too asks for the version of `hybrid.events` (the draw since 1.48). A
  crossbow still reports its projectile's speed. `EntityShootBowEvent.getForce` of Bukkit plugins
  is right on every server with the next Open Bukkit Layer.
- `ShootBowEvent.consumable` of a player's bow is the one arrow that is shot, not the whole stack.
- `VehicleDamageEvent.damage` has the damage of the hit also when the vehicle breaks
  (`VEHICLE_DESTROY`); it was 0 (`hybrid.events` 1.48).
- Plugins can cancel a death, like on Paper: `PLAYER_DEATH` is cancellable, and the new
  `ENTITY_DYING` asks about mobs, armor stands and the ender dragon before anything of the death
  happens. Who lives on keeps every item, the level and the experience, with the health the plugin
  sets. Both events have the drops, the experience and the death sound to change; a player's also
  the level and experience after the respawn, apart from the inventory, and the text of the death
  screen (plugin ABI `hybrid.events` 1.50). Bukkit plugins get this with the next Open Bukkit
  Layer.
- Plugins are asked before a player or mob loads a crossbow (`ENTITY_LOAD_CROSSBOW`, plugin ABI
  `hybrid.events` 1.52): they can cancel it, or let it cost no arrow or rocket. Bukkit plugins get
  `EntityLoadCrossbowEvent` with the next Open Bukkit Layer.
- Plugins can stop players and villagers from filling a composter, and villagers from taking its bone
  meal, like on Paper: `COMPOST_ITEM` and `ENTITY_CHANGE_BLOCK` come for them too, and
  `CompostEvent.levels` has by how many levels the item raises it (`hybrid.events` 1.52).
- What a plugin writes into the inventory of a dying piglin or allay in the death event no longer
  ends in an error line in the console.
- Plugins can read, change and replace the projectile of a bow or crossbow while it is shot: it is
  there during `ShootBowEvent`, what they write flies, and another entity's UUID in
  `ShootBowEvent.projectile` takes its place (`hybrid.events` 1.49). A projectile removed there,
  or whose launch is cancelled, ends a crossbow's volley and costs the weapon no durability.
- **Changed for plugins:** a cancelled `ShootBowEvent` (`EntityShootBowEvent`) uses up the arrow, or
  what the crossbow had loaded, as on Paper. Before, it stayed, so a plugin that cancels the shot
  and gives the arrow back made one too many. The weapon still does not wear.
- `VehicleDamageEvent.direct` names the entity that hit a boat or minecart: the arrow of a shot,
  while `attacker` stays the shooter (`hybrid.events` 1.49).
- Plugins can read and write the biome of every block of a section, replace the data of block
  entities and entities instead of merging into it, and set blocks with Vanilla's own update flags
  (plugin ABI `hybrid.chunks` 1.5, `hybrid.blocks` 1.15, `hybrid.entities` 1.25).
- Plugins that place thousands of chests or other block entities in one tick no longer hold the
  server up when the changes go to the players, and they read a chunk's light much faster.
- Plugins learn why the server closed a menu: another menu opens, the block is gone or out of
  reach, the player dies, changes the world or leaves (`menu_flag`, plugin ABI events 1.48). A
  dead player's menu closes at once for them instead of at the respawn.
- The damage of a TNT explosion names the TNT that exploded (`EntityDamageEvent.direct`), as on
  Paper: it leaves the world only after its damage and its blocks.
- What plugins change in more item events counts, as on Paper: the enchantments, the item and the
  level cost of `EnchantItem`, the stack a hopper or dropper moves (`ItemMove`), and what a drag
  leaves on the cursor (`InventoryDrag`, which now also names the resulting stacks). A drag over a
  single slot is a click for plugins, as in Vanilla (plugin ABI `hybrid.events` 1.53).
- Plugins see with one call which slots of a player's inventory changed (`player_stamps`, plugin
  ABI `hybrid.inventories` 1.9), and the item a player drops through a plugin may be another one
  than in the slot (`hybrid.entities` 1.26).
- Plugins no longer hear of hits on a player that do nothing because the last one was just as
  strong and less than half a second ago (a player in a wall or in lava: every tick).
- What a plugin sets on a player stays after a death, like on Paper: invulnerable, silent, the
  maximum air and the maximum of the ticks without damage.
- The items of a block drop event are entities a plugin can change and remove before they join the
  world (`BlockDropEvent::entities`, plugin ABI events 1.48).
- A listener reaches every world also when a plugin's own call into another world caused its event,
  such as an entity removed there or a chunk loaded. Its calls into the remaining worlds failed
  until now, also after a `/kill` that hit entities of another world and during a save.
- Plugins write large items back as they read them: the server takes item, entity and block entity
  data and persistent values of any length.
- World generators can name the settings their density functions depend on: the server then keeps
  the stronghold positions it searched with them for the next start (plugin ABI 1.14).
- WebAssembly plugins ask for approval for everything that is not plainly part of the game: each
  function of the plugin API now needs it until it was looked at and found harmless. New
  capabilities: running commands as another sender and writing commands into command blocks, signs
  and other data (`commands.run`), seeing or refusing the commands others type (`commands.watch`),
  permission nodes that are not their own (`commands.permissions`), the command storage
  (`commands.storage`), messages to a proxy (`network.proxy`), ban lists and the whitelist
  (`server.lists`), the player limit and maintenance (`server.settings`), backups and pregeneration
  (`server.jobs`), being the economy, groups or protection of other plugins (`services.provide`),
  removing chunks (`trim.manage`) and players' addresses, cookies and saved data
  (`players.addresses`, `players.cookies`, `players.offline`, `players.storage`). Installed plugins
  keep running and lose no data. Those that use `run`, `grant`, `register_permission`, the command
  events or one of the others need your approval once: the console names the plugin, the capability
  and the command, `/wasm grant <plugin> <capability>`.
- What a WebAssembly plugin may use is limited in more places: waiting and time in the server
  count towards its deadlines, tables count towards its memory, and the server keeps only so many
  item stacks, tasks, commands and loaded chunks for it. It does not read secret settings.
- The ids `native`, `lang`, `data`, `assets` and the device names of Windows (`con`, `nul`, ...)
  are reserved for hosted plugins, and a plugin folder with two different libraries for the same
  platform is refused with a message that names both.
- Players and mobs a plugin hides are gone for the viewer at once and everywhere, as on Paper: the
  client gets nothing more about them, not even in the tick they are hidden. Hidden players also
  no longer show in the locator bar, in `/list` or in the names suggested while typing.
- **Changed for native plugins:** a hide ends when the hidden player quits, and for other entities
  when they leave their world, as on Paper. Hide a player again when it joins; in the join event
  this is early enough, nobody has it in the tab list before (plugin ABI `hybrid.players` 1.25).
- A plugin that cancels `PlayerDropItemEvent` keeps the item from falling in every case, as on
  Paper: it goes back to the hand or the inventory. The event now also comes for what no longer fits
  the inventory (closing a crafting table, `/give`, advancement rewards, filled buckets).
- Plugins can cancel more block changes made by players, projectiles and vehicles, as on Paper, for
  example trampled turtle eggs, broken chorus flowers and decorated pots, candles and campfires lit
  or put out, dripleaves, cakes and composters. Protection plugins now cover them.
- `EntityPickupItemEvent` says how many items stay on the ground for villagers, foxes and piglins.
  It was always 0.

### Bedrock

- Each Bedrock connection has fixed limits for memory, streams, resends and inventory clicks,
  smaller before the login than after it. Players on slow or lossy links stay connected.
- `bedrock.lan-discovery`: players whose connection offer names no Xbox Live identity always get
  the offline UUID of their name, as the option describes. Off by default.

### Tunnel

- The address of a player who comes through the tunnel cannot be forged on the way: the relay signs
  it, and the server refuses a connection whose signature is missing or wrong. This works by itself
  as soon as the relay is up to date too. With an older relay everything stays as it was.

### Logs and names

- A warning that a player's client causes again and again, for example "Player moved too quickly!",
  is in the log at most once per second and player; the next line says how often it came.
- Old logs can be deleted by themselves: `keep-days` under `[logging]` in `hybrid.toml` is the
  number of days `logs/<date>-<n>.log.gz` are kept. Without it all of them stay, as before.
- With `online-mode=false`, nobody can join under the name of a player who is online, whatever the
  case: `steve` is refused while `Steve` plays. `security.unique-offline-names = false` turns this
  off; the `vanilla` and `spigot` profiles let both play, like Vanilla and Paper.
- The console shows the chat message of a completed advancement ("Steve has made the advancement
  [Diamonds!]"), as on Paper.

### Fixes

- A restart that keeps the players connected (`restart.keep-players`) no longer disconnects everyone
  when the connection of one player cannot be taken over. Only that player has to join again, and
  the console says who it was and why.
- `/plugins` shows operators of level 3 and above why a plugin failed. Everyone else sees that it
  failed.
- Frostbites no longer spawn on Peaceful, and those already there disappear, as in Vanilla.
- Anti-Xray (`anticheat.anti-xray`, off by default) also hides covered blocks close to a player: a
  client that clicks, digs or picks a block with no open side gets no answer about it. Blocks a
  player can see, and those around a mined block, are sent as before.
- A block whose digging was stopped too early breaks a moment later only if the player could still
  dig it then: in reach, inside the world border and outside the spawn protection. A dig no longer
  goes on in another world. The new rule `anticheat.digging.delayed-break-check` is on in every
  profile but `vanilla`, which keeps Vanilla's behaviour.
- Plugins get `EntityPickupItemEvent` when an allay picks up an item, with the amount that does not
  fit, as on Paper. They can cancel it, or change or remove the item; no item is lost or doubled.
- Allays and piglins put items they pick up onto a stack they already carry, as in Vanilla. Before,
  they did so only when both stacks had the same size: an allay soon collected nothing more, and a
  piglin filled its inventory with small stacks.
- Plugins see the connection of a player close right after its quit, before another player logs in or
  quits (`PLAYER_CONNECTION_CLOSE`, Paper's `PlayerConnectionCloseEvent`). It came at the end of the
  tick.
- Delayed and repeating tasks of plugins go on while an empty server is paused
  (`pause-when-empty-seconds`), like on Paper: a plugin's backup, restart or save timer no longer
  stands still until a player joins. Tasks on a world or an entity still wait for it.
- An experience orb summoned without a `Value` gives no experience, like in Vanilla (it gave 1).
- On servers with Java plugins a player takes no damage after a change of world until its client has
  loaded the new world, at most 60 ticks, like on Paper. Before, the protection ended with the
  teleport, so a player a plugin sent into another world could be hurt while still loading. Without
  Java plugins it stays as in Vanilla.
- Animals, minecarts, boats and items that enter a Nether portal stay in their world when no portal
  can be built on the other side, for example because a protection plugin forbids it. They keep
  their contents, passengers and leads. Until now they disappeared.
- Plugins that read players of several worlds from their own threads, such as TAB, no longer get
  such a read refused now and then. The server took a world that a plugin thread was done with for
  one that thread still held up, and logged "a call … was refused (reason=cycle…)".
- Plugins and the game find the real surface in worlds made by generator plugins such as SoulGen:
  plants, leaves and other blocks a plugin writes while a chunk is generated count in the
  heightmaps again, and Vanilla's own trees and plants placed afterwards stand on the ground a
  plugin shaped. Chunks saved with wrong heightmaps are corrected when they are loaded, as long
  as the world still uses the plugin.
- Mobs and container contents a generator plugin adds to a chunk no longer disappear or change
  back when the chunk next to it is generated.
- A player killed by a mace smash is no longer reported as shot: the death message is the one of
  the mace, Projectile Protection no longer weakens the smash, and the advancement
  "Over-Overkill" can be earned.
- Mobs that hold a mace smash with it when they fall on their target, as in Vanilla.
- The difficulty also scales the damage of a breeze's wind charge and of a witch's potions to
  players. Fireballs and wither skulls without an owner give the right death message.
- Tamed wolves no longer attack what must not anger them (a ramming goat, a hot sulfur cube), and
  a falling block or an arrow without a shooter no longer counts as the player's attacker.
- Zombies and other mobs swing their arm when they hit in melee, as in Vanilla.
- `/damage` on a player with `by` names the attacker in the death message and tilts the player's
  view away from it.
- Unloading or deleting a world no longer stops every world for a second (since 0.1.0-beta.36).
- Item names and lore whose hover texts show further items are read once, with one limit for the
  whole item, and packets count against the rate limits before they are read.
- Players on a slow connection are no longer set back when they get into a boat, a minecart or onto
  a mount: like in Vanilla, the vehicle places them.
- An item's `max_stack_size` is always 1 to 99 as in Vanilla, also inside containers and bundles.
  Items saved with another value get the nearest one when they are loaded.
- Unloading a world without saving works on the first try: `/mv delete` right after `/mv create`
  was often refused with "Bukkit failed to unload world" while chunks of the world were still
  being written.
- A world opens again right after it was unloaded, also while a plugin starts another program.
  Before, this rarely failed because the world folder still counted as in use.
- Worlds keep their UUID when a server moves from Paper to Hybrid and back, so plugins that
  remember places by world UUID (`World.getUID`) find them again. A server that already ran on
  Hybrid keeps the UUIDs its plugins know, see [World UUIDs](docs/migration.md#world-uuids).
- A Nether or End world that a Bukkit plugin creates with the flat world type
  (`/mv create <name> nether -t flat`) gets normal Nether or End terrain, like on Paper; before, it
  was flat. Worlds created before stay flat, also in new chunks.
- The log of the first start in a Paper folder no longer says that the dimensions of data packs
  Multiverse knows are missing: the server loads them itself.
- Plugins can tell whether a world is flat (`world_flag::FLAT` in `WorldInfo`, plugin ABI
  `hybrid.worlds` 1.21).
- Players whose Minecraft 26.4 client resolves the typed address to another one reach the proxy's
  forced hosts again, and a transfer to the address they joined with (a tunnel moving to another
  relay, moving a server out) works for them.
- A restart that keeps players no longer loses them when one of them joined with a very long
  address.
- Mobs of structures in newly generated chunks start like in Vanilla: cats and other animals get
  their variants, piglins, drowned and illagers their equipment and enchantments, and all of them
  their attributes, the same for the same seed. Existing chunks do not change.
- A chunk that was saved before its generation finished keeps all its mobs when it is completed
  later.
- Players whose respawn anchor in the Nether is gone respawn in the overworld again, not at the
  Nether's own spawn.
- `Player.loadData` of Bukkit plugins no longer teleports the player to the saved position; it
  behaves like on Paper.
- The search for strongholds no longer holds up the server: chunks wait only for a stronghold
  right next to them, `/locate` and eyes of ender never wait for a slow world generator plugin,
  and stopping the server ends the search and keeps what it found so far.
- Bots and tools that join with an older Minecraft version (1.20.5 to 26.3) and do not have its
  built-in data get every registry entry complete, as from a server of their version. Before,
  enchantments, and up to 1.21.4 also armour trims, came by name only and some bots crashed.
- Players on 1.20 and 1.20.1 get the server's resource pack, right after they join. They were
  counted as having loaded it without ever getting it.
- Picking up an item into an empty main hand resets the attack strength in the same tick, as in
  Vanilla: the next hit did slightly too little damage before.
- A mob that leaves the world while it moves (a silverfish going into stone, a bee entering its
  hive) still pushes the mobs around it in that tick, as in Vanilla.
- Data packs can change what a frog's kill of a magma cube drops: the froglight comes from the
  loot table, as in Vanilla. Loot tables can check everything about the attacker of a damage
  source. With `mob_drops` off no froglight drops, and plugins find it in the drops of the death event.
- Lava cauldrons and cacti destroy minecarts and boats, as in Vanilla, so minecart unloaders with a
  lava cauldron no longer jam. Before, both only stopped them.
- Burning minecarts, boats, arrows and experience orbs go out in water cauldrons and powder snow and
  use up a level or melt the snow, boats get stuck in cobwebs and powder snow, and lava hisses when
  it burns a minecart or boat, all as in Vanilla. A burning experience orb keeps burning when its
  chunk is saved and loaded.
- With extra worlds the weather no longer changes faster than it should.
- A server folder that goes back to Paper keeps its game time, and one that comes from Paper keeps
  the difficulty it had there. Vanilla finds the world's seed and generator again when a folder that
  was used on Paper goes to Vanilla.
- A player who had to wait at a Nether portal until the other side was generated is no longer sent
  back a few seconds after arriving when they stay in the portal.
- RCON clients and the control socket get the answers of plugin commands, for example `/list` of
  EssentialsX. Before, they appeared only in the server console. As on Paper, output a plugin sends
  after its command ended is not sent. Native plugins: `Invocation::reply` answers over RCON too;
  the plugin ABI has `answer`, `hold_answer` and `release_answer` in `hybrid.commands` 1.9.

## 0.1.0-beta.36

### Known issue

- In worlds with a generator plugin such as SoulGen, `/locate` for strongholds can make the
  server hang while it still searches for them. Set `max-tick-time=600000` in
  `server.properties` to keep it from stopping itself. The fix comes with the next beta.

### Plugins

- Bundles the Open Bukkit Layer 0.1.49 and the WebAssembly plugin layer 0.1.1.
- `plugins.wasm.auto-setup` installs the WebAssembly plugin layer by itself, like the Open
  Bukkit Layer.
- Native and WebAssembly plugins can ship language files (`lang/<locale>.json`) or register
  translations: the server shows their own text keys to each player in the player's language,
  like Paper does for plugin translations (plugin ABI `hybrid.translations` 1.0).
- A menu that opens reports the items the player already carries to plugins
  (`PlayerInventorySlotChangeEvent`), like on Paper.
- Plugins can play audio to the players of the voice chat: from a point, an entity or only to
  chosen players, as Opus or PCM, with volume categories players set in their voice chat
  (`hybrid.audio` 1.0, served by the voice chat plugin).
- Plugins can change the world from every event, from other worlds, from asynchronous tasks
  and from their own threads wherever Paper allows it, instead of failing with "not allowed
  from this thread or task". Changes from events that fire while a world ticks take effect
  right after the current step; where Paper refuses a call off the main thread, Hybrid
  refuses it the same way. Worlds still tick in parallel.
- After the server stops, plugins get "not found" for worlds and players and empty lists,
  like on Paper.
- World generators can wrap the server's own density functions instead of replacing them:
  a plugin density function gets the values of the function it replaces and can carve, fill
  or scale the built-in caves without recomputing them (plugin ABI 1.13).
- World generators can shape the aquifers with their own density functions: where caves fill
  with water or lava, how high and behind which barriers (plugin ABI 1.13).
- World generators see the structure pieces of a chunk already in the terrain steps, so caves
  and riverbeds they shape there can keep clear of villages, trial chambers and ancient cities
  (plugin ABI 1.13).
- World generators can make the server's caves and ravines carvers start more or less often,
  everywhere or per region (plugin ABI 1.13).
- Plugins can answer HTTP requests on the game port, as Paper plugins do that serve their
  resource pack there (`hybrid.network` 1.5). Without such a plugin the game port behaves as
  before and does not wait for a connection's first bytes.
- Packet listeners can name bytes a packet must contain (`hybrid.network` 1.6): the server
  only calls them for those packets, so listeners on frequent packets such as entity data cost
  nothing for the others.
- The voice chat plugin also works for players with the Plasmo Voice mod, next to Simple Voice
  Chat: players of both mods hear each other.
- Bukkit plugins made for Simple Voice Chat's plugin API, such as custom music discs, play
  through the server's own voice chat plugin.
- Plugins can place players without a client, as bot plugins do (`hybrid.fakeplayers` 1.1).
  Bukkit bot plugins spawn, move, hurt and remove their bots as on Paper.
- Bukkit plugins that use spark's API without the spark plugin load, and get the server's own
  TPS, MSPT and CPU figures. The spark plugin's profiler can stop and open its results again.
- Plugins can read the outline shape of a block (plugin ABI blocks 1.14).
- Plugins can read the server's tick windows (TPS, mean, median, percentiles, minimum and
  maximum of the last ticks), the figures `/tps` and `/mspt` show.
- Plugins can read other worlds, network-thread data such as which players see an entity, and
  players travelling through a portal from inside events, where Paper answers too.
- Plugins can read which players see an entity from network threads, so emote plugins
  reach the other players again.
- Plugins can change entities while they load, and read villager trades when a villager dies.
- Age lock and breeding answer for every ageable entity as on Paper.
- Sit plugins seat players by right-click as on Paper; anti-cheat plugins no longer set
  players back on every move after joining; login plugins see one address per connection.
- Command blocks, trade results and portals fire their Bukkit events, and stuck arrows fire
  ArrowBodyCountChangeEvent.
- Plugins can open container entity and mount menus, also across worlds; mount chest slots
  are numbered from 500 as in `/item`.
- Damage events report the armor, resistance and absorption reductions they apply, and event
  subscriptions without a Bukkit listener cost nothing.
- Containers keep the items stored next to a loot table, as on Paper.

### Gameplay

- Pushed and moving mobs, players and vehicles keep Vanilla's vertical motion exactly.
- Thrown items falling onto powder snow land on it as in Vanilla, and items land and touch
  blocks before they merge or age out.
- Blocks that slow players down also slow a client-moved player's motion on the server, and
  ender pearls spawn endermites only while `spawn_mobs` is on, as in Vanilla.

### Bedrock and older clients

- Send each Minecraft version its own resource pack, or none: add the versions to
  `multiversion-resource-packs.toml` next to `hybrid.toml`. All other players keep getting the
  pack from `server.properties`. It also works behind the Hybrid proxy once both are updated.
- Bedrock players see sitting, variant and collar of tamed pets, and consoles list the server
  under LAN games.
- Older clients get data-pack and plugin registry entries translated to their version.
- Clients before 26.2 see beds again instead of an invisible outline.
- `multiversion-blocks.toml` next to `hybrid.toml` lets server owners choose the stand-in
  block older clients see for single blocks; `/hybrid multiversion blocks` shows them.
- Bedrock players see the attack cooldown in the action bar (`bedrock.attack-indicator` picks the
  action bar, a title or nothing), and Bedrock recipes accept planks, coal, wool and similar
  alternatives, also from the creative inventory.
- Bedrock: sprinting makes players faster and keeps the wider view, also with Speed,
  after a sprint hit and while swimming.
- Bedrock: blocks show cracks while they are mined, by the player or by others, at the speed
  they really break.
- Bedrock: beds that are already in the world have their real colour. Food put on a campfire and
  other changes to banners, heads, decorated pots, beacons and spawners show at once, also when
  the block was there before the player came.
- Bedrock: wolves no longer shake all the time while it rains; they shake the water off once
  they are out of the rain, as Java players see it.
- Bedrock: iron golems hold out their poppy to villagers. Bedrock players also see and hear
  more of what Java players do: ravagers stunned and roaring, the warden's sonic boom and
  tendrils, primed TNT minecarts, guardian beams, spear charge hits, ocelots that start to
  trust, dolphins that show the way and mobs that drown. A fishing rod pulls a hooked Bedrock
  player, and a ravager's roar pushes them away.
- Bedrock: Java players without a skin of their own show the default skin Java players see,
  instead of a plain figure. Skins that plugins set reach Bedrock players reliably: at the join,
  for NPCs that leave the player list, and for the Bedrock player's own figure.
- Bedrock: wardens emerge from the ground, sniff, roar and dig back in, as Java players see it.
- Bedrock: armadillos roll up, peek out and unroll, as Java players see it. Bedrock players also
  see bees with nectar, the warm and cold cows, pigs, chickens and eggs, coral zombie nautiluses,
  the oxidation, flower and chest work of copper golems, creakings that freeze, sway and fall
  apart, and the block in a sulfur cube. Celebrating pillagers, charging ghasts, dancing allays
  and piglins safe from zombification no longer turn into babies for them.
- Bedrock: mobs have the right size, colour and pattern. Snow foxes are white, baby animals and
  rabbits are small (also with stopped growth), and tropical fish, which were invisible, appear
  in all their colours. Horses, llamas, axolotls, frogs, pandas, mooshrooms, goats, shulkers,
  slimes, phantoms, salmon and pufferfish look as in Java, too, as do charged creepers, angry
  wolves and bees, cracked iron golems and sheared snow golems. The warden's and ravager's poses
  now really show.
- Bedrock: a lit sulfur cube with TNT flashes and swells before it explodes, as Java players
  see it.
- Bedrock: mobs show their gestures. Camels sit down and dash, pandas sit, lie, roll, sneeze and
  eat, frogs croak, leap and catch with their tongue, sniffers sniff, search and dig, foxes stalk
  and get stuck in the snow, polar bears rear up, horses graze, turtles dig their nest, and
  parrots dance to a jukebox. Skeletons, pillagers and piglins raise their weapons, piglins admire
  gold, guardians aim their beam, breezes inhale and shoot, ravagers bite, the wither's heads
  look at their targets, and the ender dragon sits and has its death animation.
- Bedrock: holding the button is one use, as for Java players: a crossbow loads once and fires
  with the next click instead of while it loads, a plugin's menu no longer opens again and again,
  and a shield or an ender eye used with a click no longer stays in use.
- Bedrock: a menu a plugin opens for a click on a block or an entity without a container (the
  ground, a shop's villager) shows as a form. Before, nothing appeared.

### Worlds

- Players keep the right world when you move back to Paper: a player who had changed worlds on
  Hybrid could end up in the old world there.
- A Paper folder taken over with this version keeps new worlds in Anvil, so you can go back to
  Paper. If you took your folder over with an earlier version, or created worlds in Hybrid's
  own format: before you start Paper for the first time, set `world-format = "anvil"` and
  `convert-world = true` under `[storage]` in `hybrid.toml`, then start and stop Hybrid
  once.

### Fixes

- Data pack enchantments on a player's armour can check who attacked, as in Vanilla: protection
  and damage immunity that depend on the attacker or the arrow now work. Breach and other
  enchantments that weaken armour also count for mobs, bows, tridents and attacks between
  players, and post attack enchantments on a bow work.
- Data pack enchantments can check everything about an entity that Vanilla can: effects,
  equipment, team, vehicle, passengers, target, NBT, entity tags, slots, components and what
  players have done. Requirements can also name a predicate of the data pack by its id.
- A player whose box reaches a tiny bit into a full block may walk on as in Vanilla instead of
  being set back.
- Tree-felling and vein-mining plugins work again: `Block.getBreakSpeed` answers while a player
  mines (`BlockDamageEvent`, `BlockBreakEvent` and the events around them) instead of failing
  with "not loaded or not found", for the mining player and for everyone else.
- Players on older Minecraft versions see how custom items look: item models and tooltip
  styles of the server's resource pack and worn custom equipment (1.21.2 and newer), and
  textured player heads, banner and shield patterns, fireworks, loaded crossbows, decorated
  pots, lodestone compasses and hidden tooltip lines (1.20.5 and newer).
- Items a player on an older Minecraft version moves in the creative inventory keep these
  looks, and containers they move this way keep the right items inside.
- A Speed or Slowness effect that starts or ends while a player sprints no longer takes away
  the sprint speed (Java and Bedrock).
- Plugins reach the other worlds from events that a console command's `execute in`, a container
  menu of another world or a world created from a command fire, as on Paper: their listeners
  read and change the players and blocks of the other worlds instead of failing with "this
  thread holds the world in a use it cannot lend". During a click in a container menu of another
  world, the clicking player's own world stays out of reach.
- Plugins change blocks and block entities in `ChunkLoadEvent` and `ChunkPopulateEvent` at
  once, as on Paper: `BlockState.update` answers `true` there instead of failing.
- `World.getSpawnLocation` in `WorldInitEvent` of a world a plugin generates answers the
  spawn of the world's level data (the saved spawn, or 0, 0, 0 for a new world) as on Paper,
  instead of failing with "not loaded or not found".
- A paused empty server releases its memory again after a server-list ping (such as the
  leaving player's client) instead of keeping it for the whole pause, and with
  `huge-pages = "auto"` turns transparent huge pages off at the release time even while pings
  hold the release back, so an idle server's memory no longer grows to whole huge pages.
- Players who spawn or respawn at the world spawn of a Nether-like world (one with a ceiling)
  no longer land on a column whose highest block is a plant at the spawn height, and with the
  default game mode spectator they appear at the spawn point itself, as in Vanilla.
- The world is saved every 30 seconds (`storage.commit-interval`) also while players explore
  new terrain. Chunk generation held these saves up, in tests for more than a minute, so a
  crash lost more progress than intended and the next `save-all` took longer.
- Sculk sensors, shriekers and Wardens notice what they missed before, as in Vanilla: a wet
  wolf shaking itself, boats and minecarts that move or break, chest boats and chest minecarts
  that are opened and closed, foxes that eat or pick berries, frogs laying spawn, sulfur cubes
  swallowing a block, and vehicles, items and other objects removed with `/kill`.
- Arrows, tridents, thrown items and potions, fireballs, wither skulls, wind charges, llama
  spit, shulker bullets, firework rockets, eyes of ender and fishing bobbers splash when they
  fall into water, as in Vanilla: with sound, and sculk sensors hear it. Those that ignored
  flowing water and lava now drift with the current. The splash of dropped items follows the
  "Ambient/Environment" volume.
- Llama spit no longer vanishes as soon as it brushes a block; as in Vanilla it flies on until
  it hits something or no air is left around it.
- Opening the inventory of a chest boat while riding it angers nearby piglins, as in Vanilla.
- Foxes on their way to a berry bush look for a new path as often as in Vanilla, and the
  berries they pick drop at the bush or vine instead of at the fox.
- Mobs that change what they hold or wear do it like in Vanilla: strider saddles, wolf armor and
  a raid captain's banner play their equip sound the same way for everyone nearby, and sculk
  sensors notice piglins, villagers, wandering traders, witches, allays, copper golems, dolphins,
  foxes, pandas and sulfur cubes taking, using or giving away items.
- Foxes always drop the item in their mouth when they die, and keep the empty bottle or bowl
  after eating from one.
- Foxes eat like in Vanilla: they make the sounds of the food and get its effects (a golden
  apple's regeneration, the poison of a spider eye, the teleport of a chorus fruit) and are no
  longer healed by it.
- Plugins get `EntityPotionEffectEvent` for the effects of what foxes eat and wandering traders
  drink, and `EntityTeleportEvent` when a chorus fruit, a death protection item or a cat's
  morning gift teleports a mob; cancelled, it stays. Suspicious stew and ominous bottles name
  the cause `UNKNOWN`, as on Paper.
- An entity a plugin teleports stops, as on Paper, unless the plugin asks to keep its velocity.
  Vehicles take their passengers along, and entities other than players also reach other worlds.
- An entity that changes worlds through a portal, `/tp` or a plugin no longer counts as a new
  spawn. A plugin that blocks spawns there made the entity disappear.
- Saving farms with many animals no longer makes single ticks take several milliseconds longer.
- Players who change worlds stay in their old world until the new one has loaded their
  destination, then switch in one step. Plugins reach them all the time, and a cancelled or
  failed change leaves them where they are.
- Tab list plugins keep updating prefixes, order, header and groups after players leave and
  join again.
- Plugins that sync player data between servers can save and apply the plugin data stored on
  players again.
- Anti-cheat plugins that run next to a packet plugin no longer see the packets of a client in
  a burst after a slow tick, so they no longer flag normal movement for it.
- Sit plugins seat players at the right height on snow and other thin blocks, and on other
  players when you click them.
- Chest and hopper minecarts and chest boats drop their contents when `/kill` or a plugin
  removes them. Until now the items were lost.
- Players get off a vehicle or seat that a plugin or `/kill` removes at the place Vanilla
  chooses, instead of staying at the height of the seat.
- Menus that a plugin opens or closes directly in a click event (a click in the air, on a block
  or on an entity such as an NPC) appear. Until now only menus opened a tick later did.
- Items on the cursor stay correct with plugin menus: opening and closing the menus of certain
  plugins no longer changes the number of items a player holds there.
- `Player.isCollidable` works in move events.
- Creating a world with a plugin generator (such as a plot plugin's world setup) no longer
  hangs and crashes the server, and an emergency save after a hang still writes `level.dat`.
- Joining players and teleports into plugin worlds (world managers, random teleport) no longer have
  their permission checks refused with "reentrant", so anti-cheat plugins no longer flag them.
- A plugin waiting on the server thread for its own threads (such as a tab list plugin's reload) no
  longer stalls the server while those threads read players, also in the Nether and End.
- Chunk loads and biome searches from plugin threads no longer hold their world while the chunk
  generates; the world keeps ticking as on Paper.
- Event handlers can change entity properties that need the whole world (view distance, a
  piglin's dance, a sniffer's state) instead of failing, and `setKiller` in a death event
  gives the kill credit as on Paper.
- Item durability events of attacking players, the launch event of summoned projectiles and
  the `HIT` removal cause of projectiles that hit fire as on Paper; a respawning player gets
  one command tree.
- A Nether created at runtime puts its spawn below the bedrock roof, and travel into
  plugin-created Nether and End worlds counts for advancements.
- Custom boss bars are saved as in Vanilla, and a new world no longer warns about a missing
  `level.dat`.
- Long waits under load log at debug level and warn only after 10 seconds, as Paper's
  watchdog does.
- Mobs that a plugin spawns while a block is placed can be read, teleported and mounted in the
  same event handler, so mob-catching plugins place a mob once and use up the item.
- A falling block that lands sends its packets only to the players tracking it, as in Vanilla.
- Nether portals light, End gateways lead out and pearls count in plugin-created normal and
  nether worlds, decided by the world's environment as on Paper.

## 0.1.0-beta.35

### Minecraft 26.4.1

- Hybrid now runs Minecraft 26.4.1. Clients on 26.4 can still join.

### Worlds

- Saving a chunk before it starts ticking now preserves scheduled block and fluid updates.
  This fixes cases where water stopped flowing over open air.
- Save commands and backups now report failures when the server cannot write `level.dat`
  or save chunks. Pending chunk writes remain queued for retry.
- If the server cannot read a chunk needed for a player to join, it now disconnects the
  player with a clear error and leaves the affected world and player data intact.

### Plugins

- Bundles the Open Bukkit Layer 0.1.46.
- Scheduled plugin tasks can access player inventories across worlds.
  Asynchronous tasks can now read the latest item stack after a player joins.
  After a player reconnects, plugins can no longer use old inventory references to read
  or change items in the new session.
  Plugins can now distinguish empty slots from read failures in player inventories and ender
  chests.
- During player actions, plugins can update other players' inventories and teleport them
  even when they are in another world.
- Plugins can inspect the original slot contents before allowing a Creative mode inventory
  change or item drop.
- When a player picks a block or entity, plugins can update the player's inventory, including
  the personal crafting grid and the item on the cursor.
- Plugins can see who is viewing either half of a double chest during open and close events.
- Custom trades retain their use counts when a player closes the trading window.
- When a plugin makes a player drop an item, the server now removes it from the original slot
  and spawns it in the world in one operation, including during right-click events.
- Fixed cross-world teleports initiated by plugins and block reads during physics events.
- Tab completion works again for plugin commands. Plugins can use the sender's location
  and suggest only players the sender can see.
- Breaking a custom block now gives the drops and experience specified by plugins without
  also dropping the underlying block, such as a note block.
- Plugins can change player attributes while mining and check respawn locations during
  interactions and block breaks. They can also set or clear another player's respawn point
  during gameplay events.
- Changing base damage in a plugin no longer counts it twice when recalculating damage.
  Plugins can remove entities during mob death events without losing kill credit.
- Plugins can read current player data during disconnects and game mode changes, and check
  view and simulation distances when players take damage or die.
- Plugins can update health, hunger and experience during movement, interaction and block
  break events. Local teleports and status effects take effect immediately during movement
  and right-click events.
- Plugins can equip mobs before they appear, write persistent data during spawn events,
  read it during removal and inspect entity attributes at death.
- Plugins can make item displays glow when a mob takes damage in the same world.
  Clearing a plugin's glow setting no longer removes a potion's glow.
- Plugins can spawn temporary projectiles that disappear when the world reloads.
- Native plugins can read and write every packet as named values that stay the same across
  Minecraft versions, and the Rust SDK builds the common packets (chat, titles, entity data,
  equipment, spawns, teleports, block updates, container slots, player list, scores).
- World editing plugins now load server biomes at startup and paste them at the selected
  height. Copying, cutting, pasting and undoing edits preserve chest contents.
  Cutting and pasting a selection now preserves armor stands and their equipment, even
  after reloading a newly saved clipboard.
- Editing one line of a sign preserves the text and formatting on the other lines.
- Chests opened by plugins now show their default titles in the player's language.
  Custom names stay unchanged.
- The Java plugin layer now releases unused buffers and clears idle caches to reduce memory use.
- Plugins see world spawn changes immediately during gameplay events. Extra worlds retain
  their updated spawn points after a restart.
- Chunks kept loaded by plugins now have their entities and block entities ready when the
  world opens. Invalid terrain generators are reported before the world opens.
- World generators written with the Rust plugin SDK can have villages, monuments and other
  structures follow their own biomes, and can add entities and block entities while
  populating chunks.
- The distant terrain plugin now generates far-away terrain nobody has explored yet when a
  player's Distant Horizons mod asks for it, in the background after the chunks players need
  and within configurable limits (`generate`, 32 chunks per second by default). The world's
  files grow with the generated land; `generate = false` keeps the previous behaviour.
- Rust plugins can request chunks without waiting, optionally generating them
  (`World::request_chunk`).
- World generators written with the Rust plugin SDK can read the id a world passes to them
  (`generator = "plugin:<name>:<id>"`), for example to choose a preset.
- Native plugins can use all of Paper's command argument types, such as worlds, registry
  entries, colours, ranges, item and block predicates, signed messages and player profiles.
  A removed plugin command can be registered again with a new syntax.
- World generators can shape the server's own terrain and climate with density functions
  computed by the plugin, so caves, aquifers, ore veins, surface rules and structures follow
  the plugin's terrain.
- World generators can skip or scale single features of the server's own decoration, such as
  trees or ores, per world.
- World generators written with the Rust plugin SDK can choose where the spawn of a new world
  is searched, for example to keep it out of the ocean.
- Native plugins can choose who sees a chat message and render it differently for each
  player, while the message stays signed.
- Native plugins can run their own code when a player clicks a text, limited by uses, time
  and player.
- World generators can vary how often single features of the server's own decoration are
  placed from region to region, for example ores richer in some landscapes than in others.
- World generators see where the server's structures stand when they add their own trees and
  rocks, so they can keep them out of villages, outposts and other buildings.

### Fixes

- Mob behaviour matches Vanilla more closely: inactive mobs idle so far monsters despawn,
  wild axolotls despawn away from players, only walking mobs return to their leash holder,
  mob paths survive boarding vehicles and block updates, and villagers consider all beds.
- Player movement matches Vanilla in more places: powder snow falls and sprinting over powder
  snow, crouching eye height, swimming and gliding next to walls, minecart collisions and
  mining while partly in water.
- Combat fixes: arrows keep flying after cancelled damage, crossbows stay charged when the
  first shot is cancelled, kills count for attackers and projectile owners in another world,
  and broken equipment no longer reduces damage.
- Natural spawning in rivers and on Peaceful matches Vanilla.
- Bundles, firework rockets attached to players, fishing hooks, item frames, paintings and bed
  entry behave like Vanilla.
- `execute if loaded` only accepts chunks that tick entities, as in Vanilla.
- Selectors only select living entities where Vanilla does, and deprecated translation keys
  show the same text as in Vanilla.
- Tab completion places suggestions where the command expects them.
- The console and `logs/latest.log` show every line again, as in Vanilla and Paper. Before,
  many lines in a row from commands or plugins were cut short with "(N similar lines left
  out)", which also hid different lines such as the error of the next command.

### Server settings and connections

- New servers show "A Minecraft Server" as their default message of the day, like Vanilla.
  An existing `server.properties` keeps its value.
- `performance.region-threading` is now called `performance.parallel-chunk-ticks`.
- The `performance` profile keeps Vanilla's simulation distance, spawn rates and caps, hopper
  checks, villager AI, redstone wire timing and item handling, so mob farms and item streams
  work there as in Vanilla. The `crowd` profile keeps Vanilla's simulation distance.
- Stopping the server lets kicked players' connections finish first.
- Large packets from players no longer hold memory after bursts.
- The tunnel client checks the relay more strictly.
- WebAssembly plugins are documented next to native plugins.

### Performance

- Players see each other with less memory: entity trackers share viewer lists and release
  idle send buffers.
- World generation and light updates take less time, and saving chunks takes less time on
  the tick.
- Spawn chunks are no longer kept loaded between joins.

## 0.1.0-beta.34

### Downloads

- New 32-bit x86 downloads support Linux with glibc 2.28 or later and Windows 10 or Server 2016
  or later. Both require SSE2 and come without bundled plugins.
- Applications can now run Hybrid as a native library on Linux, Windows and macOS. Each
  `hybrid-embed` archive includes the C header. The library runs one server at a time
  with plugins disabled.

### Worlds

- Imported dimensions now load terrain, entities and points of interest together even when a
  dimension folder contains a complete world save. If both locations contain conflicting data,
  the server stops before opening either one.
- Region files with missing padding at the end now load without regenerating the affected chunks.
- If the server cannot read a chunk, it blocks writes to that chunk to prevent regeneration
  from overwriting the original data. It also detects conflicting Anvil and Hybrid files
  for the same region.
- Unreadable chunks no longer stall startup. They and any neighbouring chunks that depend on
  them stay unloaded.
- When resuming an interrupted world conversion, the server checks file contents before
  removing the originals.
- Fixed lighting gaps in newly generated chunks, including chunks saved and reloaded before
  lighting finished.
- When converting an Anvil world to the Hybrid format, the server now recalculates incomplete
  lighting during conversion if all eight neighbouring chunks are complete. This saves work
  when players first visit the area.

### Fixes

- Delayed movement packets now account for earlier jumps and collisions before the server checks
  speed, reducing cases where players get teleported back.
- Players keep sprinting across dimension changes, enter End portals on the right tick and
  slide down honey blocks even when the client still shows them level with the top.
- Projectiles thrown while jumping use the player's ground contact at the moment of the throw.
  Players who die while moving drop their items where they died.
- Slimes, magma cubes and sulfur cubes no longer jump too high after being knocked upwards.
- Loot functions and recipe components preserve large whole numbers in item data.
- Breaking a container now drops its contents even if a neighbouring block immediately takes
  its place.
- Newly generated End gateways now start with an age of zero.

### Server settings and connections

- The new per-world setting `movement.too-fast-exempt` skips the player and vehicle speed checks
  for the listed names or UUIDs. The list is empty by default.
- During a burst of logins, extra connections can wait up to 10 seconds for a free login slot.
- Empty servers can now sleep with the bundled plugins loaded. A running trim or a pending undo
  keeps the server awake. A paused trim stays paused after the server wakes up.
- When a relay asks a tunnel to move, players transfer automatically and see a short loading
  screen. Players on clients older than 1.20.5 need to rejoin.

### Performance

- Data packs with frequent nearby entity searches benefit from faster command selectors.
  The server also prepares item, block and entity tags once when it loads or reloads data packs.
- Data pack functions now run consecutive plain commands without queuing each line. Selectors
  that only need a count can skip building a list of matching entities.
- The server allocates fewer temporary buffers when processing damage.
- Large pregeneration jobs switch from a spiral to 32 × 32 chunk regions so neighbouring chunks
  stay in memory while they are needed.
- The server only recompresses chunk packets when another player requests the chunk and a worker
  is free. The default `performance.chunks.packet-recompression` level changes from 11 to 9.

### Plugins

- Open Bukkit Layer 0.1.39 lets scheduled plugin tasks access player inventories across worlds.
  Plugins can now distinguish empty slots from read failures in player inventories and ender
  chests.
- When a plugin makes a player drop an item, the server now removes it from the original slot
  and spawns it in the world in one operation.
- If the server stops while returning items from a plugin's virtual inventory, it can resume
  the return at the next login without giving the player the same items twice.
- Asynchronous teleports now report failure to plugins if the destination chunk fails to load.
- Fixed a hang on Windows when plugins create worlds.
- The server now reports save failures to plugins and keeps extra worlds loaded if a write fails.
- Copies of entities now retain their persistent plugin data.
- World generation plugins can read existing block entities and write new ones to the correct
  chunk without replacing unrelated container data.
- Plugins can clear individual block and entity properties, check who ignited a creeper and
  detect whether an empty server has paused or proxy forwarding is enabled.
- Plugins can add custom brewing recipes. Brewing stands check these before the built-in recipes.
- Fixed hand swings, wake-up animations and critical hit effects sent by plugins.
- The tab list now refreshes server statistics every 10 seconds by default, up from once a minute.

## 0.1.0-beta.33

### Important

- Native plugin packages now have the file extension `.soul` instead of `.vlp`. The server loads
  only `.soul` files from `plugins/`: rename an installed `<name>.vlp` to `<name>.soul` (or
  download the package of the new release). Plugin folders with `plugin.toml` load as before.
- Release downloads no longer include the single zip with every platform; download the package
  for your platform.

### Fixes

- Data packs that name a tag without a namespace (`#logs` instead of `#minecraft:logs`) load
  again, like in Vanilla. Recipes, enchantments, bone meal features, dimension timelines and
  item tags are all covered.
- A recipe whose ingredient is an existing but empty item tag loads like in Vanilla and never
  matches; only a missing tag stops the pack from loading.
- Mobs look at a player's eyes at the right height when the player stands in scaffolding, and a
  falling player crouches under a block like in Vanilla.
- With the default profile, the Nether and the End no longer run one tick behind the Overworld
  when dimensions tick in parallel (scheduled block and fluid ticks, mob timers).
- A player sent back to the configuration phase is no longer kicked for sending too many packets.
- Creating a world from a plugin no longer hangs the server for up to a minute.
- Saving the world copes with file systems that lack some functions and leaves no temporary
  files behind when a save fails; the current state is never lost.
- The dragon fight no longer stalls the server while the End's arena is generated
  (`performance.chunks.dragon-arena-in-background`, off in the `vanilla` profile).

### Performance

- The Vanilla data is kept in one file in the cache instead of thousands, so the server starts
  much faster on SD cards and slow disks.
- Biome sampling during world generation is faster, with identical results.

### Browser server

- Tab completes commands in the console.
- A server with 512 MB uses its memory properly and no longer drops to view distance 2.

### Plugins

- Bundles the Open Bukkit Layer 0.1.37: plugins like Veinminer can change player attributes and
  potion effects while a block is being mined, and more Paper plugin internals.
- The distant terrain plugin reads 26.4 chunks, so Distant Horizons shows far terrain.

## 0.1.0-beta.32

### Important

- A data pack with errors in its loot tables, predicates, item modifiers, recipes or
  advancements now stops the server from starting, like in Vanilla 26.4; the log lists every
  broken entry. `/reload` with such a pack keeps the old data. Start with
  `hybrid run --safeMode` to load only the Vanilla data and fix or remove the pack.

### Fixes

- Mobs whose state changed while no player was near show the right state to players who come
  by later (a bat that woke up no longer flies without flapping its wings).
- Items and experience orbs touching several lava or fire blocks burn like in Vanilla.
- Players break blocks at their place in the tick, as in Vanilla, so drops and nearby mobs
  behave the same.
- Boats, buckets, lily pads, frogspawn and spawn eggs used while crouching or swimming land
  where Vanilla puts them.
- Mob speeds and passenger heights use Vanilla's exact values.
- Teleporting to another world is fast again on a busy machine.
- The server thread no longer stalls on a busy machine while background threads hold a lock.

### Plugins

- Bundles the Open Bukkit Layer 0.1.36: many more Paper and CraftBukkit internals that popular
  plugins use (plugin management, inventories and workstation menus, books, loot tables, block
  states, entities, schedulers), EcoItems recipes in the crafting table, CommandAPI arguments,
  and fixes for JourneyMap, ZNPCs and others.
- Plugins that set the value of an experience orb, the owner or thrower of an item, or the
  block of primed TNT when spawning it keep those values.

### Performance

- With 500 players spread out, ticks are shorter (light checks, mob spawning and chunk
  grouping got cheaper).

### Other

- Worlds last saved by Minecraft 1.12 to 1.19 are now upgraded at startup by default
  (`storage.upgrade-old-worlds = true`), the way Vanilla's `--forceUpgrade` does; the original
  folder is kept as `<level>-before-upgrade-<data version>/`. Set the switch to `false` to have
  such worlds refused as before.

- The default profile `paper` is now called `balanced`: faster than Vanilla without changing
  anything players notice. Its values stay the same. The profile `technical` was removed (it had
  Vanilla's values). A `hybrid.toml` with `profile = "paper"` or `"technical"` is rewritten
  to `"balanced"` or `"vanilla"` on the next start; `HYBRID_PROFILE` still accepts the old
  names with a warning.
- `/hybrid tablist`, `/hybrid maintenance` and `/hybrid fork` were removed; plugins
  provide these. Their settings (`maintenance.*`, `backup.skip-forks`) are dropped from
  `hybrid.toml` on the next start. A server that was in maintenance mode logs a warning and
  lets everyone join. Fork folders stay untouched but no longer load (the log names them); a
  player who was inside a fork joins at the spawn with their own inventory.
- The voice chat for the Simple Voice Chat mod is now an optional plugin
  (`hybrid-<version>-mc<minecraft>-voice.vlp` of the release, into `plugins/`) instead of a
  part of the server. Players hear and talk as before. On the next start the `[voice]` section of
  `hybrid.toml` moves once into `plugins/hybrid-voice/config.toml`, with the same port and
  settings; `/hybrid voice` is now `/voice` ([voice chat](docs/voice.md)).
- Trimming barely visited chunks moved out of the server into the plugin `hybrid-trim`
  (package `<release>-trim.vlp`): the command is now `/trim` instead of `/hybrid trim`, and
  the offline command `hybrid trim` was removed. A `[trim]` section of `hybrid.toml` moves
  once into `plugins/hybrid-trim/config.toml`; an unfinished trim goes on and existing undo
  stores stay usable once the plugin is installed. The server still does the removal itself:
  only chunks that are not loaded, have no player near and were not saved since the scan.
- New optional plugin for live server numbers in the tab list
  (`hybrid-<version>-mc<minecraft>-tablist.vlp` of the release, into `plugins/`): the footer
  of every player's list shows the server's RAM and CPU (optionally the tick time), updated every
  minute ([tab-list numbers](docs/tablist.md)).

## 0.1.0-beta.31

Version 0.1.0-beta.30 was skipped: its release build stopped before publishing.

### Fixes

- Data packs whose functions grant or revoke the pack's own advancements load completely again;
  such functions were dropped at startup since the 26.4 builds.
- Data pack files that are not saved as UTF-8 load like in Vanilla, function files also split
  lines at a lone carriage return, and files with invalid names are skipped with a warning.
- Fall damage follows Minecraft 26.4: water on the way down cancels it, lava halves it, and
  climbing, cobwebs, berry bushes and portals reset the fall height.
- The Ender Dragon aims its fireballs and turns its head like in Vanilla.
- Flowing water and lava, riding, vehicles, dying players, minecart pushes, explosion drops,
  portal passengers and the floating kick behave like Vanilla in more cases.
- Command output lists compound keys in the same order as Vanilla.
- Worlds from before Minecraft 1.20 are never regenerated or saved over by accident.
- Large `/fill`, `/clone` and `/place` commands and explosions no longer freeze a server with
  thousands of mobs: the mobs' paths are checked once per command instead of once per block.
- Starting a world on a fully loaded machine no longer waits on low-priority helper threads for
  the spawn chunks.
- Older Java clients see flowing water and lava correctly again.

### Plugins

- Plugins can change the world directly inside event handlers, like on Paper.
- Calling a plugin event costs much less (about a third of the time before).
- Plugins get more of the server: structure templates, more server and player events, slots
  of any container, binary NBT and block entity data.
- Bundles the Open Bukkit Layer 0.1.35.

### Performance

- Ticks with many players are faster again: chunk packets are recompressed only at the lowest
  priority (with 500 players about 25 % shorter ticks and 14 % less memory in our tests).
- Less per-tick bookkeeping on the world thread with many players; hoppers sleep at busy
  blocks; points of interest are indexed per chunk column.
- Shorter startup log: details moved to the debug level.

### Other

- Hybrid runs in a browser tab (experimental) and the core builds for WebAssembly and Windows.
- Session recordings cover the Nether and the End.

## 0.1.0-beta.29

### Fixes

- New players joining a busy machine no longer stall the world for many seconds: loading
  advancements and rebuilding the terrain generator no longer hold a lock the world waits for.
- Worlds upgraded from an older data version keep their scheduled water and lava ticks, so flowing
  fluids carry on after an update.
- Chunks, entities and points of interest upgraded from older versions are saved in the current
  format once, instead of being converted again on every load; unknown entity data from mods is kept.
- Cobwebs, sweet berry bushes and powder snow slow players like in Vanilla, so jumps in them no
  longer cost extra hunger.
- Landing players get the blocks below them resent like in Vanilla.
- Equipping armour or gear by command, loot, dispenser or menu plays the equip sound and game event
  like Vanilla, for players and mobs.
- Open container menus update in the same tick as in Vanilla when a furnace or hopper changes them;
  brewing stands show their bottles correctly.
- Advancement triggers such as waxing copper check the block as it was when the trigger fired.
- All game modes (Survival, Creative, Adventure, Spectator, Hardcore) are compared with Vanilla.

### Plugins

- Plugin worlds are named like on Paper (for example `worlds_scen`), settings in `bukkit.yml` and
  `spigot.yml` move to the new name once, and plugin worlds stored in the folder layout used before
  December 5 are taken over on first use.
- Player events that fire while a player ticks (statistics, movement states, effects) see the
  player in its world, so plugins can read position, health and inventory there.
- When a server hangs, plugins can add a report to the watchdog's log, such as the Java thread dump.

### Performance

- Entity lanes are off by default; they rarely applied in real worlds and cost time on every tick.
  A `hybrid.toml` that sets `entity-lanes` keeps its value.
- Large `/fill` commands run faster, and finding chunks that are ready to send costs much less.
- Servers with 128 MiB size their world generation caches to the memory budget.

## 0.1.0-beta.28

### Fixes

- Windows: the server no longer stops without a report when a plugin creates worlds, such as
  PlotSquared's plot world setup.
- Mob AI and physics match Vanilla in 25 more cases, among them ghast fireballs, frogs, shulkers,
  dolphins, allays, vexes, the ender dragon, the wither and items pushed by pistons into cobwebs.
- Players and experience orbs standing at block edges use the block they stand on like Vanilla, for
  friction, step sounds, fall damage and sprint particles.
- Chat from a hidden sender is sent as disguised chat, and recipe unlocks on pickup, effect data and
  hand drops reach clients like on Vanilla.
- End crystal explosions started outside the entity tick run as in Vanilla.

### Plugins

- Open Bukkit Layer 0.1.34: LuckPerms stays enabled next to plugins such as PlotSquared, and entity
  location and velocity lookups are faster.
- Plugin code no longer runs while the server holds an internal lock, so plugins that call back
  into the server from disable or from structure generation cannot deadlock it.
- Plugin block writes without physics no longer run placement logic, and plugins can save an online
  player's data.

### Performance

- Entities tick in ordered lanes on several cores, with tick links and points of interest kept in the
  right lane.
- Chunk packets are recompressed only while the compute pool is idle, world generation reuses its
  work buffers, and light updates after block changes keep finished results.
- The paper profile updates the locator bar every 5 ticks.

## 0.1.0-beta.27

### Fixes

- Players are no longer disconnected with "Failed to decode packet" when an item with a hidden
  tooltip is shown, such as the banner a raid captain wears.
- Breaking blocks matches Vanilla: dig particles and sounds arrive on time and stop at full
  progress, and an early finish after looking away breaks the block when Vanilla would.
- Operators are no longer kicked for sending many commands at once, so schematics can be pasted
  with commands.
- Saved chunks, biome borders of worlds from before 26.4, recipe lists and the time sync match
  Vanilla.
- Many more packets reach clients in the same order and form as on Vanilla: events, attributes,
  light updates, entity tracking and dimension changes.

### Server

- New servers show "A Hybrid Server" as their default message of the day.
- An older Bukkit layer folder is moved away when the Open Bukkit Layer is installed, so only one
  layer starts.
- Every server thread has a fixed stack size, and a run that ended without a shutdown is noted
  in the log on the next start.
- Logins refused for another protocol version are logged with the client's version.

## 0.1.0-beta.26

### Minecraft 26.4

- Hybrid runs Minecraft Java 26.4. Worlds from 26.3 are upgraded when they load; world
  generation, biomes per block and the new blocks behave as in Vanilla 26.4.
- Bedrock players join with Bedrock 26.70.

### Gameplay

- Mobs spawn and despawn across the whole view distance like in Vanilla, so nights have as many
  monsters as they should.
- Mob follow range bonuses are drawn in Vanilla's order, and raiders spawn facing and walking
  through villages as in Vanilla.
- Anti-Xray and the fast-break check are off in every profile by default.
- A dig the client resumes after an abort is accepted.

### Performance

- A server woken from sleep no longer keeps one CPU core busy.
- Less work while the server is idle: fewer idle threads and cheaper chunk scheduling.
- Tracking and the locator bar cost less with many players close together.

### Plugins

- Open Bukkit Layer 0.1.32 runs on Minecraft 26.4. Plugins still see the Paper 26.3 API, so the
  blocks and items new in 26.4 appear to them as air for now; the world keeps them.
- Plugins can load an online player's saved data again.
- Plugin generator worlds place structure pieces only with decorations and find their first spawn
  from chunk 0, 0.

### Server owners

- Settings that only repeated a Vanilla game rule or server property are gone; use the Vanilla one.
- The control socket offers command suggestions and coloured output and log lines.
- Fatal errors on Windows leave a line in the log.
- aarch64 Linux releases are built natively.

## 0.1.0-beta.25

### Plugins

- Bukkit layer 0.1.30. Plugins built for older Paper versions keep working where Paper 26.3
  changed a method's signature: their calls are redirected when they load (for example the slime
  events, damage type tags and older Adventure chat methods). This ends the error flood with
  PlotSquared when slimes move.
- `Vex.getOwner()` and `LightningStrike.spigot()` work.
- Plugins can read blocks around a mob in the events of its own movement (for example PlotSquared's
  slime handler) instead of failing with "not allowed from this thread".
- An error that repeats on every event is logged once in full, then summarised.
- When the Java runtime of the plugins ends the process, a line in the log says so, and its crash
  report goes to `logs/`.

### Installation

- The server jar comes per system as well: `hybrid-<version>-mc<mc>-<os>-<arch>.jar` (for
  example `…-linux-x86_64.jar`, 26 MB) holds only that system's programs. The jar for every
  system stays and shrinks from 176 MB to 83 MB: the programs are packed with xz. The first start
  of a release unpacks them in about two seconds; a jar for another system names the one to
  download.

## 0.1.0-beta.24

### Installation

- New: `hybrid-<version>-mc<mc>.jar` for hosts that only start a server jar. Start it like any
  server jar (`java -jar hybrid-….jar`); it unpacks the Hybrid program for the machine,
  checks it and runs it, passing the console through.
- When the Java that starts the jar is new enough for the Bukkit layer, plugins use it, so no
  second Java runtime is downloaded.

### Build

- Release and CI builds fetch Vanilla data once per run and retry downloads for several minutes,
  with a mirror for Maven artifacts, so a short rate limit no longer fails a build.

## 0.1.0-beta.23

### Plugins

- Bukkit layer 0.1.29: plugins that ask whether a block can be used or has collision
  (`Material.isInteractable`, `hasCollision`), for example PlotSquared, no longer fail to start
  with "needs a newer server". Error messages of the layer now name the right interface versions.

## 0.1.0-beta.22

### Performance and memory

- Small servers with one fast core (for example a 1-CPU VPS) free their world generators and
  unused program memory again while idle, so an empty server needs clearly less RAM. Slow cores
  such as a Raspberry Pi keep them, as before, to avoid slow restarts of generation.
- On machines with fewer than two cores, network sending now waits until the end of the tick
  instead of interrupting it, which removes the occasional long ticks. Machines with two or more
  cores are unchanged.

### Fixes

- The changelog of 0.1.0-beta.21 named the wrong values for `performance.memory.huge-pages`: they
  are `auto`, `system` and `off`.

## 0.1.0-beta.21

### Performance and memory

- Idle servers on hosts with transparent huge pages set to `always` (the default of several
  server distributions) no longer grow to well over 100 MiB: Hybrid turns huge pages off for
  itself on small memory budgets and while idle, without any speed loss. The new setting
  `performance.memory.huge-pages` (`auto`, `always`, `never`) overrides the choice.
- `hybrid memory` breaks the remaining memory down into program, allocator reserve, world
  generators, huge pages and other data.

### Fixes

- A scheduled restart or update now also runs while the empty server is paused.

## 0.1.0-beta.20

### Fixes

- On machines with very little memory the view distance no longer jumps every few seconds
  (which made the screen flicker): it is lowered once to what fits when memory stays short,
  and raised again only after several calm minutes.
- `/soul backup status` and the other backup outputs show times in readable units such as
  "3 h 20 min", "2 days 4 h" or "3 weeks" instead of minutes only.

## 0.1.0-beta.19

### Server and plugins

- The Bukkit layer 0.1.28, built for the single plugin API version 1.

- The proxy has its own Docker image, `seawye/hybrid-proxy`, with the same tags as the
  server image; the proxy documentation shows a Compose setup with a proxy and two servers.
  `hybrid-proxy --version` prints its version.

- The native plugin API has one stable version, 1.x: the former 2.x API is now 1.x, with the
  same interfaces, records and minor versions, and the old 1.x API is gone. Native plugins set
  `api = "1.0"` in `plugin.toml` and build against the 1.0 SDK; plugins built for another major
  version are refused at load.

### Performance and memory

- Small machines need less memory: below 384 MiB the server sizes world generation and its
  workers from the memory limit, uses a single allocator arena, frees the Nether and End
  generators after a minute without players, and can lower the view distance down to 2 under
  memory pressure (and raise it again).
- World generation uses correctly rounded math everywhere, so worlds are identical on every
  system and closer to Vanilla; sin, cos and pow use the CPU's FMA instructions where present,
  so generation is as fast as before.

### Fixes

- Players bounce on beds, slime blocks and shelf mushrooms like in Vanilla, and sprint jumps
  push in the direction the player looks, so hunger matches Vanilla.
- The first automatic backup is due one interval after the newest existing backup, so servers
  that restart often still get their daily backup.

## 0.1.0-beta.18

### Server and plugins

- The Bukkit layer 0.1.27.
- More plugins run: SetSpawn, connect, BetterStructures, FokusAPI, Brutal Nightmare and Nilla.
  FartherViewDistance and BetterView can send more chunks than the server's view distance.
- Items, item meta and players saved by plugins are serialised under Paper's names again, and
  items saved by older versions stay readable.
- Plugins that send a player back into the configuration phase get the same events as on Paper.
- Plugins see the server as "Hybrid - Paper-compatible".
- Plugins can raise the TNT limit per tick of a world (`spigotConfig.maxTntTicksPerTick`), as
  benchmark plugins do on Paper.
- Plugins see all entities of a world, not only those near players, and replacing furnaces or
  hoppers no longer drops their contents.
- Plugins load chunks and read many blocks much faster.
- The Bukkit layer picks Java's garbage collector and heap from the server's own cores and
  memory limit: a faster collector on strong machines, the frugal one on small ones.
- World generators and background tasks of plugins (such as Iris) run at normal priority, so
  they are no longer slowed down by the server's own background work.
- A console hint at start when a map plugin that reads region files itself (Pl3xMap, BlueMap,
  squaremap, Dynmap, Chunky trim) runs on a world in Hybrid's own format, with how to switch
  that world to Anvil.
- Velocity modern forwarding passes skins through.

### Performance

- Many players spread over the world need less time per tick: random ticks, spawners and
  natural spawning do less work on the main thread, with the same results.

### Fixes

- Mobs no longer attack players in creative or spectator mode.
- Chunks next to freshly generated ones are treated as in Vanilla.
- Bees draw their random numbers as in Vanilla.
- Effects of tracked entities only go to players who can see them.
- The setting `performance.chunks.overload-flyer-radius` is gone; fast flyers are handled
  without it.

## 0.1.0-beta.17

### Server and plugins

- WorldEdit, FastAsyncWorldEdit and WorldGuard start without errors again (in 0.1.0-beta.16
  WorldEdit fell back to its limited Bukkit mode).
- Plugins built for Java 26 or 27 run: Hybrid now installs Java 27 for the Bukkit layer
  (Java 26 on macOS with Intel) and replaces an older runtime it installed itself. A Java set
  by the operator (`jvm.java-home`, `JAVA_HOME`) is still used as long as it is Java 25 or newer.
- Libraries in plugins that load a Java agent at runtime can do so now. Plugins that rewrite
  Paper's own server code with an agent (such as Nova) still cannot work and are named in a
  warning.
- GravesX and other plugins that read recipe results no longer crash at start.
- The Bukkit layer 0.1.26.

## 0.1.0-beta.16

### Server and plugins

- Paper and Spigot plugins: the Bukkit layer 0.1.25. Almost all remaining Paper events are
  there: entities inside every kind of block, slime and natural spawn events, and the structure
  events during world generation (plugins can change or skip structures).
- Chat, `/me`, `/say`, `/msg` and `/teammsg` show the display name a plugin sets, as on Paper.
- Plugins see the weather correctly; values the layer reads from the server can no longer be
  read from the wrong place.
- GrimAC and other plugins that check the login no longer report an error at join.
- Iris: no more "Unsupported Server Software" warning and no more trial chamber errors; plugins
  see the server as "Hybrid (Paper-compatible)".
- `/summon` reports success when a plugin cancels the spawn, as on Paper.
- More values and events match Paper.

### Performance

- Hoppers with nothing to move sleep until something they read changes: a storage hall of 4096
  idle hoppers costs about 83 % less, busy hoppers and farms work as before.
- Explosions are faster and still give exactly the Vanilla result.
- Natural spawning with many players needs 20 to 24 % less CPU, with the same results.
- Fast flyers: chunks nobody needs any more are no longer generated, and far chunk work of fast
  flyers waits when all generator threads are busy (`performance.chunks.overload-flyer-radius`).
- Paper profile: more savings under overload that keep farms and redstone working.
- `/hybrid profile` and `/soul lag` show the time spent on spawning per mob category.

### Fixes

- Riptide hits are checked at the same moment as in Vanilla.
- Zombies get their spawn bonuses as in Vanilla.
- Players close to the ground no longer keep flying after a game mode change.
- Tab completion of `/soul config` suggests whole keys, and block log filters suggest their
  values.

## 0.1.0-beta.15

### New

- Update without a kick: `/soul restart update [<seconds> [<reason>]]` switches to a new program
  file placed next to the current one as `<program>.new`; players stay connected and only see a
  short pause (Linux).
- Update notice: the console says when a newer Hybrid version is out (`[updates] check`, on by
  default; only the public release list is read). Optional automatic download
  (`[updates] auto-update`, off by default): the new version is verified against its checksum,
  placed as `<program>.new` and used on the next start or with `/soul restart update`. The
  program keeps its file name, the previous one stays as `<program>.old`, and a new version that
  does not start falls back to the old one.
- Clearer console: start, plugins, logins, saving and the stop are marked in colour, also in
  Pterodactyl's console. `logs/latest.log` stays plain text.

### Server and plugins

- Paper and Spigot plugins: the Bukkit layer 0.1.24. Many more events and values match Paper
  (damage with armour and enchantment protection, knockback, deaths and drops, teleports,
  inventories, weather, recipes, player data and more).
- Plugins are faster: calls between the server and the plugin layer are much cheaper (with
  twelve common plugins and 40 players about 20 % less CPU).
- Plugins can add their own entries to every registry and change existing ones.
- Network plugins work as on Paper: ViaVersion, ViaBackwards, ViaRewind, PacketEvents, GrimAC,
  LibsDisguises, TAB, Geyser with Floodgate, ProtocolLib for 26.3 and the plugins built on it,
  Orebfuscator, InteractiveChat, AuthMe and more.
- TAB no longer disconnects players who join while the server is busy.
- Iris: existing Iris worlds open again, no more errors when chunks load, structures such as
  desert pyramids and ocean monuments are placed correctly, and the Vector API is turned on by
  itself when Iris is installed and the CPU supports it well (`[jvm] vector-api`). JVM options in
  `options` may now be written as on a java command line.
- Warnings about plugin tasks that stop the worlds name the plugin and the task and are summed
  up every 30 seconds instead of repeated.

### Pterodactyl

- Re-import the egg. Settings in the panel are now empty by default, so `server.properties` and
  `hybrid.toml` decide; a value set in the panel still wins. At start, the console names every
  panel value that replaces a different value from the files. On existing servers, clear the
  panel variables you want the files to decide.
- Bedrock 1.26.60 and newer can join on the same port number as Java; the Bedrock port can also
  be set on its own. Bedrock and voice chat on the game port are reported if they collide.

### Performance

- Many players spread out: players who log in far apart no longer wait for their chunks behind
  other work, and background work makes room for the game tick at once (500 spread players:
  about 79 to 58 ms per tick on 4 cores).

### Fixes

- Shulkers no longer despawn when players are far away; the witch and cat of swamp huts and the
  drowned of ocean ruins stay.
- Respawning the Ender Dragon no longer blows up the pillars, end crystals placed by players
  keep their identity, and fire from end crystals faces the right way.
- Dismounting horses picks the same side as Vanilla, and players can no longer move into a boat
  from above.
- Sculk sensors, shriekers and the warden behave as in Vanilla in Ancient Cities; thrown
  projectiles trigger sensors in the same tick as in Vanilla.

## 0.1.0-beta.14

### New

- Built-in proximity voice chat for players with the Simple Voice Chat mod: groups (also with a
  password), whispering, range per world, encrypted voice packets. Off by default (it needs an
  extra UDP port); turn it on in `[voice]` of `hybrid.toml` and check it with `/soul voice`.
  Vanished players are only heard by those who may see them. Plugins get events when a player
  connects, disconnects and speaks.
- `/soul trim`: removes chunks nobody really used (generated but hardly visited), with a preview
  and a confirmation. Chunks where players built, stayed or filled chests, named or tamed
  animals and the area around spawn, beds and portals are always kept. Trimmed chunks go to a
  trash first and come back with `/soul trim undo`.
- `/soul schedule`: planned restarts, backups, announcements and commands (`[schedule]` in
  `hybrid.toml`; daily times, weekdays, intervals or cron lines), with a countdown before a
  restart and commands to list, add, run, skip and pause tasks.
- `/soul fork`: a test copy of a running world in seconds, with the same seed and generator,
  optionally in creative mode; teleport into it, reset or delete it with one click. Backups skip
  forks.
- `generator-settings` in `server.properties` works for new flat worlds as in Vanilla (for
  example a void world).
- Worlds in Hybrid's own format get a short `README-HYBRID.txt` that explains how to
  export them for Vanilla, Paper or Spigot.

### Server and plugins

- Paper and Spigot plugins: the Bukkit layer 0.1.23. Many more Paper API methods work (item and
  block properties, registry tags, enchantments, potion effects, mob states of foxes, pandas,
  wolves, bees, the wither and more, game rule and effect values, loom and stonecutter menus),
  many values and events now match Paper, Vanilla commands are checked with the
  `minecraft.command.*` permissions like on Paper, listeners a plugin registers while the
  server runs get their events, and chat, command and click handlers can read the world.
- Plugin messages keep their colours in the console, as on Paper.
- NoCheatPlus works again: its checks no longer fail and it catches cheats as on Paper.
- Broken `bukkit.yml`, `spigot.yml` or Paper configuration files are reported with file, line
  and column instead of being ignored silently; the server then uses the defaults.
- Iris and other world generator plugins pre-generate faster (about 6 %).
- Player commands such as `/clear`, `/give` or `/effect` reach players in another dimension at
  once.

### Performance

- The tile mode (natural spawning and random ticks of a world spread over several cores) is now
  on in the default `paper` profile. It helps servers with many players spread out, costs
  nothing on a single core or when players are close together, and keeps mob caps as without
  it. The `vanilla` profile keeps Vanilla's exact order.
- Chunks are sent to players on several cores when many players are online; every player gets
  the same packets in the same order as before.

### Fixes

- A player who steps over a hole keeps falling on the server as in Vanilla, so items are picked
  up in the same tick as in Vanilla.
- Items dropped while moving fly from where the player was when they were dropped.
- Deleted or damaged world files and settings are handled more gracefully: a missing
  `level.dat` gives a warning, a broken `server.properties` is kept as a backup, and leftover
  empty dimension folders are removed.

## 0.1.0-beta.13

### Server and plugins

- Paper and Spigot plugins: the Bukkit layer 0.1.22. Iris worlds keep their own seed after a
  restart, Iris finds the Spigot and Paper settings it looks for, WorldGuard no longer fails on
  lightning, joins, teleports and game mode changes no longer stop every world for a moment,
  and plugins loaded while the server runs answer their commands at once.
- A failing world generator of a plugin no longer stops the server: only that world generates
  no new chunks until the next start, nothing half-generated is saved, its saved chunks still
  load and the other worlds go on. Operators get a message in game, the plugin shows red in
  `/plugins`, and players in that world get a short notice.
- Multiverse and other plugins get the Nether's and the End's own spawn instead of the
  overworld's.
- Faster start with Paper and Spigot plugins in small containers: the layer's class cache is
  now written with much less free memory (about 2.5 s faster with nine common plugins in a
  1.5 GiB container); with very little memory a partial cache is written.
- Every `/hybrid plugins` command answers: `load`, `enable`, `disable` and `reload` confirm
  what they start and report the result with the plugin's version, and `load` without a file
  lists the jars to pick. `/hybrid` commands that answer later now answer over RCON too.
- Deleting `hybrid.toml` no longer makes Hybrid treat its own folder as a Spigot server:
  it writes the default file, and the Nether and the End stay where they are.
- Windows: `/hybrid config set` and `/hybrid tunnel on` can change `hybrid.toml`
  again (they failed with "access denied").

## 0.1.0-beta.12

### Server and plugins

- A vanished player (`/hybrid vanish`) gives itself away nowhere in the world any more, in
  every game mode: mobs ignore it, it triggers no pressure plates, tripwires, sculk or turtle
  eggs, does not count for sleeping, pushes and picks up nothing, projectiles pass through it,
  it opens containers silently, and its sounds, death and advancement messages reach only
  players who see vanished players. `@a`, `@p` and the other selectors of players who do not
  see it skip it.
- Backups store only what changed: every backup is still a complete snapshot, but files that did
  not change since an earlier backup, such as most region files, are stored once
  (`backup.format = "incremental"`, the new default; `"zip"` keeps one archive per backup).
  Rotation (`backup.keep`) deletes only data no remaining backup needs.
- `/hybrid backup restore <backup>` restores a backup at the next start after a
  confirmation, keeping the current worlds as a backup first; `hybrid backup restore` does
  it from the command line, in place or into a new folder. `/hybrid backup export` and
  `hybrid backup export` write a backup as one zip archive.
- Backups can be copied to S3-compatible storage (AWS S3, MinIO, Backblaze B2, Cloudflare R2) in
  the background after each backup (`backup.remote`).
- Built-in lag finder: `/hybrid lag` (also `/soul lag`) measures for a few seconds which
  chunks, entity types, hoppers, redstone and other blocks, worlds and plugins take the tick
  time, ranked with milliseconds per tick and share of the tick. A click on a chunk teleports
  there, every ranking has pages, and nothing is measured while it is not running.
- Play with friends without port forwarding: `/hybrid tunnel on` connects the server to the
  default public relay, and friends join the address `/hybrid tunnel` shows (a click copies
  it). The address stays the same, `/hybrid tunnel name <name>` picks an own one, and
  `tunnel.relay` points the server at an own relay. Players keep their real addresses for bans
  and the whitelist; off, nothing runs.
- The tunnel picks the best relay by itself: when the relay address stands for several relays,
  the server measures the way to each and how busy it is, connects to the best one with room and
  moves to the next one when its relay is down or full; `tunnel.relay-pin` keeps it on one relay.
  `/hybrid tunnel` shows the relay in use, and says clearly when a relay gives generated
  names only (with a button back to the generated name).
- A built-in block log to undo griefing, like CoreProtect but without a plugin or database:
  `/hybrid inspect` shows who changed a block and when, `/hybrid blocklog lookup` searches
  by player, time, radius, action and block, and `/hybrid rollback` and `restore` undo and
  redo changes after a preview, without stalling the server. It records blocks players break,
  place and change, container items, sign texts, explosions, fire, flowing water and lava,
  pistons and mobs, and keeps entries 30 days. On in every profile but `vanilla` and
  `technical` (`blocklog.enabled`).
- Updates and restarts without kicking anyone: on Linux, `/hybrid restart` (`/soul restart`)
  keeps the players connected (`restart.keep-players`, on by default). The server saves, starts
  its program again in the same process (a new binary at the same path, or one placed next to
  it as `<name>.new`) and hands it the connections; the players only see the world reload for a
  moment. Plugins are disabled and loaded again as in a normal restart. Elsewhere the server
  exits with `restart.exit-code` as before.
- Weak hardware no longer caps view distance, chunk work or mobs while the server has time to
  spare: it only lowers the packet compression level and turns on the overload regulator, which
  sheds load while ticks are slow and gives it back afterwards. The fixed caps are now a setting
  for small machines: `performance.hardware.fixed-savings = true` (off by default).
- Paper and Spigot plugins: the Bukkit layer 0.1.21. Plugins receive many more of the events
  Paper fires (item pickups, statistics, landing, pose changes, attack cooldown resets,
  projectile launches, block drops, login checks, the old synchronous chat events and closing
  the own inventory), almost every remaining Paper API method is implemented, many methods
  return the same values as on Paper, entities that are gone or read from another thread no
  longer throw errors, and the player inventory has the body and saddle slots. Iris works:
  `iris create` is faster than on Paper and no longer hangs the server.
- A sleeping server: an empty, paused server sleeps after 30 minutes without players and uses
  almost no memory or CPU; the first player to join wakes it within about a second
  (`performance.sleep`; plugins keep it awake unless `with-plugins` is set).
- Install with one line on Linux: `scripts/install.sh` downloads and checks the release,
  installs it to `/opt/hybrid` with a system user and a systemd service; run it again to
  update.
- The server answers the server list right after a start with a new world, before the spawn
  is ready, and starts faster with plugins.

### Performance and memory

- New chunks generate faster, most of all on ARM (about 6 % on a Raspberry Pi Zero 2 W),
  with the same terrain as Vanilla.
- Less memory with one player (Linux) thanks to a tuned memory allocator.
- Many spread-out players cost less: `performance.spawning.skip-out-of-reach` skips spawn
  attempts players can never reach (on in the `paper`, `performance` and `crowd` profiles).
- Creating a world through a plugin stops the other worlds for a much shorter time.

### Gameplay

- Getting off a boat, horse or donkey puts the player where Vanilla does, and players arriving
  through a Nether portal stand in its middle.
- Tamed wolves show their full health at once, Endermen spawn in the End again as in Vanilla,
  the Ender Dragon no longer pushes players away while it sits, and Endermen get angry only
  after being looked at for a moment, with the eye height of a sneaking player.

### Downloads

- The Linux and macOS archives are now `.tar.xz` instead of `.tar.gz` and much smaller (Linux
  x86_64 about 24 MB instead of 62 MB, Linux ARM64 14 instead of 38, macOS 11–13 instead of
  19–20); unpack them with `tar -xf`. The Windows zip is packed a little tighter. The programs
  inside are the same and just as fast.

## 0.1.0-beta.11

### Server and plugins

- A vanished player can no longer be found by players who do not see it: it is missing from
  `/list`, name suggestions, player names in commands such as `/msg` and `/hybrid ping`, and
  the locator bar.
- `/hybrid pregen start` pregenerates the chunks of a square or circle around a position,
  the spawn or the whole world border, with the radius in blocks or chunks. It shows the chunks
  and the disk space they will take before `/hybrid pregen confirm` starts it, skips chunks
  that exist without loading them, and reports chunks per second, time left and disk space used
  to its starter and the console; `status` has buttons to pause, continue and cancel. Memory
  stays flat and players do not lag. `pregen.idle` (off by default) pregenerates around the
  spawn while nobody is online.
- `/hybrid config` views and changes every setting of `hybrid.toml` in game and in the
  console: browse the sections with each value and where it comes from, `get`, `set`, `reset`
  and `search` keys, with tab completion for keys and values. Changes are written into the file
  with its comments kept and apply at once, or after a restart where the setting needs one.
- Paper and Spigot plugins: the Bukkit layer 0.1.20. The Java side needs about 80 MiB less
  memory and its default heap leaves room below a container's memory limit, Typewriter, GSit,
  GrimAC and HoloMobHealth work better, Simple Voice Chat hears players by their current
  position, WorldEdit brushes place their blocks, tab completion of plugin commands (for
  example WorldGuard's) no longer fails, and small servers no longer run out of memory while
  the layer writes its class cache. Benchmark plugins such as VoxelBench run all their tests:
  tick start and end events with real tick times, menus that switch, teleports between worlds
  and primed TNT behave like on Paper.
- Portals can run a command of `hybrid-proxy` instead of travelling, for example a lobby
  portal that takes each player to their own world: `portals.proxy-command` on the server and
  `server-commands` in `proxy.toml`.
- Spawn eggs spawn any entity type their `entity_data` names.
- `/hybrid` and its commands share one clear, coloured style.
- `/version` thanks the community that helped build Hybrid.
- One download for every platform: a zip with the server binaries of all platforms.

### Performance and memory

- The Linux x86-64 builds (release archives and Docker image) use the jemalloc allocator instead
  of mimalloc: about 15-35 MiB less memory with players online at the same or better tick and
  chunk generation speed. Its options can be changed with `_RJEM_MALLOC_CONF`.
- Sleep mode for empty servers (Linux and other Unix systems, on by default): after 30 minutes
  without players (`performance.sleep.after`, `"disabled"` turns it off) a paused empty server
  saves everything and shrinks to a small listener of a few MiB in the same process. It still
  answers the server list, and the first player who joins (or a console command) wakes it in
  about a second; the login simply waits. RCON, Query, the Bedrock frontend and plugins keep the
  server awake (`performance.sleep.with-plugins` lets it sleep with plugins). The startup log
  says whether and when the server sleeps, or why not.

### Gameplay

- Players no longer fall into the void or end up inside the terrain when they fly (elytra,
  riptide) faster than their chunks arrive: a player is held in place until the chunk ahead was
  sent. The setting `movement.unsent-chunk-check` is on in every profile but `vanilla` and
  `technical`.
- Falling into the void kills the player like in Vanilla instead of kicking them for flying.
- The Ender Dragon behaves like in Vanilla when it is killed from another dimension and when it
  spawns, and players who change dimension no longer see stale entities.
- Worlds with large structures or broken generation steps no longer stop generating chunks, and
  flat worlds with non-solid layers start again.
- On weak hardware Hybrid detects the machine at startup and adapts its defaults.

### Proxy

- Personal worlds: owners delete their world with `/world delete` after a confirmation, and
  `[worlds] max-changes-per-hour` limits how often a player may create and delete worlds
  (off by default), with a warning before the limit is reached.
- `hybrid-proxy` upgrades without disconnecting players (`proxy upgrade`).
- `/world` and `/lobby` have a full command tree with tab completion and coloured answers.
- Proxy admins (`admins` in `proxy.toml`, off by default): they join every personal world
  without an invite, follow any player with `/world follow <player>` as an unseen spectator,
  are operators on the Hybrid servers behind the proxy while they play there (not saved in
  `ops.json`), and their `/hybrid vanish` holds on every server, also set from the proxy
  console with `vanish <player>` while they are offline. Vanished admins are left out of the
  proxy's server list, `glist` and player lists too.

## 0.1.0-beta.10

Minecraft Java Edition 26.3.

### Server and plugins

- Paper and Spigot plugins: the Bukkit layer 0.1.17. Plugins receive many more events (blocks,
  entities, players, connections, worlds and chunks), and more of the Paper API works, such as
  launching projectiles, warden anger, mob and armor stand properties, fishing hooks, leads,
  villager trading menus, minecart speeds and more world and chunk calls. EssentialsX no longer
  falls back to its mode for server internals at start; Quests, Duels, BetterHud,
  InteractionVisualizer and Emotecraft now run.
- The server no longer crashes (exit code 139) at the first command after the Bukkit layer
  wrote its class cache, for example `/chunky center`. `dispatchCommand` runs Vanilla
  commands at once like Paper, and SCore, HoloMobHealth, QualityArmory, ajLeaderboards and
  Geyser as a plugin work better with the network stack.
- A plugin that crashed the server no longer stops the next start: the server starts and loads
  it again. Only when it crashed the last two runs in a row within ten minutes does one start go
  without it, shown red in `/plugins`. `plugins.skip-crashed = true` still skips a crashed
  plugin until its library changes.
- `/plugins` lists plugins that failed to load (missing dependency, wrong plugin API, pin
  mismatch) in red, with the reason on hover.

### Performance and memory

- Chunks load around flying and fast players as fast as before 0.1.0-beta.8 again, nearest
  first: `performance.chunks.player-max-send-rate` and `player-max-load-rate` are now
  `"disabled"` in every profile. Their limits made chunks appear in rows at the edge of the view
  and fall behind a fast player; set a value to throttle fast flights again.

### Proxy

- Personal worlds (`[worlds]`, off by default): every player can get a server of their own with
  `/world`, created from a template, started when somebody joins and stopped when empty. Owners
  invite friends (`/world invite`, `/world join`), change the difficulty and go back with
  `/lobby`; limits for running and total worlds and deletion of unused worlds are configurable.

## 0.1.0-beta.9

Minecraft Java Edition 26.3.

### Server and plugins

- Paper and Spigot plugins: the Bukkit layer 0.1.14. More plugins start and run without
  errors, among them GSit, ClearLag, InvSee and vanish plugins; more of the Paper API works,
  such as entity and mob properties, spawn categories, attribute defaults, menus of workstations
  without their block and per-world view and simulation distance. Asynchronous plugin tasks that
  touch the world no longer fail with thread errors, and what plugins print to `System.out` and
  `System.err` appears in the log.
- Faster start with Paper and Spigot plugins: the Bukkit layer keeps its prepared classes in a
  cache, so later starts skip that work.
- New command `/hybrid plugins reload` loads all Paper and Spigot plugins anew while players
  stay online, without leaving old classes in memory; `/hybrid plugins reload <plugin>`,
  `disable`, `enable` and `load` manage single plugins.
- BungeeCord and Waterfall: the server accepts BungeeCord forwarding (new keys
  `proxy.bungeecord` and `proxy.bungeeguard-tokens`, which replace the BungeeGuard plugin), and
  plugins can talk to the proxy over the `BungeeCord` plugin channel. Settings from `spigot.yml`
  and BungeeGuard are taken over on migration.
- The console log is also written to `logs/latest.log` like Vanilla (new key `logging.file`, on);
  the previous file is kept compressed as `.log.gz`.
- Play times: the server keeps when a player first and last joined like Bukkit and Paper do, so
  plugins such as EssentialsX know who joins for the first time, and worlds moved from Paper
  keep these times.
- Plugin chat formats: a chat line a plugin formats is shown exactly as the plugin wrote it,
  like on Paper, and the message stays signed.
- Plugins can read blocks and chunks reliably inside events that fire while a world ticks, such
  as a mob spawn or a chunk load.
- Plugin API: play times of players, whole plugin-formatted chat lines, per-world view and
  simulation distance, entity type and attribute facts, menu data slots and anvil fields.

## 0.1.0-beta.8

Minecraft Java Edition 26.3.

### Gameplay

- More behaviour that aims to match Vanilla 26.3, checked tick by tick against Vanilla:
  - Falling blocks enter portals right after their move like Vanilla. Sand and gravel can be
    duplicated through end portals in the `vanilla` profile (new key
    `exploits.gravity-block-duplication`, off in the `paper` profile).
  - Vehicle movement is checked like Vanilla: a steered boat or mount can no longer be moved
    into blocks.
  - Players floating in the air, or steering a vehicle through it, longer than Vanilla allows are
    kicked unless `allow-flight` is on (new key `movement.flying-kick`).
- Entities are no longer lost when they wander into a chunk that is being unloaded, when a
  periodic save runs before a chunk's entities are loaded, or when the server stops while
  players travel between dimensions; a plugin's keep-inventory choice at death is saved.
- New keys `commands.count-refused-commands` (commands refused for a broken signature count as
  command spam) and `commands.book-resolution-for-everyone` (off in the `paper` profile: written
  books fill in names, scores and selectors only for operators).

### Performance and memory

- Faster start of new worlds: stronghold positions are searched in the background at a lower
  priority, the first chunks never wait for them, and they are kept in the world folder so later
  starts do not search again.
- `paper` and `performance` profiles: players flying fast get their chunks at a steady pace like
  on Paper (new keys `performance.chunks.player-max-send-rate`, 75 chunks/s, and
  `player-max-load-rate`, 100 chunks/s), so fast flights cost the server less.
- Plugin chunk requests (Paper's `getChunkAtAsync`) load and generate in the server's parallel
  chunk pipeline, and chunks that do not exist yet are answered at once.

### Server and plugins

- Paper and Spigot plugins: the Bukkit layer 0.1.13, the first one on the new plugin API 2.0.
  Many more plugins start and run without errors, among them plugins with menus and custom GUIs,
  recipes, advancements, the main scoreboard, Paper dialogs, maps, loot tables and raids, Paper's
  Brigadier command API, cooldowns, resource packs, tab list names and mob goals. Old plugins
  written for Minecraft 1.8 to 1.12 load with their old block and item names, and ViaVersion,
  ViaBackwards and ViaRewind let older clients join.
- Chunky and other pregenerators: pregeneration keeps running on an empty server with the
  default `pause-when-empty-seconds`.
- Plugin API 2.0 (`hybrid-plugin` 2.0, with examples and guides): menus with containers
  shared by all viewers, runtime recipes, advancements, the main scoreboard, dialogs, maps that
  plugins draw themselves, loot tables, raids, natural block breaks and drops, redstone signals,
  bone meal, lightning, entity actions (a creeper's explosion, shearing, villager trades and
  more), mob goals with path finding, asynchronous chunk requests and what only one player
  sees: hidden entities, fake blocks, signs and equipment, cooldowns, resource packs and tab list
  names. Plugins built for API 1.x keep working.
- Plugins can read blocks, light and chunks while a mob spawns or a projectile is launched, and
  the block entities of a chunk that just loaded.
- Console: Tab completes commands and their arguments, including plugin commands; a second Tab
  lists all candidates.
- A player who closes the connection normally is no longer logged as a warning; early
  disconnects are logged as one short line.

### Security

- Network limits against connection floods and slow clients, with new keys in `security`:
  `write-timeout` closes connections that stop reading (30 seconds),
  `max-pending-connections` caps connections that have not finished logging in (256),
  `max-new-connections-per-ip` throttles new connections per address (40 in 10 seconds) and
  `max-inbound-bytes-per-second` limits what one client may send. RCON and Query get limits per
  address, and the server warns at startup when `allow-direct-connections` runs without online
  mode.
- Proxy: only addresses in the new key `haproxy-trusted` (default: loopback and private
  networks) may send the HAProxy PROXY protocol header, and logins are throttled per address
  group.
- Text rendering is limited in size, so nested translated messages can no longer make the
  server render huge texts.
- Plugin libraries are copied under their checksum and replaced when they were changed; the Java
  runtime and the Bukkit layer that the server downloads are checked by SHA-256, and the new key
  `plugins.bukkit.pins` limits which Paper and Spigot plugin jars may start the layer.
- Secrets such as the Velocity forwarding secret are redacted in the log; new config files that
  hold secrets are readable only by their owner, and a warning names such files that every user
  can read.
- Bedrock: tighter limits against floods and oversized packets, stricter login checks, and
  Bedrock names can no longer collide with Java names or with players already online.
- Release files come with build provenance attestations, and the checksums file and the Docker
  image are signed with cosign.

## 0.1.0-beta.7

Minecraft Java Edition 26.3.

### Gameplay

- More behaviour that aims to match Vanilla 26.3, checked tick by tick against Vanilla:
  - Day, night and sky darkness are read from the environment attributes of the dimension,
    biome, timelines and weather, so data packs that change them work (burning monsters, bees,
    beds, respawn anchors, raids, village sieges, patrols and more).
  - Weather in every dimension that can have it, including data pack dimensions, with one
    shared weather state like Vanilla.
  - Mobs with `waypoint_transmit_range` show up on the locator bar; locator bar icons follow
    team changes like Vanilla.
  - Mob riding positions and baby sizes are read from Vanilla's data; items, armor stands,
    experience orbs and mobs collide with shulkers and boats; fixes for camels, happy ghasts,
    the wither, shulkers and the ender dragon.
  - Shearing, brushing, gifting and other interaction loot tables get the tool and the
    interacting entity; a player's eye height follows pose and scale.
  - Horses show their real maximum health, spectators are invisible to players who may not see
    them, flying resets the fall distance, powder snow slows and freezes players (with
    snowflakes) and bamboo's offset counts for collisions.
  - Thrown tridents keep their damage and honour `NoGravity`.
- Fixes found in a security sweep: hoppers no longer copy items out of chest minecarts and chest
  boats, result slots no longer lose items on right click or throw, spawn protection also covers
  item frames, paintings, armor stands, projectiles and burning players, an open menu closes on
  a dimension change, and an `ops.json` entry without a readable level gets level 0 like
  Vanilla.
- `/seed` shows the real seed of worlds created with a random seed.
- The short command alias is now `/soul` (`/ss` is removed).

### Performance and memory

- Chunks reach players faster: a chunk is sent once its light is complete, so no light
  updates follow it; slow connections are no longer flooded (the nearest chunks go first) and
  get stronger compression automatically (new key `network.compression-level`, default
  `auto`). Outside the `vanilla` profile players get at least
  `performance.chunks.min-chunks-per-tick` chunks per tick and `performance.chunks.fast-view-fill`
  sends a chunk as soon as it is full.
- Fast flights cost the world thread less: replaced chunk versions are freed and generated
  blocks are packed in background jobs.
- Less memory after flights: chunk packets of unloaded chunks are dropped, and loaded chunks are
  compacted while generation is idle.
- `paper` and `performance` profiles: no natural mob spawning around players faster than
  `performance.spawning.fast-player-speed` (16 blocks/s); a player stays "fast" for 10 seconds
  after slowing down.
- Faster first start: only the inner server jar is downloaded and the Vanilla data pack is
  extracted in memory by several threads; worlds build their terrain generators only when they
  are needed, which helps a lot on weak hardware.
- An empty server keeps what a join needs for 5 minutes after a server-list ping, and health
  checks no longer count as one.

### Server and plugins

- Paper and Spigot plugins: the Bukkit layer 0.1.10. An installed layer older than the one the
  server ships with is now updated at startup (new key `plugins.bukkit.auto-update`, default
  on; turn it off to keep a layer you installed yourself). Chunky and other chunk pregenerators
  work, Multiverse-Inventories can read a leaving player's health, cancelled left clicks (the
  WorldEdit wand) keep the block, and packet-level plugins such as PacketEvents and ViaVersion
  see clients of older versions with the server's version.
- Plugins can send and hold connections in any state (Paper's configuration tasks) and see the
  plugin channels a client registers.
- Plugin ABI: 1.x is frozen at 1.30; ABI 2.0 is defined per area with a generated C header
  (`include/hybrid.h`).
- A plugin that crashed the server stops the next start with an error that names it;
  `plugins.skip-crashed = true` skips it instead (replaces `plugins.safe-mode-after-crash`).
- Worlds round-trip with Vanilla, Paper and Spigot: chunks of Paper and Starlight worlds stored
  without light keep their status, and console and RCON input given during the start runs in
  the first tick.

### Proxy

- Servers can be started on demand when a player joins or switches to them (a shell command,
  the Docker Engine API or an HTTP request) and stopped again after `stop-after-idle` without
  players; see `[servers.<name>.on-demand]` in the proxy documentation.
- More Velocity features: BungeeGuard forwarding, the HAProxy PROXY protocol (v1 and v2), ping
  pass-through, GameSpy4 query, `kick-existing-players`, `prevent-client-proxy-connections`,
  `failover-on-unexpected-server-disconnect`, `&` colour codes in the MOTD and a shutdown kick
  message.

### Clients

- Java 1.21.2 to 26.2 clients that send no tick end are no longer kicked for moving twice in
  one tick; 1.20 and 1.20.1 clients get their player list, boss bars and titles cleared on a
  server switch behind the proxy.
- Bedrock: a break the server denies (for example in spawn protection) puts the block back
  instead of leaving a hole, and sign text and banner patterns survive block updates.
- The per-IP connection limit counts IPv6 addresses by /64.

### Downloads

- Release builds are faster, and the Docker image is built from the same binaries as the
  downloads.
- Pterodactyl: "Latest Minecraft" is always the default image.

## 0.1.0-beta.6

Minecraft Java Edition 26.3.

### Downloads

- Every platform now also gets the bare server binary next to its archive: the Windows `.exe`
  and the Linux and macOS binaries download and start without unpacking.
- The Windows `.exe` is code-signed (publisher: Open Source Developer Hannes Thöne).
- Every release archive, binary and the Docker image (`/licenses/`) carry THIRD-PARTY-LICENSES;
  `hybrid license --third-party` prints it, and the first start writes `LICENSE`, `NOTICE`,
  `THIRD-PARTY-LICENSES` and `README.txt` into the server folder.

### Clients

- Java 1.20 to 26.2 clients (default `multiversion.versions = "all"`): every version from
  1.20.1 to 26.2 was played with the real Minecraft client (walking, building, inventory,
  chests, chat, teleports, Nether portals, death and respawn). Fixed what they found: 1.20.1
  command trees, saddled striders disconnecting 1.20.1 clients, menu titles, advancements and
  entity names on 1.20.1, joins of 1.21.2 to 1.21.10, movement kicks after teleports and
  decorated pot sherds.
- Bedrock: end credits (players are no longer stuck in the End), coordinates and immediate
  respawn from the game rules, firework boosts while gliding, loaded crossbows, unbreakable
  items, can-place-on/can-break, lodestone compasses, mount speed and jumping, the score under
  player names, bundles, block tags, enchantment glint, item models, the locator bar and
  `/tick freeze`.

### Gameplay

- More mob behaviour that aims to match Vanilla 26.3, checked tick by tick against Vanilla:
  temporary invulnerability after damage, boats pushing mobs and colliding with entities,
  wardens, shulkers, skeleton traps, camels, allays, endermen, bees, rabbits, parrots on
  shoulders, happy ghasts, schooling fish, dolphins, pillagers, piglins, the wither and the
  ender dragon, and more.
- Data packs and commands: block transformers (axe, shovel, hoe and custom items), Looting's
  equipment drops, the bow's ammo use and the `minecraft:checkerboard` biome source are read
  from the data; data pack JSON is read in file order.
- Hunger: a lagging player whose moves arrive in one batch now pays the swimming exhaustion
  like on Vanilla.
- Items inside the base of a moving piston collide with it like on Vanilla.

### Performance

- Much higher throughput with 250 and more players spread over the world: light updates no
  longer copy the chunks they write.

### Server and plugins

- Paper and Spigot plugins: the Bukkit layer 0.1.8 supports FastAsyncWorldEdit (block
  entities) and Citizens, GrimAC now detects reach and hitbox cheats like on Paper, and
  plugins can end a player's item use (`clearActiveItem`).
- Plugin ABI 1.27 to 1.30: an anti-cheat API (connection latency through timed transactions,
  client edition, version and brand, the server's own collision queries, player state),
  plugin NPCs (mobs and player NPCs a plugin controls) and packet listeners that run
  concurrently, outside the plugin's lock, and ending a player's item use (1.30). The example
  plugin `examples/anticheat-plugin` shows the anti-cheat API.
- Packet limits sized like Paper's (500 packets per second averaged over 7 s, a queue of 4096
  inbound packets per connection); new keys `security.max-packet-rate`,
  `security.packet-rate-interval` and `security.max-inbound-packets`. A kick for too many
  packets logs which limit it hit.
- Replay viewer (operator tool): viewers watch in creative mode without touching the world
  and control the replay from their hotbar and chest menus (play, pause, speed, seek, follow a
  player, pick a recording).

## 0.1.0-beta.5

Minecraft Java Edition 26.3.

### Clients

- Java 1.20 to 1.20.4 clients can join through the built-in version translation, next to 1.20.5
  and newer. `multiversion.versions` chooses the versions a server accepts (default `"all"`).
  Explosions and item cooldowns are now also shown correctly to 1.20.5 to 1.21.1 clients.
- All 260 play packets of Vanilla 26.3 are sent and handled.
- Bedrock: joins work again (the world is sent in the order the client expects), walking no
  longer rubber-bands, and players who return through a Nether portal leave the loading screen.
  Further gaps closed: attack cooldown, off-hand use, spear stabs, attributes, camera, parrots,
  sleeping, arm swings, elytra flight, eating, entity events and absorption.

### Gameplay

- More behaviour that aims to match Vanilla 26.3, checked tick by tick against Vanilla, in
  several rounds over blocks, mobs and data packs: pistons and minecarts collide exactly like
  Vanilla with moving blocks, passengers tick after their vehicle, plus many fixes in riding,
  pets, combat, villagers, conversions, projectile hits and team pushing.
- Data packs: full loot predicates, more item modifiers and copy functions, the pack filter also
  for recipes, functions and advancements, inline noise settings in dimensions, and tags,
  providers, mob variants and dimension environments read from the packs instead of built in.
- PvP knockback, command parse errors and respawning behave like Vanilla.
- Experimental minecart improvements: in worlds with the `minecart_improvements` feature flag,
  minecarts move with Vanilla's new minecart behaviour.
- Chunks, entities and player data of older Minecraft versions are upgraded when they load.

### Performance

- Overload regulator (`performance.overload`, on in the `performance` and `crowd` profiles):
  while world ticks take too long, the server sheds load step by step (spawn intervals, waking
  inactive mobs, path finding budget, simulation distance) and gives it back once the ticks are
  fast again; under memory pressure the view distance steps down. Explosions are cheaper.
- Faster joins: a warm-up after the start, spawn chunks loaded at login, chunks a player waits
  for are sent between ticks, so the first chunks arrive sooner. `performance.chunks.fast-view-fill`
  (on from the `performance` profile) fills a joining player's view at the pace the client asks for.
- Parallel path finding for mobs in the `performance` profile; cheaper mob ticks in every
  profile without a change in behaviour.
- Redstone: wire cascades skip updates that change nothing and remember their neighbourhoods.
- Less memory: chunks nobody is near are kept packed in memory, Vanilla data and registry tags
  are stored once and more compactly, and memory is handed back more often.
- Faster world generation and light updates for block changes, still bit-exact with Vanilla.
- `performance.chunks.vanilla-feature-order` decorates neighbouring chunks in Vanilla's order
  (on in `vanilla` and `paper`); off, decoration is faster.
- Data-pack functions on big command storage run faster.

### Server and plugins

- Plugin ABI 1.14 to 1.26: batch reads and writes of whole chunk sections (1.26), chunk capture
  for map renderers, registry entry data, entity size and viewers, loading and saving offline
  players' data, persistent data on block entities and nested persistent data, nested event
  handlers, plugin world generators with generator steps, biomes and populators (chosen per
  world, also from `bukkit.yml`), teams and boss bars, weather, statistics, per-player time,
  weather and abilities, Bedrock player facts and forms, and a world overload event.
- Paper and Spigot plugins: fixes for Dynmap, squaremap, Shopkeepers, OpenInv, FancyNpcs,
  Simple Voice Chat, InvSee++ (offline players), NBT-API and Multiverse.
- The first start in a Paper or Spigot server folder takes over its settings, worlds and plugins.
- Operator tools: session recording saves what players did, and the replay viewer
  (`/hybrid replay`) plays a recording again in a world of its own. Both are off by default;
  see [Operator tools](https://docs.hybrid.local/guides/operator-tools).

## 0.1.0-beta.4

Minecraft Java Edition 26.3.

### Profiles

- New servers now start with the `paper` profile: they behave like a default Paper server.
  Set `profile = "vanilla"` in `hybrid.toml` (or `HYBRID_PROFILE=vanilla`) for behaviour
  that aims to match Vanilla as exactly as possible. An existing `hybrid.toml` without a
  `profile` gets `profile = "vanilla"` written into it once, so existing servers keep their
  behaviour.
- New `crowd` profile for thousands of players in one place: the `performance` profile plus
  crowd mode (`performance.crowd`), in which far players move less smoothly, each player sees
  only the nearest players and the locator bar updates less often.
- The `performance` profile throttles mob AI: mobs away from players think less often, brain
  sensors scan less often, employed villagers that cannot walk away skip their brain while
  trading, and items resting on the ground tick in full only every few ticks. `vanilla` and
  `paper` keep Vanilla's behaviour.
- The `performance` profile now builds on `paper` (exploit fixes, anti-Xray, Bukkit-style
  commands included), spawns per mob category at its own interval and uses a simulation
  distance of 8.

### Gameplay

- Enchantments are read from Vanilla's data, with their world effects: tick and
  location_changed effects, mob summons, team joins, hit_block on digging and conditional
  projectile_spawned effects.
- Console command feedback and errors are logged as `System chat: <text>` like Vanilla, and
  `execute in` from the console continues at once.
- Light is updated in chunks that a neighbour's features (trees and other decorations) write
  into, so the light is right where features cross chunk borders.
- More behaviour checked tick by tick against Vanilla 26.3, with fixes: commands, trading,
  block entities, menus, maps and item frames, horses, bees, foxes, pandas, pistons,
  collisions, points of interest and minecarts.
- A player whose spectator camera changes sees the right entities again.

### Performance

- The server starts much faster: terrain generators are built in the background, data is
  loaded in parallel and the initial spawn search works again.
- Less memory: cached chunk packets are kept compressed only, idle buffers and per-load
  leftovers are returned when the server is empty, scheduled ticks and structure templates
  are stored more compactly, advancements are read only while players are online, and the
  allocator gives memory back on every thread; the low-memory allocator options are built
  into every binary, not only into the Docker image.
- Faster world generation and light (ore veins, sky light, reused job buffers that are
  freed when idle), still bit-exact with Vanilla.
- Mobs in large numbers cost less: faster crowd queries and path searches, tick-exact.
- Crowds of players cost less: player collisions, pressure plates and entity visibility are
  worked out in parallel, with the same packets as on one thread; one copy less per network
  batch, and `performance.threads.network = 0` now means one thread per two cores.

### Server and plugins

- Paper and Spigot plugins: the Bukkit layer 0.1.3 runs more plugins (Folia schedulers, the
  Log4j console, creating and unloading worlds, many more API methods, the help map) and needs
  less memory (a Java heap that shrinks while the server is idle); the first joins after the
  start are faster.
- Bedrock: when a client rejects a packet, the server now logs which one before the connection
  closes, so join problems can be traced.
- Docker: `latest` now follows the newest release.
- The repository is ready for contributors: contributing guide, security policy, code of
  conduct, issue and pull request templates.

## 0.1.0-beta.3

Minecraft Java Edition 26.3.

### Gameplay

- Mobs much closer to Vanilla 26.3: zombies and their reinforcements, skeletons, endermen,
  charged creepers, creakings, the wither, the warden, breezes, striders, happy ghasts,
  guardians, bats, raiders, ravagers, hoglins and piglins; leashes, tempting, panic, shoulder
  riding, babies with their own size, mob riders steering their mounts, zombie horsemen.
- Combat: melee and projectile hits on every entity, sweeping, spear stab and Lunge, critical
  hits like Vanilla, end crystals hit by projectiles and melee, death messages with entity names.
- Items: patched and normalised item components, spawn eggs with entity data, tridents,
  throwables, firework rockets, debug stick, locks matching custom data, enchantments on mob
  equipment drops, item entities and stuck arrows like Vanilla.
- Blocks: mining, block physics, dispensers, spawners, copper chests, sculk, berries, beacons,
  cauldrons and more; block contact of orbs, TNT, minecarts and boats; boats in bubble columns.
- Fluids, light and world generation checked against Vanilla over many seeds, with fixes.
- Advancements: effect sources, explosion causes, location, player and item predicates.
- Death: the cursor stack, crafting grid and open menu drop like Vanilla.

### Performance

- Faster world generation (SIMD noise, shared aquifer cells, faster ores and features), still
  bit-exact with Vanilla, and a faster chunk pipeline; the shared world generation caches stay
  within a memory bound.
- Crowds of players and mobs cost less: connections are written once per tick, effects and
  advancement checks run in parallel, cheaper collisions, pushes and entity queries, faster
  locator bar and entity tracking.
- Faster spawning and random ticks; tile region mode is on in the `performance` profile.
- Compute workers run at a lower priority by default, so the tick thread comes first; on weak
  hardware the network threads and read cache follow the memory budget.

### Server and plugins

- Paper and Spigot plugins: drop the jars into `plugins/` and start. The server installs the
  Bukkit layer and, if needed, a Java runtime by itself, also in Docker, on Windows and macOS.
- New `/hybrid` (`/vl`) admin command: status, TPS, MSPT, profiler, chunks, entities,
  memory, config reload and connection debug; `/plugins` and `/version` like Paper.
- Console with a line editor, prompt and colours on every terminal; a clear message and a
  console prompt when the EULA is not yet accepted (the Windows window stays open).
- Bans, whitelist and a full server are refused during login like Vanilla.
- `/give` accepts every item component.
- Plugin ABI 1.12: entity network ids, plugin commands registered after load, read-only world
  access in level hooks, explosion and piston block lists.
- Protocol: the remaining packets of Vanilla 26.3, including locator bar waypoints.
- Bedrock: anvil, enchanting, smithing, stonecutter, grindstone, beacon, loom, lectern and mount
  menus, enchantments and potions on items, teams; NetherNet no longer stalls on large batches.
- Older clients: respawn works, new mobs appear as stand-ins, related items are shown.

## 0.1.0-beta.2

Minecraft Java Edition 26.3.

### Gameplay

- Death and respawn like Vanilla: kill credit, death messages, sleeping, beds, respawn anchors
  and spawn points.
- Dispensers build golems and withers, use spawn eggs, buckets, fire charges and more;
  droppers and crafters reach every container; jukeboxes and shelves are containers.
- Many more items and blocks behave like Vanilla: tools, bone meal, wax, buckets, bottles,
  throwables, elytra, totems, tridents, maces, fishing, fireworks, shields, pots and sherds,
  hanging signs, suspicious blocks, waterlogging, sponges, dripleaf, turtle eggs, kelp, coral.
- Block contact for every entity (pressure plates, tripwires, cactus, cobwebs, lily pads) and
  falling block damage; step and fall sounds.
- Mobs: many more mob mechanics tick-exact with Vanilla (egg laying, sheep dyeing, lightning
  conversions, leashes on fences, piglins guarding containers, ominous trial spawners, animal
  sound variants).
- Vehicles carry their passengers through portals; the End dragon fight starts and ends
  correctly; `/kill` and `/summon` work on the dragon and all mobs like Vanilla.
- All advancement triggers and statistics of Minecraft 26.3, with rewards like Vanilla.
- Loot tables: better compatibility, `set_components` and `/loot spawn`.
- Container locks on block entities; custom dimensions from data packs; several independent
  worlds on one server.

### Performance

- World generation about 1.6x faster per core, still bit-exact with Vanilla.
- Faster light updates after block changes and faster chunk delivery while all workers are busy.
- Mob activation range for far-away mobs (configurable), cheaper
  despawn checks and path finding; dense crowds cost less network time.
- Lower memory use: memory is given back while the server is empty, world generation data
  and structure templates load on demand.
- Runs on very weak hardware: respects CPU quotas, one core plays smoothly.
- Linux archives and the Docker image include an x86-64-v3 (AVX2) build that is picked
  automatically on CPUs that support it.
- Optional tile region mode: natural spawning and random ticks on several cores.

### Server and plugins

- Plugin ABI 1.10: many new events (player, entity, block, chunk, world, inventory), entity,
  world, menu, item, scoreboard, boss bar and registry API, packet listeners, custom goals and
  world populators.
- New anti-cheat rule `anticheat.digging.fast-break-check`.
- Proxy: BungeeCord forwarding, `send`/`alert`/`reload` and a console; it tries each server
  once and shows the server's kick reason.
- Bedrock: clients can also join over NetherNet (WebRTC); containers, crafting, block
  entities, sidebar and item names; every connection attempt is logged.
- Older clients: recipe book, stonecutter, advancements and book and container items.
- Safer world storage: full disks and damaged files no longer lose data, world conversion
  can resume.
- Pterodactyl and Pelican: a simple and an advanced egg, one image per Minecraft version.

### Building from source

- The Vanilla data is no longer part of the source: the build downloads Mojang's official
  server jar and extracts the data from it (a JDK is downloaded too if none is installed).

## 0.1.0-beta.1

The first public release, for Minecraft Java Edition 26.3.
