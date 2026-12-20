# Voice chat

The voice chat plugin `hybrid-voice` gives players with the
[Simple Voice Chat](https://modrinth.com/plugin/simple-voice-chat) mod (2.6 versions, Fabric,
NeoForge, Forge or Quilt) proximity voice chat: they hear the players around them, quieter with
distance, and can talk in groups. It is a native Hybrid plugin, not part of the server: a
server without it has no voice chat and spends nothing on it. The plugin never decodes audio: it
only passes each player's voice on to the players who should hear it.

## Install it

1. Download `hybrid-<version>-mc<minecraft>-voice.soul` from the
   [plugin release](https://github.com/seawye/hybrid-voice/releases) matching your server's
   version (through Beta.34, use the [server release](https://github.com/seawye/hybrid/releases)).
   Put the package for all supported systems into the server's `plugins/`
   folder. Plugins need `plugins.enabled` (on by default); on Linux the server starts
   `hybrid-gnu` for them, which the release archive holds.
2. Restart the server. The log says `Voice chat (Simple Voice Chat 2.6 clients) on UDP ...`.
3. Open UDP port **24454** (the default) in the firewall or router, next to the game's TCP port;
   in Docker publish it as UDP (`-p 24454:24454/udp`). Players need the mod; players without it
   play as usual.

Run `cargo build --locked --release` in the [plugin repository](https://github.com/seawye/hybrid-voice), then put
`plugin.toml` and the library (`libhybrid_voice.so`,
`hybrid_voice.dll` or `libhybrid_voice.dylib`) into `plugins/hybrid-voice/` of the server
folder.

`/voice` (also `/voice status`; operators, level 3, also from the console) shows whether the
voice chat runs, its port, the traffic, and for every player with the mod whether it is
connected, turned its voice off, and its group.

### From the built-in voice chat

Earlier versions had the voice chat built in, turned on with `voice.enabled` in
`hybrid.toml`. On its first start a newer server moves the `[voice]` section once into
`plugins/hybrid-voice/config.toml` (when that file does not exist yet; `enabled` is dropped:
the plugin runs when it is installed) and removes it from `hybrid.toml`, with one line in the
log. Install the plugin to keep the voice chat; the port and every other setting stay. Hosting
panels that set `HYBRID_VOICE__PORT` and the other `HYBRID_VOICE__*` variables keep working:
the plugin reads them.

## Settings

In `plugins/hybrid-voice/config.toml`, written with every key and its explanation on the first
start. An environment variable `HYBRID_VOICE__<KEY>` (`HYBRID_VOICE__PORT`,
`HYBRID_VOICE__MAX_DISTANCE`, ...) wins over the file.

| Key | Default | What |
|---|---|---|
| `port` | `24454` | UDP port. `-1` uses the game port (UDP and TCP can share a number). |
| `bind-address` | empty | Address to bind. Empty = `server-ip` (all addresses when that is empty), `*` = all addresses. |
| `host` | empty | The address clients send their voice to (`host` or `host:port`). Empty = the address they joined with and `port`. |
| `max-distance` | `48` | How far players are heard, in blocks. |
| `whisper-distance` | `24` | How far whispering players are heard. |
| `groups` | `true` | Players may create and join groups. |
| `codec` | `voip` | Opus mode of the clients: `voip`, `audio` or `restricted-lowdelay`. |
| `mtu` | `1024` | Largest voice packet a client sends, in bytes. |
| `keep-alive` | `1000` | Milliseconds between keep-alives; a client that misses ten is disconnected from the voice chat. |
| `allow-recording` | `true` | Clients may record the voice chat. |
| `spectator-interaction` | `false` | Spectators are heard by the players around them. |

All of them take effect after a restart. When `port` is Bedrock's UDP port (`bedrock.port` with
`bedrock.enabled`), the voice chat stays off with a warning: give it a port of its own.

## Who hears whom

- Players hear the players of the same world within `max-distance` (whispering:
  `whisper-distance`). Players in other worlds or dimensions are never heard.
- Spectators are silent unless `spectator-interaction` is on.
- A player who turned the voice chat off in the mod neither hears nor is heard.
- Groups: a **normal** group talks only inside the group, and its members still hear the players
  around them; an **open** group is also heard by the players around it; an **isolated** group
  hears and is heard only inside. Groups can have a password and disappear when the last member
  leaves.

## Proxies, the tunnel and NAT

The voice runs over UDP, next to the game connection, and the client sends it to the host it
joined unless `host` says otherwise.

- **Behind a proxy** (Velocity, BungeeCord, `hybrid-proxy`): the mod's plugin messages pass the
  proxy, but the voice does not. Either set `host` to an address where the client reaches this
  server's voice port directly, or forward the UDP port on the proxy's machine to this server.
  Several servers behind one proxy each need their own voice port.
- **Through the tunnel** ([tunnel](tunnel.md)): the tunnel carries only the game connection, not
  UDP. Players joining through the tunnel can only use the voice chat when the voice port is
  reachable from the internet and `host` is set to that public address; the server log says
  so at startup.
- **Behind NAT that maps another port**: set `host` to `public-address:public-port`.

## With the Simple Voice Chat plugin

The Simple Voice Chat plugin of the Open Bukkit Layer serves the same mod: use either it or
this plugin, never both (both answer the mod and want the same UDP port).

## Plugins

Other native plugins see the voice chat through three events (`hybrid.events` 1.13), each with
the player (`VoiceEvent`); the voice chat plugin fires them with `events.fire_voice` (1.33):

- `VOICE_CONNECTED` (`event::VoiceConnected`): the player's voice connection is up.
- `VOICE_DISCONNECTED` (`event::VoiceDisconnected`): it is gone (timeout, leave or quit).
- `VOICE_SPEAK` (`event::VoiceSpeak`): the player speaks, once per audio frame (about 50 a
  second), with whether it whispers. Cancelling it drops the frame, so a plugin can mute players.
  The audio itself is not passed.

They run on the voice thread, not on a world: handlers touch no world and should return quickly,
since every frame waits for them. `VOICE_SPEAK` is only built while a handler is subscribed. Plugins
of the Open Bukkit Layer do not see these events: the Simple Voice Chat plugin's own API exists only
when that plugin serves the voice chat itself.

## Security and cost

Every player gets its own random key over the game connection; voice packets are encrypted and
authenticated with it (AES-GCM), and the server only accepts a player's voice from the address that
proved the key. In `online-mode=false` without a proxy that checks identities, anyone may join
under any name, and so speak under it. Each player may send at most 120 voice packets per second
(the mod sends 50).

Without the plugin the server spends nothing on voice. With it, one thread handles all voice: it relays packets without
decoding them, writes each sound once and only encrypts it for each listener.
