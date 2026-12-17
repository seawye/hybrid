# Proxy

`hybrid-proxy` is a Velocity-compatible proxy in front of Hybrid and Paper servers. Its
settings live in `proxy.toml`, which the proxy writes with comments for every key on its first
start. This page describes the settings that need more than a comment.

## Servers

Each backend is a name and an address:

```toml
[servers]
lobby = "127.0.0.1:25565"
```

A server may also be a table, which is needed for the settings below:

```toml
[servers.survival]
address = "127.0.0.1:25566"
```

## Starting servers on demand

The proxy can start a server only when a player joins it or switches to it, and stop it again
when it has been empty for a while. This saves the memory and CPU of servers nobody plays on.
Hybrid starts in well under a second with an existing world, so players barely notice;
Paper and other servers work the same way and just take longer to start.

It is off unless a server has an `on-demand` table. Servers without one are not affected at all.

```toml
[servers.survival]
address = "127.0.0.1:25566"

[servers.survival.on-demand]
# How the server is started (exactly one of command, docker or http, see below).
start = { command = "./hybrid", dir = "/srv/survival", output = "/srv/survival/console.log" }
# How it is stopped. Without stop, the proxy starts the server but never stops it.
stop = { input = "stop" }
# Seconds without players before the server is stopped (0 = never). Default 300 with stop.
stop-after-idle = 300
# Seconds the server has to answer after its start (1-600). Default 60.
start-timeout = 60
# Seconds the server has to stop answering after its stop (1-600). Default 60.
stop-timeout = 60
# Chat line for players who switch to the server while it starts; {server} is its name and
# & colour codes work. Empty = no message. Default "&7Starting {server}, please wait...".
starting-message = "&7Starting {server}, please wait..."
# Server list text while the server is stopped, if it is the first server of the player's try
# order or forced host. Empty = the proxy's motd. Default empty.
offline-motd = "&7Sleeping - join to wake it up"
```

What happens:

- **Join or switch to a stopped server.** The proxy pings the server first; one that already
  runs (started by hand, or before a proxy restart) is simply used. Otherwise the proxy runs
  `start` and pings the server until it answers, then connects the player as usual. A player
  who joins waits on the joining screen (the proxy keeps the connection alive); a player who
  switches with `/server` keeps playing on the old server and sees `starting-message`.
- **Several players at once.** All of them wait for the same start; the server is started once.
- **Timeout or failed start.** If the server does not answer within `start-timeout`, or the
  start command fails, the player goes to the next server of the try order like after any
  failed connection, or is disconnected with the reason when there is none. A process the
  start command launched that still runs is ended (and killed after `stop-timeout`), so a late
  server never holds a port that goes to another server. After a failed start the next one waits
  5 seconds, doubled after every further failure up to 5 minutes; joins meanwhile get the reason.
- **Server list.** A stopped server is never started (nor asked) for the server list: the proxy
  answers itself, with `offline-motd` as text if it is set.
- **Idle stop.** Once nobody has been on the server for `stop-after-idle` seconds, the proxy runs
  `stop` and waits until the server no longer answers. If it still answers after
  `stop-timeout`, it is taken as running again. A player who joins while it stops waits for the
  stop to finish, then the server is started again.
- **Server gone.** If the process a `command` start launched ends, or the server cannot be
  reached any more, the next join starts it again.

### Start and stop methods

`start` and `stop` each take exactly one of these:

