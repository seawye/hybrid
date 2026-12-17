# Distant terrain

The plugin `hybrid-distant` sends far-away terrain to players who use the
[Distant Horizons](https://modrinth.com/mod/distanthorizons) client mod, so they see the land far
beyond the view distance. It speaks the mod's server protocol (protocol 17, the mod's 3.4
releases) on the plugin channel `distant_horizons:msg`.

It is a native Hybrid plugin, not part of the server: a server without it spends nothing on
it, and with it players without the mod cost nothing either (they only get the channel announced
when they join).

## Install it

1. Download `hybrid-<version>-mc<minecraft>-distant.hyb` from the release of your server's
   version (it holds the plugin for every system) and put it into the server's `plugins/`
   folder. Plugins need `plugins.enabled` (on by default); on Linux the server starts
   `hybrid-gnu` for them, which the release archive holds.
2. Restart the server. Players with the mod see "Server has full DH support" in its debug
   screen once they joined.

Players need nothing beyond the mod's defaults: its LOD render distance (Distant Horizons
settings, "LOD Render Distance Radius") is 256 chunks, as far as the plugin's default `radius`;
the nearer of the two counts. Its distant generator must not be off (generator plan `DISABLED`).

To build it yourself: `cargo build --release -p hybrid-distant`, then put
`plugins/hybrid-distant/plugin.toml` and the library (`libhybrid_distant.so`,
`hybrid_distant.dll` or `libhybrid_distant.dylib`) into `plugins/hybrid-distant/` of the
server folder.

## What players get

The mod asks for the terrain section by section (64 × 64 blocks, 4 × 4 chunks), nearest first.
The plugin answers from the chunks the world has: a loaded chunk as it is now, any other as it is
saved. For each column it sends the runs of equal blocks from the top down with their biome and
the light above them; the mod builds the coarser views of farther land from these itself.

The plugin never loads, generates or changes a chunk:

- Land nobody has generated yet stays empty in the distance. Pregenerate the area you want to be
  visible (`/hybrid pregen start`, see [worlds](worlds.md)) or let players explore it. A section
  without any generated chunk is refused, and the mod asks for it again in a later session.
- Changed terrain reaches players near it (`update-radius`) after the next push
  (`update-interval`): blocks players place or break at once, every other change (explosions,
  pistons, growing plants, commands) once the world saved the chunk (autosave, `/save-all`).
- Terrain a player's mod keeps from earlier visits is sent again only when it changed since: the
  plugin remembers the changed sections of this server run, so after a restart each player gets
  the sections it looks at once more.

Beacon beams in the distance are not sent.

## Settings

In `plugins/hybrid-distant/config.toml`, written with every key and its explanation on the
first start. All of them take effect after a restart. The mod's own settings may ask for less,
never for more.

| Key | Default | What |
|---|---|---|
| `radius` | `256` | How far players get distant terrain, in chunks (16 to 4096). |
| `requests-per-player` | `8` | Sections a player may have waiting at once (1 to 100). |
| `bandwidth` | `500` | Kilobytes per second of distant terrain to each player; `0` = no limit. |
| `threads` | `1` | Threads that build distant terrain (1 to 16). |
| `queue` | `64` | Sections waiting to be built, over all players (16 to 4096); more are refused until there is room, and the mod asks again. |
| `updates` | `true` | Push changed terrain to players near it. |
| `update-radius` | `128` | How far changed terrain is pushed, in chunks (16 to 4096). |
| `update-interval` | `10` | Seconds between pushes of changed terrain (1 to 600). |
| `sync` | `true` | The mod may ask whether terrain it keeps from earlier visits changed. |
| `sync-requests-per-player` | `4` | Such questions a player may have waiting at once (1 to 100). |
| `debug` | `false` | Log every message to and from the mod and how each section was built (chunks read, missing, not fully generated, unreadable), to find out why a player gets no terrain. |

## Cost

The work runs on the plugin's own threads (`threads`), never on the tick. Per section the world
only hands over its chunks (a shared copy of a loaded chunk, or the place of a saved one) between
two ticks; reading saved chunks, building and compressing happen on the plugin's thread. A
section takes about 10 to 20 milliseconds of one core, so one thread serves about 50 sections
per second. The waiting work is bounded by `queue`, each
player's by `requests-per-player` and `bandwidth`; nothing is kept on disk.

A section of generated land is about 100 KB on the wire (a Minecraft 26.4 world: every run of
equal blocks and biomes down to the bottom of the world). At the default `bandwidth` a player
gets about 4 sections per second, nearest first: the land within 1000 blocks arrives in about
3 minutes, the whole default radius of 256 chunks (about 13,000 sections) in about 50 minutes.
Raise `bandwidth` for players with fast connections.

## Other versions of the mod

Clients with another protocol version get a message on their first request that says which
version this server speaks, and their mod then works as on a server without support (terrain only
from the chunks it received).

## Session recordings and replays

The plugin only reads chunks and sends plugin messages, which only the client sees. None of its
calls counts as a plugin intervention: a server that records its sessions for replays
(`debug.session-recording`) can run it.
