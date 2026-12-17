//! `cargo xtask microbench ab`: an A/B comparison of the micro benchmarks (`[[bench]]` targets
//! on `tools/microbench`) of two revisions.
//!
//! Each side builds in a worktree of its own below `<target>/microbench/` with its own target
//! directory, which stays: the next comparison rebuilds only what changed since that side's
//! last build. `.` is this checkout as it is (uncommitted changes included), built in its usual
//! target directory. Both sides build with the `release-fast` profile and all features, like
//! the CI. The benchmarks then run in rounds, side by side per bench binary and in alternating
//! order (A B, B A, ...), so a slow phase of the machine hits both sides alike. Every run gives
//! one median per benchmark; the table compares the medians of the rounds, and the robust
//! spread of a side's rounds is its noise. A change is flagged when a rank test separates the
//! rounds of the two sides and the change is larger than the noise.
//!
//! With `--host` the binaries run on that machine (copied with rsync, under its benchmark lock).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::Result;
use crate::loadtest::{Lock, command_output, git};

const USAGE: &str = "usage: cargo xtask microbench ab <A> <B> [<filter>] [-p <package>]... \
     [--rounds <n>] [--measure-ms <ms>] [--host <host>]";

/// Rounds per side unless `--rounds` says otherwise: with six, the rank test ([`differ`]) can
/// separate the sides at 1 % even with one disturbed round.
const ROUNDS: usize = 6;
/// Measuring time per benchmark and run (the harness default is 3000 ms).
const MEASURE_MS: u64 = 500;
/// The bench plugin of the plugin host's dispatch benchmark, built next to the benches.
const BENCH_PLUGIN: &str = "hybrid-bench-plugin";
const BENCH_PLUGIN_LIB: &str = "libhybrid_bench_plugin.so";
/// Where `--host` keeps the binaries and the Vanilla data the benches need.
const REMOTE_DIR: &str = "hybrid-microbench";

struct Options {
    sides: [String; 2],
    filter: Option<String>,
    packages: Vec<String>,
    rounds: usize,
    measure_ms: u64,
    host: Option<String>,
}

/// One side: its name, the tree it builds in and its built bench binaries by target name.
#[derive(Clone)]
struct Side {
    label: &'static str,
    name: String,
    tree: PathBuf,
    /// Builds in the tree's own `target/` (a worktree), not in `CARGO_TARGET_DIR`.
    own_target: bool,
    benches: BTreeMap<String, PathBuf>,
    plugin: Option<PathBuf>,
}

/// The round medians of one benchmark, in nanoseconds, per side.
type Results = BTreeMap<String, [Vec<f64>; 2]>;

pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    match args {
        ["ab", rest @ ..] => ab(root, &parse(rest)?),
        _ => Err(USAGE.to_owned()),
    }
}

fn parse(args: &[&str]) -> Result<Options> {
    let mut sides = Vec::new();
    let mut o = Options {
        sides: [String::new(), String::new()],
        filter: None,
        packages: Vec::new(),
        rounds: ROUNDS,
        measure_ms: MEASURE_MS,
        host: None,
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().map(|v| (*v).to_owned()).ok_or(USAGE.to_owned());
        match *arg {
            "-p" | "--package" => o.packages.push(value()?),
            "--rounds" => {
                o.rounds = value()?
                    .parse()
                    .ok()
                    .filter(|n| *n >= 2)
                    .ok_or("--rounds needs a number (2 or more)")?;
            }
            "--measure-ms" => {
                o.measure_ms = value()?
                    .parse()
                    .map_err(|_| "--measure-ms needs a number")?;
            }
            "--host" => o.host = Some(value()?),
            a if a.starts_with('-') => return Err(USAGE.to_owned()),
            a if sides.len() < 2 => sides.push(a.to_owned()),
            a if o.filter.is_none() => o.filter = Some(a.to_owned()),
            _ => return Err(USAGE.to_owned()),
        }
    }
    let [a, b] = <[String; 2]>::try_from(sides).map_err(|_| USAGE.to_owned())?;
    o.sides = [a, b];
    Ok(o)
}

