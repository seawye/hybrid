//! `cargo xtask robustness` (#713): what server owners do to their server folder (delete,
//! edit, corrupt or lock files, kill the server, full disk, two servers on one folder,
//! switching profiles and formats, copying the world from and to Vanilla and Paper), and
//! whether Hybrid behaves correctly afterwards.
//!
//! A base folder is made once: a Hybrid server (default profile) with a Bukkit plugin
//! (Chunky from Modrinth, or `--plugin <jar>`) and the Open Bukkit Layer installed by
//! `plugins.openbukkit.auto-setup`, whose player `bot00000` (the load bot) visited the Nether and
//! the End, got 7 diamonds and is an operator. Each dimension holds a gold block marker at a
//! forceloaded position. Every scenario copies the base folder, applies its action, starts
//! the server and checks: it starts (or refuses with an error naming the problem, where that
//! is the right answer), the markers of all dimensions, the player's diamonds, the seed and
//! the plugin are still there (unless the action removed exactly that data), the log names
//! what was wrong, a damaged file is never replaced without keeping a copy, no
//! `world_nether`/`world_the_end` appears next to a world in the Vanilla layout, and nothing
//! panics. Then it starts a second time and checks again. Known open findings are listed in
//! `xtask/robustness/known.txt` and do not fail the run.
//!
//! Windows-only behaviour (mandatory file locks, `\` paths, read-only attributes) cannot be
//! tested here; read-only permissions and the session lock are tested with Unix permissions.
//! The full-disk scenario uses `unshare` for a private Linux tmpfs.
//!
//! Results: `target/robustness/summary.md` (a table per scenario), `result.json` and one
//! folder per scenario with its server folder and logs. Not part of CI's checks: the nightly
//! workflow runs it, and anyone can run it on demand.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::json;

use crate::Result;
use crate::roundtrip::{Rcon, Server, clean_env};
use crate::vanilla::{download, http_json, remove_dir};

mod scenarios;
mod special;

use scenarios::{Data, Scenario, Start};

/// The load bot's first player.
const PLAYER: &str = "bot00000";
/// Diamonds the player carries.
const DIAMONDS: u32 = 7;
/// The marker of each dimension: dimension, position.
const MARKERS: &[(Data, &str, [i32; 3])] = &[
    (Data::Overworld, "minecraft:overworld", [0, 250, 0]),
    (Data::Nether, "minecraft:the_nether", [0, 100, 0]),
    // Away from the main island: the dragon breaks blocks it flies through.
    (Data::End, "minecraft:the_end", [0, 100, 2000]),
];
/// Time a server may take to start.
const START_LIMIT: Duration = Duration::from_mins(5);
/// The RCON password of every run.
const PASSWORD: &str = "robustness";

/// Shared state of a run.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Ctx {
    root: PathBuf,
    out: PathBuf,
    base: PathBuf,
    hybrid: PathBuf,
    loadbot: PathBuf,
    java_home: Option<PathBuf>,
    /// The plugin jar's file name, when the base has one.
    plugin: Option<String>,
    /// What the log says when the plugin is enabled.
    plugin_word: Option<String>,
    /// The seed of the base world.
    seed: String,
}

/// What a scenario found.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Outcome {
    findings: Vec<String>,
    notes: Vec<String>,
    skipped: Option<String>,
}

impl Outcome {
    fn find(&mut self, text: impl Into<String>) {
        self.findings.push(text.into());
    }
    fn note(&mut self, text: impl Into<String>) {
        self.notes.push(text.into());
    }
}

/// Ports from the range for test servers (30000–30999), unique within this run.
pub(crate) fn free_port() -> Result<u16> {
    static NEXT: AtomicU16 = AtomicU16::new(0);
    let start = 30_000 + u16::try_from(std::process::id() % 400).unwrap_or(0);
    for _ in 0..1000 {
        let p = 30_000 + (start - 30_000 + NEXT.fetch_add(1, Ordering::SeqCst)) % 1000;
        if std::net::TcpListener::bind(("127.0.0.1", p)).is_ok() {
            return Ok(p);
        }
    }
    Err("no free port in 30000-30999".into())
}

