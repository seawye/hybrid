# Plugin concepts

[Plugin development](plugins.md) › Concepts

## Owners and contexts

There is no main thread. The game is split into owners, and every piece of game state has
exactly one owner at a time:

| Owner | Owns |
|---|---|
| Global | Server-wide state: the player list, scoreboards, boss bars, configuration. No world. |
| World | One world: its blocks, chunks and entities. |
| Region | The owner of a block (today its world). |
| Entity | The owner of any entity (its world), following it from world to world until it is removed or unloaded. |
| Exclusive | Every world while no world ticks. Only for what needs it, see below. |
| Background | Nothing of the game: files, databases, the network. |

A callback (an event handler, a command, a task) runs on an owner and gets a context, `Ctx`,
that is valid only during the call. Functions that touch game state take the context and name
their subject: `ctx.entity(uuid).teleport(..)`, `ctx.world(world).set_block(..)`. They work
from every callback: the server runs them on the subject's world, at once when the context holds
it, otherwise the world hands itself over to the caller at its next safe point (usually within
microseconds). Code outside every callback (the plugin's own threads) gets a context for its
thread from the scheduler (`thread_ctx`, ABI 1.2). To do several things on another owner
without waiting, schedule a task there ([Scheduler](plugins-scheduler.md)):

```rust
scheduler::run_on(Owner::of_entity(target), 0, move |ctx| ctx.entity(target).teleport(&spawn))?;
```

Functions that do not touch the state of a world (messages, titles, kicks, scoreboards, world
time and weather, item stacks, configuration) work from any thread and need no context:
`Player::new(uuid).send("Hi")`.

Event handlers run on the owner of the event's subject, so the subject is always reachable
through their context. Some events fire while their world is ticking (a player's movement); their
context lends the world read-only, so a handler's writes apply right after the current step (the
entity's tick, the packet) and the handler reads them back at once. Player interactions, clicks, drags
and crafts in a container's menu and hopper moves lend their world's blocks: a handler's block,
block entity and block container writes apply at once, it reads them back, and the click or move
after it runs on them (one that no longer fits, e.g. on a removed chest, does nothing).

`enable` and `disable` run on the global owner, which owns no world. A plugin that needs every
world in `enable` (a host for another plugin API) sets `EXCLUSIVE_LIFECYCLE`: the server then
stops all worlds for the call and logs it. Such a host sets `NAMED_LOG` (ABI 1.3) to log its
plugins' lines under their own names (`[Plugin] …`): the server then logs its messages as they
are, without `[id]` in front.

## Lifecycle

- `load`: the plugin registers event handlers, commands, permissions, providers and services,
  reads its configuration and resolves the keys it needs. Most registrations work only here.
- `enable`: the worlds exist; the plugin starts its tasks.
- `disable`: at shutdown, or before a development reload.

Plugins are never unloaded. With `plugins.development = true` a new build can be loaded at
runtime; `save_state` and `restore_state` carry the plugin's state across.

## Threading

`threading` in `plugin.toml` says how the server calls the plugin:

- `serialized` (default): never on two threads at once. The plugin type implements `Plugin` and
  its handlers get `&mut Self`.
- `concurrent`: from every owner at once. The plugin type implements `ConcurrentPlugin`
  (`export_plugin!(concurrent MyPlugin)`) and its handlers get `&Self`; mutable state lives in
  atomics, locks or `OwnerLocal<T>`, a value per owner without contention between owners.

Packet listeners run on the network threads and get no plugin state; they share what they need
through `Arc` and atomics.

## Values and handles

- Players and entities are `Uuid`s. Worlds are `World` handles: a handle of an unloaded world
  answers `NotFound`, also after a world of the same name was loaded again.
- Types of blocks, items, entities, effects, attributes, biomes are `Key`s: numbers for names
  (`Key::of("minecraft:stone")`), valid for one server run. Resolve them once in `load` and
  compare them as numbers; store names, never the numbers. Vanilla's names are typed constants
  in `hybrid_plugin::keys` (the `hybrid-keys` crate, also for WebAssembly plugins):
  `Key::named(keys::block::STONE)`, `keys::tag::block::LOGS`, `keys::worldgen::biome::LUSH_CAVES`.
  A misspelt name does not compile; a name a later Minecraft version removes stays, deprecated,
  and resolving it fails like any unknown name.
- Block states are `BlockState`s (`BlockState::parse("oak_log[axis=y]")`), numbers of the run as
  well.
- Item stacks are `ItemStack` handles the server keeps for the plugin; dropping one releases it.
  SNBT is for import and export only ([Items](plugins-items.md)).
- Text for players is `Text`: plain, a JSON text component, a `Component` built in code
  (colour, decorations, `ClickEvent`, `HoverEvent`, insertion, font; translations, key bindings,
  scores, selectors, NBT, sprites and heads), MiniMessage markup (`text!("<gold>Hi {}", name)`,
  `Text::mini`) or legacy codes (`Text::legacy("&6Hi")`). Markup and legacy codes give the same
  components as Paper's Adventure: gradients, rainbows and transitions colour each letter alike,
  `<click>`, `<hover>`, `<lang>`, `<key>`, `<newline>` and the other standard tags included.
- A translation (`Component::translatable`, `<lang:key>`) of Minecraft's own keys is shown by
  the client in its language. The plugin's own keys (`myplugin.help.header`) the server renders
  for each player from the plugin's patterns, as Paper renders Adventure's global translator:
  ship `lang/<locale>.json` in the package or register them with
  `hybrid_plugin::translations` ([Plugin translations](plugins.md#plugin-translations)). A
  key no plugin has reaches the client as it is, which shows it raw unless a resource pack has
  it or it has a fallback (`<lang_or:key:fallback>`, `Component::translatable(key).fallback(..)`).

## Errors

Every call returns `Result<_, Error>`. An error has a code (`ErrorCode::NotFound`,
`WrongOwner`, `InvalidArgument`, `NotLoaded`, `Limit`, ...) and the server's message
(`unknown block state minecraft:stne`). Handlers return `Result` too: an error a handler returns
is logged under the plugin's name. A panic in an event handler
[cancels the event](plugins-events.md#when-a-handler-panics) and the plugin stays enabled; a panic
anywhere else disables the plugin. The server keeps running.
Build plugins with `panic = "unwind"` (the default); the server refuses other builds.

## Raw functions

The views cover the common calls. Every function of the API is also available as a function of
`hybrid_plugin::raw`, generated from the API's definition, e.g.
`raw::server::start_backup()`.
