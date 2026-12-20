//! `cargo xtask roundtrip` (#476): world round trips between Hybrid and Vanilla, Paper and
//! Spigot, compared record by record.
//!
//! A test world is built from the commands of `xtask/roundtrip/seed.commands` (block entities
//! and entities of every kind with data, items with components, a player with inventory,
//! effects, advancements and a vehicle, game rules, weather, world border, scoreboard, storage,
//! scheduled ticks; Paper and Spigot worlds also carry Bukkit PDC). Each leg copies a world,
//! lets another server load it with one player joining (the game frozen with `/tick freeze`),
//! saves and stops it, and compares the NBT of every chunk, entity, POI, block entity, saved
//! data file and player file of both worlds. The same world loaded and saved by the server
//! that made it is the noise baseline: what differs there too (times, positions of the
//! joining player, ...) is no finding. Known harmless differences are listed in
//! `xtask/roundtrip/allow.txt`; anything else, and every warning or error a server logs that
//! its baseline run did not, fails the run, and so does a compared run that did not happen.
//!
//! Two legs check what no Vanilla world made by the pinned server holds: `old` ([`old`]) loads
//! worlds made by older releases (1.12 to 1.21) and compares Hybrid's upgrade with Vanilla's,
//! `mod` ([`moddata`]) checks that data of mods and other servers survives untouched.
//!
//! The Vanilla jar is the pinned one (`target/vanilla/<version>/`), Paper's newest build of
//! that version is downloaded from Paper's download API and Spigot is built once with
//! `BuildTools`; both are cached in `<cache>/roundtrip/` (`~/.cache/hybrid/roundtrip/`),
//! nothing is committed (#213). Servers only listen on free local ports. Results go to
//! `target/roundtrip/` (summary.md, one diff file per compared pair, the run folders).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::{BufRead, Read as _, Write as _};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::Result;
use crate::data::copy_dir;
use crate::golden;
use crate::parity_worlds::free_port;
use crate::vanilla::{download, http_json, java_tool, remove_dir, run, sha256_file};

mod diff;
mod moddata;
mod old;
mod settle;
use diff::{Groups, diff_worlds, render};

/// The name the load bot's first player gets.
const PLAYER: &str = "bot00000";
/// What every server logs once a player is in the world. The player's name alone also shows
/// in the line of a server that drops it during the configuration phase.
const JOINED: &str = "logged in with entity id";
/// Bukkit PDC on entities and block entities of Paper and Spigot test worlds.
const PDC: &str = r#",BukkitValues:{"test:k":"v","test:n":5}"#;
const BPDC: &str = r#",PublicBukkitValues:{"test:k":"v"}"#;
/// Time limit of one server run.
const RUN_LIMIT: Duration = Duration::from_mins(15);

/// The leg groups, in the order they run.
const LEGS: &[(&str, &str)] = &[
    ("anvil", "Vanilla world -> Hybrid (Anvil) -> Vanilla"),
    ("own", "Vanilla world -> own format -> export -> Vanilla"),
    (
        "made-anvil",
        "world made by Hybrid (Anvil) -> Vanilla, -> Hybrid",
    ),
    (
        "made-own",
        "world made by Hybrid (own format) -> export -> Vanilla",
    ),
    (
        "paper",
        "Paper world -> Hybrid (balanced profile) -> Paper",
    ),
    (
        "spigot",
        "Spigot world (world_nether, world_the_end) -> Hybrid (spigot profile) -> Spigot",
    ),
    (
        "ticking",
        "Vanilla world ticked unfrozen by Vanilla and by Hybrid",
    ),
    (
        "old",
        "worlds of 1.20 to 1.21 upgraded by Vanilla and by Hybrid; 1.12 to 1.19 refused unchanged",
    ),
    (
        "mod",
        "Vanilla world with data of mods and other servers -> Hybrid keeps it untouched",
    ),
];

