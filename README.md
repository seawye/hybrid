# Hybrid

**High-performance Minecraft: Java Edition server written in Rust.**

Hybrid is a fast, memory-efficient, multithreaded Minecraft server built in Rust with native Paper/Spigot plugin support via the Hybrid Bukkit Layer (`seawye/hybrid-bukkit-layer`).

## Features

- **Minecraft 26.4** core with built-in Java Edition multi-version support (**1.21.8 – 26.4**, configurable in `hybrid.toml`).
- **Universal Java-First architecture:** built for SMP, Vanilla+, RP, Survival, and Anarchy servers.
- **Paper & Spigot plugins:** drop `.jar` plugins into `plugins/` (powered by `hybrid-bukkit-layer`).
- **Native plugins:** stable C ABI (`hybrid-abi`) for Rust and C plugins.
- **Built-in performance & admin tooling:** region threading, parallel dimension ticking, Anti-Xray, hopper sleep, overload shedding, `/hybrid` (`/hyb`), `/paper`, `/tps`, `/mspt`, pregen, trim, backups, block logging, and hot plugin reload.
- **Runs everywhere:** Windows PC, Linux VDS/VPS, Docker, and Java-JAR hosting panels (`hybrid-*-linux-x86_64.jar`).

## Quick Start

- **Windows / Java-JAR panels:** run `java -jar server.jar` (or use `start.bat` locally).
- **Linux VDS:** extract the release archive and run `./hybrid`.
- **Configuration:** Vanilla keys live in `server.properties`; Hybrid settings and profiles (`balanced`, `vanilla`, `spigot`, `performance`, `crowd`) live in `hybrid.toml`.
