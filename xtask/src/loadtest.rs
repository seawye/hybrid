//! `cargo xtask loadtest`: scaling benchmark with `tools/loadbot`.
//!
//! The server under test runs alone on the benchmark server during the run.
//! It uses `hybrid@30901` or the Paper reference `paper-loadtest` on 30900.
//! The bots run there too, on the CPUs the server's hardware profile leaves free
//! (`hybrid-bench bots`), so the network between here and there plays no part. Per step of
//! the player ramp the run records server MSPT, RSS, CPU and network throughput (from
//! `hybrid-loadtest-monitor` on the test server) and the bots' join latency, round trip and
//! traffic, and how fast chunks reach the bots and the disk is read. Every step can move the
//! bots differently (random walk or straight flight, see `tools/loadbot`). Output: one JSON file per server, a Markdown table and an SVG chart. Results are
//! kept on the test server; the regression gate compares with the median of the last 5 runs
//! with the same start mode, hardware and limits.
//!
//! Every server under test runs under a fixed hardware profile (`hybrid-bench limit`: pinned
//! CPUs, CPU quota and memory limit), and every result records the test server's hardware
//! (`hardware`) and the host load during the run (`load`), so numbers stay comparable when the
//! machine changes and runs on an overloaded host are marked unreliable.
//!
//! A run fails loudly when it measured nothing comparable (#1036): bots that do not join the
//! first step (a protocol mismatch with the server, refused logins, a crashed load bot), and,
//! with the gate on, a gate that cannot compare (no earlier reliable run with these settings,
//! an overloaded host, the history unreadable) or a step the earlier runs reached and this one
//! did not. `--no-gate` is the explicit way to run without the comparison.
//!
//! Every step also asks the server a console command (`tick query`) and records how long the
//! answer took (`command`); a Hybrid step whose answer took more than [`COMMAND_MAX_S`] or
//! never came fails the run, gate or not: admin commands have to stay usable under any load.

use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::Result;
pub(crate) use bukkit::Bukkit;
pub(crate) use load::{load_sample, load_window};
pub(crate) use lock::{LOCK_HELD, Lock, overview as lock_overview};
use target_run::{prepare_and_ramp, run_settings, stop_target};
pub(crate) use validity::{BOTS_SATURATED_PERCENT, max_players_under, step_invalid};

mod bots;
mod bukkit;
mod charts;
mod chunk_work;
mod load;
mod lock;
mod monitor;
mod mspt;
mod target_run;
mod validity;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use charts::*;

const RESULTS: &str = "/opt/hybrid/bench/results";
/// Where `hybrid@30901` saves its players (`--fresh-players`).
const PLAYERS: &str = "/opt/hybrid/30901/world/players";
/// Where `hybrid@30901` loads plugins from.
const PLUGINS: &str = "/opt/hybrid/30901/plugins";
const DEFAULT_STEPS: &[u64] = &[50, 100, 250, 500, 1000, 2000, 5000];
/// The gate fails when a step is this much worse than the median of the history.
const GATE_TOLERANCE: f64 = 1.10;
const GATE_HISTORY: usize = 5;
/// The hardware profile of every benchmark instance unless a scenario asks for another one:
/// 4 pinned CPUs with a quota of 400 % and 8 GiB memory, no swap (`hybrid-bench limit`).
pub(crate) const LIMITS: &str = "4c8g";
/// A run is unreliable when the host's load per CPU was above this during it.
const OVERLOAD_PER_CPU: f64 = 1.0;
/// A run is unreliable when the hypervisor gave more than this share of the CPU time away.
const MAX_STEAL_PERCENT: f64 = 5.0;
/// The longest a console command may take to answer under load: it runs before the next tick,
/// so even a tick of a few hundred milliseconds leaves it far below this.
const COMMAND_MAX_S: f64 = 5.0;
/// How long a step waits for the answer of its console command.
const COMMAND_TIMEOUT_S: u32 = 30;

/// A server (or proxy) under test on the test server; the references take turns on 30900.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    Hybrid,
    Paper,
    /// Folia (regionised Paper fork): internal comparisons only (#729), never published.
    Folia,
    Vanilla,
    /// Proxies in front of `hybrid@30901`.
    Velocity,
    HybridProxy,
}

impl Target {
    /// The name in results and for `hybrid-bench` on the test server.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Hybrid => "hybrid",
            Self::Paper => "paper",
            Self::Folia => "folia",
            Self::Vanilla => "vanilla",
            Self::Velocity => "velocity",
            Self::HybridProxy => "hybrid-proxy",
        }
    }

    pub(crate) fn port(self) -> u16 {
        match self {
            Self::Hybrid => 30901,
            _ => 30900,
        }
    }

    pub(crate) fn unit(self) -> String {
        match self {
            Self::Hybrid => format!("hybrid@{}.service", self.port()),
            t => format!("{}-loadtest.service", t.name()),
        }
    }
}

#[derive(Debug)]
#[allow(clippy::struct_excessive_bools, reason = "CLI switches")]
pub(crate) struct Options {
    pub(crate) targets: Vec<Target>,
    pub(crate) steps: Vec<u64>,
    /// Bot movement per step (`tools/loadbot` movement spec).
    pub(crate) movements: Vec<String>,
    /// Join rate and concurrent logins per step (`None`: the run's join rate).
    pub(crate) rates: Vec<Option<(f64, usize)>>,
    /// Keep the individual ticks and cgroup counters of each hold window.
    pub(crate) tick_samples: bool,
    pub(crate) hold: Duration,
    /// Wait between reaching a step and its measurement window.
    pub(crate) settle: Duration,
    pub(crate) join_rate: f64,
    pub(crate) chat_interval: f64,
    /// The bots' chat turns also send `/list` and plugin messages on `bench:ping`.
    pub(crate) chat_mix: bool,
    pub(crate) view_distance: u8,
    pub(crate) profile: &'static str,
    /// Hardware profile of the server under test (`hybrid-bench limit`).
    pub(crate) limits: String,
    pub(crate) deploy: bool,
    pub(crate) gate: bool,
    /// Rules of `hybrid.toml` set for this run (`key=value`), as environment variables of
    /// the Hybrid instance.
    pub(crate) rules: Vec<(String, String)>,
    /// Deploy this server binary instead of building `hybrid`.
    pub(crate) binary: Option<PathBuf>,
    /// Plugins installed on `hybrid@30901` for the run.
    pub(crate) plugins: Vec<PluginSpec>,
    /// Bukkit plugins (and a layer build) installed on `hybrid@30901` for the run.
    pub(crate) bukkit: bukkit::Bukkit,
    /// Delete the saved players of `hybrid@30901` first, so the bots start at the spawn.
    pub(crate) fresh_players: bool,
    /// Delete the server's world first (`hybrid-bench reset`): a new world, the shared seed.
    pub(crate) fresh_world: bool,
}

/// A plugin folder for the run: `plugin.toml`, the library it names (from the folder, or built
/// from the folder's crate) and `config.toml` with the `--plugin-set` lines appended.
#[derive(Debug)]
pub(crate) struct PluginSpec {
    dir: PathBuf,
    set: Vec<String>,
}

/// A plugin folder ready to copy: its name on the server and its files.
struct StagedPlugin {
    name: String,
    /// The folder with exactly the files the server gets.
    dir: PathBuf,
    /// What the run's results say about it.
    info: Value,
}

