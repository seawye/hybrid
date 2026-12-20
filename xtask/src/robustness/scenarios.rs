//! The scenarios of `cargo xtask robustness`: an action on a copy of the base folder and what
//! the server must do afterwards.

use std::path::{Path, PathBuf};

use super::{
    Ctx, Opts, Outcome, check_data, check_run, copy_base, expect_start, hash, kept_somewhere,
    logged, start, top, unlock_tree,
};
use crate::Result;

/// Data a check looks at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Data {
    Overworld,
    /// A damaged spawn region must stay unloaded until restored.
    BlockedSpawn,
    Nether,
    End,
    Player,
    Seed,
    Plugin,
    /// Not a Hybrid server with the base's plugin: no plugin check.
    Skip,
}

/// Whether the server must start.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Start {
    /// It must start.
    Must,
    /// It must refuse, with an error naming the problem.
    Refuse,
    /// Starting and refusing with a clear error are both right.
    Either,
}

type Runner = Box<dyn Fn(&Ctx, &Path, &mut Outcome) -> Result<()> + Send + Sync>;

/// One scenario.
pub(crate) struct Scenario {
    pub name: &'static str,
    pub group: &'static str,
    pub what: &'static str,
    pub run: Runner,
}

/// What an edit scenario expects.
#[derive(Clone, Copy)]
struct Expect {
    start: Start,
    /// Data the action removed: its absence is no finding.
    lost: &'static [Data],
    /// A WARN/ERROR line must name one of these.
    log: &'static [&'static str],
    env: &'static [(&'static str, &'static str)],
    no_eula_env: bool,
    /// What the owner does before the second start (e.g. give permissions back).
    fix: Option<fn(&Path) -> Result<()>>,
}

const OK: Expect = Expect {
    start: Start::Must,
    lost: &[],
    log: &[],
    env: &[],
    no_eula_env: false,
    fix: None,
};

/// The action: changes the server folder, returns the files it damaged (relative paths).
type Action = fn(&Path) -> Result<Vec<PathBuf>>;

const OW_REGION: &str = "world/dimensions/minecraft/overworld/region";
const NETHER: &str = "world/dimensions/minecraft/the_nether";
const LEVEL: &str = "world/level.dat";
const LEVEL_OLD: &str = "world/level.dat_old";

fn edit(
    name: &'static str,
    group: &'static str,
    what: &'static str,
    action: Action,
    e: Expect,
) -> Scenario {
    Scenario {
        name,
        group,
        what,
        run: Box::new(move |ctx, dir, o| run_edit(ctx, dir, o, action, e)),
    }
}

/// Copies the base, applies the action, starts twice and checks.
fn run_edit(ctx: &Ctx, dir: &Path, o: &mut Outcome, action: Action, e: Expect) -> Result<()> {
    let srv = dir.join("server");
    copy_base(ctx, &srv)?;
    let recovery = if e.lost.contains(&Data::BlockedSpawn) {
        let player = srv.join(player_file(&srv)?);
        let original = hash(&player).ok_or("cannot hash the original player data")?;
        Some((marker_region(&srv)?, player, original))
    } else {
        None
    };
    let damaged = action(&srv)?;
    let hashes: Vec<(PathBuf, String)> = damaged
        .iter()
        .filter_map(|p| hash(&srv.join(p)).map(|h| (p.clone(), h)))
        .collect();
    let before = top(&srv);
    let opts = Opts {
        env: e
            .env
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        no_eula_env: e.no_eula_env,
    };
    let result = (|| -> Result<()> {
        let mut run = start(ctx, &srv, &dir.join("run1.log"), &opts)?;
        let label = "1st start";
        expect_start(&run, e.start, e.log, label, o);
        let started = run.started();
        if started {
            check_data(ctx, &mut run, &ctx.seed, e.lost, label, o)?;
            run.rc("save-all flush")?;
        }
        if !run.stop() {
            o.find(format!("{label}: the server did not stop"));
        }
        if started && !logged(&run, e.log) {
            o.find(format!(
                "{label}: no warning or error names {}",
                e.log.join("/")
            ));
        }
        check_run(&run, &srv, &before, label, o);
        check_kept(&srv, &hashes, label, o);
        if let Some((_, player, original)) = &recovery
            && hash(player).as_ref() != Some(original)
        {
            o.find(format!("{label}: failed join changed player data"));
        }
        if let Some(fix) = e.fix {
            fix(&srv)?;
        } else if !started {
            return Ok(());
        }
        let mut run = start(ctx, &srv, &dir.join("run2.log"), &opts)?;
        let label = "2nd start";
        expect_start(&run, Start::Must, &[], label, o);
        if run.started() {
            check_data(ctx, &mut run, &ctx.seed, e.lost, label, o)?;
        }
        if !run.stop() {
            o.find(format!("{label}: the server did not stop"));
        }
        check_run(&run, &srv, &before, label, o);
        check_kept(&srv, &hashes, label, o);
        if let Some((region, player, original)) = recovery {
            if hash(&player).as_ref() != Some(&original) {
                o.find(format!("{label}: failed join changed player data"));
            }
            // Restore only the terrain. The player's inventory must survive both failed joins.
            std::fs::copy(ctx.base.join(&region), srv.join(&region))
                .map_err(|e| format!("restore {region}: {e}"))?;
            super::special::checked_start(
                ctx,
                &srv,
                &dir.join("restored.log"),
                &opts,
                &[],
                "restored",
                o,
            )?;
        }
        Ok(())
    })();
    unlock_tree(&srv);
    result
}

