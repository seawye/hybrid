//! `cargo xtask ab`: a before/after (A/B) comparison of two server builds on an A/B machine
//! selected with `--host` or from the configured queue. The pair waits for every machine's
//! benchmark lock at once and runs on the first one free; both builds then run the same `loadtest`, `bench`, `pregen` or `micro` (micro
//! benchmarks, [`micro`]) command in turns (A B, B A, ...)
//! under that one hold of the lock, so nobody else measures in between and A and B are never
//! compared across machines. The summary names the machine, its noise (A/A spread), CPU model,
//! kernel, governor and steal time. Results of different CPU models are not comparable.
//! The summary fails when the CPU model changes during the pair.
//! With `--until <pct>` the pair goes on round by round until the 95 % confidence
//! interval of every compared value is narrow enough (a sequential stopping rule), instead of a
//! fixed number of rounds; the summary shows that interval for every value. A pair on the
//! nightly series' machine never delays the series: it starts only with [`MIN_WINDOW`] left
//! before the night (`hybrid-bench free-until`), and when its runs so far say it would not
//! end in time it gives the machine up and starts again on the next free one.
//!
//! A pair may wait hours for a lock, and `target` directories count as rebuildable (a disk
//! cleanup may delete them meanwhile): right after the builds, `ab` copies both server binaries
//! and itself into a run directory outside any `target` directory ([`RunDir`]), runs only from
//! there and deletes it when the pair ends.

mod micro;
mod pregen;
mod queue;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::Result;
use crate::devenv::ab_hosts;
use crate::loadtest::{self, Lock, command_output, git};

/// The default number of rounds: A B, then B A. Also the least a pair runs with `--until`.
const ROUNDS: usize = 2;
/// The most rounds a pair runs with `--until` unless `--max-rounds` sets it.
const MAX_ROUNDS: usize = 8;
/// Two-sided 95 % quantiles of Student's t distribution for 1 to 30 degrees of freedom.
const T95: [f64; 30] = [
    12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228, 2.201, 2.179, 2.160,
    2.145, 2.131, 2.120, 2.110, 2.101, 2.093, 2.086, 2.080, 2.074, 2.069, 2.064, 2.060, 2.056,
    2.052, 2.048, 2.045, 2.042,
];
/// Default hardware profile for both sides of a comparison.
const LIMITS: &str = "3c6g";
/// A pair starts on the nightly series' machine only with this much time left before the series.
const MIN_WINDOW: Duration = Duration::from_hours(1);
/// The time a pair leaves free before the nightly series starts.
const MARGIN: Duration = Duration::from_mins(5);
/// How often a waiting pair asks the nightly series' machine again whether it may wait there.
const RECHECK: Duration = Duration::from_mins(5);
/// How often a waiting pair looks at the queue again (pairs ahead of it may have left).
const POLL: Duration = Duration::from_secs(15);

/// One side of the pair: what the user named and the server binary measured for it.
struct Side {
    label: &'static str,
    name: String,
    binary: PathBuf,
    /// Server rules of this side only (`--a-rule`/`--b-rule`, passed as loadtest `--rule`).
    rules: Vec<String>,
    /// The Open Bukkit Layer build of this side only (`--a-layer`/`--b-layer`, passed as
    /// loadtest `--layer`).
    layer: Option<String>,
}

/// What `ab` itself is told, before the `--`.
struct Options<'a> {
    sides: Vec<&'a str>,
    rules: [Vec<String>; 2],
    layers: [Option<String>; 2],
    rounds: usize,
    /// Whether `--rounds` was given (else `micro` takes its own default).
    rounds_given: bool,
    /// The stopping rule: go on until every 95 % confidence interval is at most this wide
    /// (± percent of A's mean).
    until: Option<f64>,
    max_rounds: usize,
    /// The machines the pair may run on (`--host`: only that one).
    hosts: Vec<String>,
}

/// One finished run: the side and its result.
struct Run {
    side: usize,
    result: Value,
}

pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    if args == ["status"] {
        queue::status();
        return Ok(());
    }
    let split = args.iter().position(|a| *a == "--").ok_or(crate::USAGE)?;
    let (own, inner) = (&args[..split], &args[split + 1..]);
    let mut o = parse(own)?;
    let [a, b] = o.sides[..] else {
        return Err(crate::USAGE.to_owned());
    };
    let kind = check_inner(inner)?;
    if kind != "loadtest" && o.rules.iter().any(|r| !r.is_empty()) {
        return Err("ab: --a-rule and --b-rule need `loadtest` (bench sets no rules)".into());
    }
    if kind != "loadtest" && o.layers.iter().any(Option::is_some) {
        return Err(
            "ab: --a-layer and --b-layer need `loadtest` (pregen: its own --b-layer)".into(),
        );
    }
    let mut pregen = (kind == "pregen")
        .then(|| pregen::parse(inner))
        .transpose()?;
    let micro = (kind == "micro").then(|| micro::parse(inner)).transpose()?;
    if let Some(m) = &micro {
        o.rounds = m.rounds.unwrap_or(if o.rounds_given {
            o.rounds
        } else {
            micro::ROUNDS
        });
    }
    let out_dir = root.join("target/ab").join(command_output(
        Command::new("date").args(["-u", "+%Y%m%dT%H%M%SZ"]),
    )?);
    let [ra, rb] = o.rules.clone();
    // Pre-generation compares the published build (release, its allocator), like the
    // measurements it continues; the others the quick release-fast build.
    let target = match (&pregen, &micro) {
        (Some(_), _) => Target::Server("release"),
        (_, Some(m)) => Target::Micro(m),
        _ => Target::Server("release-fast"),
    };
    let mut sides = [
        side(root, "A", a, ra, target)?,
        side(root, "B", b, rb, target)?,
    ];
    for (s, layer) in sides.iter_mut().zip(&o.layers) {
        if let Some(dir) = layer {
            s.name = format!("{} with the layer build {dir}", s.name);
        }
        s.layer.clone_from(layer);
    }
    let run_dir = RunDir::create(root)?;
    let exe = std::env::current_exe().map_err(|e| format!("xtask: {e}"))?;
    let xtask = run_dir.stage(&exe, "xtask")?;
    for s in &mut sides {
        let file = if micro.is_some() { "bench" } else { "hybrid" };
        s.binary = run_dir.stage(&s.binary, &format!("{}-{file}", s.label))?;
    }
    let driver = match &mut pregen {
        Some(p) => {
            if p.wants_chunky {
                let jar = crate::robustness::chunky_jar(root)?;
                p.chunky = Some(run_dir.stage(&jar, "Chunky.jar")?);
            }
            if let Some((_, plugin)) = &mut p.generator {
                *plugin = run_dir.stage(plugin, "Generator.soul")?;
            }
            if let Some(dir) = &p.b_layer {
                let tar = run_dir.dir.join("B-layer.tar");
                pregen::pack_layer(dir, &tar)?;
                p.layer_tar = Some(tar);
            }
            Some(run_dir.stage(&root.join(pregen::DRIVER), "pregen-ab.py")?)
        }
        None => None,
    };
    println!("== run directory: {}", run_dir.dir.display());
    let pair = Pair {
        kind,
        inner,
        sides,
        xtask,
        pregen: pregen.zip(driver),
        micro,
    };
    let owner = format!("xtask ab {a} vs {b} from {}", root.display());
    // Pairs with the same key take about the same time (the queue's estimate).
    let key = format!(
        "{} (rounds {}{})",
        inner.join(" "),
        o.rounds,
        o.until.map_or(String::new(), |u| format!(
            ", until ±{u} %, max {}",
            o.max_rounds
        )),
    );
    let mut ticket = queue::Ticket::join(&owner, kind, &key, &o.hosts)?;
    let mut need = MIN_WINDOW;
    let (host, done) = loop {
        let (host, lock) = take_host(&o.hosts, &owner, need, &mut ticket)?;
        ticket.running(&host)?;
        match measure_pair(root, &host, &pair, &o)? {
            Outcome::Done(done) => {
                ticket.finished(&host, done.measured);
                break (host, done);
            }
            Outcome::Yield(whole) => {
                drop(lock);
                ticket.requeue()?;
                need = need.max(whole);
                println!(
                    "== {host}: the pair would run into its nightly benchmark series: given up \
                     there, starting it again on the next free machine"
                );
            }
        }
    };
    drop(ticket);
    let Done {
        runs,
        hw,
        after,
        stop,
        ..
    } = done;
    let md = summary(&host, &hw, &pair.sides, kind, &runs, &stop);
    crate::write(&out_dir.join("summary.md"), &md)?;
    println!("{md}\nwrote {}", out_dir.join("summary.md").display());
    if metric_names(kind, &runs).is_empty() {
        return Err(format!(
            "ab: no run produced a result (loadtest, bench: none of them wrote a new result \
             directory under {}): the summary has no values",
            results_dir(root, kind).display()
        ));
    }
    if after["cpu_model"] == hw["cpu_model"] {
        Ok(())
    } else {
        Err(format!(
            "the CPU model changed during the pair ({} -> {}): the runs are not comparable",
            hw["cpu_model"], after["cpu_model"]
        ))
    }
}

/// The command both sides run, as given after `--`, and the two sides.
struct Pair<'a> {
    kind: &'static str,
    inner: &'a [&'a str],
    sides: [Side; 2],
    /// The copy of this xtask in the run directory that runs the inner command.
    xtask: PathBuf,
    /// `pregen`: what it measures and the copy of its driver in the run directory.
    pregen: Option<(pregen::Args, PathBuf)>,
    /// `micro`: the bench, filter and rounds.
    micro: Option<micro::Args>,
}

/// A pair measured to its end on one machine.
struct Done {
    runs: Vec<Run>,
    /// The machine's hardware before and after the runs.
    hw: Value,
    after: Value,
    /// Why the pair stopped, and how long it took.
    stop: String,
    /// How long it measured.
    measured: Duration,
}

/// How a pair on one machine ended.
enum Outcome {
    Done(Done),
    /// Given up before the nightly series: the time the whole pair needs.
    Yield(Duration),
}

/// Runs the whole pair on `host`, whose lock the caller holds; on the nightly series' machine
/// gives up before a run when the runs so far say the rest (up to the most rounds it may take)
/// would not end before the series, or when a series run (also a release check's) reserved it.
fn measure_pair(root: &Path, host: &str, pair: &Pair, o: &Options) -> Result<Outcome> {
    let until = free_until(host)?;
    let started = Instant::now();
    let hw = loadtest::hardware(host)?;
    println!("{}", machine_line(host, &hw));
    if let Some((args, driver)) = &pair.pregen {
        let [a, b] = &pair.sides;
        pregen::prepare(host, [&a.binary, &b.binary], driver, args)?;
    }
    if pair.micro.is_some() {
        let [a, b] = &pair.sides;
        micro::prepare(host, [&a.binary, &b.binary])?;
    }
    let outcome = measure_rounds(root, host, pair, o, until);
    // `micro` uses the same run directory on the machine as `pregen`.
    if pair.pregen.is_some() || pair.micro.is_some() {
        pregen::cleanup(host);
    }
    let (runs, stop) = match outcome? {
        Ok(done) => done,
        Err(whole) => return Ok(Outcome::Yield(whole)),
    };
    let after = loadtest::hardware(host)?;
    let minutes = started.elapsed().as_secs_f64() / 60.0;
    Ok(Outcome::Done(Done {
        runs,
        hw,
        after,
        stop: format!("{stop}; {minutes:.1} min"),
        measured: started.elapsed(),
    }))
}

