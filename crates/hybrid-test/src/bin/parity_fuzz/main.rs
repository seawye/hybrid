//! Random parity scenarios against Vanilla (#132); started by `cargo xtask parity fuzz`, which
//! compiles the Java recorder and passes its class path.
//!
//! Each round generates scenarios from consecutive seeds ([`hybrid_test::fuzz::generate`]),
//! records them in Vanilla (the recorder on the pinned jar, several JVMs in parallel), runs
//! them in Hybrid and compares the traces tick by tick. A divergence is shrunk: smaller
//! variants are recorded and run again, and the smallest one that still shows the same
//! divergence is written to `<out>/found/<name>.json`, ready to go into
//! `crates/hybrid-test/scenarios/`. `<out>/summary.md` lists what was found.
//!
//! ```text
//! parity-fuzz --java <java> --agent <agent.jar> --classpath <cp> --work-dir <dir> --out <dir>
//!             [--seed N] [--count N] [--minutes N] [--jobs N] [--heap SIZE] [--shrink-rounds N]
//!             [--replay <scenario.json>...] [--session <recording dir>... [--ticks N]]
//!             [--coverage <coverage.json>] [--fluids <sites.json>|synthetic]
//!             [--profiles vanilla,paper,performance] [--vanilla-cache <dir>]
//!             [--generate <family>... [--shard k/n]] [--progress <file>] [--determinism N]
//! ```
//!
//! `--generate` writes the scenarios of a generated family ([`hybrid_test::generate`]:
//! `blocks`, `items`, `mobs`, `vehicles`, `redstone`, and the game systems `recipes`, `menus`, `loot`,
//! `advancements`, `scoreboard`; `--shard k/n` a part of each) to `<out>/generated/` and compares them like
//! `--replay` ones; `--replay` also takes a folder (its `*.json`). Vanilla rejecting a
//! generated scenario fails the run like a side that does not run: its generator is broken.
//!
//! `--determinism N` only records the `--replay` and `--generate` scenarios, on one recorder
//! and on N at once, and requires the same traces (see [`determinism`]).
//!
//! `--jobs` is the number of recorder JVMs and of the scenarios Hybrid runs at once; `--heap`
//! is each recorder's `-Xmx` (default 1536m). The recorders stay up while Hybrid runs, so
//! both are bounded: on the 6 GiB nightly host a JVM per core next to a Hybrid world per core
//! ran out of memory (#347).
//!
//! `--fluids` generates fluid scenarios instead (#372, [`hybrid_test::fluid_fuzz`]): on the
//! prepared sites of `sites.json` (written by `cargo xtask parity fluids`) and the synthetic
//! ones, `--ticks` long (default 300), named `fluid_<seed>`. `--profiles` (default `vanilla`;
//! with `--fluids` all three) runs Hybrid in each profile against the Vanilla recording;
//! a divergence of another profile has the signature `[<profile>] ...`. A fresh site
//! (`world.generated`) whose chunks Vanilla generates differently from run to run (#388) is
//! recorded again, up to five times (no more once the first three agree), until Hybrid
//! equals one recording exactly (#406). The names of the scenarios that equal Vanilla in every
//! profile go to `<out>/equal.txt`.
//!
//! A scenario with `"expect"` ([`hybrid_test::expect`]) is first checked on Vanilla's
//! trace: a build that does not do what it expects there is not compared and fails the run
//! (a broken test, not a Hybrid bug). `<out>/function.txt` has a line per such scenario:
//! whether it works in Vanilla and what the run showed; a divergence also says whether the
//! build works in Hybrid.
//!
//! `--coverage` weights the generated scenarios towards the behaviours, mobs, items and blocks
//! whose Vanilla code the parity scenarios exercise least (`cargo xtask parity coverage`, #257).
//!
//! `--session` replays a recorded server session (`cargo xtask parity replay`, #152): the
//! recording becomes a scenario on its world snapshot ([`hybrid_test::session`]), written
//! to `<out>/sessions/<name>.json`, then compared and shrunk like a random one. `--ticks`
//! replays only the first ticks of a long session.
//!
//! `--segments` (#392) replays a recording with checkpoints as segments, one from each
//! checkpoint to the next, all in one batch ([`hybrid_test::session::segment`]); ticks in
//! the results count from the session's start. `--resyncs N` (default 0): after a segment's
//! first divergence at tick t, Vanilla records it again up to t and saves its state there, and
//! the rest of the segment replays from that state in both (up to N times per segment); what
//! diverges after a resync says so. One JSON line per replayed scenario goes to
//! `<out>/sessions.jsonl` (`session`, `scenario`, `segment`, `start`, `end`, `resyncs`,
//! `result`: equal, diverges, vanilla-error, hybrid-error, bedrock-only, not-comparable
//! (it starts at an untracked change) or version-mismatch (recorded under another Minecraft
//! version without a registered adapter, [`hybrid_test::recorded_version`]; not replayed,
//! the run fails), `divergence_tick`, `signature`, `text`, `diff`: the first
//! lines of the divergence, `bedrock_players`, `not_comparable`: the ticks it leaves out from
//! an untracked change on, see [`hybrid_test::session::NotComparable::json`], or null).
//! `--progress <file>` makes a long replay resumable: the `sessions.jsonl` lines so far go to the
//! file after every batch, and a run with a file from an aborted one takes the scenarios it
//! found equal (or not comparable) from it instead of replaying them again; the others run
//! again (with `--vanilla-cache`, Vanilla's side of them is not recorded again).
//!
//! Bedrock players are not replayed (#434): a session of Bedrock players alone is not
//! replayed at all (`bedrock-only`), the text of the others names them.
//!
//! The exit status gates the run (#1036): 0 when every scenario was compared and none diverged,
//! 1 for divergences or Hybrid failures (with `--report-divergences`, for runs that only report
//! them, only for those not registered in `scenarios/divergences/`, see [`verdict`]), 3 when a side did not run: a recorder JVM that does not start or dies (its last
//! standard error lines are in the message), an input that cannot be queued, a generated
//! scenario Vanilla rejects, a scenario that does not finish in Hybrid within
//! [`stall::SCENARIO_LIMIT`] (the run ends there), a replay whose players do not follow their
//! recorded moves in Vanilla ([`hybrid_test::follow`]; its `sessions.jsonl` result is
//! vanilla-error), or no scenario compared at all. `--report-divergences` never hides 3.
//!
//! `--vanilla-cache <dir>` keeps every Vanilla trace by content
//! ([`hybrid_test::vanilla_cache`]): a scenario recorded before with the same recorder is
//! not recorded again, so replaying stored sessions with a new Hybrid build costs only
//! Hybrid's side. `<out>/timings.json` says where the time went: `wall_ms`, `vanilla_ms`
//! (recording, summed over the recorders) with `vanilla_setup_ms` (up to frame 0: server start
//! and world load) and `vanilla_observe_ms` (recording the frames), `hybrid_ms`,
//! `vanilla_recorded` and `vanilla_cached`.