fn ab(root: &Path, o: &Options) -> Result<()> {
    let out = crate::target_dir(root).join("microbench");
    let mut a = prepare(root, &out, "A", &o.sides[0], 0)?;
    build(&mut a, o)?;
    // The same revision twice (an A/A run: the noise of the machine) builds once.
    let b = if commit(root, &o.sides[0]) == commit(root, &o.sides[1]) {
        Side {
            label: "B",
            ..a.clone()
        }
    } else {
        let mut b = prepare(root, &out, "B", &o.sides[1], 1)?;
        build(&mut b, o)?;
        b
    };
    let sides = [a, b];
    let runner = Runner::new(root, o, &sides)?;
    let machine = runner.machine()?;
    println!("{machine}");
    let started = std::time::Instant::now();
    let (results, failed) = runner.rounds(o, &sides);
    let after = format!(
        "{} (the runs took {:.1} min)",
        runner.machine()?,
        started.elapsed().as_secs_f64() / 60.0
    );
    let mut table = table(o, &sides, &machine, &after, &results);
    for failure in &failed {
        let _ = writeln!(table, "\nFailed: {failure}");
    }
    let stamp = command_output(Command::new("date").args(["-u", "+%Y%m%dT%H%M%SZ"]))?;
    let file = out.join("runs").join(stamp).join("summary.md");
    crate::write(&file, &table)?;
    println!("\n{table}\nwrote {}", file.display());
    Ok(())
}

/// The commit of side `name` (`.` for this checkout).
fn commit(root: &Path, name: &str) -> Option<String> {
    if name == "." {
        return Some(".".to_owned());
    }
    git(
        root,
        &["rev-parse", "--verify", &format!("{name}^{{commit}}")],
    )
    .ok()
}

/// The side `name`: `.` is this checkout, anything else a revision checked out in the side's
/// own worktree (made on first use; its `target/` stays).
fn prepare(root: &Path, out: &Path, label: &'static str, name: &str, i: usize) -> Result<Side> {
    if name == "." {
        return Ok(Side {
            label,
            name: "this checkout".to_owned(),
            tree: root.to_path_buf(),
            own_target: false,
            benches: BTreeMap::new(),
            plugin: None,
        });
    }
    let sha = git(
        root,
        &["rev-parse", "--verify", &format!("{name}^{{commit}}")],
    )
    .map_err(|_| format!("{name}: not a git revision"))?;
    let tree = out.join(["a", "b"][i]);
    if tree.join(".git").exists() {
        git(&tree, &["checkout", "--quiet", "--force", "--detach", &sha])?;
        git(&tree, &["clean", "--quiet", "-fd"])?;
    } else {
        let _ = git(root, &["worktree", "prune"]);
        let path = tree.to_str().ok_or("worktree path is not UTF-8")?;
        git(
            root,
            &[
                "worktree", "add", "--quiet", "--detach", "--force", path, &sha,
            ],
        )?;
    }
    Ok(Side {
        label,
        name: format!("{name} = {}", &sha[..12.min(sha.len())]),
        tree,
        own_target: true,
        benches: BTreeMap::new(),
        plugin: None,
    })
}

/// Builds the bench binaries of `side` (and the bench plugin, if the side has it).
fn build(side: &mut Side, o: &Options) -> Result<()> {
    println!(
        "== {}: building {} in {}",
        side.label,
        side.name,
        side.tree.display()
    );
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let own_target = side.own_target;
    let mut cmd = Command::new(&cargo);
    cmd.current_dir(&side.tree)
        .args([
            "bench",
            "--no-run",
            "--profile",
            "release-fast",
            "--all-features",
        ])
        .arg("--message-format=json-render-diagnostics")
        .stderr(Stdio::inherit());
    if o.packages.is_empty() {
        cmd.arg("--workspace");
    }
    for p in &o.packages {
        cmd.args(["-p", p]);
    }
    if own_target {
        cmd.env_remove("CARGO_TARGET_DIR");
    }
    let output = cmd.output().map_err(|e| format!("{cmd:?}: {e}"))?;
    if !output.status.success() {
        return Err(format!("{}: building the benches failed", side.name));
    }
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Ok(msg) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let is_bench = msg["target"]["kind"]
            .as_array()
            .is_some_and(|k| k.iter().any(|k| k == "bench"));
        if let (true, Some(exe)) = (is_bench, msg["executable"].as_str()) {
            let name = msg["target"]["name"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            side.benches.insert(name, PathBuf::from(exe));
        }
    }
    let wants_plugin =
        o.packages.is_empty() || o.packages.iter().any(|p| p == "hybrid-plugin-host");
    let has_plugin = side
        .tree
        .join("crates/hybrid-plugin-host/tests/plugins/bench/Cargo.toml")
        .is_file();
    if wants_plugin && has_plugin {
        let mut cmd = Command::new(&cargo);
        cmd.current_dir(&side.tree).args([
            "build",
            "-q",
            "--profile",
            "release-fast",
            "-p",
            BENCH_PLUGIN,
        ]);
        if own_target {
            cmd.env_remove("CARGO_TARGET_DIR");
        }
        crate::devenv::run(&mut cmd)?;
        let target = if own_target {
            side.tree.join("target")
        } else {
            crate::target_dir(&side.tree)
        };
        side.plugin = Some(target.join("release-fast").join(BENCH_PLUGIN_LIB));
    }
    println!(
        "   {} bench binaries: {}",
        side.benches.len(),
        side.benches.keys().cloned().collect::<Vec<_>>().join(", ")
    );
    Ok(())
}