/// The rounds of a pair: its runs and why it stopped, or (`Err`) the time the whole pair needs
/// when it gives the nightly series' machine up.
fn measure_rounds(
    root: &Path,
    host: &str,
    pair: &Pair,
    o: &Options,
    until: Option<SystemTime>,
) -> Result<std::result::Result<(Vec<Run>, String), Duration>> {
    println!("noise on {host} (A/A): {}", noise(host));
    let most = 2 * if o.until.is_some() {
        o.max_rounds
    } else {
        o.rounds
    };
    let mut runs = Vec::new();
    let mut longest = Duration::ZERO;
    let mut round = 0;
    let stop = loop {
        let order = if round % 2 == 0 { [0, 1] } else { [1, 0] };
        for i in order {
            // A release benchmark run reserves the machine while the pair measures: its
            // free-until drops to now, and the pair gives the machine up after the run in hand.
            let until = match free_until(host) {
                Ok(Some(t)) => Some(until.map_or(t, |u| u.min(t))),
                _ => until,
            };
            let left = u32::try_from(most.saturating_sub(runs.len())).unwrap_or(u32::MAX);
            if until.is_some_and(|t| SystemTime::now() + longest * left + MARGIN > t) {
                let whole = longest * u32::try_from(most).unwrap_or(u32::MAX) + MARGIN;
                return Ok(Err(whole));
            }
            let s = &pair.sides[i];
            println!("== round {}: {} ({}) on {host}", round + 1, s.label, s.name);
            let start = Instant::now();
            let result = measure(root, host, pair, s)?;
            longest = longest.max(start.elapsed());
            runs.push(Run { side: i, result });
        }
        round += 1;
        if round < o.rounds {
            continue;
        }
        if let Some(stop) = stopped(pair.kind, &runs, round, o) {
            break stop;
        }
    };
    Ok(Ok((runs, stop)))
}

/// Whether the pair stops after `round` rounds, and why (`--rounds`, or the stopping rule of
/// `--until`).
fn stopped(kind: &str, runs: &[Run], round: usize, o: &Options) -> Option<String> {
    let Some(target) = o.until else {
        return Some(format!("{round} rounds as asked"));
    };
    let widest = widest_interval(kind, runs);
    match widest {
        Some((w, name)) if w <= target => Some(format!(
            "after {round} rounds every 95 % interval is within ±{target} % (widest: {name} \
             ±{w:.1} %)"
        )),
        _ if round >= o.max_rounds => Some(format!(
            "--max-rounds {round} reached before every 95 % interval was within ±{target} % \
             (widest: {})",
            widest.map_or("not computable".to_owned(), |(w, n)| format!(
                "{n} ±{w:.1} %"
            ))
        )),
        Some((w, name)) => {
            println!("   widest 95 % interval: {name} ±{w:.1} %: one more round");
            None
        }
        None => {
            println!("   no 95 % interval yet: one more round");
            None
        }
    }
}

/// Waits in the A/B queue and for the benchmark lock of all `hosts` at once and keeps the first
/// one granted (the others stop waiting). A machine is asked for only while this pair is the
/// earliest in the queue that may use it, and the nightly series' machine only while at least
/// `need` is left before its series (asked again every [`RECHECK`]).
fn take_host(
    hosts: &[String],
    owner: &str,
    need: Duration,
    ticket: &mut queue::Ticket,
) -> Result<(String, Lock)> {
    let (tx, rx) = mpsc::channel();
    // Lock requests under way: id, host, request.
    let mut waiting: Vec<(usize, &str, Lock)> = Vec::new();
    let mut failed: Vec<&str> = Vec::new();
    let mut reserved: Vec<&str> = Vec::new();
    let mut windows = Windows::default();
    let mut next_id = 0;
    loop {
        let may: Vec<&str> = hosts
            .iter()
            .map(String::as_str)
            .filter(|h| !failed.contains(h) && windows.has(h, need))
            .collect();
        let first = ticket.first_for(&may)?;
        for host in hosts.iter().map(String::as_str) {
            if failed.contains(&host) {
                continue;
            }
            let ask = first.iter().any(|h| h == host);
            let at = waiting.iter().position(|w| w.1 == host);
            if ask && at.is_none() {
                waiting.push((
                    next_id,
                    host,
                    Lock::request(host, owner, next_id, tx.clone())?,
                ));
                next_id += 1;
            } else if let (false, Some(i)) = (ask, at) {
                waiting.remove(i);
            }
            if may.contains(&host) {
                reserved.retain(|h| *h != host);
            } else if !reserved.contains(&host) {
                reserved.push(host);
                println!(
                    "not waiting on {host} for now: its nightly benchmark series runs or starts \
                     within {} min",
                    need.as_secs() / 60
                );
            }
        }
        if failed.len() == hosts.len() {
            return Err(format!("cannot take the lock on {}", hosts.join(" or ")));
        }
        let Ok((id, line)) = rx.recv_timeout(POLL) else {
            continue;
        };
        // Lines of a request given up meanwhile are left out.
        let Some(i) = waiting.iter().position(|w| w.0 == id) else {
            continue;
        };
        let host = waiting[i].1;
        match line.as_deref() {
            Some("locked") => {
                let (_, host, lock) = waiting.swap_remove(i);
                if has_window(host, need) {
                    return Ok((host.to_owned(), lock));
                }
            }
            Some(line) => {
                if let Some(holder) = line.strip_prefix("busy") {
                    println!("waiting for the lock on {host} (held by{holder})");
                }
            }
            None => {
                println!("cannot take the lock on {host}");
                waiting.remove(i);
                failed.push(host);
            }
        }
    }
}

