//! The `old` leg of `cargo xtask roundtrip`: worlds made by older Minecraft releases.
//!
//! Each release's official server jar (from Mojang's version manifest, SHA-1 checked, cached)
//! makes a world from `xtask/roundtrip/old-<release>.commands`. A release the server upgrades
//! (1.20 and newer) is then loaded by the pinned Vanilla server twice (the second run is the
//! noise baseline) and once by Hybrid, and both results are compared record by record; the
//! newest one is also loaded by Hybrid from Spigot's layout before 26.1 (the nether and the
//! end in `world_nether/DIM-1` and `world_the_end/DIM1`) and must give the same world. A
//! release the server does not upgrade here (before 1.20; their upgrade is compared by
//! `hybrid-storage`'s `matches_vanilla_force_upgrade`) must be refused at the start with
//! `storage.upgrade-old-worlds = false` and every file of the world left as it was.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use hybrid_nbt::Tag;

use crate::Result;
use crate::parity_worlds::free_port;
use crate::vanilla::{download, http_json, java_tool};

use super::{Ctx, Kind, Phase, Rcon, Server, clean_env, copy_worlds, serve};

/// One older release and its run folders: the world it makes, Vanilla's two loads of it and
/// Hybrid's load, and (for the newest) Hybrid's load of the Spigot layout.
pub(super) struct Release {
    pub(super) version: &'static str,
    /// Whether this server upgrades its worlds (else it must refuse them).
    pub(super) upgraded: bool,
    pub(super) made: &'static str,
    pub(super) vanilla: &'static str,
    pub(super) again: &'static str,
    pub(super) hybrid: &'static str,
    /// The run of the Spigot layout, for the newest release only.
    pub(super) spigot: Option<&'static str>,
}

