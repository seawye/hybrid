# Building plugins with an AI agent

[Plugin development](plugins.md) › Building plugins with an AI agent

This page is for AI agents (and the people who guide them) that build a Hybrid plugin, native
or WebAssembly (WASM). It explains how plugins and the server fit together, where to look things
up, the rules that keep a plugin correct, fast and free of dupes, and recipes for common tasks.
It links to the human guides instead of repeating them; read the linked section before you use
an API for the first time. Copy the [AGENTS.md template](plugin-agents-template.md) into the
plugin's repository so later sessions find this page too.

Always check an API against the source or the crate documentation of the SDK version you build
against (`cargo doc --open` in the plugin's repository). Do not assume an API exists because
Paper has it.

## 1. Choose the kind of plugin

Native and WASM plugins use the same plugin API and are equally supported. Choose by what the
plugin needs:

| | Native (Rust) | Native (C or another language with a C interface) | WASM (Rust, C, Go, C#, Java) |
|---|---|---|---|
| SDK | [`hybrid-plugin`](../crates/hybrid-plugin) | [`hybrid.h`](../crates/hybrid-abi/include/hybrid.h) ([C plugins](plugins-c.md)) | The same Rust SDK or C header, or the Go, C# and Java SDKs of [hybrid-wasm](https://github.com/seawye/hybrid-wasm) |
| Build output | One library per platform (`.so`, `.dll`, `.dylib`) | Same | One `.wasm` file for every platform |
| Rights | The server's rights: files, network, threads, everything | Same | Sandbox: only its own folder (`/data`), no network, no threads; dangerous capabilities only when the operator grants them |
| Limits | None; a crash or hang can take the server down (the next start names the plugin) | Same | Memory limit (64 MiB default) and deadlines (warns after 5 ms, stops the plugin after 50 ms on a world thread); a crash stops only the plugin |
| Not available | — | — | Native service tables, world generation providers, the permission provider, structure transformers, plugin hosting (`UNSUPPORTED`) |
| Speed | Fastest | Fastest | A small cost per call and per event; code runs at about 60 to 80 % of native speed |
| Install | `plugins/<id>/` | `plugins/<id>/` | `plugins/wasm/`; the server installs the WASM layer by itself |

Pick **WASM** when the plugin should run anywhere from one file, when operators should not have
to trust it with the whole machine, or when you write Go, C# or Java. Pick **native** for world
generation, permission providers, plugins that host other plugins, plugins that need the network
or their own threads, and the hottest paths. The full list of WASM differences is in
[What differs from a native plugin](https://github.com/seawye/hybrid-wasm/blob/main/docs/wasm-plugins.md#what-differs-from-a-native-plugin).
Paper and Spigot jars are a third way (the Open Bukkit Layer); they are not covered here.

## 2. How a plugin call reaches the game

```mermaid
flowchart LR
    subgraph plugin["Your plugin"]
        rust["Rust: hybrid-plugin (views over raw)"]
        c["C: hybrid.h"]
        wasm["WASM component: Rust/C/Go/C#/Java SDK"]
    end
    layer["WASM layer (a native plugin): sandbox, capabilities, deadlines"]
    abi["Plugin C ABI v1 (hybrid-abi): versioned function tables"]
    host["Plugin host (hybrid-plugin-host): loading, owners, routing, crash isolation"]
    bridge["Plugin bridge (hybrid-plugin-bridge): world, entity and player access, events"]
    game["Worlds: each world's state on its owner thread"]
    rust --> abi
    c --> abi
    wasm --> layer --> abi
    abi --> host --> bridge --> game
    game -- "events, commands, tasks" --> host
```

- **The ABI** ([`hybrid-abi`](../crates/hybrid-abi)) is the only contract between plugin and
  server: plain C functions grouped into interfaces (`hybrid.players`, `hybrid.entities`,
  ...). The Rust SDK, the C header, the WIT of the WASM layer and the Go, C# and Java SDKs are all
  generated from its one definition, so they cannot disagree.
- **The host** loads plugins, runs every callback on the right owner and isolates crashes. It
  knows the ABI, not the game. **The bridge** answers the calls from the game's state and fires
  game events to plugins.
- **There is no main thread.** Every piece of game state has one owner: each world (dimension)
  with its blocks, chunks and entities is owned by its world thread; server-wide state (player
  list, scoreboards, configuration) is global. In the `balanced` and `performance` profiles the
  dimensions tick in parallel, each on its own thread; in `vanilla` they tick one after another.
  Details: [Concepts](plugins-concepts.md#owners-and-contexts).
- **A callback runs on the owner of its subject** and gets a context (`Ctx`) that is valid only
  during the call. A block break handler runs on the block's world thread; a task scheduled on
  `Owner::of_entity(uuid)` runs on that entity's world thread and follows it between worlds.
- **Calls are answered by the owner of their subject**, whoever calls ([Plugin world
  access](architecture/plugin-world-access.md)):
  - The subject is lent to the callback (player interactions, clicks, hopper moves): the call
    applies at once.
  - The subject is in the callback's own world but not lent (most tick events): writes are
    queued and apply right after the current step (the entity's tick, the packet); the plugin
    reads its own writes at once.
  - The subject is in another world, or the caller has no world (a background task, a network
    thread, the plugin's own thread): the call waits until that world's thread reaches its next
    safe point (usually microseconds) and hands the world over.
- **Plugins are never unloaded.** `load` registers, `enable` starts tasks, `disable` runs at
  shutdown ([Lifecycle](plugins-concepts.md#lifecycle)).

```mermaid
sequenceDiagram
    participant O as Overworld thread
    participant P as Your handler
    participant N as Nether thread
    O->>P: BlockBreak (ctx owns the Overworld)
    P->>O: ctx.world(w).set_block(..) in the own world
    Note over O: applied after the current step
    P->>N: ctx.entity(uuid_in_nether).teleport(..)
    Note over N: at its next safe point N hands its world over
    N-->>P: done, N ticks on
    P-->>O: return Ok(()), the step finishes
```

What follows for plugin code: a call into another world from a hot handler costs a wait; keep
such calls rare or schedule a task on that world (`scheduler::run_on`). Never block a callback
(it stops a world), and never hold a lock of your own while you call into the server (see
section 6).

## 3. Where to look things up

All paths are in the [Hybrid repository](https://github.com/seawye/hybrid) unless named
otherwise. In a plugin's own repository the same sources are in the cargo checkout of the
dependency (`~/.cargo/git/checkouts/hybrid-*/`).

| Question | Where |
|---|---|
| Which events exist and what their records hold | Rust: `hybrid_plugin::event` ([`crates/hybrid-plugin/src/event/`](../crates/hybrid-plugin/src/event)); the ABI's records: [`crates/hybrid-abi/src/events/`](../crates/hybrid-abi/src/events) (`player.rs`, `block.rs`, `entity.rs`, `inventory.rs`, `world.rs`, ...); [Events](plugins-events.md) |
| Which functions exist, what each does | [`crates/hybrid-abi/src/<interface>.rs`](../crates/hybrid-abi/src) (doc comment per function, `Since 1.x` notes); Rust: `hybrid_plugin::raw::<interface>`; C: [`hybrid.h`](../crates/hybrid-abi/include/hybrid.h) |
| Which version an interface has | `interface! { pub interface Players = "hybrid.players" (1, 22), ... }` in its file; the ABI's own version: `ABI_MAJOR`, `ABI_MINOR` in [`crates/hybrid-abi/src/lib.rs`](../crates/hybrid-abi/src/lib.rs) |
| Names of blocks, items, entities, tags, biomes | `hybrid_plugin::keys` ([`crates/hybrid-keys`](../crates/hybrid-keys)), also for WASM plugins |
| `plugin.toml` keys and how they are checked | [Packages and `plugin.toml`](plugins.md#packages-and-plugintoml); [`crates/hybrid-plugin-host/src/loader.rs`](../crates/hybrid-plugin-host/src/loader.rs) |
| How the server answers a call (lend, queue, handover) | [`crates/hybrid-plugin-host/src/api/route.rs`](../crates/hybrid-plugin-host/src/api/route.rs), [Plugin world access](architecture/plugin-world-access.md) |
| A complete example of a topic | [`examples/`](../examples) (table in section 9); WASM: `examples/` of [hybrid-wasm](https://github.com/seawye/hybrid-wasm/tree/main/examples) (`hello` in Rust, C, Go, C#, Java; `conformance` calls every function) |
| WASM capabilities, manifest, limits | [WebAssembly plugins](https://github.com/seawye/hybrid-wasm/blob/main/docs/wasm-plugins.md); `hybrid-wasm inspect <file>.wasm` shows a component's manifest and imports |
| What a log line means | [Plugin troubleshooting](https://docs.hybrid.local/how-hybrid-works/plugins/plugin-troubleshooting) |
| The Paper counterpart of an API | [Coming from Paper](plugins-paper.md) |

## 4. Project layout and `plugin.toml`

Start from [`examples/hello`](../examples/hello) (native) or `examples/hello` of hybrid-wasm.
A layout that stays easy to extend:

```
my-plugin/
  AGENTS.md            from the template
  README.md            what it does, commands, permissions, config, compatibility
  CHANGELOG.md
  Cargo.toml           crate-type = ["cdylib"]; hybrid-plugin pinned to a release tag
  plugin.toml          native; WASM: wasm-plugin.toml
  config.toml          the defaults, with a comment per key
  src/
    lib.rs             the Plugin type and the wiring in load: no logic
    config.rs          a typed Settings struct, read and checked once in load
    <feature>.rs       one feature each: fn register(load: &mut Load<MyPlugin>) -> Result<()>
    store.rs           persistence: the only module that reads and writes files
    logic.rs           pure rules (no SDK calls), unit-tested
```

- **One job per module and one owner per piece of state.** Plugin state lives in the plugin type
  (serialized plugins) or in `OwnerLocal`, atomics and locks (concurrent plugins); each module
  owns its fields and other modules call its functions.
- **Configuration apart from logic.** Read `config.toml` once in `load` into a typed struct with
  checked values; handlers use the struct, never raw keys.
- **Pure logic apart from SDK calls**, so it can be tested without a server (section 8).

`plugin.toml` (native): `id`, `name`, `version`, `api` and `library` are required; `threading`,
`sleep-safe`, `depends`, `soft-depends`, `uses`, `provides` and the descriptive keys are optional
([table](plugins.md#packages-and-plugintoml)). WASM plugins put the same identity into
`wasm-plugin.toml` with `permissions`, `memory`, `deadline` and `threading` ([The
manifest](https://github.com/seawye/hybrid-wasm/blob/main/docs/wasm-plugins.md#the-manifest)).

## 5. Build, run and test

Native (Rust):

```sh
cargo build --release                         # target/release/libmy_plugin.so (.dll, .dylib)
mkdir -p <server>/plugins/my-plugin
cp plugin.toml target/release/libmy_plugin.so <server>/plugins/my-plugin/
```

The server loads every plugin in `plugins/` at startup; for release, package one library per
platform in a `.soul` zip ([Packages](plugins.md#packages-and-plugintoml)). Build with
`panic = "unwind"` (the default); the server refuses other builds. While developing, set
`plugins.development = true` and run `hybrid plugin reload <id>` in the console to load a new
build without a restart ([Development and operation](plugins.md#development-and-operation)).

WASM (Rust):

```sh
rustup target add wasm32-wasip2
cargo install --git https://github.com/seawye/hybrid-wasm hybrid-wasm-pack   # the hybrid-wasm tool
cargo build --release --target wasm32-wasip2
hybrid-wasm pack target/wasm32-wasip2/release/my_plugin.wasm --manifest wasm-plugin.toml
cp my_plugin.wasm <server>/plugins/wasm/
```

`/wasm reload <id>` loads a new file, `/wasm info <id>` shows its memory, calls and time. C, Go,
C# and Java: see [For plugin authors](https://github.com/seawye/hybrid-wasm/blob/main/docs/wasm-plugins.md#for-plugin-authors).

To try a plugin with players, run a local server in offline mode and use
[hybrid-bots](https://github.com/seawye/hybrid-bots): bots join as real clients and can be
driven from the command line or as an MCP server (run commands, read chat, wait for conditions),
so an agent can test commands and events end to end. `/hybrid lag plugins` and
`/hybrid profile` show each plugin's own time ([Hybrid commands](commands.md)).

## 6. Rules, with the reason

Each rule has a bad and a good example. The snippets assume `use hybrid_plugin::prelude::*;`.

### Owners and threads

**Do not block a callback.** It runs on a world thread; while it waits, the world stops (and a
WASM plugin is stopped after its deadline). Files, databases and HTTP go to a background task.

```rust
// Bad: the world stands still until the database answers.
load.on::<event::PlayerJoin>().handle(|_, _ctx, e| db_load(e.player()))?;
// Good: load off the tick, come back to the player's owner for the game part.
load.on::<event::PlayerJoin>().handle(|_, _ctx, e| {
    let player = e.player();
    scheduler::run_async(move || {
        let stats = db_load(player);
        let _ = scheduler::run_on(Owner::of_entity(player), 0, move |ctx| stats.apply(ctx, player));
    })?;
    Ok(())
})?;
```

A background task may not touch the game; it schedules a task on an owner for that
([Scheduler](plugins-scheduler.md)). Tasks get no plugin state: capture an `Arc` or UUIDs.

**Never hold a lock of your own while you call into the server.** A call may wait for another
world's thread, and that thread may be inside your handler waiting for the same lock: both wait
for ever. A call may also fire an event back into your plugin on the same thread. Copy out what
you need, release the lock, then call.

```rust
// Bad: the guard lives across teleport, which may wait for the Nether's thread.
let homes = this.homes.lock().unwrap();
ctx.entity(player).teleport(&homes[&player.to_u128()])?;
// Good: copy, release, call.
let homes = this.homes.lock().map_err(|_| Error::msg("homes lock poisoned"))?;
let home = homes.get(&player.to_u128()).copied();
drop(homes);
if let Some(home) = home {
    ctx.entity(player).teleport(&home)?;
}
```

**Use the context you were given, and only during the call.** It is invalid after the callback
returns (WASM answers `WRONG_PHASE`). Do not store it; schedule a task to act later.

**Pick the threading mode for the hot path.** A `serialized` plugin (default) is never called on
two threads at once, so a handler of a frequent event (movement, entity ticks) makes every world
wait for the others in your plugin. Such plugins are `concurrent`: `ConcurrentPlugin`,
`threading = "concurrent"`, state in `OwnerLocal<T>` or atomics (example `anticheat`). WASM
plugins use `threading = "per-owner"` for the same reason (shared WASM plugins run one call at a
time); each world then has its own instance with its own state, so keep shared state in files or
the server's data.

### Performance

- **Subscribe only to what you use.** Without a handler an event costs the server a bit test;
  with one, the server builds its record for every occurrence. Rest a handler that has nothing
  to do with `raw::events::set_armed` (events 1.40) instead of returning early from it.
- **Resolve names once.** `Key`s and `BlockState`s are numbers of one server run: resolve them in
  `load` (`load.key("minecraft:diamond")?`, `hybrid_plugin::keys`) and compare numbers in
  handlers. Store names in files, never the numbers.
- **No allocations, string formatting or registry lookups in hot handlers; no O(n²).** Look
  players up by UUID in a `HashMap`, not by scanning every player for every player.
- **No busy loops or polling tasks.** React to events; a periodic task runs at the slowest period
  that is still correct (`scheduler::every`, in ticks).
- **Batch block work.** Boxes of blocks and chunk captures read and write many blocks in one call
  ([Worlds, blocks and entities](plugins-worlds.md)).

```rust
// Bad: a name lookup in the server on every call.
if hand.kind()? == Key::of("minecraft:diamond")? { /* ... */ }
// Good: resolved once in load, kept in the plugin, compared as a number.
let diamond = load.key("minecraft:diamond")?;          // in load
if hand.kind()? == this.diamond { /* ... */ }          // in the handler
```

### Sleep and resources

The server may sleep while nobody is online (`performance.sleep`). A plugin that keeps nothing
running then sets `sleep-safe = true`; a job a sleep would interrupt holds the server awake with
`hybrid_plugin::keep_awake(true)` until `keep_awake(false)`. Without `sleep-safe` a loaded
plugin keeps the server awake ([`plugin.toml`](plugins.md#packages-and-plugintoml)). Cancel tasks
you no longer need (`TaskId::cancel`), drop item stack handles you do not keep.

### Errors, input and security

- **Return `Result`, never panic.** An error a handler returns is logged under the plugin's name;
  a panic in an event handler cancels the event, any other panic disables the plugin (native); a
  WASM plugin stops at every panic. No `unwrap`, `expect` or indexing on
  anything from players, commands, configs, files or packets.
- **Check every input:** command arguments, chat, item names and lore, sign text, plugin
  messages, packets, config values. Bound lengths and numbers before you use them.
- **Log useful lines:** what failed, for whom and what the plugin does instead
  (`could not load homes of <uuid>: <error>; starting empty`). One line per failure kind, not one
  per tick.
- **Permissions:** register a node per action with a safe default (`PermissionDefault::Op` for
  anything that changes others' state) and check it in the command (`.requires(..)`) and in
  event handlers.
- **WASM capabilities minimal:** list only what the plugin uses in `permissions`; a dangerous
  capability (console commands, raw packets, kicks, bans, world loading) makes the operator
  grant it by hand.
- **Native plugins have the server's rights:** no shell commands built from player input, no
  paths built from player input outside the plugin's folder (`hybrid_plugin::data_dir()`).

```rust
// Bad: panics on a missing or wrong argument, trusts any length.
let amount: u32 = inv.string("amount").unwrap().parse().unwrap();
// Good: checked parse and range; the error is the player's answer.
let Some(amount) = inv.string("amount").and_then(|a| a.parse::<u32>().ok()).filter(|a| (1..=64).contains(a)) else {
    return Err(Error::msg("amount must be 1 to 64"));
};
```

### Items and inventories: no dupes

Every item a plugin hands out must have been taken first, and every item it takes must end up
somewhere.

- **Take, check, then give, in the same callback.** Read the slot, check kind and count, write
  the reduced stack back, then give the reward. If the take fails (an error), give nothing. The
  server drops a queued take whose slot changed before it applied, together with the rest of the
  callback's writes: doing the give after the take, in the same callback, keeps both dropped
  together.
- **A copy is not an item in the world.** `ItemStack` is a handle to a stack the server keeps for
  the plugin; `ItemRef::to_owned` copies an event's stack. Put one copy into exactly one place.
- **Menus:** lock every button slot (`LockedSlots::guard_click`), which also cancels shift
  clicks, number keys and double clicks towards them ([Menus](plugins-items.md#menus)). Never
  give back items on close without checking that they are still in the menu.
- **Economy:** grant only after the `Outcome` of `Economy::withdraw` says done
  ([Standard contracts](plugins-providers.md#standard-contracts)).
- **Drops:** change an event's drops with its setter (`e.set_drops(..)`); do not also spawn them.

```rust
// Bad: gives first; if the take fails or the hand changed, the reward is a dupe.
ctx.player(player).give(&this.reward)?;
ctx.entity(player).set_slot("weapon.mainhand", &less)?;
// Good: take first, check, then give.
let hand = ctx.entity(player).slot("weapon.mainhand")?;
if hand.is_empty() || hand.kind()? != this.diamond || hand.count()? < PRICE {
    return Ok(());
}
hand.set_count(hand.count()? - PRICE)?;
ctx.entity(player).set_slot("weapon.mainhand", &hand)?;
ctx.player(player).give(&this.reward)?;
```

### Common wrong assumptions from Paper

| Assumption | On Hybrid |
|---|---|
| There is a main thread; `runTask` gets back to it | Owners per world, no main thread. Call directly, or schedule on the subject's owner (`scheduler::run_on(Owner::of_entity(uuid), ..)`). |
| Keep `Player` or `Entity` objects | Keep UUIDs; `Player::new(uuid)` and `ctx.entity(uuid)` are cheap views. |
| Material and block ids are stable numbers | `Key`s are numbers of one run; store names. |
| Register listeners and commands in `onEnable` | Most registrations work only in `load`; `enable` starts tasks. |
| An exception in a listener is harmless | Return `Err`: it is logged and the event goes on. A panic cancels the event. |
| My own actions fire into my listeners | By default a handler does not run for an event its own plugin's call caused on the same thread; opt in with `.nested()`. |
| Adventure's `GlobalTranslator` renders my own translation keys (`Component.translatable("myplugin.help.header")`) in each player's language | The same works natively: ship `lang/<locale>.json` in the package (WASM: `translations::register` with `include_str!`) and send `Component::translatable("myplugin.help.header")`; the server renders the key in each player's language, with Adventure's fallback ([Plugin translations](plugins.md#plugin-translations)). Item names and lore stay untranslated, as on Paper. |
| `/reload` reloads the plugin | Native plugins load at startup; `plugins.development` reloads a build in development. |
| Async tasks may read the world racily | A background task never touches the game; it schedules a task on an owner. |

More counterparts: [Coming from Paper](plugins-paper.md).

## 7. Clean, extensible plugins

**Names and errors.** Name types and modules after the game concept (`HomeStore`, `warp_command`),
not after the API (`Handler1`). Every fallible function returns `Result`; errors carry context
(`Error::msg(format!("warp {name} not found"))`).

**Small interfaces and services.** Expose what other plugins may use through the standard
contracts (placeholders, economy, groups, protection) where one fits, so plugins work together
without knowing each other; a contract of your own is a versioned service table
([Providers and services](plugins-providers.md), examples `service`). Native service tables are
not available to WASM plugins; the standard contracts are.

```rust
// Bad: other plugins must read your files to know a player's balance.
// Good: provide the economy contract; every economy consumer (native or through the Open
// Bukkit Layer) finds it.
use hybrid_plugin::services::{self, ServicePriority};
services::register_economy(ServicePriority::Normal, MyEconomy::new(store.clone()))?;
```

**Extension points for addons.** Fire your own events at the points addons care about, before
the change so they can cancel it ([Plugin events](plugins-events.md#plugin-events)):

```rust
let kind = load.event_kind("myshop:purchase")?;
// later, in a callback:
if ctx.fire(kind, &purchase.encode())? { return Ok(()); } // an addon cancelled it
```

Document the payload format of each event in the README and keep it backward compatible.

**Configuration with defaults and migration.** Ship `config.toml` with a comment per key;
`load.config(include_str!("../config.toml"))` writes it on the first start. Read every key with
a default, check ranges, and keep a `config-version` key: when you rename or change a key,
convert the old one in `load` (`config.set(..)`, `config.save()`) instead of ignoring it.

```rust
// Bad: a missing key panics; a renamed key silently loses the admin's value.
let radius = config.int("radius").unwrap();
// Good: default, range, migration.
if config.int("config-version").unwrap_or(1) < 2 {
    if let Ok(old) = config.toml("protect-radius") {
        config.set("radius", &old)?;
    }
    config.set("config-version", "2")?;
    config.save()?;
}
let radius = config.int("radius").unwrap_or(16).clamp(1, 256);
```

**Persistence.** Values of an entity, player or item stack go into their persistent data
(`put_data`, `get_data`, [Items](plugins-items.md)); they are saved with the world and travel with
the item. Everything else goes into the plugin's folder (`hybrid_plugin::data_dir()`; for WASM
`/data`): write to a temporary file and rename it, off the tick for native plugins
(`scheduler::run_async`). Save on change or periodically and in `disable`, never only in
`disable`. `save_state` and `restore_state` only carry state across development reloads.

**Versions and compatibility.** Give the plugin a SemVer `version` and keep a changelog. The ABI
only grows within major version 1, so a plugin keeps running on every newer 1.x server
([API versions](plugins.md#api-versions)). The other direction does not hold: the Rust SDK asks
for the interface versions it was built against, and an older server refuses the plugin with
`this server lacks the plugin interface <name>`. Build against the SDK of the oldest Hybrid
release you support (`hybrid-plugin` pinned to its release tag) and say which in the README.
An optional newer function can be called anyway; an older server answers it `UNSUPPORTED`, so
handle that answer. For WASM plugins in Rust, take the `hybrid-plugin` revision that
hybrid-wasm's `Cargo.toml` pins, so the SDK and the guest adapter agree.

**Documentation in the plugin's repository.** README with what it does, install steps, commands
with their permissions, every config key, the Hybrid versions it needs, its events and
services for addons; `AGENTS.md` from the [template](plugin-agents-template.md); a changelog.

## 8. Tests

- **Unit tests** for pure logic (`cargo test`): parsing, rules, price and region checks,
  migrations. SDK calls need a running server: outside one they answer `WrongPhase` ("the plugin
  is not loaded yet"), so keep logic in functions without SDK calls.
- **On a server:** a local server with the plugin, `plugins.development = true` for reloads, and
  [hybrid-bots](https://github.com/seawye/hybrid-bots) as players. Check the log for the
  plugin's lines and for the lines of [Plugin
  troubleshooting](https://docs.hybrid.local/how-hybrid-works/plugins/plugin-troubleshooting).
- **Check every path of a transfer:** success, cancellation by another plugin, a full inventory,
  a player who leaves in between, a restart.
- **Different threads:** test with two worlds and players in both; a deadlock or a `called again
  while in a call` line shows a threading mistake.

## 9. Recipes

| Task | How | Example |
|---|---|---|
| Command with permissions | `Command::literal(..).requires("node").then(Command::argument(..))`, `load.permission(node, default)`; suggestions with `.suggests(..)` | [`examples/commands`](../examples/commands), [Commands](plugins-commands.md) |
| Menu or shop | `Menu::chest(rows, title)`, `ctx.player(uuid).open(&menu)`, `event::InventoryClick` with `LockedSlots`; take before give | [`examples/shop-menu`](../examples/shop-menu), [Menus](plugins-items.md#menus) |
| Protected region | Cancel `event::BlockBreak`, `BlockPlace`, filter `EntityExplode` blocks; also answer the protection contract (`register_protection`) so other plugins respect it | [`examples/protect`](../examples/protect) |
| Save data | Persistent data on entities, players, items; files in `data_dir()` written off the tick | [`examples/shop-menu`](../examples/shop-menu) (player data), [Items](plugins-items.md) |
| Periodic task | `scheduler::every(owner, delay, period, ..)` on the owner of what it touches; `Owner::Global` for messages | [Scheduler](plugins-scheduler.md) |
| Edit many blocks | Boxes of blocks, chunk captures | [`examples/world-edit`](../examples/world-edit), [Worlds](plugins-worlds.md) |
| NPC with AI | `Goal`, `navigate`, `set_target` | [`examples/npc`](../examples/npc), [AI](plugins-worlds.md#ai) |
| Packets, plugin channels | `network::listen` (runs on network threads, no plugin state: share with `Arc`), client views | [`examples/packets`](../examples/packets), [Packets](plugins-packets.md) |
| Anti-cheat check | Concurrent plugin, `OwnerLocal`, the server's movement state | [`examples/anticheat`](../examples/anticheat) |
| Chunk generator | `slots::generator(name, replace, ..)`; worlds choose it with `generator = "plugin:<name>"`; `replace = true` (the generator of worlds without one) also needs `provides = ["chunk-generator"]` (native only) | [`examples/generator`](../examples/generator), [Providers](plugins-providers.md#chunk-generators) |
| Custom music disc or sound | A `jukebox_song` in the plugin's data pack, the `minecraft:jukebox_playable` component, the audio in a resource pack; `Player::sound` without a jukebox | [Custom music discs](plugins-items.md#custom-music-discs) |
| Service for other plugins | Standard contracts or `provide_service` (native only) | [`examples/service`](../examples/service) |
| C plugin | `hybrid.h`, `hybrid_plugin_abi` | [`examples/c-plugin`](../examples/c-plugin) |

## 10. Before publishing

- [ ] Builds for every platform you offer (native) or packs with `hybrid-wasm pack` (WASM);
  `panic = "unwind"`.
- [ ] No `unwrap`, `expect` or panics on input; every handler returns `Result`.
- [ ] No blocking in callbacks, no lock held across server calls, no allocations or lookups in
  hot handlers, `concurrent` (or `per-owner`) if it handles frequent events.
- [ ] Item and money transfers take before they give; menus lock their buttons.
- [ ] Permission nodes with safe defaults; WASM `permissions` minimal.
- [ ] `sleep-safe` set when nothing keeps running while nobody is online.
- [ ] Config documented, with defaults and a version; data saved on change.
- [ ] README with commands, permissions, config, the Hybrid versions it needs; `AGENTS.md`;
  a changelog; a licence.
- [ ] Tried on a server with two worlds and bots; the log has no warnings of the plugin.

Then publish it: a public GitHub repository with the topic `hybrid-plugin` and a short
description lists it on [hybrid.local/plugins](https://hybrid.local/plugins)
([Publishing your plugin](plugins.md#publishing-your-plugin)).