#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test harness: a broken scenario or golden must stop the test run loudly"
)]
#![allow(
    clippy::cast_possible_truncation,
    reason = "statistics, timings and test data: counts and durations stay far below 2^52 and the target ranges"
)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;
use hybrid_test::fluid_fuzz;
use hybrid_test::fuzz;
use hybrid_test::recorded_version::Check;
use hybrid_test::runner;
use hybrid_test::scenario::Scenario;
use hybrid_test::session::NotComparable;
use hybrid_test::trace::Trace;
use hybrid_test::vanilla_cache::VanillaCache;
use hybrid_test::world::Execution;
use std::sync::atomic::{AtomicU64, Ordering};

mod checks;
mod determinism;
mod progress;
mod recorder;
mod skipped;
mod stall;
mod verdict;

use checks::{stray, with_stray, works};
use recorder::{Recorders, record_vanilla, vanilla_trace};
use verdict::{Tally, summary_head, verdict};

/// Differences kept per result.
const DIFF_LIMIT: usize = 12;

struct Args {
    java: String,
    agent: String,
    classpath: String,
    work_dir: PathBuf,
    out: PathBuf,
    seed: u64,
    count: Option<u64>,
    minutes: Option<u64>,
    jobs: usize,
    heap: String,
    shrink_rounds: usize,
    /// `--determinism N` ([`determinism`]).
    determinism: Option<usize>,
    replay: Vec<PathBuf>,
    sessions: Vec<PathBuf>,
    ticks: Option<u32>,
    /// Sessions in segments from their checkpoints (`--segments`, #392).
    segments: bool,
    /// Resyncs per segment after a divergence (`--resyncs`, #392).
    resyncs: u32,
    /// The `sessions.jsonl` lines so far, kept after every batch (`--progress`).
    progress: Option<PathBuf>,
    /// The scenarios an aborted run with the same `--progress` file finished: name and line.
    resumed: BTreeMap<String, String>,
    /// Weights from the coverage of Vanilla's code (`--coverage <coverage.json>`, #257).
    bias: Option<fuzz::Bias>,
    /// Fluid scenarios on these sites (`--fluids`, #372).
    fluids: Option<Vec<fluid_fuzz::Site>>,
    /// The profiles Hybrid runs every scenario in.
    profiles: Vec<String>,
    /// Generated families (`--generate`).
    generate: Vec<String>,
    shard: hybrid_test::generate::Shard,
    /// Vanilla traces by content (`--vanilla-cache <dir>`).
    vanilla_cache: Option<VanillaCache>,
    /// Divergences and Hybrid failures do not fail the run (`--report-divergences`); a side that
    /// does not run still does.
    report_divergences: bool,
    /// Where the time went (`<out>/timings.json`).
    stats: Stats,
}

/// Time spent and traces recorded or reused, summed over all scenarios.
#[derive(Default)]
struct Stats {
    /// Recording in Vanilla: all, up to frame 0 (server start, world load), observing.
    vanilla_ms: AtomicU64,
    vanilla_setup_ms: AtomicU64,
    vanilla_observe_ms: AtomicU64,
    /// Running in Hybrid (all profiles).
    hybrid_ms: AtomicU64,
    vanilla_recorded: AtomicU64,
    vanilla_cached: AtomicU64,
    /// Scenarios the recorder JVM could not record: it did not start or died (#1036).
    recorder_failures: AtomicU64,
    /// Inputs that could not be queued: unreadable replays, unprepared session segments.
    skipped_inputs: AtomicU64,
}

impl Stats {
    fn add(counter: &AtomicU64, n: u64) {
        counter.fetch_add(n, Ordering::Relaxed);
    }

    fn json(&self, wall: Duration) -> Value {
        let get = |c: &AtomicU64| c.load(Ordering::Relaxed);
        serde_json::json!({
            "wall_ms": wall.as_millis() as u64,
            "vanilla_ms": get(&self.vanilla_ms),
            "vanilla_setup_ms": get(&self.vanilla_setup_ms),
            "vanilla_observe_ms": get(&self.vanilla_observe_ms),
            "hybrid_ms": get(&self.hybrid_ms),
            "vanilla_recorded": get(&self.vanilla_recorded),
            "vanilla_cached": get(&self.vanilla_cached),
            "recorder_failures": get(&self.recorder_failures),
            "skipped_inputs": get(&self.skipped_inputs),
        })
    }
}

impl Default for Args {
    fn default() -> Self {
        Self {
            java: "java".to_owned(),
            agent: String::new(),
            classpath: String::new(),
            work_dir: PathBuf::from("."),
            out: PathBuf::from("target/parity-fuzz"),
            seed: 1,
            count: None,
            minutes: None,
            jobs: std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 8)),
            heap: "1536m".to_owned(),
            shrink_rounds: 40,
            determinism: None,
            replay: Vec::new(),
            sessions: Vec::new(),
            ticks: None,
            segments: false,
            resyncs: 0,
            progress: None,
            resumed: BTreeMap::new(),
            bias: None,
            fluids: None,
            profiles: Vec::new(),
            generate: Vec::new(),
            shard: hybrid_test::generate::Shard::ALL,
            vanilla_cache: None,
            report_divergences: false,
            stats: Stats::default(),
        }
    }
}