/// [`free_until`] of the machines a pair waits for, asked again every [`RECHECK`].
#[derive(Default)]
struct Windows(HashMap<String, (Instant, bool, Duration)>);

impl Windows {
    /// [`has_window`], at most every [`RECHECK`] per machine and need.
    fn has(&mut self, host: &str, need: Duration) -> bool {
        if let Some((at, free, n)) = self.0.get(host)
            && at.elapsed() < RECHECK
            && *n == need
        {
            return *free;
        }
        let free = has_window(host, need);
        self.0.insert(host.to_owned(), (Instant::now(), free, need));
        free
    }
}

/// Whether a pair may wait for `host` now: at least `need` is left before its nightly series.
fn has_window(host: &str, need: Duration) -> bool {
    match free_until(host) {
        Ok(None) => true,
        Ok(Some(until)) => SystemTime::now() + need <= until,
        Err(e) => {
            println!("{e}");
            false
        }
    }
}

/// Until when a pair on `host` may run without delaying its nightly benchmark series (`None`:
/// the machine runs none).
fn free_until(host: &str) -> Result<Option<SystemTime>> {
    if !crate::devenv::runs_nightly(host) {
        return Ok(None);
    }
    let out = command_output(Command::new("ssh").args([host, "hybrid-bench free-until"]))?;
    match out.as_str() {
        "none" => Ok(None),
        n => n
            .parse::<u64>()
            .map(|s| Some(UNIX_EPOCH + Duration::from_secs(s)))
            .map_err(|_| {
                format!("{host}: hybrid-bench free-until printed {n:?} (provision it again)")
            }),
    }
}

/// The measured A/A spread, if configured for this host.
fn noise(host: &str) -> String {
    let key = if crate::devenv::runs_nightly(host) {
        "HYBRID_NIGHTLY_NOISE"
    } else if std::env::var("HYBRID_AB_HOST").is_ok_and(|h| h == host) {
        "HYBRID_AB_NOISE"
    } else {
        return "unknown".into();
    };
    std::env::var(key).unwrap_or_else(|_| "unknown".into())
}

/// Reads the arguments before `--`.
fn parse<'a>(own: &[&'a str]) -> Result<Options<'a>> {
    let mut o = Options {
        sides: Vec::new(),
        rules: [Vec::new(), Vec::new()],
        layers: [None, None],
        rounds: ROUNDS,
        rounds_given: false,
        until: None,
        max_rounds: MAX_ROUNDS,
        hosts: ab_hosts(),
    };
    let mut it = own.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().copied().ok_or(format!("{arg} needs a value"));
        let count = |v: &str| {
            v.parse()
                .ok()
                .filter(|n| *n >= 1)
                .ok_or(format!("{arg} needs a number (1 or more)"))
        };
        match *arg {
            "--rounds" => {
                o.rounds = count(value()?)?;
                o.rounds_given = true;
            }
            "--max-rounds" => o.max_rounds = count(value()?)?,
            "--until" => {
                let v = value()?;
                o.until = Some(
                    v.parse()
                        .ok()
                        .filter(|p: &f64| *p > 0.0)
                        .ok_or("--until needs a percentage above 0")?,
                );
            }
            "--a-rule" | "--b-rule" => {
                let rule = value()?;
                if !rule.contains('=') {
                    return Err(format!("{arg} needs <key>=<value>"));
                }
                o.rules[usize::from(*arg == "--b-rule")].push(rule.to_owned());
            }
            "--a-layer" | "--b-layer" => {
                let dir = std::fs::canonicalize(value()?)
                    .map_err(|e| format!("{arg}: {e}"))?
                    .to_string_lossy()
                    .into_owned();
                o.layers[usize::from(*arg == "--b-layer")] = Some(dir);
            }
            "--host" => o.hosts = vec![value()?.to_owned()],
            other => o.sides.push(other),
        }
    }
    if o.hosts.is_empty() {
        return Err("give --host or configure HYBRID_AB_HOST".into());
    }
    if o.until.is_some() && o.max_rounds < o.rounds {
        return Err("--max-rounds must not be below --rounds".into());
    }
    Ok(o)
}

/// Checks the command both sides run; `ab` itself sets which binary runs.
fn check_inner(inner: &[&str]) -> Result<&'static str> {
    let kind = match inner.first() {
        Some(&"loadtest") => "loadtest",
        Some(&"bench") => "bench",
        Some(&"pregen") => return Ok("pregen"),
        Some(&"micro") => return Ok("micro"),
        _ => {
            return Err(
                "ab runs `loadtest <args>`, `bench <scenario>... <args>`, `pregen <args>` \
                        or `micro -p <package> --bench <name> [<filter>]`"
                    .into(),
            );
        }
    };
    if let Some(arg) = inner.iter().find(|a| {
        [
            "--binary",
            "--no-deploy",
            "--publish",
            "--repeat",
            "weak",
            "all",
        ]
        .contains(a)
            || (kind == "bench" && ["pregen", "proxy"].contains(a))
    }) {
        return Err(format!(
            "ab: {arg} is not possible in an A/B pair (ab deploys the two server binaries itself; \
             pregen and proxy measure other binaries, all takes hours)"
        ));
    }
    Ok(kind)
}

