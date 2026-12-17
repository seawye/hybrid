//! `cargo xtask idle-cpu` (#975): the guard against busy loops and idle CPU. Two release-fast
//! servers (`vanilla` profile, a small world) run side by side with every long-lived
//! connection open and idle:
//! - `awake`: one player standing still, the console (an open, idle pipe), the control socket
//!   (`admin.control-socket`) with an idle client, a client that half-closed its side and one
//!   that went away mid-line, RCON (an idle authenticated connection, one that half-closed in
//!   the middle of a packet and a dropped one) and Query (a full stat).
//! - `woken`: falls asleep (`performance.sleep`) at once, a player's login wakes it (the woken
//!   process inherits the listeners across `exec`), then the same control socket clients; its
//!   console pipe is closed (end of input).
//!
//! Once the servers settled, every thread's CPU time (`/proc/<pid>/task/*/stat`) and context
//! switches (`status`) are measured over a window (default 20 s). The run fails when a thread
//! uses more than [`THREAD_LIMIT`] of a core (the tick thread [`TICK_LIMIT`]), when a thread
//! shows the busy-loop signature (CPU, but almost only involuntary context switches: it never
//! waits) or when a server's threads together use more than [`TOTAL_LIMIT`]. CPU time, not wall
//! time: a slow, shared machine does not make it fail; only when the window lost much time to
//! steal (a VM's CPU taken by its host) and the check failed, the window is measured once more.
//! Linux only. Server folders and logs: `target/idle-cpu/<server>/`.

use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{Shutdown, TcpStream, UdpSocket};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

use crate::Result;
use crate::robustness::free_port;
use crate::roundtrip::{Rcon, Server, clean_env};
use crate::vanilla::remove_dir;

// Limits from measurements (20 s window, a fast desktop CPU): the tick thread about 4.5 % of
// a core, every other thread at most 0.25 %, a server's threads together 5 %. Shared CI
// runners are slower; the limits leave room for that.
/// Share of a core one thread may use while the server idles.
const THREAD_LIMIT: f64 = 0.03;
/// Share of a core the tick thread may use (20 ticks a second with a player and a few mobs).
const TICK_LIMIT: f64 = 0.20;
/// Share of a core all threads of a server may use together.
const TOTAL_LIMIT: f64 = 0.25;
/// A thread with at least this share of a core whose involuntary context switches are more
/// than [`SPIN_RATIO`] times its voluntary ones never waits: a busy loop.
const SPIN_FLOOR: f64 = 0.02;
const SPIN_RATIO: u64 = 4;
/// Steal share of the window above which a failed check is measured once more.
const STEAL_RETRY: f64 = 0.05;
/// Longest wait for the servers to settle after the clients connected (world generation
/// around the players, the first saves).
const SETTLE_LIMIT: Duration = Duration::from_secs(40);
/// A server counts as settled after this many seconds in a row below [`TOTAL_LIMIT`].
const SETTLE_SECONDS: u32 = 3;
/// Time a server may take to start or wake.
const START_LIMIT: Duration = Duration::from_secs(180);
const PASSWORD: &str = "idle-cpu-guard";
const SEED: &str = "975";

/// The tick threads: the server thread and the dimension threads of parallel ticking.
fn is_tick_thread(name: &str) -> bool {
    name == "Server thread" || name.starts_with("Tick ")
}

pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    if !cfg!(target_os = "linux") {
        return Err("idle-cpu reads /proc: Linux only".into());
    }
    let mut binary = None;
    let mut loadbot = None;
    let mut seconds = 20u64;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next()
                .copied()
                .ok_or_else(|| format!("{arg} needs a value"))
        };
        match *arg {
            "--binary" => binary = Some(PathBuf::from(value()?)),
            "--loadbot" => loadbot = Some(PathBuf::from(value()?)),
            "--seconds" => {
                seconds = value()?.parse().map_err(|e| format!("--seconds: {e}"))?;
            }
            other => return Err(format!("idle-cpu: unknown argument {other}")),
        }
    }
    let bins = crate::target_dir(root).join("release-fast");
    if binary.is_none() || loadbot.is_none() {
        build(root, binary.is_none(), loadbot.is_none())?;
    }
    let ctx = Ctx {
        hybrid: binary.unwrap_or_else(|| bins.join("hybrid")),
        loadbot: loadbot.unwrap_or_else(|| bins.join("loadbot")),
        out: crate::target_dir(root).join("idle-cpu"),
    };
    remove_dir(&ctx.out)?;
    let t = Instant::now();
    let mut servers = start_all(&ctx)?;
    let started = t.elapsed();
    let result = measure_all(&mut servers, Duration::from_secs(seconds.max(5)));
    for s in &mut servers {
        s.end();
    }
    println!(
        "idle-cpu: {:.0} s (start and clients {:.0} s); logs in {}",
        t.elapsed().as_secs_f64(),
        started.as_secs_f64(),
        ctx.out.display()
    );
    result
}

