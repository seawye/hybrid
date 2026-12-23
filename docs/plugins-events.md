# Events

[Plugin development](plugins.md) › Events

Every event kind has a marker type in `hybrid_plugin::event` (`event::PlayerJoin`,
`event::BlockBreak`, `event::EntityDamage`, ...) and a typed view of its record
(`PlayerJoinEvent`, `PlayerBlockEvent`, `EntityDamageEvent`, ...). Subscribe in `load`:

```rust
load.on::<event::BlockBreak>()
    .priority(Priority::HIGH)
    .ignore_cancelled()
    .handle(|this, ctx, e| {
        if this.protected(e.pos()) {
            e.cancel();
        }
        Ok(())
    })?;
```

- **Priority**: lower runs first (`Priority::LOWEST` ... `Priority::HIGHEST`, any `i32`);
  `Priority::MONITOR` runs last and must not change the event.
- **Cancelling**: `e.cancel()` and `e.set_cancelled(false)` on cancellable kinds;
  `ignore_cancelled()` skips events a handler before cancelled.
- **Changing**: fields a handler may change have setters (`e.set_amount(..)` of a damage,
  `e.set_to(..)` of a move, `e.set_message(..)` of a join message, `e.set_drops(..)`). Item
  stacks of an event are lent for the call (`ItemRef`); copy one with `to_owned()` to keep it.
- **Context**: the handler runs on the owner of the event's subject; `ctx` owns it.
- **Nested events**: by default a handler does not run for an event the plugin's own call
  caused on the same thread; `nested()` lets it.
- **Later**: through the C ABI (`events.subscribe`, `hybrid.events` 1.14) a handler can also
  be added while the plugin is enabled, from any thread; the next event of its kind reaches it.
- **Resting**: `events.set_armed` (`hybrid.events` 1.40) rests a handler by its handle and
  arms it again, at any time. While every handler of a kind rests, the server builds no event
  of it, as if nobody had subscribed; a layer that subscribes for listeners of its own rests
  its handlers while it has none.
- **Watched removals**: `entities.watch_removal` (`hybrid.entities` 1.22) makes the server
  fire `REMOVE_FROM_WORLD` of one entity also while every `ENTITY_WORLD_CHANGE` handler rests;
  a layer keeps the last state of the entities it handed out without hearing every removal.

The smaller actions of entities share one record (`ActionEvent`, the kind `GAMEPLAY_ACTION`
and a few own kinds for frequent ones); `event::action` has one kind per action
(`load.on::<event::action::HangingPlace>()`, `ArmorStandManipulate`, `EntityPlace`,
`BucketEntity`, `OpenSign`, ...), whose handler gets only that action. Each says which fields
of the record it fills; it is generated from the ABI's definition, so new actions get one.