/// What a side builds from a revision: the server with a profile, or a micro bench binary.
#[derive(Clone, Copy)]
enum Target<'a> {
    Server(&'static str),
    Micro(&'a micro::Args),
}

/// A side as a binary: an existing file as it is, else a git revision built for `target` in
/// the worktree target/ab/tree (cached per commit and target in target/ab/bin).
fn side(
    root: &Path,
    label: &'static str,
    name: &str,
    rules: Vec<String>,
    target: Target,
) -> Result<Side> {
    let shown = |name: String| {
        if rules.is_empty() {
            name
        } else {
            format!("{name} with {}", rules.join(", "))
        }
    };
    let file = PathBuf::from(name);
    if file.is_file() {
        return Ok(Side {
            label,
            name: shown(name.to_owned()),
            binary: file,
            rules,
            layer: None,
        });
    }
    let commit = git(
        root,
        &[
            "rev-parse",
            "--short=12",
            "--verify",
            &format!("{name}^{{commit}}"),
        ],
    )
    .map_err(|_| format!("{name}: neither a file nor a git revision"))?;
    let (dir, file) = match target {
        Target::Server("release-fast") => (commit.clone(), "hybrid"),
        Target::Server(p) => (format!("{commit}-{p}"), "hybrid"),
        Target::Micro(m) => (m.dir(&commit), "bench"),
    };
    let binary = root.join("target/ab/bin").join(dir).join(file);
    if !binary.is_file() {
        build(root, &commit, &binary, target)?;
    }
    Ok(Side {
        label,
        name: shown(format!("{name} = {commit}")),
        binary,
        rules,
        layer: None,
    })
}

/// Builds `commit` in the reused worktree target/ab/tree and copies the binary to `dest`: on the
/// build box when `buildbox-run` reaches it (a measurement never waits for a build on the busy
/// container), else here in the worktree's own target directory (unchanged files keep their
/// build). Both use the pinned toolchain and the same profile, so the binaries are alike.
fn build(root: &Path, commit: &str, dest: &Path, target: Target) -> Result<()> {
    let tree = root.join("target/ab/tree");
    let tree_arg = tree.to_string_lossy();
    if tree.join(".git").exists() {
        git(&tree, &["checkout", "--quiet", "--detach", commit])?;
    } else {
        git(
            root,
            &["worktree", "add", "--quiet", "--detach", &tree_arg, commit],
        )?;
    }
    let dir = dest.parent().ok_or("no binary directory")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let (script, what) = match target {
        // The remote command prints where the binary is, as its last line.
        Target::Server(profile) => (
            format!(
                "cargo {} >&2 && echo \"$(realpath \"${{CARGO_TARGET_DIR:-target}}\")/{profile}/hybrid\"",
                build_args(profile).join(" ")
            ),
            profile.to_owned(),
        ),
        Target::Micro(m) => (m.remote_script(), m.shown()),
    };
    if build_on_box(&tree, commit, dest, &script, &what)? {
        return Ok(());
    }
    println!("== building {commit} ({what}) in {tree_arg}");
    let profile = match target {
        Target::Server(profile) => profile,
        Target::Micro(m) => {
            let built = m.build_local(&tree)?;
            std::fs::copy(&built, dest).map_err(|e| format!("{}: {e}", built.display()))?;
            return Ok(());
        }
    };
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    crate::devenv::run(
        Command::new(cargo)
            .current_dir(&tree)
            .env_remove("CARGO_TARGET_DIR")
            .args(build_args(profile)),
    )?;
    let built = tree.join("target").join(profile).join("hybrid");
    std::fs::copy(&built, dest).map_err(|e| format!("{}: {e}", built.display()))?;
    Ok(())
}

/// The cargo arguments of a side's build: release with the allocator of the published builds
/// (`release-allocator`), release-fast without it.
fn build_args(profile: &str) -> Vec<&str> {
    let mut args = vec!["build", "--locked", "--profile", profile, "-p", "hybrid"];
    if profile == "release" {
        args.extend(["--features", "release-allocator"]);
    }
    args
}

/// Builds the checked-out `tree` with `buildbox-run --remote` running `script` (which prints
/// the binary's path as its last line) and fetches the binary into `dest`. False when there is
/// no build box (no `buildbox-run`, box offline: exit 255), so the caller builds here; a
/// failing build is an error.
fn build_on_box(tree: &Path, commit: &str, dest: &Path, script: &str, what: &str) -> Result<bool> {
    println!("== building {commit} ({what}) on the build box");
    let out = match Command::new("buildbox-run")
        .current_dir(tree)
        .args(["--remote", "bash", "-c", script])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
    {
        Ok(out) => out,
        Err(e) => {
            println!("   no build box ({e})");
            return Ok(false);
        }
    };
    if out.status.code() == Some(255) {
        println!("   the build box is not available");
        return Ok(false);
    }
    if !out.status.success() {
        return Err(format!("build of {commit} on the build box failed"));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let path = stdout
        .lines()
        .last()
        .ok_or("the build box named no binary")?;
    let host = std::env::var("BUILDBOX_HOST").unwrap_or_else(|_| "hybrid-buildbox".to_owned());
    let file = std::fs::File::create(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let fetched = Command::new("ssh")
        .args([host.as_str(), "cat", path])
        .stdout(file)
        .status()
        .map_err(|e| format!("ssh: {e}"))?;
    let size = std::fs::metadata(dest).map_or(0, |m| m.len());
    if !fetched.success() || size == 0 {
        let _ = std::fs::remove_file(dest);
        return Err(format!("could not fetch {path} from {host}"));
    }
    set_executable(dest)
}

fn set_executable(file: &Path) -> Result<bool> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(true)
}

/// Where the inner command writes its result directories: `loadtest` and `bench` write under
/// `<root>/target`, whatever `CARGO_TARGET_DIR` says.
fn results_dir(root: &Path, kind: &str) -> PathBuf {
    root.join("target").join(kind)
}

/// Runs the inner command once with the side's binary as the Hybrid server, under the lock
/// `ab` holds, and returns its result (`hybrid.json` of a load test, `results.json` of a
/// suite).
fn measure(root: &Path, host: &str, pair: &Pair, side: &Side) -> Result<Value> {
    let (kind, inner, binary) = (pair.kind, pair.inner, &side.binary);
    for file in [&pair.xtask, binary] {
        if !file.is_file() {
            return Err(format!(
                "ab: {} is gone from the run directory (deleted while the pair ran): no result \
                 for this pair",
                file.display()
            ));
        }
    }
    if let Some((args, _)) = &pair.pregen {
        return pregen::measure(host, args, side.label);
    }
    if let Some(args) = &pair.micro {
        return micro::measure(host, args, side.label);
    }
    let results = results_dir(root, kind);
    let before = newest(&results);
    let mut cmd = Command::new(&pair.xtask);
    cmd.current_dir(root)
        .env("HYBRID_BENCH_HOST", host)
        .env(loadtest::LOCK_HELD, host)
        .args(inner);
    if !inner.contains(&"--limits") {
        cmd.args(["--limits", LIMITS]);
    }
    // Only the servers the binary runs, unless the command names others: the references would
    // measure the same thing on both sides.
    match kind {
        "loadtest" if !inner.contains(&"--server") => cmd.args(["--server", "hybrid"]),
        "bench" if !inner.contains(&"--servers") => cmd.args(["--servers", "hybrid,hybrid-paper"]),
        _ => &mut cmd,
    };
    if kind == "loadtest" {
        // The regression gate compares with the machine's history, the pair compares A with B.
        cmd.arg("--binary").arg(binary).arg("--no-gate");
        for rule in &side.rules {
            cmd.args(["--rule", rule]);
        }
        if let Some(layer) = &side.layer {
            cmd.args(["--layer", layer]);
        }
    } else {
        let file = std::fs::File::open(binary).map_err(|e| format!("{}: {e}", binary.display()))?;
        crate::devenv::run(
            Command::new("ssh")
                .args([host, "hybrid-deploy", "30901"])
                .stdin(Stdio::from(file)),
        )?;
        loadtest::bench_cmd(host, &["stop", "hybrid"])?;
        cmd.arg("--no-deploy");
    }
    // A failed run (a crash, a timeout) is part of the comparison: its result is kept.
    if let Err(e) = crate::devenv::run(&mut cmd) {
        println!("   run failed: {e}");
    }
    let name = if kind == "loadtest" {
        "hybrid.json"
    } else {
        "results.json"
    };
    let Some(dir) = newest(&results).filter(|d| Some(d) != before.as_ref()) else {
        println!(
            "   no result: no new result directory in {}",
            results.display()
        );
        return Ok(Value::Null);
    };
    match crate::read_json(&dir.join(name)) {
        Ok(v) => Ok(v),
        Err(e) => {
            println!("   no result: {e}");
            Ok(Value::Null)
        }
    }
}

/// The run directory of a pair: copies of the xtask binary and of both server binaries, outside
/// any `target` directory, so a cleanup of `target` directories during the hours a pair may
/// wait for its lock takes nothing it needs. Under `HYBRID_AB_RUNS` (default
/// `<root>/.scratch/ab-runs`), named `<time>-<pid>`; deleted when the pair ends, also on an
/// error. Directories of pairs whose process is gone (killed) are deleted by the next pair.
struct RunDir {
    dir: PathBuf,
}

impl RunDir {
    fn create(root: &Path) -> Result<Self> {
        let base = std::env::var_os("HYBRID_AB_RUNS")
            .map_or_else(|| root.join(".scratch/ab-runs"), PathBuf::from);
        if base.components().any(|c| c.as_os_str() == "target") {
            return Err(format!(
                "ab: the run directory {} must not be inside a `target` directory \
                 (HYBRID_AB_RUNS)",
                base.display()
            ));
        }
        for old in std::fs::read_dir(&base).into_iter().flatten().flatten() {
            let path = old.path();
            let pid = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.rsplit_once('-'))
                .and_then(|(_, pid)| pid.parse::<u32>().ok());
            if pid.is_some_and(|p| !Path::new(&format!("/proc/{p}")).exists()) {
                let _ = std::fs::remove_dir_all(&path);
            }
        }
        let stamp = command_output(Command::new("date").args(["-u", "+%Y%m%dT%H%M%SZ"]))?;
        let dir = base.join(format!("{stamp}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Self { dir })
    }

    /// Copies `file` into the run directory as `name` (executable) and returns the copy.
    fn stage(&self, file: &Path, name: &str) -> Result<PathBuf> {
        let dest = self.dir.join(name);
        std::fs::copy(file, &dest)
            .map_err(|e| format!("{} -> {}: {e}", file.display(), dest.display()))?;
        set_executable(&dest)?;
        Ok(dest)
    }
}

impl Drop for RunDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The newest result directory (they are named by UTC time).
fn newest(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .max()
}

fn machine_line(host: &str, hw: &Value) -> String {
    format!(
        "machine: {host}: {}; kernel {}; governor {}; {} ({} CPUs, {} MiB)",
        hw["cpu_model"].as_str().unwrap_or("?"),
        hw["kernel"].as_str().unwrap_or("?"),
        hw["governor"].as_str().unwrap_or("not recorded"),
        hw["virtualisation"].as_str().unwrap_or("?"),
        hw["cpus"],
        hw["mem_mib"],
    )
}

/// The suffix of compared shares (percent of a count) that may sit near zero, where a relative
/// interval says nothing: they stay out of the stopping rule.
const SHARE: &str = "(% share)";

/// The suffix of compared tail values (MSPT p99 and max of a few rare ticks): shown, but they
/// stay out of the stopping rule, whose interval they would keep wide.
const TAIL: &str = "(tail)";

/// The compared numbers of one run: name, value.
fn metrics(kind: &str, result: &Value) -> Vec<(String, Option<f64>)> {
    let mut out = Vec::new();
    if kind == "pregen" {
        return pregen::metrics(result);
    }
    if kind == "micro" {
        return micro::metrics(result);
    }
    if kind == "loadtest" {
        for s in result["steps"].as_array().into_iter().flatten() {
            // Steps with the same players but other movements are told apart by the movement.
            let n = match s["movement"].as_str() {
                Some(m) if !m.is_empty() => format!("{} players {m}", s["target"]),
                _ => format!("{} players", s["target"]),
            };
            out.push((format!("{n}: MSPT p50"), s["mspt"]["p50"].as_f64()));
            out.push((format!("{n}: MSPT p95"), s["mspt"]["p95"].as_f64()));
            // Plugin scenarios (`--scenario plugin-writes`): the tail of the ticks and the
            // plugin's own time; its failed writes are a share near zero.
            let plugin = &s["plugin"];
            if plugin.is_object() {
                out.push((format!("{n}: MSPT p99"), s["mspt"]["p99"].as_f64()));
                let jitter = s["mspt"]["stddev"].as_f64();
                out.push((format!("{n}: tick jitter (stddev ms)"), jitter));
                for (label, key) in [
                    ("plugin callback us mean", "callback_us_mean"),
                    ("plugin callback us p99", "callback_us_p99"),
                    ("plugin callback ms per s", "callback_ms_per_s"),
                    ("plugin writes per s", "writes_per_s"),
                ] {
                    out.push((format!("{n}: {label}"), plugin[key].as_f64()));
                }
                let failed = plugin["failed_percent"].as_f64();
                out.push((format!("{n}: plugin writes failed {SHARE}"), failed));
            }
            let chunks = s["bots"]["chunks_per_s"].as_f64();
            out.push((format!("{n}: chunks/s"), chunks));
            out.push((format!("{n}: RSS MiB"), s["server"]["rss_mib"].as_f64()));
            let full_view = s["bots"]["full_view_ms_p95"].as_f64();
            out.push((format!("{n}: full view ms p95"), full_view));
            let near_wait = s["bots"]["near_chunk_ms_p95"].as_f64();
            out.push((format!("{n}: near chunk wait ms p95"), near_wait));
            // Only the hop pattern measures the wait after a teleport.
            if let Some(hop) = s["bots"]["hop_ms_p95"].as_f64() {
                out.push((format!("{n}: hop ms p95"), Some(hop)));
            }
            // Shares near zero: shown, but outside the stopping rule (see `widest_interval`).
            let work = &s["server"]["chunk_work"];
            for (label, value) in [
                ("near chunks missing", &s["bots"]["near_missing_percent"]),
                ("chunks sent twice", &s["bots"]["chunks_duplicate_percent"]),
                (
                    "chunks dropped within 1 s",
                    &s["bots"]["chunks_short_lived_percent"],
                ),
                ("chunk work wasted", &work["wasted_percent"]),
                ("chunks reloaded", &work["reloaded_percent"]),
            ] {
                out.push((format!("{n}: {label} {SHARE}"), value.as_f64()));
            }
        }
        out.push(("steal %".into(), result["load"]["steal_percent"].as_f64()));
    } else {
        for (scenario, entry) in result["scenarios"].as_object().into_iter().flatten() {
            let unit = entry["headline"]["unit"].as_str().unwrap_or_default();
            for (server, r) in entry["results"].as_object().into_iter().flatten() {
                let name = format!("{scenario} {server} ({unit})");
                out.push((name, r["headline"].as_f64()));
                // The publish gate also judges the MSPT p95 of these scenarios: a tick time
                // distribution can change behind an unchanged mean.
                if r["mspt"].is_object() {
                    let mspt = |key: &str| r["mspt"][key].as_f64();
                    out.push((format!("{scenario} {server}: MSPT p95"), mspt("p95")));
                    out.push((format!("{scenario} {server}: MSPT p99 {TAIL}"), mspt("p99")));
                    out.push((format!("{scenario} {server}: MSPT max {TAIL}"), mspt("max")));
                }
                let steal = r["load"]["steal_percent"].as_f64();
                out.push((format!("{scenario} {server}: steal %"), steal));
            }
        }
    }
    out
}

fn median(v: &[f64]) -> Option<f64> {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(v[n / 2]),
        _ => Some((v[n / 2 - 1] + v[n / 2]) / 2.0),
    }
}

/// Range of `v` in percent of its median.
fn spread(v: &[f64]) -> Option<f64> {
    let m = median(v).filter(|m| *m != 0.0)?;
    let (lo, hi) = v
        .iter()
        .fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(*x), h.max(*x)));
    Some((hi - lo) / m * 100.0)
}

