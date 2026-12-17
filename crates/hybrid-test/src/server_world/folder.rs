//! Installing a scenario's server folder: its settings, its data pack and the saved data of a
//! recorded level.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::VIEW_DISTANCE;
use crate::scenario::WorldSpec;

/// Copies the scenario data pack `name` into the world's `datapacks/` folder; returns the flat
/// layers of its dimensions.
pub(super) fn install_datapack(
    world_dir: &Path,
    name: &str,
) -> Result<super::PackDimensions, String> {
    fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            let target = to.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy(&entry.path(), &target)?;
            } else {
                std::fs::copy(entry.path(), target)?;
            }
        }
        Ok(())
    }
    let source = crate::golden::crate_dir().join("datapacks").join(name);
    copy(&source, &world_dir.join("datapacks").join(name))
        .map_err(|e| format!("data pack {}: {e}", source.display()))?;
    let mut dimensions = Vec::new();
    let data = source.join("data");
    for namespace in std::fs::read_dir(&data).map_err(|e| e.to_string())? {
        let namespace = namespace.map_err(|e| e.to_string())?;
        let Ok(files) = std::fs::read_dir(namespace.path().join("dimension")) else {
            continue;
        };
        for file in files {
            let path = file.map_err(|e| e.to_string())?.path();
            let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            let layers = json
                .pointer("/generator/settings/layers")
                .and_then(serde_json::Value::as_array)
                .ok_or_else(|| format!("{}: only flat dimensions are supported", path.display()))?
                .iter()
                .map(|l| {
                    let block = l.get("block").and_then(serde_json::Value::as_str);
                    let height = l.get("height").and_then(serde_json::Value::as_u64);
                    match (block, height.and_then(|h| u32::try_from(h).ok())) {
                        (Some(b), Some(h)) => Ok((b.to_owned(), h)),
                        _ => Err(format!("{}: invalid layer {l}", path.display())),
                    }
                })
                .collect::<Result<Vec<_>, String>>()?;
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or("invalid dimension file name")?;
            dimensions.push((
                format!("{}:{stem}", namespace.file_name().to_string_lossy()),
                layers,
            ));
        }
    }
    Ok(dimensions)
}

/// The saved data of a world that command logic keeps (`world.level`, #352): the scoreboard,
/// the custom boss bars, the game rules, the scheduled functions and the command storage of
/// every namespace.
const LEVEL_DATA: &[&str] = &[
    "scoreboard.dat",
    "custom_boss_events.dat",
    "game_rules.dat",
    "scheduled_events.dat",
];

/// Copies the data packs and the saved data of command logic of the world folder `level`
/// into the scenario world `world_dir` (`world.level`, `ScenarioRecorder.installLevel`).
pub(super) fn install_level(level: &Path, world_dir: &Path) -> Result<(), String> {
    fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
        if from.is_dir() {
            std::fs::create_dir_all(to)?;
            for entry in std::fs::read_dir(from)? {
                let entry = entry?;
                copy(&entry.path(), &to.join(entry.file_name()))?;
            }
        } else {
            std::fs::copy(from, to)?;
        }
        Ok(())
    }
    let io = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let packs = level.join("datapacks");
    if packs.is_dir() {
        copy(&packs, &world_dir.join("datapacks")).map_err(|e| io(&packs, e))?;
    }
    let Ok(namespaces) = std::fs::read_dir(level.join("data")) else {
        return Ok(());
    };
    for namespace in namespaces.flatten() {
        let name = namespace.file_name();
        let target = world_dir.join("data").join(&name);
        let files: Vec<&str> = if name == "minecraft" {
            LEVEL_DATA
                .iter()
                .copied()
                .chain(["command_storage.dat"])
                .collect()
        } else {
            vec!["command_storage.dat"]
        };
        for file in files {
            let from = namespace.path().join(file);
            if from.is_file() {
                std::fs::create_dir_all(&target).map_err(|e| io(&target, e))?;
                std::fs::copy(&from, target.join(file)).map_err(|e| io(&from, e))?;
            }
        }
    }
    Ok(())
}

/// Copies the saved data (`data/`: the dragon fight, the border...) of the recorded
/// dimensions of `spec` (`world.snapshot` and `world.dimensions`) into their folders in the
/// scenario world `world_dir`, like `ScenarioRecorder`, without their chunk tickets
/// ([`copy_snapshot_data`]).
pub(super) fn install_snapshot_data(spec: &WorldSpec, world_dir: &Path) -> Result<(), String> {
    let snapshots = spec
        .snapshot
        .iter()
        .map(|dir| (super::OVERWORLD, dir))
        .chain(
            spec.snapshot_dimensions
                .iter()
                .map(|(d, dir)| (d.as_str(), dir)),
        );
    for (dimension, dir) in snapshots {
        let data = dir.join("data");
        if data.is_dir() {
            let target = hybrid_storage::dimension_dir(world_dir, dimension).join("data");
            copy_snapshot_data(&data, &target).map_err(|e| format!("{}: {e}", data.display()))?;
        }
    }
    Ok(())
}

/// The saved chunk tickets of a dimension, relative to its `data/` folder.
const CHUNK_TICKETS: &str = "minecraft/chunk_tickets.dat";