| Method | Example | What it does |
|---|---|---|
| `command` | `{ command = "./start.sh", dir = "/srv/survival", output = "console.log" }` | Runs the command through the shell (`sh -c`, on Windows `cmd /C`) in `dir` (default: the proxy's folder). It may be the server itself, which then runs as a child of the proxy, or a script that launches it (`systemctl start ...`) and returns. The command's output is appended to `output`, or discarded without it. The variable `HYBRID_PROXY_SERVER` holds the server's name, so one script can serve several servers. A start command that ends with an error before the server answers fails the start. |
| `input` | `{ input = "stop" }` | Stop only, with a `command` start: writes the line to the console (standard input) of the process the start launched. `stop` works for Hybrid, Paper and Vanilla. |
| `docker` | `{ docker = "survival", socket = "/var/run/docker.sock" }` | Starts or stops the container with this name or id through the Docker Engine API on its Unix socket (default `/var/run/docker.sock`). The proxy needs access to the socket. Docker gives a container 60 s to stop before it kills it. |
| `http` | `{ http = "https://panel.example.com/api/client/servers/1a2b3c4d/power", method = "POST", body = "{\"signal\":\"start\"}", token-env = "PANEL_TOKEN" }` | Sends a request (`method` GET, POST or PUT, default POST) with the optional JSON `body`. With `token-env`, the token in that environment variable is sent as `Authorization: Bearer <token>`; the token itself never goes into `proxy.toml`. Any 2xx answer is success. |

The `http` example matches the power API of Pterodactyl-style hosting panels: use the same URL
with `body = "{\"signal\":\"stop\"}"` as `stop`.

Backends started on demand still need the forwarding secret like every other backend. The
settings apply on `proxy reload`; a server that is starting or stopping finishes that first.

## Personal worlds

With `[worlds]`, every player can have a world of their own: a separate server that the proxy
creates from a template folder the first time the player types `/world`, starts on demand when
somebody joins it and stops again when it has been empty for a while. Owners invite friends;
nobody else can join a world. Players arrive on the lobby (the try order) and go to their world
with `/world`. As a world is a whole server, it has its own Nether and End, and the server's
rules apply unchanged. A world that is not running costs nothing but disk space.

It is off by default; nothing of it runs and `/world` and `/lobby` are passed on to the backend
then.

```toml
[worlds]
enabled = true
# Folder with one folder per world (named after the owner's UUID), relative to the proxy folder.
# The list of worlds and invites is kept in worlds.json there. Default "worlds".
folder = "worlds"
# Folder copied into a new world's folder: server configuration, eula.txt, icon. Symbolic links
# are copied as links, so a large shared folder (Hybrid's data cache) is linked, not copied.
# Empty = new worlds start in an empty folder. Default empty.
template = "world-template"
# Host the world servers listen on and the ports they get while they run. A world takes a free
# port when it starts and gives it back after it stopped. Defaults "127.0.0.1", "26000-26099".
host = "127.0.0.1"
ports = "26000-26099"
# Worlds running at once (also bounded by the number of ports). A player whose world cannot
# start because all of them are taken is asked to try again later. Default 10.
max-running = 10
# Worlds in total; /world refuses to create more. Default 1000.
max-worlds = 1000
# Worlds nobody joined for this many days are deleted with their folder (0 = never). Default 0.
delete-after-days = 0
# Friends an owner may invite. Default 20.
max-invites = 20
# Worlds a player may create and delete within an hour, both counted together; re-creating a
# world after /world delete counts as a creation. From the third change within the hour the
# player is told how many are left, and when none are, for how many minutes they have to wait.
# The changes are kept in worlds.json, so a restart or proxy upgrade does not reset them.
# 0 = no limit. Default 10.
max-changes-per-hour = 10
# Server /lobby sends players to. Empty = the first server of try. Default empty.
lobby = ""
# Chat lines (& colour codes) shown each time a player arrives on the lobby. Empty = none.
lobby-message = "&eWelcome! Type &a/world&e to play in a world of your own."

# How a world is started and stopped, as for servers on demand (see above). start must be a
# command; it runs in the world's folder, and output is relative to it.
[worlds.on-demand]
start = { command = "HYBRID_SERVER_IP=$HYBRID_WORLD_HOST HYBRID_SERVER_PORT=$HYBRID_WORLD_PORT HYBRID_DIFFICULTY=${HYBRID_WORLD_DIFFICULTY:-normal} exec /opt/hybrid/hybrid", output = "console.log" }
stop = { input = "stop" }
stop-after-idle = 300
start-timeout = 120
starting-message = "&7Starting {server}, please wait..."
```

The start command gets these environment variables besides `HYBRID_PROXY_SERVER`:

| Variable | Value |
|---|---|
| `HYBRID_WORLD_ID` | The world's id (the owner's UUID without dashes), also its folder name |
| `HYBRID_WORLD_OWNER`, `HYBRID_WORLD_OWNER_UUID` | The owner's name and UUID |
| `HYBRID_WORLD_HOST`, `HYBRID_WORLD_PORT` | Where the server must listen |
| `HYBRID_WORLD_DIFFICULTY` | The difficulty the owner chose with `/world difficulty`; unset if they did not |

Hybrid reads `HYBRID_<KEY>` variables as overrides of `server.properties`, so the example
start command above passes the port, address and difficulty straight to it. Other servers need
a small script that writes them into their configuration. Like every backend, the template's
server must accept the proxy's forwarding secret; it should listen only on `host`, so players
reach worlds only through the proxy. With `stop = { input = "stop" }`, the worlds are children
of the proxy: when the proxy shuts down it stops them first and waits for them to save.

