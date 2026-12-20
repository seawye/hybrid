//! `cargo xtask loadtest weak`: realistic mixed load on weak hardware (#270), on this machine.
//!
//! The server (built from this checkout) runs in its own directory with a fresh world under a
//! limit of one CPU and 1 GiB: `systemd-run --scope` with `CPUQuota` and `MemoryMax` (as root,
//! or through the `hybrid-limited` sudo helper), pinned to one CPU with
//! `taskset`; without systemd only the pinning applies and the result says so. Bots of
//! `tools/loadbot` on the other CPUs play like a small survival server: explorers fly through
//! new terrain, survival players walk, build, break and fight mobs near the spawn (difficulty
//! normal, natural spawning), and two players stand at an animal farm (500 cows) and a
//! redstone contraption (93 observer clocks). Records MSPT, TPS, RSS (also per minute, to see
//! the allocator return memory or not), CPU, chunk delivery to the bots and the bots' actions.
//! Output: `target/loadtest-weak/<time>/result.json` and the server log next to it.
//!
//! The memory gate (`--expect-view-distance`, `--hold-view-distance`, `--max-owned-mib`): the
//! run fails when the overworld's view distance under memory pressure never reached the
//! expected one, fell below the held one after reaching it, or the
//! memory the server holds itself (its cgroup's `anon` + `shmem`, what the view distance follows)
//! went above the bound; e.g. `--small --memory-mib 128 --expect-view-distance 4` for the
//! smallest machines.