/// The legs that start from the Vanilla test world.
const VANILLA_BASED: [&str; 6] = ["anvil", "own", "made-anvil", "made-own", "ticking", "mod"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Vanilla,
    Paper,
    Spigot,
    /// Hybrid with a rule profile and, for a new world, a world format.
    Hybrid(&'static str, Option<&'static str>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// A new world filled with the seed commands.
    Seed,
    /// Load the world frozen, let the player join and leave, save.
    Load,
    /// Like `Load`, but the game keeps ticking.
    LoadRun,
}

/// A compared pair: the world before and after, and the pair whose differences are the noise
/// baseline (`None`: the pair is a baseline itself).
struct Pair {
    a: &'static str,
    b: &'static str,
    what: &'static str,
    base: Option<(&'static str, &'static str)>,
    /// The run whose log must not have warnings or errors its baseline run lacks, with that
    /// baseline run.
    log: Option<(&'static str, Option<&'static str>)>,
}

struct Ctx {
    root: PathBuf,
    out: PathBuf,
    vanilla_work: PathBuf,
    paper_jar: Option<PathBuf>,
    paper_base: PathBuf,
    spigot_jar: Option<PathBuf>,
    spigot_base: PathBuf,
    hybrid: PathBuf,
    loadbot: PathBuf,
    seed: String,
}

/// `cargo xtask roundtrip [--legs a,b] [--jobs N] [--release] [--compare-only]`.
pub fn run_roundtrip(root: &Path, args: &[&str]) -> Result<()> {
    let mut legs: Vec<&str> = LEGS.iter().map(|(n, _)| *n).collect();
    let mut jobs = 1usize;
    let mut release = false;
    let mut compare_only = false;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match *arg {
            "--legs" => {
                let list = it.next().ok_or("--legs needs a list")?;
                legs = list.split(',').map(str::trim).collect();
                for l in &legs {
                    if !LEGS.iter().any(|(n, _)| n == l) {
                        return Err(format!(
                            "unknown leg {l}; legs: {}",
                            LEGS.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")
                        ));
                    }
                }
            }
            "--jobs" => {
                jobs = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .filter(|&n| n > 0)
                    .ok_or("--jobs needs a number")?;
            }
            "--release" => release = true,
            "--compare-only" => compare_only = true,
            _ => return Err(format!("unknown argument {arg}; see `cargo xtask help`")),
        }
    }
    let needs = |l: &str| legs.contains(&l);

    let key = golden::Key::current(root)?;
    let out = crate::target_dir(root).join("roundtrip");
    if compare_only {
        return finish(
            root,
            &key.minecraft,
            &out,
            None,
            &legs,
            Vec::new(),
            Instant::now(),
        );
    }
    let vanilla_work = golden::vanilla_work(root, &key)?;
    let cache = hybrid_datagen::cache::cache_root(root).join("roundtrip");
    std::fs::create_dir_all(&cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    let paper_jar = if needs("paper") {
        Some(paper_jar(&cache, &key.minecraft)?)
    } else {
        None
    };
    let spigot_jar = if needs("spigot") {
        Some(spigot_jar(&cache, &key.minecraft)?)
    } else {
        None
    };

    println!("roundtrip: building hybrid and loadbot");
    let mut build = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    build
        .current_dir(root)
        .args(["build", "-q", "-p", "hybrid", "-p", "loadbot"]);
    if release {
        build.args(["--profile", "release-fast"]);
    }
    run(&mut build)?;
    let bin_dir = crate::target_dir(root).join(if release { "release-fast" } else { "debug" });

    remove_dir(&out)?;
    std::fs::create_dir_all(out.join("cache")).map_err(|e| format!("{}: {e}", out.display()))?;
    let ctx = Ctx {
        root: root.to_owned(),
        out,
        vanilla_work,
        paper_jar,
        paper_base: cache.join("paper-base"),
        spigot_jar,
        spigot_base: cache.join("spigot-base"),
        hybrid: bin_dir.join("hybrid"),
        loadbot: bin_dir.join("loadbot"),
        seed: crate::read(&root.join("xtask/roundtrip/seed.commands"))?,
    };
    let started = Instant::now();
    // The Vanilla world and its baseline come first: most legs start from it.
    let mut failures: Vec<String> = Vec::new();
    if VANILLA_BASED.iter().any(|l| needs(l))
        && let Err(e) = leg(&ctx, "vanilla")
    {
        failures.push(format!("leg vanilla: {e}"));
    }
    // The first leg alone: Hybrid fills the shared Vanilla data cache on its first run.
    if let Some(first) = legs.first()
        && let Err(e) = leg(&ctx, first)
    {
        failures.push(format!("leg {first}: {e}"));
    }
    let queue: Vec<&str> = legs.iter().skip(1).copied().collect();
    let results = std::sync::Mutex::new(Vec::new());
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..jobs.min(queue.len()) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some(&name) = queue.get(i) else { break };
                    let r = leg(&ctx, name);
                    if let Ok(mut g) = results.lock() {
                        g.push((name, r));
                    }
                }
            });
        }
    });
    for (name, r) in results.into_inner().unwrap_or_default() {
        if let Err(e) = r {
            failures.push(format!("leg {name}: {e}"));
        }
    }

    let paper = ctx
        .paper_jar
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned());
    finish(
        root,
        &key.minecraft,
        &ctx.out,
        paper.as_deref(),
        &legs,
        failures,
        started,
    )
}

/// Compares the runs in `out`, writes summary.md and fails on new differences.
fn finish(
    root: &Path,
    minecraft: &str,
    out: &Path,
    paper: Option<&str>,
    legs: &[&str],
    mut failures: Vec<String>,
    started: Instant,
) -> Result<()> {
    let allow = Allow::parse(&crate::read(&root.join("xtask/roundtrip/allow.txt"))?)?;
    let report = compare(out, legs, &allow, &mut failures)?;
    let mut summary = format!(
        "# World round trips (Minecraft {minecraft}{})\n\n{} min. Legs: {}.\n\n",
        paper.map(|p| format!(", {p}")).unwrap_or_default(),
        started.elapsed().as_secs() / 60,
        legs.join(", ")
    );
    summary.push_str(&report);
    if failures.is_empty() {
        summary.push_str("\nNo new differences.\n");
    } else {
        summary.push_str("\n## Failures\n\n");
        for f in &failures {
            let _ = writeln!(summary, "- {f}");
        }
    }
    crate::write(&out.join("summary.md"), &summary)?;
    println!("{summary}");
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} new differences or failures; see {}",
            failures.len(),
            out.join("summary.md").display()
        ))
    }
}