/// Where the benchmarks run: here or on `--host` (under its benchmark lock).
struct Runner {
    host: Option<String>,
    /// This checkout's folder on `host` (below its home), so runs from different checkouts
    /// never overwrite each other's binaries.
    remote: String,
    cache: PathBuf,
    _lock: Option<Lock>,
}

impl Runner {
    fn new(root: &Path, o: &Options, sides: &[Side; 2]) -> Result<Self> {
        let cache = std::env::var_os("HYBRID_CACHE").map_or_else(
            || crate::target_dir(root).join("vanilla-cache"),
            PathBuf::from,
        );
        let Some(host) = &o.host else {
            return Ok(Self {
                host: None,
                remote: String::new(),
                cache,
                _lock: None,
            });
        };
        // Copied before the lock is taken: the lock is held only while the benchmarks run.
        let remote = remote_dir(root);
        for side in sides {
            let dir = format!("{remote}/{}", side.label);
            crate::devenv::run(Command::new("ssh").args([host, &format!("mkdir -p {dir}")]))?;
            // Under the target name, so the next comparison sends only what changed.
            let files = side.benches.iter().map(|(name, exe)| (exe, name.as_str()));
            for (file, name) in files.chain(side.plugin.iter().map(|p| (p, BENCH_PLUGIN_LIB))) {
                crate::devenv::run(
                    Command::new("rsync")
                        .arg("-a")
                        .arg(file)
                        .arg(format!("{host}:{dir}/{name}")),
                )?;
            }
        }
        let lock = Lock::take(
            host,
            &format!("xtask microbench ab from {}", root.display()),
        )?;
        Ok(Self {
            host: Some(host.clone()),
            remote,
            cache,
            _lock: Some(lock),
        })
    }

    /// The machine: CPU model, CPUs and load.
    fn machine(&self) -> Result<String> {
        let script = "printf '%s; %s CPUs; load %s' \"$(grep -m1 'model name' /proc/cpuinfo \
                      | cut -d: -f2 | sed 's/^ //')\" \"$(nproc)\" \"$(cut -d' ' -f1-3 /proc/loadavg)\"";
        let text = match &self.host {
            Some(host) => command_output(Command::new("ssh").args([host, script]))?,
            None => command_output(Command::new("sh").args(["-c", script]))?,
        };
        Ok(format!(
            "machine: {}: {text}",
            self.host.as_deref().unwrap_or("this machine")
        ))
    }

    /// Runs the bench binary `bench` of `side` once; the median of every benchmark in ns.
    fn once(&self, o: &Options, side: &Side, bench: &str) -> Result<Vec<(String, f64)>> {
        let Some(exe) = side.benches.get(bench) else {
            return Ok(Vec::new());
        };
        let filter = o.filter.clone().unwrap_or_default();
        let measure = o.measure_ms.to_string();
        let stdout = if let Some(host) = &self.host {
            let dir = format!("$HOME/{}/{}", self.remote, side.label);
            let plugin = side.plugin.as_ref().map_or(String::new(), |_| {
                format!("HYBRID_BENCH_PLUGIN={dir}/{BENCH_PLUGIN_LIB} ")
            });
            let script = format!(
                "cd {dir} && MICROBENCH_MEASURE_MS={measure} HYBRID_CACHE=$HOME/{REMOTE_DIR}/cache \
                 {plugin}./{bench} --bench '{}'",
                filter.replace('\'', "")
            );
            command_output(Command::new("ssh").args([host, &script]))?
        } else {
            let mut cmd = Command::new(exe);
            cmd.current_dir(&side.tree)
                .args(["--bench", &filter])
                .env("MICROBENCH_MEASURE_MS", &measure)
                .env("HYBRID_CACHE", &self.cache)
                .stderr(Stdio::inherit());
            if let Some(plugin) = &side.plugin {
                cmd.env("HYBRID_BENCH_PLUGIN", plugin);
            }
            command_output(&mut cmd)?
        };
        Ok(stdout.lines().filter_map(parse_line).collect())
    }