/// `cargo xtask robustness [--only a,b] [--jobs N] [--debug] [--no-bukkit] [--plugin <jar>]
/// [--list]`.
pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    if let ["--full-disk-worker", dir] = args {
        return special::full_disk_worker(Path::new(dir));
    }
    let mut only: Option<Vec<String>> = None;
    let mut jobs = 2usize;
    let mut debug = false;
    let mut bukkit = true;
    let mut plugin_arg: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match *arg {
            "--only" => {
                let list = it.next().ok_or("--only needs a list")?;
                only = Some(list.split(',').map(|s| s.trim().to_owned()).collect());
            }
            "--jobs" => {
                jobs = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .filter(|&n| n > 0)
                    .ok_or("--jobs needs a number")?;
            }
            "--debug" => debug = true,
            "--no-bukkit" => bukkit = false,
            "--plugin" => {
                plugin_arg = Some(PathBuf::from(it.next().ok_or("--plugin needs a jar")?));
            }
            "--list" => {
                for s in scenarios::all() {
                    println!("{:24} {:10} {}", s.name, s.group, s.what);
                }
                return Ok(());
            }
            _ => return Err(format!("unknown argument {arg}; see `cargo xtask help`")),
        }
    }
    let chosen: Vec<Scenario> = scenarios::all()
        .into_iter()
        .filter(|s| {
            only.as_ref()
                .is_none_or(|o| o.iter().any(|n| n == s.name || n == s.group))
        })
        .collect();
    if chosen.is_empty() {
        return Err("no scenario matches --only; see --list".into());
    }

    println!("robustness: building hybrid and loadbot");
    let mut build = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    build
        .current_dir(root)
        .args(["build", "-q", "-p", "hybrid", "-p", "loadbot"]);
    if !debug {
        build.args(["--profile", "release-fast"]);
    }
    crate::vanilla::run(&mut build)?;
    let bin_dir = crate::target_dir(root).join(if debug { "debug" } else { "release-fast" });
    let out = crate::target_dir(root).join("robustness");
    unlock_tree(&out);
    remove_dir(&out)?;
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;

    let plugin_jar = if bukkit {
        match plugin_arg {
            Some(p) => Some(p),
            None => chunky_jar(root)
                .map_err(|e| println!("robustness: no Bukkit plugin ({e}); runs without"))
                .ok(),
        }
    } else {
        None
    };
    let mut ctx = Ctx {
        root: root.to_owned(),
        base: out.join("base"),
        out,
        hybrid: bin_dir.join("hybrid"),
        loadbot: bin_dir.join("loadbot"),
        java_home: java_home(),
        plugin: None,
        plugin_word: None,
        seed: String::new(),
    };
    let started = Instant::now();
    prepare_base(&mut ctx, plugin_jar.as_deref())?;

    let next = AtomicUsize::new(0);
    let results = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs.min(chosen.len()) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    let Some(sc) = chosen.get(i) else { break };
                    let t = Instant::now();
                    let o = run_scenario(&ctx, sc);
                    println!(
                        "robustness: {} {} ({} s)",
                        sc.name,
                        status(&o, &[]).0,
                        t.elapsed().as_secs()
                    );
                    if let Ok(mut g) = results.lock() {
                        g.push((i, o));
                    }
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap_or_default();
    results.sort_by_key(|(i, _)| *i);
    report(&ctx, &chosen, &results, started)
}

/// Runs one scenario in its own folder.
fn run_scenario(ctx: &Ctx, sc: &Scenario) -> Outcome {
    let dir = ctx.out.join(sc.name);
    let mut o = Outcome::default();
    let r = std::fs::create_dir_all(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))
        .and_then(|()| (sc.run)(ctx, &dir, &mut o));
    if let Err(e) = r {
        o.find(format!("suite error: {e}"));
    }
    unlock_tree(&dir);
    // The server folders take room: only those with findings stay, without the Vanilla data
    // cache and the Java runtime.
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        if o.findings.is_empty() {
            let _ = remove_dir(&p);
        } else {
            for heavy in [
                "cache",
                "plugins/openbukkit/runtime",
                "plugins/openbukkit/libraries",
                "libraries",
                "versions",
            ] {
                let h = p.join(heavy);
                if h.is_symlink() {
                    let _ = std::fs::remove_file(&h);
                } else {
                    let _ = remove_dir(&h);
                }
            }
        }
    }
    o
}

