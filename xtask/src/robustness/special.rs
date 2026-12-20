//! Scenarios with more than one action: crashes, a full disk, two servers on one folder,
//! switching settings back and forth, worlds copied from and to Vanilla and Paper.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::scenarios::{Data, Scenario, Start};
use super::{
    Ctx, Opts, Outcome, Run, check_data, check_run, copy_base, copy_tree, expect_start, free_port,
    launch, logged, seed_world, start, top, with_player,
};
use crate::Result;
use crate::roundtrip::{clean_env, link};

fn special(
    name: &'static str,
    group: &'static str,
    what: &'static str,
    f: fn(&Ctx, &Path, &mut Outcome) -> Result<()>,
) -> Scenario {
    Scenario {
        name,
        group,
        what,
        run: Box::new(f),
    }
}

pub(crate) fn all() -> Vec<Scenario> {
    vec![
        special(
            "two-servers",
            "process",
            "start a second server on the same folder",
            two_servers,
        ),
        special(
            "kill-during-save",
            "process",
            "kill -9 during save-all, three times, then start",
            kill_during_save,
        ),
        special(
            "kill-while-running",
            "process",
            "kill -9 with a player online, then start",
            kill_while_running,
        ),
        special(
            "full-disk",
            "process",
            "start and save on a full disk, then free space and start",
            full_disk,
        ),
        special(
            "level-name",
            "switch",
            "change level-name to another world and back",
            level_name,
        ),
        special(
            "profile-switch",
            "switch",
            "switch the profile vanilla -> spigot -> paper",
            profile_switch,
        ),
        special(
            "layout-switch",
            "switch",
            "switch storage.layout spigot -> vanilla -> spigot -> vanilla",
            layout_switch,
        ),
        special(
            "format-switch",
            "switch",
            "convert world-format to anvil and back to hybrid",
            format_switch,
        ),
        special(
            "to-vanilla",
            "copy",
            "copy the world folder into a Vanilla server",
            to_vanilla,
        ),
        special(
            "to-vanilla-export",
            "copy",
            "hybrid export, then Vanilla opens the copy",
            to_vanilla_export,
        ),
        special(
            "from-vanilla",
            "copy",
            "copy a Vanilla world into a new Hybrid folder, then back",
            from_vanilla,
        ),
        special(
            "from-paper",
            "copy",
            "copy a Paper server folder to Hybrid, then the world back to Paper",
            from_paper,
        ),
    ]
}

/// One start of the scenario's server with the standard checks; returns whether it started.
pub(super) fn checked_start(
    ctx: &Ctx,
    srv: &Path,
    log: &Path,
    opts: &Opts,
    lost: &[Data],
    label: &str,
    o: &mut Outcome,
) -> Result<bool> {
    let mut before = top(srv);
    if opts.env.iter().any(|(_, v)| v == "spigot") || label.contains("profile spigot") {
        // The Spigot layout keeps the Nether and the End next to the world.
        before.extend(["world_nether".to_owned(), "world_the_end".to_owned()]);
    }
    let mut run = start(ctx, srv, log, opts)?;
    expect_start(&run, Start::Must, &[], label, o);
    let started = run.started();
    if started {
        check_data(ctx, &mut run, &ctx.seed, lost, label, o)?;
        run.rc("save-all flush")?;
    }
    check_run(&run, srv, &before, label, o);
    if !run.stop() {
        o.find(format!("{label}: the server did not stop"));
    }
    Ok(started)
}

fn env(pairs: &[(&str, &str)]) -> Opts {
    Opts {
        env: pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        no_eula_env: false,
    }
}

fn two_servers(ctx: &Ctx, dir: &Path, o: &mut Outcome) -> Result<()> {
    let srv = dir.join("server");
    copy_base(ctx, &srv)?;
    let mut a = start(ctx, &srv, &dir.join("a.log"), &Opts::default())?;
    if !a.started() {
        o.find("the first server did not start");
        return Ok(());
    }
    let mut b = start(ctx, &srv, &dir.join("b.log"), &Opts::default())?;
    if b.started() {
        o.find("a second server started on the same folder");
        b.stop();
    } else if !logged(&b, &["session.lock", "in use", "another", "lock"]) {
        o.find("the second server stopped without naming the lock");
    } else {
        o.note("the second server refused with a lock error");
    }
    check_data(ctx, &mut a, &ctx.seed, &[], "first server", o)?;
    if !a.stop() {
        o.find("the first server did not stop");
    }
    checked_start(
        ctx,
        &srv,
        &dir.join("after.log"),
        &Opts::default(),
        &[],
        "after",
        o,
    )?;
    Ok(())
}