/// Runs the servers of one leg group.
fn leg(ctx: &Ctx, name: &str) -> Result<()> {
    let v = Kind::Hybrid("vanilla", None);
    match name {
        "vanilla" => {
            serve(ctx, Kind::Vanilla, "v0", Phase::Seed)?;
            copy_worlds(ctx, "v0", "vv")?;
            serve(ctx, Kind::Vanilla, "vv", Phase::Load)
        }
        "anvil" => {
            copy_worlds(ctx, "v0", "x1")?;
            serve(ctx, v, "x1", Phase::Load)?;
            copy_worlds(ctx, "x1", "x1v")?;
            serve(ctx, Kind::Vanilla, "x1v", Phase::Load)
        }
        "own" => {
            copy_worlds(ctx, "v0", "x2")?;
            prepare_hybrid(ctx, &ctx.out.join("x2"), "vanilla")?;
            hybrid_tool(ctx, "x2", &["convert", "--to", "hybrid"])?;
            serve(ctx, v, "x2", Phase::Load)?;
            let e = ctx.out.join("x2e");
            std::fs::create_dir_all(&e).map_err(|err| format!("{}: {err}", e.display()))?;
            hybrid_tool(ctx, "x2", &["export", &e.to_string_lossy()])?;
            copy_worlds(ctx, "x2e", "x2v")?;
            serve(ctx, Kind::Vanilla, "x2v", Phase::Load)
        }
        "made-anvil" => {
            serve(
                ctx,
                Kind::Hybrid("vanilla", Some("anvil")),
                "n0",
                Phase::Seed,
            )?;
            copy_worlds(ctx, "n0", "n0v")?;
            serve(ctx, Kind::Vanilla, "n0v", Phase::Load)?;
            copy_worlds(ctx, "n0", "n0x")?;
            serve(
                ctx,
                Kind::Hybrid("vanilla", Some("anvil")),
                "n0x",
                Phase::Load,
            )
        }
        "made-own" => {
            serve(
                ctx,
                Kind::Hybrid("vanilla", Some("hybrid")),
                "n1",
                Phase::Seed,
            )?;
            let e = ctx.out.join("n1e");
            std::fs::create_dir_all(&e).map_err(|err| format!("{}: {err}", e.display()))?;
            hybrid_tool(ctx, "n1", &["export", &e.to_string_lossy()])?;
            copy_worlds(ctx, "n1e", "n1v")?;
            serve(ctx, Kind::Vanilla, "n1v", Phase::Load)
        }
        "paper" => {
            serve(ctx, Kind::Paper, "p0", Phase::Seed)?;
            copy_worlds(ctx, "p0", "pp")?;
            serve(ctx, Kind::Paper, "pp", Phase::Load)?;
            copy_worlds(ctx, "p0", "p0x")?;
            serve(ctx, Kind::Hybrid("balanced", None), "p0x", Phase::Load)?;
            copy_worlds(ctx, "p0x", "p0xp")?;
            serve(ctx, Kind::Paper, "p0xp", Phase::Load)
        }
        "spigot" => {
            serve(ctx, Kind::Spigot, "s0", Phase::Seed)?;
            copy_worlds(ctx, "s0", "ss")?;
            serve(ctx, Kind::Spigot, "ss", Phase::Load)?;
            copy_worlds(ctx, "s0", "s0x")?;
            serve(ctx, Kind::Hybrid("spigot", None), "s0x", Phase::Load)?;
            copy_worlds(ctx, "s0x", "s0xs")?;
            serve(ctx, Kind::Spigot, "s0xs", Phase::Load)
        }
        "ticking" => {
            copy_worlds(ctx, "v0", "vu")?;
            serve(ctx, Kind::Vanilla, "vu", Phase::LoadRun)?;
            copy_worlds(ctx, "v0", "xu")?;
            serve(ctx, v, "xu", Phase::LoadRun)
        }
        "old" => old::leg(ctx, &ctx.root),
        "mod" => {
            copy_worlds(ctx, "v0", "m0")?;
            moddata::inject(&ctx.out.join("m0/world"))?;
            copy_worlds(ctx, "m0", "m0x")?;
            serve(ctx, v, "m0x", Phase::Load)?;
            copy_worlds(ctx, "v0", "m1")?;
            serve(ctx, v, "m1", Phase::Load)
        }
        _ => Err(format!("unknown leg {name}")),
    }
}

/// The pairs compared for the legs.
fn pairs(legs: &[&str]) -> Vec<Pair> {
    const VV: Option<(&str, &str)> = Some(("v0", "vv"));
    let p = |a, b, what, base, log| Pair {
        a,
        b,
        what,
        base,
        log,
    };
    let mut out = Vec::new();
    if legs.iter().any(|l| VANILLA_BASED.contains(l)) {
        out.push(p(
            "v0",
            "vv",
            "baseline: Vanilla loads its own world",
            None,
            None,
        ));
    }
    for leg in legs {
        match *leg {
            "anvil" => {
                out.push(p(
                    "v0",
                    "x1",
                    "Hybrid loads a Vanilla world",
                    VV,
                    Some(("x1", None)),
                ));
                out.push(p(
                    "x1",
                    "x1v",
                    "Vanilla loads that world back",
                    VV,
                    Some(("x1v", Some("vv"))),
                ));
            }
            "own" => {
                out.push(p(
                    "v0",
                    "x2e",
                    "Vanilla world converted to the own format, loaded, exported",
                    VV,
                    Some(("x2", None)),
                ));
                out.push(p(
                    "x2e",
                    "x2v",
                    "Vanilla loads the export",
                    VV,
                    Some(("x2v", Some("vv"))),
                ));
            }
            "made-anvil" => {
                out.push(p(
                    "n0",
                    "n0v",
                    "Vanilla loads a world Hybrid made (Anvil)",
                    VV,
                    Some(("n0v", Some("vv"))),
                ));
                out.push(p(
                    "n0",
                    "n0x",
                    "Hybrid loads it again",
                    VV,
                    Some(("n0x", None)),
                ));
            }
            "made-own" => out.push(p(
                "n1e",
                "n1v",
                "Vanilla loads the export of a world Hybrid made (own format)",
                VV,
                Some(("n1v", Some("vv"))),
            )),
            "paper" => {
                out.push(p(
                    "p0",
                    "pp",
                    "baseline: Paper loads its own world",
                    None,
                    None,
                ));
                out.push(p(
                    "p0",
                    "p0x",
                    "Hybrid (balanced profile) loads a Paper world",
                    Some(("p0", "pp")),
                    Some(("p0x", None)),
                ));
                out.push(p(
                    "p0x",
                    "p0xp",
                    "Paper loads that world back",
                    Some(("p0", "pp")),
                    Some(("p0xp", Some("pp"))),
                ));
            }
            "spigot" => {
                out.push(p(
                    "s0",
                    "ss",
                    "baseline: Spigot loads its own world",
                    None,
                    None,
                ));
                out.push(p(
                    "s0",
                    "s0x",
                    "Hybrid (spigot profile) loads a Spigot world",
                    Some(("s0", "ss")),
                    Some(("s0x", None)),
                ));
                out.push(p(
                    "s0x",
                    "s0xs",
                    "Spigot loads that world back",
                    Some(("s0", "ss")),
                    Some(("s0xs", Some("ss"))),
                ));
            }
            "ticking" => {
                out.push(p(
                    "v0",
                    "vu",
                    "baseline: Vanilla ticks its world",
                    None,
                    None,
                ));
                out.push(p(
                    "v0",
                    "xu",
                    "Hybrid ticks the same world",
                    Some(("v0", "vu")),
                    Some(("xu", None)),
                ));
            }
            "old" | "mod" => upgrade_pairs(leg, &mut out),
            _ => {}
        }
    }
    out
}