/// The scenario's state: open known findings don't fail the run.
fn status(o: &Outcome, known: &[(String, String)]) -> (&'static str, Option<String>) {
    if o.skipped.is_some() {
        return ("skipped", None);
    }
    if o.findings.is_empty() {
        return ("ok", None);
    }
    ("FINDING", known.first().map(|(_, r)| r.clone()))
}

/// Writes summary.md and result.json; fails on findings that are not known.
fn report(
    ctx: &Ctx,
    chosen: &[Scenario],
    results: &[(usize, Outcome)],
    started: Instant,
) -> Result<()> {
    let known_text = crate::read(&ctx.root.join("xtask/robustness/known.txt")).unwrap_or_default();
    let known: Vec<(String, String)> = known_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once(':'))
        .map(|(n, r)| (n.trim().to_owned(), r.trim().to_owned()))
        .collect();
    let mut md = format!(
        "# Robustness against server owners' actions\n\n{} scenarios, {} min.\n\n\
         | Scenario | Action | Result | Details |\n|---|---|---|---|\n",
        results.len(),
        started.elapsed().as_secs() / 60
    );
    let mut failing = Vec::new();
    let mut json_rows = Vec::new();
    for (i, o) in results {
        let Some(sc) = chosen.get(*i) else { continue };
        let k: Vec<(String, String)> = known
            .iter()
            .filter(|(n, _)| n == sc.name)
            .cloned()
            .collect();
        let (state, reason) = status(o, &k);
        let state = match (state, &reason) {
            ("FINDING", Some(r)) => format!("open (known: {r})"),
            ("FINDING", None) => {
                failing.push(sc.name);
                "FINDING".to_owned()
            }
            (s, _) => s.to_owned(),
        };
        let mut details: Vec<String> = o.findings.clone();
        details.extend(o.notes.iter().map(|n| format!("note: {n}")));
        if let Some(s) = &o.skipped {
            details.push(format!("skipped: {s}"));
        }
        let _ = writeln!(
            md,
            "| {} | {} | {state} | {} |",
            sc.name,
            sc.what,
            details.join("<br>").replace('|', "\\|").replace('\n', " ")
        );
        json_rows.push(json!({
            "name": sc.name, "group": sc.group, "what": sc.what, "state": state,
            "findings": o.findings, "notes": o.notes, "skipped": o.skipped,
        }));
    }
    let _ = writeln!(
        md,
        "\nWindows-only behaviour (mandatory file locks held by other programs, read-only \
         attributes, `\\` paths) is not tested here.\n"
    );
    crate::write(&ctx.out.join("summary.md"), &md)?;
    crate::write(
        &ctx.out.join("result.json"),
        &serde_json::to_string_pretty(&json_rows).map_err(|e| e.to_string())?,
    )?;
    println!("{md}");
    if failing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "new findings in {}; see {}",
            failing.join(", "),
            ctx.out.join("summary.md").display()
        ))
    }
}

/// `HYBRID_JAVA_HOME` or `JAVA_HOME` (like the data pipeline), else `~/.local/jdk-25`.
fn java_home() -> Option<PathBuf> {
    for var in ["HYBRID_JAVA_HOME", "JAVA_HOME"] {
        if let Some(h) = std::env::var_os(var) {
            return Some(PathBuf::from(h));
        }
    }
    let home = PathBuf::from(std::env::var_os("HOME")?).join(".local/jdk-25");
    home.join("bin/java").is_file().then_some(home)
}

/// Chunky (a common, small Bukkit plugin) from Modrinth, cached.
pub(crate) fn chunky_jar(root: &Path) -> Result<PathBuf> {
    let cache = hybrid_datagen::cache::cache_root(root).join("robustness");
    std::fs::create_dir_all(&cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    let url = "https://api.modrinth.com/v2/project/chunky/version?loaders=%5B%22paper%22%5D";
    let listed = http_json(url).ok().and_then(|v| {
        let file = v.get(0)?.get("files")?.get(0)?;
        Some((
            file.get("url")?.as_str()?.to_owned(),
            file.get("filename")?.as_str()?.to_owned(),
        ))
    });
    if let Some((url, name)) = listed {
        let to = cache.join(&name);
        if !to.is_file() {
            download(&url, &to)?;
        }
        return Ok(to);
    }
    std::fs::read_dir(&cache)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "jar"))
        .ok_or_else(|| "Modrinth is unreachable and no Chunky jar is cached".into())
}

// ---------------------------------------------------------------------------------------------
// Servers

