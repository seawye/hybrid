//! `cargo xtask bench`: the benchmark suite. Every scenario runs against Hybrid and the
//! reference servers (Paper, Vanilla; Velocity for the proxy) on the benchmark server
//! configured by `HYBRID_BENCH_HOST` with
//! the same settings (`hybrid-bench props`: seed, normal world, peaceful, view and
//! simulation distance 10, offline mode) and a fresh world per scenario. The load bots
//! (`tools/loadbot`) run on the benchmark server too, as in `cargo xtask loadtest`.
//!
//! Results: `target/bench/<time>/results.json` (full), raw per-server files under
//! /opt/hybrid/bench/suite/<time>/ on the test server, and with `--publish` the summaries in
//! `benchmarks/results/latest.json` and `history.json` plus the generated
//! `benchmarks/README.md` that the documentation reads.
//!
//! Every server runs under the same fixed hardware profile (`hybrid-bench limit`, 4c8g; the
//! weak scenario 1c1g), and every run records the test server's hardware and per server the
//! host load. A hardware change starts a new baseline: runs are only compared within one, and
//! runs on an overloaded host are marked unreliable.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::Result;

mod servers;

use crate::loadtest::{self, Session, Target, bench_cmd, bench_json, round};
use servers::{WORLD_SERVERS, target_of};

mod chunks;
mod first_join;
mod gate;
mod pins;
pub use pins::pin_paper;
mod measure;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use measure::*;
mod publish;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use publish::*;
mod report;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use report::*;
mod setups;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use setups::*;

const RESULTS: &str = "benchmarks/results";
const REMOTE_RESULTS: &str = "/opt/hybrid/bench/suite";
/// History entries kept in `history.json` (one per run).
const HISTORY_MAX: usize = 120;
/// Corner of the build area of the command-built scenarios (x, y, z): high above the terrain.
const AREA: (i32, i32, i32) = (512, 280, 512);
/// The observer bot of the command-built scenarios (the first bot of `tools/loadbot`).
const OBSERVER: &str = "bot00000";
/// Every metric is the result of one run; this is the usual spread between nightly runs.
const NOISE: &str = "±10 %";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Better {
    Lower,
    Higher,
}

type Build = fn(i32, i32, i32) -> Vec<String>;
/// Players, bot movement, and join rate with concurrent logins (`None`: 20 per s, 4).
type Step = (u64, &'static str, Option<(f64, usize)>);
type Cycle = fn(i32, i32, i32, usize) -> Vec<String>;

enum Kind {
    /// Cold start (new world), warm start, idle RSS and CPU.
    Startup,
    /// Starts with one player trying to join from the first moment ([`first_join`]).
    FirstJoin,
    /// Load bots in steps of (players, movement, join rate and concurrent logins).
    Players {
        steps: &'static [Step],
        settle: u64,
        hold: u64,
    },
    /// One observer bot; console commands build a contraption, optional commands repeat
    /// every `period` seconds during the measurement.
    Built {
        setup: Build,
        cycle: Option<(u64, Cycle)>,
    },
    /// World pre-generation of 101 × 101 chunks.
    Pregen,
    /// `save-all flush` after bots flew through new terrain.
    Save,
    /// Hybrid's chunk throughput: pre-generation, teleports and flight over an existing
    /// world ([`chunks`]).
    Chunks,
    /// Small container (a hardware profile of `hybrid-bench limit`); idle RSS, then one bot
    /// through the steps with the movement checks on.
    Weak {
        limits: &'static str,
        steps: &'static [Step],
        settle: u64,
        hold: u64,
    },
}

struct Scenario {
    name: &'static str,
    title: &'static str,
    what: &'static str,
    servers: &'static [&'static str],
    /// Label, unit and direction of the one number per server in the summary.
    headline: (&'static str, &'static str, Better),
    kind: Kind,
}

