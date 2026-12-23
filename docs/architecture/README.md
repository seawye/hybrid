# Architecture guide

This guide is for everyone who changes Hybrid or builds on it: contributors, embedders and
forks. It says what each crate does and where its boundaries are, who owns which state, how one
tick runs, where Hybrid is meant to be extended, and how to add a mechanic or a crate without
blurring the structure. The pages next to it go into detail:

- [Server, configuration and tick loop](server-and-config.md)
- [Embedding the server](embedding.md)
- [World access: reads, writes and chunk loads](world-access.md)
- [Parallel chunk ticks](parallel-chunk-ticks.md): parallel work inside one world's tick
- [Plugin world access](plugin-world-access.md): how plugin calls reach the world that owns their subject
- [Journal cut](journal-cut.md): what a commit writes of entities and block entities
- [Players changing worlds](travel.md): portals, respawns, pearls and teleports in one hand-over step
- [Worlds: formats, layouts, saving and backups](../worlds.md)
- [Plugin development](../plugins.md) and [plugin concepts](../plugins-concepts.md)

Hybrid is one Cargo workspace. Crates live in `crates/`, developer tools in `tools/` and
`xtask/`, example plugins in `examples/`.
`plugins.lock` pins the repositories and commits of [voice chat](../voice.md),
[tab-list numbers](../tablist.md), [chunk trimming](../worlds.md#trimming-barely-visited-chunks)
and [distant terrain](../distant.md).
The voice chat plugin owns its UDP socket, players and audio channels on one thread of its own;
other plugins reach its audio only through the host's `hybrid.audio` interface, which keeps
each consumer's handles and closes them when the consumer is disabled.
Host tests and packaging resolve those sources through `scripts/plugin-source.py`.
All four plugins ship separately and load only when installed in `plugins/`.

## Principles

- **Vanilla parity in game, freedom inside.** Everything a player can observe follows Vanilla:
  the same random calls in the same order, the same tick order. How the server gets there
  (data layout, threads, storage) is free. Parity is enforced by tests that run the same
  scenario in Mojang's server and in Hybrid and compare every tick
  ([development guide](../development.md#parity-tests)).
- **Deviations are rules.** Every behaviour that differs from Vanilla, and every setting, is one
  declaration in the rule catalogue of `hybrid-config`, with a value per profile. The
  `vanilla` profile deviates only to close security holes.
- **One owner per piece of state.** Every piece of game state has exactly one owner at a time
  (see [Who owns what](#who-owns-what)). Code takes the owner it works on as an argument; there
  is no global game state.
- **Replaceable systems (slots).** The scheduler, chunk storage, chunk generator, light engine,
  entity tracker and player data store are slots: traits with one built-in implementation that a plugin or an
  embedding program can replace at startup. The server calls the filled implementation
  directly; there is no extra indirection on hot paths.
- **Batches and fan-out.** Work is done once and shared: a chunk or entity update is encoded
  once and sent to every viewer; storage reads and writes go in batches.
- **Untrusted input is bounded.** Packets, NBT and stored files are decoded under size and
  depth budgets; errors are reported per connection or per chunk instead of panicking.
- **The operating system behind one crate.** Only `hybrid-platform` (and the program shells)
  talk to the operating system, so a new target is one backend.

## Layers

Dependencies point down only: a crate may use crates of its own layer or of lower ones, never of
a higher one. `cargo xtask lints` checks this against the layer table in
`xtask/src/layer_check.rs`; a new crate names its layer there.

```mermaid
flowchart TB
    server["Server: hybrid-server (tick loop, world threads, wiring), hybrid-command-exec, hybrid-plugin-bridge, hybrid-server-state, the shells hybrid, hybrid-embed and hybrid-web, the harness hybrid-test"]
    edge["Edge: hybrid-net, hybrid-multiversion, hybrid-bedrock, hybrid-proxy"]
    game["Simulation: hybrid-game"]
    gamedata["Game data: hybrid-gamedata"]
    rules["Rules: hybrid-block, hybrid-item, hybrid-worldgen"]
    data["Data and formats: hybrid-world, hybrid-chunk, hybrid-light, hybrid-storage, hybrid-datafix, hybrid-protocol, hybrid-datapack, hybrid-config, hybrid-data, hybrid-command, hybrid-plugin-host"]
    base["Foundation: hybrid-base, hybrid-platform, hybrid-macros, hybrid-nbt, hybrid-datagen, hybrid-abi, hybrid-plugin (SDK), hybrid-handover"]
    server --> edge
    server --> game
    game --> gamedata
    gamedata --> rules
    rules --> data
    data --> base
```

The network edge sits above the simulation so that the game can never reach a connection.

Inside `hybrid-game`, `GAME_LAYERS` checks the following order from the bottom up.
A module can use its own layer and the layers below it.

| Layer | Responsibility |
| --- | --- |
| Foundation | Item and block facts, rules, seeds, packet sinks, event payloads and queued output |
| World state | `state` owns the definitions of `Level`, `Entities`, kind stores, player and mob data, and the callback signatures stored with them |
| Hooks | World views and plugin hook access |
| Events | Building and firing gameplay, inventory and entity events |
| Mechanics | Shared operations such as slot transfers, inventory, status effects, equipment and maps |
| Contracts | `actions` declares the synchronous operations mechanics need from higher layers |
| World queries | Read entity NBT and expose the level for collision checks |
| Simulation | Live block, mob, player, level and other interacting behaviours |
| Integration | `integration` binds the contracts. Entity dispatch, plugin state access and cross-world presence also live at this layer |

Use `crate::state::{Level, Entities, MobData, PlayerData}` for shared types. The state modules
are grouped by domain. Stored callbacks borrow the types in `state::callback::WorldTypes`.
The parent module binds those types to the world's stores and live tick contexts.

Share data and queries below their callers. When an operation needs a higher layer, import
the relevant trait and call it on `actions::Game`. For example, a spawner calls
`Game::add_mob_with` through `Spawn`. The implementation delegates to mob spawning and
returns the result immediately, so cancellation still precedes any success effects.
These calls use static dispatch on the owning world thread.

The layer check rejects cycles both between top-level game modules and between domains in
`state`. It follows explicit production paths and named imports at each graph root.
Keep those modules in separate files so dependencies have an unambiguous owner.

The other crates use `hybrid-game` through its facade: the top-level modules. A top-level
module keeps its child modules `pub(crate)` and re-exports by name what the other crates use, so
`hybrid_game::mob::Kind` or `hybrid_game::player::joined_message` names an item wherever
it lives inside `mob` or `player`. Where two children use the same name, or a name only reads
well next to its module (`tick`, `get`, `apply`), the re-export carries the child's name in
front (`mob::spawn_tick`, `player::spectator_tick`). No glob re-exports: an item defined in the
top-level module would hide a glob's item of the same name without a word. A few children stay
public namespaces because their items are a family named by the module (`hooks::codes`,
`level::update`, `effect::attribute_map`, `player::using`), and some deeper ones are re-exported
as such (`block::test_instance`, `mob::plugin_goals`, `mob::plugin_state`). `cargo xtask lints`
(`xtask/src/facade_check.rs`) fails on a public child that is not one of these namespaces and on
a path of another crate through a child module (`hybrid_game::mob::fam::…`).

## Crates

The table is the documented layering. `cargo xtask lints` checks that it names every crate in
`crates/` with exactly the workspace crates it depends on (dev- and build-dependencies do not
count): a new crate or a new dependency between two crates changes this table in the same
change.

| Crate | Depends on | Role and boundary |
|---|---|---|
| `hybrid-platform` | — | The one place of the core that talks to the operating system: clock, threads, limits, system random, files, sockets, HTTP, environment, the process (its id and program, programs it starts, the descriptors a restart hands over), libraries loaded at run time, fatal fault handlers, stack samples of running threads; the WASI build's allocator. Backends (`native`, `wasi`) chosen at compile time. |
| `hybrid-handover` | `hybrid-platform` | Hands a world between owner threads without deadlock: the per-world request slot, lending a held world to a waiting caller, and `owner_wait` for every blocking wait of a world owner (with the chain report of long waits). Holds the only `unsafe` of this handover and its soundness argument. |
| `hybrid-base` | `hybrid-platform` | Java-exact maths and random generators (`mth_next_int`), positions (`BlockPos`, `ChunkPos`, `SectionPos` with their packed longs; the protocol uses the same types), bounding boxes, slot maps, bit sets, the per-tick arena, ordered work (`order`). No Minecraft data. |
| `hybrid-macros` | — | `#[derive(Packet)]`, the rule catalogue and behaviour tables. |
| `hybrid-datagen` | — | Build-time generator: extracts Mojang's data from the server jar pinned in `data/vanilla/version.toml` into a per-machine cache and writes the tables of `hybrid-data`. |
| `hybrid-data` | `hybrid-base` | Generated tables: block states and their facts, shapes, registries, protocol ids, entity and item facts. Block state properties are read and set through generated typed handles (`block::property::FACING: Property<Direction>`, `BlockState::get/set/with`) resolved through per-block slot tables; access by property name (`*_by_name`) is only for names that come from data (NBT, commands, data packs). Owns the identifier rule (`ident`: `qualify`, `qualify_entry`, `HolderSetRef`, like `Identifier.parse`); no other crate adds `minecraft:` by hand (`cargo xtask lints`). Vanilla's names are generated constants: `names::<registry>::<NAME>` for the entries of every static registry, the built-in entries of the data-driven ones and the registry names, and typed tag handles (`tags::<registry>::<TAG>`, one bit lookup for items, blocks and entity types); a misspelt or removed name does not compile, and `cargo xtask lints` rejects `"minecraft:..."` literals outside a short list of names that are no registry entry. |
| `hybrid-nbt` | — | NBT and SNBT with a budgeted streaming reader and writer. The one place for NBT conventions: UUIDs as int arrays (`uuid`, `Tag::uuid`), Java's boolean reads (`Tag::as_bool`, `Compound::get_bool`) and JSON → NBT (`json`, feature `json`: `convert` is Vanilla's `JsonOps` conversion for pass-through NBT, `to_nbt` for typed codecs). |
| `hybrid-config` | `hybrid-data`, `hybrid-platform` | `server.properties`, `hybrid.toml`, profiles and the rule catalogue. |
| `hybrid-protocol` | `hybrid-base`, `hybrid-data`, `hybrid-macros`, `hybrid-nbt`, `hybrid-platform` | The Java protocol without I/O: primitives, framing, packets, text components, compression. |
| `hybrid-chunk` | `hybrid-base`, `hybrid-data` | The in-memory chunk: paletted sections, light, heightmaps, chunk packet encoding; the contracts of the chunk storage, chunk generator and light engine slots. |
| `hybrid-datapack` | `hybrid-data`, `hybrid-platform` | Data packs: dynamic registries, tags, recipes, loot tables, advancements, world generation settings. Owns the Vanilla pack in the cache and its one-file bundle (`files`: the mount table every data pack reader lists and reads through). |
| `hybrid-datafix` | `hybrid-data`, `hybrid-nbt` | Data fixers: stored records of older Minecraft versions (chunks, entities, players, saved data, structure templates) upgraded to the current data version. Pure NBT to NBT, no files. |
| `hybrid-world` | `hybrid-base`, `hybrid-chunk`, `hybrid-config`, `hybrid-data`, `hybrid-handover`, `hybrid-platform` | World runtime without gameplay: chunk map, tickets, chunk scheduler, block access and updates, scheduled ticks, entity store, the entity tracker slot. |
| `hybrid-block` | `hybrid-base`, `hybrid-data`, `hybrid-datapack`, `hybrid-nbt` | Block behaviour that world generation and the live world share: survival checks, shape updates, face sturdiness and faces of shapes, post-processing marks, portal shapes, the block and fluid tags it reads (`BlockSet`), the `StateExt`/`DirExt` helpers over typed properties and directions. Reads and schedules through the small `BlockLevel` trait, which the generation region and the game's `Level` implement; holds no state besides the resolved tags. |
| `hybrid-worldgen` | `hybrid-base`, `hybrid-block`, `hybrid-chunk`, `hybrid-data`, `hybrid-datafix`, `hybrid-datapack`, `hybrid-nbt`, `hybrid-platform` | Vanilla world generation: noise, biomes, surface rules, carvers, features, structures. The built-in chunk generator. |
| `hybrid-light` | `hybrid-base`, `hybrid-chunk`, `hybrid-data` | The built-in light engine. |
| `hybrid-storage` | `hybrid-base`, `hybrid-chunk`, `hybrid-data`, `hybrid-datafix`, `hybrid-nbt`, `hybrid-platform` | Persistence: the own world format and Anvil, entities, POI, player data, `level.dat`, folder layouts, conversion, backups; the built-in chunk storage on the disk I/O threads. |
| `hybrid-command` | `hybrid-data`, `hybrid-nbt`, `hybrid-protocol` | Brigadier-compatible command tree, argument parsers and suggestions. No command logic. |
| `hybrid-abi` | — | The plugin and embedding C ABIs v1: `#[repr(C)]` records, function tables, event kinds. Append-only. |
| `hybrid-keys` | — | Vanilla's registry entry and tag names as typed constants (`Name<registry::Block>`) for plugins, native and WebAssembly alike; no dependencies, `no_std`. Built from `names.txt`, which `cargo xtask keys` writes from the pinned data (removed names stay deprecated until the next ABI major). |
| `hybrid-plugin` | `hybrid-abi`, `hybrid-keys` | The Rust SDK plugins are written with. |
| `hybrid-plugin-host` | `hybrid-abi`, `hybrid-handover`, `hybrid-nbt`, `hybrid-platform` | Loads plugins, runs their callbacks on the right owner, isolates crashes and hangs. Knows the ABI, not the game: the server fills its world access. |
| `hybrid-item` | `hybrid-base`, `hybrid-data`, `hybrid-nbt`, `hybrid-protocol` | Items as values: `ItemStack` and its data components, item NBT and names, consumables, status effect and potion data, attribute modifiers, damage types and the typed tags of the data packs (`GameTags`). Reads no level: rules that need the loaded data packs take a `TagSource` (implemented by the game data) as a generic argument. |
| `hybrid-gamedata` | `hybrid-base`, `hybrid-block`, `hybrid-chunk`, `hybrid-command`, `hybrid-config`, `hybrid-data`, `hybrid-datapack`, `hybrid-item`, `hybrid-nbt`, `hybrid-platform`, `hybrid-protocol`, `hybrid-world`, `hybrid-worldgen` | The game data of a server (`GameData`) and its evaluation: typed tag lookups, loot tables, predicates, recipes and the recipe book, enchantment definitions and effects, advancement predicates, trades, environment attributes, statistics, particle options, explosion settings and the other dynamic registries (spawner data, variants, jukebox songs, instruments, banner patterns, int providers). Reads no level: evaluation reaches the world through small traits (`LootWorld`, the predicates' `World`, `AdvancementProgress`, `TagSource`) that the game implements; level-reading methods of its types live in the game as extension traits (`RollLoot`, `BlockTestExt`, `StateProviderExt`, `StatEventsExt`). Feature `test-support`: the Vanilla game data for tests. |
| `hybrid-game` | `hybrid-base`, `hybrid-block`, `hybrid-chunk`, `hybrid-config`, `hybrid-data`, `hybrid-datapack`, `hybrid-gamedata`, `hybrid-item`, `hybrid-macros`, `hybrid-nbt`, `hybrid-platform`, `hybrid-protocol`, `hybrid-world`, `hybrid-worldgen` | Gameplay: the level (`Level`), block behaviours, entities and mob AI, physics, items, inventories, players, the commands' syntax. Game events reach plugins through the `GameHooks` trait, keyed by the game's own event kinds and codes (`hooks::EventKind`, `hooks::codes`); the plugin bridge maps them to the ABI's numbers (`hybrid_plugin_bridge::game_codes`, guarded by a test that they stay equal). Starts no threads and opens no connections. |
| `hybrid-multiversion` | `hybrid-base`, `hybrid-data`, `hybrid-nbt`, `hybrid-protocol` | Translation of older clients' packets to the server's version and back. |
| `hybrid-net` | `hybrid-base`, `hybrid-data`, `hybrid-datapack`, `hybrid-multiversion`, `hybrid-nbt`, `hybrid-platform`, `hybrid-protocol` | The network pipeline on its own small async runtime: listener, connection states, authentication, compression, encryption, rate limits; plain HTTP requests on the game port go to the plugins' HTTP handlers (`http`, owner of those connections) and Bedrock's signaling. The game never touches the runtime. |
| `hybrid-bedrock` | `hybrid-base`, `hybrid-data`, `hybrid-item`, `hybrid-nbt`, `hybrid-net`, `hybrid-platform`, `hybrid-protocol` | The Bedrock frontend: RakNet, Xbox Live login and Bedrock ↔ Java translation over virtual connections. |
| `hybrid-server-state` | `hybrid-base`, `hybrid-config`, `hybrid-data`, `hybrid-datapack`, `hybrid-game`, `hybrid-gamedata`, `hybrid-nbt`, `hybrid-net`, `hybrid-platform`, `hybrid-protocol`, `hybrid-storage`, `hybrid-world`, `hybrid-worldgen` | The parts of the server-wide state without logic dependencies: who is online and may join (`Roster`: player list, operators, bans), the game state all worlds share (`WorldState`: level data, dimensions, game data) and the tick rate (`Ticking`), with `WorldId`. Data and small accessors; the server composes them into its `Global`. |
| `hybrid-command-exec` | `hybrid-abi`, `hybrid-base`, `hybrid-block`, `hybrid-chunk`, `hybrid-command`, `hybrid-config`, `hybrid-data`, `hybrid-datapack`, `hybrid-game`, `hybrid-gamedata`, `hybrid-item`, `hybrid-nbt`, `hybrid-net`, `hybrid-platform`, `hybrid-plugin-host`, `hybrid-protocol`, `hybrid-server-state`, `hybrid-storage`, `hybrid-world`, `hybrid-worldgen` | Command execution: the Vanilla commands of players, the console, RCON, command blocks and functions run against a `Level` and the state parts they may use (`Parts`: roster, world, systems, ticking). Owns `Systems`: the game systems (scoreboard, functions, tags, advancements, game tests, boss bars, command storage), the data packs and the command tree. Reaches the rest of the server only through the `CommandFrame` trait (plugin events, console texts, `/hybrid`, saving, stopping) and a world on its owner through `WorldPorts`. |
| `hybrid-plugin-bridge` | `hybrid-abi`, `hybrid-base`, `hybrid-bedrock`, `hybrid-block`, `hybrid-chunk`, `hybrid-command`, `hybrid-command-exec`, `hybrid-config`, `hybrid-data`, `hybrid-datapack`, `hybrid-game`, `hybrid-gamedata`, `hybrid-handover`, `hybrid-item`, `hybrid-multiversion`, `hybrid-nbt`, `hybrid-net`, `hybrid-platform`, `hybrid-plugin-host`, `hybrid-protocol`, `hybrid-server-state`, `hybrid-storage`, `hybrid-world`, `hybrid-worldgen` | The plugin bridge: fills the plugin host's world, entity, player and server access from the game, fires game events to plugins (`Hooks`, `WorldHooks`, `game_codes`), plugin commands, tasks, client views, the Java plugin runtime. Owns the `plugin` part of `Global` (`PluginParts`) and reaches the rest of the server only through the `PluginFrame` and `PluginPorts` traits. |
| `hybrid-server` | `hybrid-abi`, `hybrid-base`, `hybrid-bedrock`, `hybrid-block`, `hybrid-chunk`, `hybrid-command`, `hybrid-command-exec`, `hybrid-config`, `hybrid-data`, `hybrid-datapack`, `hybrid-game`, `hybrid-gamedata`, `hybrid-handover`, `hybrid-light`, `hybrid-multiversion`, `hybrid-nbt`, `hybrid-net`, `hybrid-platform`, `hybrid-plugin-bridge`, `hybrid-plugin-host`, `hybrid-protocol`, `hybrid-server-state`, `hybrid-storage`, `hybrid-world`, `hybrid-worldgen` | Wires everything: startup, slots (`ServerBuilder`), tick loop, world threads, compute pool, the server's own commands (`/hybrid`), the `CommandFrame` of command execution and the `PluginFrame` of the plugin bridge, autosave, shutdown, watchdog. |
| `hybrid` | `hybrid-base`, `hybrid-config`, `hybrid-data`, `hybrid-net`, `hybrid-platform`, `hybrid-plugin-host`, `hybrid-protocol`, `hybrid-server`, `hybrid-storage` | The program shell: command line, logging, terminal, allocator, control socket, update handover. Everything else goes through `hybrid-server`. |
| `hybrid-proxy` | `hybrid-base`, `hybrid-bedrock`, `hybrid-config`, `hybrid-multiversion`, `hybrid-net`, `hybrid-platform`, `hybrid-protocol` | The proxy program in front of several servers. |
| `hybrid-embed` | `hybrid-abi`, `hybrid-net`, `hybrid-platform`, `hybrid-protocol`, `hybrid-server` | The [embedding boundary](embedding.md) owns server and connection handles and translates C calls into server operations. |
| `hybrid-web` | `hybrid-config`, `hybrid-platform`, `hybrid-server` | The web shell: the server in a browser tab (`wasm32-wasip1-threads`) with its JavaScript host in `web/` (WASI over the tab's private file system, streams to the relay over WebSocket); installs the platform's WASI allocator. |
| `hybrid-test` | `hybrid-base`, `hybrid-block`, `hybrid-chunk`, `hybrid-config`, `hybrid-data`, `hybrid-datapack`, `hybrid-game`, `hybrid-gamedata`, `hybrid-item`, `hybrid-light`, `hybrid-nbt`, `hybrid-protocol`, `hybrid-server`, `hybrid-storage`, `hybrid-world`, `hybrid-worldgen` | Test harness: headless worlds, parity scenarios against Vanilla, goldens. |

## Who owns what

One thread owns a world at a time: its world thread when the worlds tick in parallel, the server
thread when they tick one after another. Parallel work inside a world's tick (tick phase helpers,
parallel chunk ticks, path searches) is fork-join under that owner: the jobs read
the world or work on parts the owner lends them, and the owner applies the results. A world is
never split between owning threads.

| State | Owner | Where | How others reach it |
|---|---|---|---|
| The server loop: tick counter, worlds, autosave, network handle, player data store | The server thread | `Server` (`hybrid-server`) | `ServerHandle::run_global` queues a task for the next global phase. |
| Game rules, weather, clocks and difficulty | `WorldValues` in `Level::values`: one shared by all worlds, or one per world (`worlds.separate-values`) | `LevelState` for the main world and all worlds that share it, `Dimensions` for a world's own | Atomics behind an `Arc` each world holds: read without a lookup or lock, changed in the global phases. |
| Server-wide state: player list, game time, scoreboards, command tree, data packs, structure templates, the plugin host | Shared, changed in the global phases | `Global` (`hybrid-server`), behind `Arc` with atomics and short locks | Read from any thread; worlds read it during their tick. |
| Game systems: scoreboard, functions, tags, advancements, game tests, boss bars, command storage, data packs, the command tree | Command execution | `Systems` (`hybrid-command-exec`), the `systems` part of `Global` | The server reaches it only through `Global`; a data pack reload is orchestrated by the server and writes through the methods of `DataPacks`. |
| What commands reach of the server: plugin events, console texts, `/hybrid`, saving, stopping, survival effects | The server | The `CommandFrame` trait (`hybrid-command-exec`), implemented by `Frame` | Command code gets `&dyn CommandFrame` in `Env` and in every `CommandSource`; a world on its owner as `&mut dyn WorldPorts`. |
| The server's own tools: the `ServerHandle`, the operator tools (backups, pregeneration, the storage side of trims, restarts, schedules) | The server | `Frame` (`hybrid-server`), behind `Arc` next to `Global` | Handed to the worlds, the tick context, the plugin services and the command sources together with `Global`. |
| A world: its players' connections, tracking, chunk sending, tickets of players, portals and plugins, survival and mob managers | The world's owner thread | `ServerWorld` (`hybrid-server`) | `ServerHandle::run_in_world` and `TickContext::in_world` queue a task on the world's owner. |
| A world's game state | The world's owner thread | `Level` (`hybrid-game`), inside `ServerWorld` | Code of the world's tick gets `&Level` or `&mut Level`; the read view (`Level::view`) may be shared while nobody writes ([world access](world-access.md)). |
| Game time and clocks | The server's game time and clocks: the global phases (the overworld's tick advances them); a world's copy: the world's owner | `LevelState::game_time` and `clocks()` (`hybrid-server-state`); per world `Level::game_time` | A world sets its copy once per phase (`Level::set_game_time`: packet time, then level time) and code in the world's tick reads the level's (`Level::game_time`, `Entities::game_time`), never the shared atomic another world may be advancing. Clock ticks through `Clocks::total_ticks` / `overworld_ticks`. |
| Chunks, tickets, scheduled block and fluid ticks | The world's owner | `Level::chunks` (`hybrid_world::chunks::Chunks`) | Through the level. A chunk being generated or lit belongs to its job on the compute pool until it joins the world. |
| Block entities | The world's owner | `Level::block_entities` | Through the level. |
| Entities, players included | The world's owner | `Level::entities` (`hybrid_game::entities::Entities` over `hybrid_world::entity`) | Through the level. An entity changing worlds is handed over after the world phase, in world order. `Entities::store` is public: the journal cut's marks are set by the section index and the `Tracked` fields themselves, whatever path writes ([journal cut](journal-cut.md)). |
| Providers of the standard contracts between plugins (placeholders, economy, groups, protection) | The plugin host | `Services` (`hybrid-plugin-host`, `services.rs`), ordered by priority | A call copies the provider out under a short lock and calls it without one, from any thread; the provider keeps its own data. |
| The plugins' translations of their own text keys and the players' locales (`hybrid.translations`) | The plugin host | `Translations` (`hybrid-plugin-host`, `translations.rs`) in its packet listeners: per-plugin patterns under one lock, a published `Catalog` (`ArcSwap`), the locales from `PLAYER_CLIENT_OPTIONS` | Network threads load the catalog and render, after the listeners of a clientbound play packet, the bodies whose `translate` strings name a registered key (decode, render, encode); without patterns the host wants none of these packets. |
| Stored files | The storage service | `hybrid-storage` (`IoPool`, `RegionStore`) | Asynchronous requests from any thread; one owner per region file at a time. |
| Players without a client (bot plugins' players, `hybrid.fakeplayers`) | Their world's owner, for joining and quitting too | `MemoryConnection` (`hybrid-server/src/players/memory_connection.rs`), a `PacketSink` that drops what is sent and confirms teleports; `ServerWorld::place_fake` and `remove_fake` (`world/fake_players.rs`); the player list entry's `fake` flag marks them | The whole world places and removes them (the normal join and quit paths without login checks): at once for callbacks that hold it, handed over (H) to other threads, as a write queued to the next phase boundary (W) for an event inside its step. The player list entry reserves the UUID (one atomic check and insert) before the saved data is read, so no second player or copy of its data can exist. Their input is client packets through `network.receive`, validated like a client's. |
| Sockets and connection state | The network runtime | `hybrid-net` | Decoded packets are queued for the player's world; the world writes encoded packets to the connection's sink. |
| Game data: typed tags, loot tables, enchantments, recipes, trades, mob variants | The server; replaced as a whole on a data pack reload | `GameSlot` in `WorldState::game_data` (`hybrid-server-state`), an `Arc<GameData>` (`hybrid_gamedata::GameData`) | Each world's owner copies the current `Arc` into its level before it handles a world message (`Level::game_data`); code outside a level gets `&GameData` as an argument or in its context (`Env`, `PlayContext`). Tags are resolved once at load into typed handles and bit sets (`GameData::tags`). |
| Entity, sound and parity seeds | The world's owner | `Level::seeds` (`hybrid_game::seeds::Seeds`) | Through the level and the contexts. Unique seeds come from a lock-free counter; the parity stream of recorded runs is one shared instance the harness hands to all levels of a world. |
| Configuration | The server | `Config` (`hybrid-config`) | World rules are an `Arc` swapped between ticks on a reload. |
| Plugin state | Each plugin | `hybrid-plugin-host` | Callbacks run on the owner of their subject with a context ([plugin concepts](../plugins-concepts.md)). |
| Entity state plugins set (Paper/Bukkit API) | The world's owner | Side tables of `Level::entities`, types in `hybrid_game::plugin_state` | Through the plugin bridge on the world's owner. Only entities that have any keep an entry. |
| Journal cut marks: which entity and block entity records changed in items since they were written | The world's owner | `Tracked` fields and `TrackedMap` side tables, `Entities::cut`, the section index's member marks, `BlockEntities::written_seq`, `Level::record_cut` | Set by the storage types themselves on every mutable access; read and cleared only by the level's save paths ([journal cut](journal-cut.md)). |
| Synched data items set since the last update (Vanilla's dirty items: a value set and reset, `set` with `forceDirty`) | The world's owner | `EntityStore::forced_data`, a sparse map of item bits by entity (`hybrid_world::entity`) | Set by `EntityMut::force_data_item`, which `set_flags` (a shared flag byte change) and `set_fixed_pose` call and game code calls for a forced item (`stopFallFlying`, a display's interpolation start on a data load). Read by `DataSync` (`hybrid_game::player`) while the fan-out encodes `set_entity_data`: such an item is sent whatever its value. Cleared by the world after the fan-out of `send_entity_changes`, every tick, and per entity on despawn. |

`Global` is split into named parts, each with the one owner its doc comment names:
`roster` (login and the player handling), `world` (the level and world handling), `systems`
(command execution, `hybrid-command-exec`), `ticking` (the tick loop), `diagnostics`,
`plugin` (the plugin bridge, `PluginParts` of `hybrid-plugin-bridge`) and `edge` (the network layer). `roster`, `world` and `ticking`
are types of `hybrid-server-state`; command execution sees these and `systems` as `Parts`,
and the rest of the server only through its `CommandFrame`, a trait whose methods are grouped
by purpose and hand out no server internals as a whole. The plugin bridge likewise sees the server
only through `PluginFrame` (server-wide, implemented by `Frame`) and `PluginPorts` (one world,
implemented by `ServerWorld`); its event paths take the parts and the `Level` directly, without
dynamic calls. Others read a part; only its owner changes it.
`Global` holds game state only. What needs the running server, its handle or the operator
tools lives in `Frame`, which the server owns and shares next to `Global`: code that queues work
on the server or on another world, or drives an operator tool, takes a `Frame` parameter
instead of reaching it through `Global`. New server-side tools go into `Frame`, new shared game
state into the part of its owner.

Process-wide `static`s hold only immutable tables, caches (such as the mounted data pack bundles,
keyed by their file path), registries the C ABI needs, the process salt of unique seeds and
per-thread scratch buffers. Game data and seeds are never bound to a thread: they travel with the
level and the contexts.

## One tick, step by step

The server thread runs Vanilla's loop: a deadline every 50 ms (from the tick rate), catch-up
and "Can't keep up!", sprinting, and between ticks it handles messages until the next deadline.
One server tick (`Server::tick_game` in `hybrid-server/src/server.rs`):

1. **Hold or pause.** An empty server pauses after `pause-when-empty-seconds`; a running plugin
   reload holds the tick. A paused server sleeps after `performance.sleep.after`
   (`server/idle.rs`: it stops, the process becomes a small listener, a login starts it again)
   unless a loaded plugin does not declare `sleep-safe` in its `plugin.toml` or one holds it
   awake for running work (`lifecycle.keep_awake`, read through the plugin host).
2. **Global pre-phase** (server thread, `&mut Server`): global tasks.
3. **Joint input, then plugin tasks** (`Server::input_and_plugin_tasks`): the joint input
   phase when the tick has one (below), then the plugins' global tasks, always at this place,
   before the clocks: as Paper's scheduler runs after the packets that came between ticks and
   before `tickChildren` advances the time, a task a packet's handler scheduled for the next
   tick runs in this one, before the worlds tick, and sees the time the packet saw. Held ticks
   (pause, plugin reload) run the tasks without input; a reload started in step 2 still runs
   this tick's tasks before it holds, as the held ticks after it do; these ticks have no
   joint input. The joint input's cross-world work goes to the world phase as its outboxes.
   Its packet handlers see the clocks before they advance, as Vanilla between ticks; input
   handled in the world phase sees the advanced clocks (the day time only; both run on the
   same game time, `TickContext::packet_time`).
4. **Clocks and joins**: game time advances; logins that finished configuration join their
   world.
5. **World phase**: every world ticks once, in Vanilla's order (overworld, nether, end) on the
   server thread, or each on its own thread at the same time
   (`performance.tick.parallel-dimensions`). What a world asks of another world is collected
   and runs after the phase, in world order.
   **Joint input** (`server/input.rs`, `server/joint_input.rs`, run in step 3): when plugins
   listen to the events of player input, the server thread runs every world's network in
   (stage 1 below) with all worlds lent at once (`LentWorlds`), world by world, before the
   worlds tick in parallel. Each world's input runs in two parts, chat and commands ahead of the other
   packets as in Vanilla; after each part the server runs what the world queued for it: joins,
   chat, commands, plugin messages and leaves of players whose events have listeners
   (`players/joint.rs`). Their events see every world (`EventWorlds::All`), so a handler reads
   and changes other worlds and moves the player to another world at once, as on Paper; the
   request then finishes in the world the player is in. The phase runs only while such
   listeners exist and, for chat, commands and plugin messages, a request is waiting
   (`ServerWorld::decide_shared_input`); otherwise the worlds handle their input in their own
   tick and fire these events with their own world only.
6. **Global post-phase**: console commands first (Vanilla's `handleConsoleInputs` after the
   levels ticked: a command's effects show from the next tick on), then player list and server
   list data, autosave countdown, backups, scheduled operator tasks. RCON and the control socket
   run as global tasks in step 2, as Vanilla runs them as server tasks between the ticks.

One world tick (`ServerWorld::tick`, the phases in `hybrid-server/src/world/tick_phases.rs`),
on the world's owner thread:

1. **Network in**: the players' decoded packets are handled; spawns that are ready are placed.
2. **Level state**: player actions and travel, data pack functions (overworld), time sync, world
   border, weather, game rules, night skip, scheduled commands, scheduled block and fluid ticks,
   raids.
3. **Chunk source**: player tickets, ticket timeouts, plugin chunk work, post-processing of new
   chunks, natural spawning and random ticks (read-only parts on the tick phase helpers; per
   tile on the compute pool with parallel chunk ticks), custom spawners.
4. **Entities**: tracker pairing, block events, the entities in Vanilla's tick order (each
   entity's world changes are applied right after its tick; path searches of the parallel path
   phase run on the compute pool), block entities.
5. **What clients see**: light and block changes, chunk packets invalidated and re-encoded,
   entity tracking, chunk sending, player ticks, the connection tick, one write per connection.
   While plugins listen to events, each world then publishes its players' positions and
   common values (`presence::PlayerValues`, `hybrid_plugin_bridge::player_values`): a
   callback of another world reads those players as their world ended its last tick, as Paper
   shows a world that ticked before. Writes to them stay `WRONG_OWNER` there.
6. **After the tick**: overload regulator, memory relief, a save round in the time left before
   the next deadline.

Where work runs:

| Work | Thread |
|---|---|
| Tick loop, global phases | Server thread |
| A world's tick | Its owner: world thread or server thread |
| Read-only parts of tick phases, tile jobs, parallel path searches | Tick phase helpers of the compute pool (urgent queue, joined before the phase ends) |
| World generation, light, chunk encoding and compression, codec work of saves and loads | Compute pool workers (background priority queue) |
| Reading and writing region files | Disk I/O threads (`storage.io-threads`): system calls only |
| Packet reading, decoding, encoding, compression, encryption and writing | Network runtime threads |
| Plugin callbacks | The owner of their subject; background tasks on the plugin scheduler |

On a machine with fewer than two cores, background work and disk writers run between ticks only
(`TickGate`), so the tick stays smooth. Details: [server and tick loop](server-and-config.md).

## A chunk's way to the player

1. A player's view creates chunk tickets; the chunk scheduler (`hybrid-world`) asks the
   storage slot for the chunk and generates it with the generator slot when it does not exist.
   Records of older versions go through `hybrid-datafix` first.
2. Generation and light run on the compute pool. Live play schedules one chunk per step.
   Only single-worker pregeneration uses groups. With multiple workers the driver uses
   ordinary deferred tickets to preserve parallel throughput. The world's `Chunks` owns the
   ticket index, including the reach of each pregeneration ticket and the number of player
   load tickets. With no player load tickets, the chunk scheduler (`chunks/system/group.rs`)
   can bundle steps needed by pregeneration in aligned 8×8 areas. A job shares its neighbours
   and applies features in order. When a player arrives or pregeneration ends, the scheduler
   releases pending reservations for individual checks. Submitted jobs retain exclusive
   write access until the world thread applies their results. Light stays per chunk.
3. The chunk packet is encoded once and sent to every player who sees the chunk; clients of
   older versions and Bedrock clients get it through their translation layer.
4. Changed chunks are saved in save rounds after the world tick and on unload, and written by
   the disk I/O threads.

## Extension points

Prefer these seams to changing the core: code that plugs in through them keeps working, and a
fork that uses them merges new versions easily.

| Seam | Where | For |
|---|---|---|
| Plugin ABI v1 | `hybrid-abi` (contract), `hybrid-plugin` (Rust SDK), `hybrid-plugin-host` | Events, commands, world and entity access, packets, menus, providers and services from native plugins in any language with a C ABI. Grows only by appending ([API versions](../plugins.md#api-versions)). |
| Slots | `ServerBuilder` (`hybrid-server/src/server/builder.rs`), contracts in the crate that owns them | Replacing a whole system: `Scheduler` (`hybrid_server::compute`), `ChunkStoreProvider` (`hybrid_chunk::store`), `ChunkGeneratorProvider` and `LightEngineProvider` (`hybrid_chunk::slots`), `EntityTrackerProvider` (`hybrid_world::tracking`), `PlayerDataStoreProvider` (`hybrid_storage::player_data`). Each slot is filled at most once, by an embedding program or a plugin; the rest get the built-in implementation. |
| Generators per world | `hybrid-server/src/generator_choice.rs`, [providers](../plugins-providers.md) | The built-in noise generator, flat worlds, or a named plugin generator per world, recorded in `level.dat`. |
| Profiles and rules | `hybrid-config` (`catalogue.rs`, `rule.rs`) | Every deviation from Vanilla and every setting: one rule with a value per profile, overridable per world and by environment. A new profile is one more column. |
| Storage | `hybrid-storage` (`format.rs`, `layout.rs`), the `chunk-storage` slot | World formats (Anvil, the own format) and folder layouts; another backend fills the slot. |
| Player data | `hybrid-storage` (`player_data.rs`), the `player-data` slot | Where the players' data, statistics and advancements live: the slot reads and writes whole records per UUID (built in: Vanilla's files in `players/`); the service `PlayerDataStore` keeps the rules on top (upgrades, read-modify-write, the write queue, join guards) the same for every store. |
| Game hooks | `hybrid_game::hooks::GameHooks` | How game events leave the game. The server implements it for the plugin host; an embedder or fork can implement its own. A hook site lends what it holds exclusively (`LentPlay`, `LentMenu`, `LentLevel`, `DamageWorld`, the live entities through `event_entities`): plugin writes to it apply at once and the site re-validates its running action afterwards (`Level::plugin_writes`). Every other plugin write of the event's world is queued and applied at the end of the step, and calls into other worlds are handed over by their owners ([plugin world access](plugin-world-access.md)). |
| Platform | `hybrid-platform` | A new target: one backend that implements every area trait. |
| Embedding | `hybrid_server::ServerBuilder`, `hybrid_server::Host` | Running the server inside another program; the `hybrid` binary is one such program. The `Host` says what the server may do with the process: only a host that names its program gets updates replacing it and restarts that keep the players. |

## Adding a mechanic

1. **Start from Vanilla.** Find the Vanilla code it models and keep its order of reads, writes
   and random calls. Name the Vanilla method in the doc comment (`ServerLevel.tickChunk`).
2. **Put it with its owner.** Game logic goes into `hybrid-game`, in the module of its kind
   (`block/`, `mob/`, `survival/`, ...), and its state into what owns it: the level, the
   chunk, the entity's kind store. What needs no level goes below: item values into
   `hybrid-item`, data pack definitions and their evaluation into `hybrid-gamedata`, block
   rules that world generation shares into `hybrid-block`. Wiring into the world's tick (a new step in a phase, packets
   to players) goes into `hybrid-server/src/world/`. Generic world infrastructure without
   gameplay goes into `hybrid-world`.
3. **Follow the world access rules.** Entity ticks queue their world changes; reads take the
   tick view or the read view by the Vanilla call they model; synchronous chunk loads only where
   Vanilla loads ([world access](world-access.md)).
4. **Make deviations rules.** Anything that is not tick-exact Vanilla is a rule in the catalogue
   with the Vanilla behaviour in the `vanilla` profile.
5. **Keep hot paths flat.** No `dyn` calls, allocations or locks per block or entity in a tick;
   batch work, reuse buffers, and measure what a change on a hot path costs.
6. **Prove parity.** Add a parity scenario that runs in Mojang's server and in Hybrid
   ([parity tests](../development.md#parity-tests)).
7. **Expose it to plugins** when plugins should see it: a new event kind or function is appended
   to the ABI, fired from the hook site only when a plugin listens.

## Adding a crate

1. Add a crate only for a job with a clear boundary that more than one crate needs, or that
   should be replaceable or build on its own. Its `lib.rs` doc comment says that job and what the
   crate does not do.
2. Create `crates/<name>/` with the workspace package fields, `publish = false` and
   `[lints] workspace = true`, and add it to `[workspace.dependencies]` in the root `Cargo.toml`.
3. Pick its layer and add it to the layer table of `xtask/src/layer_check.rs`: it depends only
   on crates of its layer or below. It reaches the operating system only
   through `hybrid-platform` (checked by `cargo xtask lints`), and it forbids `unsafe` unless
   `unsafe-baseline.toml` names it.
4. Add its row to the [crate table](#crates) and, when it is a new kind of seam, to the
   [extension points](#extension-points). `cargo xtask lints` fails until the table matches.

## Notes for forks

- Change through the seams first: a slot, a rule, a plugin or a `GameHooks` implementation keeps
  the rest of the code identical to upstream.
- Keep the crate table true; it is the quickest map of what a change touches.
- The `vanilla` profile is the reference: a fork that changes behaviour can keep the parity
  suite as a regression test by keeping its change behind a rule.