fn parse(args: &[&str]) -> Result<Options> {
    let mut o = Options {
        targets: vec![Target::Hybrid, Target::Paper],
        steps: DEFAULT_STEPS.to_vec(),
        movements: Vec::new(),
        rates: Vec::new(),
        tick_samples: false,
        hold: Duration::from_secs(60),
        settle: Duration::ZERO,
        join_rate: 20.0,
        chat_interval: 0.0,
        chat_mix: false,
        view_distance: 10,
        profile: "release-fast",
        limits: LIMITS.to_owned(),
        deploy: true,
        gate: true,
        binary: None,
        plugins: Vec::new(),
        bukkit: bukkit::Bukkit::default(),
        fresh_players: false,
        fresh_world: false,
        rules: Vec::new(),
    };
    let mut movement = None;
    let mut steps_given = false;
    let mut scenario = None;
    let mut step_movements = vec![None; o.steps.len()];
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().copied().ok_or(format!("{arg} needs a value"));
        let num = |v: &str| v.parse::<f64>().map_err(|e| format!("{arg}: {e}"));
        match *arg {
            "--server" => {
                o.targets = match value()? {
                    "hybrid" => vec![Target::Hybrid],
                    "paper" => vec![Target::Paper],
                    "folia" => vec![Target::Folia],
                    "both" => vec![Target::Hybrid, Target::Paper],
                    v => return Err(format!("--server: unknown server {v:?}")),
                }
            }
            "--steps" => {
                (o.steps, step_movements) = value()?
                    .split(',')
                    .map(|s| {
                        let (n, m) = s
                            .trim()
                            .split_once('@')
                            .map_or((s.trim(), None), |(n, m)| (n, Some(m.to_owned())));
                        let n: u64 = n.parse().map_err(|e| format!("--steps: {e}"))?;
                        Ok((n, m))
                    })
                    .collect::<Result<Vec<(u64, Option<String>)>>>()?
                    .into_iter()
                    .unzip();
                steps_given = true;
            }
            "--movement" => movement = Some(value()?),
            "--scenario" => scenario = Some(value()?),
            "--bukkit" => o.bukkit.jars.push(PathBuf::from(value()?)),
            "--layer" => o.bukkit.layer = Some(PathBuf::from(value()?)),
            "--hold" => o.hold = Duration::from_secs_f64(num(value()?)?),
            "--settle" => o.settle = Duration::from_secs_f64(num(value()?)?),
            "--join-rate" => o.join_rate = num(value()?)?,
            "--chat" => o.chat_interval = num(value()?)?,
            "--chat-mix" => o.chat_mix = true,
            "--view-distance" => {
                o.view_distance = value()?.parse().map_err(|e| format!("{arg}: {e}"))?;
            }
            "--release" => o.profile = "release",
            "--limits" => value()?.clone_into(&mut o.limits),
            "--fresh-players" => o.fresh_players = true,
            "--fresh-world" => o.fresh_world = true,
            "--binary" => o.binary = Some(PathBuf::from(value()?)),
            "--plugin" => o.plugins.push(PluginSpec {
                dir: PathBuf::from(value()?),
                set: Vec::new(),
            }),
            "--plugin-set" => {
                let line = value()?.to_owned();
                o.plugins
                    .last_mut()
                    .ok_or("--plugin-set belongs to a --plugin before it")?
                    .set
                    .push(line);
            }
            "--no-deploy" => o.deploy = false,
            "--no-gate" => o.gate = false,
            "--rule" => {
                let (key, rule) = value()?.split_once('=').ok_or(
                    "--rule needs <key>=<value>, e.g. performance.tick.parallel-dimensions=true",
                )?;
                let plain = |s: &str| {
                    !s.is_empty()
                        && s.chars()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
                };
                if !plain(key) || !plain(rule) {
                    return Err(format!("--rule: unsupported characters in {key}={rule}"));
                }
                o.rules.push((key.to_owned(), rule.to_owned()));
            }
            _ => return Err(crate::USAGE.to_owned()),
        }
    }
    if let Some(name) = scenario {
        movement = bukkit::scenario(name, &mut o, steps_given, &mut step_movements, movement)?;
    }
    let rules = o.bukkit.check()?;
    o.rules.splice(0..0, rules);
    if o.steps.is_empty() || o.steps.windows(2).any(|w| w[0] > w[1]) {
        return Err("--steps must not decrease".into());
    }
    let movement = movement.unwrap_or("random");
    o.movements = step_movements
        .into_iter()
        .map(|m| m.unwrap_or_else(|| movement.to_owned()))
        .collect();
    o.rates = vec![None; o.steps.len()];
    Ok(o)
}

