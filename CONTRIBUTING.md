# Contributing to Hybrid

Thank you for helping. Issues and pull requests are welcome. Please read the
[Code of Conduct](CODE_OF_CONDUCT.md) first, and report security problems privately as described
in [SECURITY.md](SECURITY.md), never in a public issue.

## What gets in

The project owner ([@hthoene](https://github.com/hthoene)) decides what goes into Hybrid and
how it changes.

- **Bug fixes** are always welcome: open a pull request directly.
- **Features and other changes** (new behaviour, new commands or options, changes to existing
  behaviour, larger refactors) need agreement first: open an issue and describe what you want to
  change. Pull requests for such changes without prior agreement may be closed.

## Branches

`dev` is the development branch: base every pull request on `dev`. `main` is the release branch
and only moves when a release is made.

## Building

- Rust is pinned in `rust-toolchain.toml`; rustup installs it on the first `cargo` call.
- The first build downloads Mojang's server jar and extracts the Vanilla data from it (needs
  network, `curl` and a JDK; about two minutes, once per machine). No Mojang data is committed:
  see [Vanilla data](docs/development.md#vanilla-data).
- Run `cargo xtask setup` once per clone: it installs the merge driver for generated files.
- `cargo run -p hybrid` starts a server; `cargo xtask` lists the repository tasks.

The [development guide](docs/development.md) covers setup, build profiles, the data pipeline
and everything else in detail. The [architecture guide](docs/architecture/README.md) explains
the crates, who owns which state, how a tick runs and where to extend the server.

## Testing

- `cargo nextest run --workspace` (or `cargo test --workspace`) runs the tests; run the tests of
  the crates you changed at least.
- Behaviour must match Vanilla. A change to game mechanics needs a parity scenario that runs in
  Mojang's server and in Hybrid and compares every tick (see
  [Parity tests](docs/development.md#parity-tests)). Parity tests use the `vanilla` profile.
- After a merge, `cargo xtask regen` rewrites the generated files.

## Quick check

Before you push, run

```sh
scripts/quick-check.sh
```

It runs what CI checks first, in a minute or two: `cargo fmt`, the provenance scan (below), the
package check, the generated-file checks (`cargo xtask codegen --check`, `egg --check`, `golden
check`) and clippy with the clean-code rules (`cargo xtask lints`, below) over the packages your
change can affect (`cargo xtask affected origin/dev` lists them). A change to the pinned Minecraft
version, the data fixes or data recorded from Vanilla (goldens, Vanilla chunks, packet vectors)
also runs the tests that depend on it (`cargo xtask version guard --since origin/dev --list`
names them). The other tests run in the full check;
`cargo xtask parity quick` runs the quick tier of the parity scenarios by hand. `cargo deny check`
checks the licences and advisories of dependencies.

## Clean code

A server must keep running, and the code must stay easy to follow. These rules are checked
automatically:

- **No crash points.** No `unwrap()`, `expect()`, `panic!`, `todo!` or `unimplemented!` in code
  that player input, data packs, world data, the network or plugins can reach: return or handle
  the error. Elsewhere only with `#[allow(clippy::expect_used, reason = "...")]` whose reason
  proves the invariant. Tests (unit tests, integration tests, benches, examples) and build
  scripts are exempt.
- **Every `allow` names its reason**: `#[allow(clippy::too_many_arguments, reason = "...")]`.
  Prefer the real fix.
- **Clippy pedantic** is on for the whole workspace. The few lints that are only noise here are
  switched off once, with their reason, in `[workspace.lints.clippy]` of `Cargo.toml`; never
  switch lints off for a whole crate.
- **Small units**: source files at most 1500 lines, functions at most 150 lines. Split along a
  clear seam (a submodule per concern) instead of growing a file.
- **Unsafe code only where nothing safe can do it**: the plugin C ABI, platform calls without a
  safe crate, the process handover across `exec`, measured SIMD kernels. Each `unsafe` block
  names why it holds in a `// SAFETY:` comment, and a value from the other side of the ABI is
  read through the views of `hybrid-abi` (`Str::to_str`, `Items::as_slice`, ...), not with
  own pointer code. Crates without unsafe code declare `#![forbid(unsafe_code)]`.
  `unsafe-baseline.toml` records the count of every crate; a changed count needs its reason there
  (`# <new count>: + <what and why>`), or the lints fail.
- **No plugin code under a lock**: copy out what a plugin callback, sink or `drop` needs and
  release the lock first. The plugin host's locks are `lockcheck::CheckedMutex` and
  `CheckedRwLock` (the lints fail on a plain `std::sync` lock there), as are the server systems
  the plugin API reaches; debug builds fail every call into a plugin made while the thread holds
  one. Structure pieces are placed under their start's lock, so the plugins' transformers run
  after it (`WorldGenRegion::apply_transform`).

`cargo xtask lints` runs clippy over the workspace and fails on any warning and on any source
file longer than 1500 lines; the output shows the warnings of each file and lint concerned. It
also counts the `unsafe` keywords in the code of each crate against `unsafe-baseline.toml`: a
crate may not gain any, and one that lost some records its lower count there in the same change
(never raise it).

## Platform layer

The core (every library crate) never talks to the operating system itself. Files, sockets,
threads, the clocks, random bytes from the system, memory and CPU limits, the process and
dynamic libraries go through `hybrid-platform` (`crates/hybrid-platform`), so the server
builds for any target the layer has a backend for: `native` (Linux, macOS, Windows) and `wasi`
(`wasm32-wasip1-threads`).

- **The seam:** every area is a trait in `hybrid-platform` (`time::Clock`,
  `thread::Threads`, `limits::Limits`, ...), implemented by every backend in `src/native/` and
  `src/wasi/`. The core calls the area's functions (`hybrid_platform::time::now()`,
  `thread::named(..)`, `limits::memory_limit()`), which the compiler binds to the backend of the
  target: no `dyn` and no runtime choice, on native the same machine code as before. A facade
  keeps the inlining of what it stands for: `#[inline(always)]` for a std call on a hot path
  (the clock), a plain function for what was a function of the core.
- **Files:** `hybrid_platform::fs` is `std::fs` (the same types on every target) plus what
  std offers only per system: positional reads and writes (`fs::read_exact_at`,
  `fs::write_all_at`), files and folders only the owner may read (`fs::owner_only`,
  `fs::restrict_dir`) and symbolic links (`fs::symlink`).
- **Sockets and HTTP:** `hybrid_platform::net` has the socket types (tokio's; std's in
  `net::blocking`). Sockets are opened only through `net::{listen, connect, bind_udp, lookup}`
  and `net::blocking::bind_udp`, never through a type's own `bind` or `connect` (the check
  forbids those), so a target that opens sockets its own way (the host's listener on WASI, a
  relay stream in the browser) can serve them; `net::UDP` says whether the target has UDP.
  HTTP requests go through `hybrid_platform::http::Client`, the small client API the core
  needs, so a target brings its own client.
- **Process and environment:** `hybrid_platform::env` (variables, `env::temp_dir`) and
  `hybrid_platform::process` (`process::id`, `process::program`, starting programs, the
  handover across `exec` with `process::HANDOVER`). Native plugins load through
  `hybrid_platform::dylib::Library` (`dylib::DYNAMIC`), and a fatal fault runs the report
  registered with `hybrid_platform::fault::on_fatal`.
- **The rule:** outside the platform crate, the program shells (`hybrid`, `hybrid-proxy`,
  `hybrid-web`), the test harness, tools and tests, no code uses `std::fs`, `std::net`,
  `std::process`,
  `std::env`, `std::os`, `std::thread::{spawn, Builder, sleep, available_parallelism}`,
  `std::time::{Instant::now, SystemTime::now}` or the crates `libc`, `nix`, `windows-sys`,
  `libloading`, `getrandom`, `socket2`, `ureq`, `ctrlc` and tokio's `net`, `fs`, `signal`,
  `process`. `std::sync`, `std::io` traits, `std::path` and the std types of time stay allowed.
- **Something the layer lacks:** add it to the trait of its area and to every backend. What a
  target cannot do is a capability of its backend (a `const` such as `thread::CLASSES`, or an
  `io::ErrorKind::Unsupported` error on cold paths); the feature depending on it switches itself
  off with a clear message. No `cfg(target_os)` in the core.
- **The check:** `cargo xtask lints` fails for any core crate that uses an operating-system path
  or depends on an operating-system crate (`cargo xtask platform-check --where <crate dir>`
  lists the files). CI builds the whole core for `wasm32-wasip1-threads` and Windows as well
  (job Portability).

## Provenance

Hybrid contains only code written for it. Code of other projects is never copied, also not
when its licence would allow it; Mojang's code and data are never committed (the Vanilla data
is extracted from the server jar on each machine). Matching Vanilla means implementing its
behaviour in our own code; the doc comment names the Vanilla method it matches.