/// Builds the server like `cargo xtask size` (so CI reuses that build) and the load bot.
pub(crate) fn build(root: &Path, hybrid: bool, loadbot: bool) -> Result<()> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let mut steps: Vec<Vec<&str>> = Vec::new();
    if hybrid {
        steps.push(vec!["-p", "hybrid", "--features", "release-allocator"]);
    }
    if loadbot {
        steps.push(vec!["-p", "loadbot"]);
    }
    for step in steps {
        let status = Command::new(&cargo)
            .current_dir(root)
            .args(["build", "--profile", "release-fast", "--locked"])
            .args(&step)
            .status()
            .map_err(|e| format!("cargo build: {e}"))?;
        if !status.success() {
            return Err(format!("cargo build {} failed ({status})", step.join(" ")));
        }
    }
    Ok(())
}

struct Ctx {
    hybrid: PathBuf,
    loadbot: PathBuf,
    out: PathBuf,
}

/// One server under test and everything connected to it.
struct Instance {
    name: &'static str,
    server: Server,
    dir: PathBuf,
    port: u16,
    console: Option<ChildStdin>,
    bot: Option<(Child, ChildStdin)>,
    /// Connections kept open (and idle) while the server is measured.
    held: Vec<Box<dyn std::any::Any>>,
}

impl Instance {
    fn pid(&self) -> u32 {
        self.server.child.id()
    }

    fn end(&mut self) {
        if let Some((mut bot, mut input)) = self.bot.take() {
            let _ = writeln!(input, "quit");
            let _ = bot.kill();
            let _ = bot.wait();
        }
        self.held.clear();
        let _ = self.server.child.kill();
        let _ = self.server.child.wait();
        self.server.pump();
    }

    fn wait_for(&mut self, word: &str) -> Result<()> {
        self.server.wait_for(word, START_LIMIT).map_err(|e| {
            format!(
                "{}: {e}; see {}",
                self.name,
                self.dir.join("run.log").display()
            )
        })
    }

    /// The player joins (`--movement still`) and stays.
    fn join(&mut self, ctx: &Ctx) -> Result<()> {
        let log = std::fs::File::create(self.dir.join("bot.log")).map_err(|e| e.to_string())?;
        let mut bot = Command::new(&ctx.loadbot)
            .args(["--host", "127.0.0.1", "--port", &self.port.to_string()])
            .args([
                "--join-rate",
                "1",
                "--movement",
                "still",
                "--view-distance",
                "2",
            ])
            .stdin(Stdio::piped())
            .stdout(log)
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("{}: {e}", ctx.loadbot.display()))?;
        let mut input = bot.stdin.take().ok_or("no loadbot stdin")?;
        writeln!(input, "target 1").map_err(|e| format!("loadbot: {e}"))?;
        self.bot = Some((bot, input));
        self.wait_for("logged in with entity id")
    }

    /// Control socket clients: one idle, one that half-closed its side after a request, one
    /// that went away in the middle of a line.
    fn control_clients(&mut self) -> Result<()> {
        let path = self.dir.join("control.sock");
        let connect = || UnixStream::connect(&path).map_err(|e| format!("{}: {e}", path.display()));
        let idle = connect()?;
        request(&idle, r#"{"op":"state","id":1}"#)?;
        let half = connect()?;
        (&half)
            .write_all(b"{\"op\":\"state\",\"id\":2}\n")
            .and_then(|()| half.shutdown(Shutdown::Write))
            .map_err(|e| format!("control socket: {e}"))?;
        let mut gone = connect()?;
        gone.write_all(b"{\"op\":\"sta")
            .map_err(|e| format!("control socket: {e}"))?;
        drop(gone);
        self.held.push(Box::new(idle));
        self.held.push(Box::new(half));
        Ok(())
    }
}

