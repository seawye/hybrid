# Stolby

A Java plugin for a dedicated Hybrid + Open Bukkit Layer server. Use a fresh,
flat or void overworld and a maximum of 50 connections. This is a dedicated
minigame, so it resets player inventories, effects, health, game modes and
spawn. Do not install it in a survival world.

## Build and install

Run `powershell -ExecutionPolicy Bypass -File build.ps1` here with JDK 21+
and curl.exe. This downloads a SHA-256 pinned Spigot API for compilation,
runs geometry, elimination and persistence checks and builds
`build/Stolby.jar`. The API is not bundled. Copy the jar into `plugins/`.
Enable PvP and disable spawn protection and mob spawning. Start the server
and look for `Stolby lobby ready at 0 212 0`. The plugin builds its own map.

## Play

The void overworld hosts a cherry garden and four pavilions at (0, 212, 0).
The included quiet data pack filters Vanilla advancements, including toasts.
The plugin suppresses join, quit and death announcements in chat. A boss bar
shows waiting players, countdown, time to the next item and players alive.
With three players ready the 10 second countdown begins. A shortage cancels
the countdown. Each participant starts at Y 260 on one pillar, facing the
center. Pillar positions use equal angular intervals rounded to the block grid.
Remaining players receive loot every five seconds. Bows include four arrows.
Snowballs and eggs knock players back and take one heart by default. Placing TNT starts a three second fuse. A lethal hit, leaving the play area
or disconnecting eliminates a player. Late arrivals spectate until the next
round. A single survivor gets one win. No survivors or multiple survivors
at the time limit means a draw.

`/stolby` reports personal wins. `/stolby top` shows the ten highest scores.
Scores use UUIDs in `plugins/Stolby/wins.tsv`. Back this up with the world.

## Operator settings

Edit `plugins/Stolby/config.yml` after first start and restart the server.
All timers use seconds. Minimum players is 3–50. The item format is
`MATERIAL amount weight [POTION_TYPE]`. Higher weight means more likely.
Use standard weapons, food, potions and single non-falling construction
blocks. Avoid fluids, fire, spawn eggs, growth, teleportation items or
mechanisms that modify blocks beyond their placement position. Automatic
rollback tracks pillars and player placements, not arbitrary world edits.

The three arenas are centered at X = 256, 512 and 768, Z = 0. Each reserves
a 32-block radius along each axis, Y 242 through 278 inclusive.
After an interrupted match, the presence of `plugins/Stolby/active` triggers
a bounded sweep of this entire volume. Keep it empty between matches.

## Live checks

1. Join with two players, check the lobby and try to break a block.
2. Join with a third player and disconnect before the countdown completes.
   Rejoin, then verify three equal-height spawns and the first loot at 5 s.
3. Build a bridge, place TNT, leave the arena. Check spectator mode and a
   late join. Eliminate a second player and check the winner's score.
4. Confirm an empty arena and automatic restart. Restart the server and
   compare the ranking. Repeat with four and ten players.

## Windows distribution

Use a Windows x86_64 binary and THIRD-PARTY-LICENSES from the branch's
Hybrid Dist workflow and the matching archive from
[Hybrid Bukkit Layer v0.1.43](https://github.com/seawye/hybrid-bukkit-layer/releases/tag/v0.1.43).
The upstream 0.1.46 DLL lacks the Hybrid ABI. Keep the bundled version until
another Hybrid-compatible release has passed the smoke test.

From this directory in PowerShell, with JDK 25 on PATH and JAVA_HOME set, run

```powershell
./build.ps1
./install.ps1 -BinaryDir C:\hybrid-bin -Layer C:\downloads\openbukkit-0.1.43-x86_64-pc-windows-msvc.tar.gz -Destination C:\Games\Stolby
```

Read and accept the Minecraft EULA before running the server. Start.cmd
uses JAVA_HOME or the local JDK 25.0.5 installation. The first run needs
network access to populate caches. The preset is loopback only, offline,
50 slots. Never expose offline mode to untrusted clients. On a shared host
use authenticated access. Changing authentication changes player UUIDs.

The maps list rotates REEF, FORGE and AURORA with base radii 9, 11 and 13
blocks. Each map uses a different material palette. With more players the
radius grows to keep adjacent pillars separate. The scheduler checks bounds
every four ticks. Timers use 20 game ticks per second.

### Automated local match

With Python 3.11+, JAVA_HOME pointing to JDK 25 and a prepared server, run
`python test/smoke.py C:\Games\Stolby 4`. Use 3 to 50 clients. This copies
the runtime into a temporary sibling directory, starts a fresh loopback
world on a separate port, shortens the countdown and intermission, and
checks three rounds. It never connects to the production port. A short
parent path avoids the legacy Windows path limit.

### Practice

Start the local server first, then open Start-Bots.cmd to add two practice
targets on localhost. Stop-Bots.cmd disconnects them. They simulate gravity
and knockback on the pillar tops and do not aim or attack. They occupy
normal slots and can win rounds. Python 3.11+ is needed for practice only.