The kinds cover players (join, leave, login, chat, commands, movement, interaction, items,
deaths, respawns, game modes, advancements, plugin messages, ...), entities (damage, death,
spawn, drops, targets, explosions, taming, breeding, portals, ...), projectiles, vehicles,
blocks (break, place, drops, growth, fluids, fire, pistons, signs, dispensers, ...),
inventories (open, click, drag, close, crafting, anvils, furnaces, hoppers, enchanting,
brewing), worlds (chunks, saves, weather, time, portals, loading and unloading,
pregeneration) and the server's operator tools (restarts, backups;
they can also be used through `hybrid.server` 1.2) and the [voice chat plugin](voice.md)
(`event::VoiceConnected`, `event::VoiceDisconnected`, `event::VoiceSpeak`, events 1.13; the plugin
fires them with `events.fire_voice`, 1.33). Events 1.30
add the server list ping (`event::ServerListPing`: MOTD, player counts and sample, icon,
version; or no answer at all), whole-line suggestions (`event::TabComplete`), the tick's start
and end (`event::TickStart`, `event::TickEnd`, with the tick's time), other plugins being
enabled or disabled, reloaded data packs (`event::ResourcesReloaded`), the entities of a chunk
loaded or about to unload (`event::EntitiesLoad`, `event::EntitiesUnload`), book edits,
harvests of berry bushes and cave vines, item frame changes, cookie answers
(`event::CookieResponse`) and permission changes. Without a handler none of them costs more
than a bit test. The crate
documentation of `hybrid_plugin::event` lists every kind with its record.

## When a handler panics

A handler that returns an error changes nothing: the error is logged and the event goes on, like an
exception in a Bukkit listener. A **panic** in a handler of a native plugin means that the plugin
could not decide. The plugin stays enabled and gets the next events, and the event is **cancelled**,
so a protection plugin never lets something pass because it failed. The console names the plugin and
the event, at most once a minute per kind of event.

This holds for every cancellable event of the server, except where cancelling would do harm of its
own. These go on as the handlers before left them:

| Events | Why |
|---|---|
| `PlayerKick` | The player would stay. |
| `ServerCommand`, `ServerRestartSchedule`, `ServerBackupStart`, `ServerListPing`, `WorldPregenStart`, `WorldUnload` | They are the operator's and the server's own work. |
| `EntitySpawn`, `EntityDropItem`, `ProjectileLaunch`, `BlockDrop`, `BlockDispenseLoot`, `LootGenerate`, `DragonEggForm` | Items would be lost. |
| `EntityResurrect` | The player would die. |
| `StructureGenerate` | The structure would be missing for good. |
| `PlayerAdvancementCriterion`, `PlayerStatistic`, `RecipeDiscover` | Progress would be lost. |
| Handlers with `Priority::MONITOR` | They only watch. |
| Events of plugins (`ctx.fire`) | Only that plugin knows what cancelling means. |

A panic anywhere else (a command, a task, a packet listener, `load` or `enable`) disables the plugin.
WebAssembly plugins stop at every panic; `cancel-on-crash` in their manifest names the events that
stay cancelled until they run again.

## Resource packs before the join

`event::PlayerConfigure` (events 1.44, like Paper's `AsyncPlayerConnectionConfigureEvent`) fires
while a client is logged in but not in the world yet. A handler offers resource packs for exactly
this player: the client loads them first, so the player never stands in the world with missing
models. The event has the player's UUID and name, its address, the host name it connected to, its
language and its protocol version.

```rust
load.on::<event::PlayerConfigure>().handle(|this, _ctx, e| {
    let url = format!("http://{}/pack.zip", e.hostname());
    e.add_resource_pack(&event::ResourcePack {
        id: PACK,
        url: &url,
        hash: &this.sha1,
        prompt: None,
        required: true,
    })
})?;
```

- **Threads and time:** the handler runs on a thread of its own and may wait, for example for a
  database. After 10 seconds in all the player joins without the plugins' packs. The player is not
  online yet, and the handler touches no world. A `serialized` plugin's other calls wait for the
  handler unless it subscribes with `subscribe_flag::CONCURRENT`.
- **Order:** the client gets the server's own pack first (`resource-pack` or
  [`multiversion-resource-packs.toml`](configuration.md#resource-packs-per-minecraft-version)),
  then the plugins' packs in the order they were offered. Later packs lie on top.
- **Same pack twice:** an offer with the id, or the URL and hash, of an earlier pack replaces it. The
  client gets it once, under the new id. If either one was required, it stays required.
- **Answers:** they arrive as `event::PlayerResourcePack` right after the join. A client that
  declines a required pack is disconnected and never joins, so no event comes. A client that has
  not answered after 60 seconds joins if the open packs are optional (a later answer still arrives),
  else it is disconnected.
- **After the join:** `push_resource_pack` with the same id replaces such a pack,
  `pop_resource_pack` removes it.
- **Older clients:** before 1.20.3 a client holds one pack, so it gets only the last one. Before
  1.20.2 there is no configuration phase, so the pack follows right after the join. `e.protocol()`
  tells the versions apart (764 is 1.20.2, 765 is 1.20.3).
- **Bedrock:** the event does not fire for Bedrock players, who cannot load Java packs.
- **Proxies:** it works behind the [Hybrid proxy](proxy.md) and others. Behind the Hybrid
  proxy `e.protocol()` is the client's own version, behind another proxy that translates versions it
  is the proxy's.

Without a handler a join takes no extra step and no extra time.

## Chat

`event::PlayerChat` (events 1.36) carries the online players the message may go to
(`e.recipients()`, Bukkit's recipients and Paper's viewers) and one flag per player
(`e.receives()`): clear a flag to hide the message from that player. `e.set_text(..)` replaces
what players see, `chat_format::CHAT_LINE` the whole line. `e.set_renderer(ctx, render)` sets a
renderer like Paper's `ChatRenderer`: after the handlers the server calls it once per player who
sees the message and once for the console, and each line it returns goes to that viewer as the
whole line. The message stays signed in every case.

```rust
fn line(_ctx: &Ctx<'_>, msg: &ChatRender<'_>) -> Option<Text> {
    let to_console = msg.viewer().is_none();
    Some(Text::plain(format!("[{}] {}", if to_console { "log" } else { "chat" }, msg.name())))
}
load.on::<event::PlayerChat>().handle(|_, ctx, e| {
    e.set_renderer(ctx, line);
    Ok(())
})?;
```

## Where players appear

Two events decide where a player appears before anybody sees it there and before its client gets
a chunk of the place, so nothing has to be teleported afterwards:

- `event::PlayerSpawnLocation` for a player that joins (`e.location()`, `e.set_location(..)`).
- `event::PlayerRespawnLocation` (events 1.45) for a player that respawns: `e.reason()`
  (`respawn_reason`: death, the End's exit portal, a plugin), whether its bed (`e.bed()`) or
  respawn anchor (`e.anchor()`) gives the place or is gone (`e.missing()`), and `e.location()`,
  which `e.set_location(..)` changes, also to another loaded world.

```rust
load.on::<event::PlayerRespawnLocation>().handle(|this, _, e| {
    if e.reason() != respawn_reason::END_PORTAL
        && let Some(base) = this.base_of(e.player())
    {
        e.set_location(base);
    }
    Ok(())
})?;
```

While the handlers run, the player is still dead and in the world it died in (or in the End).
Items they give it stay with it; health, food, effects and experience are reset afterwards, so
set those in `event::PlayerRespawn`, which reports the final place. A respawn anchor keeps its
charge when a handler moves the player. A place that is not finite, lies outside the world's
limits or in a world that is not loaded is ignored with a warning in the log: the player respawns
at its usual place. A player that a handler kicks respawns first and leaves then. Leaving the End
through the exit portal without the credits is no respawn for the client: `event::PlayerTeleport`
and `event::PlayerChangeWorld` follow instead of `event::PlayerRespawn`.

## Setting up a world before its first chunk

`event::WorldInit` (events 1.47) fires for an extra world that a plugin or the config opens, once
it is built and before it has a chunk (Paper's `WorldInitEvent`). The handler runs with that world:
spawn limits and flags, distances and the world border set there hold from the first chunk on. A
new world's spawn is searched afterwards and replaces one set here. `event::WorldLoad` follows when
the world is loaded.

## Click callbacks

`hybrid_plugin::click_callback(uses, ttl_seconds, player, f)` (players 1.22, Paper's
`ClickEvent.callback`) returns the id of a custom click action; a text whose click event is
`{"action":"custom","id":<id>}` runs `f` when a player clicks it, on the player's owner. It
runs at most `uses` times (0: any number), ends after `ttl_seconds` (0: never) and, with a
`player`, only for that player. Ids cannot be guessed; such clicks fire no
`event::PlayerCustomClick`.

## Plugin events

Plugins define their own events by name and fire them with data of their own format:

```rust
let kind = load.event_kind("economy:payment")?;
load.on_custom("economy:payment")?.handle(|_, _ctx, e| {
    let data = e.data();
    Ok(())
})?;
// later, in any callback:
let cancelled = ctx.fire(kind, &payload)?;
```

Handlers of a plugin event run on the firing context, so they may touch what it owns.