/// The pairs of the legs that start from worlds Vanilla 26.4 did not write: old releases and
/// mod data.
fn upgrade_pairs(leg: &str, out: &mut Vec<Pair>) {
    let p = |a, b, what, base, log| Pair {
        a,
        b,
        what,
        base,
        log,
    };
    match leg {
        "old" => {
            for r in old::RELEASES.iter().filter(|r| r.upgraded) {
                let base = Some((r.vanilla, r.again));
                out.push(p(
                    r.vanilla,
                    r.again,
                    "baseline: Vanilla upgrades an old world twice",
                    None,
                    None,
                ));
                out.push(p(
                    r.vanilla,
                    r.hybrid,
                    "Hybrid upgrades the same old world",
                    base,
                    Some((r.hybrid, None)),
                ));
                if let Some(spigot) = r.spigot {
                    out.push(p(
                        r.hybrid,
                        spigot,
                        "Hybrid upgrades it from Spigot's layout before 26.1 (player timers checked against live scores)",
                        base,
                        Some((spigot, None)),
                    ));
                }
            }
        }
        "mod" => {
            out.push(p(
                "v0",
                "m1",
                "baseline: Hybrid loads the Vanilla world",
                None,
                None,
            ));
            out.push(p(
                "m0",
                "m0x",
                "Hybrid loads it with data of mods and other servers",
                Some(("v0", "m1")),
                Some(("m0x", Some("m1"))),
            ));
        }
        _ => {}
    }
}

/// Compares all pairs; pushes the new differences to `failures` and returns the report.
fn compare(out: &Path, legs: &[&str], allow: &Allow, failures: &mut Vec<String>) -> Result<String> {
    let mut table = String::from(
        "| pair | what | differences | in baseline | allowed | new |\n|---|---|---|---|---|---|\n",
    );
    let mut details = String::new();
    let mut used = BTreeSet::new();
    let mut cache: BTreeMap<(String, String, String), Groups> = BTreeMap::new();
    let mut groups_of = |a: &str, b: &str, w: &str| -> Result<Groups> {
        let k = (a.to_owned(), b.to_owned(), w.to_owned());
        if let Some(g) = cache.get(&k) {
            return Ok(g.clone());
        }
        let g = diff_worlds(&out.join(a).join(w), &out.join(b).join(w))?;
        cache.insert(k, g.clone());
        Ok(g)
    };
    for pair in pairs(legs) {
        let name = format!("{}-{}", pair.a, pair.b);
        if !out.join(pair.a).is_dir() || !out.join(pair.b).is_dir() {
            let _ = writeln!(table, "| {name} | {} | not run | | | |", pair.what);
            failures.push(format!("{name}: not run"));
            continue;
        }
        let (mut total, mut noise, mut allowed) = (0usize, 0usize, 0usize);
        let mut new = Vec::new();
        for w in ["world", "world_nether", "world_the_end"] {
            if !out.join(pair.a).join(w).is_dir() && !out.join(pair.b).join(w).is_dir() {
                continue;
            }
            let groups = groups_of(pair.a, pair.b, w)?;
            let base = match pair.base {
                Some((x, y)) if out.join(x).join(w).is_dir() => groups_of(x, y, w)?,
                _ => Groups::new(),
            };
            crate::write(&out.join(format!("diff-{name}-{w}.txt")), &render(&groups))?;
            let mut verified = BTreeSet::new();
            if w == "world"
                && old::layout_run(Path::new(pair.a))
                && old::layout_run(Path::new(pair.b))
            {
                match old::check_layout_ticks(&out.join(pair.a), &out.join(pair.b)) {
                    Ok(paths) => verified = paths,
                    Err(e) => failures.push(format!("{name}: {e}")),
                }
            }
            for (k, g) in &groups {
                if k.1 == "value" && g.count == 1 && verified.contains(&g.path) {
                    continue;
                }
                total += 1;
                let line = format!("{} {}", k.1, k.0);
                if pair.base.is_none() || base.contains_key(k) {
                    noise += 1;
                } else if let Some(i) = allow.matches(&name, &line) {
                    used.insert(i);
                    allowed += 1;
                } else {
                    new.push(format!(
                        "{w}: {:>5} {line}\n      e.g. {}: {}",
                        g.count, g.path, g.example
                    ));
                }
            }
        }
        if let Some((run_name, base_run)) = pair.log {
            let base_lines = base_run
                .map(|r| log_problems(&out.join(r).join("run.log")))
                .unwrap_or_default();
            for l in log_problems(&out.join(run_name).join("run.log")) {
                if base_lines.contains(&l) {
                    continue;
                }
                let line = format!("log {l}");
                if let Some(i) = allow.matches(&name, &line) {
                    used.insert(i);
                    allowed += 1;
                } else {
                    total += 1;
                    new.push(format!("{run_name}/run.log: {l}"));
                }
            }
        }
        let _ = writeln!(
            table,
            "| {name} | {} | {total} | {} | {allowed} | {} |",
            pair.what,
            if pair.base.is_none() {
                "-".to_owned()
            } else {
                noise.to_string()
            },
            new.len()
        );
        if !new.is_empty() {
            let _ = writeln!(details, "\n### {name}: {}\n\n```", pair.what);
            for n in &new {
                details.push_str(n);
                details.push('\n');
            }
            details.push_str("```\n");
            failures.push(format!("{name}: {} new differences", new.len()));
        }
    }
    let mut report = table;
    if !details.is_empty() {
        report.push_str("\n## New differences\n");
        report.push_str(&details);
    }
    let unused: Vec<&str> = allow
        .entries
        .iter()
        .enumerate()
        .filter(|(i, _)| !used.contains(i))
        .map(|(_, e)| e.text.as_str())
        .collect();
    if !unused.is_empty() && legs.len() == LEGS.len() {
        report.push_str("\nAllow-list entries that matched nothing (remove them once fixed):\n\n");
        for u in unused {
            let _ = writeln!(report, "- `{u}`");
        }
    }
    Ok(report)
}