/// `cargo xtask loadtest [options]`.
pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    if let ["report", files @ ..] = args {
        return report(files);
    }
    let o = parse(args)?;
    let host = bench_host()?;
    let mut build = vec!["build", "--locked", "--profile", o.profile, "-p", "loadbot"];
    if o.deploy && o.binary.is_none() && o.targets.contains(&Target::Hybrid) {
        build.extend(["-p", "hybrid"]);
    }
    let packages = o
        .plugins
        .iter()
        .map(|p| package_name(&p.dir))
        .collect::<Result<Vec<_>>>()?;
    build.extend(packages.iter().flatten().flat_map(|p| ["-p", p.as_str()]));
    crate::devenv::run(crate::devenv::cargo(root).args(&build))?;
    let bin_dir = crate::target_dir(root).join(o.profile);
    let mut specs = o.movements.clone();
    specs.dedup();
    for spec in &specs {
        crate::devenv::run(Command::new(bin_dir.join("loadbot")).args([
            "--movement",
            spec,
            "--check",
        ]))?;
    }
    let commit = git(root, &["rev-parse", "--short=12", "HEAD"])?;
    let dirty = !git(root, &["status", "--porcelain", "--untracked-files=no"])?.is_empty();
    let stamp = command_output(Command::new("date").args(["-u", "+%Y%m%dT%H%M%SZ"]))?;
    let out_dir = root.join("target/loadtest").join(&stamp);
    let plugins = o
        .plugins
        .iter()
        .map(|p| stage_plugin(p, &bin_dir, &out_dir.join("plugins")))
        .collect::<Result<Vec<_>>>()?;

    let _lock = Lock::take(&host, &format!("xtask loadtest from {}", root.display()))?;
    install(&host, "loadbot", &bin_dir.join("loadbot"))?;
    let hw = hardware(&host)?;
    println!(
        "   hardware: {}; limits {}",
        hw["baseline"].as_str().unwrap_or("?"),
        o.limits
    );
    let mut runs = Vec::new();
    let mut failures = Vec::new();
    for &target in &o.targets {
        println!(
            "== load test: {} on {host}:{}",
            target.name(),
            target.port()
        );
        let with_plugins =
            target == Target::Hybrid && !(plugins.is_empty() && o.bukkit.is_empty());
        let before = load_sample(&host);
        let reset = if o.fresh_world {
            bench_cmd(&host, &["reset", target.name()]).map(drop)
        } else {
            Ok(())
        };
        let limits = reset.and_then(|()| bench_json(&host, &["limit", target.name(), &o.limits]));
        let result = prepare_and_ramp(&host, target, &o, &limits, &plugins, with_plugins, &bin_dir);
        stop_target(&host, target, &o, &plugins, with_plugins);
        let steps = match result {
            Ok(steps) => steps,
            Err(e) => {
                failures.push(format!("{}: {e}", target.name()));
                continue;
            }
        };
        let joined = first_step_joined(&steps, o.steps.first().copied().unwrap_or(0));
        if let Err(e) = &joined {
            println!("   {e}");
            failures.push(format!("{}: {e}", target.name()));
        }
        let load = load_window(&before, &load_sample(&host), &hw);
        let mut run = json!({
            "server": target.name(),
            "commit": commit,
            "dirty": dirty,
            "date": stamp,
            "profile": if target == Target::Hybrid { o.profile } else { "paper" },
            "settings": {
                "hold_s": o.hold.as_secs_f64(),
                "join_rate": o.join_rate,
                "chat_interval_s": o.chat_interval,
                "chat_mix": o.chat_mix,
                "view_distance": o.view_distance,
            },
            "hardware": hw,
            "limits": limits.clone().unwrap_or_default(),
            "load": load,
            "max_players_under_50ms": max_players_under(&steps, 50.0, hw["bots"]["cpus"].as_f64()),
            "steps": steps,
        });
        if load["unreliable"] == true {
            println!(
                "   host overloaded during the run (load {} on {} CPUs): unreliable",
                load["host_load"], hw["host_cpus"]
            );
        }
        // Hybrid's commands answer within a few ticks at every step; the references are
        // only measured.
        if target == Target::Hybrid {
            let slow = slow_commands(&run);
            for problem in &slow {
                println!("   {problem}");
            }
            failures.extend(slow);
        }
        let with_rules = run_settings(&mut run, &o, target, &limits, &plugins, with_plugins);
        let file = out_dir.join(format!("{}.json", target.name()));
        let text = serde_json::to_string_pretty(&run).map_err(|e| e.to_string())?;
        crate::write(&file, &text)?;
        println!("wrote {}", file.display());
        if o.gate && !with_rules && joined.is_ok() {
            match gate(&host, &run, &planned(&o)) {
                Ok(problems) => failures.extend(problems),
                Err(e) => failures.push(format!(
                    "{}: regression gate: {e} (--no-gate runs without it)",
                    target.name()
                )),
            }
        }
        // Runs with rules, plugins or another binary stay out of the history the gate
        // compares with, and so do runs whose bots did not join.
        if !dirty
            && std::env::var_os("HYBRID_DIAGNOSE").is_none()
            && !with_rules
            && !with_plugins
            && o.binary.is_none()
            && target != Target::Folia
            && joined.is_ok()
        {
            store(
                &host,
                &run,
                &format!("{}/{}/{stamp}-{commit}.json", RESULTS, target.name()),
            )?;
        }
        runs.push(run);
    }
    if !runs.is_empty() {
        let md = out_dir.join("report.md");
        crate::write(&md, &markdown(&runs))?;
        crate::write(&out_dir.join("chart.svg"), &svg(&runs))?;
        println!("wrote {} and chart.svg", md.display());
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}

/// Folia's tick threads (`threaded-regions.threads`): half the CPUs of the hardware profile,
/// the other half for chunk workers, network and GC (its own default is 1 on 4 CPUs).
fn folia_threads(limits: &Result<Value>) -> u64 {
    let cpus = limits
        .as_ref()
        .ok()
        .and_then(|l| l["cpus"].as_u64())
        .unwrap_or(4);
    (cpus / 2).max(1)
}

/// `cargo xtask loadtest report <run.json>...`: the Markdown table and chart of earlier runs,
/// written next to the first file.
fn report(files: &[&str]) -> Result<()> {
    let first = files.first().ok_or(crate::USAGE)?;
    let runs = files
        .iter()
        .map(|f| crate::read_json(Path::new(f)))
        .collect::<Result<Vec<_>>>()?;
    let dir = Path::new(first).parent().unwrap_or(Path::new("."));
    crate::write(&dir.join("report.md"), &markdown(&runs))?;
    crate::write(&dir.join("chart.svg"), &svg(&runs))?;
    println!("wrote {0}/report.md and {0}/chart.svg", dir.display());
    Ok(())
}

/// One line of the server monitor, with its arrival time in seconds since the run start.
#[derive(Debug, Clone)]
pub(crate) enum Sample {
    /// RSS KiB, CPU ticks, net rx bytes, net tx bytes, then from `/proc/<pid>/io` read
    /// syscalls, bytes read from storage and bytes written to storage (0 from older monitors).
    Stats(f64, [u64; 7]),
    /// Cumulative cgroup `nr_periods`, `nr_throttled` and `throttled_usec`.
    CpuStat(f64, [u64; 3]),
    /// A tick in nanoseconds (Hybrid).
    Tick(f64, u64),
    /// `/tick query` P50, P95, P99 and mean in milliseconds (Paper and Vanilla,
    /// 100-tick windows).
    Query(f64, [f64; 4]),
    /// Folia's `/tps`: lowest and median region TPS, the highest region MSPT (the number before
    /// each " MSPT"), the tick threads' utilisation in percent and the number of regions.
    Regions(f64, [f64; 5]),
}

#[derive(Debug, Default)]
pub(crate) struct Collected {
    pub(crate) clock_ticks: u64,
    pub(crate) server: Vec<Sample>,
    /// Bot reports with their arrival time.
    pub(crate) bots: Vec<(f64, Value)>,
}

impl Collected {
    /// The newest RSS sample in MiB.
    pub(crate) fn rss_mib(&self) -> Option<f64> {
        self.server.iter().rev().find_map(|s| match s {
            Sample::Stats(_, v) if v[0] > 0 => Some(v[0] as f64 / 1024.0),
            _ => None,
        })
    }
}

/// The package of a plugin folder that is a crate (`Cargo.toml` in it), to build its library.
fn package_name(dir: &Path) -> Result<Option<String>> {
    let manifest = dir.join("Cargo.toml");
    if !manifest.is_file() {
        return Ok(None);
    }
    let text =
        std::fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let value: toml::Table = text
        .parse()
        .map_err(|e| format!("{}: {e}", manifest.display()))?;
    value
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(toml::Value::as_str)
        .map(|name| Some(name.to_owned()))
        .ok_or_else(|| format!("{}: no package name", manifest.display()))
}

/// Copies a plugin's files into `<out>/<folder name>`: `plugin.toml`, the library it names
/// (from the folder, else from `bin_dir` where cargo built it) and `config.toml` (if any)
/// with the `--plugin-set` lines set.
fn stage_plugin(spec: &PluginSpec, bin_dir: &Path, out: &Path) -> Result<StagedPlugin> {
    let dir = &spec.dir;
    let name = dir
        .canonicalize()
        .ok()
        .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
        .filter(|n| !n.is_empty() && !n.starts_with('.'))
        .ok_or_else(|| format!("--plugin {}: not a plugin folder", dir.display()))?;
    let manifest_path = dir.join("plugin.toml");
    let manifest = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    let library = manifest
        .parse::<toml::Table>()
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?
        .get("library")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| format!("{}: no library", manifest_path.display()))?
        .to_owned();
    let file = format!("lib{library}.so");
    let source = [dir.join(&file), bin_dir.join(&file)]
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| format!("--plugin {}: no {file} (build the plugin)", dir.display()))?;
    let staged = out.join(&name);
    let _ = std::fs::remove_dir_all(&staged);
    std::fs::create_dir_all(&staged).map_err(|e| format!("{}: {e}", staged.display()))?;
    let copy = |from: &Path, to: &str| {
        std::fs::copy(from, staged.join(to))
            .map(|_| ())
            .map_err(|e| format!("{}: {e}", from.display()))
    };
    copy(&manifest_path, "plugin.toml")?;
    copy(&source, &file)?;
    let config = std::fs::read_to_string(dir.join("config.toml")).unwrap_or_default();
    let config = spec
        .set
        .iter()
        .fold(config, |config, line| set_key(&config, line));
    if !config.is_empty() {
        crate::write(&staged.join("config.toml"), &config)?;
    }
    println!("plugin {name}: {}", source.display());
    Ok(StagedPlugin {
        info: json!({ "name": name, "set": spec.set }),
        name,
        dir: staged,
    })
}