`python3 scripts/provenance.py headers` (quick check and CI, about a second) finds foreign
copyright lines and licence texts, SPDX identifiers other than the allowed ones, `@author` tags,
links to source files of other projects, decompiler artefacts and obfuscated Minecraft names,
and class files, jars or Minecraft assets. `python3 scripts/provenance.py clones` (nightly, a few
minutes) compares the code token by token with related server projects and with Mojang's
decompiled server code and reports every common run of 50 tokens or more. Each finding is either
rewritten or, when the similarity cannot be avoided (Vanilla's data or algorithm, the protocol,
an API), accepted in `provenance.toml` with its reason. Third-party material that the project
ships on purpose is listed with its licence in `NOTICE`.

## Guidelines

- Code, comments and documentation are in English.
- Keep changes focused; one topic per pull request.
- Performance matters: no global locks or work per tick that grows with the square of players
  or entities.
- Do not copy code from projects under the GPL family of licences (for example Paper, Spigot,
  Folia or other servers under GPL/LGPL/AGPL) or from Mojang's code. Ideas and public protocol
  descriptions are fine; code from permissively licensed projects only with its licence and an
  entry in [NOTICE](NOTICE).
- Never commit Minecraft code, assets or data extracted from Mojang's jars.

## Licensing of contributions

Hybrid is licensed under the [Apache License, Version 2.0](LICENSE). By submitting a
contribution you agree that it is licensed under the same licence (inbound = outbound, as
described in section 5 of the licence). There is no contributor licence agreement.

We recommend signing off your commits (`git commit -s`), which adds a `Signed-off-by:` line and
certifies the [Developer Certificate of Origin](https://developercertificate.org/): that you
wrote the change or otherwise have the right to submit it under the project's licence.