/// Sends a control socket request (with an `id`) and waits for its answer; events that come
/// first are skipped.
fn request(stream: &UnixStream, line: &str) -> Result<String> {
    let mut s = stream;
    writeln!(s, "{line}").map_err(|e| format!("control socket: {e}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream);
    loop {
        let mut answer = String::new();
        let n = reader
            .read_line(&mut answer)
            .map_err(|e| format!("control socket: {e}"))?;
        if n == 0 {
            return Err("control socket: closed before the answer".into());
        }
        if answer.contains("\"event\"") {
            continue;
        }
        if !answer.contains("\"ok\":true") {
            return Err(format!("control socket answered {answer:?}"));
        }
        return Ok(answer);
    }
}

/// Starts a server in `out/<name>` with the common settings and `env`.
fn spawn(ctx: &Ctx, name: &'static str, port: u16, env: &[(&str, String)]) -> Result<Instance> {
    let dir = ctx.out.join(name);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut cmd = Command::new(&ctx.hybrid);
    clean_env(&mut cmd);
    cmd.current_dir(&dir)
        .env("HYBRID_EULA", "true")
        .env("HYBRID_PROFILE", "vanilla")
        .env("HYBRID_SERVER_IP", "127.0.0.1")
        .env("HYBRID_SERVER_PORT", port.to_string())
        .env("HYBRID_ONLINE_MODE", "false")
        .env("HYBRID_LEVEL_SEED", SEED)
        .env("HYBRID_VIEW_DISTANCE", "2")
        .env("HYBRID_SIMULATION_DISTANCE", "2")
        .env("HYBRID_ADMIN__CONTROL_SOCKET", "control.sock")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("{}: {e}", ctx.hybrid.display()))?;
    let console = child.stdin.take();
    Ok(Instance {
        name,
        server: Server::attach(child, &dir.join("run.log"))?,
        dir,
        port,
        console,
        bot: None,
        held: Vec::new(),
    })
}

/// Starts both servers and opens their connections.
fn start_all(ctx: &Ctx) -> Result<Vec<Instance>> {
    let rcon_port = free_port()?;
    let port = free_port()?;
    let mut awake = spawn(
        ctx,
        "awake",
        port,
        &[
            ("HYBRID_ENABLE_RCON", "true".into()),
            ("HYBRID_RCON__PORT", rcon_port.to_string()),
            ("HYBRID_RCON__PASSWORD", PASSWORD.into()),
            ("HYBRID_ENABLE_QUERY", "true".into()),
            ("HYBRID_QUERY__PORT", port.to_string()),
        ],
    )?;
    let mut woken = spawn(
        ctx,
        "woken",
        free_port()?,
        &[
            ("HYBRID_PAUSE_WHEN_EMPTY_SECONDS", "1".into()),
            ("HYBRID_PERFORMANCE__SLEEP__AFTER", "1".into()),
        ],
    )?;
    awake.wait_for("Done (")?;
    awake.join(ctx)?;
    awake.control_clients()?;
    let mut rcon = Rcon::connect(rcon_port, PASSWORD)?;
    rcon.command("list")?;
    awake.held.push(Box::new(rcon));
    drop(TcpStream::connect(("127.0.0.1", rcon_port)).map_err(|e| format!("RCON: {e}"))?);
    let mut half =
        TcpStream::connect(("127.0.0.1", rcon_port)).map_err(|e| format!("RCON: {e}"))?;
    half.write_all(&[10, 0])
        .and_then(|()| half.shutdown(Shutdown::Write))
        .map_err(|e| format!("RCON: {e}"))?;
    awake.held.push(Box::new(half));
    awake.held.push(Box::new(query(awake.port)?));
    if let Some(console) = &mut awake.console {
        writeln!(console, "list").map_err(|e| format!("console: {e}"))?;
    }
    woken.wait_for("going to sleep")?;
    woken.server.pause(Duration::from_secs(2));
    woken.join(ctx)?;
    if !woken.server.seen_word("Waking up from sleep") {
        return Err(format!(
            "woken: the server did not sleep and wake; see {}",
            woken.dir.join("run.log").display()
        ));
    }
    woken.control_clients()?;
    woken.console = None;
    Ok(vec![awake, woken])
}

/// A Query handshake and full stat; the socket stays open.
fn query(port: u16) -> Result<UdpSocket> {
    let socket = UdpSocket::bind("127.0.0.1:0").map_err(|e| format!("query: {e}"))?;
    socket
        .set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(|e| e.to_string())?;
    let to = ("127.0.0.1", port);
    let session = [0, 0, 0, 1];
    let mut packet = vec![0xfe, 0xfd, 9];
    packet.extend_from_slice(&session);
    socket
        .send_to(&packet, to)
        .map_err(|e| format!("query: {e}"))?;
    let mut buf = [0u8; 2048];
    let n = socket
        .recv(&mut buf)
        .map_err(|e| format!("query handshake: {e}"))?;
    let token: i32 = String::from_utf8_lossy(buf.get(5..n).unwrap_or_default())
        .trim_end_matches('\0')
        .parse()
        .map_err(|e| format!("query challenge: {e}"))?;
    let mut packet = vec![0xfe, 0xfd, 0];
    packet.extend_from_slice(&session);
    packet.extend_from_slice(&token.to_be_bytes());
    packet.extend_from_slice(&[0, 0, 0, 0]);
    socket
        .send_to(&packet, to)
        .map_err(|e| format!("query: {e}"))?;
    socket
        .recv(&mut buf)
        .map_err(|e| format!("query full stat: {e}"))?;
    Ok(socket)
}

/// One thread's counters.
#[derive(Clone)]
struct Sample {
    name: String,
    /// utime + stime in clock ticks.
    ticks: u64,
    voluntary: u64,
    involuntary: u64,
}

/// The counters of every thread of `pid`, by thread ID.
fn sample(pid: u32) -> BTreeMap<u32, Sample> {
    let mut out = BTreeMap::new();
    let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) else {
        return out;
    };
    for task in tasks.flatten() {
        let Some(tid) = task.file_name().to_str().and_then(|t| t.parse().ok()) else {
            continue;
        };
        let (Ok(stat), Ok(status)) = (
            std::fs::read_to_string(task.path().join("stat")),
            std::fs::read_to_string(task.path().join("status")),
        ) else {
            continue;
        };
        // `pid (comm) state ...`: comm may hold spaces and parentheses.
        let (Some(open), Some(close)) = (stat.find('('), stat.rfind(')')) else {
            continue;
        };
        let fields: Vec<&str> = stat[close + 1..].split_whitespace().collect();
        // Fields 14 and 15 (utime, stime); field 3 is the first after the name.
        let field = |i: usize| fields.get(i - 3).and_then(|f| f.parse::<u64>().ok());
        let switches = |key: &str| {
            status
                .lines()
                .find_map(|l| l.strip_prefix(key))
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(0)
        };
        out.insert(
            tid,
            Sample {
                name: stat[open + 1..close].to_owned(),
                ticks: field(14).unwrap_or(0) + field(15).unwrap_or(0),
                voluntary: switches("voluntary_ctxt_switches:"),
                involuntary: switches("nonvoluntary_ctxt_switches:"),
            },
        );
    }
    out
}

