# Moving from Paper or Spigot

Put the Hybrid binary into the folder of a Paper, Spigot or Bukkit server and start it: the
first start takes over the server's settings, worlds and plugins. Only `hybrid.toml` is
written; Bukkit's, Spigot's, Paper's and Multiverse's files are read and never changed.

A folder counts as a Paper, Spigot or Bukkit server when it has no `hybrid.toml` yet and has
`bukkit.yml`, `spigot.yml` or Paper's `config/paper-global.yml` / `config/paper-world-defaults.yml`.
A later start reads the written `hybrid.toml` as usual; delete it to run the migration again.

## Settings

| Source | Taken over |
|---|---|
| `server.properties` | Read as on any server (Vanilla's keys). Hybrid writes it back with all its keys; the original is kept in `hybrid-migration/server.properties`. |
| The server's kind | `profile = "balanced"` with Paper's `config/` files, else `profile = "spigot"`. |
| `bukkit.yml` | `spawn-limits.*` (mob caps), `ticks-per.*-spawns` (spawn intervals), `ticks-per.autosave`, `worlds.<world>.generator` (as `bukkit:<Plugin>[:<id>]`). |
| `spigot.yml` `world-settings.default` and `world-settings.<world>` | View and simulation distance, `merge-radius`, `item-despawn-rate`, `arrow-despawn-rate`, `entity-activation-range` (ranges, villager immunities, `wake-up-inactive`), `entity-tracking-range` (players, animals, monsters, misc), `ticks-per.hopper-*`, `max-tnt-per-tick`, `max-entity-collisions`. |
| `spigot.yml` `settings.bungeecord` | `proxy.bungeecord` (BungeeCord forwarding), with the `allowed-tokens` of `plugins/BungeeGuard/config.yml` as `proxy.bungeeguard-tokens` (Hybrid checks them itself). |
| `config/paper-global.yml` | `proxies.velocity` (the secret, when forwarding is enabled), `misc.max-joins-per-tick`, `watchdog.*`, `chunk-system.*-threads`, the `unsupported-settings` exploits (headless pistons, permanent block break, piston duplication, unsafe end portal teleportation). |
| `config/paper-world-defaults.yml` and a world's `paper-world.yml` | `anticheat.anti-xray`, `chunks.auto-save-interval`, `chunks.delay-chunk-unloads-by`, `collisions.max-entity-collisions`, `entities.behavior.inactive-mob-goal-selector-throttle-rate`, `entities.spawning` (despawn ranges, spawn limits, ticks per spawn), `environment.max-block-ticks` / `max-fluid-ticks`, `misc.redstone-implementation` (`VANILLA`, `ALTERNATE_CURRENT`), `unsupported-settings.fix-invulnerable-end-crystal-exploit`. |

Newer Paper builds of 26.4 move the settings of `bukkit.yml` and `spigot.yml` into `config/` and the
worlds' `paper-world.yml` and delete the two files; the settings of the table are taken from there
too.

A value is written only where it differs from the profile (for a world: from the server's
values), with a comment naming the file, the key and the value it came from. Per-world values
go into `[worlds."<dimension>"]`: `minecraft:overworld`, `minecraft:the_nether` and
`minecraft:the_end` for `<level-name>`, `<level-name>_nether` and `<level-name>_the_end`, and
`minecraft:<name>` for an extra world. A value Hybrid has only server-wide (e.g.
`misc.redstone-implementation` of a single world) is not taken per world.

The log of the first start lists, once, what was migrated, every setting without a Hybrid
equivalent (per file, by its YAML path) and every value that could not be taken (out of range,
an option Hybrid does not have).

## Worlds

- **The default world** (`level-name`) with its Nether and End is used where it is: Paper 26
  keeps them in `<level>/dimensions/minecraft/`, Spigot in `<level>_nether/` and
  `<level>_the_end/`, for which `storage.layout = "spigot"` is written so nothing is moved (see
  [folder layouts](worlds.md#folder-layouts)).
- **The format stays Anvil**, also for worlds created later: `storage.world-format = "anvil"` is
  written, because Paper and Spigot cannot read Hybrid's own format (they would generate such a
  world anew). With `"hybrid"` new worlds are faster; before the folder goes back, set
  `"anvil"` and `storage.convert-world = true` and start Hybrid once, which converts them.
- **Extra worlds** are registered as `[extra-worlds."<name>"]` with their environment and
  generator:
  - with Multiverse-Core, the worlds of `plugins/Multiverse-Core/worlds.yml` (version 4 and 5)
    that are on disk and loaded at startup (`auto-load`);
  - without it, every folder with a `level.dat` next to the default world (Spigot, CraftBukkit
    and older Paper) and every world Paper 26 keeps in `<level>/dimensions/minecraft/<name>/`
    (not the dimensions of data packs).

  The environment comes from Multiverse or the world's folders (`dimensions/minecraft/the_nether`,
  `DIM-1`); Paper 26 does not record it, so such a world without Multiverse is registered as
  `normal` (the log says so). The generator comes from Multiverse or `worlds.<name>.generator` of
  `bukkit.yml`. A world of Paper 26 is opened in place, in `<level>/dimensions/minecraft/<name>/`,
  with its spawn from Paper's `data/paper/level_overrides.dat`.

- **Game rules, weather, time and difficulty** of each world stay as they were on Paper when the
  server has Java plugins. Without Java plugins all worlds use those of the main world, as in
  Vanilla; the log says so when another world has other values, and
  `worlds.separate-values = true` keeps them apart. Paper's `time.affects-all-worlds` becomes
  `worlds.separate-time`. See
  [game rules, weather, time and difficulty](worlds.md#game-rules-weather-time-and-difficulty).
- **Worlds older than 1.20** (Spigot and Paper 1.12 to 1.19) are upgraded at the first start
  (`storage.upgrade-old-worlds`, on by default); the original is kept as a backup. See
  [worlds of older Minecraft versions](worlds.md#worlds-of-older-minecraft-versions).

## World UUIDs

Some plugins remember a world by its UUID (Bukkit's `World.getUID`, `World UID` in `/mv info`), for
example for homes, claims or warps. The UUID is part of the world's folder, so a world has the same
one on Paper, on Hybrid and back on Paper:

- a world in `<level>/dimensions/` has it in `data/paper/metadata.dat` of its dimension folder,
- a world in its own folder (Spigot, older Paper) in `<name>/uid.dat`.

| World | Its UUID on Hybrid |
|---|---|
| Taken over from Paper or Spigot | The one in the file. |
| New | A random one, written to the file. |
| Ran on Hybrid before it read these files (up to Beta.36), no UUID in its folder | The one it had on Hybrid so far, written to the file. |
| The same, but the folder also has a UUID from Paper | The one it had on Hybrid so far. Paper's file is not changed. The log names the world at the first start. |

The last row is for servers that already moved from Paper: their plugins have saved data with the
UUID Hybrid used, and that data keeps working. Which worlds that are is decided once, at the
first start, and only for worlds that Hybrid saved last. They are listed in
`hybrid-world-uuids.json` in the world folder, with both UUIDs. **To use Paper's UUID instead**,
stop the server, remove the world's entry from that file (not the file itself) and start again. On
Paper such a world has Paper's UUID again.

**Copied worlds:** two loaded worlds cannot have the same UUID. As on Paper, a copied folder is not
loaded as long as it has the original's file. Remove `data/paper/metadata.dat` and `uid.dat` from the
copy and it gets its own UUID. Multiverse's `/mv clone` does this itself. A world that is deleted and
created again is a new world with a new UUID.

## Back to Paper

Stop Hybrid, put the Paper jar back and start it: worlds, players and plugin data are used where
they are, with everything that changed on Hybrid. Game rules, weather, time and difficulty go
back as well: each world's own, or, when the worlds shared them, those of the main world for the main
world, while the other worlds have the ones Paper gave them. Only a world in the own format has to be
converted first (see above). Settings changed in `hybrid.toml` stay behind: Paper's own files are
as they were. `hybrid.toml` and the other new files can stay in the folder; Paper ignores them.

## Plugins

Paper and Spigot plugins in `plugins/` run on the Open Bukkit Layer as on any Hybrid server
(`plugins.openbukkit.auto-setup` installs it on the first start, see [plugins](plugins.md)). The log
of the first start lists the plugin jars it found.
