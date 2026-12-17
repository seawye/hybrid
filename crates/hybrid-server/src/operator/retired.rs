//! What removed operator tools left in the server folder, handled once at the start.
//!
//! - Maintenance mode: its state file [`MAINTENANCE_FILE`] goes; if the mode was on, a warning
//!   says that everyone may join again.
//! - Forks of worlds: their folders (with the marker [`FORK_MARKER`]) stay untouched and no
//!   longer load; a warning names them once. A player saved inside one joins at the default
//!   world's spawn with its own data. Visitors of creative forks get the game mode they had
//!   before back at their next join ([`FORK_VISITORS_FILE`], which goes once it is empty).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use hybrid_config::GameMode;

/// The state file of the former maintenance mode, in the server folder.
const MAINTENANCE_FILE: &str = "hybrid-state.json";
/// The marker file of a former fork, in its folder.
const FORK_MARKER: &str = "hybrid-fork.json";
/// The game modes visitors of former creative forks had before, in the server folder.
const FORK_VISITORS_FILE: &str = "hybrid-forks.json";

/// What is left of the forks of worlds.
#[derive(Debug, Default)]
pub(crate) struct Retired {
    /// The server folder.
    dir: PathBuf,
    /// The dimension keys of the former forks that no longer load.
    fork_keys: Vec<String>,
    /// The game mode each visitor of a former creative fork had before.
    visitors: Mutex<HashMap<u128, GameMode>>,
    /// Whether any visitor waits for its game mode: joins only test this.
    waiting: AtomicBool,
}

impl Retired {
    /// Handles the leftovers in the server folder `dir`; `extra_worlds` are the configured
    /// extra worlds (a fork configured as one loads as a normal world).
    pub(crate) fn load(dir: &Path, extra_worlds: &[&str]) -> Retired {
        maintenance(dir);
        let visitors = read_visitors(dir);
        Retired {
            dir: dir.to_owned(),
            fork_keys: forks(dir, extra_worlds),
            waiting: AtomicBool::new(!visitors.is_empty()),
            visitors: Mutex::new(visitors),
        }
    }

    /// Whether `dimension` is a former fork that no longer loads.
    pub(crate) fn was_fork(&self, dimension: &str) -> bool {
        self.fork_keys.iter().any(|k| k == dimension)
    }

    /// The game mode the player `uuid` had before it visited a creative fork, once.
    pub(crate) fn take_game_mode(&self, uuid: u128) -> Option<GameMode> {
        if !self.waiting.load(Ordering::Relaxed) {
            return None;
        }
        let mut visitors = self.visitors.lock().unwrap_or_else(PoisonError::into_inner);
        let mode = visitors.remove(&uuid)?;
        self.waiting.store(!visitors.is_empty(), Ordering::Relaxed);
        save_visitors(&self.dir, &visitors);
        Some(mode)
    }
}

/// Removes the maintenance mode's state file, with a warning if the mode was on.
fn maintenance(dir: &Path) {
    let path = dir.join(MAINTENANCE_FILE);
    let Ok(text) = hybrid_platform::fs::read_to_string(&path) else {
        return;
    };
    let reason = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| {
            v.get("maintenance")?.as_object().map(|m| {
                m.get("reason")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            })
        });
    if let Some(reason) = reason {
        let reason = if reason.is_empty() {
            String::new()
        } else {
            format!(" (reason: {reason})")
        };
        log::warn!(
            "Maintenance mode was on{reason}, but Hybrid no longer has a maintenance mode: \
             everyone may join again. A plugin can provide one."
        );
    }
    if let Err(e) = hybrid_platform::fs::remove_file(&path) {
        log::warn!("Cannot remove {}: {e}", path.display());
    }
}

/// The dimension keys of the former forks in `dir` that are no configured extra world, with
/// one warning naming their folders.
fn forks(dir: &Path, extra_worlds: &[&str]) -> Vec<String> {
    let Ok(entries) = hybrid_platform::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| !extra_worlds.iter().any(|w| w.eq_ignore_ascii_case(name)))
        .filter(|name| dir.join(name).join(FORK_MARKER).is_file())
        .collect();
    if names.is_empty() {
        return Vec::new();
    }
    names.sort();
    log::warn!(
        "Forks of worlds no longer exist: the fork folders {} in {} stay untouched but no \
         longer load. Delete them, or load one as a normal world under [extra-worlds]; \
         players who were inside one join at the spawn.",
        names.join(", "),
        dir.display()
    );
    names
        .iter()
        .filter_map(|name| crate::worlds::dimension_key(name).ok())
        .collect()
}

fn read_visitors(dir: &Path) -> HashMap<u128, GameMode> {
    let mut visitors = HashMap::new();
    let Ok(text) = hybrid_platform::fs::read_to_string(dir.join(FORK_VISITORS_FILE)) else {
        return visitors;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        log::warn!("Ignoring the unreadable {FORK_VISITORS_FILE}");
        return visitors;
    };
    if let Some(map) = value.get("visitors").and_then(|v| v.as_object()) {
        for (uuid, mode) in map {
            let uuid = u128::from_str_radix(&uuid.replace('-', ""), 16);
            let mode = mode.as_str().and_then(game_mode_by_name);
            if let (Ok(uuid), Some(mode)) = (uuid, mode) {
                visitors.insert(uuid, mode);
            }
        }
    }
    visitors
}

fn save_visitors(dir: &Path, visitors: &HashMap<u128, GameMode>) {
    let path = dir.join(FORK_VISITORS_FILE);
    if visitors.is_empty() {
        let _ = hybrid_platform::fs::remove_file(&path);
        return;
    }
    let map: serde_json::Map<String, serde_json::Value> = visitors
        .iter()
        .map(|(uuid, mode)| {
            (
                crate::player_list::Uuid(*uuid).to_string(),
                serde_json::Value::from(hybrid_game::player::game_mode_name(*mode)),
            )
        })
        .collect();
    let text =
        serde_json::to_string_pretty(&serde_json::json!({ "visitors": map })).unwrap_or_default();
    let tmp = dir.join(format!("{FORK_VISITORS_FILE}.tmp"));
    if let Err(e) = hybrid_platform::fs::write(&tmp, text)
        .and_then(|()| hybrid_platform::fs::rename(&tmp, &path))
    {
        log::warn!("Cannot write {}: {e}", path.display());
    }
}

fn game_mode_by_name(name: &str) -> Option<GameMode> {
    match name {
        "survival" => Some(GameMode::Survival),
        "creative" => Some(GameMode::Creative),
        "adventure" => Some(GameMode::Adventure),
        "spectator" => Some(GameMode::Spectator),
        _ => None,
    }
}