const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "startup",
        title: "Startup time and idle memory",
        what: "Start with a new world until the server answers a status ping (cold), restart \
               with that world (warm), then RSS and CPU of the empty, ticking server over 30 s.",
        servers: WORLD_SERVERS,
        headline: ("idle RSS", "MiB", Better::Lower),
        kind: Kind::Startup,
    },
    Scenario {
        name: "first-join",
        title: "Start until the first player is in the world",
        what: "One player tries to join from the moment the server's process starts, 5 times with \
               a new world and 5 times after a restart of that world: seconds until the server \
               list entry answers, until the server's own \"Done\" and until the player is in the \
               world with the chunks around it.",
        servers: WORLD_SERVERS,
        headline: ("first player in a new world", "s", Better::Lower),
        kind: Kind::FirstJoin,
    },
    Scenario {
        name: "redstone",
        title: "Redstone: clocks, dust lines and pistons",
        what: "93 observer clocks, each driving a 15-block redstone dust line into a sticky \
               piston that moves a block (1 395 dust, 93 pistons), on a platform at y 280.",
        servers: WORLD_SERVERS,
        headline: ("mean MSPT", "ms", Better::Lower),
        kind: Kind::Built {
            setup: redstone,
            cycle: None,
        },
    },
    Scenario {
        name: "mobs",
        title: "Entity farm: 500 cows in a pen",
        what: "500 cows summoned on a grid in a 64 × 64 glass pen (mob AI, pathfinding, \
               collisions, tracking for one player).",
        servers: WORLD_SERVERS,
        headline: ("mean MSPT", "ms", Better::Lower),
        kind: Kind::Built {
            setup: mobs,
            cycle: None,
        },
    },
    Scenario {
        name: "farm",
        title: "Animal farm: 4 000 animals in a pen",
        what: "4 000 cows, sheep, pigs and chickens (1 000 each) 1.5 blocks apart in a walled \
               96 × 96 grass pen under the observer (mob AI, collisions, breeding age, eggs, \
               tracking for one player).",
        servers: WORLD_SERVERS,
        headline: ("mean MSPT", "ms", Better::Lower),
        kind: Kind::Built {
            setup: farm,
            cycle: None,
        },
    },
    Scenario {
        name: "monsters",
        title: "Monsters: 2 000 hostile mobs hunting villagers",
        what: "Difficulty normal: about 2 000 persistent zombies, skeletons, creepers, spiders \
               and slimes in a dark, closed 96 × 96 stone hall with 36 villagers in glass cells \
               the zombies try to reach (targeting, path finding, collisions, despawn checks).",
        servers: WORLD_SERVERS,
        headline: ("mean MSPT", "ms", Better::Lower),
        kind: Kind::Built {
            setup: monsters,
            cycle: None,
        },
    },
    Scenario {
        name: "cramming",
        title: "Entity cramming: 1 000 pigs in a 1 × 2 pit",
        what: "1 000 pigs summoned into a closed 1 × 2 stone pit three blocks high, the \
               max_entity_cramming game rule 0 so none die (every pig pushes and is pushed by \
               all the others in its box each tick, collisions, tracking for one player).",
        servers: WORLD_SERVERS,
        headline: ("mean MSPT", "ms", Better::Lower),
        kind: Kind::Built {
            setup: cramming,
            cycle: None,
        },
    },
    Scenario {
        name: "villagers",
        title: "Village: 400 villagers with beds and job sites",
        what: "400 villagers on a walled 96 × 96 platform, each with a bed and a job site \
               block next to it, and a bell in the middle (brains, sensors, points of \
               interest, gossip, path finding).",
        servers: WORLD_SERVERS,
        headline: ("mean MSPT", "ms", Better::Lower),
        kind: Kind::Built {
            setup: villagers,
            cycle: None,
        },
    },
    Scenario {
        name: "mobs-far",
        title: "Mobs without players nearby: 4 000 animals in force-loaded chunks",
        what: "The animal farm in force-loaded chunks, with the only player 2 000 blocks away \
               (mob ticks nobody watches: despawn checks, AI, collisions, no tracking).",
        servers: WORLD_SERVERS,
        headline: ("mean MSPT", "ms", Better::Lower),
        kind: Kind::Built {
            setup: mobs_far,
            cycle: None,
        },
    },
    Scenario {
        name: "items",
        title: "Dropped items: 2 000 item entities",
        what: "2 000 cobblestone item entities 1.25 blocks apart (no merging, no despawn, no \
               pickup) on a platform.",
        servers: WORLD_SERVERS,
        headline: ("mean MSPT", "ms", Better::Lower),
        kind: Kind::Built {
            setup: items,
            cycle: None,
        },
    },
    Scenario {
        name: "hoppers",
        title: "Hoppers: 1 024 hoppers moving items in rings",
        what: "256 rings of 4 hoppers that pass a stack of 64 items around forever.",
        servers: WORLD_SERVERS,
        headline: ("mean MSPT", "ms", Better::Lower),
        kind: Kind::Built {
            setup: hoppers,
            cycle: None,
        },
    },
    Scenario {
        name: "smelters",
        title: "Smelters: 256 furnaces fed and emptied by hoppers",
        what: "256 burning furnaces, each with a hopper above that feeds it and a hopper below \
               that moves its results into a shulker box: hoppers that wait at busy blocks.",
        servers: WORLD_SERVERS,
        headline: ("mean MSPT", "ms", Better::Lower),
        kind: Kind::Built {
            setup: smelters,
            cycle: None,
        },
    },
    Scenario {
        name: "tnt",
        title: "TNT: chain explosions",
        what: "A 16 × 10 × 16 block of TNT (2 560) ignited in the air every 20 s, three times.",
        servers: WORLD_SERVERS,
        headline: ("mean MSPT", "ms", Better::Lower),
        kind: Kind::Built {
            setup: no_setup,
            cycle: Some((20, tnt)),
        },
    },
    Scenario {
        name: "fluids",
        title: "Flowing water and lava",
        what: "32 water and 32 lava sources placed on a walled 64 × 64 platform, removed again \
               10 s later, in turns (spreading and drying up).",
        servers: WORLD_SERVERS,
        headline: ("mean MSPT", "ms", Better::Lower),
        kind: Kind::Built {
            setup: fluids_setup,
            cycle: Some((10, fluids)),
        },
    },
    Scenario {
        name: "light",
        title: "Light updates",
        what: "A 32 × 32 × 32 cube filled with glowstone and emptied again every 2 s \
               (32 768 light sources appearing and disappearing, with block updates).",
        servers: WORLD_SERVERS,
        headline: ("mean MSPT", "ms", Better::Lower),
        kind: Kind::Built {
            setup: no_setup,
            cycle: Some((2, light)),
        },
    },
    Scenario {
        name: "save",
        title: "World save",
        what: "20 bots fly at boat speed (72.7 blocks/s) through new terrain for 60 s, stop and \
               wait until every chunk of their view (10) has arrived, then `save-all flush` \
               while they stay online, until the server reports that everything is on disk.",
        servers: WORLD_SERVERS,
        headline: ("save-all flush", "s", Better::Lower),
        kind: Kind::Save,
    },
    Scenario {
        name: "pregen",
        title: "World pre-generation",
        what: "Generate the 101 × 101 chunks (10 201) around 0, 0 on 4 cores (Hybrid also on \
               1 and 2 threads), median of 3 runs. \
               Hybrid: the chunk pipeline benchmark (`chunk_bench`: generation, light, \
               storage, then loading the same chunks from disk). Paper: the Chunky plugin \
               (radius 800, square) in the running server, with as many chunk worker threads \
               as CPUs (`chunk-system.worker-threads`). Hybrid's rule profile does not \
               change chunk generation. Vanilla has no pre-generation command: `tick freeze`, \
               then `forceload add` over the chunks within 48 of 0, 0 until `execute if loaded` \
               passes for all of them (a forced chunk is ready once every chunk within 2 of it \
               is generated: the same 101 × 101 chunks), with its default chunk worker \
               threads.",
        servers: WORLD_SERVERS,
        headline: ("chunks generated per second", "chunks/s", Better::Higher),
        kind: Kind::Pregen,
    },
    Scenario {
        name: "chunks",
        title: "Chunk throughput: pre-generation, teleports, flight over an existing world",
        what: "Hybrid only, measured every night. A fresh world: `/hybrid pregen` of the \
               square of radius 512 blocks around 0, 0 (warm-up), then of the square of radius \
               1 024 blocks around 1 000 000, 1 000 000 (16 641 chunks), once with 1 and once \
               with 4 compute workers: chunks per second from the start until it is finished. \
               Then, after a restart (the area is generated, nothing loaded), one bot teleports \
               (`/tp`) to 9 points of the area 600 blocks apart: from the command until the \
               first chunk of its new view arrived and until all of them did (median). Then 3 \
               times, after a restart each: 5 bots in lanes 416 blocks apart fly 1 664 blocks \
               east through the area at up to 1 000 blocks/s, waiting at every chunk they do \
               not have yet like the game client: chunks received per second until the last \
               one is at its end with its whole view (median of the 3).",
        servers: &["hybrid", "hybrid-paper"],
        headline: (
            "chunks generated per second, 4 workers",
            "chunks/s",
            Better::Higher,
        ),
        kind: Kind::Chunks,
    },
    Scenario {
        name: "weak",
        title: "Weak hardware: 1 core, 1 GiB",
        what: "The server in a cgroup with a CPU quota of one core and a memory limit of \
               1 GiB, like a small Pterodactyl server: idle RSS, then one player walks \
               (sprint speed) and flies (10 blocks/s) straight through new terrain with the \
               movement checks on. Rubber-banding: server teleports of the bot.",
        servers: &["hybrid", "hybrid-paper"],
        headline: ("MSPT max with one moving player", "ms", Better::Lower),
        kind: Kind::Weak {
            limits: "1c1g",
            steps: &[(1, "straight:sprint", None), (1, "straight:10", None)],
            settle: 5,
            hold: 60,
        },
    },
    Scenario {
        name: "proxy",
        title: "Proxy relay",
        what: "Players join through a proxy on 30900 into Hybrid on 30901 (modern \
               forwarding) and walk randomly: cost of the proxy process.",
        servers: &["hybrid-proxy", "velocity"],
        headline: ("proxy CPU at 500 players", "%", Better::Lower),
        kind: Kind::Players {
            steps: &[(100, "random", None), (500, "random", None)],
            settle: 10,
            hold: 50,
        },
    },
    Scenario {
        name: "flight",
        title: "Flying players: chunk delivery",
        what: "Bots fly straight at y 300 in random directions, first 50 at creative flight \
               speed (sprinting, 21.6 blocks/s), then with elytra speed (33.5 blocks/s), then \
               100 at boat speed (72.7 blocks/s): new terrain is \
               generated and sent all the time; the movement check game rule is off on every \
               server. Like the game client, a bot does not move into chunks it has not \
               received: it waits at their edge (speed reached, waiting: share of ticks it \
               waited). Holes: chunks within 2 chunks of a bot that it does not have, sampled \
               every 5 s. Full view: from connecting until every chunk within the view distance \
               (circle) is there. Chunk wait: from a chunk entering a bot's view until it \
               arrived; missed: chunks that left the view again unsent. Server CPU per chunk: \
               CPU time of the server process divided by the chunks the bots received.",
        servers: WORLD_SERVERS,
        headline: ("holes near players at 100 boats", "%", Better::Lower),
        kind: Kind::Players {
            steps: &[
                (50, "straight:21.6", None),
                (50, "straight:elytra", None),
                (100, "straight:boat", None),
            ],
            settle: 10,
            hold: 50,
        },
    },
    Scenario {
        name: "paths",
        title: "How players really move: chunk delivery and wasted work",
        what: "30 bots move like real players, 60 s per pattern, the movement check game rule \
               off: zigzag 45° left and right of a heading every 5 s at elytra speed (33.5 \
               blocks/s); circling 200 blocks around a point at elytra speed (a lap in 38 s: \
               the chunks come round again); back and forth over 600 blocks at boat speed (72.7 \
               blocks/s: the chunks return within seconds); an elytra glide whose heading drifts \
               and whose dives speed it up (13 to 54 blocks/s); `/tp` 3 000 blocks away every \
               15 s (like an ender pearl or a nether portal: the player's view jumps to new \
               terrain; the bots are op for it); standing and looking around; then a mix (a \
               quarter each walk, fly at creative speed, glide and zigzag at boat speed) while \
               30 more players join at 2 per second. Holes, full view, chunk wait and missed as in the flight \
               scenario; hop: from a hop until every chunk within 2 is there. Wasted sends the \
               clients see, in percent of the chunks received: sent twice, gone again within a \
               second of their arrival (sent too late), and out of order (a chunk at least 2 \
               chunks farther than a missing one within 3 of the player). Hybrid also counts \
               its own work for nothing: jobs finished for chunks nobody needed any more and \
               full chunks unloaded without being sent (wasted, in percent of the chunks made \
               full), and chunks loaded again within 10 s of their unload (reloaded). Server \
               CPU per useful chunk: per chunk received that was neither sent twice nor gone \
               within a second.",
        servers: WORLD_SERVERS,
        headline: ("holes near players, worst pattern", "%", Better::Lower),
        kind: Kind::Players {
            steps: &[
                (30, "zigzag:elytra:5", None),
                (30, "circle:elytra:200", None),
                (30, "backforth:boat:600", None),
                (30, "glide", None),
                (30, "hop:3000:15", None),
                (30, "look", None),
                (60, "mix", Some((2.0, 8))),
            ],
            settle: 10,
            hold: 50,
        },
    },
    Scenario {
        name: "spread",
        title: "Players spread out",
        what: "Bots fly to random points within 1 500 blocks of the spawn and stay there: \
               every player has its own chunks.",
        servers: WORLD_SERVERS,
        headline: ("MSPT p95 at 500 players", "ms", Better::Lower),
        kind: Kind::Players {
            steps: &[
                (100, "spread:1500", None),
                (250, "spread:1500", None),
                (500, "spread:1500", None),
            ],
            settle: 30,
            hold: 50,
        },
    },
    Scenario {
        name: "join-storm",
        title: "Join storm",
        what: "1 000 bots join at 20 per second; then 1 000 more connect at once (up to 256 \
               logins at the same time).",
        servers: WORLD_SERVERS,
        headline: ("time until the 1 000 more are in", "s", Better::Lower),
        kind: Kind::Players {
            steps: &[
                (1000, "random", None),
                (2000, "random", Some((1000.0, 256))),
            ],
            settle: 0,
            hold: 10,
        },
    },
    Scenario {
        name: "dense",
        title: "Many players close together",
        what: "Bots walk randomly within 48 blocks of the spawn, 60 s per step (measured over \
               the last 50 s), up to 2 500: the load bots' 2 CPUs of the benchmark machine \
               reach no more (at 3 000 they used 183 %, at 5 000 only about 3 500 got online). A \
               server that stops answering or drops the bots ends its ramp there. A step with \
               fewer than 95 % of the bots online or the bots at 90 % of their CPUs measured the \
               bots, not the server: it is marked invalid and never compared.",
        servers: WORLD_SERVERS,
        headline: (
            "most players with MSPT p95 under 50 ms",
            "players",
            Better::Higher,
        ),
        kind: Kind::Players {
            steps: &[
                (100, "random", None),
                (500, "random", None),
                (1000, "random", None),
                (2000, "random", None),
                (2500, "random", None),
            ],
            settle: 10,
            hold: 50,
        },
    },
];