/// Clock ticks per second of `/proc` times.
fn clock_ticks() -> f64 {
    Command::new("getconf")
        .arg("CLK_TCK")
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok())
        .unwrap_or(100.0)
}

/// Steal and total time of the machine (`/proc/stat`), in clock ticks.
fn steal() -> (u64, u64) {
    let stat = std::fs::read_to_string("/proc/stat").unwrap_or_default();
    let Some(cpu) = stat.lines().find(|l| l.starts_with("cpu ")) else {
        return (0, 0);
    };
    let v: Vec<u64> = cpu
        .split_whitespace()
        .skip(1)
        .filter_map(|f| f.parse().ok())
        .collect();
    // user nice system idle iowait irq softirq steal (guest time is inside user).
    let total = v.iter().take(8).sum();
    (v.get(7).copied().unwrap_or(0), total)
}

/// One thread over the window.
struct Row {
    name: String,
    tid: u32,
    core: f64,
    voluntary: u64,
    involuntary: u64,
    finding: Option<String>,
}

fn rows(before: &BTreeMap<u32, Sample>, after: &BTreeMap<u32, Sample>, secs: f64) -> Vec<Row> {
    let hz = clock_ticks();
    let mut rows: Vec<Row> = after
        .iter()
        .map(|(&tid, a)| {
            // A thread started during the window counts from zero.
            let b = before.get(&tid).filter(|b| b.name == a.name);
            let ticks = a.ticks - b.map_or(0, |b| b.ticks.min(a.ticks));
            let voluntary = a.voluntary - b.map_or(0, |b| b.voluntary.min(a.voluntary));
            let involuntary = a.involuntary - b.map_or(0, |b| b.involuntary.min(a.involuntary));
            let core = ticks as f64 / hz / secs;
            let limit = if is_tick_thread(&a.name) {
                TICK_LIMIT
            } else {
                THREAD_LIMIT
            };
            let finding = if core >= SPIN_FLOOR && involuntary > voluntary * SPIN_RATIO {
                Some(format!(
                    "busy loop: {involuntary} involuntary against {voluntary} voluntary context switches"
                ))
            } else if core > limit {
                Some(format!("above {:.0} % of a core", limit * 100.0))
            } else {
                None
            };
            Row {
                name: a.name.clone(),
                tid,
                core,
                voluntary,
                involuntary,
                finding,
            }
        })
        .collect();
    rows.sort_by(|a, b| b.core.total_cmp(&a.core));
    rows
}