/// `config` with its first uncommented `key = ...` line replaced by `line` (`key = value`), or
/// with `line` put first (before any table) when the key is not there.
fn set_key(config: &str, line: &str) -> String {
    let key = |l: &str| l.split_once('=').map(|(k, _)| k.trim().to_owned());
    let wanted = key(line);
    let mut replaced = false;
    let mut out: Vec<&str> = Vec::new();
    for l in config.lines() {
        if !replaced && wanted.is_some() && key(l) == wanted && !l.trim_start().starts_with('#') {
            out.push(line);
            replaced = true;
        } else {
            out.push(l);
        }
    }
    if !replaced {
        out.insert(0, line);
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// Puts the plugin folders into the plugins directory of `hybrid@30901` (replacing folders
/// of the same name); the run removes them again when it stops the instance.
fn install_plugins(host: &str, plugins: &[StagedPlugin]) -> Result<()> {
    for plugin in plugins {
        let parent = plugin.dir.parent().ok_or("plugin folder without parent")?;
        let tar = Command::new("tar")
            .arg("-C")
            .arg(parent)
            .args(["-cf", "-", &plugin.name])
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("tar: {e}"))?;
        let stdout = tar.stdout.ok_or("no tar output")?;
        crate::devenv::run(
            Command::new("ssh")
                .args([
                    host,
                    &format!(
                        "install -d -o hybrid -g hybrid {PLUGINS} && cd {PLUGINS} \
                         && rm -rf -- '{0}' && tar -xf - --no-same-owner \
                         && chown -R hybrid:hybrid '{0}'",
                        plugin.name
                    ),
                ])
                .stdin(Stdio::from(stdout)),
        )?;
    }
    Ok(())
}

/// The systemd drop-in with the rules of this run (`--rule`), gone again after the run.
const RULES_DROPIN: &str = "/run/systemd/system/hybrid@30901.service.d/loadtest-rules.conf";

/// Writes the run's rules as `HYBRID_<KEY>` variables of the Hybrid instance (dots
/// become `__`, dashes `_`), or removes the drop-in of an earlier run.
fn set_rules(host: &str, rules: &[(String, String)]) -> Result<()> {
    let mut script = format!("rm -f {RULES_DROPIN}");
    if !rules.is_empty() {
        let dir = RULES_DROPIN.rsplit_once('/').map_or("", |d| d.0);
        script = format!("install -d {dir} && printf '[Service]\\n");
        for (key, value) in rules {
            let name = key.to_uppercase().replace('.', "__").replace('-', "_");
            let _ = write!(script, "Environment=HYBRID_{name}={value}\\n");
        }
        let _ = write!(script, "' > {RULES_DROPIN}");
    }
    ssh(host, &format!("{script} && systemctl daemon-reload"))
}

/// Removes the drop-in of this or an earlier run (one that was killed before its cleanup).
pub(crate) fn clear_rules(host: &str) -> Result<()> {
    set_rules(host, &[])
}

fn deploy_or_restart(target: Target, o: &Options, host: &str, bin_dir: &Path) -> Result<()> {
    if target == Target::Hybrid {
        // The rule profile is explicit (#319: the binary's default is balanced); a
        // `--rule profile=<name>` comes later and wins.
        let mut rules = vec![("profile".to_owned(), "vanilla".to_owned())];
        rules.extend(o.rules.iter().cloned());
        set_rules(host, &rules)?;
    }
    match target {
        Target::Hybrid if o.deploy => {
            let binary = o
                .binary
                .clone()
                .unwrap_or_else(|| bin_dir.join("hybrid"));
            let file =
                std::fs::File::open(&binary).map_err(|e| format!("{}: {e}", binary.display()))?;
            crate::devenv::run(
                Command::new("ssh")
                    .args([host, "hybrid-deploy", &target.port().to_string()])
                    .stdin(Stdio::from(file)),
            )?;
        }
        _ => ssh(host, &format!("systemctl restart {}", target.unit()))?,
    }
    wait_for_port(host, target.port(), Duration::from_secs(180))
}

/// The server monitor and the load bots of one run against a started server.
pub(crate) struct Session {
    pub(crate) target: Target,
    /// The benchmark server.
    host: String,
    start: Instant,
    pub(crate) data: Arc<Mutex<Collected>>,
    pub(crate) phases: Vec<Value>,
    monitor: Child,
    bot: Child,
    bot_in: ChildStdin,
    /// Set when [`Session::wait_online`] gave up because the load bots were at their CPU limit.
    pub(crate) bots_saturated: Option<String>,
}

impl Session {
    /// Starts the monitor of `target` and the load bot on the benchmark server (no bots
    /// online yet); `extra` are more loadbot arguments.
    pub(crate) fn open(host: &str, target: Target, o: &Options, extra: &[&str]) -> Result<Self> {
        let start = Instant::now();
        let data = Arc::new(Mutex::new(Collected {
            clock_ticks: 100,
            ..Collected::default()
        }));
        let mut monitor = Command::new("ssh")
            .args([host, "hybrid-loadtest-monitor", &target.unit()])
            .args(o.tick_samples.then_some("cpu-stat"))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("ssh: {e}"))?;
        let monitor_out = monitor.stdout.take().ok_or("no monitor output")?;
        let d = Arc::clone(&data);
        std::thread::spawn(move || monitor::read_monitor(monitor_out, start, &d));

        // `hybrid-bench bots` runs the installed loadbot against 127.0.0.1 on the CPUs the
        // server does not use; stdin and stdout go through SSH.
        let mut bot = Command::new("ssh")
            .args([host, "hybrid-bench", "bots"])
            .args([
                "--port",
                &target.port().to_string(),
                "--join-rate",
                &o.join_rate.to_string(),
                "--chat-interval",
                &o.chat_interval.to_string(),
                "--view-distance",
                &o.view_distance.to_string(),
            ])
            .args(o.chat_mix.then_some("--chat-mix"))
            .args(extra)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("loadbot: {e}"))?;
        let bot_out = bot.stdout.take().ok_or("no loadbot output")?;
        let d = Arc::clone(&data);
        std::thread::spawn(move || {
            for line in BufReader::new(bot_out)
                .lines()
                .map_while(std::io::Result::ok)
            {
                if let (Ok(v), Ok(mut d)) = (serde_json::from_str::<Value>(&line), d.lock()) {
                    d.bots.push((start.elapsed().as_secs_f64(), v));
                }
            }
        });
        let bot_in = bot.stdin.take().ok_or("no loadbot input")?;
        Ok(Self {
            target,
            host: host.to_owned(),
            start,
            data,
            phases: Vec::new(),
            monitor,
            bot,
            bot_in,
            bots_saturated: None,
        })
    }

    /// Seconds since the session started (the time base of all samples).
    pub(crate) fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    /// Sends a control command to the load bot (`target <n>`, `movement <spec>`, ...).
    pub(crate) fn bot(&mut self, command: &str) -> Result<()> {
        writeln!(self.bot_in, "{command}").map_err(|e| format!("loadbot: {e}"))
    }

    /// The metrics of a window (see [`aggregate`]).
    pub(crate) fn window(&self, wanted: u64, ramp_start: f64, from: f64, to: f64) -> Result<Value> {
        let d = self.data.lock().map_err(|_| "poisoned")?;
        Ok(aggregate(&d, self.target, wanted, ramp_start, from, to))
    }

    /// Ends the bots and the monitor.
    pub(crate) fn close(mut self) {
        let _ = writeln!(self.bot_in, "quit");
        drop(self.bot_in);
        finish(&mut self.bot, Duration::from_secs(5));
        let _ = self.monitor.kill();
        let _ = self.monitor.wait();
    }
}