struct Ctx<'a> {
    host: String,
    root: &'a Path,
    bin_dir: std::path::PathBuf,
    /// Version strings from the status pings.
    versions: BTreeMap<String, String>,
    /// The reference servers' jars (`hybrid-bench jar`): file name, channel, version.
    jars: BTreeMap<String, Value>,
    /// The test server's hardware (`loadtest::hardware`).
    hardware: Value,
    /// The hardware profile of the current server run (`hybrid-bench limit`).
    limits: Value,
    /// The hardware profile of the scenarios (`--limits`, default [`loadtest::LIMITS`]).
    profile: String,
}

/// `cargo xtask bench ...`.
pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    match args {
        ["list"] => {
            for s in SCENARIOS {
                println!("{:<11} {} ({})", s.name, s.title, s.servers.join(", "));
            }
            Ok(())
        }
        ["commands", name] => {
            let scenario = SCENARIOS.iter().find(|s| s.name == *name);
            let Some(Kind::Built { setup, .. }) = scenario.map(|s| &s.kind) else {
                return Err(format!("{name}: not a command-built scenario"));
            };
            let (x, y, z) = AREA;
            println!("tp {OBSERVER} {} {} {}", x + 32, y + 40, z + 32);
            for line in setup(x, y, z) {
                println!("{line}");
            }
            Ok(())
        }
        ["report"] => report(root),
        ["publish", source] => publish(root, source),
        ["gate", rest @ ..] => gate::gate(root, rest),
        ["pins", rest @ ..] => pins::pins(root, rest),
        ["locks"] => {
            loadtest::lock_overview();
            Ok(())
        }
        _ => suite(root, args),
    }
}

