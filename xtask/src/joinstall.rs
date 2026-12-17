//! `cargo xtask join-stall`: the guard against tick threads that wait for background work
//! while players join, respawn, change dimension or teleport (a join once waited on the
//! world's thread for the advancements a compute worker read, 20 to 60 s on a busy host).
//!
//! A release-fast server with a fresh world (default profile) runs pinned to two cores; its
//! spawn area stays loaded (`warm-spawn`) and, while it is empty, it releases what a join
//! builds again every second (`release-when-empty`). Once the spawn area is there, busy loops
//! at the normal OS priority share the server's cores, so the compute workers (lowered
//! priority, the idle scheduling class where the host allows it) get almost no CPU time, as
//! on a busy host, while the tick threads still get their share. Then players join: one per
//! second and a burst at once; what their joins need and the workers have not built must not
//! hold up a tick. Once they are in, they walk, two change dimension, one teleports to chunks
//! nobody generated and two die and respawn.
//!
//! The run fails when the watchdog warns (no tick finished for [`STALL_SECONDS`]), the
//! server falls behind ("Can't keep up"), a player does not get in within [`JOIN_LIMIT`] or
//! is disconnected. Linux only (`taskset`). Server folder and logs: `target/join-stall/`.
//! A failure prints what explains it without the server folder (a build cleanup may remove it
//! before anybody looks): the watchdog's reports with the tick thread's phase and stack, the
//! guard's own steps in between, and per stall the threads that were runnable on the server's
//! cores at that moment with the host's load.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

use crate::Result;
use crate::robustness::free_port;
use crate::roundtrip::{Server, clean_env};
use hybrid_datagen::vanilla::remove_dir;

/// Seconds without a finished tick after which the watchdog warns: the bound on a stall.
const STALL_SECONDS: u32 = 1;
/// Time after the start for the spawn area and the first releases of the empty server.
const WARM_TIME: Duration = Duration::from_secs(10);
/// Time the busy loops run before the first login (the empty server releases meanwhile).
const BUSY_LEAD: Duration = Duration::from_secs(2);
/// How long the busy loops share the server's cores after the first logins.
const BUSY_TIME: Duration = Duration::from_secs(15);
/// Longest time from the first login until every player is in.
const JOIN_LIMIT: Duration = Duration::from_secs(90);
/// Time the players walk after the dimension changes, teleports and deaths.
const WALK_TIME: Duration = Duration::from_secs(10);
/// Time the server may take to start.
const START_LIMIT: Duration = Duration::from_secs(180);
/// Players that join one per second.
const STEADY: u32 = 3;
/// Players that join at once.
const BURST: u32 = 4;
const SEED: &str = "1088";
/// Lines of the server log that fail the run.
const STALL_SIGNS: [&str; 2] = ["has not responded for", "Can't keep up!"];
/// Prefix of the guard's own step lines among the server's lines.
const MARK: &str = "[join-stall]";
/// Stalls whose runnable threads are listed (the first ones; later ones repeat the picture).
const SNAPSHOTS: usize = 3;

pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    if !cfg!(target_os = "linux") {
        return Err("join-stall pins the server with taskset: Linux only".into());
    }
    let mut binary = None;
    let mut loadbot = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next()
                .map(PathBuf::from)
                .ok_or_else(|| format!("{arg} needs a value"))
        };
        match *arg {
            "--binary" => binary = Some(value()?),
            "--loadbot" => loadbot = Some(value()?),
            other => return Err(format!("join-stall: unknown argument {other}")),
        }
    }
    let bins = crate::target_dir(root).join("release-fast");
    if binary.is_none() || loadbot.is_none() {
        crate::idlecpu::build(root, binary.is_none(), loadbot.is_none())?;
    }
    let hybrid = binary.unwrap_or_else(|| bins.join("hybrid"));
    let loadbot = loadbot.unwrap_or_else(|| bins.join("loadbot"));
    let out = crate::target_dir(root).join("join-stall");
    remove_dir(&out)?;
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let cores = server_cores()?;
    let mut run = Run::start(&hybrid, &out, &cores)?;
    let result = run.drive(&loadbot, &cores);
    run.end();
    let log = out.join("run.log");
    if run.server.seen.iter().any(|l| is_stall(l)) {
        return Err(format!(
            "join-stall: the server stalled for more than {STALL_SECONDS} s (server cores {cores}):\n{}\n{}see {}",
            report(&run.server.seen),
            run.snapshots.join(""),
            log.display()
        ));
    }
    let joined = result.map_err(|e| format!("join-stall: {e}; see {}", log.display()))?;
    println!(
        "join-stall: ok, no tick took {STALL_SECONDS} s; {} players in after {:.1} s; logs in {}",
        STEADY + BURST,
        joined.as_secs_f64(),
        out.display()
    );
    Ok(())
}

fn is_stall(line: &str) -> bool {
    STALL_SIGNS.iter().any(|sign| line.contains(sign))
}