/// Runs the steps; stops early when a step is not reached or the server is gone.
pub(crate) fn ramp(o: &Options, session: &mut Session) -> Result<Vec<Value>> {
    // Let the monitor and the server settle.
    std::thread::sleep(Duration::from_secs(5));
    let idle_rss = session.data.lock().map_err(|_| "poisoned")?.rss_mib();
    let mut steps = Vec::new();
    let mut movement = "";
    for ((&n, spec), rate) in o.steps.iter().zip(&o.movements).zip(&o.rates) {
        if spec != movement {
            movement = spec;
            // Hops are `/tp` commands of the bots: they must be op.
            if spec.starts_with("hop:")
                && !matches!(session.target, Target::Velocity | Target::HybridProxy)
            {
                crate::bench::commands(&session.host, session.target, &["op @a".to_owned()])?;
            }
            session.bot(&format!("movement {spec}"))?;
        }
        if let Some((per_s, logins)) = rate {
            session.bot(&format!("rate {per_s} {logins}"))?;
        }
        session.bot(&format!("target {n}"))?;
        let ramp_start = session.now();
        let ramp_complete = session.wait_online(n)?;
        let ramp_end = session.now();
        std::thread::sleep(o.settle);
        let work_start = chunk_work::now(&session.host, session.target);
        let plugin_start = bukkit::session_stats(o, session);
        let hold_start = session.now();
        std::thread::sleep(o.hold);
        let hold_end = session.now();
        let plugin_end = bukkit::session_stats(o, session);
        let work_end = chunk_work::now(&session.host, session.target);
        let mut step = {
            let d = session.data.lock().map_err(|_| "poisoned")?;
            let step = aggregate(&d, session.target, n, ramp_start, hold_start, hold_end);
            if o.tick_samples {
                session
                    .phases
                    .push(mspt::phase(&d, hold_start, hold_end, spec, &step["mspt"]));
            }
            step
        };
        if let (Some(a), Some(b)) = (work_start, work_end) {
            step["server"]["chunk_work"] = chunk_work::step(&a, &b);
        }
        if let (Some(a), Some(b)) = (&plugin_start, &plugin_end) {
            step["plugin"] = bukkit::step(a, b);
        }
        step["command"] = command_latency(&session.host, session.target);
        step["movement"] = json!(spec);
        step["ramp_complete"] = json!(ramp_complete);
        step["ramp_s"] = round(Some(ramp_end - ramp_start));
        // The most bots online at any time of the step: what a step that broke off reached
        // (its hold window may have none left).
        step["peak_players"] =
            session.window(n, ramp_start, ramp_start, hold_end)?["players"].clone();
        let during_ramp = session.window(n, ramp_start, ramp_start, ramp_end)?;
        step["ramp_mspt_max"] = during_ramp["mspt"]["max"].clone();
        step["ramp_bots_cpu_percent"] = during_ramp["bots"]["cpu_percent"].clone();
        let players = step["players"].as_f64().unwrap_or(0.0);
        if let (Some(idle), Some(rss)) = (idle_rss, step["server"]["rss_mib"].as_f64())
            && players > 0.0
        {
            step["server"]["idle_rss_mib"] = round(Some(idle));
            step["server"]["rss_net_per_player_kib"] =
                round(Some((rss - idle).max(0.0) * 1024.0 / players));
        }
        let players = step["players"].as_u64().unwrap_or(0);
        println!(
            "   {players:>5}/{n:<5} players: MSPT p50 {} p95 {} p99 {} ms, RSS {} MiB, CPU {} %, \
             out {} MB/s, join p50 {} ms, {}: {} chunks/s, disk read {} MB/s, {} teleports, \
             command {} s",
            show(&step["mspt"]["p50"]),
            show(&step["mspt"]["p95"]),
            show(&step["mspt"]["p99"]),
            show(&step["server"]["rss_mib"]),
            show(&step["server"]["cpu_percent"]),
            show(&step["server"]["net_tx_mbps"]),
            show(&step["bots"]["join_ms_p50"]),
            spec,
            show(&step["bots"]["chunks_per_s"]),
            show(&step["server"]["disk_read_mbps"]),
            step["bots"]["teleports"],
            show(&step["command"]["seconds"]),
        );
        let alive = step["server"]["rss_mib"].as_f64().unwrap_or(0.0) > 0.0;
        let reached = players * 100 >= n * 95;
        step["server_stopped"] = json!(!alive);
        if let Some(why) = session.bots_saturated.take() {
            step["bots_saturated"] = json!(why);
        }
        // A load bot that ended (out of memory, crashed) took its bots with it: no result of
        // the server.
        let bots_ended = session.bots_ended();
        if let Some(status) = &bots_ended {
            step["bots_ended"] = json!(status);
        }
        steps.push(step);
        if bots_ended.is_some() {
            println!("   the load bot ended; ramp stopped");
            break;
        }
        if !alive {
            println!("   server is not running any more; ramp stopped");
            break;
        }
        if !reached {
            println!("   step not reached; ramp stopped");
            break;
        }
    }
    Ok(steps)
}

/// How long the server took to answer a console command (`tick query`) under the step's load:
/// `{seconds}`, or `{error}` when it did not answer within [`COMMAND_TIMEOUT_S`]. Hybrid's
/// through its console (the answer's log line), the references' through RCON; the proxies and
/// Pumpkin are not asked.
fn command_latency(host: &str, target: Target) -> Value {
    let regex = match target {
        Target::Paper | Target::Vanilla | Target::Folia => "-",
        // The translation key, or its English text when the server has the language data.
        Target::Hybrid => "commands.tick.status|commands.tick.query|Target tick rate: ",
        Target::Velocity | Target::HybridProxy => return Value::Null,
    };
    let timeout = COMMAND_TIMEOUT_S.to_string();
    match bench_json(
        host,
        &["timed", target.name(), &timeout, regex, "tick", "query"],
    ) {
        Ok(v) => json!({ "seconds": round(v["seconds"].as_f64()) }),
        Err(e) => json!({ "error": e }),
    }
}