fn kill_during_save(ctx: &Ctx, dir: &Path, o: &mut Outcome) -> Result<()> {
    let srv = dir.join("server");
    copy_base(ctx, &srv)?;
    for (i, delay) in [0u64, 40, 200].into_iter().enumerate() {
        let mut run = start(
            ctx,
            &srv,
            &dir.join(format!("kill{i}.log")),
            &Opts::default(),
        )?;
        if !run.started() {
            o.find(format!("start {i} after kill -9: the server did not start"));
            return Ok(());
        }
        // Something to save: the player joins, and blocks change.
        with_player(ctx, &mut run, |run| {
            run.rc("execute in minecraft:overworld run fill 2 240 2 9 247 9 minecraft:stone")?;
            Ok(())
        })?;
        if let Some(r) = run.rcon.as_mut() {
            r.send(2, "save-all flush")?;
        }
        std::thread::sleep(Duration::from_millis(delay));
        run.kill();
    }
    checked_start(
        ctx,
        &srv,
        &dir.join("after.log"),
        &Opts::default(),
        &[],
        "after kill -9",
        o,
    )?;
    Ok(())
}

fn kill_while_running(ctx: &Ctx, dir: &Path, o: &mut Outcome) -> Result<()> {
    let srv = dir.join("server");
    copy_base(ctx, &srv)?;
    let mut run = start(ctx, &srv, &dir.join("run1.log"), &Opts::default())?;
    if !run.started() {
        o.find("the server did not start");
        return Ok(());
    }
    let _ = with_player(ctx, &mut run, |run| {
        run.server.pause(Duration::from_secs(5));
        Ok(())
    });
    run.kill();
    checked_start(
        ctx,
        &srv,
        &dir.join("after.log"),
        &Opts::default(),
        &[],
        "after kill -9",
        o,
    )?;
    Ok(())
}

