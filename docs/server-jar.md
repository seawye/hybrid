# Hosts that only allow a jar

Many Minecraft hosts only let you pick or upload a server jar and start it with
`java -jar <file>.jar nogui`. For them every release also has server jars: upload one as the
server jar (rename it, for example to `server.jar`, if the panel asks for that name) and start
the server as usual.

| Jar | System | Size |
|---|---|---|
| `hybrid-<version>-mc<minecraft>-linux-x86_64.jar` | Linux x86-64 (most hosts) | about 26 MB |
| `hybrid-<version>-mc<minecraft>-linux-aarch64.jar` | Linux ARM64 | about 15 MB |
| `hybrid-<version>-mc<minecraft>-windows-x86_64.jar` | Windows | about 15 MB |
| `hybrid-<version>-mc<minecraft>-macos-aarch64.jar` | macOS (Apple silicon) | about 12 MB |
| `hybrid-<version>-mc<minecraft>-macos-x86_64.jar` | macOS (Intel) | about 14 MB |
| `hybrid-<version>-mc<minecraft>.jar` | every system above | about 83 MB |

Most hosts run Linux on x86-64. If you are not sure, take the jar for every system; a jar for
another system than the host's says which one to download instead.

A jar holds the Hybrid programs of its systems, packed with xz, and a small starter. On the
first start it unpacks the program for the machine it runs on into
`.hybrid/bin/<version>/` of the server folder (about two seconds), checks it against its
SHA-256 and starts it in
the server folder with the jar's arguments (`nogui` is left out: Hybrid has no window). Later
starts use the unpacked program; a jar of another release unpacks its own and removes the old
one. The console works as with the program itself. Started in a terminal or Windows console
window (not in a container or panel), the server takes over that console: the first start asks
for the [Minecraft EULA](https://aka.ms/MinecraftEULA) (type `yes`), commands get the line editor
with history and Tab completion, colours show, Ctrl-C or closing the window stops the server
cleanly, and on Windows a window opened just for the server stays open after a failed start until
Enter is pressed. In a panel, container or service the jar passes the console on line by line:
commands and the panel's `stop` reach the server, nothing ever waits for an answer (accept the
EULA in `eula.txt` or with `HYBRID_EULA=true`), and stopping the Java process (SIGTERM,
Ctrl-C) stops the server cleanly, saving the worlds. The Java process ends with the server's exit
code.

Things to know:

- **Memory:** the server is a native program next to the Java process, not inside it. Java only
  needs a few dozen MiB (about 80 MiB once, while the first start of a release unpacks the
  program; with less the jar says so), so `-Xmx`/`-Xms` settings of the panel do not limit the
  server. Hybrid
  sizes itself from the container's limits (CPU quota, memory limit) as without the jar.
- **Any Java works** for the start (Java 8 or newer). Paper and Spigot plugins run on the Bukkit
  layer inside the server, which needs a newer Java: when the Java that starts the jar is new
  enough, the layer uses it and nothing is downloaded (the console says so). Otherwise the server
  downloads a Java runtime into `plugins/openbukkit/runtime/` (`plugins.openbukkit.auto-setup`); on a
  host that blocks downloads, choose a newer Java in the panel instead. Which Java the layer
  needs comes with the layer release, see [plugins](plugins.md).
- **The host must allow running programs** in the server folder. If it does not (a folder
  mounted `noexec`), the jar says so and stops; Hybrid cannot run there.
- **Updates:** upload the jar of the new release (the same kind: for the same system or for
  every system). `updates.auto-update` also works under the jar
  (see [updating](updating.md)): it updates the unpacked program until the next jar of another
  release is started.