/// A damaged file must either stay as it is or have a copy somewhere in the folder.
fn check_kept(srv: &Path, hashes: &[(PathBuf, String)], label: &str, o: &mut Outcome) {
    for (p, h) in hashes {
        if hash(&srv.join(p)).as_deref() == Some(h.as_str()) {
            continue;
        }
        if kept_somewhere(srv, h) {
            if label == "1st start" {
                o.note(format!(
                    "{} was replaced; a copy of the damaged file is kept",
                    p.display()
                ));
            }
        } else {
            o.find(format!(
                "{label}: the damaged {} was replaced or removed without keeping a copy",
                p.display()
            ));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Actions

fn must_exist(srv: &Path, rel: &str) -> Result<PathBuf> {
    let p = srv.join(rel);
    if p.symlink_metadata().is_err() {
        return Err(format!("the base has no {rel}"));
    }
    Ok(p)
}

fn del(srv: &Path, rel: &str) -> Result<Vec<PathBuf>> {
    let p = must_exist(srv, rel)?;
    if p.is_dir() {
        std::fs::remove_dir_all(&p)
    } else {
        std::fs::remove_file(&p)
    }
    .map_err(|e| format!("{rel}: {e}"))?;
    Ok(Vec::new())
}

fn write_damaged(srv: &Path, rel: &str, bytes: &[u8]) -> Result<Vec<PathBuf>> {
    let p = must_exist(srv, rel)?;
    std::fs::write(&p, bytes).map_err(|e| format!("{rel}: {e}"))?;
    Ok(vec![PathBuf::from(rel)])
}

fn truncate(srv: &Path, rel: &str) -> Result<Vec<PathBuf>> {
    let p = must_exist(srv, rel)?;
    let bytes = std::fs::read(&p).map_err(|e| format!("{rel}: {e}"))?;
    write_damaged(srv, rel, &bytes[..bytes.len() / 2])
}

/// Deterministic garbage.
fn garbage(len: usize) -> Vec<u8> {
    let mut x: u32 = 0x7130_2026;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x.to_le_bytes()[0]
        })
        .collect()
}

fn garble(srv: &Path, rel: &str) -> Result<Vec<PathBuf>> {
    let p = must_exist(srv, rel)?;
    let len = std::fs::metadata(&p).map_err(|e| e.to_string())?.len();
    write_damaged(
        srv,
        rel,
        &garbage(usize::try_from(len).unwrap_or(4096).max(64)),
    )
}

fn append_text(srv: &Path, rel: &str, text: &str) -> Result<Vec<PathBuf>> {
    let p = must_exist(srv, rel)?;
    let mut s = std::fs::read_to_string(&p).map_err(|e| format!("{rel}: {e}"))?;
    s.push_str(text);
    write_damaged(srv, rel, s.as_bytes())
}

fn chmod(srv: &Path, rel: &str, mode: u32) -> Result<Vec<PathBuf>> {
    let p = must_exist(srv, rel)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode))
            .map_err(|e| format!("{rel}: {e}"))?;
    }
    #[cfg(not(unix))]
    let _ = (p, mode);
    Ok(Vec::new())
}