/// Copies a snapshot's `data/` folder `from` to `to`, all but its chunk tickets: a scenario's
/// forced chunks are its own (`world.forced`, `force` and `unforce`), and the tickets a snapshot
/// was saved with (the `/forceload` of a parity world's preparation) would make Vanilla tick
/// chunks the scenario does not hold (`ScenarioRecorder.copySnapshotData` leaves them out too).
fn copy_snapshot_data(from: &Path, to: &Path) -> std::io::Result<()> {
    fn copy(from: &Path, to: &Path, rel: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let rel = rel.join(entry.file_name());
            if kind.is_dir() {
                copy(&entry.path(), &to.join(entry.file_name()), &rel)?;
            } else if kind.is_file() && rel != Path::new(CHUNK_TICKETS) {
                std::fs::copy(entry.path(), to.join(entry.file_name()))?;
            }
        }
        Ok(())
    }
    copy(from, to, Path::new(""))
}

/// A fresh server directory for `spec`: EULA, `hybrid.toml`, `server.properties` and the
/// Vanilla cache.
pub(super) fn server_dir(spec: &WorldSpec) -> Result<PathBuf, String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "hybrid-dimensions-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let io = |e: std::io::Error| e.to_string();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").map_err(io)?;
    // Scenarios run the `vanilla` profile, not the default, unless they name another (the
    // fluid fuzzer's profile runs, #372); the harness steps the dimensions one after
    // another in every profile. A snapshot's chunks are Anvil records.
    let mut toml = format!("profile = \"{}\"\n", spec.profile);
    if spec.snapshot.is_some() {
        toml.push_str("\n[storage]\nworld-format = \"anvil\"\n");
    }
    if spec.profile != "vanilla" {
        toml.push_str("\n[performance.tick]\nparallel-dimensions = false\n");
    }
    toml.push_str(&spec.config);
    if spec.client_packets {
        // The clients compare their packets with Vanilla's: the server's own commands that
        // every player may run (Paper's `plugins` and `pl`, `hybrid` and `soul`) stay out
        // of their command tree.
        toml.push_str("\n[commands]\nblocked = [\"plugins\", \"pl\", \"hybrid\"]\n");
    }
    std::fs::write(dir.join("hybrid.toml"), toml).map_err(io)?;
    // A recorded server with operators (`server.operators`) protects its spawn even when none
    // of them plays in the replay, as the recorder's `isUnderSpawnProtection` does: one
    // operator that no scenario player is keeps the protection on.
    if spec.server.operators {
        std::fs::write(
            dir.join("ops.json"),
            "[{\"uuid\": \"00000000-0000-4000-8000-0000000000a1\", \"name\": \"recorded_op\", \
             \"level\": 4, \"bypassesPlayerLimit\": false}]\n",
        )
        .map_err(io)?;
    }
    std::fs::write(
        dir.join("server.properties"),
        format!(
            "level-seed={}\nview-distance={}\nsimulation-distance={VIEW_DISTANCE}\n\
             online-mode=false\nmax-tick-time=-1\npause-when-empty-seconds=0\n\
             spawn-protection={}\ngamemode=survival\ngenerate-structures={}\nhardcore={}\n\
             allow-flight={}\nmax-chained-neighbor-updates={}\n\
             entity-broadcast-range-percentage={}\n",
            spec.seed,
            spec.view_distance,
            spec.server.spawn_protection,
            spec.snapshot.is_none(),
            spec.hardcore,
            // The recorder's server allows flight unless the scenario says otherwise
            // (`MinecraftServer.allowFlight`, not the dedicated server's property).
            spec.server.allow_flight.unwrap_or(true),
            spec.server
                .max_chained_neighbor_updates
                .unwrap_or(1_000_000),
            spec.server.entity_broadcast_range_percentage.unwrap_or(100),
        ),
    )
    .map_err(io)?;
    let cache = std::env::var_os("HYBRID_CACHE").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/vanilla-cache"),
        PathBuf::from,
    );
    let cache = std::fs::canonicalize(&cache).unwrap_or(cache);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&cache, dir.join("cache")).map_err(io)?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    /// A snapshot's saved data reaches the scenario world without its chunk tickets.
    #[test]
    fn snapshot_data_leaves_out_chunk_tickets() {
        let dir = std::env::temp_dir().join(format!("snapshot-data-{}", std::process::id()));
        let (from, to) = (dir.join("from"), dir.join("to"));
        let mc = from.join("minecraft");
        std::fs::create_dir_all(&mc).expect("create");
        for file in ["chunk_tickets.dat", "world_border.dat", "raids.dat"] {
            std::fs::write(mc.join(file), file).expect("write");
        }
        std::fs::write(from.join("chunk_tickets.dat"), "other").expect("write");
        super::copy_snapshot_data(&from, &to).expect("copy");
        let exists = |rel: &str| to.join(rel).is_file();
        assert!(!exists("minecraft/chunk_tickets.dat"));
        assert!(exists("minecraft/world_border.dat"));
        assert!(exists("minecraft/raids.dat"));
        assert!(
            exists("chunk_tickets.dat"),
            "only the dimension's ticket file is left out"
        );
        std::fs::remove_dir_all(&dir).expect("clean up");
    }
}
