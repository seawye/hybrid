<!-- Template: copy this file as AGENTS.md into the root of your plugin repository and fill in
the first section. Source: https://github.com/seawye/hybrid/blob/dev/docs/plugin-agents-template.md -->

# Agent guide for this plugin

This repository is a plugin for [Hybrid](https://github.com/seawye/hybrid), a Minecraft
Java server. Before you change anything, read the guide
[Building plugins with an AI agent](https://github.com/seawye/hybrid/blob/dev/docs/plugins-agents.md).
It explains owners and threads, where to look up events and functions, and the rules below
with examples.

## This plugin

- Kind: native (Rust | C) | WebAssembly (Rust | C | Go | C# | Java)
- Oldest Hybrid release supported: `<tag>` (the SDK is pinned to it in `Cargo.toml`)
- Build: `cargo build --release` | `cargo build --release --target wasm32-wasip2` and
  `hybrid-wasm pack <file>.wasm --manifest wasm-plugin.toml`
- Test: `cargo test` for the logic; on a local server with
  [hybrid-bots](https://github.com/seawye/hybrid-bots)

## Rules

- **Look it up, don't guess.** Check every API in the SDK source or `cargo doc --open`; do not
  assume a Paper API exists.
- **No main thread.** Callbacks run on the owner of their subject with a context valid only
  during the call. Never block in a callback; files, databases and HTTP go to
  `scheduler::run_async`, and back to the game with `scheduler::run_on`.
- **Release your own locks before calling into the server.** A call may wait for another
  world's thread.
- **No panics on input.** Return `Result`; no `unwrap` or `expect` on anything from players,
  commands, configs, files or packets. Check lengths and ranges.
- **No dupes.** Take items or money first, check that it worked, then give, in the same
  callback. Lock menu buttons with `LockedSlots`.
- **Hot paths stay cheap.** Resolve keys in `load`, no allocations or lookups in frequent
  handlers, no O(n²), no polling. Use `threading = "concurrent"` (WASM: `"per-owner"`) for
  frequent events.
- **Texts in the player's language.** Ship `lang/<locale>.json` (Minecraft's language file
  format) and send `Component::translatable("myplugin.key")`: the server renders the plugin's
  own keys per player. Item names and lore stay untranslated (as on Paper): render those with
  `translations::pattern`.
- **Least rights.** Permission nodes with safe defaults; WASM `permissions` only what is used.
- **Clean and extensible.** One job per module, config in a typed struct with defaults and a
  `config-version`, pure logic without SDK calls (unit-tested), extension points as plugin events
  and services (standard contracts first).
- **Compatibility.** SemVer for the plugin, a changelog entry per release; keep the SDK pinned to
  the oldest supported Hybrid release.
- **Keep the docs true.** README: commands, permissions, config keys, events and services for
  addons, supported Hybrid versions.

## Before a release

Run the checklist in
[Before publishing](https://github.com/seawye/hybrid/blob/dev/docs/plugins-agents.md#10-before-publishing).
To list the plugin on [hybrid.local/plugins](https://hybrid.local/plugins): public GitHub
repository, topic `hybrid-plugin`, a short description.