fn checkout_revision(root: &Path) -> Result<(String, String, bool)> {
    let commit = loadtest::git(root, &["rev-parse", "--short=12", "HEAD"])?;
    let code_commit = loadtest::git(
        root,
        &[
            "log",
            "-1",
            "--format=%h",
            "--abbrev=12",
            "HEAD",
            "--",
            ".",
            ":(exclude)benchmarks",
        ],
    )?;
    let dirty = !loadtest::git(
        root,
        &[
            "status",
            "--porcelain",
            "--untracked-files=no",
            "--",
            ".",
            ":(exclude)benchmarks",
        ],
    )?
    .is_empty();
    Ok((commit, code_commit, dirty))
}

fn probe_references(ctx: &mut Ctx, scenarios: &[&Scenario]) -> Result<()> {
    check_references(ctx, &["paper", "vanilla"])?;
    prepare(ctx, scenarios, true)?;
    let ping = measure::fresh_start(ctx, "velocity", loadtest::Target::Velocity, None);
    let proxy = bench_cmd(&ctx.host, &["stop", "velocity"]);
    let backend = bench_cmd(&ctx.host, &["stop", "hybrid"]);
    println!("Velocity: {}", ping?);
    proxy?;
    backend?;
    Ok(())
}

fn suite(root: &Path, args: &[&str]) -> Result<()> {
    let probe = args == ["probe"];
    let args: &[&str] = if probe { &["proxy"] } else { args };
    let mut names = Vec::new();
    let mut only_servers: Option<Vec<String>> = None;
    let mut publish = false;
    let mut deploy = true;
    let mut repeat = 1;
    let mut profile = loadtest::LIMITS.to_owned();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match *arg {
            "--servers" => {
                only_servers = Some(
                    it.next()
                        .ok_or("--servers needs a value")?
                        .split(',')
                        .map(str::to_owned)
                        .collect(),
                );
            }
            "--publish" => publish = true,
            "--no-deploy" => deploy = false,
            "--repeat" => {
                repeat = it
                    .next()
                    .and_then(|n| n.parse::<usize>().ok())
                    .filter(|n| *n >= 1)
                    .ok_or("--repeat needs a number of runs (1 or more)")?;
            }
            "--limits" => (*it.next().ok_or("--limits needs a value")?).clone_into(&mut profile),
            "all" => names.extend(SCENARIOS.iter().map(|s| s.name)),
            name if SCENARIOS.iter().any(|s| s.name == name) => names.push(name),
            _ => return Err(crate::USAGE.to_owned()),
        }
    }
    if names.is_empty() {
        return Err(crate::USAGE.to_owned());
    }
    let scenarios: Vec<&Scenario> = SCENARIOS
        .iter()
        .filter(|s| names.contains(&s.name))
        .collect();

    let (commit, code_commit, dirty) = checkout_revision(root)?;
    if publish && profile != loadtest::LIMITS {
        return Err(format!(
            "--publish keeps the fixed profile {}: results under --limits are experiments",
            loadtest::LIMITS
        ));
    }
    if publish && dirty {
        return Err("--publish needs a checkout without local changes".into());
    }
    let stamp = loadtest::command_output(Command::new("date").args(["-u", "+%Y%m%dT%H%M%SZ"]))?;
    let mut ctx = Ctx {
        host: loadtest::bench_host()?,
        root,
        bin_dir: crate::target_dir(root).join("release-fast"),
        versions: BTreeMap::new(),
        jars: BTreeMap::new(),
        hardware: Value::Null,
        limits: Value::Null,
        profile,
    };
    let _lock = loadtest::Lock::take(&ctx.host, &format!("xtask bench from {}", root.display()))?;
    ctx.hardware = loadtest::hardware(&ctx.host)?;
    println!(
        "hardware: {}",
        ctx.hardware["baseline"].as_str().unwrap_or("?")
    );
    if probe {
        return probe_references(&mut ctx, &scenarios);
    }
    check_references(&mut ctx, &measured(&scenarios, only_servers.as_deref()))?;
    prepare(&ctx, &scenarios, deploy)?;

    let record = !dirty && std::env::var_os("HYBRID_DIAGNOSE").is_none();
    let out_dir = root.join("target/bench").join(&stamp);
    let mut results = Map::new();
    for scenario in &scenarios {
        let mut per_server = Map::new();
        let (run, skipped) = servers::select(
            scenario.name,
            scenario.servers,
            !matches!(scenario.kind, Kind::Pregen),
            only_servers.as_deref(),
        );
        for line in skipped {
            println!("{line}");
        }
        for server in run {
            println!("== {} on {}", scenario.name, server);
            let result = measure(&mut ctx, scenario, server, repeat);
            if record {
                let _ = loadtest::store(
                    &ctx.host,
                    &result,
                    &format!("{REMOTE_RESULTS}/{stamp}/{}-{server}.json", scenario.name),
                );
            }
            per_server.insert(server.to_owned(), result);
        }
        results.insert(
            scenario.name.to_owned(),
            scenario_entry(scenario, &stamp, &json!(code_commit), &per_server),
        );
    }
    let run = json!({
        "suite": 1,
        "date": stamp,
        "commit": commit,
        "code_commit": code_commit,
        "dirty": dirty,
        "hardware": ctx.hardware,
        "environment": environment(&ctx),
        "scenarios": results,
    });
    let text = serde_json::to_string_pretty(&run).map_err(|e| e.to_string())?;
    crate::write(&out_dir.join("results.json"), &text)?;
    if record {
        // The whole run next to the raw files: `bench publish <time>` reads it from there.
        let _ = loadtest::store(
            &ctx.host,
            &run,
            &format!("{REMOTE_RESULTS}/{stamp}/run.json"),
        );
    }
    println!("wrote {}", out_dir.join("results.json").display());
    if publish {
        publish_results(root, &run)?;
    }
    Ok(())
}

