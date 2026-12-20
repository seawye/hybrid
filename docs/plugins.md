# Plugin development

Hybrid plugins are native shared libraries. They talk to the server only through the plugin
C ABI of [`hybrid-abi`](../crates/hybrid-abi): interfaces of plain C functions and
records, each with its own version, so a plugin depends neither on the server's compiler nor on
its dependencies. The Rust SDK [`hybrid-plugin`](../crates/hybrid-plugin) is a safe API
over it; any language that can export a C function can use the ABI directly through the C header
[`hybrid.h`](../crates/hybrid-abi/include/hybrid.h).

WebAssembly (WASM) plugins use the same plugin API: the optional
[WASM plugin layer](https://github.com/seawye/hybrid-wasm) is a native plugin that runs
plugins built as WebAssembly components in Rust, C, Go, C# or Java, each in its own sandbox with
memory and time limits, with dangerous permissions only when the operator grants them. Its
repository has the SDKs, the examples and the guide for operators and authors.

Paper and Spigot plugins run too: see [Paper and Spigot plugins](#paper-and-spigot-plugins).

| Guide | Contents |
|---|---|
| [Concepts](plugins-concepts.md) | Owners and contexts, handles and keys, lifecycle, threading, errors. |
| [Events](plugins-events.md) | Subscribing, priorities, cancelling and changing events, plugin events. |
| [Commands and permissions](plugins-commands.md) | Command trees, arguments, suggestions, permission nodes. |
| [Items and inventories](plugins-items.md) | Item stacks, components, persistent data, inventories and menus. |
| [Worlds, blocks and entities](plugins-worlds.md) | Blocks, boxes of blocks, chunks, entities, AI, extra worlds. |
| [Scheduler](plugins-scheduler.md) | Tasks on owners, periodic and background tasks. |
| [Packets](plugins-packets.md) | Packet listeners, sending packets, plugin channels, services off the tick (voice, web), transactions, anti-cheat checks. |
| [Providers and services](plugins-providers.md) | Chunk generators, populators, the permission provider, the standard contracts (placeholders, economy, groups, protection), services between plugins. |
| [C plugins](plugins-c.md) | Writing a plugin in C (or any language with a C interface). |
| [Coming from Paper](plugins-paper.md) | Paper's API and its counterparts here. |
| [Build a host](plugins-host.md) | Running Hybrid plugins (and the Open Bukkit Layer) on another server: the host crate and its snapshot, the contract, tiers, the events to fire first, a JVM in your process, the conformance kit. |

Examples, each about one topic, are in [`examples/`](../examples): `hello` (the smallest
plugin), `commands`, `protect`, `shop-menu`, `world-edit`, `npc`, `generator`, `packets`,
`anticheat`, `service` and `c-plugin`.

To share a plugin, see [Publishing your plugin](#publishing-your-plugin).

## A first plugin

`Cargo.toml`:

```toml
[package]
name = "my-plugin"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
# The SDK of the server version you build for (a release tag, or a path to a checkout).
hybrid-plugin = { git = "https://github.com/seawye/hybrid", tag = "v0.1.0-beta.35+mc26.4.1" }
```

`src/lib.rs`:

```rust
use hybrid_plugin::prelude::*;

struct Greeter;

impl Plugin for Greeter {
    fn load(load: &mut Load<Self>) -> Result<Self> {
        load.on::<event::PlayerJoin>().handle(|_, _ctx, e| {
            Player::new(e.player()).send(text!("<gold>Welcome, {}!", e.name()))
        })?;
        load.command(Command::literal("greet").executes(|_, _ctx, inv| {
            inv.reply(&Text::plain("Hello!"))?;
            Ok(1)
        }))?;
        Ok(Greeter)
    }
}

hybrid_plugin::export_plugin!(Greeter);
```

`plugin.toml`:

```toml
id = "greeter"          # [a-z0-9_-], 1 to 64 characters; also the data folder's name
name = "Greeter"
version = "0.1.0"
api = "1.0"             # plugin API version needed, major.minor
library = "my_plugin"   # base name: libmy_plugin.so, my_plugin.dll, libmy_plugin.dylib
```

Build with `cargo build --release` and put `plugin.toml` and the library into
`plugins/greeter/` of the server folder. The server loads every plugin in `plugins/` at
startup (`plugins.enabled`). The API reference is the crate documentation:
`cargo doc -p hybrid-plugin --open`.

## Packages and `plugin.toml`

A package is a folder or a zip file with the extension `.soul`, holding `plugin.toml` and the
library in `native/<target-triple>/` (one per platform, e.g.
`native/x86_64-unknown-linux-gnu/libmy_plugin.so`). A folder may also hold the library next to
`plugin.toml`, which suits development builds. Libraries for another platform are refused.

| Key | Required | Meaning |
|---|---|---|
| `id` | yes | Unique id; the plugin's data folder is `plugins/<id>/`. |
| `name`, `version` | yes | Display name and the plugin's own version. |
| `api` | yes | Plugin API version needed, `major.minor` (`1.0`). A plugin runs on servers with the same major version and at least that minor version. |
| `library` | yes | Base name of the library, without prefix and extension. |
| `depends` | no | Plugin ids that must be loaded first; missing ones stop this plugin. |
| `soft-depends` | no | Plugin ids loaded first when present. |
| `threading` | no | `serialized` (default): never called on two threads at once. `concurrent`: the plugin is thread-safe and is called from several owners at once ([Concepts](plugins-concepts.md#threading)). |
| `uses` | no | What the plugin uses (`files`, `network`, `admin`): shown to the admin, not enforced. |
| `provides` | no | Slots the plugin may fill, e.g. `chunk-generator`. |
| `sleep-safe` | no | `true`: the plugin keeps nothing running while nobody is online, so the server may sleep with it loaded (`performance.sleep`; the sleep stops it, the wake starts it again, its timers do not run meanwhile). Work in progress that a sleep would interrupt (a running job) holds the server awake with `hybrid_plugin::keep_awake(true)` until `keep_awake(false)` (`hybrid.lifecycle` 1.1). Default `false`: loaded, it keeps the server awake unless `performance.sleep.with-plugins` is set; plugins the Paper/Spigot layer hosts always do (their schedulers expect ticks). |
| `description`, `authors`, `website` | no | Shown by `/version <plugin>` (`authors` is a list of names). |

### Plugin data packs

A package with `pack.mcmeta` at its root is a data pack too: its `data/` folder (functions,
loot tables, recipes, advancements, structures, tags, ...) loads as the data pack
`plugin/<id>` while the plugin is loaded. Like a new pack of the world's `datapacks` folder it
is enabled at its first start and can be turned off with `/datapack disable "plugin/<id>"`;
`/datapack list` shows it. Removing the plugin removes the pack at the next start.

## Development and operation

- **Reload while developing:** with `plugins.development = true`, the console command
  `hybrid plugin reload <id>` loads a new build at runtime. The old build stays in memory;
  `Plugin::save_state` and `restore_state` move the state across. Not for production servers.
- **Crash safety:** a crash inside a plugin's code (a fatal signal or a watchdog kill) is
  logged with the plugin's name and written to `plugins/.crashed`. The server always starts
  again, and the plugin loads again with a warning. If the same build crashed the server at the
  last two runs in a row within ten minutes (a crash loop, for example under Docker or systemd),
  one start goes without it: it is shown red in `/plugins` ("crashed the server") and a warning
  says so. The start after that, or a changed library, loads it again; update or remove a plugin
  that keeps crashing. With `plugins.skip-crashed = true` a plugin is skipped after its first
  crash instead, until its library changes or `plugins/.crashed` is deleted (for plugins the
  server should rather run without than crash again).
- **Failed plugins:** a plugin that does not load (a load or enable error, a missing
  dependency, a library built for another plugin API or game version, a pin mismatch) is
  skipped, the server keeps running, and `/plugins` shows it red with the reason on hover.
- **Pinning:** `plugins.pins = "id=sha256,..."` refuses libraries with another hash.
- Plugins are trusted code with the server's rights; install only plugins you trust.

## Publishing your plugin

The plugin directory at [hybrid.local/plugins](https://hybrid.local/plugins) lists native and
WebAssembly (WASM) plugins for Hybrid. To get a plugin listed:

1. Put it in its own **public** GitHub repository (one plugin per repository).
2. Add the topic **`hybrid-plugin`** to the repository (the gear next to "About" on the
   repository page).
3. Give the repository a short description of what the plugin does. It is shown in the directory.

Nothing else is needed: there is no form and no account to create. The directory finds the
repository by its topic, a moderator reviews it and assigns a category, and it appears in the
directory. This takes up to 48 hours. If it is not listed after 48 hours, ask on
[Discord](https://discord.gg/yb9GuaCCjr).

- A repository is not found while it is private or lacks the topic.
- Moderators approve the listing, not the code: they do not review or test the plugin itself.
  Plugins available only as Paper or Spigot jars are not listed.
- Renaming the repository or changing its description sends the listing back to review until a
  moderator approves it again. Removing the topic, making the repository private or deleting it
  removes the listing.

## Paper and Spigot plugins

Bukkit, Spigot and Paper plugins (`plugins/*.jar` with a `plugin.yml` or `paper-plugin.yml`) run
on the [Open Bukkit Layer](https://github.com/seawye/hybrid-bukkit-layer): an ordinary
native plugin (`plugins/openbukkit/`) that hosts a Java virtual machine. Put the jars into
`plugins/` and start the server:

1. At startup the server finds the jars. If the layer is not installed it takes the layer
   release pinned for this Hybrid version (`crates/hybrid-plugin-bridge/openbukkit.txt`):
   `plugins/openbukkit-<version>-<target>.tar.gz` if it lies there, else a download from
   the layer's GitHub releases into `plugins/.cache/`. The archive must match the pinned
   SHA-256; it is unpacked into `plugins/openbukkit/` (the layer's `config.toml` and downloaded
   libraries stay). Layer releases are built for Linux (x86_64, aarch64), Windows (x86_64) and
   macOS (aarch64, x86_64).
2. If the layer would find no runtime of the Java release it needs or newer (`jvm.java-home` in
   `plugins/openbukkit/config.toml`, `plugins/openbukkit/runtime/`, `JAVA_HOME`, `java` on the `PATH`),
   Eclipse Temurin (JRE) of the newest Java release (Java 27; Java 26 on macOS x86_64, for which
   there is no newer build) for the machine is downloaded from Adoptium into
   `plugins/openbukkit/runtime/` (`.zip` on Windows, `.tar.gz` elsewhere), so plugins built for a
   newer Java than the layer's run. A runtime in `plugins/openbukkit/runtime/` that is older than
   that is replaced the same way at startup (unless `jvm.java-home` is set); a Java of your own
   (`JAVA_HOME`, `java` on the `PATH`, `jvm.java-home`) at least as new as the layer's Java
   release is used as it is. The layer names that release once, as `java` in its `plugin.toml`;
   the pin of the layer (`crates/hybrid-plugin-bridge/openbukkit.txt`, line `java`) carries it, and
   the server jar reads it from there too.
   The release and its SHA-256 per platform are pinned for this Hybrid version
   (`crates/hybrid-plugin-bridge/java-runtime.txt`, written by `scripts/java-runtime-pin.py`); an
   archive with another hash is not unpacked. The downloads run one after another and the unpacking beside them: the runtime
   unpacks while the layer downloads, and Minecraft's data downloads while the plugins load.
   The log shows each download's size and, for long ones, its progress every few seconds.
3. The layer loads with the other plugins and loads the jars.

An installed layer that is older than the release pinned for this Hybrid version is
replaced by that release at startup, the same way (archive checked by SHA-256; the Java runtime
in `plugins/openbukkit/runtime/`, the layer's `config.toml`, downloaded libraries and the plugins'
own data stay). The log says from which version to which. `plugins.openbukkit.auto-update = false`
keeps the installed layer as it is (a layer you built or chose yourself); a newer or
self-built version (not `<number>.<number>.<number>`) is never replaced.

`plugins.openbukkit.auto-setup = false` turns the downloads off (offline or air-gapped servers): the
log then names the archive with its SHA-256 and the folder for the runtime. Without Bukkit jars
none of this runs.

A single Bukkit jar in `plugins/` is enough to install and start the layer and with it a Java
virtual machine that runs the jar with the server's rights. To allow only known jars, list their
SHA-256 hashes in `plugins.openbukkit.pins` (`"WorldEdit.jar=<sha256>,<sha256>"`; the name is only a
label). The layer then starts only when every Bukkit jar in `plugins/` has a listed hash; the log
names each other jar with its hash. The check runs at startup.

The static Linux builds (release archives, the release's single Linux program, Docker image)
cannot load libraries. They start `hybrid-gnu`, the same commit linked against glibc 2.28, in
their place when `plugins/` holds packages or Bukkit jars (`plugins.runtime`: `auto`, `gnu` or
`static`). The archives and the image ship it next to `hybrid`. The single program
(`hybrid-<version>-mc<mc>-linux-<arch>`) downloads it on the first start with plugins: the file
`hybrid-<version>-mc<mc>-linux-<arch>-gnu` of exactly its own release, checked against the
release's `SHA256SUMS`, saved next to it as `hybrid-gnu`. Both must come from the same build
(checked with `hybrid version`); another build there is replaced the same way. If that is not
possible (no internet access, a build of your own), the server does not start and the error names
the file to download and where to put it; it never runs on without the plugins. Only
`plugins.runtime = "static"` starts without them.

### Voice chat plugins

Proximity voice chat plugins such as Simple Voice Chat and Plasmo Voice send the voice over UDP,
on their own port next to the game's TCP port. Players hear each other only when that UDP port is
reachable from their clients: open it in the firewall and, in Docker, publish it as UDP (for
example `-p 24454:24454/udp`).

- Simple Voice Chat: UDP port `24454` by default (`port` in
  `plugins/voicechat/voicechat-server.properties`). Hybrid's own native plugin for the same
  mod is the [voice chat plugin](voice.md); use one of them, not both.
- Plasmo Voice: by default the UDP port with the same number as the server's port.

### Reloading Paper and Spigot plugins

`/hybrid plugins reload` (console or operators of level 4) loads all Paper/Spigot plugins anew
while the server runs: players stay online, new and changed jars and their configs take
effect, and the old plugins' classes leave memory. `/hybrid plugins` lists the plugins with
their state; `enable`, `disable`, `reload` and `load` act on a single plugin. See
[Hybrid commands](commands.md).

### Packet-level plugins (ViaVersion, PacketEvents)

Plugins that hook into the server's network the Paper way, with a Netty handler on the server
channel (PacketEvents and plugins that shade it, ProtocolLib-style injectors) or with Paper's
`ChannelInitializeListener` (ViaVersion), run in the layer's NMS mode, which starts when a plugin
uses Netty or Minecraft's classes. While such a handler is registered, every new connection gets a
Netty channel with Minecraft's pipeline in the layer, and each packet passes the plugins' handlers
once, through the packet tap of the plugin ABI. Without such a plugin nothing is tapped.

The handlers see every packet in the server's own protocol version. Clients of older versions
that Hybrid translates itself (`multiversion.versions`, 1.20 and newer) reach them as clients of
the server's version, handshake included, so ViaVersion and its add-ons leave them to Hybrid.
ViaBackwards and ViaRewind load and run, but clients older than Hybrid's own range cannot join
through them yet: when a plugin changes the protocol version of a client's handshake, the server
keeps the client's real version and turns it away as usual.

## API versions

The plugin API is stable at major version 1. The ABI as a whole (`PluginInfo`, `HostRoot`) and
every interface (`hybrid.players`, `hybrid.entities`, ...) has its own `1.minor` version.
A minor version only appends: new functions at the end of a table, new fields at the end of a
record, new constants and event kinds. Nothing within 1.x is removed, reordered or changes its
meaning, so a plugin built against any 1.x keeps running on every later 1.x server. A plugin asks
for the minor version it was built against and is refused with a clear message by an older
server; a plugin built for another major version is refused at load. Every table and record starts with its size, so each
side reads only what the other knows. Minecraft updates do not change the API: new blocks, items
and entity types arrive as keys, new mechanics as new events and functions.