fn full_disk(ctx: &Ctx, dir: &Path, o: &mut Outcome) -> Result<()> {
    crate::write(
        &dir.join("context.json"),
        &serde_json::to_string(ctx).map_err(|e| e.to_string())?,
    )?;
    // Only this scenario gets namespace-local root. Its mount dies with the worker.
    crate::vanilla::run(
        Command::new("unshare")
            .args(["--map-root-user", "--mount", "--propagation", "private"])
            .arg(std::env::current_exe().map_err(|e| e.to_string())?)
            .args(["robustness", "--full-disk-worker"])
            .arg(dir)
            .env("HYBRID_NO_AUTO_CLEAN", "1"),
    )?;
    *o = serde_json::from_str(&crate::read(&dir.join("outcome.json"))?)
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub(super) fn full_disk_worker(dir: &Path) -> Result<()> {
    let ctx: Ctx = serde_json::from_str(&crate::read(&dir.join("context.json"))?)
        .map_err(|e| e.to_string())?;
    let mnt = dir.join("mnt");
    std::fs::create_dir(&mnt).map_err(|e| e.to_string())?;
    // Each small cache file occupies a whole page on tmpfs.
    let page = crate::loadtest::command_output(Command::new("getconf").arg("PAGESIZE"))?
        .parse::<std::num::NonZeroU64>()
        .map_err(|e| format!("invalid page size: {e}"))?
        .get();
    let mut used = 0;
    for file in super::files(&ctx.base) {
        let meta = std::fs::symlink_metadata(ctx.base.join(file)).map_err(|e| e.to_string())?;
        used += meta.len().div_ceil(page) * page;
    }
    let size = used.div_ceil(1024) + 16 * 1024;
    crate::vanilla::run(
        Command::new("mount")
            .args([
                "-t",
                "tmpfs",
                "-o",
                &format!("size={size}k,nosuid,nodev"),
                "tmpfs",
            ])
            .arg(&mnt),
    )?;
    let mut o = Outcome::default();
    let result = full_disk_on(&ctx, &mnt, dir, &mut o, size);
    if let Err(e) = result {
        o.find(format!("suite error: {e}"));
    }
    crate::write(
        &dir.join("outcome.json"),
        &serde_json::to_string(&o).map_err(|e| e.to_string())?,
    )
}

fn full_disk_on(ctx: &Ctx, mnt: &Path, dir: &Path, o: &mut Outcome, size_kib: u64) -> Result<()> {
    if !Command::new("findmnt")
        .args(["--noheadings", "--types", "tmpfs", "--mountpoint"])
        .arg(mnt)
        .output()
        .is_ok_and(|out| out.status.success())
    {
        return Err("refusing to fill an unmounted directory".into());
    }
    let srv = mnt.join("server");
    copy_base(ctx, &srv)?;
    let filler = mnt.join("filler");
    let fill_disk = || -> Result<()> {
        use std::io::Read as _;
        let mut f = std::fs::File::create_new(&filler).map_err(|e| e.to_string())?;
        // Bound the write even if the mount limit is wrong. Allow for page rounding.
        let mut zeros = std::io::repeat(0).take((size_kib + 64) * 1024);
        match std::io::copy(&mut zeros, &mut f) {
            Err(e) if e.kind() == std::io::ErrorKind::StorageFull => Ok(()),
            Err(e) => Err(format!("writing filler: {e}")),
            Ok(_) => Err("tmpfs did not fill".into()),
        }
    };
    fill_disk()?;
    let before = top(&srv);
    let mut run = start(ctx, &srv, &dir.join("full.log"), &Opts::default())?;
    expect_start(
        &run,
        Start::Either,
        &["space", "No space", "disk"],
        "full disk",
        o,
    );
    // A safe refusal to start must still exercise a save on a full disk.
    let refill = !run.started();
    if refill {
        check_run(&run, &srv, &before, "full disk", o);
        if !run.stop() {
            return Err("full disk: the server did not stop".into());
        }
        std::fs::remove_file(&filler).map_err(|e| e.to_string())?;
        run = start(ctx, &srv, &dir.join("save.log"), &Opts::default())?;
        expect_start(&run, Start::Must, &[], "before filling disk", o);
        if !run.started() {
            run.stop();
            return Ok(());
        }
    }
    let save = with_player(ctx, &mut run, |run| {
        if refill {
            fill_disk()?;
        }
        let fill =
            run.rc("execute in minecraft:overworld run fill 2 240 2 9 247 9 minecraft:stone")?;
        if !fill.contains("Successfully filled 512 ") {
            o.find(format!("full disk: expected 512 changed blocks: {fill}"));
        }
        let reply = run.rc("save-all flush")?;
        if !reply.contains("Unable to save the game") || reply.contains("Saved the game") {
            o.find(format!("full disk: expected a failed save: {reply}"));
        }
        std::fs::remove_file(&filler).map_err(|e| e.to_string())?;
        let reply = run.rc("save-all flush")?;
        if !reply.contains("Saved the game") {
            o.find(format!("after freeing space: save failed: {reply}"));
        }
        // Keep the full-disk logout and shutdown after the acknowledged retry.
        fill_disk()
    });
    if let Err(e) = save {
        o.find(format!("full disk: save check failed: {e}"));
    }
    if !logged(&run, &["space", "No space", "disk", "write"]) {
        o.find("full disk: saving failed without a warning or error about it");
    }
    if !run.stop() {
        o.find("full disk: the server did not stop");
    }
    check_run(&run, &srv, &before, "full disk", o);
    if filler.exists() {
        std::fs::remove_file(&filler).map_err(|e| e.to_string())?;
    }
    checked_start(
        ctx,
        &srv,
        &dir.join("after.log"),
        &Opts::default(),
        &[],
        "after freeing space",
        o,
    )?;
    Ok(())
}

/// Sets `key=value` in server.properties.
fn set_property(srv: &Path, key: &str, value: &str) -> Result<()> {
    let p = srv.join("server.properties");
    let text = crate::read(&p).unwrap_or_default();
    let mut lines: Vec<String> = text
        .lines()
        .filter(|l| !l.starts_with(&format!("{key}=")))
        .map(str::to_owned)
        .collect();
    lines.push(format!("{key}={value}"));
    crate::write(&p, &(lines.join("\n") + "\n"))
}

fn level_name(ctx: &Ctx, dir: &Path, o: &mut Outcome) -> Result<()> {
    let srv = dir.join("server");
    copy_base(ctx, &srv)?;
    let world_before: Vec<(PathBuf, Option<String>)> = super::files(&srv.join("world"))
        .into_iter()
        .map(|f| {
            let h = super::hash(&srv.join("world").join(&f));
            (f, h)
        })
        .collect();
    set_property(&srv, "level-name", "other")?;
    let mut run = start(ctx, &srv, &dir.join("other.log"), &Opts::default())?;
    expect_start(&run, Start::Must, &[], "level-name=other", o);
    if run.started() {
        run.rc("save-all flush")?;
    }
    run.stop();
    for (f, h) in &world_before {
        if f.ends_with("session.lock") {
            continue;
        }
        if super::hash(&srv.join("world").join(f)) != *h {
            o.find(format!("level-name=other changed world/{}", f.display()));
        }
    }
    set_property(&srv, "level-name", "world")?;
    checked_start(
        ctx,
        &srv,
        &dir.join("back.log"),
        &Opts::default(),
        &[],
        "level-name back",
        o,
    )?;
    Ok(())
}

fn set_profile(srv: &Path, profile: &str) -> Result<()> {
    let p = srv.join("hybrid.toml");
    let text = crate::read(&p)?;
    let out: Vec<String> = text
        .lines()
        .map(|l| {
            if l.starts_with("profile =") || l.starts_with("profile=") {
                format!("profile = \"{profile}\"")
            } else {
                l.to_owned()
            }
        })
        .collect();
    crate::write(&p, &(out.join("\n") + "\n"))
}

fn profile_switch(ctx: &Ctx, dir: &Path, o: &mut Outcome) -> Result<()> {
    let srv = dir.join("server");
    copy_base(ctx, &srv)?;
    for profile in ["vanilla", "spigot", "balanced"] {
        set_profile(&srv, profile)?;
        if !checked_start(
            ctx,
            &srv,
            &dir.join(format!("{profile}.log")),
            &Opts::default(),
            &[],
            &format!("profile {profile}"),
            o,
        )? {
            break;
        }
        let spigot_dirs = srv.join("world_nether").exists();
        if (profile == "spigot") != spigot_dirs {
            o.find(format!(
                "profile {profile}: world_nether/ {} after the start",
                if spigot_dirs { "exists" } else { "is missing" }
            ));
        }
    }
    Ok(())
}

fn layout_switch(ctx: &Ctx, dir: &Path, o: &mut Outcome) -> Result<()> {
    let srv = dir.join("server");
    copy_base(ctx, &srv)?;
    for (i, layout) in ["spigot", "vanilla", "spigot", "vanilla"]
        .into_iter()
        .enumerate()
    {
        let label = format!("layout {layout} ({})", i + 1);
        let before = top(&srv);
        let mut run = start(
            ctx,
            &srv,
            &dir.join(format!("{i}-{layout}.log")),
            &env(&[("HYBRID_STORAGE__LAYOUT", layout)]),
        )?;
        expect_start(&run, Start::Must, &[], &label, o);
        if !run.started() {
            run.stop();
            break;
        }
        check_data(ctx, &mut run, &ctx.seed, &[], &label, o)?;
        run.rc("save-all flush")?;
        if layout == "vanilla" {
            check_run(&run, &srv, &before, &label, o);
        }
        run.stop();
        let spigot_dirs = srv.join("world_nether").exists();
        if (layout == "spigot") != spigot_dirs {
            o.find(format!(
                "{label}: world_nether/ {} after the start",
                if spigot_dirs { "exists" } else { "is missing" }
            ));
        }
    }
    Ok(())
}

fn format_switch(ctx: &Ctx, dir: &Path, o: &mut Outcome) -> Result<()> {
    let srv = dir.join("server");
    copy_base(ctx, &srv)?;
    for (format, ext) in [("anvil", ".mca"), ("hybrid", ".vwr")] {
        let label = format!("world-format {format} with convert-world");
        let opts = env(&[
            ("HYBRID_STORAGE__WORLD_FORMAT", format),
            ("HYBRID_STORAGE__CONVERT_WORLD", "true"),
        ]);
        if !checked_start(
            ctx,
            &srv,
            &dir.join(format!("{format}.log")),
            &opts,
            &[],
            &label,
            o,
        )? {
            break;
        }
        let region = srv.join("world/dimensions/minecraft/overworld/region");
        let has = std::fs::read_dir(&region).is_ok_and(|rd| {
            rd.flatten()
                .any(|e| e.file_name().to_string_lossy().ends_with(ext))
        });
        if !has {
            o.find(format!("{label}: no {ext} files after the conversion"));
        }
    }
    // Without convert-world the world keeps its format.
    let opts = env(&[("HYBRID_STORAGE__WORLD_FORMAT", "anvil")]);
    checked_start(
        ctx,
        &srv,
        &dir.join("anvil-no-convert.log"),
        &opts,
        &[],
        "world-format anvil without convert-world",
        o,
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Vanilla and Paper

#[derive(Clone, Copy, PartialEq, Eq)]
enum Java {
    Vanilla,
    Paper,
}

fn java_bin(ctx: &Ctx) -> PathBuf {
    ctx.java_home
        .as_ref()
        .map_or_else(|| PathBuf::from("java"), |h| h.join("bin/java"))
}

/// Starts Vanilla or Paper in `srv` (its server.properties is written for the run).
fn start_java(ctx: &Ctx, kind: Java, srv: &Path, log: &Path) -> Result<Run> {
    std::fs::create_dir_all(srv).map_err(|e| e.to_string())?;
    let (p, rp) = (free_port()?, free_port()?);
    for (k, v) in [
        ("online-mode", "false".to_owned()),
        ("server-ip", "127.0.0.1".to_owned()),
        ("server-port", p.to_string()),
        ("enable-rcon", "true".to_owned()),
        ("rcon.port", rp.to_string()),
        ("rcon.password", super::PASSWORD.to_owned()),
        ("view-distance", "4".to_owned()),
        ("simulation-distance", "4".to_owned()),
        ("level-seed", "713".to_owned()),
        ("spawn-protection", "0".to_owned()),
        ("white-list", "false".to_owned()),
    ] {
        set_property(srv, k, &v)?;
    }
    crate::write(&srv.join("eula.txt"), "eula=true\n")?;
    let key = crate::golden::Key::current(&ctx.root)?;
    let mut cmd = Command::new(java_bin(ctx));
    clean_env(&mut cmd);
    match kind {
        Java::Vanilla => {
            let work = crate::golden::vanilla_work(&ctx.root, &key)?;
            cmd.arg(format!("-DbundlerRepoDir={}", work.display()))
                .args(["-Xmx2G", "-jar"])
                .arg(work.join("server.jar"))
                .arg("--nogui");
        }
        Java::Paper => {
            let cache = hybrid_datagen::cache::cache_root(&ctx.root).join("roundtrip");
            std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
            let jar = crate::roundtrip::paper_jar(&cache, &key.minecraft)?;
            for d in ["libraries", "versions", "cache"] {
                let shared = cache.join("paper-base").join(d);
                std::fs::create_dir_all(&shared).map_err(|e| e.to_string())?;
                link(&shared, &srv.join(d))?;
            }
            cmd.args(["-Xmx2G", "-jar"]).arg(jar).arg("--nogui");
        }
    }
    launch(cmd, srv, log, p, rp)
}

/// Checks a Java server's world: markers and the player's diamonds.
fn check_java(ctx: &Ctx, run: &mut Run, label: &str, o: &mut Outcome) -> Result<()> {
    let seed = super::seed(run)?;
    check_data(ctx, run, &seed, &[Data::Skip], label, o)
}

/// Copies the world folders (`world*`) of `from` into `to`.
fn copy_worlds(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(from)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.starts_with("world") && e.path().is_dir() {
            copy_tree(&e.path(), &to.join(&n))?;
        }
    }
    let _ = std::fs::remove_file(to.join("world/session.lock"));
    Ok(())
}

fn java_round(
    ctx: &Ctx,
    kind: Java,
    srv: &Path,
    log: &Path,
    label: &str,
    o: &mut Outcome,
) -> Result<()> {
    let mut run = start_java(ctx, kind, srv, log)?;
    if !run.started() {
        o.find(format!("{label}: the server did not start"));
        return Ok(());
    }
    check_java(ctx, &mut run, label, o)?;
    run.rc("save-all flush")?;
    run.stop();
    Ok(())
}

fn to_vanilla(ctx: &Ctx, dir: &Path, o: &mut Outcome) -> Result<()> {
    let v = dir.join("vanilla");
    copy_worlds(&ctx.base, &v)?;
    let hint = v.join("world").join(HINT_FILE);
    if !hint.is_file() {
        o.find(format!(
            "the own-format world has no {HINT_FILE} that names `hybrid export`"
        ));
    }
    java_round(
        ctx,
        Java::Vanilla,
        &v,
        &dir.join("vanilla.log"),
        "Vanilla on the copied world",
        o,
    )?;
    if hint.is_file() {
        o.note(format!(
            "{HINT_FILE} is in the world folder and Vanilla left it alone"
        ));
    }
    Ok(())
}

/// The note Hybrid keeps in the folder of an own-format world (#723).
const HINT_FILE: &str = "README-HYBRID.txt";

fn to_vanilla_export(ctx: &Ctx, dir: &Path, o: &mut Outcome) -> Result<()> {
    let srv = dir.join("server");
    copy_base(ctx, &srv)?;
    let v = dir.join("vanilla");
    std::fs::create_dir_all(&v).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(&ctx.hybrid);
    clean_env(&mut cmd);
    let out = cmd
        .current_dir(&srv)
        .env("HYBRID_EULA", "true")
        .arg("export")
        .arg(&v)
        .output()
        .map_err(|e| format!("hybrid export: {e}"))?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    crate::write(&dir.join("export.log"), &text)?;
    if !out.status.success() {
        o.find(format!("hybrid export failed: {}", out.status));
        return Ok(());
    }
    if v.join("world").join(HINT_FILE).exists() {
        o.find(format!("the exported Anvil copy has {HINT_FILE}"));
    }
    java_round(
        ctx,
        Java::Vanilla,
        &v,
        &dir.join("vanilla.log"),
        "Vanilla on the exported world",
        o,
    )
}

/// A world made by a Java server: markers placed, the player through all dimensions.
fn java_world(ctx: &Ctx, kind: Java, srv: &Path, log: &Path) -> Result<String> {
    let mut run = start_java(ctx, kind, srv, log)?;
    if !run.started() {
        return Err(format!(
            "the Java server did not start; see {}",
            log.display()
        ));
    }
    let seed = with_player(ctx, &mut run, seed_world);
    let seed = match seed {
        Ok(s) => s,
        Err(e) => {
            run.kill();
            return Err(e);
        }
    };
    run.rc("save-all flush")?;
    run.stop();
    Ok(seed)
}

fn from_vanilla(ctx: &Ctx, dir: &Path, o: &mut Outcome) -> Result<()> {
    let v = dir.join("vanilla");
    let seed = java_world(ctx, Java::Vanilla, &v, &dir.join("vanilla.log"))?;
    let srv = dir.join("server");
    copy_worlds(&v, &srv)?;
    hybrid_round(ctx, &srv, dir, &seed, "Hybrid on the Vanilla world", o)?;
    let back = dir.join("vanilla-back");
    copy_worlds(&srv, &back)?;
    java_round(
        ctx,
        Java::Vanilla,
        &back,
        &dir.join("vanilla-back.log"),
        "Vanilla on the world back",
        o,
    )
}

fn from_paper(ctx: &Ctx, dir: &Path, o: &mut Outcome) -> Result<()> {
    let p = dir.join("paper");
    let seed = java_world(ctx, Java::Paper, &p, &dir.join("paper.log"))?;
    // The whole server folder, as an owner moving from Paper would copy it.
    let srv = dir.join("server");
    std::fs::create_dir_all(&srv).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(&p).map_err(|e| e.to_string())?.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if matches!(n.as_str(), "libraries" | "versions" | "cache" | "logs") {
            continue;
        }
        copy_tree(&e.path(), &srv.join(&n))?;
    }
    let _ = std::fs::remove_file(srv.join("world/session.lock"));
    hybrid_round(ctx, &srv, dir, &seed, "Hybrid on the Paper folder", o)?;
    let back = dir.join("paper-back");
    copy_worlds(&srv, &back)?;
    java_round(
        ctx,
        Java::Paper,
        &back,
        &dir.join("paper-back.log"),
        "Paper on the world back",
        o,
    )
}

/// Hybrid on a world another server made (no plugin), started twice.
fn hybrid_round(
    ctx: &Ctx,
    srv: &Path,
    dir: &Path,
    seed: &str,
    label: &str,
    o: &mut Outcome,
) -> Result<()> {
    for i in 1..=2 {
        let label = format!("{label} ({i}. start)");
        let before = top(srv);
        let mut run = start(
            ctx,
            srv,
            &dir.join(format!("hybrid{i}.log")),
            &Opts::default(),
        )?;
        expect_start(&run, Start::Must, &[], &label, o);
        if run.started() {
            check_data(ctx, &mut run, seed, &[Data::Skip], &label, o)?;
            run.rc("save-all flush")?;
        }
        check_run(&run, srv, &before, &label, o);
        run.stop();
    }
    Ok(())
}