/// Every server the run measures in one of its scenarios.
fn measured(scenarios: &[&Scenario], only: Option<&[String]>) -> Vec<&'static str> {
    let mut all = Vec::new();
    for scenario in scenarios {
        let profiles = !matches!(scenario.kind, Kind::Pregen);
        for server in servers::select(scenario.name, scenario.servers, profiles, only).0 {
            if !all.contains(&server) {
                all.push(server);
            }
        }
    }
    all
}

fn built(
    ctx: &mut Ctx,
    server: &str,
    target: Target,
    setup: Build,
    cycle: Option<(u64, Cycle)>,
) -> Result<Value> {
    const HOLD: u64 = 60;
    let (x, y, z) = AREA;
    fresh_start(ctx, server, target, target_of(server)?.1)?;
    let o = options(&[(1, "still", None)], 0, 0);
    let mut session = Session::open(&ctx.host, target, &o, &["--movement", "still"])?;
    let result = (|| -> Result<Value> {
        session.bot("target 1")?;
        if !session.wait_online(1)? {
            return Err("the observer bot could not join".into());
        }
        let tp = commands(
            &ctx.host,
            target,
            &[format!("tp {OBSERVER} {} {} {}", x + 32, y + 40, z + 32)],
        )?;
        if tp["failed"].as_u64() != Some(0) {
            return Ok(unsupported(&tp));
        }
        // Terrain below the area is generated for the observer.
        std::thread::sleep(Duration::from_secs(20));
        let build = setup(x, y, z);
        let mut sent = build.len();
        if !build.is_empty() {
            let r = commands(&ctx.host, target, &build)?;
            if r["failed"].as_u64() != Some(0) {
                return Ok(unsupported(&r));
            }
        }
        std::thread::sleep(Duration::from_secs(10));
        let from = session.now();
        match cycle {
            Some((period, cycle)) => {
                for i in 0..(HOLD / period) as usize {
                    let lines = cycle(x, y, z, i);
                    sent += lines.len();
                    let r = commands(&ctx.host, target, &lines)?;
                    if r["failed"].as_u64() != Some(0) {
                        return Ok(unsupported(&r));
                    }
                    let next = from + ((i + 1) as u64 * period) as f64;
                    std::thread::sleep(Duration::from_secs_f64((next - session.now()).max(0.0)));
                }
            }
            None => std::thread::sleep(Duration::from_secs(HOLD)),
        }
        let to = session.now();
        let w = session.window(1, from, from, to)?;
        Ok(json!({
            "commands": sent,
            "mspt": w["mspt"],
            "rss_mib": w["server"]["rss_mib"],
            "cpu_percent": w["server"]["cpu_percent"],
            "observer_online": w["players"],
        }))
    })();
    session.close();
    let mut result = result?;
    if result["observer_online"].as_u64() == Some(0) {
        result["status"] = json!("failed");
        result["note"] = json!("the observer bot was disconnected");
    }
    Ok(result)
}

fn unsupported(reply: &Value) -> Value {
    let error = reply["errors"][0].as_str().unwrap_or("command failed");
    json!({
        "status": "unsupported",
        "note": format!("command not supported: {}", first_line(error)),
    })
}

/// Longest wait for the servers to send every chunk around the bots that stopped flying.
const SAVE_SETTLE_MAX: Duration = Duration::from_secs(300);

/// `save-all flush` of the same work on every server: the bots fly through new terrain, stop,
/// and stay online until each has every chunk of its view; only then the save runs, while they
/// are still there. A save right after the flight would also wait for the terrain a server is
/// still generating (with Paper's one chunk worker on 4 CPUs over 10 s of it), and chunks the
/// server unloads during the save would be written beside it.
fn save(ctx: &mut Ctx, server: &str, target: Target) -> Result<Value> {
    fresh_start(ctx, server, target, target_of(server)?.1)?;
    let o = options(&[(20, "straight:boat", None)], 0, 0);
    let mut session = Session::open(&ctx.host, target, &o, &["--movement", "straight:boat"])?;
    let result = (|| -> Result<Value> {
        session.bot("target 20")?;
        session.wait_online(20)?;
        let from = session.now();
        std::thread::sleep(Duration::from_secs(60));
        let flown = session.window(20, from, from, session.now())?;
        session.bot("movement still")?;
        let stopped = session.now();
        let settled = whole_view(&session, stopped)?;
        let regex = match target {
            Target::Paper | Target::Vanilla => "-",
            // Hybrid logs the translation key of console messages.
            _ => "Saved the game|commands.save.success",
        };
        let before = bench_json(&ctx.host, &["chunks", target.name()])?;
        let saved = bench_json(
            &ctx.host,
            &["timed", target.name(), "600", regex, "save-all", "flush"],
        )?;
        let after = bench_json(&ctx.host, &["chunks", target.name()])?;
        let online = session
            .data
            .lock()
            .map_err(|_| "poisoned")?
            .bots
            .last()
            .map_or(0, |(_, r)| r["online"].as_u64().unwrap_or(0));
        let written = match (before["chunks"].as_u64(), after["chunks"].as_u64()) {
            (Some(b), Some(a)) => Some(a.saturating_sub(b)),
            _ => None,
        };
        let per_s = match (written, saved["seconds"].as_f64()) {
            (Some(c), Some(s)) if s > 0.0 => round(Some(c as f64 / s)),
            _ => Value::Null,
        };
        let mut r = json!({
            "save_s": saved["seconds"],
            "chunks_written": written,
            "chunks_written_per_save_s": per_s,
            "chunks_on_disk": after["chunks"],
            "settle_s": settled.map(|s| (s * 10.0).round() / 10.0),
            "flight_chunks_per_s": flown["bots"]["chunks_per_s"],
            "flight_mspt_p95": flown["mspt"]["p95"],
        });
        if settled.is_none() {
            r["status"] = json!("failed");
            r["note"] = json!(format!(
                "the bots did not get their whole view within {} s of stopping",
                SAVE_SETTLE_MAX.as_secs()
            ));
        } else if online < 20 {
            r["status"] = json!("failed");
            r["note"] = json!(format!("only {online} of 20 bots stayed online"));
        }
        Ok(r)
    })();
    session.close();
    result
}