// ---------------------------------------------------------------------------------------------
// Servers

fn copy_worlds(ctx: &Ctx, from: &str, to: &str) -> Result<()> {
    let (from, to) = (ctx.out.join(from), ctx.out.join(to));
    remove_dir(&to)?;
    std::fs::create_dir_all(&to).map_err(|e| format!("{}: {e}", to.display()))?;
    let entries = std::fs::read_dir(&from).map_err(|e| format!("{}: {e}", from.display()))?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let n = name.to_string_lossy();
        if n.starts_with("world") && entry.path().is_dir() {
            copy_dir(&entry.path(), &to.join(&name))?;
        } else if n == "hybrid.toml" {
            std::fs::copy(entry.path(), to.join(&name)).map_err(|e| format!("{n}: {e}"))?;
        }
    }
    Ok(())
}

pub(crate) fn link(target: &Path, at: &Path) -> Result<()> {
    if at.symlink_metadata().is_ok() {
        return Ok(());
    }
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, at).map_err(|e| format!("{}: {e}", at.display()));
    #[cfg(not(unix))]
    return Err(format!(
        "{}: symbolic links need a Unix system",
        at.display()
    ));
}

/// The Hybrid run folder: the shared Vanilla data cache and the rule profile (unless the
/// copied world brought one).
fn prepare_hybrid(ctx: &Ctx, dir: &Path, profile: &str) -> Result<()> {
    link(&ctx.out.join("cache"), &dir.join("cache"))?;
    if !dir.join("hybrid.toml").exists() {
        crate::write(
            &dir.join("hybrid.toml"),
            &format!("profile = \"{profile}\"\n"),
        )?;
    }
    Ok(())
}

/// A Hybrid command without a running server (convert, export) in run folder `name`.
fn hybrid_tool(ctx: &Ctx, name: &str, args: &[&str]) -> Result<()> {
    let dir = ctx.out.join(name);
    let mut cmd = Command::new(&ctx.hybrid);
    clean_env(&mut cmd);
    cmd.current_dir(&dir)
        .env("HYBRID_EULA", "true")
        .args(args);
    let out = cmd.output().map_err(|e| format!("hybrid: {e}"))?;
    let log = dir.join(format!("{}.log", args[0]));
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    crate::write(&log, &text)?;
    if !out.status.success() {
        return Err(format!(
            "hybrid {}: {}; see {}",
            args[0],
            out.status,
            log.display()
        ));
    }
    Ok(())
}

/// No `HYBRID_*` setting of the caller reaches the servers: the runs set their own.
pub(crate) fn clean_env(cmd: &mut Command) {
    for (k, _) in std::env::vars_os() {
        let k_text = k.to_string_lossy();
        if k_text.starts_with("HYBRID_") || k_text.starts_with("VANILLITE_") {
            cmd.env_remove(k);
        }
    }
}

/// A server with its output in `run.log`.
pub(crate) struct Server {
    pub(crate) child: Child,
    lines: mpsc::Receiver<String>,
    log: std::fs::File,
    pub(crate) seen: Vec<String>,
}

impl Server {
    /// Starts the server; `console` is typed into its console at once (then the input ends).
    pub(crate) fn spawn(cmd: Command, dir: &Path, console: Option<&str>) -> Result<Self> {
        Self::spawn_logged(cmd, dir, console, &dir.join("run.log"))
    }

