<p align="center">
  <img src="docs/assets/logo.svg" width="112" alt="Hybrid logo">
</p>

<h1 align="center">Hybrid</h1>

<p align="center">
  <b>Vanilla Minecraft. Written in Rust.</b><br>
  A Minecraft: Java Edition server that aims to play exactly like Vanilla, while being fast and light on memory.
</p>

<p align="center">
  <a href="https://github.com/seawye/hybrid/actions/workflows/ci.yml?query=branch%3Adev"><img src="https://img.shields.io/github/actions/workflow/status/seawye/hybrid/ci.yml?branch=dev&label=CI&logo=github" alt="CI status on dev"></a>
  <a href="https://github.com/seawye/hybrid/releases"><img src="https://img.shields.io/github/v/release/seawye/hybrid?include_prereleases&sort=semver&label=release" alt="Latest release"></a>
  <a href="https://hub.docker.com/r/seawye/hybrid"><img src="https://img.shields.io/docker/v/seawye/hybrid/beta?label=docker&logo=docker&logoColor=white" alt="Docker image"></a>
  <img src="https://img.shields.io/badge/Minecraft-26.4.1-62b47a" alt="Minecraft 26.4.1">
  <a href="rust-toolchain.toml"><img src="https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2Fhthoene%2Fhybrid%2Fdev%2FCargo.toml&query=%24.workspace.package%5B%22rust-version%22%5D&label=rust&logo=rust&color=dea584" alt="Rust version"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/seawye/hybrid?color=blue" alt="License: Apache 2.0"></a>
  <a href="https://github.com/seawye/hybrid/stargazers"><img src="https://img.shields.io/github/stars/seawye/hybrid?style=flat&logo=github" alt="GitHub stars"></a>
</p>

<p align="center">
  <a href="https://hybrid.local"><img src="https://img.shields.io/badge/website-hybrid.local-e2ac3f" alt="Website"></a>
  <a href="https://docs.hybrid.local"><img src="https://img.shields.io/badge/docs-docs.hybrid.local-e2ac3f" alt="Documentation"></a>
  <a href="https://discord.hybrid.local"><img src="https://img.shields.io/badge/Discord-join-5865f2?logo=discord&logoColor=white" alt="Discord"></a>
</p>

<p align="center">
  <a href="#try-it">Try it</a> ·
  <a href="#features">Features</a> ·
  <a href="#how-light-is-it">Benchmarks</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="https://github.com/seawye/hybrid/releases">Downloads</a>
</p>