/// Seconds from `since` until a loadbot report shows that no bot missed a chunk of its view
/// through a whole probe interval (`view_missing` unchanged while `view_checked` grew), or
/// `None` after [`SAVE_SETTLE_MAX`].
fn whole_view(session: &Session, since: f64) -> Result<Option<f64>> {
    // Longer than the loadbot's probe interval (5 s): every bot probed in between.
    const SPAN: f64 = 6.0;
    let count = |r: &Value, key: &str| r[key].as_u64().unwrap_or(0);
    while session.now() - since < SAVE_SETTLE_MAX.as_secs_f64() {
        std::thread::sleep(Duration::from_secs(1));
        let d = session.data.lock().map_err(|_| "poisoned")?;
        let Some((t1, last)) = d.bots.last() else {
            continue;
        };
        let earlier = d
            .bots
            .iter()
            .rev()
            .find(|(t, _)| *t >= since && *t <= t1 - SPAN);
        if let Some((_, first)) = earlier
            && count(last, "view_checked") > count(first, "view_checked")
            && count(last, "view_missing") == count(first, "view_missing")
        {
            return Ok(Some(t1 - since));
        }
    }
    Ok(None)
}

fn pregen(ctx: &mut Ctx, target: Target) -> Result<Value> {
    const RADIUS: u32 = 50;
    const REPS: usize = 3;
    let chunks = f64::from((2 * RADIUS + 1).pow(2));
    match target {
        Target::Hybrid => {
            // `hybrid-bench pregen` runs chunk_bench under this profile.
            ctx.limits = bench_json(&ctx.host, &["profile", &ctx.profile])?;
            let mut scaling = Map::new();
            let mut lines: Vec<Value> = Vec::new();
            for threads in ["1", "2", "4"] {
                let out = bench_cmd(
                    &ctx.host,
                    &["pregen", &RADIUS.to_string(), threads, &REPS.to_string()],
                )?;
                lines = out
                    .lines()
                    .filter_map(|l| serde_json::from_str(l).ok())
                    .collect();
                let rate = median(
                    lines
                        .iter()
                        .filter(|l| l["phase"] == "generate")
                        .filter_map(|l| l["full_per_s"].as_f64())
                        .collect(),
                );
                scaling.insert(threads.to_owned(), round(rate));
            }
            // The 4-thread runs (the last ones) give the headline.
            let phase = |name: &str, key: &str| -> Vec<f64> {
                lines
                    .iter()
                    .filter(|l| l["phase"] == name)
                    .filter_map(|l| l[key].as_f64())
                    .collect()
            };
            let cpu: Vec<f64> = phase("generate", "process_cpu_ms")
                .iter()
                .map(|ms| ms / chunks)
                .collect();
            Ok(json!({
                "method": "chunk_bench --radius 50 --threads 4 --pump --load",
                "chunks_per_s_by_threads": scaling,
                "runs": phase("generate", "full_per_s").len(),
                "chunks_per_s": round(median(phase("generate", "full_per_s"))),
                "first_chunk_ms": round(median(phase("generate", "first_ms"))),
                "cpu_ms_per_chunk": round(median(cpu)),
                "peak_rss_mib": round(median(phase("generate", "peak_rss_mib"))),
                "load_chunks_per_s": round(median(phase("load", "full_per_s"))),
            }))
        }
        Target::Paper => {
            let mut rates = Vec::new();
            let mut cpu = Vec::new();
            let mut last_error = None;
            let mut threads = String::new();
            for _ in 0..REPS {
                let profile = ctx.profile.clone();
                reset(ctx, "paper", &profile)?;
                // As many chunk workers as the profile has CPUs, like Hybrid's 4 threads
                // (Paper's default is 1 worker on 4 CPUs).
                threads = ctx.limits["cpus"].as_u64().unwrap_or(4).to_string();
                bench_cmd(&ctx.host, &["chunky", "on", &threads])?;
                let run = (|| -> Result<(f64, f64)> {
                    let started = measure::start(ctx, target, None)?;
                    if let Some(v) = started["version"].as_str() {
                        ctx.versions.insert("paper".into(), v.to_owned());
                    }
                    let r = commands(
                        &ctx.host,
                        target,
                        &[
                            "chunky center 0 0".to_owned(),
                            format!("chunky radius {}", RADIUS * 16),
                            "chunky shape square".to_owned(),
                        ],
                    )?;
                    if r["failed"].as_u64() != Some(0) {
                        return Err(format!("chunky: {}", r["errors"]));
                    }
                    let cpu0 = bench_json(&ctx.host, &["cpu", "paper"])?["cpu_s"]
                        .as_f64()
                        .unwrap_or(0.0);
                    let t = bench_json(
                        &ctx.host,
                        &["timed", "paper", "1800", "Task finished", "chunky", "start"],
                    )?;
                    let cpu1 = bench_json(&ctx.host, &["cpu", "paper"])?["cpu_s"]
                        .as_f64()
                        .unwrap_or(0.0);
                    let seconds = t["seconds"].as_f64().ok_or("no time")?;
                    Ok((chunks / seconds, (cpu1 - cpu0) * 1000.0 / chunks))
                })();
                let _ = bench_cmd(&ctx.host, &["stop", "paper"]);
                bench_cmd(&ctx.host, &["chunky", "off"])?;
                match run {
                    Ok((rate, ms)) => {
                        rates.push(rate);
                        cpu.push(ms);
                    }
                    Err(e) => last_error = Some(e),
                }
            }
            if rates.is_empty() {
                return Err(last_error.unwrap_or_default());
            }
            Ok(json!({
                "method": format!(
                    "Chunky 1.5.66: chunky radius 800, shape square, start; \
                     chunk-system worker-threads {threads}"
                ),
                "runs": rates.len(),
                "chunks_per_s": round(median(rates)),
                "cpu_ms_per_chunk": round(median(cpu)),
            }))
        }
        Target::Vanilla => pregen_forceload(ctx, target, RADIUS, REPS),
        _ => Ok(json!({
            "status": "unsupported",
            "note": "no pre-generation tool",
        })),
    }
}