fn args() -> Result<Args, String> {
    let mut a = Args::default();
    let mut cache_dir = None;
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        if k == "--segments" {
            a.segments = true;
            continue;
        }
        if k == "--report-divergences" {
            a.report_divergences = true;
            continue;
        }
        let mut v = || it.next().ok_or_else(|| format!("{k} needs a value"));
        match k.as_str() {
            "--resyncs" => a.resyncs = v()?.parse().map_err(|e| format!("--resyncs: {e}"))?,
            "--vanilla-cache" => cache_dir = Some(PathBuf::from(v()?)),
            "--progress" => {
                let path = PathBuf::from(v()?);
                a.resumed = progress::resumed(&path);
                a.progress = Some(path);
            }
            "--java" => a.java = v()?,
            "--agent" => a.agent = v()?,
            "--classpath" => a.classpath = v()?,
            "--work-dir" => a.work_dir = PathBuf::from(v()?),
            "--out" => a.out = PathBuf::from(v()?),
            "--seed" => a.seed = v()?.parse().map_err(|e| format!("--seed: {e}"))?,
            "--count" => a.count = Some(v()?.parse().map_err(|e| format!("--count: {e}"))?),
            "--minutes" => a.minutes = Some(v()?.parse().map_err(|e| format!("--minutes: {e}"))?),
            "--jobs" => a.jobs = v()?.parse().map_err(|e| format!("--jobs: {e}"))?,
            "--heap" => a.heap = v()?,
            "--shrink-rounds" => {
                a.shrink_rounds = v()?.parse().map_err(|e| format!("--shrink-rounds: {e}"))?;
            }
            "--replay" => a.replay.push(PathBuf::from(v()?)),
            "--generate" => a.generate.push(v()?),
            "--determinism" => {
                a.determinism = Some(v()?.parse().map_err(|e| format!("--determinism: {e}"))?);
            }
            "--shard" => a.shard = hybrid_test::generate::Shard::parse(&v()?)?,
            "--session" => a.sessions.push(PathBuf::from(v()?)),
            "--ticks" => a.ticks = Some(v()?.parse().map_err(|e| format!("--ticks: {e}"))?),
            "--coverage" => {
                let path = v()?;
                let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
                let json: Value =
                    serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
                a.bias = Some(fuzz::Bias::from_coverage(&json));
            }
            "--fluids" => {
                let path = v()?;
                let mut sites = fluid_fuzz::Site::synthetic();
                if path != "synthetic" {
                    sites.extend(fluid_fuzz::Site::read(Path::new(&path))?);
                }
                a.fluids = Some(sites);
            }
            "--profiles" => {
                a.profiles = v()?.split(',').map(str::to_owned).collect();
                if let Some(p) = a
                    .profiles
                    .iter()
                    .find(|p| hybrid_config::Profile::parse(p).is_none())
                {
                    return Err(format!("--profiles: unknown profile {p}"));
                }
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    a.replay = expand_replays(std::mem::take(&mut a.replay))?;
    a.replay
        .extend(write_generated(&a.out, &a.generate, a.shard)?);
    if a.count.is_none() && a.minutes.is_none() && a.replay.is_empty() && a.sessions.is_empty() {
        a.count = Some(20);
    }
    if a.profiles.is_empty() {
        a.profiles = if a.fluids.is_some() {
            vec!["vanilla".into(), "balanced".into(), "performance".into()]
        } else {
            vec!["vanilla".into()]
        };
    }
    // Vanilla first: a divergence there is the one to shrink.
    a.profiles.sort_by_key(|p| p != "vanilla");
    if let Some(dir) = cache_dir {
        a.vanilla_cache = Some(VanillaCache::open(&dir, &a.java, &a.agent, &a.classpath)?);
    }
    Ok(a)
}

/// The replays with every folder replaced by its `*.json`, in name order.
fn expand_replays(paths: Vec<PathBuf>) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for path in paths {
        if path.is_dir() {
            let mut files: Vec<PathBuf> = std::fs::read_dir(&path)
                .map_err(|e| format!("{}: {e}", path.display()))?
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .collect();
            files.sort();
            out.extend(files);
        } else {
            out.push(path);
        }
    }
    Ok(out)
}

/// Writes the scenarios of the generated `families` to `<out>/generated/`; their paths.
fn write_generated(
    out: &Path,
    families: &[String],
    shard: hybrid_test::generate::Shard,
) -> Result<Vec<PathBuf>, String> {
    let dir = out.join("generated");
    let mut paths = Vec::new();
    for family in families {
        if paths.is_empty() {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        for (name, json) in hybrid_test::generate::family(family, shard)? {
            let path = dir.join(format!("{name}.json"));
            let text = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?;
            std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
            paths.push(path);
        }
    }
    Ok(paths)
}

/// What a scenario did on both sides.
#[derive(Clone, Debug)]
enum Outcome {
    Same,
    /// First divergent tick, signature, differences.
    Diverges(u32, String, Vec<String>),
    /// Vanilla rejected the scenario (an invalid input, not a Hybrid bug).
    VanillaError(String),
    /// The recorder JVM did not start or died: Vanilla's side did not run (#1036).
    RecorderError(String),
    /// Hybrid failed where Vanilla ran.
    HybridError(String),
    /// A replayed player did not follow its recorded moves in Vanilla
    /// ([`hybrid_test::follow`]): the replay is no longer the session.
    Strays(String),
    /// The scenario's build does not do what it `expect`s in Vanilla
    /// ([`hybrid_test::expect`]): a broken test, not a Hybrid bug.
    BuildFails(String),
}

impl Outcome {
    fn signature(&self) -> Option<String> {
        match self {
            Outcome::Diverges(_, s, _) => Some(s.clone()),
            Outcome::HybridError(e) => Some(format!("error: {}", first_words(e))),
            _ => None,
        }
    }
}

fn first_words(s: &str) -> String {
    s.split_whitespace()
        .take_while(|w| !w.chars().any(|c| c.is_ascii_digit()))
        .take(6)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Runs a scenario in Hybrid in `profile`.
fn run_hybrid(name: &str, text: &str, profile: &str) -> Result<Trace, String> {
    let scenario = if profile == "vanilla" {
        Scenario::parse(name, text)?
    } else {
        let mut json: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        json["profile"] = Value::String(profile.to_owned());
        Scenario::parse(name, &json.to_string())?
    };
    let run = std::panic::catch_unwind(|| {
        runner::record(
            &scenario,
            hybrid_test::server_world::factory,
            Execution::Serial,
        )
    });
    match run {
        Ok(r) => r,
        Err(p) => Err(p
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| p.downcast_ref::<&str>().map(|s| (*s).to_owned()))
            .unwrap_or_else(|| "panic".to_owned())),
    }
}

/// Writes, records and runs a batch of scenarios; returns their outcomes in order.
fn evaluate(
    args: &Args,
    recorders: &Recorders,
    dir: &Path,
    batch: &[(String, Value)],
) -> Vec<Outcome> {
    let _ = std::fs::create_dir_all(dir);
    let mut texts = Vec::new();
    for (name, json) in batch {
        let text = serde_json::to_string_pretty(json).unwrap_or_default() + "\n";
        let _ = std::fs::write(dir.join(format!("{name}.json")), &text);
        let _ = std::fs::remove_file(dir.join(format!("{name}.trace.json")));
        let _ = std::fs::remove_file(dir.join(format!("{name}.trace.json.error")));
        texts.push(text);
    }
    let names: Vec<String> = batch.iter().map(|b| b.0.clone()).collect();
    let started = Instant::now();
    let vanilla = record_vanilla(args, recorders, dir, &names, true);
    let vanilla_time = started.elapsed();
    // Hybrid runs as many scenarios at once as there are recorders: the recorder JVMs stay
    // up meanwhile, and a Hybrid world per core next to them does not fit a small host (#347).
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = if args.fluids.is_some() {
        // Snapshot terrain holds a hundred chunks and more per run.
        (args.jobs * 2).max(1)
    } else {
        args.jobs.max(1)
    };
    // Fresh sites (`world.generated`) whose Hybrid traces differ from the recording keep
    // them, with every Vanilla recording so far, for the next recordings (#406).
    let retry = std::sync::Mutex::new(BTreeMap::<usize, Retry>::new());
    let mut outcomes: Vec<(usize, Outcome)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads.min(batch.len()))
            .map(|_| {
                s.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(name) = names.get(i) else {
                            return done;
                        };
                        let expected = vanilla[i].clone().and_then(|()| vanilla_trace(dir, name));
                        let outcome = match expected {
                            Err(e) => e.outcome(),
                            Ok(mut expected) => {
                                let parsed = Scenario::parse(name, &texts[i]).ok();
                                if let Some(s) = &parsed {
                                    s.world.client_classes.retain(&mut expected);
                                }
                                let (generated, unordered) = parsed
                                    .map(|s| (s.world.generated, s.world.unordered_ticks))
                                    .unwrap_or_default();
                                if unordered {
                                    expected.sort_ticks();
                                }
                                let mut runs = Runs::new(&args.profiles, unordered);
                                let stray = stray(&texts[i], &expected);
                                let works = works(args, name, &texts[i], &expected);
                                let expected = vec![expected];
                                let watch = stall::watch(name, stall::SCENARIO_LIMIT, "Hybrid");
                                let outcome = match works {
                                    Some(broken) => Outcome::BuildFails(broken),
                                    None => compare(&mut runs, &expected, name, &texts[i]),
                                };
                                drop(watch);
                                let outcome = with_stray(outcome, stray);
                                Stats::add(&args.stats.hybrid_ms, runs.spent.as_millis() as u64);
                                if generated && matches!(outcome, Outcome::Diverges(..)) {
                                    retry
                                        .lock()
                                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                                        .insert(i, Retry { runs, expected });
                                }
                                outcome
                            }
                        };
                        done.push((i, outcome));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap_or_default())
            .collect()
    });
    outcomes.sort_by_key(|o| o.0);
    let mut retry = retry
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let first_round = started.elapsed();
    // Vanilla generates fresh chunks differently from run to run (its feature order, #388):
    // record such a scenario again, up to `FRESH_RECORDINGS` times, until Hybrid equals one
    // recording exactly. `AGREE` equal first recordings mean Vanilla is deterministic there.
    let mut recordings = 1;
    while !retry.is_empty() && recordings < FRESH_RECORDINGS {
        recordings += 1;
        let pending: Vec<usize> = retry.keys().copied().collect();
        let again: Vec<String> = pending.iter().map(|&i| names[i].clone()).collect();
        for n in &again {
            let _ = std::fs::remove_file(dir.join(format!("{n}.trace.json")));
            let _ = std::fs::remove_file(dir.join(format!("{n}.trace.json.error")));
        }
        // Recorded again: not the trace the cache holds.
        let recorded = record_vanilla(args, recorders, dir, &again, false);
        for (i, recorded) in pending.into_iter().zip(recorded) {
            let Some(mut trace) = recorded.and_then(|()| vanilla_trace(dir, &names[i])).ok() else {
                retry.remove(&i);
                continue;
            };
            trace.sort_ticks();
            if let Ok(s) = Scenario::parse(&names[i], &texts[i]) {
                s.world.client_classes.retain(&mut trace);
            }
            let r = retry.get_mut(&i).expect("pending retry");
            let known = r
                .expected
                .iter()
                .any(|e| e.first_divergence(&trace).is_none());
            if known {
                if recordings == AGREE && r.expected.len() == 1 {
                    retry.remove(&i);
                }
                continue;
            }
            r.expected.push(trace);
            let outcome = compare(&mut r.runs, &r.expected, &names[i], &texts[i]);
            if matches!(outcome, Outcome::Same) {
                retry.remove(&i);
            }
            outcomes[i].1 = outcome;
        }
    }
    eprintln!(
        "parity-fuzz: {} scenario(s): Vanilla {:.1} s, Hybrid {:.1} s{}",
        batch.len(),
        vanilla_time.as_secs_f64(),
        first_round.saturating_sub(vanilla_time).as_secs_f64(),
        if recordings > 1 {
            format!(
                ", fresh sites recorded up to {recordings} times {:.1} s",
                started.elapsed().saturating_sub(first_round).as_secs_f64()
            )
        } else {
            String::new()
        }
    );
    outcomes.into_iter().map(|o| o.1).collect()
}