const fn release(
    version: &'static str,
    upgraded: bool,
    runs: [&'static str; 4],
    spigot: Option<&'static str>,
) -> Release {
    let [made, vanilla, again, hybrid] = runs;
    Release {
        version,
        upgraded,
        made,
        vanilla,
        again,
        hybrid,
        spigot,
    }
}

/// The releases: before the flattening, before 1.20 (refused); before item components, before
/// text components in NBT, and the last release before 26.1's file layout (upgraded).
pub(super) const RELEASES: &[Release] = &[
    release("1.12.2", false, ["o1122", "", "", "o1122x"], None),
    release("1.16.5", false, ["o1165", "", "", "o1165x"], None),
    release("1.19.4", false, ["o1194", "", "", "o1194x"], None),
    release(
        "1.20.4",
        true,
        ["o1204", "o1204v", "o1204w", "o1204x"],
        None,
    ),
    release(
        "1.21.4",
        true,
        ["o1214", "o1214v", "o1214w", "o1214x"],
        None,
    ),
    release(
        "1.21.11",
        true,
        ["o12111", "o12111v", "o12111w", "o12111x"],
        Some("o12111s"),
    ),
];

/// Runs the `old` leg: every release, each failure collected.
pub(super) fn leg(ctx: &Ctx, root: &Path) -> Result<()> {
    let cache = hybrid_datagen::cache::cache_root(root).join("roundtrip");
    let mut failures = Vec::new();
    for r in RELEASES {
        if let Err(e) = release_runs(ctx, &cache, r) {
            failures.push(format!("{}: {e}", r.version));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

fn release_runs(ctx: &Ctx, cache: &Path, r: &Release) -> Result<()> {
    let jar = release_jar(cache, r.version)?;
    let commands = crate::read(
        &ctx.root
            .join(format!("xtask/roundtrip/old-{}.commands", r.version)),
    )?;
    make_world(ctx, &jar, r.made, &commands)?;
    if !r.upgraded {
        copy_worlds(ctx, r.made, r.hybrid)?;
        return refused(ctx, r.made, r.hybrid);
    }
    for run in [r.vanilla, r.again] {
        copy_worlds(ctx, r.made, run)?;
        serve(ctx, Kind::Vanilla, run, Phase::Load)?;
    }
    copy_worlds(ctx, r.made, r.hybrid)?;
    serve(
        ctx,
        Kind::Hybrid("vanilla", None),
        r.hybrid,
        Phase::Load,
    )?;
    if let Some(spigot) = r.spigot {
        copy_worlds(ctx, r.made, spigot)?;
        spigot_layout(&ctx.out.join(spigot))?;
        serve(ctx, Kind::Hybrid("vanilla", None), spigot, Phase::Load)?;
    }
    Ok(())
}

/// Moves the nether and the end of `run/world` into Spigot's folders before 26.1, each with
/// a copy of `level.dat` like Spigot keeps.
fn spigot_layout(run: &Path) -> Result<()> {
    for (dim, suffix) in [("DIM-1", "_nether"), ("DIM1", "_the_end")] {
        let from = run.join("world").join(dim);
        if !from.is_dir() {
            return Err(format!("{}: missing", from.display()));
        }
        let side = run.join(format!("world{suffix}"));
        std::fs::create_dir_all(&side).map_err(|e| format!("{}: {e}", side.display()))?;
        std::fs::rename(&from, side.join(dim)).map_err(|e| format!("{}: {e}", from.display()))?;
        std::fs::copy(run.join("world/level.dat"), side.join("level.dat"))
            .map_err(|e| format!("{}: {e}", side.display()))?;
    }
    Ok(())
}

/// Hybrid must refuse the world in `run` and leave every file of it as in `made`.
fn refused(ctx: &Ctx, made: &str, run: &str) -> Result<()> {
    let dir = ctx.out.join(run);
    super::prepare_hybrid(ctx, &dir, "vanilla")?;
    crate::write(
        &dir.join("server.properties"),
        &format!(
            "online-mode=false\nserver-ip=127.0.0.1\nserver-port={}\nlevel-name=world\n",
            free_port()?
        ),
    )?;
    println!("roundtrip: {run}: Hybrid must refuse the world");
    let mut cmd = Command::new(&ctx.hybrid);
    clean_env(&mut cmd);
    cmd.env("HYBRID_EULA", "true")
        .env("HYBRID_STORAGE__UPGRADE_OLD_WORLDS", "false")
        .env("HYBRID_PLUGINS__OPENBUKKIT__AUTO_SETUP", "false");
    let mut server = Server::spawn(cmd, &dir, None)?;
    let until = Instant::now() + Duration::from_secs(300);
    while server.pump() {
        if Instant::now() > until {
            let _ = server.child.kill();
            return Err(format!(
                "{run}: Hybrid started instead of refusing the world"
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if !server.seen_word("older than 1.20") {
        return Err(format!(
            "{run}: Hybrid did not refuse the world; see {}",
            dir.join("run.log").display()
        ));
    }
    for w in ["world", "world_nether", "world_the_end"] {
        let (a, b) = (ctx.out.join(made).join(w), dir.join(w));
        if a.is_dir() && !same_files(&a, &b)? {
            return Err(format!("{run}: {} changed although refused", b.display()));
        }
    }
    Ok(())
}

/// Whether two folders hold the same files with the same bytes.
fn same_files(a: &Path, b: &Path) -> Result<bool> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) -> Result<()> {
        let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, base, out)?;
            } else if path.file_name().is_some_and(|n| n != "session.lock") {
                let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                out.push((path.strip_prefix(base).unwrap_or(&path).to_owned(), bytes));
            }
        }
        Ok(())
    }
    let (mut fa, mut fb) = (Vec::new(), Vec::new());
    walk(a, a, &mut fa)?;
    if b.is_dir() {
        walk(b, b, &mut fb)?;
    }
    fa.sort();
    fb.sort();
    Ok(fa == fb)
}

/// The official server jar of `version`, from Mojang's version manifest (SHA-1 checked).
fn release_jar(cache: &Path, version: &str) -> Result<PathBuf> {
    let jar = cache.join(format!("vanilla-{version}.jar"));
    let manifest = http_json("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")?;
    let url = manifest["versions"]
        .as_array()
        .and_then(|v| v.iter().find(|e| e["id"] == version))
        .and_then(|e| e["url"].as_str())
        .ok_or(format!("Minecraft {version}: not in the version manifest"))?;
    let meta = http_json(url)?;
    let server = &meta["downloads"]["server"];
    let (Some(jar_url), Some(sha1)) = (server["url"].as_str(), server["sha1"].as_str()) else {
        return Err(format!("Minecraft {version}: no server download"));
    };
    if !jar.exists() || sha1_file(&jar)? != sha1 {
        println!("roundtrip: downloading the {version} server");
        download(jar_url, &jar)?;
        let actual = sha1_file(&jar)?;
        if actual != sha1 {
            return Err(format!(
                "{}: SHA-1 {actual}, expected {sha1}",
                jar.display()
            ));
        }
    }
    Ok(jar)
}

fn sha1_file(path: &Path) -> Result<String> {
    use sha1::Digest as _;
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(sha1::Sha1::digest(&bytes)
        .iter()
        .fold(String::new(), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        }))
}

/// The old server makes its world in run folder `name` from `commands` (one per line, sent
/// over RCON), saves and stops.
fn make_world(ctx: &Ctx, jar: &Path, name: &str, commands: &str) -> Result<()> {
    let dir = ctx.out.join(name);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let (port, rcon_port) = (free_port()?, free_port()?);
    let password = format!("roundtrip{}", std::process::id());
    crate::write(
        &dir.join("server.properties"),
        &format!(
            "online-mode=false\nserver-ip=127.0.0.1\nserver-port={port}\nenable-rcon=true\n\
             rcon.port={rcon_port}\nrcon.password={password}\nlevel-seed=461\n\
             difficulty=hard\nview-distance=4\nsimulation-distance=4\nspawn-protection=0\n\
             level-name=world\nenable-query=false\nmax-tick-time=-1\n"
        ),
    )?;
    crate::write(&dir.join("eula.txt"), "eula=true\n")?;
    println!(
        "roundtrip: {name}: Minecraft {} makes the old world",
        jar.display()
    );
    let (mut server, rcon) = start_with_rcon(jar, &dir, rcon_port, &password)?;
    let result = (|| -> Result<()> {
        let mut rcon = rcon?;
        let mut rlog = String::new();
        for line in commands.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            server.pump();
            let reply = rcon.command(line)?;
            let _ = writeln!(rlog, "> {line}\n{}", reply.trim());
        }
        server.pause(Duration::from_secs(3));
        rlog.push_str(&rcon.command("save-all flush")?);
        crate::write(&dir.join("rcon.log"), &rlog)?;
        server.pause(Duration::from_secs(3));
        let _ = rcon.command("stop");
        Ok(())
    })();
    let until = Instant::now() + Duration::from_secs(120);
    while server.pump() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
    }
    if server.pump() {
        let _ = server.child.kill();
        let _ = server.child.wait();
    }
    result.map_err(|e| format!("{name}: {e}; see {}", dir.join("run.log").display()))
}