/// [`pregen`] with Vanilla commands only (`hybrid-bench forceload`): `tick freeze`, then
/// `forceload add` until `execute if loaded` passes everywhere. Runs on Paper too, to compare
/// the method with Chunky.
fn pregen_forceload(ctx: &mut Ctx, target: Target, radius: u32, reps: usize) -> Result<Value> {
    let name = target.name();
    let mut rates = Vec::new();
    let mut cpu = Vec::new();
    let mut last_error = None;
    for _ in 0..reps {
        let profile = ctx.profile.clone();
        reset(ctx, name, &profile)?;
        let run = (|| -> Result<(f64, f64)> {
            let started = measure::start(ctx, target, None)?;
            if let Some(v) = started["version"].as_str() {
                ctx.versions.insert(name.into(), v.to_owned());
            }
            let cpu_s = || -> Result<f64> {
                Ok(bench_json(&ctx.host, &["cpu", name])?["cpu_s"]
                    .as_f64()
                    .unwrap_or(0.0))
            };
            let cpu0 = cpu_s()?;
            let r = bench_json(&ctx.host, &["forceload", name, &radius.to_string(), "1800"])?;
            let cpu1 = cpu_s()?;
            let chunks = r["chunks"].as_f64().ok_or("no chunk count")?;
            let seconds = r["seconds"].as_f64().ok_or("no time")?;
            Ok((chunks / seconds, (cpu1 - cpu0) * 1000.0 / chunks))
        })();
        let _ = bench_cmd(&ctx.host, &["stop", name]);
        match run {
            Ok((rate, ms)) => {
                rates.push(rate);
                cpu.push(ms);
            }
            Err(e) => last_error = Some(e),
        }
    }
    if rates.is_empty() {
        return Err(last_error.unwrap_or_default());
    }
    Ok(json!({
        "method": format!(
            "tick freeze; forceload add over the chunks within {} of 0, 0 (in 16 x 16 pieces) \
             until execute if loaded passes for all; default chunk worker threads",
            radius - 2
        ),
        "runs": rates.len(),
        "chunks_per_s": round(median(rates)),
        "cpu_ms_per_chunk": round(median(cpu)),
    }))
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied()
}

/// A storm measures the time to finish both waves. A timeout followed by a full hold
/// window, or a saturated generator during either wave, cannot give that time.
fn storm_invalid(r: &Value, cpus: Option<f64>) -> Option<String> {
    let Some(cpus) = r["bot_cpus"].as_f64().or(cpus).filter(|n| *n > 0.0) else {
        return Some("unknown load bot CPU count".into());
    };
    let steps = r["steps"].as_array().map_or(&[][..], Vec::as_slice);
    for target in [1000, 2000] {
        let Some(step) = steps.iter().find(|s| s["target"] == target) else {
            return Some(format!("missing wave at {target} players"));
        };
        if step["ramp_complete"] == false {
            return Some(format!("ramp stopped before {target} bots joined"));
        }
        if step["players"] != target {
            return Some(format!(
                "wave incomplete ({} of {target} online)",
                step["players"]
            ));
        }
        if let Some(why) = loadtest::step_invalid(step, Some(cpus)) {
            return Some(why);
        }
        let Some(used) = step["ramp_bots_cpu_percent"].as_f64() else {
            return Some("no load bot CPU measurement during the ramp".into());
        };
        if used >= loadtest::BOTS_SATURATED_PERCENT * cpus {
            return Some(format!("the ramp used {used:.0} % of {cpus} bot CPUs"));
        }
    }
    None
}

/// The summary number of a scenario result.
fn headline(scenario: &Scenario, r: &Value) -> Value {
    if r["status"] == "unsupported" || r["status"] == "error" {
        return Value::Null;
    }
    let step = |players: u64| -> Option<&Value> {
        r["steps"]
            .as_array()?
            .iter()
            .find(|s| s["target"].as_u64() == Some(players))
            .filter(|s| s["players"].as_u64().unwrap_or(0) * 100 >= players * 95)
    };
    match scenario.name {
        "startup" => r["idle_rss_mib"].clone(),
        "first-join" => r["new_world"]["in_world_s"]["median"].clone(),
        "save" => r["save_s"].clone(),
        "weak" => r["max_mspt"].clone(),
        "pregen" => r["chunks_per_s"].clone(),
        "chunks" => r["pregen_chunks_per_s_4"].clone(),
        "proxy" => step(500).map_or(Value::Null, |s| s["cpu_percent"].clone()),
        "flight" => step(100).map_or(Value::Null, |s| s["near_missing_percent"].clone()),
        "paths" => r["steps"]
            .as_array()
            .and_then(|steps| {
                steps
                    .iter()
                    .filter_map(|s| s["near_missing_percent"].as_f64())
                    .reduce(f64::max)
            })
            .map_or(Value::Null, |v| json!(v)),
        "spread" => step(500).map_or(Value::Null, |s| s["mspt"]["p95"].clone()),
        "join-storm" if storm_invalid(r, None).is_some() => Value::Null,
        "join-storm" => step(2000).map_or(Value::Null, |s| s["ramp_s"].clone()),
        "dense" => {
            let has_mspt = r["steps"]
                .as_array()
                .is_some_and(|s| s.iter().any(|s| s["mspt"]["p95"].is_number()));
            if has_mspt {
                r["max_players_under_50ms"].clone()
            } else {
                Value::Null
            }
        }
        _ => r["mspt"]["mean"].clone(),
    }
}