/// The servers' share of a core over the last `window`, all threads together.
fn total_cores(servers: &[Instance], window: Duration) -> Vec<f64> {
    let before: Vec<_> = servers.iter().map(|s| sample(s.pid())).collect();
    std::thread::sleep(window);
    let hz = clock_ticks();
    servers
        .iter()
        .zip(before)
        .map(|(s, b)| {
            let a = sample(s.pid());
            let ticks: u64 = a
                .iter()
                .map(|(tid, x)| x.ticks - b.get(tid).map_or(0, |y| y.ticks.min(x.ticks)))
                .sum();
            ticks as f64 / hz / window.as_secs_f64()
        })
        .collect()
}

/// Waits until every server used less than [`TOTAL_LIMIT`] for [`SETTLE_SECONDS`] in a row.
fn settle(servers: &mut [Instance]) {
    let t = Instant::now();
    let mut calm = 0;
    while calm < SETTLE_SECONDS && t.elapsed() < SETTLE_LIMIT {
        let cores = total_cores(servers, Duration::from_secs(1));
        for s in servers.iter_mut() {
            s.server.pump();
        }
        calm = if cores.iter().all(|&c| c < TOTAL_LIMIT) {
            calm + 1
        } else {
            0
        };
    }
    println!("idle-cpu: settled after {:.0} s", t.elapsed().as_secs_f64());
}

/// Measures every server over `window`; once more when it failed and the host stole time.
fn measure_all(servers: &mut [Instance], window: Duration) -> Result<()> {
    settle(servers);
    let mut attempt = 0;
    loop {
        attempt += 1;
        let (steal0, total0) = steal();
        let before: Vec<_> = servers.iter().map(|s| sample(s.pid())).collect();
        let t = Instant::now();
        while t.elapsed() < window {
            std::thread::sleep(Duration::from_millis(500));
            for s in servers.iter_mut() {
                s.server.pump();
            }
        }
        let secs = t.elapsed().as_secs_f64();
        let after: Vec<_> = servers.iter().map(|s| sample(s.pid())).collect();
        let (steal1, total1) = steal();
        let stolen =
            (steal1 - steal0.min(steal1)) as f64 / (total1 - total0.min(total1)).max(1) as f64;
        let mut failures = Vec::new();
        for (i, s) in servers.iter_mut().enumerate() {
            if !matches!(s.server.child.try_wait(), Ok(None)) {
                failures.push(format!("{}: the server ended", s.name));
                continue;
            }
            report(s.name, &rows(&before[i], &after[i], secs), &mut failures);
        }
        println!(
            "idle-cpu: window {secs:.1} s, steal {:.1} %",
            stolen * 100.0
        );
        if failures.is_empty() {
            println!("idle-cpu: ok");
            return Ok(());
        }
        if attempt == 1 && stolen > STEAL_RETRY {
            println!("idle-cpu: failed while the host stole CPU time; measuring once more");
            continue;
        }
        return Err(format!(
            "idle CPU above the limits (a thread that never waits?):\n  {}",
            failures.join("\n  ")
        ));
    }
}

/// Prints a server's threads and adds what is wrong to `failures`.
fn report(name: &str, rows: &[Row], failures: &mut Vec<String>) {
    let total: f64 = rows.iter().map(|r| r.core).sum();
    let bad = total > TOTAL_LIMIT || rows.iter().any(|r| r.finding.is_some());
    println!(
        "idle-cpu: {name}: {} threads, {:.1} % of a core together (limit {:.0} %)",
        rows.len(),
        total * 100.0,
        TOTAL_LIMIT * 100.0
    );
    // All threads when something is wrong, else the busiest.
    let shown = if bad { rows.len() } else { 8 };
    println!(
        "  {:<24} {:>8} {:>8} {:>10} {:>12}",
        "thread", "tid", "% core", "voluntary", "involuntary"
    );
    for r in rows.iter().take(shown) {
        println!(
            "  {:<24} {:>8} {:>8.2} {:>10} {:>12}  {}",
            r.name,
            r.tid,
            r.core * 100.0,
            r.voluntary,
            r.involuntary,
            r.finding.as_deref().unwrap_or("")
        );
    }
    for r in rows {
        if let Some(f) = &r.finding {
            failures.push(format!(
                "{name}: thread \"{}\" ({:.1} % of a core): {f}",
                r.name,
                r.core * 100.0
            ));
        }
    }
    if total > TOTAL_LIMIT {
        failures.push(format!(
            "{name}: {:.1} % of a core together, limit {:.0} %",
            total * 100.0,
            TOTAL_LIMIT * 100.0
        ));
    }
}
