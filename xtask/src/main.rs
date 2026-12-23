//! Repository tasks: Vanilla data update, code generation, golden tests and releases.
//!
//! ```text
//! cargo xtask vanilla update [<version>] [--jar <server.jar>]
//! cargo xtask vanilla export <dir>
//! cargo xtask version check
//! cargo xtask version update <version> [--final [--allow-snapshot]] [--bulk] [--no-test]
//! cargo xtask version guard (--since <rev> | --all) [--list]
//! cargo xtask multiversion add <version>
//! cargo xtask multiversion real-clients [--versions a,b] [--jobs N] [--port N] [--binary FILE]
//! cargo xtask multiversion client-parity [--versions a,b] [--jobs N] [--port N] [--shard i/n]
//! cargo xtask codegen [--check]
//! cargo xtask golden check
//! cargo xtask golden regen [--all] [--bulk] [<name>...]
//! cargo xtask golden bless <scenario>...
//! cargo xtask vectors
//! cargo xtask place-tags
//! cargo xtask keys
//! cargo xtask parity fuzz [--seed N] [--count N] [--minutes N] [--adopt]
//! cargo xtask parity replay <recording dir | port:name | port:latest>... [--ticks N]
//! cargo xtask parity kit <dir>
//! cargo xtask parity soak [--jobs N] [--minutes N] [<scenario>...]
//! cargo xtask parity quick
//! cargo xtask parity worlds [--ticks N] [--jobs N] [--minutes N] [--heap SIZE] [--prepare-only] [<world>...]
//! cargo xtask parity farms [--profile NAME] [--config FILE] [--no-overload] [--ticks N] [--tolerance PERCENT] [--slack ITEMS] [--jobs N] [--heap SIZE] [<world>...]
//! cargo xtask parity coverage [--jobs N] [--heap SIZE] [--fuzz-minutes N] [--report-only] [--history FILE] [<scenario>...]
//! cargo xtask parity coverage --trend [FILE]
//! cargo xtask roundtrip [--legs a,b] [--jobs N] [--release] [--compare-only]
//! cargo xtask robustness [--only a,b] [--jobs N] [--debug] [--no-bukkit] [--plugin JAR] [--list]
//! cargo xtask worldgen sweep [--seed N] [--seeds N] [--world-seed N]... [--size N] [--kinds a,b] [--keep]
//! cargo xtask worldgen packs [--sets a,b] [--world-seed N] [--size N] [--area X,Z,N]... [--keep]
//! cargo xtask light sweep [--seed N] [--seeds N] [--world-seed N]... [--size N] [--kinds a,b] [--keep]
//! cargo xtask dev [--release] [-- <server args>]
//! cargo xtask docker [--proxy] [--push] [--in-docker] [--tag <tag>]...
//! cargo xtask egg [--check] | egg smoke [--image <ref>]
//! cargo xtask web [--serve <addr>] [--smoke <server folder> [--runs <n>]] [--smoke-browser] [--e2e <relay>]
//! cargo xtask web-bundle <out dir>
//! cargo xtask config-docs [--check]
//! cargo xtask loadtest [--server hybrid|paper|folia|both] [--steps <n,...>] [--hold <s>] ...
//! cargo xtask loadtest weak [--minutes <n>] [--binary <file>] [--rule <key>=<value>]... [--small] [--expect-view-distance <n>] [--hold-view-distance <n>] [--max-owned-mib <n>]
//! cargo xtask bench all|<scenario>... [--servers <a,b>] [--publish] [--no-deploy] [--repeat <n>]
//! cargo xtask bench list | report | publish <time|latest|results.json>
//! cargo xtask bench gate <results.json> [--baseline <latest.json>] [--history <history.json>] [--steps <done.txt>] [--present-only | --scenarios <a,b>]
//! cargo xtask bench commands <scenario>
//! cargo xtask bench pins [<minecraft version>]
//! cargo xtask lints [--since <rev> | --target <triple> -p <package>...] | affected <rev> | unsafe-count | platform-check [--where <crate dir>]
//! cargo xtask size [--update] | size --binary <file> --key <os-arch/file> [--update] [--warn]
//! cargo xtask idle-cpu [--binary <file>] [--loadbot <file>] [--seconds N]
//! cargo xtask join-stall [--binary <file>] [--loadbot <file>]
//! cargo xtask light-check [--runs <n>] [--radius <blocks>] [--workers <n>] [--binary <file>]
//! cargo xtask callgrind -p <package> (--test <name> | --bench <name> | --lib) [--base <rev>] [--set K=V,...]... [-- <args>]
//! cargo xtask microbench ab <A> <B> [<filter>] [-p <package>]... [--rounds <n>] [--measure-ms <ms>] [--host <host>]
//! cargo xtask setup [--global] | regen
//! cargo xtask clean-stale [--auto] [--dry-run] [--every MIN] [--<kind>-hours N] [--<kind>-gib N] [<dir>...]
//! ```
#![forbid(unsafe_code)]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    reason = "developer tooling: measurements, statistics and charts are approximate numbers by nature"
)]

mod ab;
mod affected;
mod bench;
mod callgrind;
mod clean;
mod clientparity;
mod configdoc;
mod coverage;
mod crate_map;
mod data;
mod devenv;
mod docker;
mod egg;
mod facade_check;
mod golden;
mod host_locks;
mod ident_check;
mod idlecpu;
mod joinstall;
mod keys;
mod layer_check;
mod lightcheck;
mod lints;
mod loadtest;
mod merge;
mod microbench;
mod names_check;
mod owner_waits;
mod parity;
mod parity_farms;
mod parity_fluids;
mod parity_worlds;
mod place_tags;
mod platform_check;
mod realclients;
mod robustness;
mod roundtrip;
mod size;
mod unsafe_count;
mod vectors;
mod version;
mod version_guard;
mod weak;
mod web;
mod web_bundle;
mod web_e2e;
mod worldgen;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hybrid_datagen::{cache, codegen, keep, multiversion, normalize, vanilla};

/// Errors are reported as text; xtask is a developer tool.
pub type Result<T> = std::result::Result<T, String>;