/// How a Hybrid server is started.
#[derive(Default, Clone)]
pub(crate) struct Opts {
    /// Extra environment (`HYBRID_<KEY>` overrides and the like).
    pub env: Vec<(String, String)>,
    /// Accept the EULA through the environment (the default); `false` leaves it to `eula.txt`.
    pub no_eula_env: bool,
}

/// A running (or ended) server.
pub(crate) struct Run {
    pub server: Server,
    pub rcon: Option<Rcon>,
    pub port: u16,
    pub log: PathBuf,
}

impl Run {
    /// Sends a command over RCON.
    pub(crate) fn rc(&mut self, cmd: &str) -> Result<String> {
        self.server.pump();
        let rcon = self.rcon.as_mut().ok_or("no RCON connection")?;
        let reply = rcon.command(cmd)?;
        let _ = append(
            &self.log.with_extension("rcon"),
            &format!("> {cmd}\n{reply}\n"),
        );
        Ok(reply)
    }

    /// Whether the server reached "Done (".
    pub(crate) fn started(&self) -> bool {
        self.rcon.is_some()
    }

    /// Log lines at WARN or ERROR level.
    pub(crate) fn problems(&self) -> Vec<&String> {
        self.server
            .seen
            .iter()
            .filter(|l| l.contains("/WARN]") || l.contains("/ERROR]") || l.contains("panicked"))
            .collect()
    }

    /// Stops the server over RCON (or kills it) and waits for the end; false if it had to
    /// be killed.
    pub(crate) fn stop(&mut self) -> bool {
        if self.rcon.is_some() {
            let _ = self.rc("stop");
            self.rcon = None;
        }
        let until = Instant::now() + Duration::from_secs(120);
        while self.server.pump() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
        if self.server.pump() {
            let _ = self.server.child.kill();
            let _ = self.server.child.wait();
            return false;
        }
        true
    }

    /// Kills the server at once (SIGKILL).
    pub(crate) fn kill(mut self) {
        let _ = self.server.child.kill();
        let _ = self.server.child.wait();
        self.server.pump();
    }
}

fn append(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(text.as_bytes())
}

/// Starts Hybrid in `dir` with its output in `log`; waits until it is up (RCON connected)
/// or has ended.
pub(crate) fn start(ctx: &Ctx, dir: &Path, log: &Path, opts: &Opts) -> Result<Run> {
    let port = free_port()?;
    let rcon_port = free_port()?;
    let mut cmd = Command::new(&ctx.hybrid);
    clean_env(&mut cmd);
    cmd.env("HYBRID_SERVER_PORT", port.to_string())
        .env("HYBRID_SERVER_IP", "127.0.0.1")
        .env("HYBRID_ONLINE_MODE", "false")
        .env("HYBRID_ENABLE_RCON", "true")
        .env("HYBRID_RCON__PORT", rcon_port.to_string())
        .env("HYBRID_RCON__PASSWORD", PASSWORD)
        .env("HYBRID_VIEW_DISTANCE", "4")
        .env("HYBRID_SIMULATION_DISTANCE", "4");
    if !opts.no_eula_env {
        cmd.env("HYBRID_EULA", "true");
    }
    if let Some(j) = &ctx.java_home {
        cmd.env("JAVA_HOME", j);
    }
    for (k, v) in &opts.env {
        cmd.env(k, v);
    }
    launch(cmd, dir, log, port, rcon_port)
}