/// The lines that explain a stall: the watchdog's (its warnings with the busy threads' phases
/// and stacks), the server falling behind and the guard's steps.
fn report(seen: &[String]) -> String {
    let lines: Vec<&str> = seen
        .iter()
        .filter(|l| l.contains("[Server Watchdog/") || l.starts_with(MARK) || is_stall(l))
        .map(String::as_str)
        .collect();
    lines.join("\n")
}

/// The threads runnable on `cores` right now (state R; the busy loops are among them) and the
/// host's load: who took the server's CPU time while a tick stalled.
fn snapshot(cores: &str, stall: &str) -> String {
    let cores: Vec<&str> = cores.split(',').collect();
    let load = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let mut text = format!("while {stall:?}: load {}", load.trim());
    let ps = Command::new("ps")
        .args(["-eLo", "psr=,stat=,cls=,ni=,pid=,tid=,comm="])
        .output();
    match ps {
        Ok(out) => {
            let listing = String::from_utf8_lossy(&out.stdout);
            let mut others = 0;
            let _ = writeln!(text, "; runnable on cores {}:", cores.join(","));
            for line in listing.lines() {
                let mut fields = line.split_whitespace();
                let (Some(psr), Some(stat)) = (fields.next(), fields.next()) else {
                    continue;
                };
                if !stat.starts_with('R') {
                    continue;
                }
                if cores.contains(&psr) {
                    let _ = writeln!(text, "  {}", line.trim());
                } else {
                    others += 1;
                }
            }
            let _ = writeln!(
                text,
                "  ({others} more runnable threads on the other cores)"
            );
        }
        Err(e) => {
            let _ = writeln!(text, "; ps: {e}");
        }
    }
    text
}

/// The two last cores this process may run on (all of them if it has fewer), as a `taskset`
/// list.
fn server_cores() -> Result<String> {
    let status = std::fs::read_to_string("/proc/self/status").map_err(|e| e.to_string())?;
    let list = status
        .lines()
        .find_map(|l| l.strip_prefix("Cpus_allowed_list:"))
        .ok_or("no Cpus_allowed_list in /proc/self/status")?;
    let mut cores = Vec::new();
    for part in list.trim().split(',') {
        let (from, to) = part.split_once('-').unwrap_or((part, part));
        let from: u32 = from.parse().map_err(|e| format!("{list}: {e}"))?;
        let to: u32 = to.parse().map_err(|e| format!("{list}: {e}"))?;
        cores.extend(from..=to);
    }
    let last: Vec<String> = cores.iter().rev().take(2).map(u32::to_string).collect();
    if last.is_empty() {
        return Err(format!("no cores in {list:?}"));
    }
    Ok(last.join(","))
}

/// The server under test with its console, the load bots and the busy loops.
struct Run {
    server: Server,
    console: ChildStdin,
    out: PathBuf,
    port: u16,
    bots: Vec<(Child, ChildStdin)>,
    busy: Vec<Child>,
    cores: String,
    /// Server lines already looked at for stalls.
    checked: usize,
    /// Runnable threads and host load at the first stalls.
    snapshots: Vec<String>,
    start: Instant,
}

impl Run {
    fn start(hybrid: &Path, out: &Path, cores: &str) -> Result<Run> {
        let port = free_port()?;
        let mut cmd = Command::new("taskset");
        clean_env(&mut cmd);
        cmd.arg("-c")
            .arg(cores)
            .arg(hybrid)
            .current_dir(out)
            .env("HYBRID_EULA", "true")
            .env("HYBRID_SERVER_IP", "127.0.0.1")
            .env("HYBRID_SERVER_PORT", port.to_string())
            .env("HYBRID_ONLINE_MODE", "false")
            .env("HYBRID_ALLOW_FLIGHT", "true")
            .env("HYBRID_LEVEL_SEED", SEED)
            .env("HYBRID_PERFORMANCE__CHUNKS__WARM_SPAWN", "true")
            .env("HYBRID_PERFORMANCE__MEMORY__RELEASE_WHEN_EMPTY", "1")
            .env("HYBRID_VIEW_DISTANCE", "4")
            .env("HYBRID_SIMULATION_DISTANCE", "4")
            .env(
                "HYBRID_WATCHDOG__EARLY_WARNING_AFTER",
                STALL_SECONDS.to_string(),
            )
            .env("HYBRID_WATCHDOG__WARNING_INTERVAL", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("taskset {}: {e}", hybrid.display()))?;
        let console = child.stdin.take().ok_or("no server console")?;
        let mut server = Server::attach(child, &out.join("run.log"))?;
        server.wait_for("Done (", START_LIMIT)?;
        Ok(Run {
            server,
            console,
            out: out.to_owned(),
            port,
            bots: Vec::new(),
            busy: Vec::new(),
            cores: cores.to_owned(),
            checked: 0,
            snapshots: Vec::new(),
            start: Instant::now(),
        })
    }

    /// Reads the server's new lines; at the first stalls notes what ran on its cores.
    fn pump(&mut self) -> bool {
        let alive = self.server.pump();
        for i in self.checked..self.server.seen.len() {
            let line = &self.server.seen[i];
            if self.snapshots.len() < SNAPSHOTS && is_stall(line) {
                self.snapshots.push(snapshot(&self.cores, line));
            }
        }
        self.checked = self.server.seen.len();
        alive
    }