/// Starts the old server in `dir` and connects to its RCON. Before 1.13 the RCON thread is
/// started before its running flag is set (`RConThread.startThread`): on a busy machine it can
/// say "RCON running on" and close its socket at once, so a refused connection ends that start
/// and the world is made again from the beginning (no command has run yet), at most three times.
fn start_with_rcon(
    jar: &Path,
    dir: &Path,
    rcon_port: u16,
    password: &str,
) -> Result<(Server, Result<Rcon>)> {
    for attempt in 1.. {
        let mut cmd = Command::new(java_tool("java"));
        clean_env(&mut cmd);
        cmd.args(["-Xmx2G", "-jar"]).arg(jar).arg("nogui");
        let mut server = Server::spawn(cmd, dir, None)?;
        // Old releases start RCON only after "Done".
        let rcon = server
            .wait_for("RCON running on", super::RUN_LIMIT)
            .and_then(|()| connect_rcon(&mut server, rcon_port, password));
        match rcon {
            Err(e) if attempt < 3 && e.contains("Connection refused") => {
                println!("roundtrip: its RCON listener ended at the start ({e}), starting again");
                let _ = server.child.kill();
                let _ = server.child.wait();
                for sub in ["world", "logs"] {
                    let path = dir.join(sub);
                    if path.exists() {
                        std::fs::remove_dir_all(&path)
                            .map_err(|e| format!("{}: {e}", path.display()))?;
                    }
                }
            }
            rcon => return Ok((server, rcon)),
        }
    }
    unreachable!("the attempts end with a return")
}

