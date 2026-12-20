# Distant terrain

The plugin `hybrid-distant` sends far-away terrain to players who use the
[Distant Horizons](https://modrinth.com/mod/distanthorizons) client mod, so they see the land far
beyond the view distance. It speaks the mod's server protocol (protocol 17, the mod's 3.4
releases) on the plugin channel `distant_horizons:msg`.

It is a native Hybrid plugin, not part of the server: a server without it spends nothing on
it, and with it players without the mod cost nothing either (they only get the channel announced
when they join).

## Install it

1. Download `hybrid-<version>-mc<minecraft>-distant.soul` from the
   [plugin release](https://github.com/seawye/hybrid-distant/releases) matching your server's
   version (tag `v<version>+mc<minecraft>`; through Beta.34, use the
   [server release](https://github.com/seawye/hybrid/releases)). The package holds the plugin
   for all supported systems; put it into the server's `plugins/` folder. Plugins need `plugins.enabled` (on by default); on Linux the server starts
   `hybrid-gnu` for them, which the release archive holds.
2. Restart the server. Players with the mod see "Server has full DH support" in its debug
   screen once they joined.

Players need nothing beyond the mod's defaults: its LOD render distance (Distant Horizons
settings, "LOD Render Distance Radius") is 256 chunks, as far as the plugin's default `radius`;
the nearer of the two counts. Its distant generator must not be off (generator plan `DISABLED`).

To build it yourself, clone the [plugin repository](https://github.com/seawye/hybrid-distant)
and run `cargo build --locked --release` there. Its `rust-toolchain.toml` pins the toolchain and
its `Cargo.toml` pins the plugin SDK `hybrid-plugin` to a commit of this repository; the
release for a server version builds from the commit `plugins.lock` names. Put `plugin.toml` and
the library from `target/release/` (`libhybrid_distant.so`, `hybrid_distant.dll` or
`libhybrid_distant.dylib`) into `plugins/hybrid-distant/` of the server folder.

## What players get

The mod asks for the terrain section by section (64 × 64 blocks, 4 × 4 chunks), nearest first.
The plugin answers from the chunks the world has: a loaded chunk as it is now, any other as it is
saved. For each column it sends the runs of equal blocks from the top down with their biome and
the light above them, down to 16 blocks below the ground; the block there goes on to the bottom
of the world (`underground` sends whole columns, caves included). The mod builds the coarser views
of farther land from these itself.

The plugin never changes a chunk. Land nobody has generated yet it generates when a player's mod
asks for it (`generate`, on by default):

- Only the chunks of sections a mod requests are generated, nothing in advance. The world's chunk
  pipeline generates them after the chunks its players need, exactly as Vanilla generates them,
  and saves them like any other chunk (as `/hybrid pregen` does). The section is sent once all
  of its chunks are there.
- At most `generate-chunks-per-second` chunks are generated per second, over all players; a
  player has at most `generate-sections-per-player` sections waiting for generation, all players
  together `generate-sections`. A section that has to wait beyond these is refused for the moment,
  and the mod asks for it again after a second. While the server has room (`adaptive`, see
  [Cost](#cost)) these limits grow up to `max-generate-chunks-per-second`.
- When a player leaves, the sections waiting for generation for them are dropped; chunks whose
  generation already started still finish and are saved. Without players nothing is generated, so the server may
  sleep (`performance.sleep`).
- **The world's files grow** with every generated chunk: a player with the default `radius` of 256
  chunks who looks around everywhere has up to about 200,000 chunks generated (1 to 2 GB of
  region files for the overworld). Lower `radius` or `generate-chunks-per-second`, or turn `generate` off and
  pregenerate the area you want visible instead (`/hybrid pregen start`, see
  [worlds](worlds.md)). With `generate = false` land nobody generated stays empty in the
  distance: a section without any generated chunk is refused, and the mod asks for it again in a
  later session.
- Changed terrain reaches players near it (`update-radius`) after the next push
  (`update-interval`): blocks players place or break at once, every other change (explosions,
  pistons, growing plants, commands, newly generated chunks) once the world saved the chunk
  (autosave, `/save-all`). Only the changed chunks are pushed, and only to players whose mod has
  their section from this server (it asked for it, in this session or an earlier one); other
  players' mods ask for the section when they need it, then with all of its chunks.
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
| `requests-per-player` | `20` | Sections a player may have waiting at once (1 to 100). |
| `bandwidth` | `500` | Kilobytes per second of distant terrain to each player; `0` = no limit. |
| `threads` | `2` | Threads that build distant terrain (1 to 16); with `adaptive` while the server is busy. |
| `queue` | `256` | Sections waiting to be built, over all players (16 to 4096); more are refused until there is room, and the mod asks again. |
| `underground` | `false` | Send the terrain deep below the ground too (caves seen from far away); off, columns end 16 blocks below the ground. On, a section takes about three times the bytes. |
| `updates` | `true` | Push changed terrain to players near it (only terrain their mod has from this server). |
| `update-radius` | `128` | How far changed terrain is pushed, in chunks (16 to 4096). |
| `update-interval` | `10` | Seconds between pushes of changed terrain (1 to 600). |
| `sync` | `true` | The mod may ask whether terrain it keeps from earlier visits changed. |
| `sync-requests-per-player` | `4` | Such questions a player may have waiting at once (1 to 100). |
| `generate` | `true` | Generate the chunks a requested section misses, in the background after the chunks players need. |
| `generate-chunks-per-second` | `32` | Chunks generated for distant terrain per second, over all players (1 to 1000); with `adaptive` while the server is busy. |
| `generate-sections-per-player` | `4` | Sections (16 chunks each) a player may have waiting for generation at once (1 to 100). |
| `generate-sections` | `16` | Sections waiting for generation, over all players (1 to 1024). |
| `adaptive` | `true` | Use more of the server while it has room: up to `max-threads` and `max-generate-chunks-per-second` (the sections waiting for generation grow alike), back at the limits above as soon as the server is busy ([Cost](#cost)). Off, the limits above always apply. |
| `max-threads` | `4` | Threads that build distant terrain while the server has room (1 to 16). |
| `max-generate-chunks-per-second` | `320` | Chunks generated for distant terrain per second while the server has room, over all players (1 to 1000); what one player's mod asks for at most (20 sections a second). |
| `debug` | `false` | Log every message to and from the mod and how each section was built (chunks read, missing, not fully generated, unreadable), to find out why a player gets no terrain. |

## Cost

The work runs on the plugin's own threads (`threads`), never on the tick. Per section the world
only hands over its chunks (a shared copy of a loaded chunk, or the place of a saved one) between
two ticks; reading saved chunks, building and compressing happen on the plugin's thread. A
section takes about 10 to 20 milliseconds of one core, so one thread serves about 50 sections
per second. The waiting work is bounded by `queue`, each
player's by `requests-per-player` and `bandwidth`; nothing is kept on disk.

A section of generated land is about 15 to 35 KB on the wire (a Minecraft 26.4 world: every run
of equal blocks and biomes down to 16 blocks below the ground; about 90 KB with `underground`).
At the default `bandwidth` (the mod asks for 500 KB/s too) a player gets about 15 sections per
second, nearest first: the land within 1000 blocks arrives in about a minute, the whole default
radius of 256 chunks (about 13,000 sections) in about 15 minutes. Raise `bandwidth` (here and in
the mod's settings) for players with fast connections.

Generating land costs far more than sending it, which is why it has its own limits. The default
of 32 chunks per second is about what one player flying with elytra makes the server generate,
a load any server handles beside its players; the chunk pipeline serves players' chunks first, so
the tick does not wait for it. 4 sections per player (64 chunks) keep that rate busy while a
section waits for its last chunks; 16 sections over all players (256 chunks) are as many chunks
as the pipeline takes from plugins at once. At the default rate a player gets 2 sections of new
land per second, nearest first: new land within 1000 blocks takes about 6 minutes, the whole
default radius about 2 hours. Raise `generate-chunks-per-second` on a host with cores to spare.

With `adaptive` (on by default) these are the limits under load: while the server has room the
plugin uses more of it by itself. Four times a second, while it has work, it looks at the mean
tick time (of the last 100 ticks) and the tick count: while the ticks take less than 30 % of
their time (15 ms at 20 ticks per second) and the world's chunk pipeline keeps up with the chunks
asked for, it steps up to `max-threads` and `max-generate-chunks-per-second` within 2.5 seconds;
the sections waiting for generation grow with the rate, so a single player's mod is no longer
refused (and paused for a second) while its sections are generated. As soon as the ticks take
more than 40 % of their time or one is late (two ticks missing within a look), it is back at the
limits under load. The chunks players need always come first: the pipeline generates them before
these, and at most a second's chunks of distant terrain are open in it at once, so while players
need many chunks fewer are asked for. `bandwidth` is not raised: the mod takes 500 KB/s by
default, and the server's upload is not seen in its tick times.

Measured on 3 CPUs with one player's mod on an otherwise empty server, a radius of 48 chunks
(625 sections, none generated yet) is filled in about 52 seconds instead of 5 minutes; with 100
players flying through new land the ticks take as long as with fixed limits.

## Other versions of the mod

Clients with another protocol version get a message on their first request that says which
version this server speaks, and their mod then works as on a server without support (terrain only
from the chunks it received).

## Session recordings and replays

With `generate = false` the plugin only reads chunks and sends plugin messages, which only the
client sees. None of its calls counts as a plugin intervention then: a server that records its
sessions for replays (`debug.session-recording`) can run it. Generating chunks counts as one, so
such a server turns `generate` off.