/// Vanilla recordings of a fresh site at most (#406).
const FRESH_RECORDINGS: usize = 5;
/// Equal first recordings after which a fresh site counts as deterministic in Vanilla: two
/// agree often where it is not (`fluid_1036`, #406).
const AGREE: usize = 3;

/// A fresh-site scenario recorded again: Hybrid's traces and Vanilla's recordings so far.
struct Retry {
    runs: Runs,
    expected: Vec<Trace>,
}

/// Hybrid's traces of a scenario per profile, run when first needed.
struct Runs {
    profiles: Vec<(String, Option<Result<Trace, String>>)>,
    /// `world.generated` or `world.unordered_ticks`: ticks compare as sets (#396, #499).
    generated: bool,
    /// Time the Hybrid runs took.
    spent: Duration,
}

impl Runs {
    fn new(profiles: &[String], generated: bool) -> Self {
        Self {
            profiles: profiles.iter().map(|p| (p.clone(), None)).collect(),
            generated,
            spent: Duration::ZERO,
        }
    }
}

/// Hybrid in every profile against the Vanilla recordings: the first profile that equals
/// none of them exactly (its difference from the recording it follows longest).
fn compare(runs: &mut Runs, expected: &[Trace], name: &str, text: &str) -> Outcome {
    let generated = runs.generated;
    let spent = &mut runs.spent;
    for (profile, run) in &mut runs.profiles {
        let tag = |s: String| {
            if profile == "vanilla" {
                s
            } else {
                format!("[{profile}] {s}")
            }
        };
        let run = run.get_or_insert_with(|| {
            let started = Instant::now();
            let mut run = run_hybrid(name, text, profile);
            *spent += started.elapsed();
            if generated && let Ok(t) = &mut run {
                t.sort_ticks();
            }
            run
        });
        let actual = match run {
            Err(e) => return Outcome::HybridError(tag(e.clone())),
            Ok(a) => &*a,
        };
        let firsts: Vec<Option<u32>> = expected
            .iter()
            .map(|e| e.first_divergence(actual))
            .collect();
        if firsts.iter().any(Option::is_none) {
            continue;
        }
        let (e, t) = expected
            .iter()
            .zip(firsts)
            .filter_map(|(e, t)| t.map(|t| (e, t)))
            .rev()
            .max_by_key(|(_, t)| *t)
            .expect("at least one recording");
        let mut diff = e.diff(actual, DIFF_LIMIT);
        let scenario: Value = serde_json::from_str(text).unwrap_or_default();
        if let Some(r) = hybrid_test::expect::check(&scenario, actual) {
            let works = if r.works() {
                "works".to_owned()
            } else {
                format!("does not work: {}", r.failures.join("; "))
            };
            diff.push(format!("the build in Hybrid {works}"));
        }
        return Outcome::Diverges(t, tag(fuzz::signature(&diff)), diff);
    }
    Outcome::Same
}

/// What a session scenario replays (#392).
#[derive(Clone, Debug)]
struct Segment {
    dir: PathBuf,
    /// 0 from the session's start, `n` from its `n`th checkpoint.
    index: usize,
    start: hybrid_test::session::Start,
    /// The recording tick it ends before (the next checkpoint).
    end: Option<u64>,
    /// The player it replays alone.
    only: Option<String>,
    /// How many resyncs it starts after.
    resyncs: u32,
    /// The Bedrock players the replay leaves out (#434).
    bedrock: Vec<String>,
    /// The ticks it does not compare from an untracked change on (#921).
    not_comparable: Option<hybrid_test::session::NotComparable>,
}