> **Beta.** Hybrid `0.1.0-beta.36` is a beta. Back up your worlds and report problems in the
> [issues](https://github.com/seawye/hybrid/issues) or on [Discord](https://discord.hybrid.local).

> **Built with AI.** Hybrid is developed with AI. How we use it and how we keep the quality up:
> [Transparency regarding the use of AI](https://docs.hybrid.local/use-of-ai).

## Why I'm building this

My goal with Hybrid has been, from the very beginning of development, to create a clean, high-performance, and customizable structure that can be easily expanded upon with AI models. I don’t want the project to end up as AI slop, which is why I place a great deal of importance on its architecture. I want to keep Hybrid up to date, fix bugs, and maintain a strong foundation. Major changes can be made easily in plugins or forks—the code is built for that.

— Hannes (Translated with DeepL)

## Try it

Join the public test server with Minecraft: Java Edition 26.4.1 (or any version from 1.20):

```
hybrid.local
```

The test server runs the newest development build, and its world is reset every Monday.

Or get your own free Hybrid test server at [megapanel.cloud](https://megapanel.cloud).

## Features

- **Plays like Vanilla.** Minecraft 26.4.1 with Vanilla world generation, mobs, redstone, commands and survival.
- **Every player joins.** Java clients from 1.20 to 26.4.1, and Bedrock players (built in).
- **Native and WebAssembly (WASM) plugins.** Native plugins in Rust or C load directly with a
  stable API; WASM plugins in Rust or C use the same API, each sandboxed, through the optional
  [WASM plugin layer](https://github.com/seawye/hybrid-wasm).
- **Paper and Spigot plugins (beta).** Put the jars into `plugins/`.
  The [Open Bukkit Layer](https://github.com/seawye/hybrid-bukkit-layer) can also be used by other
  servers.
- **Your worlds.** Vanilla, Paper and Spigot worlds open as they are.
- **Profiles.** `balanced` (default: faster than Vanilla without changes players notice) or
  `vanilla` for the most exact Vanilla behaviour.
- **Runs anywhere.** Windows, Linux, macOS, Docker and Pterodactyl. No Java needed.

**Building a plugin with an AI agent?** Start with
[Building plugins with an AI agent](docs/plugins-agents.md).

**Publish a plugin:** put your native or WASM plugin in a public GitHub repository with the topic
`hybrid-plugin` and a short description. Nothing else is needed: after review it appears on
[hybrid.local/plugins](https://hybrid.local/plugins) within 48 hours
([details](docs/plugins.md#publishing-your-plugin)).

## How light is it?

| | Hybrid | Paper 26.3 |
|---|---:|---:|
| RAM at idle | **47 MiB** | 1366 MiB |
| RAM with 100 players | **304 MiB** | 3003 MiB |
| Start (existing world) | **0.5 s** | 13.6 s |

All numbers, charts and how they were measured:
[hybrid.local/benchmarks](https://hybrid.local/benchmarks).

### Even on a Raspberry Pi Zero 2 W

[![Hybrid on a Raspberry Pi Zero 2 W](https://img.youtube.com/vi/9KON9IM9CcQ/maxresdefault.jpg)](https://youtu.be/9KON9IM9CcQ)

A test with Hybrid `0.1.0-beta.13` on a Raspberry Pi Zero 2 W (four 1 GHz cores, 512 MB RAM),
Raspberry Pi OS Lite 64-bit, a SanDisk Ultra microSD card and the built-in WiFi. Friends joined
from outside over the internet.

- Started in about **5 seconds** with a new world, limited to 3 of the 4 cores.
- About **155 MiB RAM** with one player.
- **8–11 ms per tick** while playing (50 ms is the limit for 20 ticks per second).

## Quick start

### Download

Get the program for your system from the
[releases](https://github.com/seawye/hybrid/releases), put it into its own folder and start it.
On Linux take the `.tar.xz` archive (`tar -xf <file>`): it also holds `hybrid-gnu`, which loads
the plugins. The single Linux program loads plugins only together with it; it downloads it from its
own release on the first start with plugins.
On the first start, accept the [Minecraft EULA](https://aka.ms/MinecraftEULA).

To test a development version, the [Hybrid Builder](https://github.com/seawye/hybrid-builder), a small window app,
builds any branch or commit together with the matching Open Bukkit Layer; download it for your
system from [hybrid.local/downloads](https://hybrid.local/downloads#builder). Ready-made
[dev builds](https://hybrid.local/dev-builds) appear twice a day (00:00 and 12:00 Berlin time);
they are unstable and only meant for testing.

### Linux and Raspberry Pi (64-bit, systemd), with autostart

```sh
curl -fsSL https://raw.githubusercontent.com/seawye/hybrid/main/scripts/install.sh | sudo sh
```

It installs the newest release into `/opt/hybrid` as a service; run it again to update. Read
[the script](scripts/install.sh) first if you like; `sh install.sh --help` lists its options.

### Docker

```sh
docker run -d -p 25565:25565 -v hybrid-data:/data -e HYBRID_EULA=true seawye/hybrid
```

### Hosts that only start a jar

Upload `hybrid-<version>-mc<minecraft>-<os>-<arch>.jar` for the host's system (or `hybrid-<version>-mc<minecraft>.jar` for every system) from the release as the server jar ([details](docs/server-jar.md)).

### Next steps

- [Documentation](https://docs.hybrid.local): installation, Pterodactyl, configuration and everything else
- [Configuration](docs/configuration.md) · [Commands](docs/commands.md) · [Worlds](docs/worlds.md) · [Updating](docs/updating.md)

## Contributing

The project owner ([@hthoene](https://github.com/hthoene)) decides what goes into Hybrid and
how it changes. Bug fixes are always welcome as pull requests. For features and other changes,
open an issue and agree on them first; pull requests without that may be closed. Base pull
requests on `dev`. See [CONTRIBUTING.md](CONTRIBUTING.md) and the
[architecture guide](docs/architecture/README.md). Report security problems privately, see
[SECURITY.md](SECURITY.md).

## Star History

<a href="https://www.star-history.com/?repos=hthoene%2Fhybrid&type=date&legend=top-left">
 <picture>
   <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=seawye/hybrid&type=date&theme=dark&legend=top-left" />
   <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/chart?repos=seawye/hybrid&type=date&legend=top-left" />
   <img alt="Star History Chart" src="https://api.star-history.com/chart?repos=seawye/hybrid&type=date&legend=top-left" width="520" />
 </picture>
</a>

## License

Licensed under the [Apache License, Version 2.0](LICENSE); see
[NOTICE](NOTICE).

Hybrid is not an official Minecraft product and is not approved by or associated with Mojang
or Microsoft. It contains no Minecraft code or assets.
