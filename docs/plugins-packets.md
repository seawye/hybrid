# Packets

[Plugin development](plugins.md) › Packets

## Listeners

```rust
let id = network::packet_id(packet_state::PLAY, true, "minecraft:set_title_text")?;
network::listen(true, packet_state::PLAY, id).handle(|packet| {
    packet.cancel();
    Ok(())
})?;
```

- A listener sees one packet id (or every id with `packet_id::ANY`) in one direction and
  connection state. Bodies are raw: the id as a `VarInt`, then the fields, in the server's
  protocol version; clients of older versions are translated behind the listeners.
- `cancel()` drops a packet, `set_body` replaces it, `insert(after, body)` sends another packet
  to the same connection before or after it.
- `broadcast()` receives a packet sent to many players once, before it is encoded per player.
- `filter(bytes)` lets the listener see only bodies that contain these bytes (at most 256, as
  the listener would see the body: after earlier listeners' replacements), e.g. a string tag
  named `translate`. The server tests that before it calls the plugin, so a listener on a hot
  packet such as `set_entity_data` costs the plugin nothing for the other bodies
  (`hybrid.network` 1.6).
- Listeners run on the network threads, in order per connection and direction, without the
  plugin's state. Keep them short.

`network::send` sends a packet to a player, `network::receive` handles one as if the player had
sent it.

## Packet values

`network::decode` turns a body into a value and `network::encode` a value into a body, with the
server's own codec (`hybrid.network` 1.4 `decode`/`encode`; in a listener `packet.value()`
and `packet.set_value(..)`):

```rust
network::listen(true, packet_state::PLAY, title_id).handle(|packet| {
    let mut value = packet.value()?;                  // {text: "..."}
    value.insert("text", "Replaced");
    packet.set_value(&value)
})?;
```

- The value is an NBT compound with one entry per field, named as in the server's protocol
  definition. The names stay the same across Minecraft versions (a renamed field keeps its old
  name as an alias), so a plugin is not tied to one version.
