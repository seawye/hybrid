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
- Listeners run on the network threads, in order per connection and direction, without the
  plugin's state. Keep them short.
- Typed packets: `hybrid-protocol` decodes and encodes the packets of one Minecraft version.
  It is not on crates.io; a plugin that wants it depends on it from the repository (a git
  dependency on the server's release tag) and is then tied to that Minecraft version.

`network::send` sends a packet to a player, `network::receive` handles one as if the player had
sent it.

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
| Boss bars | `bar_create`, `bar_set`, `bar_show`, `bar_release` | yes |
| Scoreboards per player (Bukkit's `getNewScoreboard`) | `board_create`, `board_objective`, `board_display`, `board_score`, `board_team`, `board_team_members`, `board_show`, `board_release` | yes |
| A player's own world border | `set_border` | yes, over world changes and respawns |
| Fake entities (holograms, packet NPCs) | `fake_spawn` (type, place, `/summon`-style NBT), `fake_move`, `fake_data`, `fake_equipment`, `fake_show`, `fake_remove` | yes, spawned while a viewer is in range |
| Tab list entries and listing | `tab_entry`, `tab_remove`, `tab_listed` | yes |
| Animations and effects | `animate`, `block_damage`, `level_event`, `show_effect`, `hide_effect`, `show_block_entity` | one-shot |
| The player's own display | `show_health`, `show_experience`, `camera`, `clear_title`, `show_screen`, `look_at`, `show_op_level` | one-shot |
| Maps, cookies, links, completions | `map_update`, `store_cookie`, `request_cookie` (answer: `event::CookieResponse`), `server_links`, `chat_completions` | one-shot |

Handles (bars, boards, fake entities, tab entries) belong to the plugin that made them: another
plugin's handle is `NOT_FOUND`, and the host takes them from every viewer when the plugin releases
them or is disabled. A fake entity's network id comes from the server's counter, so it never
meets a real entity's; `minecraft:player` fakes take the profile of a tab list entry with the
same UUID. Without any of these in use, the server pays nothing for them.
