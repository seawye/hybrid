# Changelog

The changes of each Hybrid release for players and server owners; the GitHub release of a
version shows its section.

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

- Bundles Hybrid Bukkit Layer 0.1.43 for Windows and Linux x86_64. The upstream 0.1.46 library lacks the Hybrid entry points.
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