- Registry ids are entry names (`entity_type: "minecraft:zombie"`), block states
  `name[property=value,..]` (properties left out keep the block's default), items
  `{id, count, components}` as Vanilla saves them, texts in their NBT form, UUIDs int arrays,
  positions `[x, y, z]`, vectors double lists, enums snake case names (`hand: "off_hand"`). An
  absent optional field is left out; reading takes any number type for a number.
- Entity data (`set_entity_data` `items`) is a list of `{index, type, value}`: `type` names the
  serializer (`byte`, `int`, `float`, `string`, `component`, `optional_component`,
  `item_stack`, `boolean`, `block_state`, `pose`, `vector3`, `quaternion`, …); `index` is
  Vanilla's index of the server's version.
- Variants with data are compounds with a `type` (`boss_event` `operation: {type: "add", name,
  progress, color, overlay, flags}`, slot displays, recipe displays, movement paths, waypoint
  targets, command nodes); a packet with one wrapped field (`commands`, `client_information`,
  `player_input`, `chat_session_update`, `seen_advancements`) is that field's compound itself.
  Signatures and bit sets are byte arrays, item sets `#tag` or a list of items.
- Every packet of every state has a value form. Payloads without structure the client could
  read field by field stay byte arrays: chunk and light data (`level_chunk_with_light` and
  `light_update` `data`, `chunks_biomes` `buffer`), particle options (`level_particles`
  `particle.options`, `explode` `effects`), map colours, favicons and public keys. `encode`
  checks every body with the server's decoder, so a wrong value is `INVALID_ARGUMENT`, never a
  broken packet; `UNSUPPORTED` only answers a packet id the state does not have.
- The calls run on the calling thread without world access, also in listeners, and cost
  nothing while no plugin makes them. C plugins pass `packet_value::SNBT` to use SNBT text
  instead of binary NBT.

`hybrid_plugin::packets` builds the packets plugins send most from these values:

| Builder | Packet |
|---|---|
| `system_chat`, `title`, `subtitle`, `action_bar`, `title_times`, `clear_titles` | chat and titles |
| `entity_data(id)` with `glowing`, `invisible`, `custom_name`, `pose`, `display_*`, … | entity data, also of display entities |
| `equipment` | what an entity wears and holds |
| `add_entity`, `remove_entities`, `teleport_entity` | spawning, removing and moving entities |
| `block_update` | one block |
| `container_slot`, `container_content` | container slots |
| `player_info`, `player_info_remove` | player list entries |
| `objective`, `objective_remove`, `display_objective`, `score`, `reset_score` | scoreboards |

```rust
packets::entity_data(entity_id).glowing(true).build().send(viewer)?;
packets::block_update(10, 64, 10, "minecraft:oak_stairs[facing=east]").send(viewer)?;
```

Each builder gives an `OutPacket`: `send(player)`, `encode()` for a listener's `insert`, or
`value_mut()` for fields the builder does not cover.

## Plugin channels

Mods talk to server plugins over plugin channels (custom payloads):

```rust
load.channel("mymod:request")?;                         // in load: players may send on it
load.on::<event::PlayerPluginMessage>().handle(|_, _ctx, e| {
    let reply = handle(e.channel(), e.data());
    Player::new(e.player()).plugin_message("mymod:reply", &reply)
})?;
load.on::<event::PlayerJoin>().handle(|_, _ctx, e| {
    // Mod loaders such as Fabric send on a channel only once the server announced it.
    Player::new(e.player()).announce_channels(&["mymod:request"])
})?;
```

Messages go both ways in the play state; a configuration-state exchange uses the packet
listeners and `raw::network::send_connection`, `hold_configuration` and
`release_configuration`.

## Services off the tick

A plugin may run its own servers next to the game: a UDP socket for voice, an HTTP server for a
web page. Start their threads in `enable` and stop them in `disable`. From those threads:

- `Player::positions()` and `Player::position()` read where players are (world, position, eye,
  rotation, alive, spectator) without waiting for any world: what each world published at the
  end of its last tick. Cheap enough to call per received packet; prefer one `positions()` per
  batch of work.
- `Player::has_permission`, `Player::name`, `Player::info`, `Player::client` (its address),
  `Player::plugin_message` and the other `Player` calls work from any thread.
- Changing game state goes through a task on its owner (see [Scheduler](plugins-scheduler.md)).

Players reach such a service on its own port: document that it must be opened (and published
in Docker, e.g. `-p 24454:24454/udp`).

## HTTP on the game port

A plugin can also answer plain HTTP requests on the Minecraft port itself, as Paper plugins do
that serve their resource pack there (`hybrid.network` 1.5, `raw::network::subscribe_http`).
While a handler is there, a connection that starts with `GET `, `HEAD` or `POST` has its head read (at
most 8 KiB within the handshake timeout, else 431 or closed) and goes to the handlers in turn as
a `REQUEST` event; without a handler the port does not look at the first bytes at all.

- The handler answers `OK` to take the connection; any other status declines it. A connection
  no handler takes goes to Bedrock's `NetherNet` signaling when Bedrock shares the port, else it
  is closed.
- `http_write` and `http_close` work from any thread, also during the `REQUEST` call (writes of a
  handler that then declines are dropped). Writes are buffered up to 4 MiB per connection: then
  `LIMIT`, and a `WRITABLE` event once half of it is sent; send large files in pieces.
- Bytes after the head, a request body and further keep-alive requests come as `DATA`; `CLOSED`
  is the last event. A connection is closed after 30 seconds without reading or writing.
- Handlers run on network threads and may block; like a `CONCURRENT` packet listener they run
  without a `serialized` plugin's lock, so they and what they touch must be thread-safe. Taken connections count against the server's
  connection limit and at most 8 per address; they stay open when the handler is removed (without
  further events) and close when the plugin is unloaded.

## Anti-cheat checks

Anti-cheat plugins ask the server instead of rebuilding its physics; none of this costs anything
while no plugin uses it.

- **Movement**: `event::PlayerMove` per movement packet (cancel to set the player back) or
  `event::PlayersMoved` once per world and tick. `ctx.player(uuid).state()` gives the server's
  view: position, box, velocity, ground, sprinting, sneaking, flying, attack strength, the
  last input keys, an unconfirmed teleport.
- **Collisions**: `raw::worlds::collision_boxes`, `box_check` and `collide_move` use the server's
  own collision code (blocks, world border, stepping up).
- **Reach and sight**: `ctx.world(world).raytrace(..)`.
- **Client**: `Player::client` tells Java or Bedrock, the protocol and game version the client
  really speaks, its brand and, for Bedrock, the input mode.
- **Transactions**: a transaction is a ping the client answers once it has handled every packet
  before it. `network::on_transaction` receives the answers with their round trip;
  `network::send_transaction(player)` sends one, and in a listener `packet.transaction(after)`
  puts one right before or after a packet (e.g. around the knockback a player gets).

The example `anticheat` shows a speed check.

## Client views

`raw::client` (`hybrid.client`) shows single players what the world does not have, without
writing packets: the host keeps it per viewer and sends it again when a client loses it (a world
change, a respawn, the viewer coming into range, a reconfiguration), so a plugin sets it once. A
Bedrock frontend maps the same calls to its own protocol.

| Area | Functions | Kept by the host |
|---|---|---|
| Boss bars (typed: `bossbar::BossBar`) | `bar_create`, `bar_set`, `bar_show`, `bar_release` | yes |
| Scoreboards per player (Bukkit's `getNewScoreboard`; typed: `scoreboard::Board`) | `board_create`, `board_objective`, `board_display`, `board_score`, `board_team`, `board_team_members`, `board_show`, `board_release` | yes |
| A player's own world border | `set_border` | yes, over world changes and respawns |
| Fake entities (holograms, packet NPCs) | `fake_spawn` (type, place, `/summon`-style NBT), `fake_move`, `fake_data`, `fake_equipment`, `fake_show`, `fake_remove` | yes, spawned while a viewer is in range |
| Tab list entries and listing | `tab_entry`, `tab_remove`, `tab_listed` | yes |
| How a real entity looks (glowing, invisible, name, pose, silent, …) | `entity_view` (`Player::entity_view`) | yes, over the entity leaving and coming back into range |
| Animations and effects | `animate`, `block_damage`, `level_event`, `show_effect`, `hide_effect`, `show_block_entity` | one-shot |
| The player's own display | `show_health`, `show_experience`, `camera`, `clear_title`, `show_screen`, `look_at`, `show_op_level` | one-shot |
| Maps, cookies, links, completions | `map_update`, `store_cookie`, `request_cookie` (answer: `event::CookieResponse`), `server_links`, `chat_completions` | one-shot |

`entity_view` takes the entity's network id and NBT with the keys of the data every entity has:
`Glowing`, `Invisible`, `HasVisualFire`, `Sneaking`, `Sprinting`, `Swimming`, `FallFlying`,
`CustomName`, `CustomNameVisible`, `Silent`, `NoGravity`, `TicksFrozen` and `Pose` (e.g.
`sleeping`). Each key replaces the entity's own value for that viewer, the rest stays the
entity's. Empty NBT removes the plugin's view; views of several plugins apply in the order they
were set. A view goes when the plugin removes it, is disabled or the viewer leaves the server.

The typed view is `PlayerView` (one player: `PlayerView::of(uuid)` or `player.view()`,
several: `PlayerView::for_all(&uuids)`): fake blocks and signs, block entity data, block damage,
level events, equipment per viewer, animations (`hurt`), shown effects, health and experience,
camera, `look_at`, a border of their own (`view::Border`), hiding and showing entities, and tab
list entries (`TabEntry`, with `skin`, `display_name`, `order`, `latency`, `game_mode`). A view
of nobody sends nothing; `TabEntry::show_everyone` shows an entry to every player. A
`FakeEntity` is removed when it is dropped:

```rust
let npc = FakeEntity::builder(Key::of("minecraft:text_display")?, at).nbt(&nbt).spawn()?;
npc.show(&player.view())?;
player.view().block(pos, BlockState::parse("minecraft:gold_block")?)?;
player.view().border(Some(&view::Border::new(0.0, 0.0, 64.0).resize_to(16.0, 200)))?;
```

Handles (bars, boards, fake entities, tab entries) belong to the plugin that made them: another
plugin's handle is `NOT_FOUND`, and the host takes them from every viewer when the plugin releases
them or is disabled. A fake entity's network id comes from the server's counter, so it never
meets a real entity's; `minecraft:player` fakes take the profile of a tab list entry with the
same UUID. Without any of these in use, the server pays nothing for them.