/// Starts a server command and waits until it is up (RCON connected) or has ended.
pub(crate) fn launch(
    cmd: Command,
    dir: &Path,
    log: &Path,
    port: u16,
    rcon_port: u16,
) -> Result<Run> {
    let server = Server::spawn_logged(cmd, dir, None, log)?;
    let mut run = Run {
        server,
        rcon: None,
        port,
        log: log.to_owned(),
    };
    let t = Instant::now();
    loop {
        let alive = run.server.pump();
        if run.server.seen_word("Done (")
            && let Ok(r) = Rcon::connect(rcon_port, PASSWORD)
        {
            run.rcon = Some(r);
            return Ok(run);
        }
        if !alive {
            return Ok(run);
        }
        if t.elapsed() > START_LIMIT {
            let _ = run.server.child.kill();
            let _ = run.server.child.wait();
            return Err(format!(
                "the server did not start in time; see {}",
                log.display()
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Lets the load bot join as `PLAYER`, runs `f` while it is online and lets it leave.
pub(crate) fn with_player<T>(
    ctx: &Ctx,
    run: &mut Run,
    f: impl FnOnce(&mut Run) -> Result<T>,
) -> Result<T> {
    with_bot(ctx, run, false, |run| {
        run.server
            .wait_for("logged in with entity id", Duration::from_secs(60))
            .map_err(|_| format!("{PLAYER} did not join"))?;
        run.server.pause(Duration::from_secs(2));
        f(run)
    })
}

fn with_bot<T>(
    ctx: &Ctx,
    run: &mut Run,
    log_chat: bool,
    f: impl FnOnce(&mut Run) -> Result<T>,
) -> Result<T> {
    use std::io::Write as _;
    let bot_log = run.log.with_extension("bot");
    let mut bot = Command::new(&ctx.loadbot)
        .args(["--host", "127.0.0.1", "--port", &run.port.to_string()])
        .args([
            "--join-rate",
            "1",
            "--movement",
            "still",
            "--view-distance",
            "4",
        ])
        .args(log_chat.then_some("--log-chat"))
        .stdin(Stdio::piped())
        .stdout(std::fs::File::create(&bot_log).map_err(|e| e.to_string())?)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("loadbot: {e}"))?;
    let mut bot_in = bot.stdin.take().ok_or("no loadbot stdin")?;
    let r = (|| {
        writeln!(bot_in, "target 1").map_err(|e| format!("loadbot: {e}"))?;
        f(run)
    })();
    let _ = writeln!(bot_in, "quit");
    drop(bot_in);
    let until = Instant::now() + Duration::from_secs(20);
    while matches!(bot.try_wait(), Ok(None)) && Instant::now() < until {
        run.server.pause(Duration::from_millis(200));
    }
    let _ = bot.kill();
    let _ = bot.wait();
    r
}

/// Check the actual play disconnect, not just a warning or a closed socket.
fn check_blocked_spawn(ctx: &Ctx, run: &mut Run) -> Result<()> {
    const REASON: &str = "Your spawn area cannot be read. Please contact the server administrator.";
    with_bot(ctx, run, true, |run| {
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            run.server.pause(Duration::from_millis(100));
            if run.server.seen_word("logged in with entity id") {
                return Err(format!("{PLAYER} entered the damaged spawn area"));
            }
            for line in crate::read(&run.log.with_extension("bot"))?.lines() {
                let Ok(msg) = serde_json::from_str::<serde_json::Value>(line) else {
                    continue;
                };
                if msg["bot"] == PLAYER && msg["kind"] == "kick" {
                    let reason = &msg["json"];
                    if reason == REASON || reason["text"] == REASON {
                        return Ok(());
                    }
                    return Err(format!("unexpected disconnect: {reason}"));
                }
            }
        }
        Err(format!("{PLAYER} received no spawn disconnect"))
    })?;
    if run.rc("list")?.contains(PLAYER) {
        return Err(format!("{PLAYER} is still listed after disconnect"));
    }
    Ok(())
}

/// Sends `cmd` until the reply no longer says the position is not loaded.
pub(crate) fn rc_loaded(run: &mut Run, cmd: &str) -> Result<String> {
    let t = Instant::now();
    loop {
        let r = run.rc(cmd)?;
        if !r.contains("not loaded") || t.elapsed() > Duration::from_secs(30) {
            return Ok(r);
        }
        run.server.pause(Duration::from_millis(300));
    }
}

/// Whether the marker of a dimension is in place.
pub(crate) fn marker_present(run: &mut Run, dim: &str, [x, y, z]: [i32; 3]) -> Result<bool> {
    let (cx, cz) = (x >> 4, z >> 4);
    run.rc(&format!(
        "execute in {dim} run forceload add {} {}",
        cx * 16,
        cz * 16
    ))?;
    let since = Instant::now();
    loop {
        let r = rc_loaded(
            run,
            &format!("execute in {dim} if block {x} {y} {z} minecraft:gold_block"),
        )?;
        if r.contains("passed") {
            return Ok(true);
        }
        // Cross-dimension commands may answer a tick late; try a few times.
        if since.elapsed() > Duration::from_secs(5) {
            return Ok(false);
        }
        run.server.pause(Duration::from_millis(500));
    }
}

/// The seed the server reports.
pub(crate) fn seed(run: &mut Run) -> Result<String> {
    let r = run.rc("seed")?;
    Ok(r.chars()
        .skip_while(|c| *c != '[')
        .skip(1)
        .take_while(|c| *c != ']')
        .collect())
}

// ---------------------------------------------------------------------------------------------
// The base folder

/// Makes the base folder every scenario starts from.
fn prepare_base(ctx: &mut Ctx, plugin: Option<&Path>) -> Result<()> {
    println!("robustness: making the base folder");
    let base = ctx.base.clone();
    std::fs::create_dir_all(base.join("plugins")).map_err(|e| e.to_string())?;
    crate::write(&base.join("server.properties"), "level-seed=713\n")?;
    crate::write(&base.join("eula.txt"), "eula=true\n")?;
    if let Some(jar) = plugin {
        let name = jar
            .file_name()
            .ok_or("plugin jar without a name")?
            .to_string_lossy()
            .into_owned();
        std::fs::copy(jar, base.join("plugins").join(&name))
            .map_err(|e| format!("{}: {e}", jar.display()))?;
        ctx.plugin = Some(name);
    }
    let log = ctx.out.join("base.log");
    let mut run = start(ctx, &base, &log, &Opts::default())?;
    if !run.started() {
        return Err(format!(
            "the base server did not start; see {}",
            log.display()
        ));
    }
    let seeded = with_player(ctx, &mut run, seed_world);
    let seed_value = match seeded {
        Ok(s) => s,
        Err(e) => {
            run.kill();
            return Err(format!("base world: {e}; see {}", log.display()));
        }
    };
    run.rc("save-all flush")?;
    if !run.stop() {
        return Err(format!(
            "the base server did not stop; see {}",
            log.display()
        ));
    }
    // Without the backup, `garbage-playerdata` would test nothing but a fresh start.
    let player = base.join(scenarios::player_file(&base)?);
    if !player.with_extension("dat_old").is_file() {
        return Err(format!(
            "the base has no backup of the player's file next to {}",
            player.display()
        ));
    }
    finish_base(ctx, seed_value)
}

/// Places the markers, takes the player through the dimensions and gives it the diamonds;
/// returns the seed. Works on Vanilla and Paper too.
pub(crate) fn seed_world(run: &mut Run) -> Result<String> {
    {
        // The overworld last: the player stays there.
        for (_, dim, [x, y, z]) in MARKERS.iter().rev() {
            run.rc(&format!(
                "execute in {dim} run forceload add {} {}",
                (x >> 4) * 16,
                (z >> 4) * 16
            ))?;
            let r = rc_loaded(
                run,
                &format!("execute in {dim} run setblock {x} {y} {z} minecraft:gold_block"),
            )?;
            if !r.contains("Changed") {
                return Err(format!("marker in {dim}: {r}"));
            }
            rc_loaded(
                run,
                &format!(
                    "execute in {dim} run fill {} {} {} {} {} {} minecraft:air",
                    x - 1,
                    y + 1,
                    z - 1,
                    x + 1,
                    y + 3,
                    z + 1
                ),
            )?;
            run.rc(&format!(
                "execute in {dim} run tp {PLAYER} {x}.5 {} {z}.5",
                y + 1
            ))?;
            run.server.pause(Duration::from_secs(3));
        }
        run.rc(&format!("give {PLAYER} minecraft:diamond {DIAMONDS}"))?;
        run.rc(&format!("op {PLAYER}"))?;
        run.rc("whitelist add Robustness")?;
        run.rc("ban Griefer robustness test")?;
        run.rc("ban-ip 10.71.3.1")?;
        run.server.pause(Duration::from_secs(2));
        // Saved while online, then again when the player leaves: like after an autosave,
        // `<uuid>.dat_old` holds the diamonds, so a damaged player file can fall back to it.
        run.rc("save-all flush")?;
        seed(run)
    }
}

/// The second start of the base, the plugin's log word and the seed.
fn finish_base(ctx: &mut Ctx, seed_value: String) -> Result<()> {
    let base = ctx.base.clone();
    // A second start: level.dat_old and the files the first start writes late exist then.
    let mut run = start(ctx, &base, &ctx.out.join("base2.log"), &Opts::default())?;
    if !run.started() {
        return Err("the base server did not start a second time".into());
    }
    for (_, dim, pos) in MARKERS {
        if !marker_present(&mut run, dim, *pos)? {
            run.kill();
            return Err(format!(
                "the marker in {dim} is missing after the second start"
            ));
        }
    }
    run.rc("save-all flush")?;
    let words = run.server.seen.clone();
    run.stop();
    if let Some(p) = &ctx.plugin {
        let stem = plugin_name(p);
        ctx.plugin_word = words
            .iter()
            .find(|l| l.contains("Enabling") && l.contains(&stem))
            .map(|_| format!("Enabling {stem}"));
        if ctx.plugin_word.is_none() {
            println!("robustness: the log does not say the plugin {stem} was enabled");
        }
    }
    // A fresh level.dat would take the seed from here: an empty one makes it random, so a
    // lost level.dat shows.
    let props = base.join("server.properties");
    let text = crate::read(&props)?;
    crate::write(
        &props,
        &text
            .lines()
            .map(|l| {
                if l.starts_with("level-seed=") {
                    "level-seed="
                } else {
                    l
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
    )?;
    ctx.seed = seed_value;
    Ok(())
}

/// The plugin's name as it logs it: the jar name up to the first `-` or digit.
fn plugin_name(jar: &str) -> String {
    jar.trim_end_matches(".jar")
        .split(['-', '_'])
        .next()
        .unwrap_or(jar)
        .to_owned()
}

// ---------------------------------------------------------------------------------------------
// Checks

/// Everything below `dir` (relative paths, files only).
pub(crate) fn files(dir: &Path) -> BTreeSet<PathBuf> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeSet<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() && !p.is_symlink() {
                walk(root, &p, out);
            } else if let Ok(rel) = p.strip_prefix(root) {
                out.insert(rel.to_owned());
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(dir, dir, &mut out);
    out
}

/// The SHA-256 of a file.
pub(crate) fn hash(path: &Path) -> Option<String> {
    crate::vanilla::sha256_file(path).ok()
}

/// Whether some file below `dir` has the content `sha`.
pub(crate) fn kept_somewhere(dir: &Path, sha: &str) -> bool {
    files(dir)
        .iter()
        .any(|f| hash(&dir.join(f)).as_deref() == Some(sha))
}

/// The standard checks of a started server: markers, player, seed, plugin.
pub(crate) fn check_data(
    ctx: &Ctx,
    run: &mut Run,
    expected_seed: &str,
    lost: &[Data],
    label: &str,
    o: &mut Outcome,
) -> Result<()> {
    for (data, dim, pos) in MARKERS {
        if *data == Data::Overworld && lost.contains(&Data::BlockedSpawn) {
            let [x, y, z] = pos;
            let response = run.rc(&format!(
                "execute in {dim} if block {x} {y} {z} minecraft:gold_block"
            ))?;
            if !response.contains("not loaded") {
                o.find(format!(
                    "{label}: damaged spawn should remain unloaded: {response}"
                ));
            }
            continue;
        }
        let present = marker_present(run, dim, *pos)?;
        if !present && !lost.contains(data) {
            o.find(format!(
                "{label}: the {data:?} marker is gone (terrain lost or regenerated)"
            ));
        } else if !present {
            o.note(format!(
                "{label}: {data:?} data gone (the action removed it)"
            ));
        }
    }
    let s = seed(run)?;
    if s != expected_seed && !lost.contains(&Data::Seed) {
        o.find(format!(
            "{label}: seed {s} instead of {expected_seed} (level data lost)"
        ));
    } else if s != expected_seed {
        o.note(format!(
            "{label}: new seed {s} (the action removed the level data)"
        ));
    }
    if lost.contains(&Data::BlockedSpawn) {
        match check_blocked_spawn(ctx, run) {
            Ok(()) => o.note(format!("{label}: received the unreadable spawn disconnect")),
            Err(e) => o.find(format!("{label}: {e}")),
        }
    } else {
        check_inventory(ctx, run, lost, label, o);
    }
    if let Some(w) = ctx
        .plugin_word
        .as_ref()
        .filter(|_| !lost.contains(&Data::Skip))
        && !run.server.seen_word(w)
    {
        if lost.contains(&Data::Plugin) {
            o.note(format!(
                "{label}: the Bukkit plugin did not load (expected)"
            ));
        } else {
            o.find(format!("{label}: the Bukkit plugin did not load"));
        }
    }
    Ok(())
}

fn diamond_count(reply: &str) -> Option<i64> {
    use hybrid_nbt::{Tag, snbt};
    let Tag::List(items) = snbt::parse(reply.get(reply.find('[')?..)?.trim()).ok()? else {
        return None;
    };
    let mut total = 0_i64;
    for item in items.0 {
        let stack = item.as_compound()?;
        if stack.get("id")?.as_str()? == "minecraft:diamond" {
            total = total.checked_add(stack.get("count").map_or(Some(1), Tag::as_i64)?)?;
        }
    }
    Some(total)
}

fn check_inventory(ctx: &Ctx, run: &mut Run, lost: &[Data], label: &str, o: &mut Outcome) {
    // Not `clear <player> <item> 0`: it counts nothing for players in another dimension
    // than the command source.
    let found = with_player(ctx, run, |run| {
        run.rc(&format!("data get entity {PLAYER} Inventory"))
    });
    match found {
        Ok(r) if diamond_count(&r) == Some(i64::from(DIAMONDS)) => {
            o.note(format!(
                "{label}: {PLAYER} joined with exactly {DIAMONDS} diamonds"
            ));
        }
        Ok(r) if lost.contains(&Data::Player) => {
            o.note(format!(
                "{label}: player data gone (the action removed it): {}",
                r.trim()
            ));
        }
        Ok(r) => o.find(format!(
            "{label}: expected exactly {DIAMONDS} diamonds: {}",
            r.trim()
        )),
        Err(e) => o.find(format!("{label}: player check failed: {e}")),
    }
}

/// Checks that apply to every run: no panic, no Spigot dimension folders next to a world in
/// the Vanilla layout.
pub(crate) fn check_run(
    run: &Run,
    dir: &Path,
    before: &BTreeSet<String>,
    label: &str,
    o: &mut Outcome,
) {
    if let Some(l) = run.server.seen.iter().find(|l| l.contains("panicked")) {
        o.find(format!("{label}: panic: {}", l.trim()));
    }
    for name in ["world_nether", "world_the_end"] {
        if !before.contains(name) && dir.join(name).exists() {
            o.find(format!("{label}: created {name}/ next to the world"));
        }
    }
}

/// The top-level names of a folder.
pub(crate) fn top(dir: &Path) -> BTreeSet<String> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// Whether a WARN/ERROR line names one of `words`.
pub(crate) fn logged(run: &Run, words: &[&str]) -> bool {
    words.is_empty()
        || run
            .problems()
            .iter()
            .any(|l| words.iter().any(|w| l.contains(w)))
}

/// Gives write permission back below `dir` (scenarios take it away).
pub(crate) fn unlock_tree(dir: &Path) {
    let _ = Command::new("chmod")
        .args(["-R", "u+rwX"])
        .arg(dir)
        .stderr(Stdio::null())
        .status();
}

/// Copies the base folder to `to`.
pub(crate) fn copy_base(ctx: &Ctx, to: &Path) -> Result<()> {
    copy_tree(&ctx.base, to)
}

/// Copies a folder (with permissions and links).
pub(crate) fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    remove_dir(to)?;
    let status = Command::new("cp")
        .arg("-a")
        .arg(from)
        .arg(to)
        .status()
        .map_err(|e| format!("cp: {e}"))?;
    if !status.success() {
        return Err(format!(
            "cp -a {} {}: {status}",
            from.display(),
            to.display()
        ));
    }
    Ok(())
}

/// What a scenario changed before the server starts.
pub(crate) fn expect_start(run: &Run, start: Start, words: &[&str], label: &str, o: &mut Outcome) {
    match (start, run.started()) {
        (Start::Must | Start::Either, true) => {}
        (Start::Must, false) => o.find(format!(
            "{label}: the server did not start{}",
            last_problem(run)
        )),
        (Start::Refuse | Start::Either, false) => {
            if logged(run, words) {
                o.note(format!("{label}: refused to start{}", last_problem(run)));
            } else {
                o.find(format!(
                    "{label}: stopped without an error naming {}",
                    words.join("/")
                ));
            }
        }
        (Start::Refuse, true) => o.find(format!("{label}: started although it should refuse")),
    }
}

fn last_problem(run: &Run) -> String {
    run.problems()
        .last()
        .map(|l| format!(": {}", l.trim()))
        .unwrap_or_default()
}