use std::io::{BufRead, BufReader, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::Result;
use crate::loadtest::{command_output, git, mean, pct, round, show};

/// World seed of all runs (the benchmark seed).
const SEED: &str = "-578941029922802438";
/// The animal farm and the redstone contraption (corner x, y, z): platforms high above the
/// terrain, so they do not depend on the world.
const FARM: (i32, i32, i32) = (320, 240, 320);
const REDSTONE: (i32, i32, i32) = (-384, 240, 320);
/// Length of the phase profile (`/hybrid profile`) taken in the middle of the run.
const PROFILE_SECONDS: u64 = 120;
/// Chunks a watcher receives after its teleport before the builds start (most of its view).
const WATCHER_CHUNKS: u64 = 300;
/// Seconds between `/give` rounds that keep the survival bots supplied with blocks.
const GIVE_EVERY: u64 = 120;

/// The server's threads by name: the tick, the compute workers (generation, light, loading),
/// network I/O and the rest.
const THREAD_GROUPS: [&str; 4] = ["tick", "compute", "network", "other"];

fn thread_group(name: &str) -> usize {
    match name {
        "Server thread" => 0,
        n if n.starts_with("Compute") => 1,
        n if n.starts_with("hybrid-net") => 2,
        _ => 3,
    }
}

/// One group of bots: one `tools/loadbot` process.
struct Group {
    name: &'static str,
    prefix: &'static str,
    bots: u64,
    movement: &'static str,
    view_distance: u8,
}

const GROUPS: &[Group] = &[
    Group {
        name: "explorers",
        prefix: "ex",
        bots: 3,
        movement: "straight:sprint:90",
        view_distance: 10,
    },
    Group {
        name: "survival",
        prefix: "sv",
        bots: 3,
        movement: "survival",
        view_distance: 8,
    },
    Group {
        name: "farm",
        prefix: "fa",
        bots: 1,
        movement: "still",
        view_distance: 10,
    },
    Group {
        name: "redstone",
        prefix: "rs",
        bots: 1,
        movement: "still",
        view_distance: 10,
    },
];

/// The groups of `--small`: a few players on a small survival server.
const SMALL_GROUPS: &[Group] = &[
    Group {
        name: "explorers",
        prefix: "ex",
        bots: 1,
        movement: "straight:sprint:90",
        view_distance: 10,
    },
    Group {
        name: "survival",
        prefix: "sv",
        bots: 2,
        movement: "survival",
        view_distance: 8,
    },
];

struct Options {
    minutes: f64,
    /// A small survival server (`--small`): one explorer and two survival players, no farm
    /// and no redstone (#852: 128-256 MiB machines).
    small: bool,
    binary: Option<PathBuf>,
    /// A directory with `hybrid` and `loadbot`: nothing is built, results go below it.
    prebuilt: Option<PathBuf>,
    profile: &'static str,
    cpu: Option<u32>,
    memory_mib: u64,
    port: u16,
    rules: Vec<(String, String)>,
    /// The memory gate: the least view distance the overworld has to reach during the run.
    expect_view_distance: Option<u8>,
    /// The memory gate: once the overworld's view distance reached this, it has to stay there
    /// to the end of the run.
    hold_view_distance: Option<u8>,
    /// The memory gate: the most MiB the server may hold itself ([`cgroup_held_kib`]).
    max_owned_mib: Option<f64>,
}

fn parse(args: &[&str]) -> Result<Options> {
    let mut o = Options {
        minutes: 20.0,
        small: false,
        binary: None,
        prebuilt: None,
        profile: "release-fast",
        cpu: None,
        memory_mib: 1024,
        port: 30950,
        rules: Vec::new(),
        expect_view_distance: None,
        hold_view_distance: None,
        max_owned_mib: None,
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().copied().ok_or(format!("{arg} needs a value"));
        let bad = |e: &dyn std::fmt::Display| format!("{arg}: {e}");
        match *arg {
            "--minutes" => o.minutes = value()?.parse().map_err(|e| bad(&e))?,
            "--binary" => o.binary = Some(PathBuf::from(value()?)),
            "--prebuilt" => o.prebuilt = Some(PathBuf::from(value()?)),
            "--release" => o.profile = "release",
            "--small" => o.small = true,
            "--cpu" => o.cpu = Some(value()?.parse().map_err(|e| bad(&e))?),
            "--memory-mib" => o.memory_mib = value()?.parse().map_err(|e| bad(&e))?,
            "--port" => o.port = value()?.parse().map_err(|e| bad(&e))?,
            "--expect-view-distance" => {
                o.expect_view_distance = Some(value()?.parse().map_err(|e| bad(&e))?);
            }
            "--hold-view-distance" => {
                o.hold_view_distance = Some(value()?.parse().map_err(|e| bad(&e))?);
            }
            "--max-owned-mib" => o.max_owned_mib = Some(value()?.parse().map_err(|e| bad(&e))?),
            "--rule" => {
                let (key, rule) = value()?
                    .split_once('=')
                    .ok_or("--rule needs <key>=<value>")?;
                o.rules.push((key.to_owned(), rule.to_owned()));
            }
            _ => return Err(crate::USAGE.to_owned()),
        }
    }
    if o.minutes <= 0.0 {
        return Err("--minutes must be positive".into());
    }
    Ok(o)
}

/// What the readers of the server and the bots collected, by seconds since the start.
#[derive(Default)]
struct Collected {
    /// Duration of every tick in milliseconds.
    ticks: Vec<(f64, f64)>,
    /// RSS in KiB and CPU time in clock ticks of the server, every second.
    stats: Vec<(f64, u64, u64)>,
    /// The memory the server holds itself in KiB, every second ([`cgroup_held_kib`], else
    /// `RssAnon` + `RssShmem`).
    owned: Vec<(f64, u64)>,
    /// The most file pages the server mapped that its cgroup pays for (`file_mapped`, KiB):
    /// mostly its own program, read back after it paged it out.
    mapped_max_kib: u64,
    /// The overworld's view distance after each change memory pressure made (server log).
    view_distances: Vec<(f64, u8)>,
    /// CPU time in clock ticks per thread group ([`THREAD_GROUPS`]), every second.
    threads: Vec<(f64, [u64; 4])>,
    /// One report per second and bot group.
    bots: Vec<(f64, usize, Value)>,
    /// The server printed its "Done" line.
    ready: Option<f64>,
}

/// `cargo xtask loadtest weak [options]`.
pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    let o = parse(args)?;
    // `--prebuilt`: binaries copied to a machine without the checkout, results next to them.
    let (bin_dir, base) = if let Some(dir) = &o.prebuilt {
        (dir.clone(), dir.join("loadtest-weak"))
    } else {
        let mut build = vec!["build", "--locked", "--profile", o.profile, "-p", "loadbot"];
        if o.binary.is_none() {
            // The allocator of the release builds: the memory figures and the memory gate
            // are those of the server users run.
            build.extend([
                "-p",
                "hybrid",
                "--features",
                "hybrid/release-allocator",
            ]);
        }
        crate::devenv::run(crate::devenv::cargo(root).args(&build))?;
        (
            crate::target_dir(root).join(o.profile),
            crate::target_dir(root).join("loadtest-weak"),
        )
    };
    let server_bin = o
        .binary
        .clone()
        .unwrap_or_else(|| bin_dir.join("hybrid"));
    let server_bin =
        std::fs::canonicalize(&server_bin).map_err(|e| format!("{}: {e}", server_bin.display()))?;
    let loadbot = bin_dir.join("loadbot");

    let commit = git(root, &["rev-parse", "--short=12", "HEAD"]).unwrap_or_default();
    let stamp = command_output(Command::new("date").args(["-u", "+%Y%m%dT%H%M%SZ"]))?;
    let out = base.join(&stamp);
    let dir = out.join("server");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // The Vanilla data pack is downloaded once and shared by all runs.
    let cache = base.join("cache");
    std::fs::create_dir_all(&cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    std::os::unix::fs::symlink(&cache, dir.join("cache")).map_err(|e| format!("cache: {e}"))?;
    crate::write(&dir.join("eula.txt"), "eula=true\n")?;
    crate::write(&dir.join("server.properties"), &properties(o.port))?;

    let cpus = allowed_cpus()?;
    let server_cpu = o.cpu.unwrap_or(cpus[0]);
    let bot_cpus: Vec<u32> = cpus.iter().copied().filter(|&c| c != server_cpu).collect();
    let bot_cpus = if bot_cpus.is_empty() {
        cpus.clone()
    } else {
        bot_cpus
    };
    let bot_cpus = bot_cpus
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");

    let (mut cmd, limiter) = limited(server_cpu, o.memory_mib);
    cmd.arg("env").arg("HYBRID_TICK_LOG=tick.log");
    for (key, value) in &o.rules {
        let name = key.to_uppercase().replace('.', "__").replace('-', "_");
        cmd.arg(format!("HYBRID_{name}={value}"));
    }
    cmd.arg(&server_bin)
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    println!(
        "== loadtest weak: {} on CPU {server_cpu} ({limiter}), bots on CPUs {bot_cpus}, {} min",
        server_bin.display(),
        o.minutes
    );
    let start = Instant::now();
    let data = Arc::new(Mutex::new(Collected::default()));
    let mut server = cmd.spawn().map_err(|e| format!("server: {e}"))?;
    let stdout = server.stdout.take().ok_or("no server output")?;
    let stderr = server.stderr.take().ok_or("no server output")?;
    let log = std::fs::File::create(out.join("server.log")).map_err(|e| e.to_string())?;
    let log = Arc::new(Mutex::new(log));
    for stream in [
        Box::new(stdout) as Box<dyn std::io::Read + Send>,
        Box::new(stderr),
    ] {
        let data = Arc::clone(&data);
        let log = Arc::clone(&log);
        std::thread::spawn(move || read_server(stream, &log, start, &data));
    }
    let console = server.stdin.take().ok_or("no server input")?;
    let groups = if o.small { SMALL_GROUPS } else { GROUPS };
    let mut run = Run {
        groups,
        server,
        console,
        pid: None,
        bots: Vec::new(),
        data,
        start,
    };
    let result = run.measure(&o, &dir, &loadbot, &bot_cpus);
    let mapped_max_kib = run.data.lock().map_or(0, |d| d.mapped_max_kib);
    let cgroup = run
        .pid
        .map_or(Value::Null, |pid| cgroup_memory(pid, mapped_max_kib));
    run.stop();
    let mut result = result?;
    result["commit"] = json!(commit);
    result["date"] = json!(stamp);
    result["settings"] = json!({
        "minutes": o.minutes,
        "server_cpu": server_cpu,
        "bot_cpus": bot_cpus,
        "limiter": limiter,
        "memory_limit_mib": o.memory_mib,
        "profile": o.profile,
        "binary": o.binary.as_ref().map(|b| b.display().to_string()),
        "rules": o.rules.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>(),
        "small": o.small,
        "groups": groups.iter().map(|g| json!({
            "name": g.name, "bots": g.bots, "movement": g.movement,
            "view_distance": g.view_distance,
        })).collect::<Vec<_>>(),
    });
    result["cgroup"] = cgroup;
    let file = out.join("result.json");
    let text = serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?;
    crate::write(&file, &text)?;
    println!("wrote {}", file.display());
    if result["status"] == "failed" {
        return Err(result["note"].as_str().unwrap_or("failed").to_owned());
    }
    Ok(())
}

fn properties(port: u16) -> String {
    [
        format!("server-port={port}"),
        "online-mode=false".into(),
        "white-list=false".into(),
        "enforce-secure-profile=false".into(),
        format!("level-seed={SEED}"),
        "level-type=minecraft:normal".into(),
        "generate-structures=true".into(),
        "spawn-protection=0".into(),
        // Explorers fly above the terrain; watchers hover over their build.
        "allow-flight=true".into(),
        "difficulty=normal".into(),
        "view-distance=10".into(),
        "simulation-distance=10".into(),
        "pause-when-empty-seconds=0".into(),
        "max-players=100".into(),
    ]
    .join("\n")
        + "\n"
}

/// The CPUs this process may run on (`Cpus_allowed_list`, e.g. `0-3,8`).
fn allowed_cpus() -> Result<Vec<u32>> {
    let status = crate::read(Path::new("/proc/self/status"))?;
    let list = status
        .lines()
        .find_map(|l| l.strip_prefix("Cpus_allowed_list:"))
        .ok_or("no Cpus_allowed_list")?;
    let mut cpus = Vec::new();
    for part in list.trim().split(',') {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        let (a, b): (u32, u32) = (
            a.parse().map_err(|e| format!("cpus {list}: {e}"))?,
            b.parse().map_err(|e| format!("cpus {list}: {e}"))?,
        );
        cpus.extend(a..=b);
    }
    if cpus.is_empty() {
        return Err("no CPUs".into());
    }
    Ok(cpus)
}

/// The command prefix that runs the server on `cpu` with `memory_mib`, and what limits it.
fn limited(cpu: u32, memory_mib: u64) -> (Command, &'static str) {
    let works = |cmd: &mut Command| {
        cmd.stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    let scope = [
        "--scope".to_owned(),
        "--quiet".to_owned(),
        "-p".to_owned(),
        "CPUQuota=100%".to_owned(),
        "-p".to_owned(),
        format!("MemoryMax={memory_mib}M"),
        "-p".to_owned(),
        "MemorySwapMax=0".to_owned(),
    ];
    let pin = ["taskset".to_owned(), "-c".to_owned(), cpu.to_string()];
    if works(Command::new("systemd-run").args(&scope).arg("true")) {
        let mut cmd = Command::new("systemd-run");
        cmd.args(&scope).args(pin);
        return (cmd, "systemd scope: CPUQuota 100 %, MemoryMax, pinned");
    }
    // The helper starts the scope as the calling user.
    if works(Command::new("sudo").args(["-n", "hybrid-limited", &cpu.to_string(), "64", "true"]))
    {
        let mut cmd = Command::new("sudo");
        cmd.args([
            "-n",
            "hybrid-limited",
            &cpu.to_string(),
            &memory_mib.to_string(),
        ]);
        return (cmd, "hybrid-limited: CPUQuota 100 %, MemoryMax, pinned");
    }
    let mut cmd = Command::new(&pin[0]);
    cmd.args(&pin[1..]);
    (cmd, "taskset only: pinned to one CPU, no memory limit")
}

/// Memory accounting of the server's cgroup, if it has its own (`memory.peak`, OOM kills).
fn cgroup_memory(pid: u32, mapped_max_kib: u64) -> Value {
    let Ok(cgroup) = std::fs::read_to_string(format!("/proc/{pid}/cgroup")) else {
        return Value::Null;
    };
    let Some(path) = cgroup.lines().find_map(|l| l.strip_prefix("0::")) else {
        return Value::Null;
    };
    let dir = Path::new("/sys/fs/cgroup").join(path.trim_start_matches('/'));
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
    let mib = |name: &str| {
        read(name)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .map(|v| v / 1048576.0)
    };
    let oom = read("memory.events").and_then(|e| {
        e.lines()
            .find_map(|l| l.strip_prefix("oom_kill "))
            .and_then(|v| v.trim().parse::<u64>().ok())
    });
    let stat = read("memory.stat").unwrap_or_default();
    let program_mib = round(Some(mapped_max_kib as f64 / 1024.0));
    let refaults = stat_value(&stat, "workingset_refault_file");
    let major_faults = stat_value(&stat, "pgmajfault");
    let max = read("memory.max").map(|v| v.trim().to_owned());
    // A memory limit pays for the program pages the server read itself: when they do not fit
    // next to what it holds, the system reads them again all the time and ticks stall.
    if max.as_deref().is_some_and(|m| m != "max") {
        println!(
            "== cgroup: program and other mapped file pages up to {} MiB in the limit, {} file \
             refaults, {} major faults",
            show(&program_mib),
            refaults.map_or("-".to_owned(), |v| v.to_string()),
            major_faults.map_or("-".to_owned(), |v| v.to_string()),
        );
    }
    json!({
        "path": path,
        "memory_peak_mib": round(mib("memory.peak")),
        "memory_max": max,
        "oom_kills": oom,
        "mapped_file_max_mib": program_mib,
        "file_refaults": refaults,
        "major_faults": major_faults,
    })
}

/// `anon` + `shmem` of the server's cgroup in KiB: what the memory limit counts besides the
/// file pages the system can drop, exactly (the process's `RssAnon` is a per-CPU estimate
/// that reads tens of MiB too high on hosts with many CPUs). `None` outside a cgroup v2.
fn cgroup_held_kib(pid: u32) -> Option<u64> {
    let stat = cgroup_stat(pid)?;
    Some((stat_value(&stat, "anon")? + stat_value(&stat, "shmem").unwrap_or(0)) >> 10)
}

/// The `memory.stat` of the process's cgroup (v2).
fn cgroup_stat(pid: u32) -> Option<String> {
    let cgroup = std::fs::read_to_string(format!("/proc/{pid}/cgroup")).ok()?;
    let path = cgroup.lines().find_map(|l| l.strip_prefix("0::"))?;
    std::fs::read_to_string(
        Path::new("/sys/fs/cgroup")
            .join(path.trim_start_matches('/'))
            .join("memory.stat"),
    )
    .ok()
}

/// One counter of a `memory.stat`.
fn stat_value(stat: &str, key: &str) -> Option<u64> {
    stat.lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
        .and_then(|v| v.trim().parse::<u64>().ok())
}

/// Logs the server's output and notes when it is ready.
fn read_server(
    out: impl std::io::Read,
    log: &Mutex<std::fs::File>,
    start: Instant,
    data: &Mutex<Collected>,
) {
    for line in BufReader::new(out).lines().map_while(std::io::Result::ok) {
        if let Ok(mut log) = log.lock() {
            let _ = writeln!(log, "{line}");
        }
        if line.contains("Done (")
            && let Ok(mut d) = data.lock()
            && d.ready.is_none()
        {
            d.ready = Some(start.elapsed().as_secs_f64());
        }
        if let Some(distance) = overworld_view_distance(&line)
            && let Ok(mut d) = data.lock()
        {
            d.view_distances
                .push((start.elapsed().as_secs_f64(), distance));
        }
    }
}

/// The view distance of a log line in which memory pressure changed the overworld's
/// (`minecraft:overworld: ... view distance <n> ...`).
fn overworld_view_distance(line: &str) -> Option<u8> {
    let (_, rest) = line.split_once("minecraft:overworld: ")?;
    let (_, number) = rest.split_once("view distance ")?;
    number
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

/// The memory gate of `o` on a finished run's `result`: what failed, empty when it passed or
/// was not asked for.
fn memory_gate(o: &Options, result: &Value, view_distances: &[(f64, u8)]) -> Vec<String> {
    let mut failed = Vec::new();
    if let Some(expected) = o.expect_view_distance {
        // Without a change in the log memory pressure never lowered it: the configured 10.
        let reached = view_distances.iter().map(|v| v.1).max().unwrap_or(10);
        if reached < expected {
            failed.push(format!(
                "the view distance reached {reached}, expected at least {expected}"
            ));
        }
    }
    if let Some(held) = o.hold_view_distance {
        let since = view_distances.iter().position(|v| v.1 >= held);
        let lowest = since.and_then(|i| view_distances[i..].iter().map(|v| v.1).min());
        match lowest {
            None if !view_distances.is_empty() => failed.push(format!(
                "the view distance never reached {held}, expected to hold it"
            )),
            Some(lowest) if lowest < held => failed.push(format!(
                "the view distance fell to {lowest} after it reached {held}, expected to hold it"
            )),
            _ => {}
        }
    }
    if let (Some(bound), Some(peak)) = (o.max_owned_mib, result["owned_mib"]["max"].as_f64())
        && peak > bound
    {
        failed.push(format!(
            "the server held {peak} MiB itself, at most {bound} allowed"
        ));
    }
    failed
}

struct Bots {
    child: Child,
    input: ChildStdin,
}

struct Run {
    groups: &'static [Group],
    server: Child,
    console: ChildStdin,
    /// The server process itself (the child may be a wrapper).
    pid: Option<u32>,
    bots: Vec<Bots>,
    data: Arc<Mutex<Collected>>,
    start: Instant,
}

impl Run {
    fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    fn console(&mut self, lines: &[String]) -> Result<()> {
        for line in lines {
            writeln!(self.console, "{line}").map_err(|e| format!("console: {e}"))?;
        }
        self.console.flush().map_err(|e| format!("console: {e}"))
    }

    /// A counter of the newest report of a bot group.
    fn counter(&self, group: usize, key: &str) -> u64 {
        self.data.lock().map_or(0, |d| {
            d.bots
                .iter()
                .rev()
                .find(|(_, g, _)| *g == group)
                .and_then(|(_, _, v)| v[key].as_u64())
                .unwrap_or(0)
        })
    }

    fn online(&self, group: usize) -> u64 {
        self.counter(group, "online")
    }

    fn measure(
        &mut self,
        o: &Options,
        dir: &Path,
        loadbot: &Path,
        bot_cpus: &str,
    ) -> Result<Value> {
        // Ready: the "Done" line, at most 5 minutes (a first run downloads the data pack).
        while self.data.lock().map_err(|_| "poisoned")?.ready.is_none() {
            if self.now() > 300.0 {
                return Err("the server did not start within 300 s".into());
            }
            if let Ok(Some(status)) = self.server.try_wait() {
                return Err(format!("the server exited: {status}"));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let ready_s = self.data.lock().map_err(|_| "poisoned")?.ready;
        self.pid = server_pid(self.server.id());
        let pid = self.pid.ok_or("cannot find the server process")?;
        {
            let data = Arc::clone(&self.data);
            let tick_log = dir.join("tick.log");
            let start = self.start;
            std::thread::spawn(move || sample(pid, &tick_log, start, &data));
        }
        std::thread::sleep(Duration::from_secs(10));
        let idle = self.window(self.now() - 8.0, self.now());

        for (i, g) in self.groups.iter().enumerate() {
            let mut child = Command::new("taskset")
                .args(["-c", bot_cpus])
                .arg(loadbot)
                .args(["--host", "127.0.0.1", "--port", &o.port.to_string()])
                .args(["--join-rate", "2", "--radius", "48", "--prefix", g.prefix])
                .args(["--view-distance", &g.view_distance.to_string()])
                .args(["--movement", g.movement, "--seed", &(i + 1).to_string()])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .map_err(|e| format!("loadbot: {e}"))?;
            let out = child.stdout.take().ok_or("no loadbot output")?;
            let mut input = child.stdin.take().ok_or("no loadbot input")?;
            writeln!(input, "target {}", g.bots).map_err(|e| format!("loadbot: {e}"))?;
            let data = Arc::clone(&self.data);
            let start = self.start;
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(std::io::Result::ok) {
                    if let (Ok(v), Ok(mut d)) = (serde_json::from_str::<Value>(&line), data.lock())
                    {
                        d.bots.push((start.elapsed().as_secs_f64(), i, v));
                    }
                }
            });
            self.bots.push(Bots { child, input });
        }
        let joined = self.now();
        while (0..self.groups.len()).any(|i| self.online(i) < self.groups[i].bots) {
            if self.now() - joined > 120.0 {
                return Err("not all bots joined within 120 s".into());
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        let setup_s = self.set_up()?;
        std::thread::sleep(Duration::from_secs(10));

        let from = self.now();
        let to = from + o.minutes * 60.0;
        let mut next_give = from + GIVE_EVERY as f64;
        // The phase profile of two minutes in the middle of the run (written under the server
        // directory).
        let mut profile_at =
            Some(from + (o.minutes * 60.0 - PROFILE_SECONDS as f64).max(0.0) / 2.0);
        let mut minutes = Vec::new();
        let mut minute_start = from;
        while self.now() < to {
            std::thread::sleep(Duration::from_secs(1));
            if let Ok(Some(status)) = self.server.try_wait() {
                return Ok(json!({
                    "status": "failed",
                    "note": format!("the server exited during the run: {status}"),
                    "minutes": minutes,
                }));
            }
            if profile_at.is_some_and(|t| self.now() >= t) {
                profile_at = None;
                self.console(&[format!("hybrid profile {PROFILE_SECONDS}")])?;
            }
            if self.now() >= next_give {
                next_give += GIVE_EVERY as f64;
                self.console(&["give @a minecraft:dirt 64".to_owned()])?;
            }
            if self.now() - minute_start >= 60.0 {
                // The memory breakdown (chunks, entities, other) goes to the server log.
                self.console(&["hybrid memory".to_owned()])?;
                let end = self.now();
                let w = self.window(minute_start, end);
                println!(
                    "   minute {:>2}: MSPT p50 {} p95 {} max {} ms, TPS {}, RSS {} MiB, CPU {} %, \
                     tick CPU {} ms/tick, chunk wait p95 {} ms, {} bots online",
                    minutes.len() + 1,
                    show(&w["mspt"]["p50"]),
                    show(&w["mspt"]["p95"]),
                    show(&w["mspt"]["max"]),
                    show(&w["tps"]),
                    show(&w["rss_mib"]["max"]),
                    show(&w["cpu_percent"]),
                    show(&w["threads"]["tick"]["cpu_ms_per_tick"]),
                    show(&w["bots"]["chunk_ms_p95"]),
                    w["bots"]["online"],
                );
                minutes.push(w);
                minute_start = end;
            }
        }
        let mut result = self.window(from, to);
        result["start_s"] = round(ready_s);
        result["watcher_view_s"] = round(Some(setup_s));
        result["idle"] = idle;
        result["minutes"] = json!(minutes);
        let profiles: Vec<String> = std::fs::read_dir(dir.join("profiles"))
            .map(|d| {
                d.filter_map(|e| Some(e.ok()?.path().display().to_string()))
                    .collect()
            })
            .unwrap_or_default();
        result["profiles"] = json!(profiles);
        println!(
            "== {} min: MSPT mean {} p50 {} p95 {} p99 {} max {} ms, TPS {}, ticks over 50 ms {}, \
             RSS max {} MiB, CPU {} % (tick {} ms/tick, compute {} %), chunks {}/s, chunk wait \
             p50 {} p95 {} ms",
            o.minutes,
            show(&result["mspt"]["mean"]),
            show(&result["mspt"]["p50"]),
            show(&result["mspt"]["p95"]),
            show(&result["mspt"]["p99"]),
            show(&result["mspt"]["max"]),
            show(&result["tps"]),
            result["mspt"]["over_50ms"],
            show(&result["rss_mib"]["max"]),
            show(&result["cpu_percent"]),
            show(&result["threads"]["tick"]["cpu_ms_per_tick"]),
            show(&result["threads"]["compute"]["cpu_percent"]),
            show(&result["bots"]["chunks_per_s"]),
            show(&result["bots"]["chunk_ms_p50"]),
            show(&result["bots"]["chunk_ms_p95"]),
        );
        let gate = self.memory_gate(o, &mut result);
        let online: u64 = (0..self.groups.len()).map(|i| self.online(i)).sum();
        let wanted: u64 = self.groups.iter().map(|g| g.bots).sum();
        if online < wanted {
            result["status"] = json!("failed");
            result["note"] = json!(format!("only {online} of {wanted} bots online at the end"));
        } else if !gate.is_empty() {
            result["status"] = json!("failed");
            result["note"] = json!(format!("memory gate: {}", gate.join("; ")));
        }
        Ok(result)
    }

    /// The overworld's view distance changes into `result`, the memory line, and what failed of
    /// the memory gate of `o` ([`memory_gate`]).
    fn memory_gate(&self, o: &Options, result: &mut Value) -> Vec<String> {
        let view_distances = self
            .data
            .lock()
            .map(|d| d.view_distances.clone())
            .unwrap_or_default();
        result["view_distances"] = json!(view_distances);
        let gate = memory_gate(o, result, &view_distances);
        println!(
            "== memory: held {} MiB at most (RSS {} MiB), view distance {}{}",
            show(&result["owned_mib"]["max"]),
            show(&result["rss_mib"]["max"]),
            view_distances.last().map_or(10, |v| v.1),
            if gate.is_empty() {
                String::new()
            } else {
                format!("; memory gate failed: {}", gate.join("; "))
            }
        );
        gate
    }

    /// Supplies the players with blocks; the full run also builds the animal farm and the
    /// redstone contraption once the watchers' terrain is there. Returns how long the watchers
    /// waited for their terrain (0 for `--small`).
    fn set_up(&mut self) -> Result<f64> {
        if self.groups.len() < GROUPS.len() {
            self.console(&["give @a minecraft:dirt 64".to_owned()])?;
            return Ok(0.0);
        }
        let (fx, fy, fz) = FARM;
        let (rx, ry, rz) = REDSTONE;
        let watchers = [self.groups.len() - 2, self.groups.len() - 1];
        let before = watchers.map(|g| self.counter(g, "chunks"));
        let teleported = self.now();
        self.console(&[
            "give @a minecraft:dirt 64".to_owned(),
            format!("tp fa00000 {} {} {}", fx + 32, fy + 12, fz + 32),
            format!("tp rs00000 {} {} {}", rx + 32, ry + 12, rz + 32),
        ])?;
        // The terrain under the builds is generated for the watchers first (their view, about
        // 300 chunks each): building next to chunks that are not there yet would load them
        // synchronously, as in Vanilla.
        while watchers
            .iter()
            .zip(before)
            .any(|(&g, b)| self.counter(g, "chunks").saturating_sub(b) < WATCHER_CHUNKS)
        {
            if self.now() - teleported > 300.0 {
                return Err("the watchers' chunks did not arrive within 300 s".into());
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        let mut build = crate::bench::mobs(fx, fy, fz);
        build.extend(crate::bench::redstone(rx, ry, rz));
        self.console(&build)?;
        Ok(self.now() - teleported)
    }

    /// Server and bot metrics of the window `from`..`to` (seconds since the start).
    fn window(&self, from: f64, to: f64) -> Value {
        let Ok(d) = self.data.lock() else {
            return Value::Null;
        };
        let inside = |t: f64| t >= from && t <= to;
        let mut ticks: Vec<f64> = d
            .ticks
            .iter()
            .filter(|(t, _)| inside(*t))
            .map(|(_, ms)| *ms)
            .collect();
        ticks.sort_by(f64::total_cmp);
        let stats: Vec<&(f64, u64, u64)> = d.stats.iter().filter(|s| inside(s.0)).collect();
        // Per thread group: CPU share, and CPU milliseconds per tick (robust against other
        // load on the same CPU, unlike the tick's wall time).
        let per_thread: Vec<&(f64, [u64; 4])> = d.threads.iter().filter(|s| inside(s.0)).collect();
        let mut threads = serde_json::Map::new();
        if let (Some(a), Some(b)) = (per_thread.first(), per_thread.last())
            && b.0 > a.0
        {
            let hz = clock_ticks();
            for (i, name) in THREAD_GROUPS.iter().enumerate() {
                let used = b.1[i].saturating_sub(a.1[i]) as f64 / hz;
                threads.insert(
                    (*name).to_owned(),
                    json!({
                        "cpu_percent": round(Some(used / (b.0 - a.0) * 100.0)),
                        "cpu_ms_per_tick": round((!ticks.is_empty()).then(|| used * 1e3 / ticks.len() as f64)),
                    }),
                );
            }
        }
        let rss: Vec<f64> = stats.iter().map(|s| s.1 as f64 / 1024.0).collect();
        let owned: Vec<f64> = d
            .owned
            .iter()
            .filter(|s| inside(s.0))
            .map(|s| s.1 as f64 / 1024.0)
            .collect();
        let cpu = match (stats.first(), stats.last()) {
            (Some(a), Some(b)) if b.0 > a.0 => {
                Some(b.2.saturating_sub(a.2) as f64 / (b.0 - a.0) * 100.0 / clock_ticks())
            }
            _ => None,
        };
        let samples = |key: &str| {
            let mut v: Vec<f64> = d
                .bots
                .iter()
                .filter(|(t, _, _)| inside(*t))
                .flat_map(|(_, _, r)| r[key].as_array().cloned().unwrap_or_default())
                .filter_map(|x| x.as_f64())
                .collect();
            v.sort_by(f64::total_cmp);
            v
        };
        // Per group the first and last report of the window: counter deltas.
        let delta = |key: &str| -> u64 {
            (0..self.groups.len())
                .map(|g| {
                    let mut it = d.bots.iter().filter(|(t, i, _)| *i == g && inside(*t));
                    let first = it.next().map_or(0, |r| r.2[key].as_u64().unwrap_or(0));
                    let last = it
                        .next_back()
                        .map_or(first, |r| r.2[key].as_u64().unwrap_or(0));
                    last.saturating_sub(first)
                })
                .sum()
        };
        let online: u64 = (0..self.groups.len())
            .map(|g| {
                d.bots
                    .iter()
                    .rfind(|(t, i, _)| *i == g && inside(*t))
                    .and_then(|r| r.2["online"].as_u64())
                    .unwrap_or(0)
            })
            .sum();
        let mut errors = serde_json::Map::new();
        for (_, _, r) in d.bots.iter().filter(|(t, _, _)| inside(*t)) {
            if let Some(e) = r["errors"].as_object() {
                for (k, v) in e {
                    let n = errors.get(k).and_then(Value::as_u64).unwrap_or(0);
                    errors.insert(k.clone(), json!(n + v.as_u64().unwrap_or(0)));
                }
            }
        }
        let chunk_ms = samples("chunk_ms");
        let full_view = samples("full_view_ms");
        let rtt = samples("rtt_ms");
        let seconds = (to - from).max(1e-9);
        json!({
            "seconds": round(Some(to - from)),
            "mspt": {
                "ticks": ticks.len(),
                "mean": round(mean(&ticks)),
                "p50": round(pct(&ticks, 50.0)),
                "p95": round(pct(&ticks, 95.0)),
                "p99": round(pct(&ticks, 99.0)),
                "max": round(ticks.last().copied()),
                "over_50ms": ticks.iter().filter(|&&t| t > 50.0).count(),
            },
            "tps": round(Some((ticks.len() as f64 / seconds).min(20.0))),
            "rss_mib": {
                "min": round(rss.iter().copied().reduce(f64::min)),
                "mean": round(mean(&rss)),
                "max": round(rss.iter().copied().reduce(f64::max)),
                "last": round(rss.last().copied()),
            },
            "owned_mib": {
                "mean": round(mean(&owned)),
                "max": round(owned.iter().copied().reduce(f64::max)),
            },
            "cpu_percent": round(cpu),
            "threads": threads,
            "bots": {
                "online": online,
                "chunks_per_s": round(Some(delta("chunks") as f64 / seconds)),
                "chunk_ms_p50": round(pct(&chunk_ms, 50.0)),
                "chunk_ms_p95": round(pct(&chunk_ms, 95.0)),
                "chunk_ms_max": round(chunk_ms.last().copied()),
                "full_view_ms_p50": round(pct(&full_view, 50.0)),
                "rtt_ms_p50": round(pct(&rtt, 50.0)),
                "rtt_ms_p95": round(pct(&rtt, 95.0)),
                "teleports": delta("teleports"),
                "attacks": delta("attacks"),
                "placed": delta("placed"),
                "broken": delta("broken"),
                "deaths": delta("deaths"),
                "disconnected": delta("disconnected"),
                "errors": errors,
            },
        })
    }

    fn stop(mut self) {
        for mut b in std::mem::take(&mut self.bots) {
            let _ = writeln!(b.input, "quit");
            drop(b.input);
            let _ = b.child.wait();
        }
        let _ = writeln!(self.console, "stop");
        let _ = self.console.flush();
        let deadline = Instant::now() + Duration::from_secs(90);
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.server.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        eprintln!("warning: the server did not stop within 90 s; killing it");
        if let Some(pid) = self.pid {
            let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
        }
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

fn clock_ticks() -> f64 {
    command_output(Command::new("getconf").arg("CLK_TCK"))
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100.0)
}

/// The server process: `child` itself or its newest descendant named `hybrid` (the
/// child may be `sudo`).
fn server_pid(child: u32) -> Option<u32> {
    let comm = |pid: u32| std::fs::read_to_string(format!("/proc/{pid}/comm")).ok();
    let mut todo = vec![child];
    while let Some(pid) = todo.pop() {
        if comm(pid).is_some_and(|c| c.trim() == "hybrid") {
            return Some(pid);
        }
        let children = std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"));
        todo.extend(
            children
                .unwrap_or_default()
                .split_whitespace()
                .filter_map(|p| p.parse::<u32>().ok()),
        );
    }
    None
}

/// User plus system time in clock ticks from a `stat` file of `/proc`.
fn stat_cpu(stat: &str) -> u64 {
    let Some((_, rest)) = stat.rsplit_once(") ") else {
        return 0;
    };
    let f: Vec<u64> = rest
        .split_whitespace()
        .take(13)
        .map(|v| v.parse().unwrap_or(0))
        .collect();
    f.get(11).copied().unwrap_or(0) + f.get(12).copied().unwrap_or(0)
}

/// Every second: RSS and CPU time of the server, and the new lines of its tick log.
fn sample(pid: u32, tick_log: &Path, start: Instant, data: &Mutex<Collected>) {
    let mut offset = 0u64;
    let mut rest = String::new();
    loop {
        let t = start.elapsed().as_secs_f64();
        let Ok(status) = std::fs::read_to_string(format!("/proc/{pid}/status")) else {
            return;
        };
        let kib = |key: &str| {
            status
                .lines()
                .find_map(|l| l.strip_prefix(key))
                .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
                .unwrap_or(0)
        };
        let rss = kib("VmRSS:");
        let owned = cgroup_held_kib(pid).unwrap_or_else(|| kib("RssAnon:") + kib("RssShmem:"));
        let mapped = cgroup_stat(pid).and_then(|s| stat_value(&s, "file_mapped"));
        let cpu = std::fs::read_to_string(format!("/proc/{pid}/stat")).map_or(0, |s| stat_cpu(&s));
        let mut new = String::new();
        if let Ok(mut f) = std::fs::File::open(tick_log)
            && f.seek(SeekFrom::Start(offset)).is_ok()
            && let Ok(n) = f.read_to_string(&mut new)
        {
            offset += n as u64;
        }
        rest.push_str(&new);
        let complete = rest.rfind('\n').map_or(0, |i| i + 1);
        let lines: Vec<f64> = rest[..complete]
            .lines()
            .filter_map(|l| l.trim().parse::<f64>().ok())
            .map(|ns| ns / 1e6)
            .collect();
        rest.drain(..complete);
        let mut groups = [0u64; 4];
        if let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) {
            for task in tasks.flatten() {
                let path = task.path();
                let (Ok(comm), Ok(stat)) = (
                    std::fs::read_to_string(path.join("comm")),
                    std::fs::read_to_string(path.join("stat")),
                ) else {
                    continue;
                };
                groups[thread_group(comm.trim())] += stat_cpu(&stat);
            }
        }
        if let Ok(mut d) = data.lock() {
            d.stats.push((t, rss, cpu));
            d.owned.push((t, owned));
            d.mapped_max_kib = d.mapped_max_kib.max(mapped.unwrap_or(0) >> 10);
            d.threads.push((t, groups));
            d.ticks.extend(lines.into_iter().map(|ms| (t, ms)));
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}