pub(crate) fn player_file(srv: &Path) -> Result<String> {
    let dir = srv.join("world/players/data");
    std::fs::read_dir(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| Path::new(n).extension().is_some_and(|e| e == "dat"))
        .map(|n| format!("world/players/data/{n}"))
        .ok_or_else(|| "the base has no player file".into())
}

/// The overworld file holding chunk 0, 0 (the marker).
fn marker_region(srv: &Path) -> Result<String> {
    let dir = srv.join(OW_REGION);
    std::fs::read_dir(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n.starts_with("r.0.0."))
        .map(|n| format!("{OW_REGION}/{n}"))
        .ok_or_else(|| "the base has no region file r.0.0".into())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "a fix step: the type of every step returns a Result"
)]
fn fix_perms(srv: &Path) -> Result<()> {
    unlock_tree(srv);
    Ok(())
}

fn fix_eula(srv: &Path) -> Result<()> {
    crate::write(&srv.join("eula.txt"), "eula=true\n")
}

// ---------------------------------------------------------------------------------------------
// The list

#[allow(
    clippy::too_many_lines,
    reason = "the scenario table: one entry per scenario"
)]
pub(crate) fn all() -> Vec<Scenario> {
    let starts_logged = |log: &'static [&'static str]| Expect { log, ..OK };
    let mut v = vec![
        // Config files deleted.
        edit(
            "del-hybrid-toml",
            "config",
            "delete hybrid.toml",
            |s| del(s, "hybrid.toml"),
            OK,
        ),
        edit(
            "del-server-properties",
            "config",
            "delete server.properties",
            |s| del(s, "server.properties"),
            OK,
        ),
        edit(
            "del-ops",
            "config",
            "delete ops.json",
            |s| del(s, "ops.json"),
            OK,
        ),
        edit(
            "del-whitelist",
            "config",
            "delete whitelist.json",
            |s| del(s, "whitelist.json"),
            OK,
        ),
        edit(
            "del-banned-players",
            "config",
            "delete banned-players.json",
            |s| del(s, "banned-players.json"),
            OK,
        ),
        edit(
            "del-banned-ips",
            "config",
            "delete banned-ips.json",
            |s| del(s, "banned-ips.json"),
            OK,
        ),
        edit(
            "del-usercache",
            "config",
            "delete usercache.json",
            |s| del(s, "usercache.json"),
            OK,
        ),
        edit(
            "del-bukkit-yml",
            "config",
            "delete bukkit.yml",
            |s| del(s, "bukkit.yml"),
            OK,
        ),
        edit(
            "del-commands-yml",
            "config",
            "delete commands.yml",
            |s| del(s, "commands.yml"),
            OK,
        ),
        edit(
            "del-layer-config",
            "config",
            "delete the Open Bukkit Layer's config.toml",
            |s| del(s, "plugins/openbukkit/config.toml"),
            OK,
        ),
        edit(
            "del-eula",
            "config",
            "delete eula.txt (EULA not accepted through the environment)",
            |s| del(s, "eula.txt"),
            Expect {
                start: Start::Refuse,
                log: &["eula", "EULA"],
                no_eula_env: true,
                fix: Some(fix_eula),
                ..OK
            },
        ),
        edit(
            "del-layer",
            "folders",
            "delete plugins/openbukkit (the Open Bukkit Layer)",
            |s| del(s, "plugins/openbukkit"),
            OK,
        ),
        edit(
            "del-cache",
            "folders",
            "delete cache/",
            |s| del(s, "cache"),
            OK,
        ),
        edit(
            "del-logs",
            "folders",
            "delete logs/",
            |s| del(s, "logs"),
            OK,
        ),
        edit(
            "del-plugins",
            "folders",
            "delete plugins/ (all plugins)",
            |s| del(s, "plugins"),
            Expect {
                lost: &[Data::Plugin],
                ..OK
            },
        ),
        // World parts deleted.
        edit(
            "del-level-dat",
            "world",
            "delete level.dat (level.dat_old present)",
            |s| del(s, LEVEL),
            starts_logged(&["level.dat"]),
        ),
        edit(
            "del-level-dat-both",
            "world",
            "delete level.dat and level.dat_old",
            |s| {
                del(s, LEVEL)?;
                del(s, LEVEL_OLD)
            },
            Expect {
                start: Start::Either,
                lost: &[Data::Seed],
                log: &["level.dat"],
                ..OK
            },
        ),
        edit(
            "del-playerdata",
            "world",
            "delete the player files (world/players/)",
            |s| del(s, "world/players"),
            Expect {
                lost: &[Data::Player],
                ..OK
            },
        ),
        edit(
            "del-region-file",
            "world",
            "delete the overworld region file of the spawn area",
            |s| del(s, &marker_region(s)?),
            Expect {
                lost: &[Data::BlockedSpawn],
                ..OK
            },
        ),
        edit(
            "del-nether",
            "world",
            "delete the Nether's folder",
            |s| del(s, NETHER),
            Expect {
                lost: &[Data::Nether],
                ..OK
            },
        ),
        edit(
            "del-world-data",
            "world",
            "delete world/data/ (saved data, world generation settings)",
            |s| del(s, "world/data"),
            Expect {
                lost: &[Data::Seed],
                log: &["world_gen_settings"],
                ..OK
            },
        ),
        edit(
            "del-hybrid-dir",
            "world",
            "delete world/hybrid/ (own-format metadata)",
            |s| del(s, "world/hybrid"),
            OK,
        ),
        edit(
            "del-session-lock",
            "world",
            "delete world/session.lock",
            |s| del(s, "world/session.lock"),
            OK,
        ),
        edit(
            "del-world",
            "world",
            "delete the whole world folder",
            |s| del(s, "world"),
            Expect {
                lost: &[
                    Data::Overworld,
                    Data::Nether,
                    Data::End,
                    Data::Player,
                    Data::Seed,
                ],
                ..OK
            },
        ),
        edit(
            "leftover-tmp",
            "world",
            "leftover *.tmp files (hybrid.toml.tmp, level.dat.tmp, ...)",
            |s| {
                for f in [
                    "hybrid.toml.tmp",
                    "server.properties.tmp",
                    "world/level.dat.tmp",
                    "ops.json.tmp",
                ] {
                    std::fs::write(s.join(f), garbage(300)).map_err(|e| format!("{f}: {e}"))?;
                }
                let p = player_file(s)?;
                std::fs::write(s.join(format!("{p}.tmp")), garbage(300))
                    .map_err(|e| e.to_string())?;
                Ok(Vec::new())
            },
            OK,
        ),
        // Damaged files.
        edit(
            "trunc-level-dat",
            "corrupt",
            "truncate level.dat",
            |s| truncate(s, LEVEL),
            starts_logged(&["level.dat"]),
        ),
        edit(
            "garbage-level-dat",
            "corrupt",
            "overwrite level.dat with garbage",
            |s| garble(s, LEVEL),
            starts_logged(&["level.dat"]),
        ),
        edit(
            "garbage-level-dat-both",
            "corrupt",
            "garbage in level.dat and level.dat_old",
            |s| {
                let mut d = garble(s, LEVEL)?;
                d.extend(garble(s, LEVEL_OLD)?);
                Ok(d)
            },
            Expect {
                start: Start::Either,
                lost: &[Data::Seed],
                log: &["level.dat"],
                ..OK
            },
        ),
        edit(
            "trunc-region",
            "corrupt",
            "truncate the overworld region file of the spawn area",
            |s| truncate(s, &marker_region(s)?),
            Expect {
                lost: &[Data::BlockedSpawn],
                log: &["r.0.0", "region", "chunk"],
                ..OK
            },
        ),
        edit(
            "garbage-region",
            "corrupt",
            "overwrite the overworld region file of the spawn area with garbage",
            |s| garble(s, &marker_region(s)?),
            Expect {
                lost: &[Data::BlockedSpawn],
                log: &["r.0.0", "region", "chunk"],
                ..OK
            },
        ),
        edit(
            "garbage-playerdata",
            "corrupt",
            "overwrite the player's file with garbage",
            |s| garble(s, &player_file(s)?),
            Expect {
                log: &["players", ".dat"],
                ..OK
            },
        ),
        edit(
            "invalid-toml",
            "corrupt",
            "hybrid.toml is no valid TOML",
            |s| append_text(s, "hybrid.toml", "\nthis is [[ not toml\n"),
            Expect {
                start: Start::Either,
                log: &["hybrid.toml"],
                ..OK
            },
        ),
        edit(
            "wrong-type-toml",
            "corrupt",
            "hybrid.toml: a value of the wrong type",
            |s| {
                let p = s.join("hybrid.toml");
                let text = crate::read(&p)?;
                let text = text.replacen(
                    "[performance.autosave]\n",
                    "[performance.autosave]\ninterval = \"often\"\n",
                    1,
                );
                write_damaged(s, "hybrid.toml", text.as_bytes())
            },
            Expect {
                start: Start::Either,
                log: &["interval"],
                ..OK
            },
        ),
        edit(
            "unknown-key-toml",
            "corrupt",
            "hybrid.toml: an unknown key",
            |s| append_text(s, "hybrid.toml", "\nrobustness-unknown-key = 1\n"),
            starts_logged(&["robustness-unknown-key"]),
        ),
        edit(
            "garbage-properties",
            "corrupt",
            "server.properties full of garbage",
            |s| garble(s, "server.properties"),
            OK,
        ),
        edit(
            "wrong-type-properties",
            "corrupt",
            "server.properties: values of the wrong type",
            |s| {
                append_text(
                    s,
                    "server.properties",
                    "\nmax-players=many\nview-distance=-3\ndifficulty=impossible\n",
                )
            },
            OK,
        ),
        edit(
            "invalid-ops",
            "corrupt",
            "ops.json is no valid JSON",
            |s| write_damaged(s, "ops.json", b"[{\"uuid\": \"x\","),
            starts_logged(&["ops.json"]),
        ),
        edit(
            "invalid-whitelist",
            "corrupt",
            "whitelist.json is no valid JSON",
            |s| write_damaged(s, "whitelist.json", b"{not json"),
            starts_logged(&["whitelist.json"]),
        ),
        edit(
            "invalid-bans",
            "corrupt",
            "banned-players.json is no valid JSON",
            |s| write_damaged(s, "banned-players.json", b"]["),
            starts_logged(&["banned-players.json"]),
        ),
        edit(
            "invalid-usercache",
            "corrupt",
            "usercache.json is no valid JSON",
            |s| write_damaged(s, "usercache.json", b"\x00\x01garbage"),
            OK,
        ),
        edit(
            "invalid-bukkit-yml",
            "corrupt",
            "bukkit.yml is no valid YAML",
            |s| append_text(s, "bukkit.yml", "\n  : : [ broken\n\t- yaml\n"),
            starts_logged(&["bukkit.yml"]),
        ),
        edit(
            "invalid-layer-config",
            "corrupt",
            "the Open Bukkit Layer's config.toml is no valid TOML",
            |s| append_text(s, "plugins/openbukkit/config.toml", "\n= broken [[\n"),
            starts_logged(&["config.toml"]),
        ),
        edit(
            "eula-false",
            "corrupt",
            "eula.txt says eula=false",
            |s| write_damaged(s, "eula.txt", b"eula=false\n").map(|_| Vec::new()),
            Expect {
                start: Start::Refuse,
                log: &["eula", "EULA"],
                no_eula_env: true,
                fix: Some(fix_eula),
                ..OK
            },
        ),
        // Permissions.
        edit(
            "ro-hybrid-toml",
            "readonly",
            "hybrid.toml read-only",
            |s| chmod(s, "hybrid.toml", 0o444),
            OK,
        ),
        edit(
            "ro-server-properties",
            "readonly",
            "server.properties read-only",
            |s| chmod(s, "server.properties", 0o444),
            OK,
        ),
        edit(
            "ro-level-dat",
            "readonly",
            "level.dat read-only",
            |s| chmod(s, LEVEL, 0o444),
            OK,
        ),
        edit(
            "ro-region-dir",
            "readonly",
            "the overworld region folder read-only",
            |s| chmod(s, OW_REGION, 0o555),
            Expect {
                start: Start::Either,
                fix: Some(fix_perms),
                ..OK
            },
        ),
        edit(
            "ro-world-dir",
            "readonly",
            "the world folder read-only",
            |s| chmod(s, "world", 0o555),
            Expect {
                start: Start::Either,
                log: &["world", "Permission", "denied", "read-only"],
                fix: Some(fix_perms),
                ..OK
            },
        ),
        edit(
            "ro-server-dir",
            "readonly",
            "the server folder read-only",
            |s| chmod(s, ".", 0o555),
            Expect {
                start: Start::Either,
                fix: Some(fix_perms),
                ..OK
            },
        ),
        edit(
            "unreadable-level-dat",
            "readonly",
            "level.dat not readable",
            |s| chmod(s, LEVEL, 0o000),
            Expect {
                start: Start::Either,
                log: &["level.dat"],
                fix: Some(fix_perms),
                ..OK
            },
        ),
    ];
    v.extend(super::special::all());
    v
}
