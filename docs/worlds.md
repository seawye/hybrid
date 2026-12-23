# Worlds: formats, layouts, data packs, saving and backups

Crate: `hybrid-storage`. All keys below are in `hybrid.toml`; their defaults and ranges
are in the [configuration reference](configuration.md).

## Formats

| Format | Files | Used for |
|---|---|---|
| Own format (`hybrid`) | `region/r.<x>.<z>.vwr` (also for `entities/` and `poi/`), marker `<level>/hybrid/format` | New worlds (`storage.world-format = "hybrid"`, the default). |
| Anvil (`anvil`) | `region/r.<x>.<z>.mca`, as Vanilla | Existing Vanilla, Paper and Spigot worlds; new worlds with `storage.world-format = "anvil"`. |

`level.dat`, player data (`players/`) and the saved data in `data/` are Vanilla files in both
formats. A world keeps the format it was found in until it is converted.

The player data can live elsewhere, e.g. in a database or shared across a network: a plugin
that declares `provides = ["player-data"]` ([providers](plugins-providers.md#player-data-store))
or a custom build (`ServerBuilder::player_data`) fills the `player-data` slot, and the server
reads and writes each player's data, statistics and advancements through it instead of the
files in `players/`. A join waits for the store's answer and is refused when it cannot read the
player, so nothing is ever saved over data that could not be read.

Vanilla, Paper and Spigot cannot read the own format: an own-format world copied into them is
generated anew. Use `hybrid export` (below) first. As a reminder, Hybrid keeps a short
note, `<level>/README-HYBRID.txt`, in every own-format world (rewritten at startup only when
its text changed) and removes it when the world is in the Anvil format. The other servers
ignore it.

Paper/Spigot plugins that read the region files themselves (Pl3xMap, BlueMap, squaremap,
Dynmap's full render, Chunky's trim) find none in an own-format world; the server warns about
them at startup. Use the Anvil format for such worlds (`storage.world-format = "anvil"` with
`storage.convert-world = true`, or `hybrid convert --to anvil`).

The own format keeps Anvil's 32 × 32 chunk grid per file, so conversion is 1:1 per file. Its
records are zstd-compressed (`storage.compression-level`), and every record carries a
checksum that is checked on every read. Each file has two copies of its index: a save writes
new records next to the old ones and then the older index copy, so a crash at any point leaves
the file as of its last completed save.

### Converting and exporting

| How | What |
|---|---|
| `hybrid convert [--to hybrid\|anvil]` | Converts a stopped world into the given format (default: `storage.world-format`). |
| `storage.convert-world = true` | The same at startup, before the world loads. |
| `hybrid export <folder> [--to anvil\|hybrid]` | Writes a copy of the world in the other format into `<folder>`: by default a Vanilla (Anvil) copy of an own-format world, with `--to hybrid` an own-format copy of an Anvil world. Every file is copied, every record verified; the world itself stays unchanged. |
| `hybrid upgrade-world` | Rewrites every chunk of an own-format world that an older Minecraft version wrote (otherwise chunks are upgraded when they are saved). |

A conversion never risks the original: the new files are written next to the old ones, read
back and compared record by record before the switch. Then the originals are moved into
`world-format-backup/<time>/` (`storage.keep-converted-files`, on by default) or deleted. If the
check fails, the world stays as it was and the server starts with it.

Converting an Anvil world to the own format pays off: in a measurement on a Paper world of
66,000 chunks, reading a chunk took 0.22 instead of 0.38 ms and saving it 0.08 instead of
0.51 ms, 12–31 % less CPU per loaded chunk. A server that starts on an Anvil world while
`storage.world-format = "hybrid"` says so in one log line with the command; it never converts
on its own.

Paper does not mark the light it stores as complete (`isLightOn = 0`), so every chunk of a Paper
world is lit again and saved again when it first loads (about 0.8 ms per chunk). The conversion
to the own format does this once: each such chunk whose eight neighbours are stored full chunks
gets the light the server would compute for it when it loads, cell by cell the same, and is
stored as lit. Chunks at the edge of the generated area and chunks Vanilla stored as lit are
converted as they are. The log line of the conversion counts the chunks it lit.

A conversion that stopped (killed, disk full, an unreadable chunk) is resumed by running it
again: files that were already verified and whose original did not change since are kept. One
that stopped after every file was verified is finished at the next start. Dimensions of the
world's enabled data packs are converted and exported with the others; a world with dimension
folders the server does not load (those of a removed data pack) is not converted. An [extra
world](#extra-worlds) in a dimension folder (one with its own world settings) is not part of the
default world: it is converted on its own when it loads, and `hybrid export` leaves it out
like an extra world in a folder beside the default world.

An own-format world written by an older Minecraft version is read by newer servers (block and
entity ids are mapped by name); a world of a newer version is refused.

### Worlds from before 1.20

Worlds and chunks from Minecraft 1.20 on are upgraded when they load. A world last saved by an
older version (1.12 to 1.19) is upgraded once at start; with `storage.upgrade-old-worlds = false`
it is refused instead, and nothing in it is changed (see
[Worlds of older Minecraft versions](#worlds-of-older-minecraft-versions)). A newer world can
still hold single chunks that no version since 1.20 has loaded. Such a chunk is refused when
it would load: the log names the chunk, the world folder and the dimension, and the chunk stays
unloaded. It is never generated again and never saved, so its data on disk stays as it is.
Players see a gap there, and new chunks right next to it are not generated. For both cases,
stop the server, open the world once with the matching Vanilla server
(`java -jar server.jar --forceUpgrade`), and start Hybrid again.

## Worlds of older Minecraft versions

| Last saved by | What happens at startup |
|---|---|
| Minecraft 1.20 or later | The world is opened as it is; chunks, entities and player data of older versions are upgraded when they load, like Vanilla does. |
| Minecraft 1.12 to 1.19 | The server upgrades the whole world once before it loads (below; `storage.upgrade-old-worlds`, on by default). With the switch off the world is refused and nothing is changed. |
| Before 1.12 | Refused. Open the world once with the Vanilla server of this version (`java -jar server.jar --forceUpgrade`) and start again. |

The upgrade of a 1.12–1.19 world does what Vanilla's `--forceUpgrade` does, in Hybrid and
without Java: the 1.13 block changes, the new chunk format and height of 1.18, block entities,
entities, items, signs, books, maps, animals and villagers, the Nether and the End, `level.dat`
and the player data. It runs once, at the first start with the old world:

- **The original is kept.** The server writes an upgraded copy next to the world folder
  (`<level>.upgrading/`) and reads the original only. When the copy is complete, the original
  folder is renamed into `<level>-before-upgrade-<data version>/` and the copy takes its place.
  Spigot worlds' `<level>_nether/` and `<level>_the_end/` are upgraded the same way. Delete the
  backup folder once the world works.
- **Nothing is guessed.** If anything cannot be converted safely, the start stops with a list of
  the chunks and the reason (for example blocks of a mod, a damaged chunk, a customized world),
  the copy is removed and the world stays as it was.
- **Interrupted?** Start again: a copy that was not complete is made again; a complete one is put
  in place.
- It needs as much free disk space as the world takes, and some time for large worlds (several
  region files are upgraded at the same time).
- Not upgraded: statistics and advancements (they are kept), and [extra worlds](#extra-worlds);
  upgrade those once with Vanilla `--forceUpgrade`.

Every night, worlds of every version from 1.12 to 1.19 are upgraded once by Vanilla and once by
Hybrid and compared block by block, with block entities, entities and their items. The switch
is on by default because these comparisons are free of differences.

## Folder layouts

`storage.layout` decides where the nether and the end live:

| Layout | Overworld | Nether | End |
|---|---|---|---|
| `vanilla` (Vanilla and Paper) | `<level>/dimensions/minecraft/overworld/` | `<level>/dimensions/minecraft/the_nether/` | `<level>/dimensions/minecraft/the_end/` |
| `spigot` (Spigot and CraftBukkit) | `<level>/dimensions/minecraft/overworld/` | `<level>_nether/dimensions/minecraft/the_nether/` | `<level>_the_end/dimensions/minecraft/the_end/` |

Dimensions of data packs (`data/<namespace>/dimension/<path>.json`, loaded at startup like
Vanilla, with the dimensions of `world_gen_settings.dat`) live in
`<level>/dimensions/<namespace>/<path>/`, with `spigot` in
`<level>_<namespace>_<path>/dimensions/<namespace>/<path>/`.

Players, `level.dat` and the world-wide saved data stay in `<level>/` in both layouts. A world
found in the other layout is moved into the configured one once at startup, so a world can go
between Hybrid and Paper or Spigot without manual moving (Anvil format, or after
`hybrid export`).

## Extra worlds

Besides the default world (`level-name` with its Overworld, Nether and End) a server can run
more independent worlds at once, like Multiverse on Paper. Each one is a single dimension. A new
one is stored as Paper 26 stores the worlds it creates, as a dimension folder of the default
world, so a server folder moves between Hybrid and Paper 26 as it is:

| File in `<level>/dimensions/minecraft/<name>/` | What |
|---|---|
| `region/`, `entities/`, `poi/` | Its chunks, entities and POI, in `storage.world-format` (Paper reads the Anvil format). |
| `data/minecraft/world_gen_settings.dat` | Its seed and generator (Vanilla's file; the dimension under the Vanilla key of its environment, as Paper reads it). |
| `data/paper/level_overrides.dat` | Its spawn (Paper's file, also its game time, game mode and difficulty for Paper). |
| `data/` | Its other saved data (raids, chunk tickets, ...). |
| `level.dat` | Hybrid's: its name and its [stored generator choice](#world-generators); Paper and Vanilla ignore it. |
| `session.lock` | Held while it is loaded. |
| `hybrid-unfinished-world` | Only while the world is being created, until all its files are safely on the disk. If the power fails in that moment, the next start creates what is missing of the new world again. |

`level.dat` and the world settings are written as soon as the world is created, so plugins that
check the folder (Multiverse-Core) see a world also when the server stopped before its first
save. Paper and Multiverse-Core look for a world's folder there (`World.getWorldFolder` is that
folder); the default world's own dimensions, `level.dat` and `world_gen_settings.dat` stay as
they are, and Vanilla does not see the extra world.

A world saved in its own folder `<name>/` before (by an older Hybrid, Spigot or CraftBukkit:
`<name>/level.dat`, `<name>/data/minecraft/world_gen_settings.dat`, chunks in
`<name>/dimensions/minecraft/<name>/`) stays there and loads from there; it is never moved. A
folder `<level>/dimensions/minecraft/<name>/` that holds no world (empty, or leftovers without
world settings, `level.dat` or chunks) would hide such a world from plugins that look in the
dimension folder first, so at the start an empty one is removed and one with leftovers moved
aside to `<name>.moved-<seconds>/` (both logged). A world Paper 26 created opens in place, with
the spawn of `data/paper/level_overrides.dat`; a world a Bukkit server created keeps Vanilla's
dimension keys in its files, the one of its environment is used.

Its dimension key is `minecraft:<name in lower case>` (for `/execute in`, `/tp` and data
packs), and its rules come from `[worlds."minecraft:<name>"]` like those of any dimension.
The player data is the server's: one file per player, as Bukkit keeps it. Time, weather, game
rules and difficulty are shared or the world's own, see
[Game rules, weather, time and difficulty](#game-rules-weather-time-and-difficulty). Without extra
worlds nothing changes.

Extra worlds are declared in `hybrid.toml` and loaded at startup (the first start in a Paper
or Spigot folder declares that server's worlds, see [Moving from Paper or Spigot](migration.md)):

```toml
[extra-worlds.lobby]
environment = "normal"     # normal, nether or the_end: its dimension type
generator = "flat"         # normal, flat, void, amplified, large_biomes, a dimension key,
                           # or a plugin generator: plugin:<name>[:<id>], bukkit:<Plugin>[:<id>]
seed = ""                  # empty: random; a number or a text like level-seed
generate-structures = true
```

`generator`, `seed` and `generate-structures` only matter when the world is created; an
existing world keeps what it was created with. A dimension key as generator (e.g.
`minecraft:overworld` or a data pack's dimension) takes that dimension's generator.

Plugins create, load and unload extra worlds while the server runs (`Server::create_world`,
`load_world`, `unload_world`; events `on_world_load` and `on_world_unload`) and move players
between worlds (`Server::move_player`). A world loads in the next global phase (the server
thread waits for its spawn area, like Bukkit's `createWorld`); unloading saves it, releases its
folder and frees its memory, and is refused while players are in it. Unloading without saving
drops the changes of loaded chunks, finishes the writes already under way and then never touches
the folder again. A plugin that deletes an unloaded world (Multiverse's `/mv delete`) removes its
folder. Each world ticks on its own thread with `performance.tick.parallel-dimensions`, like
every dimension.

**Portals and respawns** work as on Spigot: a nether portal in an extra world leads to the
default world's Nether (from a world of the `nether` environment to the Overworld), an end
portal to the default world's End (from a `the_end` world to the world spawn). Plugins can
point a portal elsewhere, also into another world (`on_entity_portal`, Multiverse-NetherPortals
style). Beds and respawn anchors in an extra world make it the player's respawn world;
without a respawn point players respawn at the default world's spawn, which is also where new
players join.

## Game rules, weather, time and difficulty

In Vanilla all worlds share these. On Paper each world has its own, and Java plugins expect that.
Hybrid can do both, with one option in `hybrid.toml`:

```toml
[worlds]
separate-values = "auto"   # "auto", true or false
separate-time = "auto"     # false: own rules, weather and difficulty, but the time is shared
```

| `separate-values` | What happens |
|---|---|
| `"auto"` (default) | All worlds share the values, as in Vanilla. As soon as there are Java plugins (Paper or Spigot plugins in `plugins/`), each world has its own. |
| `true` | Each world has its own, with or without plugins. |
| `false` | All worlds share the values, also with Java plugins. |

**When each world has its own values**, a command changes the world it runs in: for a player the
world they are in, for the console the main world. Use `/execute in` to reach another world:

```
gamerule keep_inventory true
execute in minecraft:the_nether run gamerule keep_inventory true
execute in minecraft:the_nether run difficulty hard
execute in minecraft:lobby run weather clear
```

This applies to `/gamerule`, `/weather`, `/time`, `/difficulty` and `/setworldspawn`. The world a
player dies in decides whether the player keeps the inventory (`keep_inventory`), not the world of
the respawn. `/setworldspawn` still sets the place where players without a bed respawn. The game
time (`/time query gametime`), hardcore, the difficulty lock and `/schedule` stay the server's.
`difficulty` in `server.properties` is the difficulty of new worlds.

**Nothing changes for players at the switch.** The first time the worlds become separate, each one
starts with a copy of the values used until then. If a world still had other values in its files
(for example from an earlier time on Paper), the log names them with the command that sets them
again, and the old files are kept in the world's folder in `data/hybrid/values_before_<game time>/`.
If Paper was the last server that used the folder and there are Java plugins, each world keeps its
values from Paper.

With `"auto"` the worlds stay separate when the last Java plugin is removed later. Set `false` to
share the values again: all worlds then use those of the main world.

## World generators

A world is generated by the server's generator (`level-type`, an extra world's `generator`)
unless it names a plugin generator, per world like `worlds.<name>.generator` of Bukkit's
`bukkit.yml`:

```toml
[worlds."minecraft:overworld".generation]
generator = "plugin:terra:overworld"   # a native plugin's generator "terra", id "overworld"

[extra-worlds.skyblock]
generator = "bukkit:VoidGen"           # a Bukkit plugin's getDefaultWorldGenerator(world, id)
```

- `plugin:<name>[:<id>]` is a generator a native plugin registered (`slots::generator` of the plugin SDK);
  the id goes to the plugin. `bukkit:<Plugin>[:<id>]` asks a Bukkit plugin through the Bukkit
  layer, as `Plugin:id` in `bukkit.yml`. Without a `generation.generator`, a world takes
  `worlds.<name>.generator` of a `bukkit.yml` in the server folder (a server moved from Bukkit
  or Paper; `<level-name>_nether` and `<level-name>_the_end` for the default world's Nether and
  End).
- A plugin generator that is missing, or that has no generator for the world, stops the world
  from starting: it is never generated with another generator.
- `generation.engine` is how the built-in generator computes: `exact` (Vanilla's terrain bit
  for bit) is the only engine so far.
- The choice is **stored in the world** when it is first started (`level.dat`,
  `Data.hybrid.generators.<dimension>`; Vanilla ignores it) and wins on every later start: a
  changed configuration or profile never switches an existing world, the difference is logged.
  `generation.switch = true` takes the configured generator anyway; new chunks then come from
  the new one and do not fit at the border to the old chunks (steps, cut caves). A world from
  Vanilla, Paper or an older Hybrid has no stored choice: it keeps the exact engine and takes
  the configured generator (so an imported Bukkit world keeps its plugin generator).
- `world_gen_settings.dat` of a world with a plugin generator keeps Vanilla's terrain, so
  Vanilla and other servers can open it.

## Data packs

Data packs in the world's `datapacks/` folder (folders or zip files) load as in Vanilla: a new
pack is enabled at the start and by `/reload`, `/datapack` enables and disables packs, and the
selection is kept in `level.dat`.

A file of a reloadable registry that cannot be loaded (a loot table, predicate, item modifier,
context provider, slot source, advancement or recipe with broken JSON, a missing field or an old
format, such as a predicate with `condition` instead of `type`) is a registry loading error. As
in Vanilla it fails the whole load, not just that file. The server log lists every broken file
by registry and id:

```
Registry loading errors:
> Errors in registry minecraft:predicate:
>> Errors in element orbital:c_nuke: missing field `type`
```

- **At the start** the server then stops with `Failed to load datapacks, can't proceed with
  server load. You can either fix your datapacks or reset to vanilla with --safeMode`. Fix or
  remove the pack, or start once with `hybrid run --safeMode`: only the Vanilla data pack (and
  the feature packs the world needs) is loaded. The other packs stay in the folder and are not
  disabled, so the next normal start or `/reload` enables them again.
- **`/reload`**, `/datapack enable` and a plugin's `Bukkit.reloadData()` fail with "Reload
  failed; keeping old data": the packs, functions, loot tables, recipes and advancements loaded
  before stay. The selection in `level.dat` stays as it was, so the next `/reload` tries the
  pack again once it is fixed.

A function file that does not parse only leaves out that function (`Failed to load function`),
and a broken tag file only that tag, both logged, as in Vanilla. Broken JSON in the other
registries of data packs (biomes, dimensions, structures, variants and the rest, which load only
at the start) stops the start.

## Saving

- **Autosave** runs at Vanilla's interval (every 5 minutes of game time, or
  `performance.autosave.interval`). A save round captures the changed chunks after the world
  tick from the time left in the tick (`storage.autosave.tick-budget`), spread over as many
  ticks as needed, so saving causes no tick spikes.
- **Disk work** (reading and writing files) runs on its own IO threads (`storage.io-threads`),
  compression on the shared worker pool. `storage.max-pending-writes` bounds the memory of
  saves waiting for a slow disk.
- With both built-in stores, the server saves inventories, chunks, block entities and
  loose items together for Anvil and VWR. After a crash it can roll back to the last complete
  group. Keep `<level>/hybrid/transfer.redo` with the world and all its dimensions until
  recovery finishes. Startup and offline export replay this file under the session lock.
  If recovery reports an error, keep the journal, correct the disk problem or restore a
  consistent backup. Use the server backup command for a running world.
  Each group holds every item exactly as it was at its point in time. Positions and timers of
  entities and block entities whose items did not change may be up to about a second older
  (`storage.journal-cut`).
- **Small files** (`level.dat`, player data, `data/`) are written to a temporary file, synced
  and renamed over the old one; `level.dat_old` and `<uuid>.dat_old` keep the previous version
  as in Vanilla.
- `save-all` and backups wait up to 10 seconds while a player or an entity is on its way between two
  worlds, so that both worlds are saved together.
- `save-all flush`, `stop`, Ctrl+C and SIGTERM save every world completely before the server
  exits. `session.lock` keeps a second server from opening the same world.
- **Something cannot be written** (a full disk, a read-only folder, one broken file): everything
  else is saved. What is missing stays in memory, the server keeps running and tries it again
  until it works. The console says at once what is not saved, since when and what you can do, and
  repeats it after 1, 5, 15, 30 and 60 minutes and then every hour. Records written before stay
  intact.
  - `stop` waits up to 30 seconds for it. If something is still not saved then, the console lists
    it and the server ends with exit code 1.
  - A record whose file cannot be written waits in `hybrid/transfer.redo` and is written at
    the next start.
- **After a crash** of a world (an error in the middle of a tick), that world is not saved again:
  parts of it may be missing at that moment. It keeps its last save. All other worlds and the
  players go back to that same save, so that no item is lost or there twice. This also happens
  with the world format `anvil`. The console names the world that is not saved. Beta.37 and older
  could save the crashed world with parts missing.
- **Damaged files** are never saved over without a copy: an unreadable chunk, entity or POI
  record goes to `<dimension>/unreadable/` before the chunk is generated again (a chunk from
  before 1.20 is not generated again at all, see [above](#worlds-from-before-120)), a damaged
  own-format region file is kept as `<file>.damaged-<time>`, and a damaged `level.dat`, player,
  statistics, advancements or saved data file as `<file>.corrupted-<hash>`.
- **Large records:** a chunk, its entities or a player may take up to 1 GiB uncompressed.
  - Above 100 MiB the server reads a record only if the machine has the memory for it. If not, the
    record stays on disk as it is and the console says how much memory is missing.
  - Above 1 GiB the largest containers, entities or items go to files of their own in
    `<dimension>/set-aside/` or `<level>/players/set-aside/` (gzip-compressed NBT), and the
    console names them. Everything else is saved in its usual place.
  - The server puts them back where they were as soon as the chunk or player loads again. So keep
    both folders with the world, also when you copy or move it; backups contain them.
  - Files that Beta.37 or older put there are not read on their own: the save does not say where
    they belong.
  - Older Hybrid versions (up to Beta.36) cannot read a record above 100 MiB. They leave it
    alone and read the rest of the world.
- **Which server a world belongs to:** `hybrid/transfer.redo` can hold changes for worlds
  outside the world folder (extra worlds in folders of their own, or the Nether and the End in the
  `spigot` layout). The server only makes them if it wrote the file itself. It knows this by an id
  that is the same in `.hybrid-server-id` (in the server folder) and
  `<level>/hybrid/server-id`.
  - Copy or move the whole server folder, including `.hybrid-server-id`, and there is nothing
    to do.
  - If you copy only a world folder whose server did not stop cleanly, the start stops when the
    file would change another world. The message names the file. Delete it if the world comes from
    somewhere else. If it is your own server's, copy the id as the message says and start again.
  - A world that was stopped cleanly has no such changes and starts everywhere.
  - Beta.37 and older have no such ids. The first start of a newer version writes them. If the older
    version was killed and left changes for other worlds, that start stops once with this message.
- **Symbolic links** inside a world folder are refused at start, like in Vanilla: saves would
  write through them to places outside the world. The world folder itself may be a link.

## Pregenerating chunks

Generating terrain is the most expensive work of a server: a world whose area is generated
ahead of time loads it from disk when players explore, which is much faster.
`/hybrid pregen start` generates every chunk of a square or circle around a center (or the
whole world border), and `/hybrid pregen confirm` starts it after showing how many chunks it
covers and how much disk space they take (see [Commands](commands.md)):

```text
/hybrid pregen start minecraft:overworld spawn radius 5000 shape circle
/hybrid pregen confirm
/hybrid pregen status
```

- The chunks are generated exactly as when players walk there (the same generator, structures,
  light), saved and unloaded again, so memory use stays flat however large the area is. It
  goes in a spiral from the center and, once a ring of the spiral takes longer than chunks stay
  loaded, region by region (32 × 32 chunks) around it, so the neighbours a chunk needs are
  still in memory.
- Finished chunks are skipped without loading them, so a stopped pregeneration (`pause`,
  `cancel`, a restart) is quick to start again. Chunks saved half finished, as they lie around
  every explored area, are finished. Anvil files keep the generation status only inside each
  chunk, so there the server reads it from the chunk first; the default format has it in its
  index.
- It uses the spare capacity of the server at full speed and admits no new chunks while ticks
  get slow, so players online do not lag. Its progress survives restarts.
- Every generated chunk takes disk space: about 5 KiB in the overworld in the default format,
  about twice that in Anvil. A circle with a radius of 5000 blocks is about 300,000 chunks,
  1.5 GiB (3 GiB in Anvil).
- `pregen.idle` (off by default) pregenerates a circle of `pregen.idle-radius` blocks (3000)
  around the overworld spawn while nobody is online and pauses as soon as someone joins. Once
  done (or cancelled) it does not run again until the radius changes; turning it off stops it.
- Plugins that pregenerate (Chunky through the Paper layer, native plugins through the plugin
  API) keep working as before.

## Trimming barely visited chunks

Players who explore leave behind many chunks they only flew or rode past. The first-party
plugin `hybrid-trim` (`/trim`) removes such chunks to save disk space; when someone comes
back, they are generated again from the world seed, the same as before. It is not part of the
server. Put `hybrid-<version>-mc<minecraft>-trim.soul` from the matching
[plugin release](https://github.com/seawye/hybrid-trim/releases) into `plugins/`.
Through Beta.34 use the [server release](https://github.com/seawye/hybrid/releases). The plugin never
touches a world file itself: it asks the server (plugin interface `hybrid.trim`), which
judges, stores and removes the chunks. A chunk is only removed when its stored data shows
nothing of players:

- players spent at most `max-inhabited-seconds` (10 seconds) near it (Vanilla's
  `InhabitedTime`, counted while a player is within 128 blocks): flying past with elytra stays
  below that, while walking, riding, building or mining near a chunk take longer;
- no block entity players made or used: signs, banners, player heads, beacons, shulker boxes,
  containers with items that did not come from a loot table, named or locked blocks, vaults
  and trial spawners that know players;
- no entity of players: dropped items, item frames, armour stands, paintings, boats,
  minecarts (except untouched mineshaft carts), projectiles, displays, and no mob that is
  named, tamed, leashed, saddled, persistent, from a bucket, built by players or a villager
  that traded;
- no data of plugins or mods, and every record of it is readable;
- it is not within `protect-radius` chunks (4) of a place of players: their respawn points
  (beds, respawn anchors), last positions and death locations, lit nether portals and
  lodestones; not within `spawn-radius` chunks (16) of the world spawn (in the End of
  0 0); not loaded and no player within the view distance;
- its records are still the ones the scan looked at: a chunk saved after the scan stays.

Pregenerated chunks nobody visited are removed as well. Worlds of plugin generators are not
trimmed: they may not generate removed chunks the same way again.

```text
/trim start minecraft:overworld
/trim confirm
/trim status
/trim undo
```

- `start` only looks: it shows the chunks to remove, their area and the disk space freed, how
  many chunks stay and why, and the regions with the most chunks to remove (a click teleports
  there). `inhabited <seconds>` uses another limit for this trim. Nothing changes before
  `confirm` (within 30 minutes).
- The trim works region by region in the background and waits while ticks get slow. For each
  region the server reads the chunks again, judges them again, writes them into the undo
  store (`trim/` in the server folder) and syncs it, and only then removes them on the world's
  thread, where they are not loaded, no player is near and the world did not save them
  meanwhile; then the region files are rewritten without the removed chunks, into a new file
  that replaces the old one only when it is complete, so a crash leaves the old or the new
  file. Its progress survives restarts.
- `/trim undo` puts the chunks of the newest trim back where no chunk was generated meanwhile.
  The undo store is kept for `keep-days` days (14) or until `/trim purge`.
- The trim refuses to start when the disk has too little free space for the undo store. Before
  the first trim of a world a named backup `pre-trim` is made when backups are set up
  (`backup.interval`, the plugin's `backup-first`).
- The world must stay in its format between a trim and its undo.

The settings are in `plugins/hybrid-trim/config.toml` (an environment variable
`HYBRID_TRIM__<KEY>`, e.g. `HYBRID_TRIM__KEEP_DAYS`, wins over the file). A `[trim]`
section of an older `hybrid.toml` moves there once at the start; undo stores of trims made
before stay usable.

## Backups

`backup.interval` (minutes, off by default) makes backups of the world in `backup.directory`
while the server runs: the server saves, then a background thread reads the files, so ticks
never wait. Region files are read while no chunk is written into them, so every chunk in a
backup is complete. `/hybrid backup [<name>]` makes one at once; a backup with a name is
never deleted by `backup.keep`, which limits the number of the others (the oldest go first).

**Formats** (`backup.format`):

- `"incremental"` (default): each backup is a small manifest `<level>-<date>_<time>[-<name>].manifest`
  listing every file with the SHA-256 of its content; the contents lie once in
  `backup.directory/objects/`, compressed with zstd (`backup.compression-level`). A file that
  did not change since the previous backup is neither read nor stored again, so a backup of a
  large world whose players changed a few regions takes seconds and adds only those regions.
  Every backup is still a complete snapshot: deleting older ones never affects newer ones, and
  rotation deletes only objects no remaining backup needs. This is the default because it
  saves most of the space and time while each backup stays restorable on its own.
- `"zip"`: one self-contained zip archive `<level>-<date>_<time>[-<name>].zip` per backup with
  every file, readable by any zip tool.

`/hybrid backup list` shows each backup with the size of the world it holds; its hover shows
what it added to the folder, and the header the size of the whole folder.

**Restoring.** A running world is never overwritten. `/hybrid backup restore <backup>`
(`latest`, a time stamp such as `2026-12-05_15-00-00`, or a backup's name) shows the folders it
replaces and asks for a confirmation. Once confirmed, the restore is scheduled in
`restore-pending.txt` in the server folder, and `backup.keep` does not delete that backup
meanwhile. `/hybrid backup restore cancel` drops the scheduled restore.

At the next start the server locks the world, and before it reads the world it does this:

```mermaid
flowchart TD
    A[Read the whole backup] --> B{Every file there and undamaged,<br>enough disk space?}
    B -- no --> C[Nothing is changed,<br>the start stops with the reason]
    B -- yes --> D[Back up the current worlds as before-restore]
    D --> E[Mark the folders with restore-unfinished.txt]
    E --> F[Empty and fill the folders]
    F --> G[Remove the marks, start the server]
```

- **Something is wrong with the backup:** delete `restore-pending.txt` to start without restoring, or
  restore another backup.
- **The restore was interrupted** (a power failure, a full disk): the next start does it again, with
  the same backup. `before-restore` stays as it was made.
- **`restore-unfinished.txt` is in the world folder, but no restore is scheduled** (it was cancelled,
  or the folder was copied): the world is incomplete, and the server does not start with it. Restore a
  backup, for example `before-restore`. Do not just delete the file: the server would open the
  incomplete world and generate what is missing.

Beta.37 and older restore without these checks and marks.

From the command line, with the server stopped:

```sh
hybrid backup list
hybrid backup restore latest                # in place; the worlds are kept as before-restore
hybrid backup restore 2026-12-05_15-00-00 --to /srv/copy   # into a new folder
hybrid backup export latest --to world.zip  # an incremental backup as one zip archive
```

Restoring an incremental backup checks every file against its hash. `/hybrid backup export
<backup>` writes the zip archive into `backup.directory/exports/` while the server runs.

**Remote copies** (`backup.remote`): with an `endpoint`, each backup is uploaded in the
background to an S3-compatible bucket (AWS S3, MinIO, Backblaze B2, Cloudflare R2), objects
first so that a backup on the remote is always complete; what the rotation deletes locally is
deleted there too (enable versioning or object lock on the bucket to keep deleted backups).
Failed requests are retried with growing pauses; what is still missing is uploaded after the
next backup, and `remote-state.txt` in the backup folder records what is there. Files above
64 MiB go up in parts. The next backup waits until an upload is done (it is skipped meanwhile),
and stopping the server ends an upload after its current request.

```toml
[backup.remote]
endpoint = "https://s3.eu-central-1.amazonaws.com"   # R2: https://<account>.r2.cloudflarestorage.com
bucket = "my-backups"
prefix = "survival/"
region = "eu-central-1"                              # R2: auto
path-style = true                                    # MinIO needs it
```

The keys come from `access-key` and `secret-key`, from the environment variables
`HYBRID_BACKUP__REMOTE__ACCESS_KEY` and `HYBRID_BACKUP__REMOTE__SECRET_KEY`, or, when both are
empty, from `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY`. They are never logged or shown.
`/hybrid backup status` shows the remote and the last upload.
