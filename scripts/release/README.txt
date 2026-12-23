Hybrid @VERSION@ for Minecraft Java Edition @MC@
=====================================================

A Minecraft Java Edition server written in Rust that behaves like Vanilla in game.
This is a beta: back up your worlds and report problems at
https://github.com/seawye/hybrid/issues

Start
-----
Java is not needed. Put the program into its own folder and start it from there:

    @START@

The server keeps its files (configuration, worlds, cache) in the current folder;
`--dir <folder>` picks another one. `@START@ --help` lists all commands,
`@START@ --version` prints the version.

1. The first start creates eula.txt and asks whether you accept the Minecraft
   EULA (https://aka.ms/MinecraftEULA): type yes and press Enter, and it saves
   eula=true and starts. Without a console to answer in, it stops instead: set
   eula=true in eula.txt and start again (or set the environment variable
   HYBRID_EULA=true).
2. The first real start downloads Mojang's server jar (for the Vanilla data) into
   cache/, so it needs internet access once, and generates the spawn area.
3. When the log shows "Done", connect with Minecraft Java Edition @MC@ to
   localhost (port 25565). Change the port with server-port in server.properties.

Stop the server with the console command `stop` or Ctrl+C: both save the worlds.

32-bit x86 (i686) requires a Pentium 4 compatible CPU with SSE2. Use Linux with
32-bit glibc 2.28 or newer (including distributions that call the architecture
i386), or Windows 10 / Server 2016 or newer. An actual 80386 cannot run it.
Use the native program. The launcher jars and separate plugin downloads cover
64-bit platforms only.

Paper and Spigot plugins (64-bit only): put the plugin jars into plugins/ and start the server.
It installs what they need (the Open Bukkit Layer and, if missing, a Java runtime)
into plugins/openbukkit/ and says every step in the log. On Linux plugins run on
hybrid-gnu next to hybrid: the archive holds it, and the single program
downloads it from its release on the first start with plugins. Without internet
access, put hybrid-@VERSION@-mc@MC@-linux-<arch>-gnu from the release next to
the program as hybrid-gnu (chmod +x).

WebAssembly plugins (64-bit only): put the .wasm files into plugins/wasm/ and start the
server. It installs the WebAssembly plugin layer that runs them into plugins/wasm/ (the
plugins and your files there stay) and says every step in the log. On Linux they run on
hybrid-gnu too.

Settings: server.properties as in Vanilla, plus hybrid.toml. Every key can also
be set as an environment variable HYBRID_<KEY>, e.g. HYBRID_SERVER_PORT=25566.
The default profile is balanced (faster than Vanilla without changes players notice); set
profile = "vanilla" in hybrid.toml for the most exact Vanilla behaviour.

Windows:
A double click on hybrid.exe starts it in its own folder. Official Windows builds
are code-signed by Open Source Developer Hannes Thöne; check Properties > Digital
Signatures.

macOS:
The program is not signed. The first time, open it with a right click (Control-click)
on hybrid > Open, and confirm. Or allow it in Terminal once:
    xattr -d com.apple.quarantine hybrid
Then start it from Terminal in its folder as shown above.

Licensed under the Apache License 2.0 (LICENSE, NOTICE; `@START@ --license`
prints both). THIRD-PARTY-LICENSES lists the third-party software in the program
with its licences (`@START@ --license --third-party` prints it). What the server
downloads for Paper and Spigot plugins comes with its own licence files: the
Open Bukkit Layer (GNU GPL 3.0) in plugins/openbukkit/, the Java runtime (Eclipse Temurin,
GNU GPL 2.0 with the Classpath Exception) in its folder; for WebAssembly plugins, the
WebAssembly plugin layer (Apache 2.0) in plugins/wasm/. Not an official Minecraft
product; not approved by or associated with Mojang or Microsoft.