    /// All rounds: per round and bench binary both sides, in alternating order. A binary
    /// whose first run on a side measured nothing (the filter matches none of its benchmarks)
    /// is not run again on that side.
    /// Returns the results and the failed runs.
    fn rounds(&self, o: &Options, sides: &[Side; 2]) -> (Results, Vec<String>) {
        let mut names: Vec<&String> = sides[0].benches.keys().collect();
        for name in sides[1].benches.keys() {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        let mut results = Results::new();
        let mut idle = [Vec::new(), Vec::new()];
        let mut failed = Vec::new();
        for round in 0..o.rounds {
            let order = if round % 2 == 0 { [0, 1] } else { [1, 0] };
            println!("== round {}/{}", round + 1, o.rounds);
            for bench in &names {
                for i in order {
                    if idle[i].contains(bench) {
                        continue;
                    }
                    // A failing bench binary is reported, the others still run.
                    let measured = self.once(o, &sides[i], bench).unwrap_or_else(|e| {
                        println!("   {} {bench}: failed: {e}", sides[i].label);
                        failed.push(format!("{} `{bench}`: {e}", sides[i].label));
                        Vec::new()
                    });
                    if measured.is_empty() {
                        idle[i].push(*bench);
                    }
                    for (name, ns) in measured {
                        println!("   {} {name}: {}", sides[i].label, show_ns(ns));
                        results.entry(name).or_default()[i].push(ns);
                    }
                }
            }
        }
        (results, failed)
    }
}

/// The folder of this checkout's binaries on `--host`, below its home.
fn remote_dir(root: &Path) -> String {
    let checkout: String = root
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    format!("{REMOTE_DIR}/{}", checkout.trim_matches('-'))
}

/// A result line of the harness: `<name> time: [<min> <median> <max>] (<n> samples)`.
pub(crate) fn parse_line(line: &str) -> Option<(String, f64)> {
    let (name, rest) = line.split_once(" time: [")?;
    let median = rest.split_whitespace().nth(1)?;
    Some((name.trim().to_owned(), parse_duration(median)?))
}

/// A `Debug`-printed `Duration` (`850ns`, `12.5µs`, `1.2ms`, `3.4s`) in nanoseconds.
fn parse_duration(text: &str) -> Option<f64> {
    let units = [("ns", 1.0), ("µs", 1e3), ("ms", 1e6), ("s", 1e9)];
    let (number, scale) = units
        .iter()
        .find_map(|(unit, scale)| Some((text.strip_suffix(unit)?, *scale)))?;
    number.parse::<f64>().ok().map(|n| n * scale)
}

fn show_ns(ns: f64) -> String {
    match ns {
        n if n >= 1e9 => format!("{:.3} s", n / 1e9),
        n if n >= 1e6 => format!("{:.3} ms", n / 1e6),
        n if n >= 1e3 => format!("{:.3} µs", n / 1e3),
        n => format!("{n:.1} ns"),
    }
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

/// The robust spread of `v` in percent of its median: 1.4826 × the median absolute deviation
/// (the standard deviation for normal noise, unmoved by a single disturbed round).
fn noise(v: &[f64]) -> Option<f64> {
    let m = median(v).filter(|m| *m > 0.0)?;
    let deviations: Vec<f64> = v.iter().map(|x| (x - m).abs()).collect();
    Some(1.4826 * median(&deviations)? / m * 100.0)
}

/// Whether the rounds of `a` and `b` differ by a two-sided Mann-Whitney U test at 1 %
/// (normal approximation; for 6 rounds per side: at most 2 of the 36 pairs the other way).
fn differ(a: &[f64], b: &[f64]) -> bool {
    let (n, m) = (a.len() as f64, b.len() as f64);
    if n < 2.0 || m < 2.0 {
        return false;
    }
    let u: f64 = a
        .iter()
        .flat_map(|x| b.iter().map(move |y| (x, y)))
        .map(|(x, y)| match y.total_cmp(x) {
            std::cmp::Ordering::Less => 1.0,
            std::cmp::Ordering::Equal => 0.5,
            std::cmp::Ordering::Greater => 0.0,
        })
        .sum();
    let mean = n * m / 2.0;
    let sd = (n * m * (n + m + 1.0) / 12.0).sqrt();
    ((u - mean) / sd).abs() >= 2.576
}

/// The verdict of one benchmark: `faster`/`SLOWER` when the rounds differ ([`differ`]) and the
/// change exceeds the noise, `~` otherwise.
fn verdict(a: &[f64], b: &[f64], change: f64, noise: f64) -> &'static str {
    if change.abs() <= noise || !differ(a, b) {
        "~"
    } else if change < 0.0 {
        "**faster**"
    } else {
        "**SLOWER**"
    }
}

fn table(o: &Options, sides: &[Side; 2], machine: &str, after: &str, results: &Results) -> String {
    let mut md = format!(
        "# Micro benchmarks A/B\n\n- {machine}\n- after the runs: {after}\n- A: {}\n- B: {}\n\
         - {} rounds per side (A B, B A, ...), {} ms measuring time per benchmark and run{}\n\
         - change: median of B's round medians against A's; noise: robust spread of a side's \
         round medians (1.4826 × median absolute deviation, the larger side); flagged when a rank \
         test (Mann-Whitney U, p < 1 %) separates the rounds and the change exceeds the noise\n\n\
         | benchmark | A | B | change | noise | |\n|---|---:|---:|---:|---:|---|\n",
        sides[0].name,
        sides[1].name,
        o.rounds,
        o.measure_ms,
        o.filter
            .as_ref()
            .map_or(String::new(), |f| format!(", filter `{f}`")),
    );
    for (name, [a, b]) in results {
        let (ma, mb) = (median(a), median(b));
        let _ = match (ma, mb) {
            (Some(ma), Some(mb)) if ma > 0.0 => {
                let change = (mb - ma) / ma * 100.0;
                let noise = noise(a).unwrap_or(0.0).max(noise(b).unwrap_or(0.0));
                writeln!(
                    md,
                    "| {name} | {} | {} | {change:+.1} % | ±{noise:.1} % | {} |",
                    show_ns(ma),
                    show_ns(mb),
                    verdict(a, b, change, noise)
                )
            }
            _ => writeln!(
                md,
                "| {name} | {} | {} | | | only {} |",
                ma.map_or("-".to_owned(), show_ns),
                mb.map_or("-".to_owned(), show_ns),
                if ma.is_some() { "A" } else { "B" }
            ),
        };
    }
    md
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harness_lines_parse() {
        let line = "nbt/read_named_entity                            time: [1.2µs 1.5µs 9.1ms] (100 samples)";
        assert_eq!(
            parse_line(line),
            Some(("nbt/read_named_entity".to_owned(), 1500.0))
        );
        assert_eq!(parse_duration("850ns"), Some(850.0));
        assert_eq!(parse_duration("2.5ms"), Some(2.5e6));
        assert_eq!(parse_duration("1.5s"), Some(1.5e9));
        assert_eq!(parse_line("nbt/x: ok"), None);
    }

    #[test]
    fn only_separated_rounds_beyond_the_noise_are_flagged() {
        let a = [100.0, 101.0, 99.0, 100.5, 99.5, 100.2];
        let faster = [90.0, 91.0, 89.0, 90.5, 89.5, 90.2];
        assert_eq!(verdict(&a, &faster, -10.0, 1.0), "**faster**");
        let slower = [110.0, 111.0, 109.0, 110.5, 109.5, 300.0];
        assert_eq!(verdict(&a, &slower, 10.0, 1.0), "**SLOWER**");
        // One disturbed round of A does not hide the change.
        let disturbed = [100.0, 101.0, 99.0, 100.5, 99.5, 250.0];
        assert_eq!(verdict(&disturbed, &faster, -10.0, 1.0), "**faster**");
        let same = [100.4, 98.0, 102.0, 99.7, 100.1, 101.5];
        assert_eq!(verdict(&a, &same, 0.2, 2.0), "~");
        assert_eq!(verdict(&a, &faster, -10.0, 15.0), "~");
        let spread = noise(&disturbed).unwrap_or(f64::MAX);
        assert!(spread < 2.0, "{spread}");
    }
}