pub const USAGE: &str = "usage:
  cargo xtask vanilla update [<version>] [--jar <server.jar>]
      Download (or take) the server jar, verify its SHA-1, run Mojang's data generator and
      tools/extractor, normalise into the data cache, pin the version in
      data/vanilla/version.toml and print a change report. <version> defaults to the latest
      release. Uses a JDK of the version the jar asks for (HYBRID_JAVA_HOME, JAVA_HOME,
      java/javac on PATH, else Temurin downloaded into the cache).
  cargo xtask vanilla export <dir>
      Copy the data of all pinned versions (extracted first if needed) to <dir> in the layout
      HYBRID_DATA_DIR expects (vanilla/, multiversion/<id>/): offline builds, build
      machines without network or Java.
  cargo xtask version check
      Compare the pinned version (data/vanilla/version.toml) with the latest release in Mojang's
      version manifest; fails if a newer release exists (in GitHub Actions also sets the step
      output `newer`).
  cargo xtask version update <version> [--final [--allow-snapshot]] [--bulk] [--no-test]
      Prepare the switch to another version (release, pre-release or snapshot): extract the
      pinned and the new jar, store the new data in the data cache and pin it, regenerate the
      built-in block tags, the packet test vectors and the version texts (README, workflows),
      record all repository goldens (--bulk also the bulk goldens and runs the ignored tests)
      and run the tests, all in the worktree target/version/<version>/tree, and write the
      change report target/version/<version>/change-report.md (protocol, packet fields,
      registries, blocks, items, entities, data pack, goldens, failing tests, affected code
      areas, hand work checklist). --final does it in this checkout instead (only for
      releases): the real switch, which fails while a test fails. --no-test skips the
      workspace tests; with --final the version-dependent ones (`version guard --all`) still
      run.
  cargo xtask version guard (--since <rev> | --all) [--list]
      The tests that depend on the pinned version, the data version, the data fixes and the
      data recorded from Vanilla (golden chunks, goldens, packet vectors, divergence lists),
      for a change since <rev> that touches any of them; nothing for any other change. A
      changed scenario golden or divergence list runs only its scenario. --all runs every
      such suite, --list only prints them. The quick check runs it (#1692).
  cargo xtask multiversion add <version>...
      Extract older versions (releases or snapshots, 1.20.5 and later; obfuscated jars are
      remapped with Mojang's mappings) and keep what the multi-version layer needs to translate
      between each and its successor (packets, packet shapes, registries, blocks, entity types,
      synchronised registry entries) in the data cache, and pin each in
      data/multiversion/<version>/version.toml. `version update --final` pins the outgoing
      version the same way.
  cargo xtask multiversion real-clients [--versions <a,b,...>] [--jobs N] [--port N]
                                        [--binary FILE] [--profile P] [--work DIR] [--cache DIR]
      Real Minecraft Java clients against a local server built from this checkout (offline
      mode, RCON on port + 1; default port 25570): the supported older versions 1.20.1, 1.20.2,
      1.20.4, 1.20.6, 1.21.1, 1.21.4, 1.21.5, 1.21.8, 26.1.2, 26.2, 26.3, 26.4 and the server's own. Each
      client is downloaded from Mojang into <cache> (default the data cache's clients/, never
      the repository), runs in its own Xvfb display with software OpenGL and is played with
      xdotool: join, walk, break and place a block, inventory, chest, chat, /tp, nether
      portal, death and respawn, disconnect; RCON checks every step on the server and the
      client log must stay free of errors. --jobs clients at a time (default 3). Writes
      report.md, result.json, the logs and screenshots to <work> (default
      target/real-clients); fails if a version fails. Needs Java, Xvfb and xdotool.
  cargo xtask multiversion client-parity [--versions <a,b,...>] [--jobs N] [--port N]
                                        [--shard i/n] [--binary FILE] [--profile P] [--work DIR]
                                        [--cache DIR]
      The session of real-clients for each version twice, against Mojang's server of that
      version and against Hybrid (each its own server with only this client, void
      superflat world, no compression), with a relay that reads what the client gets.
      Compares per state (in play over the session, and counts) the packet kinds, the order of
      the configuration phase, registry entries, tags, feature flags, known packs, the steps
      that pass, the client's warnings and what the layer dropped; tag differences are split
      into lost by the translation and changed by the server's version, which therefore
      always runs too. Every difference must be listed in
      crates/hybrid-multiversion/client-differences.toml (cause and owner), else the run
      fails. --shard i/n takes every n-th version from the i-th. Writes report.md and
      result.json to <work> (default target/client-parity). Ports: from --port (default 25600),
      six per version from it (both servers with RCON, two relays).
  cargo xtask codegen [--check]
      Write the tables the build generates (hybrid-data from the current version, the
      adapter tables of hybrid-multiversion from the kept versions) to target/generated/
      for reading; --check only generates them. The build itself generates them into OUT_DIR.
  cargo xtask golden check
      Fail if a repository golden (worldgen, data, fast scenarios) is missing or stale: its key
      (Minecraft version, jar SHA-1, tools/extractor/harness-version, source or scenario hash)
      differs from the current one. No Java needed.
  cargo xtask golden regen [--all] [--bulk] [<name>...]
      Record the missing and stale goldens with the Java harness on the pinned jar (downloaded
      and unpacked if needed; needs a JDK 25). --all records every repository golden, --bulk
      also the bulk scenario goldens into $HYBRID_GOLDENS (default target/goldens); names
      (part like ChunkGoldens or chunk, or scenario) record just those.
  cargo xtask parity fuzz [--seed N] [--count N] [--minutes N] [--jobs N] [--heap SIZE] [--adopt] [--no-coverage]
                          [--report-divergences]
      Random parity scenarios (#132): generate scenarios with a packet-level player from
      consecutive seeds (default: 20 from seed 1), record them in Vanilla and run them in
      Hybrid, shrink every divergence to a small scenario. Writes target/parity-fuzz/found/
      and summary.md. --adopt copies the found scenarios into crates/hybrid-test/scenarios/
      and records their goldens (then add scenarios/divergences/<name>.toml with the cause).
      Also: --replay <scenario.json> runs given scenarios without generating. With a
      target/parity-coverage/coverage.json (parity coverage) the generator picks behaviours,
      mobs, items and blocks whose Vanilla code is least exercised more often (--no-coverage:
      not). --jobs recorder JVMs (and as many Hybrid runs at once), --heap their -Xmx
      (default 1536m). Fails on divergences (--report-divergences: only on those not
      registered in scenarios/divergences/<name>.toml, the summary marks them) and
      always when a side does not run: a recorder JVM that does not start or dies, an input
      that cannot be queued, or no scenario compared (#1036). parity replay and parity
      fluids take --report-divergences too.
  cargo xtask diagnose <run directory> <step> [seed [repro.json] | recording directory]
      Repeat a recorded check in an isolated checkout of HEAD, without publication.
  cargo xtask parity replay <recording dir | port:name | port:latest>... [--ticks N] [--jobs N]
      Replay recorded server sessions (debug.session-recording, #152) in Vanilla and
      Hybrid on its world snapshot and compare them tick by tick; a divergence is shrunk
      like a random one. `30001:latest` (or `30001:<name>`) fetches a recording from HYBRID_TEST_HOST
      into target/recordings/ first. --ticks replays only the first N ticks. Writes
      target/parity-fuzz/ (sessions/<name>.json, found/, summary.md with one line per
      session and the distinct divergences).
  cargo xtask parity kit <dir>
      The replay kit: everything a machine needs to replay session recordings against
      Vanilla without building anything (parity_fuzz release-fast, the compiled recorder and
      its agent, the pinned server jar's address, and `replay`, which fetches and unpacks that
      jar once and runs parity_fuzz). CI uploads it for every dev push (artifact replay-kit).
  cargo xtask parity soak [--jobs N] [--minutes N] [<scenario>...]
      Soak parity runs (#166): the long scenarios of crates/hybrid-test/scenarios/soak/
      (game days with random ticks, mob spawning, day cycle and weather) against Vanilla.
      Vanilla's per-tick checksums are recorded once per golden key into $HYBRID_GOLDENS/
      <key>/soak/; Hybrid stops at the first differing tick, Vanilla is re-run to that
      tick and the full diff goes to target/parity-soak/<scenario>.md (summary.md lists all).
  cargo xtask parity quick [-- <command>...]
      The quick tier of the parity scenarios (#257; by hand, the full check runs them all): the fast
      scenarios without the slow ones of crates/hybrid-test/scenarios/quick-skip.txt against
      their goldens, serial and parallel, on all cores, and the stream identity check of 16
      players on the real server (#284: every connection's packets with parallel tick phases
      equal the serial ones). The full fast tier runs on every land. Built at opt-level 1, the
      tests run in three processes side by side (the data pack scenarios alone in one); a
      given command (the quick check's clippy) runs beside them after the build and fails the
      run like a failing test (#400).
  cargo xtask parity worlds [--ticks N] [--jobs N] [--minutes N] [--heap SIZE] [--prepare-only]
                            [<world>...]
      Complex real-world worlds and schematics (redstone, farms, machines; #244) against
      Vanilla: the corpus crates/hybrid-test/parity-worlds.toml is downloaded into
      ~/.cache/hybrid/parity-worlds/ (SHA-256 checked), upgraded or pasted by the pinned
      Vanilla server, then run like soak scenarios (blocks, ticks, entities and block entities
      per tick). --heap sets each recorder JVM's -Xmx (default 4G). Writes
      target/parity-worlds/summary.md and <world>.md. Runs nightly.
  cargo xtask parity farms [--profile NAME] [--config FILE] [--no-overload] [--ticks N]
                           [--tolerance PERCENT] [--slack ITEMS] [--jobs N] [--heap SIZE]
                           [<world>...]
      Farm-rate and dupe check for a non-vanilla profile (#799, default balanced): the farm,
      sorter and flying machine worlds of the parity corpus run --ticks (default 3600) in
      Hybrid with the profile (plus --config), and again under a forced overload
      (regulators at 1 ms; --no-overload skips it). The items per kind in the region after the
      last tick (item entities and container contents) must be within --tolerance percent
      (default 3) or --slack items (default 2) of Vanilla's run; where Hybrid's vanilla
      profile already differs from Vanilla, of that run. More is a possible dupe, less a rate
      drop. Writes target/parity-farms/summary.md and <world>.md. Runs nightly.
  cargo xtask parity fluids [--synthetic] [--worlds N] [--seed N] [--count N] [--minutes N]
                            [--jobs N] [--ticks N] [--profiles a,b] [--adopt N]
                            [--report-divergences]
      The fluid fuzzer (#372): random air becomes water or lava (sources, flowing and falling
      levels), waterloggable blocks become waterlogged, at once and over the first ticks, in
      real terrain (village, ocean edge, slopes, river, caves of --worlds world seeds, default
      2, generated and saved once by the pinned Vanilla into ~/.cache/hybrid/
      parity-fluids/; a fresh place both servers generate during the run) and synthetic
      terrain (flat overworld, flat Nether); regions cross chunk borders, some runs unload
      and reload the chunks on one side. Vanilla records each scenario (--ticks, default
      300), Hybrid runs it in the profiles vanilla, paper and performance (--profiles) and
      every tick is compared; divergences are shrunk into target/parity-fluids/found/
      (summary.md). --synthetic skips the Vanilla preparation. --adopt N makes the first N
      equal synthetic scenarios fast parity scenarios (scenarios/fluid_fuzz_<seed>.json)
      with their goldens.
  cargo xtask parity coverage [--jobs N] [--heap SIZE] [--fuzz-minutes N] [--report-only]
                              [--history FILE] [<scenario>...]
  cargo xtask parity coverage --trend [FILE]
      Which Vanilla code the parity scenarios exercise (#257): the recorder plays every
      Vanilla-recorded scenario (fast and bulk) on the pinned jar under the JaCoCo agent
      (downloaded into target/vanilla/jacoco/), on --jobs JVMs; --fuzz-minutes adds a parity
      fuzz run under the agent. Writes target/parity-coverage/ (never committed, #213):
      summary.md (gameplay coverage, per system, the 30 biggest uncovered classes and
      packages), coverage.json (also per class, read by parity fuzz) and html/ (per package,
      class and method). --report-only re-reads the coverage data of the last run; scenario
      names record just those. --heap sets each recorder JVM's -Xmx (default 4g). --history
      appends the run's gameplay and per-system figures (instructions/branches %) as one JSON
      line to FILE; --trend prints that history as Markdown (default FILE target/parity-coverage/history.jsonl).
  cargo xtask roundtrip [--legs a,b] [--jobs N] [--release] [--compare-only]
      World round trips (#476): a test world built from xtask/roundtrip/seed.commands (block
      entities, entities, items with components, a player, game rules, saved data, PDC) goes
      Vanilla -> Hybrid (Anvil) -> Vanilla, Vanilla -> own format -> export -> Vanilla,
      Hybrid-made worlds (Anvil, own format) -> Vanilla, Paper -> Hybrid -> Paper and
      Spigot -> Hybrid -> Spigot, and is ticked by Vanilla and Hybrid; legs anvil, own,
      made-anvil, made-own, paper, spigot, ticking (--legs picks some). Every save is compared
      record by record (chunks, entities, POI, block entities, saved data, players) against
      the noise of the source server loading its own world; differences in neither that noise
      nor xtask/roundtrip/allow.txt, and new server warnings, fail the run. The pinned Vanilla
      jar, Paper's newest build of that version and Spigot (BuildTools, needs git) are
      downloaded at run time into ~/.cache/hybrid/roundtrip/. --jobs runs that many legs at
      once, --release builds Hybrid with release-fast. Writes target/roundtrip/summary.md
      and diff-<pair>-<world>.txt; --compare-only compares the worlds of the last run again
      (after an allow-list change).
  cargo xtask robustness [--only a,b] [--jobs N] [--debug] [--no-bukkit] [--plugin JAR] [--list]
      What server owners do to their folder (#713): config files, world parts and folders
      deleted, files truncated or garbled, invalid TOML/properties/JSON/YAML, read-only files
      and folders, kill -9 during a save, a full disk (tmpfs, Linux user namespaces), two servers on one
      folder, level-name/profile/layout/world-format switched back and forth, worlds copied
      from and to Vanilla and Paper. Each scenario copies a base folder (a world with markers
      in every dimension, a player with items, a Bukkit plugin with the layer), applies its
      action and starts the server twice: it must start (or refuse with an error naming the
      problem), keep the data the action did not remove, name the problem in the log, keep a
      copy of every damaged file it replaces and not panic. --only picks scenarios or groups
      (--list shows them), --jobs runs that many at once (default 2), --no-bukkit leaves the
      plugin out. Findings listed in xtask/robustness/known.txt do not fail the run. Writes
      target/robustness/summary.md and result.json.
  cargo xtask worldgen sweep [--seed N] [--seeds N] [--world-seed N]... [--size N] [--kinds a,b] [--keep]
      World generation against Vanilla (#223): for --seeds world seeds (default 3, derived from
      --seed, default the day number; or the given --world-seed values) and every kind
      (overworld, nether, end, amplified, large_biomes, flat; --kinds picks some), Vanilla's
      code generates the size×size chunks around the origin (default 16) and a far area of half
      the size in-process (tools/extractor/.../golden/WorldSweep.java), then the ignored test
      hybrid-worldgen/tests/vanilla_sweep.rs generates them with Hybrid and compares
      blocks, biomes, heightmaps, ticks, structure starts and references and block entities.
      Writes target/worldgen-sweep/summary.md (--keep keeps the Vanilla areas in vanilla/).
  cargo xtask worldgen packs [--sets a,b] [--world-seed N] [--size N] [--area X,Z,N]... [--keep]
      The worldgen sweep with popular worldgen data packs (sets vanilla, terralith, tectonic,
      terralith+tectonic, incendium, nullscape, structory; --sets picks some): the newest pack
      versions for the pinned Minecraft version are downloaded from Modrinth at run time
      (cached, never committed) and loaded on both sides like a new world's packs; seed 514 by
      default, the size×size chunks around the origin (default 8) and a far area of half the
      size (or the --area values). Writes target/worldgen-packs/<set>/summary.md and an
      overview with differing areas and chunks/s per set in target/worldgen-packs/summary.md.
  cargo xtask light sweep [--seed N] [--seeds N] [--world-seed N]... [--size N] [--kinds a,b] [--keep]
      Light against Vanilla (#237), with the seeds, kinds and areas of the worldgen sweep
      (origin area default 6×6 chunks): Vanilla generates and lights each area in-process and
      replays a script of block changes seeded from it (tools/extractor/.../golden/
      LightSweep.java), then the ignored test hybrid-light/tests/vanilla_light_sweep.rs
      lights the same blocks with Hybrid, replays the changes and compares the light a
      client receives after generation and after every batch. Writes
      target/light-sweep/summary.md.
  cargo xtask vectors
      Record the packet test vectors (play packets, system chat texts, command trees and
      suggestions in crates/*/tests/vectors) again from the pinned Vanilla server, with two
      clients joining and playing; only files that exist are rewritten.
  cargo xtask place-tags
      Rewrite the built-in block tag lists (block ids) of
      crates/hybrid-game/src/block/place/tags.rs from the pinned version's data pack.
  cargo xtask keys
      Rewrite the plugin SDK's Vanilla names (crates/hybrid-keys/names.txt) from the
      pinned version's data; names it no longer has stay, marked removed.
  cargo xtask golden bless <scenario>...|all
      Run the scenarios in Hybrid and store their traces as the expected goldens in
      crates/hybrid-test/goldens/blessed/ (intended differences, non-vanilla profiles).
  cargo xtask dev [--release] [-- <server args>]
      Build and run the server in ./run (debug build; --release uses the release-fast profile).
  cargo xtask web [--serve <addr>] [--smoke <server folder> [--runs <n>]]
      Build the web shell (the server in a browser tab) into target/web/ with the WASI SDK in
      WASI_SDK_PATH. --serve serves it with cross-origin isolation (default 127.0.0.1:8080);
      --smoke starts it under Node with its files in <server folder> and stops it again;
      --runs repeats that n times, each after the first with a fresh world in <folder>/again/.
      --smoke-browser [<chrome>] starts it twice in a headless Chrome/Chromium; --e2e <relay>
      [--chrome <chrome>] runs the runtime's end-to-end test there: a server on a local
      hybrid-relay, a bot joins through it, export/import round trip.
  cargo xtask web-bundle <out dir>
      Build the web shell like `web` and write the versioned web bundle of a release (module,
      runtime, developer page, manifest.json with version, commit and SHA-256 of every file) to
      <out dir>/hybrid-<version>-mc<minecraft>-web/, .tar.gz and .json (the manifest).
  cargo xtask docker [--proxy] [--push] [--in-docker] [--tag <tag>]...
      Build the server image (Dockerfile) for linux/amd64 and linux/arm64, tagged dev and the
      short commit hash, as $HYBRID_IMAGE (default hybrid; --push needs it set to
      <registry>/<name>). --proxy builds the proxy image instead (target proxy), named
      $HYBRID_IMAGE-proxy.
      The static binaries are cross-compiled here with cargo-zigbuild (--in-docker builds them
      in the image instead). Builds on $DOCKER_HOST, the local engine, or HYBRID_TEST_HOST
      over SSH. --push logs in as $HYBRID_REGISTRY_USER (default deploy) with the password
      from $PRIVATE_DOCKER_REPO_KEY and pushes; without it the image is loaded into the engine.
  cargo xtask egg [--check]
      Generate the Pterodactyl eggs deploy/pterodactyl/egg-hybrid.json (every setting) and
      egg-hybrid-simple.json (basic settings only) from the configuration schema
      (server.properties keys and hybrid.toml rules) and check them against the egg format,
      and the configuration reference (config-docs). --check fails if a committed file is not
      current or the eggs differ in what they share.
  cargo xtask config-docs [--check]
      Generate the configuration reference docs/configuration.md from the configuration schema
      (server.properties keys and hybrid.toml rules with their value in every profile).
      --check fails if the committed file is not current.
  cargo xtask egg smoke [--image <ref>]
      Start the image (default $HYBRID_IMAGE:dev, see docker) like Pterodactyl's Wings does,
      with the egg's startup command and default variables (EULA accepted), on the Docker host
      of `docker`, and check that the server starts and answers a status ping on port 30950.
  cargo xtask loadtest [--server hybrid|paper|folia|both] [--steps 50,100@<movement>,...]
                       [--movement <movement>] [--hold <s>] [--settle <s>]
                       [--join-rate <per s>] [--chat <s>] [--chat-mix]
                       [--view-distance <n>] [--release] [--no-deploy] [--no-gate]
                       [--limits 4c8g|10c8g|3c6g|2c4g|1c1g] [--rule <key>=<value>]...
                       [--fresh-players] [--fresh-world] [--binary <file>]
                       [--plugin <dir> [--plugin-set <toml line>]...]...
                       [--bukkit <jar>]... [--layer <dir>] [--scenario plugin-writes]
      Scaling benchmark: tools/loadbot bots against hybrid@30901 (deployed from this
      checkout) and the Paper reference paper-loadtest on 30900, both offline mode on the
      benchmark server (HYBRID_BENCH_HOST) and only running
      during the run; the bots run there too, on the CPUs the server's profile leaves free. Steps default to 50,100,250,500,1000,2000,5000,
      each held 60 s after --settle seconds (default 0); chat is off by default (--chat sets
      seconds between messages per bot; --chat-mix makes every chat turn a chat message, `/list` or
      a plugin message on `bench:ping` at random, e.g. for tools/input-bench). The server runs under the fixed hardware profile
      --limits (default 4c8g: 4 pinned CPUs, 8 GiB; 10c8g: 10 CPUs, 8 GiB; 1c1g: 1 CPU,
      1 GiB); every result records
      the test server's hardware and the host load, and runs on an overloaded host (load per
      CPU above 1) are marked unreliable and neither gate nor serve as a baseline.
      Movement (default for all steps: --movement, per step: <players>@<movement>; counts
      must not decrease): random (walk around the spawn) or straight:<speed>[:<turn s>],
      straight flight at y 300 in a random direction per bot at <speed> blocks/s or a preset
      (walk 4.317, sprint 5.612, elytra 33.5, boat 72.7), optionally turning every <turn s>;
      spread:<radius> (fly to a random point within the radius and stay), still, or
      worlds:<s> (a change of world between the overworld and the Nether every <s> seconds by
      command, the load of portal travel; the bots are made op) or any other loadbot movement. Flying
      bots, like the game client, do not move into chunks they have not received.
      E.g. --steps 50,50@straight:boat:30. Steps also report chunks/s received by the bots,
      holes (missing chunks within 2 chunks of a bot), teleports (rejected moves), the
      server's disk reads and read calls per player, and RSS per player above the idle RSS.
      Writes target/loadtest/<time>/{hybrid,paper}.json, report.md and chart.svg, keeps
      results of clean checkouts under /opt/hybrid/bench/results on the test server and
      fails when p95 MSPT or RSS per player of a step is more than 10 % above the median of
      the last 5 runs with the same start mode, hardware and limits (--no-gate skips the
      check). --rule sets a rule of hybrid.toml for
      the Hybrid instance of this run (e.g. performance.parallel-chunk-ticks.enabled=true);
      such runs are experiments: no regression check, not kept as a baseline.
      --binary deploys that server binary instead of building one (before/after comparisons).
      --plugin installs a plugin folder on hybrid@30901 for the run and removes it
      afterwards: plugin.toml, the library it names (from the folder, or built from the
      folder's crate, e.g. tools/packet-bench) and config.toml with each --plugin-set line set (e.g. --plugin-set 'mode = \"receiver\"').
      --bukkit puts a Bukkit plugin jar into the plugins directory for the run (the server
      sets up the released Open Bukkit Layer itself; --layer installs that layer build, the
      files of plugins/openbukkit/, instead) and removes jars, layer and plugin data afterwards.
      --scenario plugin-writes runs the layer's write-load plugin (--bukkit <layer
      checkout>/build/dist/plugins/WriteLoad.jar, built by its scripts/build.sh) under
      survival bots (default steps 50,100,200): it writes from move, interact, place, break and
      damage events, a synchronous task, and an asynchronous task and an overworld listener
      into the Nether; failed writes are counted, not fatal. Every step records `plugin`:
      callbacks and writes per second, the share of failed writes (with the top messages) and
      the callback time (mean, p50, p99, ms per second), per kind and in total; MSPT has its
      stddev (tick jitter).
      Runs with --plugin, --bukkit or --binary are not kept in the results history. --fresh-players
      deletes the players hybrid@30901 saved, so the bots start at the spawn and not where
      an earlier run (e.g. a bench spread scenario) left them. --fresh-world deletes the
      server's world first (a new world with the shared seed for every run).
      --server folia runs the Folia reference folia-loadtest on 30900 (internal comparisons
      only, never published or kept in the results history) with half the profile's CPUs as
      tick threads; its MSPT is that of the busiest region from /tps every 5 s, plus the
      lowest and median region TPS.
  cargo xtask loadtest report <run.json>...
      Writes report.md and chart.svg for earlier runs next to the first file.
  cargo xtask loadtest weak [--minutes <n>] [--binary <file>] [--release] [--cpu <n>]
                            [--memory-mib <n>] [--port <n>] [--rule <key>=<value>]...
                            [--prebuilt <dir>] [--small] [--expect-view-distance <n>]
                            [--hold-view-distance <n>] [--max-owned-mib <n>]
      Weak hardware under a realistic mixed load, on this machine (#270): the server from
      this checkout (or --binary) with a fresh world on one CPU (--cpu, default the first one
      allowed) and 1 GiB (systemd-run scope as root or via the hybrid-limited helper;
      else only pinned), offline mode on --port (default 30950), difficulty
      normal. tools/loadbot on the other CPUs: 3 explorers fly at sprint speed through new
      terrain (view distance 10), 3 survival players walk, build, break and fight mobs near
      the spawn (view distance 8), one player each stands at an animal farm (500 cows) and a
      redstone contraption (93 observer clocks); --small: a small survival server instead (one
      explorer, two survival players, no farm, no redstone). Measures --minutes (default 20): MSPT
      p50/p95/p99/max, TPS, RSS (per minute too), CPU, chunks/s and chunk wait of the bots.
      Writes target/loadtest-weak/<time>/result.json and server.log (with the phase profile
      of two minutes in the middle under server/profiles/). --prebuilt <dir> builds nothing:
      it runs <dir>/hybrid (or --binary) and <dir>/loadbot, results under
      <dir>/loadtest-weak/ (a machine without the checkout). Memory gate: the run fails when
      the overworld's view distance never reached --expect-view-distance (memory pressure,
      performance.overload.memory-percent), fell below --hold-view-distance after reaching
      it, or the memory the server holds itself (its
      cgroup's anon + shmem) went above --max-owned-mib; the smallest machines: --small --memory-mib 128
      --expect-view-distance 4.
  cargo xtask bench all|<scenario>... [--servers <server,...>] [--publish] [--no-deploy]
                                     [--limits 4c8g|1c1g] [--repeat <n>]
      Benchmark suite (`bench list` shows the scenarios): every scenario against Hybrid
      (hybrid@30901, deployed from this checkout) with the vanilla and with the paper rule
      profile, Vanilla and Paper (taking turns on 30900), or the proxies Velocity and hybrid-proxy,
      with the same settings and a new world each (`hybrid-bench` on the benchmark server
      set by HYBRID_BENCH_HOST). Player load from tools/loadbot
      there; command-built scenarios (redstone, mobs, farm, monsters, villagers, mobs-far,
      items, hoppers, TNT, fluids, light) use console commands and one observer bot. A server
      that lacks a
      command is reported as n/a. Writes target/bench/<time>/results.json and keeps the raw
      results under /opt/hybrid/bench/suite on the test server; --publish also updates
      benchmarks/results/ (latest.json, history.json, runs/<time>.json) and regenerates
      benchmarks/README.md with regressions and improvements against the previous run.
      --servers limits the run to these servers; --no-deploy uses the binaries installed there.
      --limits runs every scenario under that hardware profile instead (e.g. 1c1g for the weak
      hardware numbers of startup, redstone, mobs, flight); such runs cannot be published.
      Every server runs under the same fixed hardware profile (4c8g; the weak scenario 1c1g),
      and the run records the test server's hardware and the host load per server.
      A run on an overloaded host (load per CPU over 1 or steal over 5 %) is run again (up to
      2 more runs). --repeat <n> measures every scenario and server n times on a quiet host and
      keeps the run with the median headline; when 3 or more runs differ by more than 30 % of
      their median, up to 2 more runs follow, and a result whose runs still differ that much is
      marked unreliable like an overloaded one. Comparisons use the median of the last 3
      reliable runs as their base.
  cargo xtask ab <A> <B> [--rounds <n>] [--until <pct> [--max-rounds <n>]] [--a-rule <k=v>]...
                 [--b-rule <k=v>]... [--a-layer <dir>] [--b-layer <dir>] [--host <host>]
                 -- loadtest <args> | bench <scenario>... <args>
                 | pregen [--workers <n,...>] [--radius <blocks,...>] [--cpus <list>|auto] [--chunky]
                   [--chunky-working <n,...>] [--b-layer <dir>] [--generator <name>=<file.soul>]
                   [--trace]
                 | micro -p <package> --bench <name> [<filter>] [--rounds <n>]
      Before/after comparison of two server builds on the first free A/B machine
      (HYBRID_AB_HOST, HYBRID_NIGHTLY_HOST outside its reserved window,
      or just the machine selected by --host). A and B always run on the
      same machine; the summary names it and its noise (A/A spread). <A> and <B> are git
      revisions (built with release-fast in the worktree target/ab/tree on the build box through
      buildbox-run, here when the box is not available; cached per commit in target/ab/bin) or
      server binaries. --a-rule/--b-rule add a server rule to one side only (loadtest --rule),
      so A and B may be the same build with different rules; --a-layer/--b-layer give one side
      an Open Bukkit Layer build (loadtest --layer, for its --bukkit plugins). A loadtest with
      --scenario plugin-writes also compares MSPT p99, the tick jitter and the plugin's callback
      time, writes per second and failed writes. --until <pct> is the stopping
      rule: after --rounds rounds (default 2), one more round at a time until the 95 %
      confidence interval of every compared value (B vs A) is within ±<pct> % of A, at most
      --max-rounds (default 8). Waits for every machine's benchmark lock at once and holds the
      first one granted for the whole pair (others queue), then runs the given `loadtest` or
      `bench` command --rounds times (default 2) per side in turns, A B then B A, with the
      side's binary (loadtest --binary,
      without its history gate; bench --no-deploy after deploying it; not pregen, proxy, all,
      --publish, --repeat) under the hardware profile 3c6g unless the command sets --limits
      (the A/B machine has four cores: three for the server, the fourth for the bots), and
      only against Hybrid unless it names servers (loadtest --server hybrid; bench
      --servers hybrid,hybrid-paper). Prints and writes target/ab/<time>/summary.md: the machine's CPU
      model, kernel, governor and virtualisation, then per metric (loadtest: MSPT p50/p95 and
      chunks/s per step; bench: each headline; steal per run) the values of every run, the
      medians, B against A with its 95 % confidence interval, the spread of each side, why it
      stopped and how long it took. Right after the builds it copies both server binaries and
      the xtask binary into a run directory outside any target directory (HYBRID_AB_RUNS,
      default .scratch/ab-runs/<time>-<pid>), runs only from there (a target cleanup while the
      pair waits for its lock takes nothing it needs) and deletes it when the pair ends; a file
      missing from it fails the pair with its name. Fails when no run produced a result, when the CPU model changed
      during the pair; numbers of different days only compare on the same CPU model.
      Once both builds are done the pair joins the team's A/B queue (HYBRID_AB_QUEUE,
      default ~/.local/state/hybrid-ab): first come, first served over all A/B machines; only
      the earliest waiting pair that may use a machine asks for its lock, so the next free
      machine takes the next pair. Run it with start_job and end the turn: the job ends with
      the summary. `pregen` measures pre-generation with scripts/bench/pregen-ab.py on the A/B
      machine: fresh world (fixed seed), the server pinned to --cpus (auto: one thread of each
      of the first five physical cores), a warm-up area, then a square of --radius blocks
      (default 1024) per --workers count (default 1,4); compares chunks/s, CPU ms per chunk and
      peak RSS; revisions are built with release and the published allocator
      (release-allocator), so a pregen pair compares the published build. --chunky also
      pregenerates the same areas with the Bukkit plugin Chunky (Modrinth, cached; plugin chunk
      requests through the Open Bukkit Layer the server sets up itself, so the machine needs
      internet; its peak RSS includes the JVM); --chunky-working <n,...> adds Chunky runs with
      that many chunks in flight (Chunky's chunky.maxWorkingCount, default 64 here);
      --generator <name>=<file.soul> generates both sides' overworld with that native plugin's
      generator plugin:<name>; --b-layer <dir> installs that layer build (the files of plugins/openbukkit/) for side B's
      Chunky runs instead of the released layer; --trace adds each run's memory over time
      (a sample a second: RSS, memory parts, loaded chunks, entities, chunk work, JVM heap).
      `micro` runs one micro bench binary (tools/microbench) of both revisions (release-fast,
      all features of the package) pinned to one thread of every physical core but the first,
      500 ms per benchmark, 6 rounds unless --rounds; compares each benchmark's median time per
      iteration (not the plugin host's dispatch bench: use cargo xtask microbench ab).
      E.g. cargo xtask ab origin/dev HEAD -- loadtest --steps 100,500 --fresh-world
           cargo xtask ab origin/dev HEAD -- pregen --radius 1024,2048
           cargo xtask ab origin/dev HEAD -- micro -p hybrid-light --bench light
  cargo xtask ab status
      The A/B queue: the pairs measuring (machine, since, expected end) and waiting in order
      with their expected start and machine (estimates from the measuring times of earlier
      pairs with the same command), and each A/B machine's own lock, queue and nightly series.
  cargo xtask bench locks
      The benchmark lock of each configured benchmark machine: who holds it, whether the
      nightly series is under way, who waits. A run
      that finds the nightly series holding a lock gives up at once instead of waiting for hours
      (HYBRID_BENCH_WAIT_SERIES=1 waits).
  cargo xtask bench publish <time|latest|results.json>
      Publishes a finished run like --publish: a local results.json or the suite directory
      /opt/hybrid/bench/suite/<time>/ on the test server (latest: the newest).
  cargo xtask bench report
      Regenerates benchmarks/README.md from benchmarks/results/.
  cargo xtask bench commands <scenario>
      Prints the console commands of a command-built scenario (the observer's teleport first),
      to build it on a local server for profiling.
  cargo xtask bench gate <results.json> [--baseline <latest.json>] [--history <history.json>]
                        [--steps <done.txt>] [--present-only | --scenarios <a,b>]
      Whether a finished run is normal enough to be published without review (#762): every
      scenario on every server measured, no crash or timeout (also no failed step in the
      series' done.txt), no new failure, no new failed bot logins, no overloaded host, repeated
      runs within max_spread_percent and every headline (a ramp's capacity in players: the
      MSPT p95 of every step both measured) within band_percent of the published run (default
      baseline benchmarks/results/latest.json), and no Hybrid headline or MSPT more than
      regression_percent worse than the median of its last 3 runs in the history (default
      benchmarks/results/history.json); thresholds in benchmarks/gate.toml. --present-only checks only the scenarios in the run (the 1c1g
      runs); --scenarios only these, each of which must be in the run (a night measures a few
      sections of the series, #896). Prints the verdict and fails when the run is not normal.
  cargo xtask bench pins [<minecraft version>]
      Pins PaperMC, the benchmark's Paper reference, to the newest build (any channel; the
      channel goes into the published results) of the pinned Minecraft version
      (data/vanilla/version.toml) in scripts/bench/references.env. Update the comparison
      servers after pinning. `bench` checks their protocols before the first scenario.
  cargo xtask lints [--since <rev>]
      The clean-code check (#502): runs clippy over the workspace and fails on any warning
      and on any source file longer than 1500 lines. --since lints only the packages a
      change since <rev> can affect (the quick check; see `affected`).
  cargo xtask lints --target <triple> -p <package>...
      Clippy with the same rules over the libraries and binaries of the packages built for
      another target (wasm32-wasip1-threads in CI's portability job): code behind
      `cfg(target_os = ...)` is linted only there.
  cargo xtask unsafe-count
      The unsafe-code ratchet alone (part of `lints`): the `unsafe` keywords of every crate
      against unsafe-baseline.toml. Seconds, no build; the quick check runs it first, so a
      check stopped later at its deadline still fails on it.
  cargo xtask platform-check [--where <crate dir>]
      The platform check alone (part of `lints`): no core crate uses operating-system paths
      or crates (CONTRIBUTING.md, Platform layer). Seconds, no build; the quick check runs it
      first. --where lists the files of one crate that have such paths.
  cargo xtask affected <rev>
      The workspace packages a change since <rev> (committed, uncommitted, untracked) can
      affect: the changed packages and all that depend on them; the whole workspace when a
      file outside the packages changed that a build may read.
  cargo xtask size [--update]
      The binary size ratchet (#677): builds hybrid with the release-fast profile and
      fails when its stripped size is more than 5 % above its entry for this target in
      size-baseline.toml. --update records the current size (deliberately: a larger baseline
      is a reviewed change).
  cargo xtask size --binary <file> --key <os-arch/file> [--update] [--warn]
      The same for a prebuilt release binary against its [release] entry (release
      workflow); --warn reports growth as a warning instead of failing.
  cargo xtask idle-cpu [--binary <file>] [--loadbot <file>] [--seconds N]
      The busy-loop and idle-CPU guard (#975): two release-fast servers (vanilla profile,
      small world), one with a player, the console, control socket, RCON and Query clients
      (idle, half-closed, dropped) open, one that slept and a player's login woke. Measures
      every thread's CPU time and context switches over N seconds (default 20) and fails when
      a thread uses more than a few % of a core, never waits (almost only involuntary context
      switches) or a server's total is over its budget; prints the threads. Builds both
      binaries (release-fast) unless given. Linux only.
  cargo xtask join-stall [--binary <file>] [--loadbot <file>]
      The join stall guard (#1088): a release-fast server with a fresh world on two cores
      that busy loops share at first (the compute workers then get almost no CPU time);
      players join one per second and in a burst, change dimension, teleport, die and
      respawn. Fails when no tick finished for 1 s (watchdog), the server falls behind, or a
      player does not get in or is disconnected. Builds both binaries (release-fast) unless
      given. Linux only.
  cargo xtask light-check [--runs <n>] [--radius <blocks>] [--workers <n>] [--binary <file>]
      The stored light guard: pregenerates a fresh Anvil world per run (fixed seed, a square
      of the radius around 1000000,1000000; defaults 4 runs, 384 blocks, 4 workers) and
      relights every chunk from its stored blocks (hybrid-light stored_world_light); fails
      when the stored light of any chunk differs in any run. Builds the server (release-fast)
      unless given.
  cargo xtask callgrind -p <package> (--test <name> | --bench <name> | --lib) [--base <rev>]
                        [--profile <name>] [--set K=V[,K=V...]]... [--top N] [--jobs N]
                        [-- <test binary args>]
      Instruction counts (valgrind's callgrind) of one test binary at --base (default
      origin/dev) and in this checkout, with --profile (default release-fast) for both. The
      base builds in the worktree target/callgrind/base with its own target directory, which
      stays warm: a later comparison rebuilds only what changed. Every --set (environment
      variables for the test) runs for both binaries, in parallel (--jobs, default 4). Prints
      the totals per set and the functions whose self cost changed most (--top, default 25);
      with two or more sets the function costs are the last set minus the first, so setup cost
      drops out (e.g. --set TICKS=20 --set TICKS=40). Writes target/callgrind/<time>/.
      E.g. cargo xtask callgrind -p hybrid-test --bench tick --set MICROBENCH_SMOKE_ITERS=10
      --set MICROBENCH_SMOKE_ITERS=20 -- tick/mobs_mixed_1000
  cargo xtask microbench ab <A> <B> [<filter>] [-p <package>]... [--rounds <n>]
                            [--measure-ms <ms>] [--host <host>]
      A/B comparison of the micro benchmarks (the `[[bench]]` targets on tools/microbench) of
      two revisions (`.`: this checkout with its uncommitted changes). Each revision builds
      (release-fast, all features) in its own worktree target/microbench/a or b whose target
      directory stays warm; -p limits the build to packages, <filter> the benchmarks (substring
      of the name). The benchmarks then run --rounds times per side (default 6), interleaved per
      bench binary (A B, B A, ...), each measuring --measure-ms (default 500). Prints and writes
      target/microbench/runs/<time>/summary.md: per benchmark the medians of both sides, the
      change, the noise (robust spread of a side's rounds) and a verdict (faster/SLOWER when a
      rank test separates the rounds and the change exceeds the noise). --host runs the binaries on
      that machine under its benchmark lock.
  cargo xtask setup [--global]
      Install the git merge driver `hybrid` for the files .gitattributes marks (Cargo.lock,
      golden KEYS.toml, the egg, Cargo.toml, module lists, the rule catalogue): parallel
      additions there merge without conflicts. --global: for all clones of this user.
  cargo xtask regen
      After a merge: rewrite the generated files (the egg, the configuration reference) from
      their sources; cargo updates Cargo.lock on the way.
  cargo xtask clean-stale [--auto] [--dry-run] [--every MIN] [--incremental-hours N]
                          [--incremental-gib N] [--unit-hours N] [--tmp-hours N] [--tmp-gib N]
                          [--output-hours N] [<dir>...]
      Free disk space in cargo target directories: below each <dir> (default this checkout's
      target directory) every profile directory no build holds the lock of loses incremental
      caches not written for N hours (default 2), older incremental sessions, the least recently
      built incremental caches beyond N GiB per profile directory (default 6; the next build of
      such a crate compiles it in full once), build units none of whose files was read for
      N hours (default 48), and split debug info (deps/*.dwo) no artifact of its unit names
      any more. Each <dir> also loses tmp/ entries not written for N hours (default
      6) or beyond N GiB (default 2), and run outputs (parity-*, loadtest*, *-sweep) not written
      for N hours (default 72). Nothing written in the last 30 minutes goes. Safe while other
      builds run. --every repeats it every MIN minutes. --auto: this checkout's target directory
      only, at most every 30 minutes, as a detached low-priority background process that waits
      up to 20 minutes for a gap between builds (result in target/.clean-stale-stamp; still busy:
      the next command tries again); every other xtask command starts it first
      (HYBRID_NO_AUTO_CLEAN=1 turns that off).";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let against_vanilla = matches!(
        args.as_slice(),
        ["golden", "regen" | "bless", ..]
            | ["parity", ..]
            | ["worldgen" | "light", "sweep", ..]
            | ["worldgen", "packs", ..]
    );
    if against_vanilla
        && let Err(e) = require_vanilla_profile(std::env::var("HYBRID_PROFILE").ok().as_deref())
    {
        eprintln!("error: {e}");
        return ExitCode::FAILURE;
    }
    if !matches!(args.as_slice(), ["clean-stale" | "merge-driver", ..]) {
        clean::auto(&repo_root());
    }
    let result = match args.as_slice() {
        ["vanilla", "update", rest @ ..] => vanilla_update(rest),
        ["version", "check"] => version::check(&repo_root()),
        ["version", "update", rest @ ..] => version::update(&repo_root(), rest),
        ["version", "guard", rest @ ..] => version_guard::run(&repo_root(), rest),
        ["vanilla", "export", rest @ ..] => data::export(&repo_root(), rest),
        ["multiversion", "add", rest @ ..] => data::multiversion_add(&repo_root(), rest),
        ["multiversion", "real-clients", rest @ ..] => realclients::run(&repo_root(), rest),
        ["multiversion", "client-parity", rest @ ..] => clientparity::run(&repo_root(), rest),
        ["codegen"] => data::codegen(&repo_root(), false),
        ["codegen", "--check"] => data::codegen(&repo_root(), true),
        ["golden", "check"] => golden::check(&repo_root()),
        ["golden", "regen", rest @ ..] => golden::regen(&repo_root(), rest),
        ["golden", "bless", names @ ..] => golden::bless(&repo_root(), names),
        ["vectors"] => vectors::capture(&repo_root()),
        ["place-tags"] => place_tags::run(&repo_root()),
        ["keys"] => keys::run(&repo_root()),
        ["diagnose", rest @ ..] => devenv::run(
            std::process::Command::new("python3")
                .current_dir(repo_root())
                .arg("scripts/diagnose.py")
                .args(rest),
        ),
        ["parity", "fuzz", rest @ ..] => parity::fuzz(&repo_root(), rest),
        ["parity", "replay", rest @ ..] => parity::replay(&repo_root(), rest),
        ["parity", "kit", out] => parity::kit(&repo_root(), Path::new(out)),
        ["parity", "soak", rest @ ..] => parity::soak(&repo_root(), rest),
        ["parity", "quick"] => parity::quick(&repo_root(), &[]),
        ["parity", "quick", "--", beside @ ..] => parity::quick(&repo_root(), beside),
        ["parity", "worlds", rest @ ..] => parity_worlds::worlds(&repo_root(), rest),
        ["parity", "farms", rest @ ..] => parity_farms::farms(&repo_root(), rest),
        ["parity", "fluids", rest @ ..] => parity_fluids::fluids(&repo_root(), rest),
        ["parity", "coverage", rest @ ..] => coverage::run_coverage(&repo_root(), rest),
        ["roundtrip", rest @ ..] => roundtrip::run_roundtrip(&repo_root(), rest),
        ["robustness", rest @ ..] => robustness::run(&repo_root(), rest),
        ["worldgen", "sweep", rest @ ..] => worldgen::sweep(&repo_root(), rest),
        ["worldgen", "packs", rest @ ..] => worldgen::packs(&repo_root(), rest),
        ["light", "sweep", rest @ ..] => worldgen::light_sweep(&repo_root(), rest),
        ["dev", rest @ ..] => devenv::dev(&repo_root(), rest),
        ["docker", rest @ ..] => docker::run_docker(&repo_root(), rest),
        ["egg", rest @ ..] => egg::run(&repo_root(), rest),
        ["web", rest @ ..] => web::run(&repo_root(), rest),
        ["web-bundle", rest @ ..] => web_bundle::run(&repo_root(), rest),
        ["config-docs", rest @ ..] => configdoc::run(&repo_root(), rest),
        ["loadtest", "weak", rest @ ..] => weak::run(&repo_root(), rest),
        ["loadtest", rest @ ..] => loadtest::run(&repo_root(), rest),
        ["bench", rest @ ..] => bench::run(&repo_root(), rest),
        ["ab", rest @ ..] => ab::run(&repo_root(), rest),
        ["lints", rest @ ..] => lints::run(&repo_root(), rest),
        ["affected", rest @ ..] => affected::run(&repo_root(), rest),
        ["unsafe-count"] => unsafe_count::check(&repo_root()),
        ["platform-check"] => platform_check::check(&repo_root()),
        ["platform-check", "--where", dir] => platform_check::show(&repo_root(), dir),
        ["size", rest @ ..] => size::run(&repo_root(), rest),
        ["idle-cpu", rest @ ..] => idlecpu::run(&repo_root(), rest),
        ["join-stall", rest @ ..] => joinstall::run(&repo_root(), rest),
        ["light-check", rest @ ..] => lightcheck::run(&repo_root(), rest),
        ["callgrind", rest @ ..] => callgrind::run(&repo_root(), rest),
        ["microbench", rest @ ..] => microbench::run(&repo_root(), rest),
        ["setup", rest @ ..] => merge::setup(rest),
        ["regen"] => merge::regen(&repo_root()),
        ["clean-stale", rest @ ..] => clean::run(&repo_root(), rest),
        ["merge-driver", base, ours, theirs, marker, path] => {
            merge::driver(base, ours, theirs, marker, path)
        }
        [_, ..] => match std::env::var_os("HYBRID_XTASK") {
            Some(handler) => devenv::run(
                std::process::Command::new(handler)
                    .current_dir(repo_root())
                    .args(&args),
            ),
            None => Err(USAGE.to_owned()),
        },
        [] => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The guard of the comparisons against Vanilla (golden regen and bless, parity, sweeps): they
/// run on the `vanilla` profile only (#319; the default is `balanced`), so a `HYBRID_PROFILE`
/// with another profile fails them. An empty variable is ignored, like the server does.
fn require_vanilla_profile(value: Option<&str>) -> Result<()> {
    match value.map(str::trim).filter(|v| !v.is_empty()) {
        None => Ok(()),
        Some(name)
            if hybrid_config::Profile::parse(name) == Some(hybrid_config::Profile::Vanilla) =>
        {
            Ok(())
        }
        Some(name) => Err(format!(
            "HYBRID_PROFILE={name}: comparisons against Vanilla run on the \"vanilla\" \
             profile only (#319); unset it or set it to vanilla"
        )),
    }
}

fn vanilla_update(args: &[&str]) -> Result<()> {
    let mut version = None;
    let mut jar = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match *arg {
            "--jar" => jar = Some(PathBuf::from(it.next().ok_or("--jar needs a path")?)),
            v if !v.starts_with('-') && version.is_none() => version = Some(v.to_owned()),
            _ => return Err(USAGE.to_owned()),
        }
    }
    data::update(&repo_root(), version.as_deref(), jar.as_deref())
}

/// The workspace root (the parent of the xtask crate).
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// Cargo's target directory of a checkout: `CARGO_TARGET_DIR` when set, else `<root>/target`.
pub fn target_dir(root: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), |d| root.join(d))
}

/// Reads a file to a string with the path in the error.
pub fn read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Parses a JSON file.
pub fn read_json(path: &Path) -> Result<serde_json::Value> {
    serde_json::from_str(&read(path)?).map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes a file, creating parent directories.
pub fn write(path: &Path, contents: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(path, contents).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod profile_guard_tests {
    #[test]
    fn comparisons_refuse_other_profiles() {
        for ok in [None, Some(""), Some("vanilla"), Some("Vanilla")] {
            assert!(super::require_vanilla_profile(ok).is_ok(), "{ok:?}");
        }
        for bad in ["balanced", "performance", "nonsense"] {
            assert!(super::require_vanilla_profile(Some(bad)).is_err(), "{bad}");
        }
    }
}