/// The steps of `run` whose console command took longer than [`COMMAND_MAX_S`] or got no
/// answer: admin commands have to stay usable under any load.
fn slow_commands(run: &Value) -> Vec<String> {
    let server = run["server"].as_str().unwrap_or_default();
    let empty = Vec::new();
    run["steps"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .filter_map(|step| {
            let command = &step["command"];
            let problem = match command["seconds"].as_f64() {
                Some(s) if s <= COMMAND_MAX_S => return None,
                Some(s) => format!("took {s} s (at most {COMMAND_MAX_S} s)"),
                None => format!(
                    "got no answer: {}",
                    command["error"].as_str().unwrap_or("not measured")
                ),
            };
            Some(format!(
                "{server} at {} players: the console command `tick query` {problem}",
                step["target"]
            ))
        })
        .collect()
}

/// The metrics of one step: server values over the hold window, join latencies over the
/// whole step.
fn aggregate(
    d: &Collected,
    target: Target,
    wanted: u64,
    ramp_start: f64,
    from: f64,
    to: f64,
) -> Value {
    let inside = |t: f64| t >= from && t <= to;
    let stats: Vec<(f64, [u64; 7])> = d
        .server
        .iter()
        .filter_map(|s| match s {
            Sample::Stats(t, v) if inside(*t) && v[0] > 0 => Some((*t, *v)),
            _ => None,
        })
        .collect();
    let rate = |i: usize, scale: f64| -> Option<f64> {
        let (first, last) = (stats.first()?, stats.last()?);
        let dt = last.0 - first.0;
        (dt > 0.0).then(|| last.1[i].saturating_sub(first.1[i]) as f64 / dt * scale)
    };
    let rss_kib = stats.iter().map(|s| s.1[0]).max().unwrap_or(0);

    let mspt = mspt::mspt(d, target, from, to);

    let reports: Vec<&(f64, Value)> = d.bots.iter().filter(|(t, _)| inside(*t)).collect();
    let samples = |key: &str, after: f64| -> Vec<f64> {
        let mut v: Vec<f64> = d
            .bots
            .iter()
            .filter(|(t, _)| *t > after && *t <= to)
            .flat_map(|(_, r)| r[key].as_array().cloned().unwrap_or_default())
            .filter_map(|x| x.as_f64())
            .collect();
        v.sort_by(f64::total_cmp);
        v
    };
    let join = samples("join_ms", ramp_start);
    let full_view = samples("full_view_ms", ramp_start);
    let chunk_wait = samples("chunk_ms", from);
    let near_wait = samples("near_chunk_ms", from);
    let hop_wait = samples("hop_ms", from);
    let rtt = samples("rtt_ms", from);
    let last = reports.last().map(|r| r.1.clone()).unwrap_or_default();
    // Peak and mean of the bots online in the window (a crashing server drops them all).
    let online: Vec<f64> = reports
        .iter()
        .filter_map(|r| r.1["online"].as_f64())
        .collect();
    let players = online.iter().copied().fold(0.0, f64::max) as u64;
    let mean_online = mean(&online).unwrap_or(0.0);
    let bot_rate = |key: &str, per_bot: bool| -> Option<f64> {
        let (first, last) = (reports.first()?, reports.last()?);
        let dt = last.0 - first.0;
        let delta = last.1[key].as_u64()?.saturating_sub(first.1[key].as_u64()?) as f64;
        if per_bot && mean_online < 1.0 {
            return None;
        }
        let divisor = if per_bot { mean_online } else { 1.0 };
        (dt > 0.0).then(|| delta / dt / divisor)
    };
    let mut errors = serde_json::Map::new();
    for (t, r) in &d.bots {
        if *t > ramp_start
            && *t <= to
            && let Some(e) = r["errors"].as_object()
        {
            for (k, v) in e {
                let n = errors.get(k).and_then(Value::as_u64).unwrap_or(0);
                errors.insert(k.clone(), json!(n + v.as_u64().unwrap_or(0)));
            }
        }
    }
    let field = |k: &str| last[k].as_u64().unwrap_or(0);
    let delta = |k: &str| {
        let first = reports.first().map_or(0, |r| r.1[k].as_u64().unwrap_or(0));
        field(k).saturating_sub(first)
    };
    let per_player = |v: Option<f64>| v.filter(|_| players > 0).map(|v| v / players as f64);
    json!({
        "target": wanted,
        "players": players,
        "mspt": mspt,
        "server": {
            "rss_mib": round(Some(rss_kib as f64 / 1024.0)),
            "rss_per_player_kib": round((players > 0).then(|| rss_kib as f64 / players as f64)),
            "cpu_percent": round(rate(1, 100.0 / d.clock_ticks as f64)),
            // The bots connect over loopback, which the host counters (`S` lines) leave
            // out: the server's traffic is what the bots received and sent.
            "net_rx_mbps": round(bot_rate("bytes_out", false).map(|v| v / 1e6)),
            "net_tx_mbps": round(bot_rate("bytes_in", false).map(|v| v / 1e6)),
            "read_syscalls_per_s": round(rate(4, 1.0)),
            "read_syscalls_per_s_per_player": round(per_player(rate(4, 1.0))),
            "disk_read_mbps": round(rate(5, 1e-6)),
            "disk_read_kbps_per_player": round(per_player(rate(5, 1e-3))),
            "disk_write_mbps": round(rate(6, 1e-6)),
        },
        "bots": {
            "join_ms_p50": round(pct(&join, 50.0)),
            "join_ms_p95": round(pct(&join, 95.0)),
            "full_view_ms_p50": round(pct(&full_view, 50.0)),
            "full_view_ms_p95": round(pct(&full_view, 95.0)),
            "chunk_ms_p50": round(pct(&chunk_wait, 50.0)),
            "chunk_ms_p95": round(pct(&chunk_wait, 95.0)),
            "near_chunk_ms_p50": round(pct(&near_wait, 50.0)),
            "near_chunk_ms_p95": round(pct(&near_wait, 95.0)),
            "rtt_ms_p50": round(pct(&rtt, 50.0)),
            "rtt_ms_p95": round(pct(&rtt, 95.0)),
            "rtt_ms_p99": round(pct(&rtt, 99.0)),
            "in_kbps_per_bot": round(bot_rate("bytes_in", true).map(|v| v / 1e3)),
            "out_kbps_per_bot": round(bot_rate("bytes_out", true).map(|v| v / 1e3)),
            "packets_in_per_bot": round(bot_rate("packets_in", true)),
            "cpu_percent": round(bot_rate("cpu_ticks", false)),
            "chunks_per_s": round(bot_rate("chunks", false)),
            "chunks_per_s_per_bot": round(bot_rate("chunks", true)),
            "chunks_forgotten_per_s": round(bot_rate("chunks_forgotten", false)),
            "teleports": delta("teleports"),
            // Flying bots wait where their chunks end, like the game client: the speed they
            // reached and the share of ticks they waited.
            "flight_blocks_per_s_per_bot": round(bot_rate("flown_cm", true).map(|v| v / 100.0)),
            "stalled_percent": round({
                let ticks = delta("flight_ticks");
                (ticks > 0).then(|| delta("stalled_ticks") as f64 * 100.0 / ticks as f64)
            }),
            // Chunks that entered a bot's view and left it again before they arrived.
            "chunks_missed_percent": round({
                let entered = delta("view_entered");
                (entered > 0).then(|| delta("view_missed") as f64 * 100.0 / entered as f64)
            }),
            "near_missing_percent": round({
                let checked = delta("near_checked");
                (checked > 0).then(|| delta("near_missing") as f64 * 100.0 / checked as f64)
            }),
            // Wasted sends the client sees: chunks sent twice, chunks forgotten within a second
            // of their arrival, and far chunks that came before a missing near one; shares of
            // the chunks received.
            "chunks_duplicate_percent": share(delta("chunks_duplicate"), delta("chunks")),
            "chunks_short_lived_percent": share(delta("chunks_short_lived"), delta("chunks")),
            "chunks_out_of_order_percent": share(delta("chunks_out_of_order"), delta("chunks")),
            // Chunks that were of use: neither sent twice nor gone again within a second.
            "useful_chunks_per_s": round(bot_rate("chunks", false).map(|rate| {
                let received = delta("chunks");
                let wasted = delta("chunks_duplicate") + delta("chunks_short_lived");
                if received == 0 {
                    rate
                } else {
                    rate * received.saturating_sub(wasted) as f64 / received as f64
                }
            })),
            // From a hop (a teleport) until every chunk within 2 of the bot arrived.
            "hop_ms_p50": round(pct(&hop_wait, 50.0)),
            "hop_ms_p95": round(pct(&hop_wait, 95.0)),
            "failed": field("failed"),
            "disconnected": field("disconnected"),
        },
        "errors": errors,
    })
}

/// `part` in percent of `all`; `None` when `all` is 0.
fn share(part: u64, all: u64) -> Value {
    round((all > 0).then(|| part as f64 * 100.0 / all as f64))
}

pub(crate) fn mean(v: &[f64]) -> Option<f64> {
    (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
}

/// Nearest-rank percentile of sorted values.
pub(crate) fn pct(sorted: &[f64], p: f64) -> Option<f64> {
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted.get(rank.clamp(1, sorted.len().max(1)) - 1).copied()
}

pub(crate) fn round(v: Option<f64>) -> Value {
    v.map_or(Value::Null, |v| json!((v * 100.0).round() / 100.0))
}

pub(crate) fn show(v: &Value) -> String {
    v.as_f64()
        .map_or_else(|| "-".to_owned(), |v| format!("{v}"))
}

/// Whether the bots joined: the first step (`first` players) must be reached, else the run
/// measured nothing comparable (protocol mismatch, refused logins, a crashed load bot).
fn first_step_joined(steps: &[Value], first: u64) -> Result<()> {
    let Some(step) = steps.first() else {
        return Err("no step ran".to_owned());
    };
    let peak = step["peak_players"]
        .as_u64()
        .or_else(|| step["players"].as_u64())
        .unwrap_or(0);
    if peak * 100 >= first * 95 {
        return Ok(());
    }
    let why = if peak == 0 {
        "no bot joined (protocol version of the bots and the server, refused logins?)"
    } else {
        "the first step was not reached"
    };
    let ended = step["bots_ended"]
        .as_str()
        .map(|s| format!(", the load bot ended ({s})"))
        .unwrap_or_default();
    Err(format!(
        "{why}: {peak} of {first} bots online{ended}; nothing comparable was measured"
    ))
}

/// The planned steps of the run: players and movement.
fn planned(o: &Options) -> Vec<(u64, String)> {
    o.steps
        .iter()
        .copied()
        .zip(o.movements.iter().cloned())
        .collect()
}

/// Whether a step reached its target (95 % of the players online).
fn reached(step: &Value) -> bool {
    let target = step["target"].as_u64().unwrap_or(u64::MAX);
    step["players"].as_u64().unwrap_or(0).saturating_mul(100) >= target.saturating_mul(95)
}

/// The planned steps (`planned`) every earlier run of `history` reached but `run` did not:
/// a ramp that ends earlier than before regressed even though its last step is not compared.
fn steps_lost(run: &Value, history: &[Value], planned: &[(u64, String)]) -> Vec<String> {
    let empty = Vec::new();
    let steps = |r: &Value| r["steps"].as_array().cloned().unwrap_or_default();
    let mut lost = Vec::new();
    for (target, spec) in planned {
        let matches = |s: &Value| s["target"].as_u64() == Some(*target) && movement(s) == spec;
        let reached_now = run["steps"]
            .as_array()
            .unwrap_or(&empty)
            .iter()
            .any(|s| matches(s) && reached(s));
        let reached_before = history
            .iter()
            .all(|h| steps(h).iter().any(|s| matches(s) && reached(s)));
        if !reached_now && reached_before {
            lost.push(format!(
                "{} at {target} players ({spec}): step not reached, the last {} runs reached it",
                run["server"].as_str().unwrap_or_default(),
                history.len()
            ));
        }
    }
    lost
}

/// Compares p95 MSPT and RSS per player of every step with the median of the last runs of
/// the same server and settings, and the steps reached (`planned`: the run's steps); returns
/// the regressions. `Err` when it cannot compare: no earlier reliable run with these settings,
/// an overloaded host or an unreadable history.
fn gate(host: &str, run: &Value, planned: &[(u64, String)]) -> Result<Vec<String>> {
    let server = run["server"].as_str().unwrap_or_default();
    let listing = command_output(Command::new("ssh").args([
        host,
        &format!(
            "for f in $(ls -1 {RESULTS}/{server}/*.json 2> /dev/null | tail -n 20); do \
             tr -d '\\n' < \"$f\"; echo; done"
        ),
    ]))?;
    let history: Vec<Value> = listing
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|h| h["settings"] == run["settings"])
        // Only runs on the same hardware with the same limits, measured on a quiet host.
        .filter(|h| {
            h["hardware"]["baseline"] == run["hardware"]["baseline"]
                && h["limits"]["profile"] == run["limits"]["profile"]
                && h["load"]["unreliable"] != true
        })
        .collect();
    let history = &history[history.len().saturating_sub(GATE_HISTORY)..];
    if run["load"]["unreliable"] == true {
        return Err("the host was overloaded during the run, its numbers are not compared".into());
    }
    if history.is_empty() {
        return Err(format!(
            "no earlier reliable {server} run with these settings, hardware and limits to \
             compare with (a clean run is kept as the baseline for the next one)"
        ));
    }
    let mut problems = steps_lost(run, history, planned);
    let empty = Vec::new();
    let bot_cpus = run["hardware"]["bots"]["cpus"].as_f64();
    for step in run["steps"].as_array().unwrap_or(&empty) {
        // A step that measured the load bots is no result of the server: not compared, said.
        if let Some(why) = step_invalid(step, bot_cpus) {
            println!(
                "   WARNING {server} at {} players: not compared, it measured the load bots: {why}",
                step["target"]
            );
            continue;
        }
        for (what, path) in [
            ("MSPT p95", ["mspt", "p95"]),
            ("RSS per player", ["server", "rss_per_player_kib"]),
        ] {
            let Some(now) = step[path[0]][path[1]].as_f64() else {
                continue;
            };
            let mut past: Vec<f64> = history
                .iter()
                .flat_map(|h| h["steps"].as_array().cloned().unwrap_or_default())
                .filter(|s| s["target"] == step["target"] && movement(s) == movement(step))
                .filter(|s| step_invalid(s, bot_cpus).is_none())
                .filter_map(|s| s[path[0]][path[1]].as_f64())
                .collect();
            past.sort_by(f64::total_cmp);
            let Some(median) = pct(&past, 50.0) else {
                continue;
            };
            if now > median * GATE_TOLERANCE && now - median > 0.05 {
                problems.push(format!(
                    "{server} at {} players: {what} {now} is more than 10 % above the median \
                     {median} of the last {} runs",
                    step["target"],
                    past.len()
                ));
            }
        }
    }
    println!(
        "   regression gate against {} earlier runs: {}",
        history.len(),
        if problems.is_empty() { "ok" } else { "FAILED" }
    );
    Ok(problems)
}

/// The movement of a step; steps from before movement modes walked randomly.
fn movement(step: &Value) -> &str {
    step["movement"].as_str().unwrap_or("random")
}

pub(crate) fn store(host: &str, run: &Value, path: &str) -> Result<()> {
    let dir = Path::new(path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let mut child = Command::new("ssh")
        .args([host, &format!("mkdir -p {} && cat > {path}", dir.display())])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("ssh: {e}"))?;
    let text = serde_json::to_string(run).map_err(|e| e.to_string())?;
    child
        .stdin
        .take()
        .ok_or("no ssh input")?
        .write_all(text.as_bytes())
        .map_err(|e| format!("ssh: {e}"))?;
    let status = child.wait().map_err(|e| format!("ssh: {e}"))?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("storing {path} failed: {status}"))
}

