# Hybrid commands

Besides Vanilla's commands (and Paper's `/plugins`, `/version` with `commands.bukkit-commands`),
Hybrid has its own admin commands under `/hybrid <subcommand>`, alias `/soul`, also with
the namespace: `/hybrid:hybrid`, `/hybrid:soul`. They cost nothing while nobody uses
them: the figures are read when a command asks, and the profiler measures only while a profile
or a lag measurement runs. `/hybrid` alone (or `/hybrid help [<page>]`) lists the subcommands the sender may
use, in pages, each with a short description; hover shows every form and the permission node,
a click fills the command in. A line that does not parse gets the usage of its subcommand below
the error.

Each subcommand has its own permission node `hybrid.command.<subcommand>`. A permission
plugin (LuckPerms through the Paper layer, or a native plugin's permission provider) can grant
or deny it; without its answer the default operator level below applies. The command tree a
client gets shows only what the player may use. Texts are translatable
(`hybrid.command.*`) with English as the fallback.

| Command | Default | What |
|---|---|---|
| `/hybrid version` | everyone | Version, Minecraft version and commit, author, website and licence. Works in every profile; plain `/version` stays Vanilla's (or Bukkit's with `commands.bukkit-commands`). |
| `/hybrid status` | level 3 | TPS and tick times over the last 5 s, 1 min and 5 min (hover: average, p50, p95, max per window), resident memory of the process with its peak and limit, CPU use since the last `status`, players, per world the loaded chunks, entities and block entities, uptime and version. Names the [required plugins](plugins.md#required-plugins) that are not running. |
| `/tps` | level 2 | Ticks per second over the last 5 s, 1 min and 5 min, like Paper's `/tps`. Also `/hybrid:tps`; `/tps` without the namespace when `commands.bukkit-commands` is on (`balanced` and `spigot` profiles). Permission `hybrid.command.tps`. |
| `/mspt` | level 2 | Tick times (average, minimum, maximum in ms) over the last 5 s, 1 min and 5 min, like Paper's `/mspt`. Also `/hybrid:mspt`; `/mspt` with `commands.bukkit-commands`. Permission `hybrid.command.mspt`. |
| `/hybrid memory` | level 3 | Resident memory of the process and its parts: the worlds' chunks (blocks, light, heightmaps), entities and block entities, the cached chunk packets (per world on hover), the chunk copies the generation jobs running now work on (jobs per world on hover), the receive and send buffers of the connections (connections and bytes queued to send on hover), the program's code, the allocator's reserve of freed memory and, with the release allocator, what lies outside its pages (thread stacks, its own tables, a plugin JVM). "Other" is the rest of the heap: game data, registries, caches, work buffers of generation and light, plugins. Counting runs only when the command asks: nothing costs while it is unused. |
| `/hybrid chunks [<world>]` | level 3 | The chunks with the most entities and block entities, in one world or all; hover shows the entity types, a click teleports there. |
| `/hybrid entities [<world> [<type>]]` | level 3 | Entities by type; with a type the chunks with the most of it (click to teleport). |
| `/hybrid profile [<seconds>]` | level 4 | Profiles the server for 1 to 600 seconds (default 10): time per tick phase and world (network, plugins including the Paper layer, block ticks and redstone, chunk system, spawning, random ticks, entities, block entities, tracking, chunk sending, saving; plus the chunk system's work between ticks, which is not part of the tick time but takes the world's thread), entities by type, the chunks whose entities take the most time, plugins by their own time, natural spawn attempts by mob category, block work by kind (block entities, scheduled block and fluid ticks, block events, random ticks by block, precipitation checks), for each phase with such detail rows the time none of them took (the loops, untimed work like entity movement, the profiler's own clock reads), and synchronous chunk loads. Entity types and block work list every row with at least 1 % of the tick time, at least the top ten; the rest share one line, so each list still adds up to its whole time. All times are measured, not sampled. With parallel chunk ticks the spawn attempts run on several threads; their times are summed over the threads. The summary goes to the sender (with hover and teleport clicks), the full report to `profiles/profile-<date>.txt` in the server folder. One profile at a time. |
| `/hybrid lag [<seconds>]` | level 3 | The built-in lag finder: measures what the ticks spend their time on for 1 to 300 seconds (default 10), then shows the top of each ranking; `/hybrid lag stop` ends the measurement early. See [Finding lag](#finding-lag). |
| `/hybrid lag (chunks\|entities\|blocks\|worlds\|plugins) [<page>]` | level 3 | A full ranking of the last lag measurement, in pages of ten. |
| `/hybrid reload config` | level 4 | Reloads `hybrid.toml` and names the changed keys that apply now and those that need a restart. Also reads `multiversion-blocks.toml` and [`multiversion-resource-packs.toml`](configuration.md#resource-packs-per-minecraft-version) again and shows a warning for each entry it skips. Also from the console. |
| `/hybrid config [list [<section>] [<page>]]` | level 4 | Every setting of `hybrid.toml`. Without a section: the profile and the sections (the first part of the keys, and `worlds.<world>` for every loaded world), a click opens one. With a section (`performance`, `performance.threads`, `worlds.the_nether`): its keys in pages of eight, each with its value and where it comes from (`file`, `world` for a world's section, `env` for an environment variable, `auto` when weak hardware lowered it, `default` for the profile's value). Hover shows the description, the allowed values, the profile's default and whether a change applies at once or after a restart; a click fills in `set`. The keys come from the same catalogue as the [configuration reference](configuration.md), so new settings appear by themselves. Also from the console. |
| `/hybrid config get <key>` | level 4 | One key in full: value, source, default, allowed values, when a change applies, description, and `[Change]` and `[Reset]` buttons. A world's key is `worlds.<world>.<key>` (`worlds.the_nether.performance.spawning.monster-interval`; `minecraft:` may be left out, a world whose name has dots goes in quotes). |
| `/hybrid config set <key> <value>` | level 4 | Checks the value (a wrong one is refused with the allowed values or range), writes it into `hybrid.toml` and reloads it like `/hybrid reload config`. The file keeps its comments, order and formatting: a key that is commented out (as in the generated file) is uncommented in place, the file is replaced atomically. The answer says whether the change applies now or after a restart (with a `[Restart]` button that fills in `/hybrid restart`); when an environment variable sets the key, it says that the variable keeps winning. Values: `true`/`false`, a number, a word of an enumeration, `auto`, `vanilla` or `disabled` where the key accepts it, text (quotes optional), lists as `a, b` or `["a", "b"]`. Tab completion offers the keys part by part and the values a key accepts. |
| `/hybrid config reset <key>` | level 4 | Takes the key out of `hybrid.toml` (a key on its own line is commented out with the profile's value, so its documentation stays) and reloads, so the profile's value applies again. |
| `/hybrid config search <text>` | level 4 | The keys whose name or description holds the text, names first. |
| `/hybrid debug <player>` | level 4 | Client edition and version (Java, Java through the multi-version layer, Bedrock), brand, language, ping, address, world, view distance (effective, client, server) and the packet rates over the next second. |
| `/hybrid session` | level 2 | Only with session recording on (`debug.session-recording`); otherwise the subcommand does not exist (not in the help, not completed). The running session: its start (UTC, the name of its folder), ticks and marks. Also from the console. |
| `/hybrid session mark [<note>]` | level 2 | Marks the running session for checking at the current tick: `meta.json` of the recording gets `"marked": true` and the mark with its tick and note (the note is not recorded as a command). The nightly replay replays marked sessions first, at least up to the last mark, names the marks in its report, and the test servers keep them. Also from the console. |
| `/hybrid plugins [list [<page>]]` | level 4 | Every plugin (in pages of ten), native ones and the Paper/Spigot plugins of the Open Bukkit Layer, with version and state (enabled in green, disabled in red). Also from the console. |
| `/hybrid plugins reload` | level 4 | Loads all Paper/Spigot plugins anew while the server runs and players stay online: the plugins are disabled in reverse order (they save as on a shutdown), the Open Bukkit Layer drops their classes and loads itself and every plugin jar in `plugins/` from disk (new and changed jars and their configs), then enables them. Players see no join or quit; plugins find them online as after a reload on Paper. The plugins load in the background, only disabling and enabling run in the tick. One line tells how many plugins run and how long it took; a plugin that fails to load or enable is named and stays off, the others run. Unlike Paper's `/reload`, no class of the old plugins stays in memory. Also from the console. |
| `/hybrid plugins reload <plugin>` | level 4 | Loads one plugin, and the plugins that need it (`depend`), anew from its jar. Plugins that keep state in static fields or in other plugins can break this way; `/hybrid plugins reload` is the safe way. |
| `/hybrid plugins disable <plugin>` | level 4 | Disables a plugin and the plugins that need it. They stay disabled after a restart (`plugins/openbukkit/disabled-plugins.txt`) until `/hybrid plugins enable <plugin>`. |
| `/hybrid plugins enable <plugin>` | level 4 | Enables a disabled plugin (loading it first if it is not loaded); its dependencies must be enabled. |
| `/hybrid plugins load [<file>]` | level 4 | Loads and enables a jar put into `plugins/` while the server runs; the sender sees what loads, then the name and version of each plugin that runs or why one does not. Without a file it lists the jars of `plugins/` to load with a click. A plugin that listens to events no other plugin needed so far, or that needs Minecraft's internals while they are not loaded, gets them with `/hybrid plugins reload`. When the Open Bukkit Layer started without any plugin, it loads anew with the new jar instead (as `/hybrid plugins reload`), so the plugin gets every event and permission at once. Native plugins load only at the start. |
| `/hybrid players [<page>]` | level 3 | Every online player, by name and in pages of ten, with ping, client (Java version, through the multi-version layer, Bedrock) and world. Hover shows the UUID (and, for level 4, the address), a click runs `/hybrid debug <player>`. Also from the console. |
| `/hybrid ping [<player>]` | everyone | The own ping; another player's needs `hybrid.command.ping.others` (level 2). |
| `/hybrid worlds` | level 3 | The loaded worlds with their chunks (loaded, full), entities and players; hover shows the dimension type, view and simulation distance and what is not saved yet, a click teleports to the world's center. |
| `/hybrid restart [update] [<seconds> [<reason>]]` | level 4 | Restarts after a countdown (`restart.countdown`, 60 seconds, without seconds): players see it in the chat at fixed steps and above the hotbar in the last ten seconds; then the server saves like `/stop` and exits with `restart.exit-code` (75), which a process manager restarts (Docker or systemd with a restart policy, a panel's restart on crash). On Linux with `restart.keep-players` (on by default) the players stay connected instead: the server starts the program again in the same process, which takes over their connections, and they only see the world reload ([Updating without downtime](updating.md)); a new binary placed next to the old one as `<name>.new` is used for it. The answer says whether the players stay connected (and why not). `/hybrid restart update [<seconds> [<reason>]]` updates to that `<name>.new`: it checks the new binary first and answers with its version, or why it cannot be used. `/hybrid restart 0` restarts at once. `/hybrid restart cancel` stops the countdown. `restart.schedule` restarts at fixed times of day. |
| `/hybrid update [<seconds> [<reason>]]` | level 4 | Updates the server in one step ([Updating](updating.md#hybrid-update)): asks GitHub at once for the newest build of `updates.channel` (`beta` by default) for this Minecraft version, downloads it in the background (the ticks go on), verifies it against the release's `SHA256SUMS`, runs it once and then restarts onto it like `/hybrid restart update` with the countdown (`restart.countdown`, or `<seconds>`; `0` at once). On Linux with `restart.keep-players` the players stay connected; elsewhere the server exits with `restart.exit-code` and the start script, panel or the Builder must start it again (the answer says so). The answer names the new version, the plugin layers that follow at its first start, a newer release for another Minecraft version (only named) and, when it cannot update, why: already the newest, a program built from source, a container image, a failed download or checksum. Works without `updates.auto-update` and with `updates.check = false`. `/hybrid update download` only downloads it for the next start or restart; `/hybrid update cancel` stops the countdown like `/hybrid restart cancel`. Also from the console. |
| `/hybrid backup [<name>]` | level 4 | Makes a backup at once while the server keeps running (the server saves, a background thread writes the backup, then uploads it to `backup.remote` if set) and tells the sender when it is written; `/hybrid backup now [<name>]` does the same. A name (1 to 48 letters, digits, `-` and `_`) goes into the backup's file name (`<level>-<date>_<time>-<name>.manifest`, or `.zip` with `backup.format = "zip"`); named backups are never deleted by `backup.keep`. `/hybrid backup status` shows the running backup, the last one with its file and duration, when the next automatic one (`backup.interval`) is due, the format, the remote with its last upload and a scheduled restore; `/hybrid backup list [<page>]` lists the backups in `backup.directory` with size (of the world; the hover shows what each added) and age, in pages of ten, named ones marked with their name (a click copies a backup's path, **Restore** suggests the restore). `/hybrid backup restore <backup>` (`latest`, a time stamp or a name, tab-completed) shows the folders a restore replaces with a **Confirm** button (`/hybrid backup restore <backup> confirm`): the restore is applied at the next start, never into the running world, after the worlds are kept as the backup `before-restore`; `/hybrid backup restore cancel` drops it. `/hybrid backup export <backup>` writes an incremental backup as one zip archive into `backup.directory/exports/`. `/hybrid backup save` shows whether autosave is on and when the next round starts, and per world the changed chunks, a running save round and the bytes waiting for the disk (saving itself stays `/save-all`). See [Worlds](worlds.md#backups). |
| `/hybrid schedule [list [<page>]]` | level 4 | The scheduled tasks of `[schedule]` with their next runs; `/hybrid schedule add <name> restart\|backup <when>`, `add <name> announce\|command "<when>" <text>`, `remove`, `run`, `skip`, `pause` and `resume <task>` change them (written into `hybrid.toml`, comments stay). Each action has its own node (`hybrid.command.schedule.add`, `.remove`, `.run`, `.skip`, `.pause`). See [Scheduled tasks](schedule.md). |
| `/hybrid pregen start [<world>] [center <x> <z>\|spawn] [radius <radius> [blocks\|chunks]] [shape square\|circle]` | level 4 | Pregenerates the chunks of a square (default) or circle around the center: the sender's position in that world, `spawn` (the world spawn; other dimensions than the overworld: 0 0) or the column given; without one the console takes the spawn. The radius is in blocks (default 1000) or, with `chunks`, in chunks. `/hybrid pregen start [<world>] worldborder` covers the world border. The world defaults to the sender's. `start` only shows the area, the number of chunks and an estimate of the disk space they take; `/hybrid pregen confirm` (or the `[Start]` button) within 60 seconds starts it. Chunks are generated, lit and saved in a spiral from the center by the normal chunk pipeline (on large areas, once a ring of the spiral takes longer than chunks stay loaded, region by region of 32 × 32 chunks around it), then unloaded again, so memory stays flat; finished chunks are skipped without loading them, half-finished ones are finished. It runs at full speed while the server has room and admits no new chunks while the ticks are slow (more than 80 % of their time), so players do not lag; `pregen.max-chunks-in-flight` bounds the chunks in progress at once (`auto`: 16 per CPU core). One pregeneration per world; it survives restarts (`hybrid-pregen.json`) and goes on where it stopped. |
| `/hybrid pregen [status]` | level 4 | The running pregenerations: done and total chunks, chunks per second, time left and the disk space used so far, with buttons to pause, continue and cancel. Progress also goes to the log and to the player who started it every 30 seconds. `/hybrid pregen pause [<world>]`, `continue [<world>]` (also `resume`) and `cancel [<world>]` act on one world, or every world without one. |
| `/hybrid tunnel [status]` | level 4 | Play with friends without port forwarding ([tunnel](tunnel.md)): whether the tunnel to the relay is on, the address friends join (a click copies it), the relay, and why it waits or was refused. `/hybrid tunnel on` and `off` turn it on and off (`tunnel.enabled`, kept across restarts); with `online-mode=false` in `server.properties`, `on` refuses with a warning (anyone on the internet could join under any name, also as an operator, and the connections are not encrypted) until `/hybrid tunnel on confirm`, `/hybrid tunnel name <name>` asks the relay for an own name (`tunnel.name`), `/hybrid tunnel name` alone goes back to the name the relay gave. Also from the console. |
| `/hybrid multiversion blocks [<version> [<page>]]` | level 4 | The stand-in blocks clients of older versions see ([`multiversion-blocks.toml`](configuration.md#stand-in-blocks-for-older-clients)). Without a version: the file's entries in effect, each with the versions whose clients see it. With a version (a release name like `1.21.4`): every block that version lacks and the block its clients see instead, in pages of ten, the file's choices marked. Also from the console. |
| `/hybrid dump` | level 4 | Writes `dumps/dump-<date>.zip` for bug reports: version, system, tick times, worlds, plugins, threads, `hybrid.toml` and `server.properties` with every password, secret, token and key replaced by `<redacted>`, and the end of `logs/latest.log` with IP addresses masked. Nothing is uploaded; check the file before sharing it. |

Secrets (`proxy.velocity-secret`, `proxy.bungeeguard-tokens` and other keys marked secret) are
shown as `<redacted>` in every answer, also in the console, and only the console can change
them (not players and not RCON).

## Vanilla commands and worlds

When each world has its own game rules, weather, time and difficulty (automatic with Java plugins,
see [`worlds.separate-values`](worlds.md#game-rules-weather-time-and-difficulty)), `/gamerule`,
`/weather`, `/time`, `/difficulty` and `/setworldspawn` change the world they run in. In the console
that is the main world only. To reach another world, put `execute in` before the command:

```
execute in minecraft:the_nether run gamerule keep_inventory true
```

## Commands of first-party plugins

The plugins that ship next to the server (not part of it) bring their own commands:

| Command | Default | What |
|---|---|---|
| `/voice [status]` | level 3 | The [voice chat plugin](voice.md): whether the voice chat runs and on which UDP port (or why not), the traffic, and every player with the Simple Voice Chat mod: connected, voice off, or not connected, and its group. Also from the console. |
| `/trim start [<world>] [inhabited <seconds>]` | level 4 | The [trim plugin](worlds.md#trimming-barely-visited-chunks) (`hybrid-trim`). Looks at the chunks of a world (default: the sender's) in the background and shows which barely visited chunks a trim would remove: chunks players spent at most `max-inhabited-seconds` near (or the seconds given) that hold nothing of players and are not near their places or the spawn. It shows their number and area, the disk space freed, how many chunks stay and why, and the regions with the most chunks to remove (a click teleports there). Nothing is changed; `/trim confirm [<world>]` (or the `[Trim]` button) within 30 minutes starts the trim. |
| `/trim [status]` | level 4 | The running scans, trims and undos with their progress (regions, chunks removed, disk space freed) and buttons to pause, continue and cancel, plans waiting for `confirm`, and the newest trims of the undo store with an `[Undo]` button. Progress also goes to the log and to the player who started a trim every 30 seconds. `/trim pause [<world>]`, `continue [<world>]` (also `resume`) and `cancel [<world>]` act on one world, or every world without one; a cancelled trim stops after the region in progress. A trim runs in the background region by region, waits while ticks get slow, has the server write every chunk into the undo store before it removes it, and goes on after a restart. The first trim of a world waits for a named backup `pre-trim` when backups are set up. |
| `/trim undo [<world>]` | level 4 | Puts back the chunks of the newest trim of the world that was not undone, where no chunk was generated meanwhile; loaded chunks and chunks with players near stay as they are. |
| `/trim purge [<world>]` | level 4 | Deletes the undo store of the world's trims (every world without one); they cannot be undone afterwards. Trims older than `keep-days` are deleted on their own. |

## Blocking commands

`commands.blocked` in `hybrid.toml` lists commands nobody may run: not players, operators,
command blocks, functions or the console. They are left out of the command tree players get,
so they are not suggested either, and a player who types one gets Vanilla's "Unknown or
incomplete command". An entry is a command (its namespaced name is blocked too) or a command
with subcommands; an entry for `hybrid` also covers `/soul`:

```toml
[commands]
# No stopping from the game or the console, no pre-generation.
blocked = ["stop", "save-off", "save-on", "hybrid pregen"]
```

or as a variable: `HYBRID_COMMANDS__BLOCKED='["stop", "hybrid pregen"]'`. The list is read
at the start. Only the source `admin` of the [control socket](control-socket.md) runs blocked
commands.

## Finding lag

`/hybrid lag [<seconds>]` finds what slows the server down, like a profiler plugin but built
in. While no measurement runs it costs nothing: the ticks only check a flag. During a
measurement every world times, on its own tick thread, each ticked entity, block entity,
scheduled block and fluid tick, block event and random tick, and the plugin host times each
plugin's calls.
When the time is up (or after `/hybrid lag stop`) the sender gets the top three of each
ranking:

- **Chunks**: the time of the entities and blocks in each chunk. Hover shows what the time is
  made of (for example `hopper (block entity)`, `zombie`, `observer (block tick)`), a click
  teleports there.
- **Entity types**: the time of each entity type in all worlds; hover shows the chunks where it
  is spent.
- **Blocks and redstone**: block entities (hoppers, furnaces, spawners), scheduled block ticks
  (repeaters, comparators, observers, command blocks), fluid ticks, block events (pistons,
  note blocks) and random ticks (crops, grass, lava, snow and ice); redstone dust updates count
  for the block that caused them. Hover shows the chunks.
- **Worlds**: each world's tick time, with its busiest tick phases on hover.
- **Plugins**: each plugin's own time in calls from the server (event handlers, scheduled
  tasks, commands) on every thread; the time of a plugin called from another plugin counts for
  the called one. The Open Bukkit Layer counts as one plugin with the plugins it hosts.

Each line shows the milliseconds per tick and the share of the server's tick time. Worlds tick
in parallel, so the shares of several worlds can add up to more than 100%. Every ranking stays
available in pages (`/hybrid lag chunks 2`) until the next measurement. One measurement runs
at a time, a lag measurement or a `/hybrid profile`. The console gets the same report as
plain text.

## How the commands look

Every Hybrid command (the server's `/hybrid` and the proxy's commands) answers in one
style, built from the shared helpers in `hybrid_protocol::text::style`:

- **Header**: `--- Title ---`, the dashes dark grey, the title gold; lists in pages show
  `--- Title (1/3) ---` and end with `« Page 1/3 »`, whose arrows open the page before and after.
- **Help entries**: `/command <argument> - description`: the command aqua (a click fills it into
  the chat), arguments grey, the dash dark grey, the description white. Values of an argument,
  the full usage and the permission are on hover.
- **Fields**: `Label: value`, the label grey, values white, names (players, worlds, plugins,
  files, keys) yellow. List entries start with ` • `.
- **Outcomes**: success green, errors red, warnings gold; ratings such as TPS, tick times and
  ping green, yellow or red.
- **Actions**: `[Action]` buttons in green; a button that changes something fills the command in,
  one that only shows something runs it.
- **Width**: a line fits the default chat width (about 53 characters); details go into hover
  texts, long lists into pages. Numbers have thousands separators (`1,234`), sizes binary units
  (`64.0 MiB`), durations `1h 2m 3s`.
- **Console**: the same texts; the console shows the colours or plain text (`HYBRID_COLOR`).
- **Texts**: English, translatable (`hybrid.command.*`). Vanilla's commands keep Vanilla's
  texts, and Paper's `/tps`, `/mspt`, `/plugins` and `/version` keep Paper's.

With `plugins.development`, the console also has `hybrid plugin reload <id>` (a new build of a
native plugin).