/// The scenarios of a segment: the whole one and, when its players go too far apart, one per
/// player alone.
fn session_variants(args: &Args, name: &str, segment: &Segment) -> Vec<(String, Value, Segment)> {
    use hybrid_test::session;
    let scenario = |only: Option<&str>| {
        session::scenario_from(&segment.dir, &segment.start, segment.end, args.ticks, only)
    };
    let json = match scenario(segment.only.as_deref()) {
        Ok(j) => j,
        Err(e) => {
            eprintln!("parity-fuzz: {name}: {e}");
            return Vec::new();
        }
    };
    let mut variants = Vec::new();
    if session::is_cut(&json) && segment.only.is_none() {
        // Players far apart: each one alone in a region of its own as well.
        for p in session::players(&segment.dir) {
            match scenario(Some(&p)) {
                Ok(j) => variants.push((
                    format!("{name}_{p}"),
                    j,
                    Segment {
                        only: Some(p.clone()),
                        ..segment.clone()
                    },
                )),
                Err(e) => eprintln!("parity-fuzz: {e}"),
            }
        }
    }
    if json["ticks"].as_u64().unwrap_or(0) > 1 || variants.is_empty() {
        variants.insert(0, (name.to_owned(), json, segment.clone()));
    }
    let sessions = args.out.join("sessions");
    let _ = std::fs::create_dir_all(&sessions);
    for (name, json, _) in &variants {
        println!(
            "{name}: {} players, {} actions, {} ticks, region {} blocks",
            json["entities"].as_array().map_or(0, Vec::len),
            json["actions"].as_array().map_or(0, Vec::len),
            json["ticks"],
            session::region_volume(json)
        );
        if session::is_cut(json) {
            println!("{name}: {}", json["description"].as_str().unwrap_or(""));
        }
        let text = serde_json::to_string_pretty(json).unwrap_or_default() + "\n";
        let _ = std::fs::write(sessions.join(format!("{name}.json")), text);
    }
    variants
}

/// Resyncs diverged segments (#392): Vanilla records each again up to its first divergent
/// tick and saves its state there; the rest of the segment from that state is the new
/// scenario.
fn resyncs(
    args: &Args,
    recorders: &Recorders,
    work: &Path,
    diverged: Vec<(String, Value, Segment, u32)>,
    segments: &mut BTreeMap<String, Segment>,
) -> Vec<(String, Value, u64)> {
    if diverged.is_empty() {
        return Vec::new();
    }
    let _ = std::fs::create_dir_all(work);
    let mut names = Vec::new();
    for (name, json, _, tick) in &diverged {
        let mut json = json.clone();
        let dir = args.out.join("worlds").join(format!("{name}_vanilla"));
        let _ = std::fs::remove_dir_all(&dir);
        json["ticks"] = (*tick).into();
        json["checkpoint"] = serde_json::json!({"tick": tick, "dir": dir.display().to_string()});
        let checkpoint = format!("{name}_checkpoint");
        let text = serde_json::to_string_pretty(&json).unwrap_or_default() + "\n";
        let _ = std::fs::write(work.join(format!("{checkpoint}.json")), text);
        names.push(checkpoint);
    }
    let recorded = record_vanilla(args, recorders, work, &names, true);
    let mut out = Vec::new();
    for ((name, _, segment, tick), recorded) in diverged.into_iter().zip(recorded) {
        let dir = args.out.join("worlds").join(format!("{name}_vanilla"));
        let start = match recorded.map_err(|e| e.to_string()).and_then(|()| {
            hybrid_test::session::Start::checkpoint(segment.start.tick + u64::from(tick), &dir)
        }) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("parity-fuzz: no resync of {name}: {e}");
                continue;
            }
        };
        if segment.end.is_some_and(|e| start.tick >= e) {
            continue;
        }
        let base = name.split("_resync").next().unwrap_or(&name).to_owned();
        let next = Segment {
            start,
            resyncs: segment.resyncs + 1,
            ..segment
        };
        let new_name = format!("{base}_resync{}", next.resyncs);
        let json = match hybrid_test::session::scenario_from(
            &next.dir,
            &next.start,
            next.end,
            args.ticks,
            next.only.as_deref(),
        ) {
            Ok(j) => j,
            Err(e) => {
                eprintln!("parity-fuzz: no resync of {name}: {e}");
                continue;
            }
        };
        println!(
            "{new_name}: resync {} from Vanilla's state at tick {}",
            next.resyncs, next.start.tick
        );
        let sessions = args.out.join("sessions");
        let _ = std::fs::create_dir_all(&sessions);
        let text = serde_json::to_string_pretty(&json).unwrap_or_default() + "\n";
        let _ = std::fs::write(sessions.join(format!("{new_name}.json")), text);
        segments.insert(new_name.clone(), next);
        out.push((new_name, json, 0));
    }
    out
}

/// Size of a scenario for shrinking: actions, setup steps, entities, ticks.
fn size(s: &Value) -> usize {
    let n = |k: &str| s[k].as_array().map_or(0, Vec::len);
    n("actions") + n("setup") + n("entities") + s["ticks"].as_u64().unwrap_or(0) as usize
}

/// Shrinks a diverging scenario: returns the smallest variant with the same signature and its
/// outcome.
fn shrink(
    deadline: Option<Instant>,
    args: &Args,
    recorders: &Recorders,
    dir: &Path,
    name: &str,
    start: Value,
    outcome: Outcome,
) -> (Value, Outcome) {
    let Some(signature) = outcome.signature() else {
        return (start, outcome);
    };
    let (mut best, mut best_outcome) = (start, outcome);
    let mut granularity = 2;
    for round in 0..args.shrink_rounds {
        if deadline.is_some_and(|d| Instant::now() >= d) {
            break;
        }
        let first = match &best_outcome {
            Outcome::Diverges(t, ..) => *t,
            _ => best["ticks"].as_u64().unwrap_or(0) as u32,
        };
        // A session can have dozens of inventory variants with the same long action list.
        let limit = if args.progress.is_some() {
            args.jobs.max(1)
        } else {
            usize::MAX
        };
        let mut batch = Vec::new();
        let mut hit = None;
        let mut check = |batch: &mut Vec<(String, Value)>| {
            let outcomes = evaluate(args, recorders, dir, batch);
            let found = batch
                .drain(..)
                .zip(outcomes)
                .find(|(_, o)| o.signature().as_deref() == Some(signature.as_str()));
            hit = hit.take().or(found);
        };
        let mut count = 0;
        fuzz::visit_shrink_candidates(&best, first, granularity, |candidate| {
            batch.push((format!("{name}_r{round}_{count}"), candidate));
            count += 1;
            if batch.len() == limit {
                check(&mut batch);
            }
        });
        if count == 0 {
            break;
        }
        if !batch.is_empty() {
            check(&mut batch);
        }
        match hit {
            Some(((_, s), o)) if size(&s) < size(&best) => {
                best = s;
                best_outcome = o;
                granularity = 2.max(granularity - 1);
            }
            _ => {
                let longest = ["actions", "setup", "entities"]
                    .iter()
                    .map(|k| best[*k].as_array().map_or(0, Vec::len))
                    .max()
                    .unwrap_or(0);
                if granularity >= longest {
                    break;
                }
                granularity = (granularity * 2).min(longest);
            }
        }
    }
    (best, best_outcome)
}