/// Waits on the benchmark server until `port` accepts connections there.
fn wait_for_port(host: &str, port: u16, timeout: Duration) -> Result<()> {
    let secs = timeout.as_secs();
    ssh(
        host,
        &format!(
            "timeout {secs} bash -c 'until (exec 3<>/dev/tcp/127.0.0.1/{port}) 2> /dev/null; \
             do sleep 2; done'"
        ),
    )
    .map_err(|_| format!("{host}:{port} did not open within {secs} s"))
}

pub(crate) fn bench_host() -> Result<String> {
    std::env::var("HYBRID_BENCH_HOST")
        .map_err(|_| "set HYBRID_BENCH_HOST to the benchmark SSH host".into())
}

/// Installs a binary from here as /opt/hybrid/bench/bin/<name> on the benchmark server.
pub(crate) fn install(host: &str, name: &str, file: &Path) -> Result<()> {
    let f = std::fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    crate::devenv::run(
        Command::new("ssh")
            .args([host, "hybrid-bench", "install", name])
            .stdin(Stdio::from(f)),
    )
}

fn finish(child: &mut Child, grace: Duration) {
    let deadline = Instant::now() + grace;
    while Instant::now() < deadline {
        if let Ok(Some(_)) = child.try_wait() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// `hybrid-bench <args>` on the test server; its output.
pub(crate) fn bench_cmd(host: &str, args: &[&str]) -> Result<String> {
    let quoted: Vec<String> = args.iter().map(|a| sh_quote(a)).collect();
    command_output(
        Command::new("ssh").args([host, &format!("hybrid-bench {}", quoted.join(" "))]),
    )
}

/// `hybrid-bench <args>` on the test server; the last line of its output as JSON.
pub(crate) fn bench_json(host: &str, args: &[&str]) -> Result<Value> {
    let out = bench_cmd(host, args)?;
    let line = out.lines().last().unwrap_or_default();
    serde_json::from_str(line)
        .map_err(|e| format!("hybrid-bench {}: {e}: {out}", args.join(" ")))
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The benchmark server's hardware (`hybrid-bench hw`), the CPUs the bots run on, and the
/// `baseline`: what must stay the same for results to be compared.
pub(crate) fn hardware(host: &str) -> Result<Value> {
    let mut hw = bench_json(host, &["hw"])?;
    let gib = |v: &Value| (v.as_f64().unwrap_or(0.0) / 1024.0).round();
    hw["baseline"] = json!(format!(
        "{}, {} CPUs and {} GiB RAM (host: {} CPUs, {} GiB)",
        hw["cpu_model"].as_str().unwrap_or("?"),
        hw["cpus"],
        gib(&hw["mem_mib"]),
        hw["host_cpus"],
        gib(&hw["host_mem_mib"]),
    ));
    let bot_cpus = hw["bot_cpu_list"].as_str().unwrap_or_default().to_owned();
    hw["bots"] = json!({
        "cpu_model": hw["cpu_model"],
        "cpus": bot_cpus.split(',').filter(|c| !c.is_empty()).count(),
        "cpu_list": bot_cpus,
        "same_machine": true,
    });
    Ok(hw)
}

pub(crate) fn ssh(host: &str, command: &str) -> Result<()> {
    crate::devenv::run(Command::new("ssh").args([host, command]))
}

pub(crate) fn git(root: &Path, args: &[&str]) -> Result<String> {
    command_output(Command::new("git").current_dir(root).args(args))
}

pub(crate) fn command_output(cmd: &mut Command) -> Result<String> {
    let out = cmd.output().map_err(|e| format!("{cmd:?}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else {
        Err(format!(
            "{cmd:?} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(target: u64, players: u64) -> Value {
        json!({"target": target, "players": players, "peak_players": players, "movement": "random"})
    }

    #[test]
    fn gate_settings_distinguish_world_and_player_resets() {
        let settings = |target, args: &[&str]| {
            let mut run = json!({"settings": {}});
            let options = parse(args).unwrap();
            run_settings(&mut run, &options, target, &Ok(Value::Null), &[], false);
            run["settings"].take()
        };
        let reuse = settings(Target::Hybrid, &[]);
        let players = settings(Target::Hybrid, &["--fresh-players"]);
        let world = settings(Target::Hybrid, &["--fresh-world"]);
        assert_eq!(reuse["start_state"], "reuse");
        assert_ne!(
            world,
            settings(Target::Hybrid, &["--fresh-world", "--settle", "20"])
        );
        assert_ne!(reuse, players);
        assert_ne!(reuse, world);
        assert_ne!(players, world);
        assert_eq!(settings(Target::Paper, &["--fresh-players"]), reuse);
        assert_eq!(
            settings(Target::Hybrid, &["--fresh-world", "--fresh-players"]),
            world
        );
    }

    #[test]
    fn bots_that_do_not_join_fail_the_run() {
        assert!(first_step_joined(&[], 50).is_err());
        let none = first_step_joined(&[step(50, 0)], 50).unwrap_err();
        assert!(none.contains("no bot joined"), "{none}");
        assert!(first_step_joined(&[step(50, 20)], 50).is_err());
        assert!(first_step_joined(&[step(50, 50), step(100, 10)], 50).is_ok());
    }

    #[test]
    fn a_step_the_history_reached_is_a_regression() {
        let planned = vec![(50, "random".to_owned()), (100, "random".to_owned())];
        let before = json!({"steps": [step(50, 50), step(100, 100)]});
        let now = json!({"server": "hybrid", "steps": [step(50, 50), step(100, 40)]});
        let lost = steps_lost(&now, &[before.clone(), before.clone()], &planned);
        assert_eq!(lost.len(), 1, "{lost:?}");
        let partial = json!({"steps": [step(50, 50), step(100, 60)]});
        assert_eq!(
            steps_lost(&now, &[before, partial], &planned),
            Vec::<String>::new()
        );
    }
}
