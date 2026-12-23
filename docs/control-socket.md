# Control socket

A Unix socket for panels and automation (Pterodactyl-style panels, hosting agents, scripts):
commands with their feedback, the server's state, saves, backups, a world export, moving the
players to another server, and the console lines as they come. Set its path in
`hybrid.toml` (relative to the server folder):

```toml
[admin]
control-socket = "control.sock"
```

or `HYBRID_ADMIN__CONTROL_SOCKET=/run/hybrid/survival.sock`. The server creates the
socket (owner and group only, mode 0660; a stale socket file is replaced) and serves several
clients at once. Unix only.

Every line is one JSON object; a request's `id` comes back in its
answer. Answers have `"ok": true` or `"ok": false` with an `error`.

| Request | Answer |
|---|---|
| `{"op":"state"}` | `state` (`starting`, `awake`, `asleep`, `stopping`), `players`; awake also `max_players`, `version`, `mc_version`, and over the last 100 ticks `tps` (at most the tick rate), `mspt_ms` (mean milliseconds per tick) and `tick_p95_ms`, plus the loaded `chunks` and `entities` of all worlds |
| `{"op":"run","line":"gamerule keep_inventory true","source":"console"}` | `feedback`: the command's messages, one per entry. Runs like an RCON command at permission level 4; [blocked commands](commands.md#blocking-commands) are refused (`"error":"blocked on this server ..."`) unless `source` is `admin`, which runs at the level above. `admin` is only accepted from a client running as root or as the server's own user (checked with the socket's peer credentials); others get an error. The line has no slash; control characters are removed, at most 1000 characters. With `"colors":true` the feedback keeps its colours as `§` codes (`§a`, `§x§r§r§g§g§b§b`) |
| `{"op":"suggest","line":"gamerule ke","source":"console"}` | Tab completion like the server console's: `suggestions` (texts, at most `commands.max-suggestions`) and `start`, the character offset in `line` where the range they replace begins (`{"start":9,"suggestions":["keep_inventory"]}`). Spaces at the end count (`"gamerule "` lists the rules). The same command tree and providers as for players, at permission level 4: [blocked commands](commands.md#blocking-commands) are never suggested unless `source` is `admin`. Never waits for a start or wakes a sleeping server: then the list is empty |
| `{"op":"query","what":"ops"}` | `data`: `ops` `[{"name","level"}]`, `whitelist` `{"enabled","names"}`, `bans` (names), `difficulty` (`"normal"`), `gamerules` (`{"keep_inventory":false,...}`), both of the main world |
| `{"op":"save"}` | once everything is saved and written |
| `{"op":"backup","name":"last-sleep"}` | `path`: the backup once written (with `backup.format = "zip"`: `backups/<level-name>-<time>-<name>.zip`, entries `world/...`). The name is optional (letters, digits, `-`, `_`); named backups are not rotated |
| `{"op":"export","path":"/abs/world.zip"}` | `path`: the whole world (`world/level.dat`, `world/region/`, `world/DIM-1/`, `world/playerdata/`, ...) as one zip archive, after a save, while players stay online. With `storage.world-format = "anvil"` it is a world Vanilla opens as it is |
| `{"op":"move_out"}` | `transferred`: every player was sent to the address they joined with (Vanilla's transfer; a proxy or router there takes them to where the server runs next), then the server stops |
| `{"op":"stop"}` | the server stops like `/stop` |
| `{"op":"log_tail","lines":500}` | `lines`: the last console lines (at most 1000) |

Events go to every client without being asked for:

```json
{"event":"log","line":"[10:21:07] [Server thread/INFO]: Alex joined the game"}
{"event":"players","count":3}
{"event":"sleep"}
{"event":"wake"}
{"event":"stopping"}
```

Requests that need the server wait while it starts. When the server falls asleep
(`performance.sleep`), the clients get `sleep` and are disconnected; the sleeping process
keeps the socket and answers `state` (`asleep`), `stop`, `move_out` (a stop) and `log_tail`
(from `logs/latest.log`) itself. Any other request wakes the server, which then answers it on
the same connection and sends it `wake`.

`log` lines are plain text. A line with colours (the server's coloured messages, plugin
output with ANSI colours) has them in `colored` as well, as `§` codes:

```json
{"event":"log","line":"[10:21:09] [Server thread/INFO]: Saved the game","colored":"[10:21:09] [Server thread/INFO]: §aSaved the game"}
```

With `log-ips=false` in `server.properties` every IP address in
them (and in the console and `logs/latest.log`) is replaced by `<ip hidden>`.

With `debug.session-recording`, a finished session folder gets an empty file `complete` (after
its snapshot is converted and its last checkpoint written): upload or move only folders with
it.