/// Queues the segments of the recorded session `dir` (or notes why it is not replayed).
fn queue_session(
    args: &Args,
    dir: &Path,
    batch: &mut Vec<(String, Value, u64)>,
    sessions: &mut Vec<(String, String)>,
    marked: &mut BTreeMap<String, String>,
    segments: &mut BTreeMap<String, Segment>,
    results: &mut String,
) {
    let stem = dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("session");
    let base = format!("session_{}", slug(stem));
    let bedrock = hybrid_test::session::bedrock_players(dir);
    let skip = match hybrid_test::recorded_version::check(dir) {
        Check::Mismatch(why) => Some(("version-mismatch", format!("not replayed: {why}"))),
        Check::Adapter(note) => {
            println!("{base}: {note}");
            sessions.push((format!("{base} (version)"), note));
            None
        }
        Check::Same => None,
    }
    .or_else(|| {
        let only = !bedrock.is_empty() && hybrid_test::session::players(dir).is_empty();
        only.then(|| ("bedrock-only", skipped::bedrock_text(&bedrock)))
    });
    if let Some((result, text)) = skip {
        println!("{base}: {text}");
        results.push_str(&skipped::line(dir, &base, result, &text, &bedrock));
        results.push('\n');
        if result == "version-mismatch" {
            Stats::add(&args.stats.skipped_inputs, 1);
        }
        sessions.push((base, text));
        return;
    }
    let marks = hybrid_test::session::marks(dir)
        .into_iter()
        .map(|(t, note)| {
            // Scenario ticks count from 1 at the snapshot.
            let tick = t + 1;
            if note.is_empty() {
                format!("marked at tick {tick}")
            } else {
                format!("marked at tick {tick}: {note}")
            }
        })
        .collect::<Vec<_>>()
        .join("; ");
    // The segments: from the start and from each checkpoint to the next.
    // Without `--segments` still from the checkpoints after untracked changes, where the
    // replay before them ends.
    let checkpoints = if args.segments {
        hybrid_test::session::checkpoints(dir)
    } else {
        hybrid_test::session::resume_checkpoints(dir)
    };
    let mut bounds = vec![0];
    bounds.extend(&checkpoints);
    for (index, &from) in bounds.iter().enumerate() {
        let start = if from == 0 {
            hybrid_test::session::Start::session(dir)
        } else {
            let world = args.out.join("worlds").join(format!("{base}_s{index}"));
            match hybrid_test::session::segment(dir, from, &world) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("parity-fuzz: {e}");
                    Stats::add(&args.stats.skipped_inputs, 1);
                    sessions.push((format!("{base}_s{index}"), format!("not replayed: {e}")));
                    continue;
                }
            }
        };
        let end = bounds.get(index + 1).copied();
        let segment = Segment {
            dir: dir.to_path_buf(),
            index,
            start,
            end,
            only: None,
            resyncs: 0,
            bedrock: bedrock.clone(),
            not_comparable: hybrid_test::session::not_comparable(dir, from, end),
        };
        let name = if index == 0 {
            base.clone()
        } else {
            format!("{base}_s{index}")
        };
        let variants = session_variants(args, &name, &segment);
        if variants.is_empty()
            && let Some(nc) = segment.not_comparable.as_ref().filter(|nc| nc.tick == from)
        {
            // Changed outside the recording at its start: nothing of it is compared.
            let text = format!("not compared: changed outside the recording ({})", nc.what);
            println!("{name}: {text}");
            results.push_str(&not_comparable_line(&name, &segment, &text));
            results.push('\n');
            sessions.push((name, text));
            continue;
        }
        for (name, json, segment) in variants {
            if let Some(line) = args.resumed.get(&name) {
                // Finished by an aborted run with the same progress file.
                let text: Value = serde_json::from_str(line).unwrap_or_default();
                let text = text["text"].as_str().unwrap_or("replays equal").to_owned();
                println!("{name}: {text} (from the progress of an earlier run)");
                results.push_str(line);
                results.push('\n');
                sessions.push((name, text));
                continue;
            }
            if !marks.is_empty() {
                marked.insert(name.clone(), marks.clone());
            }
            segments.insert(name.clone(), segment);
            batch.push((name, json, 0));
        }
    }
}

/// The result text of the session segment `segment` (`marks`: the session's marks).
fn session_text(outcome: &Outcome, segment: &Segment, marks: Option<&String>) -> String {
    // Ticks from the session's start.
    let offset = segment.start.tick;
    let mut result = match &outcome {
        Outcome::Same => "replays equal".to_owned(),
        Outcome::VanillaError(e) => {
            format!("Vanilla rejects it: {}", e.lines().next().unwrap_or(""))
        }
        Outcome::RecorderError(e) => {
            format!(
                "not compared, the Vanilla recorder failed: {}",
                e.lines().next().unwrap_or("")
            )
        }
        Outcome::Diverges(t, sig, _) => {
            format!("diverges at tick {}: {sig}", offset + u64::from(*t))
        }
        Outcome::HybridError(e) => {
            format!("Hybrid fails: {}", e.lines().next().unwrap_or(""))
        }
        Outcome::Strays(e) => format!("not compared, the replay strays: {e}"),
        Outcome::BuildFails(e) => format!("not compared, the build does not work in Vanilla: {e}"),
    };
    if segment.resyncs > 0 {
        result = format!(
            "after resync {} at tick {offset}: {result}",
            segment.resyncs
        );
    }
    if let Some(marks) = marks {
        result = format!("{result} ({marks})");
    }
    if !segment.bedrock.is_empty() {
        result = format!(
            "{result} (Bedrock players not compared: {})",
            segment.bedrock.join(", ")
        );
    }
    if let Some(nc) = &segment.not_comparable {
        // Ticks from the session's start count from 1.
        result = format!(
            "{result} (not compared from tick {} for {} ticks, changed outside the recording: {})",
            nc.tick + 1,
            nc.ticks,
            nc.what
        );
    }
    result
}

/// The `sessions.jsonl` line of a segment that starts at an untracked change.
fn not_comparable_line(name: &str, segment: &Segment, text: &str) -> String {
    serde_json::json!({
        "session": segment.dir.display().to_string(),
        "scenario": name,
        "segment": segment.index,
        "start": segment.start.tick,
        "end": segment.end,
        "resyncs": 0,
        "result": "not-comparable",
        "divergence_tick": null,
        "signature": null,
        "text": text,
        "bedrock_players": segment.bedrock,
        "not_comparable": segment.not_comparable.as_ref().map(NotComparable::json),
    })
    .to_string()
}

