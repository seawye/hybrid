//! The `settings` mode: the page's form reads and writes the settings of a stopped server
//! without starting it (no world is loaded). `server.properties` and `hybrid.toml` stay the
//! one place of the settings (in-game changes like `/whitelist on` write them too), edited
//! through `hybrid-config` like `/hybrid config set` does.
//!
//! - `settings get` prints one JSON object with the form's keys (the [`PROPERTIES`] with their
//!   types, `profile`), the names of `whitelist.json` (`whitelist`) and whether the world exists
//!   (`world-exists`).
//! - `settings set <json>` writes the keys of the object (the [`PROPERTIES`] and `profile`;
//!   strings, numbers or booleans). Everything is checked before anything is written. A new
//!   `level-name` renames an existing world folder; `level-seed` cannot change once the world
//!   exists.

use std::collections::BTreeMap;
use std::path::Path;

use hybrid_config::edit::{self, KeyPath};
use hybrid_config::{Config, HYBRID_FILE, PropertyKind, ServerProperties};
use hybrid_platform::fs;
use serde_json::{Map, Value};

/// The keys of `server.properties` the page shows and sets.
const PROPERTIES: &[&str] = &[
    "level-name",
    "level-seed",
    "gamemode",
    "difficulty",
    "view-distance",
    "simulation-distance",
    "max-players",
    "white-list",
    "enforce-whitelist",
    "motd",
];

/// Runs `settings <args>` on the server folder `dir`.
pub(crate) fn run(dir: &Path, args: &[String]) -> Result<(), String> {
    match args {
        [mode] if mode == "get" => {
            println!("{}", get(dir)?);
            Ok(())
        }
        [mode, json] if mode == "set" => set(dir, json),
        _ => Err("usage: settings get | settings set <json object>".to_owned()),
    }
}

fn get(dir: &Path) -> Result<Value, String> {
    let config = Config::peek(dir).map_err(|e| e.to_string())?;
    let mut map = BTreeMap::new();
    config.properties.write_to_map(&mut map);
    let mut out = Map::new();
    for key in PROPERTIES {
        let raw = map.get(*key).cloned().unwrap_or_default();
        out.insert((*key).to_owned(), typed(key, raw));
    }
    out.insert("profile".to_owned(), config.profile.name().into());
    out.insert("whitelist".to_owned(), whitelist(dir)?.into());
    let level = dir.join(&config.properties.level_name);
    out.insert(
        "world-exists".to_owned(),
        level.join("level.dat").exists().into(),
    );
    Ok(Value::Object(out))
}

/// The value of a property as the JSON type of its kind.
fn typed(key: &str, raw: String) -> Value {
    let kind = ServerProperties::INFO
        .iter()
        .find(|info| info.key == key)
        .map(|info| info.kind);
    match kind {
        Some(PropertyKind::Bool) => Value::Bool(raw == "true"),
        Some(PropertyKind::Integer) => raw.parse::<i64>().map_or(Value::String(raw), Value::from),
        _ => Value::String(raw),
    }
}

/// The names in `whitelist.json`.
fn whitelist(dir: &Path) -> Result<Vec<String>, String> {
    let path = dir.join("whitelist.json");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let entries: Vec<Value> =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(entries
        .iter()
        .filter_map(|entry| entry.get("name")?.as_str().map(str::to_owned))
        .collect())
}

fn set(dir: &Path, json: &str) -> Result<(), String> {
    let values: Map<String, Value> =
        serde_json::from_str(json).map_err(|e| format!("not a JSON object: {e}"))?;
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // The files as a start leaves them: created with every key, an old one migrated.
    let current = Config::load(dir).map_err(|e| e.to_string())?;
    let mut properties = Vec::new();
    let mut profile = None;
    for (key, value) in &values {
        let text = match value {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            _ => return Err(format!("{key}: not a string, number or boolean")),
        };
        if key == edit::PROFILE_KEY {
            profile = Some(text);
        } else if let Some(key) = PROPERTIES.iter().find(|k| **k == key) {
            properties.push((*key, text));
        } else {
            return Err(format!("{key} cannot be set here"));
        }
    }
    let toml = profile.map(|p| profile_text(dir, &p)).transpose()?;
    let old_name = current.properties.level_name.as_str();
    let old_world = dir.join(old_name);
    let world_exists = old_world.join("level.dat").exists();
    let value = |key: &str| properties.iter().find(|(k, _)| *k == key).map(|(_, v)| v);
    if let Some(seed) = value("level-seed")
        && world_exists
        && *seed != current.properties.level_seed
    {
        return Err("level-seed cannot change once the world exists".to_owned());
    }
    let rename = match value("level-name") {
        Some(name) if name != old_name => {
            if !hybrid_config::valid_world_name(name) {
                return Err(format!(
                    "level-name {name:?}: letters, digits, _, - and . only, at most 64"
                ));
            }
            let new_world = dir.join(name);
            if new_world.exists() {
                return Err(format!("level-name {name:?}: that folder exists already"));
            }
            old_world.exists().then_some((old_world, new_world))
        }
        _ => None,
    };
    if let Some((from, to)) = &rename {
        fs::rename(from, to).map_err(|e| format!("renaming the world: {e}"))?;
    }
    if let Err(e) = hybrid_config::set_properties(dir, &properties) {
        if let Some((from, to)) = &rename {
            let _ = fs::rename(to, from);
        }
        return Err(e.to_string());
    }
    if let Some(text) = toml {
        let path = dir.join(HYBRID_FILE);
        edit::write_atomic(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// The text of `hybrid.toml` with `profile` set, checked.
fn profile_text(dir: &Path, profile: &str) -> Result<String, String> {
    let path = dir.join(HYBRID_FILE);
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let key = KeyPath::parse(edit::PROFILE_KEY)?;
    let value = edit::parse_value(&key, profile)?;
    let text = edit::set_in_text(&text, &key, &value)?;
    edit::validate(&text)?;
    Ok(text)
}