fn java_heap(profile: &str) -> &'static str {
    if profile == "1c1g" {
        "-Xms256M -Xmx640M"
    } else {
        "-Xms1G -Xmx6G"
    }
}

fn environment(ctx: &Ctx) -> Value {
    let heap = java_heap(&ctx.profile);
    let hw = &ctx.hardware;
    let host = if hw.is_object() {
        format!(
            "benchmark server: {} CPUs ({}) of an {}, {} GiB RAM, Linux {} ({}) on a host with {} \
             CPUs and {} GiB; nothing else runs on it during runs",
            hw["cpus"],
            hw["cpu_list"].as_str().unwrap_or("?"),
            hw["cpu_model"].as_str().unwrap_or("?"),
            (hw["mem_mib"].as_f64().unwrap_or(0.0) / 1024.0).round(),
            hw["kernel"].as_str().unwrap_or("?"),
            hw["virtualisation"].as_str().unwrap_or("?"),
            hw["host_cpus"],
            (hw["host_mem_mib"].as_f64().unwrap_or(0.0) / 1024.0).round(),
        )
    } else {
        "test server: not recorded (runs before the hardware was recorded: 4 cores of an AMD \
         Ryzen 9 5950X, 10 GiB RAM, no fixed limits)"
            .to_owned()
    };
    let mut env = json!({
        "host": host,
        "limits": "every server (and the proxy's backend) runs in a cgroup pinned to the first 4 CPUs of the test server with a CPU quota of 400 % and 8 GiB memory, no swap (profile 4c8g; the weak scenario: 1 CPU, 1 GiB), so numbers stay comparable when the test server gets more cores or RAM",
        "load": "host load per CPU during each server's run (mean of the 1-minute load averages at its start and end and the 5-minute one at its end); above 1 the run is marked unreliable (⚠) and not used as the base of comparisons",
        "bots": format!(
            "tools/loadbot{} (offline mode, no encryption)",
            if hw["bots"]["same_machine"] == true {
                format!(
                    " on the same machine over 127.0.0.1, on {} CPUs ({}) the server's profile leaves free",
                    hw["bots"]["cpus"],
                    hw["bots"]["cpu_list"].as_str().unwrap_or("?")
                )
            } else {
                hw["bots"]["cpus"]
                    .as_u64()
                    .map(|n| format!(" on a separate machine in the same LAN, {n} CPUs ({} in the host's numbering)", hw["bots"]["cpu_list"].as_str().unwrap_or("?")))
                    .unwrap_or_default()
            }
        ),
        "settings": "seed -578941029922802438, normal world, peaceful, view distance 10, simulation distance 10, offline mode, pause-when-empty off, a new world per scenario",
        "servers": {
            "hybrid": format!("Hybrid dev {}, release-fast build, rule profile vanilla (game behaviour like Vanilla)", ctx.versions.get("hybrid").map_or("", String::as_str)),
            "hybrid-paper": "the same Hybrid build with the rule profile balanced (faster than Vanilla without changes players notice: activation range, spawning and the like)",
            "paper": format!("{}, default configuration (Paper's own optimisations on), Java 25, {heap}", paper_build(ctx)),
            "vanilla": format!("Mojang's server.jar {}, Java 25, {heap}", ctx.jars.get("vanilla").and_then(|j| j["version"].as_str()).or_else(|| ctx.versions.get("vanilla").map(String::as_str)).unwrap_or("(version not recorded)")),
            "velocity": "Velocity 4.4.1 build 1, Java 25, -Xms512M -Xmx2G, modern forwarding",
            "hybrid-proxy": "hybrid-proxy from the same commit, modern forwarding",
        },
        "reference_jars": ctx.jars,
        "mspt": "Hybrid: every tick (tick log). Paper and Vanilla: `/tick query` every 5 s (P50/P95/P99/mean of the last 100 ticks), averaged over the window; max is the highest P99 window.",
        "noise": NOISE,
    });
    if ctx.profile == "1c1g" {
        env["series"] = json!("1c1g-java-640m");
        env["limits"] = json!(
            "1c1g, Java heap series starting at 256 MiB and capped at 640 MiB: one CPU, 100 % quota, 1 GiB total memory per server, no swap"
        );
    }
    env
}

/// Paper's exact build as measured: version, build number, release channel and jar.
fn paper_build(ctx: &Ctx) -> String {
    let Some(jar) = ctx.jars.get("paper") else {
        return format!(
            "{} (build not recorded)",
            ctx.versions.get("paper").map_or("PaperMC", String::as_str)
        );
    };
    let name = jar["jar"].as_str().unwrap_or("?");
    let version = jar["version"].as_str().unwrap_or("?");
    let build = name
        .strip_suffix(".jar")
        .and_then(|n| n.rsplit_once('-'))
        .map_or("?", |(_, b)| b);
    let channel = jar["channel"]
        .as_str()
        .map(|c| format!(", {c} build"))
        .unwrap_or_default();
    format!("PaperMC {version} build {build} ({name}{channel})")
}

/// Sends console commands; returns `{sent, failed, errors}`.
pub(crate) fn commands(host: &str, target: Target, lines: &[String]) -> Result<Value> {
    let mut child = Command::new("ssh")
        .args([host, "hybrid-bench", "cmds", target.name()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("ssh: {e}"))?;
    {
        let mut stdin = child.stdin.take().ok_or("no ssh input")?;
        for line in lines {
            writeln!(stdin, "{line}").map_err(|e| format!("ssh: {e}"))?;
        }
    }
    let out = child.wait_with_output().map_err(|e| format!("ssh: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let v: Value = serde_json::from_str(text.trim()).map_err(|e| format!("cmds: {e}: {text}"))?;
    if out.status.code() == Some(3) {
        return Ok(json!({ "sent": 0, "failed": 1, "errors": ["the server has no console"] }));
    }
    Ok(v)
}

fn first_line(s: &str) -> String {
    let line = s.lines().find(|l| !l.trim().is_empty()).unwrap_or(s);
    line.chars().take(200).collect()
}

fn protocol(root: &Path) -> Result<i64> {
    let text = crate::read(&root.join("data/vanilla/version.toml"))?;
    text.lines()
        .find_map(|l| l.strip_prefix("protocol = "))
        .and_then(|v| v.trim().parse().ok())
        .ok_or_else(|| "no protocol in data/vanilla/version.toml".to_owned())
}

// --- Scenario builds (Vanilla command syntax; the area corner is x, y, z) ---