/// The lines of a divergence's diff in its `sessions.jsonl` line.
const SESSION_DIFF_LINES: usize = 8;

/// The `sessions.jsonl` line (without the newline) of the session segment `segment`.
fn session_line(name: &str, segment: &Segment, outcome: &Outcome, result: &str) -> String {
    let offset = segment.start.tick;
    let (kind, tick, signature, diff) = match &outcome {
        Outcome::Same => ("equal", None, None, &[][..]),
        // A replay that strays did not run as the session did: readers count it as failed.
        Outcome::VanillaError(_) | Outcome::Strays(_) | Outcome::BuildFails(_) => {
            ("vanilla-error", None, None, &[][..])
        }
        Outcome::RecorderError(_) => ("recorder-error", None, None, &[][..]),
        Outcome::Diverges(t, _, diff) => (
            "diverges",
            Some(offset + u64::from(*t)),
            verdict::finding_key(name, outcome),
            &diff[..diff.len().min(SESSION_DIFF_LINES)],
        ),
        Outcome::HybridError(_) => ("hybrid-error", None, outcome.signature(), &[][..]),
    };
    serde_json::json!({
        "session": segment.dir.display().to_string(),
        "scenario": name,
        "segment": segment.index,
        "start": segment.start.tick,
        "end": segment.end,
        "resyncs": segment.resyncs,
        "result": kind,
        "divergence_tick": tick,
        "signature": signature,
        "text": result,
        "diff": diff,
        "bedrock_players": segment.bedrock,
        "not_comparable": segment.not_comparable.as_ref().map(NotComparable::json),
    })
    .to_string()
}

/// Counts and prints the outcome of the scenario `name`.
fn count_outcome(name: &str, outcome: &Outcome, tally: &mut Tally, equal: &mut Vec<String>) {
    tally.ran += 1;
    match outcome {
        Outcome::Same => {
            tally.same += 1;
            equal.push(name.to_owned());
        }
        Outcome::VanillaError(e) => {
            tally.invalid += 1;
            if name.starts_with(hybrid_test::generate::PREFIX) {
                tally.generated_invalid += 1;
            }
            println!(
                "{name}: invalid (Vanilla: {})",
                e.lines().next().unwrap_or("")
            );
        }
        Outcome::RecorderError(e) => {
            tally.recorder_errors += 1;
            println!(
                "{name}: not compared, the Vanilla recorder failed: {}",
                e.lines().next().unwrap_or("")
            );
        }
        Outcome::Diverges(t, sig, _) => {
            tally.diverged += 1;
            println!("{name}: diverges at tick {t}: {sig}");
        }
        Outcome::HybridError(e) => {
            tally.hybrid_errors += 1;
            println!(
                "{name}: Hybrid fails: {}",
                e.lines().next().unwrap_or("")
            );
        }
        Outcome::Strays(e) => {
            tally.strays += 1;
            println!("{name}: not compared, the replay strays: {e}");
        }
        Outcome::BuildFails(e) => {
            tally.build_errors += 1;
            println!("{name}: not compared, the build does not work in Vanilla: {e}");
        }
    }
}

/// The scenarios to replay (`--replay`) into `batch`; one that cannot be read counts in
/// [`Stats::skipped_inputs`].
fn push_replays(args: &Args, batch: &mut Vec<(String, Value, u64)>) {
    for p in &args.replay {
        let Ok(text) = std::fs::read_to_string(p) else {
            eprintln!("parity-fuzz: cannot read {}", p.display());
            Stats::add(&args.stats.skipped_inputs, 1);
            continue;
        };
        let Ok(json) = serde_json::from_str::<Value>(&text) else {
            eprintln!("parity-fuzz: {} is no JSON", p.display());
            Stats::add(&args.stats.skipped_inputs, 1);
            continue;
        };
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("replay");
        batch.push((stem.to_owned(), json, 0));
    }
}

/// The generated scenario of `seed` into `batch`.
fn push_generated(args: &Args, seed: u64, batch: &mut Vec<(String, Value, u64)>) {
    match &args.fluids {
        Some(sites) => match fluid_fuzz::generate(seed, sites, args.ticks.unwrap_or(300)) {
            Ok(json) => batch.push((format!("fluid_{seed}"), json, seed)),
            Err(e) => eprintln!("parity-fuzz: fluid seed {seed}: {e}"),
        },
        None => batch.push((
            format!("fuzz_{seed}"),
            fuzz::generate_biased(seed, args.bias.as_ref()),
            seed,
        )),
    }
}

/// Writes the shrunk scenarios of `found` into `found_dir` and their summary sections.
fn write_found(
    found: BTreeMap<String, (String, Value, Outcome, u64)>,
    found_dir: &Path,
    summary: &mut String,
) {
    for (sig, (name, mut json, outcome, seed)) in found {
        let file_name = found_name(&name, &sig);
        if name.starts_with("fluid_") {
            let before = json["description"].as_str().unwrap_or_default().to_owned();
            json["description"] = Value::String(format!("{before} Shrunk: {sig}."));
        } else if !name.starts_with("session_") {
            json["description"] = Value::String(format!(
                "Random parity scenario (#132), seed {seed}, shrunk: {sig}."
            ));
        } else {
            json["description"] = Value::String(format!(
                "Session replay {name} (#152), shrunk: {sig}. Needs the recording's world \
                 snapshot (`world.snapshot`)."
            ));
        }
        let text = serde_json::to_string_pretty(&json).unwrap_or_default() + "\n";
        let path = found_dir.join(format!("{file_name}.json"));
        let _ = std::fs::write(&path, text);
        let heading = if verdict::registered(&file_name) {
            file_name
        } else {
            format!("{file_name} {}", verdict::UNREGISTERED)
        };
        let _ = writeln_summary(summary, &heading, &name, &sig, &outcome);
    }
}

/// The file name of a found divergence (`<out>/found/<name>.json`), also the name it is
/// registered under in `scenarios/divergences/`.
fn found_name(name: &str, sig: &str) -> String {
    let prefix = if name.starts_with("session_") {
        "session"
    } else if name.starts_with("fluid_") {
        "fluid_fuzz"
    } else {
        "fuzz"
    };
    format!("{prefix}_{}", slug(sig))
}