    fn pause(&mut self, d: Duration) {
        let until = Instant::now() + d;
        while Instant::now() < until {
            self.pump();
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Notes a step of the guard among the server's lines (for the failure report).
    fn mark(&mut self, step: &str) {
        self.pump();
        let at = self.start.elapsed().as_secs_f64();
        self.server
            .seen
            .push(format!("{MARK} {at:.1} s after Done: {step}"));
        self.checked = self.server.seen.len();
    }

    /// Joins the players under load, then moves them around; returns the time until all were
    /// in.
    fn drive(&mut self, loadbot: &Path, cores: &str) -> Result<Duration> {
        self.pause(WARM_TIME);
        self.mark("busy loops start");
        for core in cores.split(',') {
            let busy = Command::new("taskset")
                .args(["-c", core, "sh", "-c", "while :; do :; done"])
                .stdin(Stdio::null())
                .spawn()
                .map_err(|e| format!("busy loop: {e}"))?;
            self.busy.push(busy);
        }
        self.pause(BUSY_LEAD);
        self.mark("players join");
        let t = Instant::now();
        self.bots(loadbot, "s", STEADY, &["--join-rate", "1"])?;
        self.bots(
            loadbot,
            "b",
            BURST,
            &["--join-rate", "50", "--join-concurrency", "8"],
        )?;
        let players = usize::try_from(STEADY + BURST).unwrap_or(usize::MAX);
        loop {
            if t.elapsed() >= BUSY_TIME && !self.busy.is_empty() {
                self.stop_busy();
                self.mark("busy loops stop");
            }
            let alive = self.pump();
            let joined = self
                .server
                .seen
                .iter()
                .filter(|l| l.contains("logged in with entity id"))
                .count();
            if joined >= players {
                break;
            }
            if !alive {
                return Err("the server ended".into());
            }
            if t.elapsed() > JOIN_LIMIT {
                return Err(format!(
                    "{joined} of {players} players got in within {} s",
                    JOIN_LIMIT.as_secs()
                ));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let joined = t.elapsed();
        self.stop_busy();
        self.mark("all players in, busy loops off; dimension changes, teleport, deaths");
        for command in [
            "execute in minecraft:the_nether run tp s00000 0 100 0",
            "execute in minecraft:the_end run tp b00000 100 70 0",
            "tp b00001 4000 200 -4000",
            "kill s00001",
            "kill b00000",
        ] {
            writeln!(self.console, "{command}").map_err(|e| format!("console: {e}"))?;
        }
        self.pause(WALK_TIME);
        self.mark("walk ends");
        self.check_bots()?;
        Ok(joined)
    }

    /// Starts a load bot process with `count` players named `<prefix>00000` on.
    fn bots(&mut self, loadbot: &Path, prefix: &str, count: u32, rate: &[&str]) -> Result<()> {
        let log = self.out.join(format!("bots-{prefix}.log"));
        let file = std::fs::File::create(&log).map_err(|e| format!("{}: {e}", log.display()))?;
        let mut bot = Command::new(loadbot)
            .args(["--host", "127.0.0.1", "--port", &self.port.to_string()])
            .args(["--prefix", prefix, "--view-distance", "4"])
            .args(rate)
            .stdin(Stdio::piped())
            .stdout(file)
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("{}: {e}", loadbot.display()))?;
        let mut input = bot.stdin.take().ok_or("no loadbot stdin")?;
        writeln!(input, "target {count}").map_err(|e| format!("loadbot: {e}"))?;
        self.bots.push((bot, input));
        Ok(())
    }

    /// Fails when a bot process lost a player (the last metrics line of each log).
    fn check_bots(&self) -> Result<()> {
        for prefix in ["s", "b"] {
            let log = self.out.join(format!("bots-{prefix}.log"));
            let text =
                std::fs::read_to_string(&log).map_err(|e| format!("{}: {e}", log.display()))?;
            let last = text
                .lines()
                .rev()
                .find_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
                .filter(|v| v.get("online").is_some())
                .ok_or_else(|| format!("no metrics in {}", log.display()))?;
            let count = |key: &str| last.get(key).and_then(serde_json::Value::as_u64);
            let (target, online) = (count("target"), count("online"));
            if online != target || count("disconnected") != Some(0) || count("kicks") != Some(0) {
                return Err(format!("bots {prefix}: {last}"));
            }
        }
        Ok(())
    }

    fn stop_busy(&mut self) {
        for mut busy in self.busy.drain(..) {
            let _ = busy.kill();
            let _ = busy.wait();
        }
    }

    fn end(&mut self) {
        self.stop_busy();
        for (mut bot, mut input) in self.bots.drain(..) {
            let _ = writeln!(input, "quit");
            let _ = bot.kill();
            let _ = bot.wait();
        }
        // Killed, not stopped: the final save is no tick, and nothing of the world is needed.
        let _ = self.server.child.kill();
        let _ = self.server.child.wait();
        self.pump();
    }
}