Commands (permissions `world` and `lobby`, everybody by default):

| Command | What it does |
|---|---|
| `/world` | Go to your own world; the first time, it is created |
| `/world invite <player>` | Allow a player to join your world; an online player gets a message with a join button |
| `/world uninvite <player>` | Take the invite back; a player on your world goes to the lobby |
| `/world join <player>` | Join the world of a player who invited you |
| `/world list` | Your world (running or sleeping, difficulty, invited players) and the worlds you may join |
| `/world difficulty <peaceful\|easy\|normal\|hard>` | Change your world's difficulty: at once if it runs (console command `difficulty`), and for every later start |
| `/world delete` | Delete your world for good, after a confirmation: a click on `[Confirm]` (`/world delete confirm`) within 30 seconds. Players on it go to the lobby, the world server is stopped, then its folder (Overworld, Nether and End) and its invites are removed. `[Cancel]` (`/world delete cancel`) keeps it |
| `/world follow <player>` | Admins only (see [Admins](#admins)): go to the player's server and watch as a spectator at their place |
| `/lobby` | Back to the lobby |

Worlds are not servers of `[servers]`: `/server`, `glist` and the BungeeCord channel do not list
or reach them. An invite belongs to the player's UUID: that of the online player, of a player
known by that name from earlier invites or worlds, or in offline mode the one the name stands
for. Only an invite for a name nobody has used here yet waits for the first player who joins with
it (the owner is told so); older invites by name are bound this way when the proxy starts.
Players on a world who are not (or no longer) invited are sent to the lobby within seconds. A new
world's folder is copied from the template when it first starts; a deleted world's folder is
removed only after its server process has ended. `proxy reload` applies changes of `[worlds]` except `enabled` and `folder`, which need a
restart or `proxy upgrade`.

### Portals that run proxy commands

A Hybrid backend can let its portals run a proxy command instead of taking players to the
Nether or the End, for example a lobby whose portal sends each player to their own world. In the
lobby's `hybrid.toml` (or `HYBRID_PORTALS__PROXY_COMMAND=world`):

```toml
[portals]
proxy-command = "world"
```

and in the proxy's `proxy.toml`, which commands backends may run for their players:

```toml
server-commands = ["world"]
```

Every nether portal, End portal and End gateway of that server then works like the player typing
`/world` (the nether portal after its usual delay), with the same messages and the world created
on first use. A player who stays in the portal or arrives standing in it is sent only after
leaving it once, like Vanilla's portal cooldown. The player's permission for the command still
applies; requests for commands not in `server-commands` are ignored. More portals are simply
more portal blocks in the map.

## Admins

`admins` names the proxy's admins (player names or UUIDs; names count only with
`online-mode = true`). It is empty by default, and then nothing of this applies.

```toml
admins = ["069a79f4-44e9-4726-a5be-fca90e38aaf5"]
```

An admin

- joins every personal world without an invite (`/world join <owner>`; the suggestions list
  every owner), and follows any player with `/world follow <player>`: the proxy takes the admin
  to the player's server (the lobby or a world, started if it sleeps) and puts them there as a
  spectator at the player's place;
- is an operator of the highest level on every Hybrid server behind the proxy while playing
  there, without an entry in that server's `ops.json` (the admin's game mode and commands
  work in other players' worlds too); it also passes the whitelist and the player limit.

Servers learn this at each login from a signed answer of the proxy (login plugin channel
`hybrid:proxy_player`, HMAC with the forwarding secret over a fresh nonce), so only the
proxy can make a player an admin there. Other backends (Paper) ignore it; an admin is not an
operator there.

## Upgrades without disconnects

The console command `proxy upgrade` (Unix) updates the proxy while players stay connected. Replace
the proxy's program file first (for example `mv -f hybrid-proxy.new hybrid-proxy`), then run
the command. The proxy starts the program file again and hands the new process:

- the listening socket, so no connection attempt is refused or lost;
- the console (standard input) and the console input of the servers it started on demand, so the
  new process stops them when they are idle; no server is restarted;
- a channel over which the old process reports its players.

The new process reads the configuration, starts like a normal start and takes over. The old process
then accepts nothing and drains: after `transfer-after` seconds it moves every player whose client
is 1.20.5 or newer to the new process with a transfer packet to the address the client used. The
player sees a short loading screen and is back on the same server (no lobby message, no login
throttle; `accepts-transfers` is not needed for this). Clients older than 1.20.5 (through
`older-versions`) cannot be transferred: they stay on the old process until they leave. While it
drains, the old process keeps the personal worlds unchanged (`/world` asks to reconnect) and stops no
server; once its last player left, it ends. If the new process does not start (for example a broken
configuration), the old one keeps serving and logs why.

```toml
[handover]
# Move players of 1.20.5 and newer with a transfer packet. false: they stay until they leave.
transfer = true
# Seconds after the new process took over before the first transfer (0-3600). Default 2.
transfer-after = 2
# Players moved per second (1-1000). Default 10.
transfers-per-second = 10
```

Bedrock players are disconnected by an upgrade (their UDP port cannot be shared) and can join again
at once; the query listener moves to the new process when the old one ends.

Under systemd, use `Type=notify` and `NotifyAccess=all`: the new process reports itself as the
service's main process, so systemd neither restarts nor stops the service when the old one ends.

```ini
[Service]
Type=notify
NotifyAccess=all
ExecStart=/opt/proxy/hybrid-proxy
```

`proxy reload` applies most settings without any of this (see the comments in `proxy.toml`);
`proxy upgrade` also applies those that need a restart (`bind`, `io-threads`, the connection
limits, `[query]`, `[bedrock]`).

## Docker

The image `seawye/hybrid-proxy` (linux/amd64, linux/arm64) holds only the static proxy
binary. It comes with every release, with the same tags as the server image
`seawye/hybrid` (`latest`, `beta`, `<version>-mc<minecraft>`, ...); use the same tag for
both. The proxy runs as user 10001 in `/data` (a volume), which holds `proxy.toml` (written with
defaults on the first start) and `forwarding.secret`, and listens on port 25577. The environment
variable `HYBRID_PROXY_SECRET` sets the forwarding secret instead of the file and
`HYBRID_LOG` the log level. Console commands go to standard input: `docker attach <container>`
with `stdin_open` and `tty` set (detach with Ctrl-P Ctrl-Q). With `[bedrock]` enabled, also
publish its UDP port.

A proxy in front of two Hybrid servers with Docker Compose: the servers are only reachable
from the proxy (no published ports), and proxy and servers share the forwarding secret, which the
servers take as `proxy.velocity-secret` (modern forwarding, the default
`player-info-forwarding`). Put a long random secret into `.env` next to `compose.yaml`, e.g.
`FORWARDING_SECRET=` followed by the output of `openssl rand -hex 24`.

```yaml
# compose.yaml
services:
  proxy:
    image: seawye/hybrid-proxy:latest
    ports:
      - "25565:25577"
    environment:
      HYBRID_PROXY_SECRET: ${FORWARDING_SECRET:?set it in .env}
    volumes:
      - proxy:/data
      - ./proxy.toml:/data/proxy.toml:ro
    stdin_open: true
    tty: true
    depends_on: [lobby, survival]
    restart: unless-stopped

  lobby:
    image: seawye/hybrid:latest
    environment:
      HYBRID_EULA: "true"
      HYBRID_PROXY__VELOCITY_SECRET: ${FORWARDING_SECRET}
      HYBRID_MOTD: Lobby
    volumes:
      - lobby:/data
    stdin_open: true
    tty: true
    stop_grace_period: 60s
    restart: unless-stopped

  survival:
    image: seawye/hybrid:latest
    environment:
      HYBRID_EULA: "true"
      HYBRID_PROXY__VELOCITY_SECRET: ${FORWARDING_SECRET}
    volumes:
      - survival:/data
    stdin_open: true
    tty: true
    stop_grace_period: 60s
    restart: unless-stopped

volumes:
  proxy:
  lobby:
  survival:
```

```toml
# proxy.toml: every key left out keeps its default.
bind = "0.0.0.0:25577"
try = ["lobby"]

[servers]
lobby = "lobby:25565"
survival = "survival:25565"
```

Players join on port 25565 of the host, land on the lobby and switch with `/server survival`.
The servers keep `online-mode = true`: with the secret set, it applies only to direct
connections, and the proxy checks the players' accounts. `docker compose up -d` starts all three;
`docker compose down` stops the proxy and saves the servers' worlds.

`proxy upgrade` does not work in a container: the container ends with the process it started, so
the new process would end with the old one. Update by pulling the new image and recreating the
container (`docker compose pull && docker compose up -d`); players reconnect.