fn main() -> std::process::ExitCode {
    let args = match args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("parity-fuzz: {e}");
            return std::process::ExitCode::from(2);
        }
    };
    if let Some(jobs) = args.determinism {
        return determinism::run(&args, jobs);
    }
    let started = Instant::now();
    let deadline = args.minutes.map(|m| started + Duration::from_secs(m * 60));
    let work = args.out.join("work");
    let found_dir = args.out.join("found");
    checks::prepare(&args.out, &found_dir);
    let mut seed = args.seed;
    let mut ran = 0u64;
    let mut tally = Tally::default();
    // The scenarios an aborted run compared equal count as compared in this one.
    let resumed_equal = progress::equal(&args.resumed);
    tally.ran += resumed_equal;
    tally.same += resumed_equal;
    // Smallest scenario per signature.
    let mut found: BTreeMap<String, (String, Value, Outcome, u64)> = BTreeMap::new();
    let batch_size = (args.jobs * 3).max(4) as u64;
    let recorders = Recorders::new(args.jobs);
    // One line per replayed session: name and result.
    let mut sessions: Vec<(String, String)> = Vec::new();
    // The marks of the replayed sessions per scenario name (#374).
    let mut marked: BTreeMap<String, String> = BTreeMap::new();
    // Recordings go in groups of as many as there are recorders: a session's scenario (its world
    // snapshot) and both traces are large, and all of a night's recordings at once ran out of
    // memory (#347).
    let mut next_session = 0;
    let mut replays_done = false;
    // The generated scenarios that equal Vanilla in every profile.
    let mut equal: Vec<String> = Vec::new();
    // The session scenarios by name (#392) and the resynced ones still to run.
    let mut segments: BTreeMap<String, Segment> = BTreeMap::new();
    let mut pending: Vec<(String, Value, u64)> = Vec::new();
    let mut results = String::new();
    loop {
        let mut batch = Vec::new();
        if !args.replay.is_empty() || !args.sessions.is_empty() {
            // The resyncs of the last group go first.
            if !pending.is_empty() {
                batch = std::mem::take(&mut pending);
            } else if replays_done && next_session >= args.sessions.len() {
                break;
            }
            let group = if batch.is_empty() {
                args.jobs.max(1)
            } else {
                0
            };
            let dirs = args.sessions.iter().skip(next_session).take(group);
            next_session += group;
            for dir in dirs {
                queue_session(
                    &args,
                    dir,
                    &mut batch,
                    &mut sessions,
                    &mut marked,
                    &mut segments,
                    &mut results,
                );
            }
            if !replays_done {
                push_replays(&args, &mut batch);
            }
            replays_done = true;
            // As many scenarios at once as recorders (a session's segments are many), the rest
            // after them.
            if batch.len() > args.jobs.max(1) {
                let rest = batch.split_off(args.jobs.max(1));
                pending.splice(0..0, rest);
            }
            if batch.is_empty() {
                continue;
            }
        } else {
            let left = args
                .count
                .map_or(batch_size, |c| c.saturating_sub(ran).min(batch_size));
            if left == 0 || deadline.is_some_and(|d| Instant::now() >= d) {
                break;
            }
            for _ in 0..left {
                push_generated(&args, seed, &mut batch);
                seed += 1;
            }
        }
        if batch.is_empty() {
            break;
        }
        let inputs: Vec<(String, Value)> =
            batch.iter().map(|b| (b.0.clone(), b.1.clone())).collect();
        let outcomes = evaluate(&args, &recorders, &work, &inputs);
        ran += batch.len() as u64;
        // Segments that diverged and resync: name, scenario, segment, first divergent tick.
        let mut resync = Vec::new();
        for ((name, json, seed), outcome) in batch.into_iter().zip(outcomes) {
            if let Some(segment) = segments.get(&name) {
                let result = session_text(&outcome, segment, marked.get(&name));
                results.push_str(&session_line(&name, segment, &outcome, &result));
                results.push('\n');
                sessions.push((name.clone(), result));
                if let Outcome::Diverges(t, ..) = &outcome
                    && segment.resyncs < args.resyncs
                    && *t > 0
                {
                    resync.push((name.clone(), json.clone(), segment.clone(), *t));
                }
            }
            count_outcome(&name, &outcome, &mut tally, &mut equal);
            let Some(sig) = verdict::finding_key(&name, &outcome) else {
                continue;
            };
            if let Some(known) = found.get(&sig)
                && size(&known.1) <= size(&json)
            {
                continue;
            }
            let (small, small_outcome) =
                shrink(deadline, &args, &recorders, &work, &name, json, outcome);
            println!(
                "{name}: shrunk to {} actions, {} setup steps, {} entities, {} ticks",
                small["actions"].as_array().map_or(0, Vec::len),
                small["setup"].as_array().map_or(0, Vec::len),
                small["entities"].as_array().map_or(0, Vec::len),
                small["ticks"]
            );
            found.insert(sig, (name, small, small_outcome, seed));
        }
        pending.extend(resyncs(&args, &recorders, &work, resync, &mut segments));
        progress::save(args.progress.as_deref(), &results);
    }
    let _ = std::fs::write(args.out.join("sessions.jsonl"), &results);
    let _ = std::fs::write(
        args.out.join("timings.json"),
        args.stats.json(started.elapsed()).to_string() + "\n",
    );
    // The shrunk scenarios and the summary.
    tally.unregistered = found
        .iter()
        .filter(|(sig, (name, ..))| !verdict::registered(&found_name(name, sig)))
        .count() as u64;
    let (status, verdict) = verdict(
        &tally,
        args.stats.recorder_failures.load(Ordering::Relaxed),
        args.stats.skipped_inputs.load(Ordering::Relaxed),
        args.report_divergences,
    );
    let mut summary = summary_head(&args, ran, &tally, found.len(), started.elapsed(), &verdict);
    session_table(&mut summary, &sessions);
    write_found(found, &found_dir, &mut summary);
    let _ = std::fs::write(args.out.join("summary.md"), &summary);
    let _ = std::fs::write(args.out.join("equal.txt"), equal.join("\n") + "\n");
    println!("\n{summary}");
    if status != 0 {
        eprintln!("parity-fuzz: {verdict}");
    }
    std::process::ExitCode::from(status)
}

/// The table of the replayed sessions (if any) in the summary.
fn session_table(summary: &mut String, sessions: &[(String, String)]) {
    if !sessions.is_empty() {
        summary.push_str("| session | result |\n|---|---|\n");
        for (name, result) in sessions {
            let result = result.replace('|', "\\|");
            let _ = writeln!(summary, "| {name} | {result} |");
        }
        summary.push('\n');
    }
}

fn writeln_summary(
    out: &mut String,
    file: &str,
    from: &str,
    sig: &str,
    outcome: &Outcome,
) -> std::fmt::Result {
    writeln!(out, "## {file}\n\nFrom `{from}`: {sig}\n")?;
    match outcome {
        Outcome::Diverges(t, _, diff) => {
            writeln!(out, "First divergence at tick {t}:\n\n```")?;
            for d in diff {
                writeln!(out, "{d}")?;
            }
            writeln!(out, "```\n")
        }
        Outcome::HybridError(e) => writeln!(out, "Hybrid fails:\n\n```\n{e}\n```\n"),
        _ => Ok(()),
    }
}

/// A file name part of a signature.
fn slug(sig: &str) -> String {
    let mut s: String = sig
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    while s.contains("__") {
        s = s.replace("__", "_");
    }
    s.trim_matches('_').chars().take(48).collect()
}