/// Mean of `v` (empty: none).
fn mean(v: &[f64]) -> Option<f64> {
    #[allow(clippy::cast_precision_loss, reason = "a handful of runs")]
    let n = v.len() as f64;
    (!v.is_empty()).then(|| v.iter().sum::<f64>() / n)
}

/// B against A in percent of A's mean, with the half width of its 95 % confidence interval
/// (Student's t over the pooled variance of both sides): `None` until each side has a value and
/// there are 3 values in all.
#[allow(clippy::cast_precision_loss, reason = "a handful of runs")]
fn interval(a: &[f64], b: &[f64]) -> Option<(f64, f64)> {
    let (ma, mb) = (mean(a)?, mean(b)?);
    let df = (a.len() + b.len()).checked_sub(2).filter(|d| *d >= 1)?;
    if ma == 0.0 {
        return None;
    }
    let squares = |v: &[f64], m: f64| v.iter().map(|x| (x - m).powi(2)).sum::<f64>();
    let pooled = (squares(a, ma) + squares(b, mb)) / df as f64;
    let se = (pooled * (1.0 / a.len() as f64 + 1.0 / b.len() as f64)).sqrt();
    let t = T95.get(df - 1).copied().unwrap_or(1.96);
    Some(((mb - ma) / ma * 100.0, t * se / ma.abs() * 100.0))
}

