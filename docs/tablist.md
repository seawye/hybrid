# Tab-list numbers

The plugin `hybrid-tablist` shows live server numbers in the footer of every player's tab
list (the player list shown while the Tab key is held):

> RAM 812 / 1536 MiB · CPU 0.4 / 1.5 cores

It is a native Hybrid plugin, not part of the server: a server without it shows no footer and
spends nothing on it. It updates the footer on a timer (every 10 seconds by default) and sends
the latest numbers to every player who joins; between updates it does nothing, there is no work
per tick.

## Install it

1. Download `hybrid-<version>-mc<minecraft>-tablist.soul` from the
   [plugin release](https://github.com/seawye/hybrid-tablist/releases) matching your server's
   version (through Beta.34, use the [server release](https://github.com/seawye/hybrid/releases)).
   Put the package for all supported systems into the server's `plugins/`
   folder. Plugins need `plugins.enabled` (on by default); on Linux the server starts
   `hybrid-gnu` for them, which the release archive holds.
2. Restart the server. The first numbers appear 5 seconds after the start, then every
   `interval` seconds.

Run `cargo build --locked --release` in the [plugin repository](https://github.com/seawye/hybrid-tablist), then put
`plugin.toml` and the library (`libhybrid_tablist.so`,
`hybrid_tablist.dll` or `libhybrid_tablist.dylib`) into `plugins/hybrid-tablist/` of the
server folder.

## What it shows

- **RAM**: on Linux in a control group of its own (a systemd service, a Docker container with
  its own cgroup), the group's memory in use without its inactive file cache (what the kernel
  would reclaim first), against the lowest memory limit of the group and its parents
  (`memory.max`); otherwise the resident memory of the server process, without a limit.
- **CPU**: the cores used on average since the last update, against the lowest CPU quota of the
  control group and its parents (`cpu.max`), else the machine's cores. The first update after
  the start measures the 5 seconds since the start.
- **MSPT** (off by default): the average milliseconds per tick over the last 100 ticks.

RAM and CPU are read on Linux only. On other systems, or with both turned off, the footer shows
the tick time instead, so it is never empty.

## Settings

In `plugins/hybrid-tablist/config.toml`, written with every key and its explanation on the
first start. All of them take effect after a restart.

| Key | Default | What |
|---|---|---|
| `interval` | `10` | Seconds between updates (5 to 3600). |
| `ram` | `true` | Show the memory. |
| `cpu` | `true` | Show the CPU. |
| `mspt` | `false` | Show the average tick time. |
| `header` | empty | A header above the list, with markup (`<gold>`, `<bold>`, ...); empty = none. |

## Session recordings and replays

The plugin only reads the server and sends the tab-list header and footer, which only the
client shows. Session recordings keep only what players send, so the footer is not in them, and
none of the plugin's calls counts as a plugin intervention: a server that records its sessions
for replays (`debug.session-recording`) can run it.
