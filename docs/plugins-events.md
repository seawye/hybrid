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