/// The values of metric `name` of one side, run by run.
fn values(kind: &str, runs: &[Run], side: usize, name: &str) -> Vec<f64> {
    runs.iter()
        .filter(|r| r.side == side)
        .filter_map(|r| {
            metrics(kind, &r.result)
                .into_iter()
                .find(|(n, _)| n == name)?
                .1
        })
        .collect()
}

/// The names of the compared metrics in the order they first appear.
fn metric_names(kind: &str, runs: &[Run]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for r in runs {
        for (name, _) in metrics(kind, &r.result) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

/// The widest 95 % interval (± percent) over the compared metrics (not steal, which is the
/// machine's, nor the shares near zero) and its metric; `None` while one of them has no interval
/// yet.
fn widest_interval(kind: &str, runs: &[Run]) -> Option<(f64, String)> {
    let mut widest: Option<(f64, String)> = None;
    for name in metric_names(kind, runs) {
        if name.contains("steal") || name.ends_with(SHARE) || name.ends_with(TAIL) {
            continue;
        }
        let (_, w) = interval(&values(kind, runs, 0, &name), &values(kind, runs, 1, &name))?;
        if widest.as_ref().is_none_or(|(x, _)| w > *x) {
            widest = Some((w, name));
        }
    }
    widest
}

fn summary(
    host: &str,
    hw: &Value,
    sides: &[Side; 2],
    kind: &str,
    runs: &[Run],
    stop: &str,
) -> String {
    let show = |v: Option<f64>| v.map_or("n/a".to_owned(), |v| format!("{v:.2}"));
    let pct = |v: Option<f64>| v.map_or("n/a".to_owned(), |v| format!("{v:+.1} %"));
    let mut md = format!(
        "# A/B: {kind}\n\n- {}\n- noise on this machine (A/A): {}\n- A: {}\n- B: {}\n- order: {}\n- {stop}\n- results only compare \
         with runs on the same CPU model\n- B vs A (95 % CI): difference of the means with the half \
         width of its 95 % confidence interval; a difference inside ± that width is not shown to \
         be real\n\n| metric | A runs | B runs | A median | B median | B vs A | B vs A (95 % CI) | \
         spread A | spread B |\n|---|---|---|---|---|---|---|---|---|\n",
        machine_line(host, hw),
        noise(host),
        sides[0].name,
        sides[1].name,
        runs.iter()
            .map(|r| sides[r.side].label)
            .collect::<Vec<_>>()
            .join(" "),
    );
    for name in &metric_names(kind, runs) {
        let (va, vb) = (values(kind, runs, 0, name), values(kind, runs, 1, name));
        let list = |v: &[f64]| {
            v.iter()
                .map(|x| format!("{x:.2}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let (ma, mb) = (median(&va), median(&vb));
        let change = ma
            .zip(mb)
            .filter(|(a, _)| *a != 0.0)
            .map(|(a, b)| (b - a) / a * 100.0);
        let ci =
            interval(&va, &vb).map_or("n/a".to_owned(), |(d, w)| format!("{d:+.1} % ± {w:.1} %"));
        let _ = writeln!(
            md,
            "| {name} | {} | {} | {} | {} | {} | {ci} | {} | {} |",
            list(&va),
            list(&vb),
            show(ma),
            show(mb),
            pct(change),
            spread(&va).map_or("-".to_owned(), |v| format!("{v:.1} %")),
            spread(&vb).map_or("-".to_owned(), |v| format!("{v:.1} %")),
        );
    }
    md
}

#[cfg(test)]
mod tests {
    use super::interval;

    #[test]
    fn the_interval_narrows_with_more_runs() {
        let (d, two) = interval(&[100.0, 102.0], &[104.0, 106.0]).unwrap_or_default();
        assert!((d - 3.96).abs() < 0.01, "{d}");
        let (_, four) = interval(&[100.0, 102.0, 100.0, 102.0], &[104.0, 106.0, 104.0, 106.0])
            .unwrap_or_default();
        assert!(four < two / 2.0, "{four} vs {two}");
        assert!(interval(&[100.0], &[104.0]).is_none());
    }
}