// Some releases log "RCON running on" before the socket listens: retry briefly.
fn connect_rcon(server: &mut Server, rcon_port: u16, password: &str) -> Result<Rcon> {
    let listening = Instant::now();
    loop {
        match Rcon::connect(rcon_port, password) {
            Ok(r) => return Ok(r),
            Err(e) if listening.elapsed() > Duration::from_secs(30) => return Err(e),
            Err(_) => {
                server.pump();
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

pub(super) fn layout_run(dir: &Path) -> bool {
    let name = dir.file_name().and_then(|s| s.to_str());
    RELEASES
        .iter()
        .any(|r| r.spigot.is_some() && (name == Some(r.hybrid) || name == r.spigot))
}

// The old server created no players. Even frozen, the first join ticks for a variable
// time. Check both saves against the live score before comparing the remaining fields.
pub(super) fn check_layout_ticks(a: &Path, b: &Path) -> Result<BTreeSet<String>> {
    const UUID: &str = "40696b26-173b-34d8-a58e-0d8fda788632"; // OfflinePlayer:bot00000
    let dat = format!("players/data/{UUID}.dat");
    let json = format!("players/stats/{UUID}.json");
    for dir in [a, b] {
        let log = crate::read(&dir.join("rcon.log"))?;
        let data = super::moddata::read_dat(&dir.join("world").join(&dat))?;
        let warning = data
            .get("warden_spawn_tracker")
            .and_then(Tag::as_compound)
            .and_then(|c| c.get("ticks_since_last_warning"));
        let stats = crate::read_json(&dir.join("world").join(&json))?;
        check_counters(&log, warning, &stats["stats"]["minecraft:custom"])
            .map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut verified = BTreeSet::new();
    verified.insert(format!(
        "{dat}/warden_spawn_tracker/ticks_since_last_warning"
    ));
    for key in TIME_STATS {
        verified.insert(format!("{json}/stats/minecraft:custom/{key}"));
    }
    Ok(verified)
}

const TIME_STATS: [&str; 4] = [
    "minecraft:play_time",
    "minecraft:total_world_time",
    "minecraft:time_since_death",
    "minecraft:time_since_rest",
];

fn check_counters(log: &str, warning: Option<&Tag>, stats: &serde_json::Value) -> Result<()> {
    let query = format!("> scoreboard players get {} rt_ticks\n", super::PLAYER);
    let ticks = log
        .split_once(&query)
        .and_then(|(_, reply)| reply.lines().next())
        .filter(|line| line.contains(super::PLAYER) && line.contains("rt_ticks"))
        .and_then(|line| line.split_whitespace().find_map(|s| s.parse::<i32>().ok()))
        .filter(|&n| n > 0)
        .ok_or("missing positive rt_ticks score in rcon.log")?;
    if warning != Some(&Tag::Int(ticks)) {
        return Err(format!(
            "ticks_since_last_warning: {warning:?}, expected {ticks}"
        ));
    }
    for key in TIME_STATS {
        if stats[key] != ticks {
            return Err(format!("{key}: {}, expected {ticks}", stats[key]));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_player_counters_match_live_ticks() {
        for ticks in [121, 120] {
            let log = format!(
                "> scoreboard players get bot00000 rt_ticks\nbot00000 has {ticks} [rt_ticks]\n"
            );
            let mut stats = serde_json::json!({});
            for key in TIME_STATS {
                stats[key] = ticks.into();
            }
            let warning = Tag::Int(ticks);
            assert!(check_counters(&log, Some(&warning), &stats).is_ok());
            assert!(check_counters(&log, Some(&Tag::Int(ticks - 1)), &stats).is_err());
            assert!(check_counters("", Some(&warning), &stats).is_err());
            for key in TIME_STATS {
                stats[key] = (ticks - 1).into();
                assert!(check_counters(&log, Some(&warning), &stats).is_err());
                stats[key] = ticks.into();
            }
        }
    }
}