    /// Like `spawn`, with the output in `log_path`.
    pub(crate) fn spawn_logged(
        mut cmd: Command,
        dir: &Path,
        console: Option<&str>,
        log_path: &Path,
    ) -> Result<Self> {
        let mut child = cmd
            .current_dir(dir)
            .stdin(if console.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{}: {e}", cmd.get_program().display()))?;
        if let (Some(line), Some(mut stdin)) = (console, child.stdin.take()) {
            writeln!(stdin, "{line}").map_err(|e| format!("console input: {e}"))?;
        }
        Self::attach(child, log_path)
    }

    /// Takes over a started server whose stdout and stderr are piped, with the output in
    /// `log_path`.
    pub(crate) fn attach(mut child: Child, log_path: &Path) -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        let streams: [Option<Box<dyn std::io::Read + Send>>; 2] = [
            child.stdout.take().map(|s| Box::new(s) as _),
            child.stderr.take().map(|s| Box::new(s) as _),
        ];
        for s in streams.into_iter().flatten() {
            let tx = tx.clone();
            std::thread::spawn(move || {
                for line in std::io::BufReader::new(s)
                    .lines()
                    .map_while(std::result::Result::ok)
                {
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            });
        }
        let log =
            std::fs::File::create(log_path).map_err(|e| format!("{}: {e}", log_path.display()))?;
        Ok(Self {
            child,
            lines: rx,
            log,
            seen: Vec::new(),
        })
    }

    /// Takes the output so far; false once the server has ended.
    pub(crate) fn pump(&mut self) -> bool {
        while let Ok(line) = self.lines.try_recv() {
            let _ = writeln!(self.log, "{line}");
            self.seen.push(line);
        }
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Waits until a line holds the word.
    pub(crate) fn wait_for(&mut self, word: &str, limit: Duration) -> Result<()> {
        let until = Instant::now() + limit;
        let mut from = 0;
        loop {
            let alive = self.pump();
            if self.seen[from..].iter().any(|l| l.contains(word)) {
                return Ok(());
            }
            from = self.seen.len();
            if !alive {
                return Err(format!("the server ended before it said {word:?}"));
            }
            if Instant::now() > until {
                return Err(format!("the server did not say {word:?} in time"));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    pub(crate) fn seen_word(&self, word: &str) -> bool {
        self.seen.iter().any(|l| l.contains(word))
    }

    pub(crate) fn pause(&mut self, d: Duration) {
        let until = Instant::now() + d;
        while Instant::now() < until {
            self.pump();
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Makes a file that holds the RCON password readable by its owner only (servers warn
/// otherwise).
fn private(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Runs one server in run folder `name`.
fn serve(ctx: &Ctx, kind: Kind, name: &str, phase: Phase) -> Result<()> {
    let dir = ctx.out.join(name);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let port = free_port()?;
    let rcon_port = free_port()?;
    // One password per server: when two servers race for the same free port, the harness must
    // fail to reach this one instead of driving the other server over its RCON.
    let password = format!("roundtrip{}{name}", std::process::id());
    crate::write(
        &dir.join("server.properties"),
        &format!(
            "online-mode=false\nserver-ip=127.0.0.1\nserver-port={port}\nenable-rcon=true\n\
             rcon.port={rcon_port}\nrcon.password={password}\nlevel-seed=461\n\
             difficulty=hard\nview-distance=4\nsimulation-distance=4\nspawn-protection=0\nallow-flight=true\n\
             pause-when-empty-seconds=0\nmax-tick-time=-1\nlevel-name=world\n\
             white-list=false\nenforce-whitelist=false\nfunction-permission-level=4\n\
             enable-status=true\nenable-query=false\n"
        ),
    )?;
    private(&dir.join("server.properties"))?;
    crate::write(&dir.join("eula.txt"), "eula=true\n")?;
    let mut cmd;
    match kind {
        Kind::Vanilla => {
            cmd = Command::new(java_tool("java"));
            cmd.arg(format!("-DbundlerRepoDir={}", ctx.vanilla_work.display()))
                .args(["-Xmx2G", "-jar"])
                .arg(ctx.vanilla_work.join("server.jar"))
                .arg("--nogui");
        }
        Kind::Paper => {
            for d in ["libraries", "versions", "cache"] {
                let shared = ctx.paper_base.join(d);
                std::fs::create_dir_all(&shared)
                    .map_err(|e| format!("{}: {e}", shared.display()))?;
                link(&shared, &dir.join(d))?;
            }
            cmd = Command::new(java_tool("java"));
            cmd.args(["-Xmx2G", "-jar"])
                .arg(ctx.paper_jar.as_ref().ok_or("no Paper jar")?)
                .arg("--nogui");
        }
        Kind::Spigot => {
            let shared = ctx.spigot_base.join("bundler");
            std::fs::create_dir_all(&shared).map_err(|e| format!("{}: {e}", shared.display()))?;
            link(&shared, &dir.join("bundler"))?;
            cmd = Command::new(java_tool("java"));
            cmd.args(["-Xmx2G", "-jar"])
                .arg(ctx.spigot_jar.as_ref().ok_or("no Spigot jar")?)
                .arg("--nogui");
        }
        Kind::Hybrid(profile, format) => {
            prepare_hybrid(ctx, &dir, profile)?;
            cmd = Command::new(&ctx.hybrid);
            clean_env(&mut cmd);
            cmd.env("HYBRID_EULA", "true")
                .env("HYBRID_PLUGINS__OPENBUKKIT__AUTO_SETUP", "false");
            if let Some(f) = format {
                cmd.env("HYBRID_STORAGE__WORLD_FORMAT", f);
            }
        }
    }
    let java = !matches!(kind, Kind::Hybrid(..));
    if java {
        clean_env(&mut cmd);
    }
    println!(
        "roundtrip: {name}: {kind:?} {}",
        match phase {
            Phase::Seed => "makes the test world",
            Phase::Load => "loads the world",
            Phase::LoadRun => "loads and ticks the world",
        }
    );
    // Hybrid runs console input given at the start in its first tick, like Vanilla: the
    // game is frozen from the second tick on, and the first ticks no loaded chunk yet. The
    // others freeze over RCON as soon as it is up (their first tick takes longer).
    let hybrid = matches!(kind, Kind::Hybrid(..));
    let console = (hybrid && phase == Phase::Load).then_some("tick freeze");
    let mut server = Server::spawn(cmd, &dir, console)?;
    let result = session(
        ctx,
        &mut server,
        &dir,
        kind,
        phase,
        port,
        rcon_port,
        &password,
    );
    if result.is_err() {
        let _ = server.child.kill();
    }
    let until = Instant::now() + Duration::from_secs(120);
    while server.pump() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
    }
    if server.pump() {
        let _ = server.child.kill();
        let _ = server.child.wait();
        result?;
        return Err(format!(
            "{name}: the server did not stop; see {}",
            dir.join("run.log").display()
        ));
    }
    result.map_err(|e| format!("{name}: {e}; see {}", dir.join("run.log").display()))
}

#[allow(
    clippy::too_many_arguments,
    reason = "one server session: its process, folder, kind, phase and connection"
)]
fn session(
    ctx: &Ctx,
    server: &mut Server,
    dir: &Path,
    kind: Kind,
    phase: Phase,
    port: u16,
    rcon_port: u16,
    password: &str,
) -> Result<()> {
    let started = Instant::now();
    // RCON comes up around "Done (": freeze the game as soon as it does.
    let mut rcon = loop {
        if !server.pump() {
            return Err("the server ended while starting".into());
        }
        if let Ok(r) = Rcon::connect(rcon_port, password) {
            break r;
        }
        if started.elapsed() > RUN_LIMIT {
            return Err("RCON did not come up".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut rlog = std::fs::File::create(dir.join("rcon.log")).map_err(|e| e.to_string())?;
    let mut rc = |server: &mut Server, cmd: &str| -> Result<()> {
        server.pump();
        let reply = rcon.command(cmd)?;
        let _ = writeln!(rlog, "> {cmd}\n{}", reply.trim());
        Ok(())
    };
    if phase == Phase::Load && !matches!(kind, Kind::Hybrid(..)) {
        rc(server, "tick freeze")?;
    }
    if !server.seen_word("Done (") {
        server.wait_for("Done (", RUN_LIMIT)?;
    }
    let layout = old::layout_run(dir);
    if layout {
        rc(
            server,
            "scoreboard objectives add rt_ticks minecraft.custom:minecraft.play_time",
        )?;
    }
    let (world, player) = seed_commands(&ctx.seed, matches!(kind, Kind::Paper | Kind::Spigot));
    if phase == Phase::Seed {
        for c in &world {
            rc(server, c)?;
        }
    }
    let mut bot = Command::new(&ctx.loadbot)
        .args(["--host", "127.0.0.1", "--port", &port.to_string()])
        .args([
            "--join-rate",
            "1",
            "--movement",
            "still",
            "--view-distance",
            "4",
        ])
        .stdin(Stdio::piped())
        .stdout(std::fs::File::create(dir.join("bot.log")).map_err(|e| e.to_string())?)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("loadbot: {e}"))?;
    let mut bot_in = bot.stdin.take().ok_or("no loadbot stdin")?;
    let joined = (|| -> Result<()> {
        writeln!(bot_in, "target 1").map_err(|e| format!("loadbot: {e}"))?;
        server
            .wait_for(JOINED, Duration::from_secs(60))
            .map_err(|e| format!("{PLAYER} did not join ({e}); see bot.log and the server log"))?;
        let joined_at = Instant::now();
        settle::wait_generated(server, dir);
        let rest = |secs| Duration::from_secs(secs).saturating_sub(joined_at.elapsed());
        if phase == Phase::Seed {
            server.pause(rest(3));
            for c in &player {
                rc(server, c)?;
            }
            server.pause(Duration::from_secs(3));
        } else {
            server.pause(rest(6).max(Duration::from_secs(1)));
        }
        Ok(())
    })();
    let _ = writeln!(bot_in, "quit");
    drop(bot_in);
    let until = Instant::now() + Duration::from_secs(30);
    while matches!(bot.try_wait(), Ok(None)) && Instant::now() < until {
        server.pause(Duration::from_millis(200));
    }
    let _ = bot.kill();
    let _ = bot.wait();
    if joined.is_err()
        && matches!(kind, Kind::Spigot)
        && let Some(jar) = &ctx.spigot_jar
    {
        // A Spigot build from before an upstream protocol fix keeps refusing the bot: the next
        // run builds the current one.
        let _ = std::fs::remove_file(jar);
    }
    joined?;
    server.pause(Duration::from_secs(3));
    if layout {
        rc(server, &format!("scoreboard players get {PLAYER} rt_ticks"))?;
        rc(server, "scoreboard objectives remove rt_ticks")?;
    }
    rc(server, "save-all flush")?;
    server.pause(Duration::from_secs(2));
    // The server closes RCON while it stops; no reply is needed.
    let _ = rc(server, "stop");
    Ok(())
}

/// The world and the player commands for a server; `bukkit` adds the PDC tags.
fn seed_commands(template: &str, bukkit: bool) -> (Vec<String>, Vec<String>) {
    let (mut world, mut player) = (Vec::new(), Vec::new());
    let mut in_player = false;
    for line in template.lines().map(str::trim) {
        if line == "[player]" {
            in_player = true;
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let c = line
            .replace("${PDC}", if bukkit { PDC } else { "" })
            .replace("${BPDC}", if bukkit { BPDC } else { "" })
            .replace("${PLAYER}", PLAYER);
        if in_player {
            player.push(c);
        } else {
            world.push(c);
        }
    }
    (world, player)
}

/// A minimal RCON client.
pub(crate) struct Rcon {
    stream: TcpStream,
    id: i32,
}

impl Rcon {
    pub(crate) fn connect(port: u16, password: &str) -> Result<Self> {
        let stream = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
        stream
            .set_read_timeout(Some(Duration::from_secs(120)))
            .map_err(|e| e.to_string())?;
        let mut r = Self { stream, id: 0 };
        r.send(3, password)?;
        let (id, _) = r.read()?;
        if id == -1 {
            return Err("RCON password refused".into());
        }
        Ok(r)
    }

    pub(crate) fn send(&mut self, kind: i32, body: &str) -> Result<()> {
        self.id += 1;
        let mut p = Vec::with_capacity(body.len() + 14);
        let size = i32::try_from(body.len() + 10).map_err(|_| "RCON: command too long")?;
        p.extend_from_slice(&size.to_le_bytes());
        p.extend_from_slice(&self.id.to_le_bytes());
        p.extend_from_slice(&kind.to_le_bytes());
        p.extend_from_slice(body.as_bytes());
        p.extend_from_slice(&[0, 0]);
        self.stream.write_all(&p).map_err(|e| format!("RCON: {e}"))
    }

    fn read(&mut self) -> Result<(i32, String)> {
        let mut len = [0u8; 4];
        self.stream
            .read_exact(&mut len)
            .map_err(|e| format!("RCON: {e}"))?;
        let len = usize::try_from(i32::from_le_bytes(len).clamp(10, 1 << 20)).unwrap_or(10);
        let mut buf = vec![0u8; len];
        self.stream
            .read_exact(&mut buf)
            .map_err(|e| format!("RCON: {e}"))?;
        let id = i32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        Ok((id, String::from_utf8_lossy(&buf[8..len - 2]).into_owned()))
    }

    pub(crate) fn command(&mut self, cmd: &str) -> Result<String> {
        self.send(2, cmd)?;
        Ok(self.read()?.1)
    }
}

// ---------------------------------------------------------------------------------------------
// Jars

/// Paper's newest build of `version` from Paper's download API (SHA-256 checked), cached.
pub(crate) fn paper_jar(cache: &Path, version: &str) -> Result<PathBuf> {
    let url = format!("https://fill.papermc.io/v3/projects/paper/versions/{version}/builds/latest");
    let latest = match http_json(&url) {
        Ok(v) => Some(v),
        Err(e) => {
            println!("roundtrip: {e}; using the newest cached Paper jar");
            None
        }
    };
    if let Some(latest) = latest {
        let dl = &latest["downloads"]["server:default"];
        let (Some(name), Some(sha), Some(jar_url)) = (
            dl["name"].as_str(),
            dl["checksums"]["sha256"].as_str(),
            dl["url"].as_str(),
        ) else {
            return Err(format!("{url}: no server download"));
        };
        let jar = cache.join(name);
        if !jar.exists() || sha256_file(&jar)? != sha {
            println!("roundtrip: downloading {jar_url}");
            download(jar_url, &jar)?;
            let actual = sha256_file(&jar)?;
            if actual != sha {
                return Err(format!("{name}: SHA-256 {actual}, expected {sha}"));
            }
        }
        return Ok(jar);
    }
    let prefix = format!("paper-{version}-");
    let mut cached: Vec<(u32, PathBuf)> = std::fs::read_dir(cache)
        .map_err(|e| format!("{}: {e}", cache.display()))?
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let build = n
                .strip_prefix(&prefix)?
                .strip_suffix(".jar")?
                .parse()
                .ok()?;
            Some((build, e.path()))
        })
        .collect();
    cached.sort();
    cached
        .pop()
        .map(|(_, p)| p)
        .ok_or(format!("no Paper jar for {version}"))
}

/// Spigot `version`, built once with `BuildTools` (needs git) into the cache.
fn spigot_jar(cache: &Path, version: &str) -> Result<PathBuf> {
    let jar = cache.join(format!("spigot-{version}.jar"));
    if jar.exists() {
        return Ok(jar);
    }
    let build = cache.join("spigot-build");
    std::fs::create_dir_all(&build).map_err(|e| format!("{}: {e}", build.display()))?;
    let tools = build.join("BuildTools.jar");
    if !tools.exists() {
        download(
            "https://hub.spigotmc.org/jenkins/job/BuildTools/lastSuccessfulBuild/artifact/target/BuildTools.jar",
            &tools,
        )?;
    }
    println!("roundtrip: building Spigot {version} with BuildTools (a few minutes, once)");
    let log = build.join("build.log");
    let log_file = std::fs::File::create(&log).map_err(|e| format!("{}: {e}", log.display()))?;
    let log_err = log_file.try_clone().map_err(|e| e.to_string())?;
    // A fixed heap like the legs: sized from the machine, the decompile took all of a test
    // server's memory.
    let status = Command::new(java_tool("java"))
        .current_dir(&build)
        .args([
            "-Xmx2G",
            "-jar",
            "BuildTools.jar",
            "--rev",
            version,
            "--output-dir",
        ])
        .arg(cache)
        .arg("--final-name")
        .arg(jar.file_name().unwrap_or_default())
        .stdin(Stdio::null())
        .stdout(log_file)
        .stderr(log_err)
        .status()
        .map_err(|e| format!("BuildTools: {e}"))?;
    if !status.success() || !jar.exists() {
        // A broken-off decompile would be reused half done by the next attempt.
        remove_dir(&build.join("work"))?;
        return Err(format!(
            "BuildTools failed ({status}); see {}",
            log.display()
        ));
    }
    remove_dir(&build)?;
    Ok(jar)
}

// ---------------------------------------------------------------------------------------------
// The allow-list

struct AllowEntry {
    pairs: Vec<String>,
    pattern: String,
    text: String,
}

struct Allow {
    entries: Vec<AllowEntry>,
}

impl Allow {
    /// Lines `<pairs> <pattern>`: pairs a comma list (`v0-x1,n0-n0x`) or `*`; the pattern a
    /// glob (`*` any text) over `<kind> <path>` as the diff files show them, or `log <line>`.
    fn parse(text: &str) -> Result<Self> {
        let mut entries = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (pairs, pattern) = line
                .split_once(' ')
                .ok_or(format!("allow.txt:{}: `<pairs> <pattern>` expected", n + 1))?;
            entries.push(AllowEntry {
                pairs: pairs.split(',').map(str::to_owned).collect(),
                pattern: pattern.trim().to_owned(),
                text: line.to_owned(),
            });
        }
        Ok(Self { entries })
    }

    fn matches(&self, pair: &str, line: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|e| e.pairs.iter().any(|p| p == "*" || p == pair) && glob(&e.pattern, line))
    }
}

/// `*` matches any text, everything else itself.
fn glob(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let Some(rest) = text.strip_prefix(parts[0]) else {
        return false;
    };
    let mut rest = rest;
    let last = parts[parts.len() - 1];
    for p in &parts[1..parts.len() - 1] {
        match rest.find(p) {
            Some(i) => rest = &rest[i + p.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

/// The warnings and errors of a server log, without times and numbers.
fn log_problems(path: &Path) -> BTreeSet<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return BTreeSet::new();
    };
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let head: String = line.chars().take(80).collect();
        let level = ["ERROR", "WARN"].into_iter().find(|l| {
            head.contains(&format!("/{l}]"))
                || head.contains(&format!(" {l}]"))
                || head.contains(&format!(" {l} "))
        });
        let Some(level) = level else { continue };
        let msg = line
            .split_once("]: ")
            .map(|(_, m)| m)
            .or_else(|| line.split_once(&format!(" {level} ")).map(|(_, m)| m))
            .unwrap_or(line);
        let norm: String = msg
            .chars()
            .map(|c| if c.is_ascii_digit() { '#' } else { c })
            .collect();
        out.insert(format!("{level} {}", norm.trim()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_matches() {
        assert!(glob(
            "value region/r.mca@/*/Motion[]",
            "value region/r.mca@/Entities[U]/Motion[]"
        ));
        assert!(glob("*Fire", "only B entities/r.mca@/Entities[U]/Fire"));
        assert!(!glob("*Fire", "only B entities/r.mca@/Entities[U]/FireX"));
        assert!(glob("exact", "exact"));
        assert!(!glob("a*b*c", "a-c"));
    }

    #[test]
    fn seed_commands_fill_placeholders() {
        let (w, p) = seed_commands("a${PDC}\n# c\n[player]\ntp ${PLAYER}\n", true);
        assert_eq!(w, [format!("a{PDC}")]);
        assert_eq!(p, ["tp bot00000"]);
        let (w, _) = seed_commands("a${PDC}${BPDC}\n", false);
        assert_eq!(w, ["a"]);
    }
}
