//! The worlds and their invites on disk: `<folder>/worlds.json`, written whole (temporary file
//! and rename) after every change. It also keeps when each player created or deleted a world
//! within the last hour (`max-changes-per-hour`), so a restart does not reset the limit.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use hybrid_protocol::types::Uuid;

/// A player invited to a world: by name, with the UUID once known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Friend {
    pub(crate) name: String,
    pub(crate) uuid: Option<Uuid>,
}

impl Friend {
    /// Whether this invite is for the player `name`/`id`. An invite by name only takes the
    /// first player with that name who uses it.
    pub(crate) fn is(&self, id: Uuid, name: &str) -> bool {
        match self.uuid {
            Some(u) => u == id,
            None => self.name.eq_ignore_ascii_case(name),
        }
    }
}

/// One world.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct World {
    pub(crate) owner: Uuid,
    /// The owner's name when last seen.
    pub(crate) owner_name: String,
    /// Unix seconds.
    pub(crate) created: u64,
    /// Unix seconds of the last time a player was on it.
    pub(crate) last_used: u64,
    /// `peaceful`, `easy`, `normal` or `hard`; empty = the template's.
    pub(crate) difficulty: String,
    /// The port while it runs.
    pub(crate) port: Option<u16>,
    pub(crate) invited: Vec<Friend>,
}

/// Unix seconds of each player's world creations and deletions.
pub(crate) type Changes = HashMap<Uuid, Vec<u64>>;

/// Reads the file; a missing file is an empty list.
pub(crate) fn load(path: &Path) -> Result<(Vec<World>, Changes), String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok((Vec::new(), Changes::new()));
        }
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let root: Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let worlds = root
        .get("worlds")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let changes = root
        .get("changes")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| {
                    let times = v.as_array()?.iter().filter_map(Value::as_u64).collect();
                    Some((Uuid::parse(k)?, times))
                })
                .collect()
        })
        .unwrap_or_default();
    Ok((worlds.iter().filter_map(world).collect(), changes))
}

/// The UUID of the player known here by `name` (a world owner or a bound invite), if exactly
/// one is.
pub(crate) fn known_id(worlds: &[World], name: &str) -> Option<Uuid> {
    let pairs = worlds.iter().flat_map(|w| {
        std::iter::once((w.owner_name.as_str(), Some(w.owner)))
            .chain(w.invited.iter().map(|f| (f.name.as_str(), f.uuid)))
    });
    let mut found = None;
    for (n, id) in pairs {
        if let Some(id) = id
            && n.eq_ignore_ascii_case(name)
        {
            if found.is_some_and(|f| f != id) {
                return None;
            }
            found = Some(id);
        }
    }
    found
}

/// Binds invites by name only (older files, players not seen yet) to the UUID of the player
/// known by that name; how many.
pub(crate) fn bind_names(worlds: &mut [World]) -> usize {
    let mut bound = Vec::new();
    for (i, w) in worlds.iter().enumerate() {
        for (j, f) in w.invited.iter().enumerate() {
            if f.uuid.is_none()
                && let Some(id) = known_id(worlds, &f.name)
            {
                bound.push((i, j, id));
            }
        }
    }
    for (i, j, id) in &bound {
        if let Some(f) = worlds.get_mut(*i).and_then(|w| w.invited.get_mut(*j)) {
            f.uuid = Some(*id);
        }
    }
    bound.len()
}

fn world(v: &Value) -> Option<World> {
    let text = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let number = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
    let invited = v
        .get("invited")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|f| {
            Some(Friend {
                name: f.get("name")?.as_str()?.to_owned(),
                uuid: f.get("uuid").and_then(Value::as_str).and_then(Uuid::parse),
            })
        })
        .collect();
    Some(World {
        owner: Uuid::parse(v.get("owner")?.as_str()?)?,
        owner_name: text("name"),
        created: number("created"),
        last_used: number("last-used"),
        difficulty: text("difficulty"),
        port: v
            .get("port")
            .and_then(Value::as_u64)
            .and_then(|p| u16::try_from(p).ok()),
        invited,
    })
}

/// The file's contents.
pub(crate) fn render(worlds: &[World], changes: &Changes) -> String {
    let list: Vec<Value> = worlds
        .iter()
        .map(|w| {
            json!({
                "owner": w.owner.simple(),
                "name": w.owner_name,
                "created": w.created,
                "last-used": w.last_used,
                "difficulty": w.difficulty,
                "port": w.port,
                "invited": w.invited.iter().map(|f| json!({
                    "name": f.name,
                    "uuid": f.uuid.map(|u| u.simple()),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let changes: serde_json::Map<String, Value> = changes
        .iter()
        .filter(|(_, t)| !t.is_empty())
        .map(|(id, t)| (id.simple(), json!(t)))
        .collect();
    json!({ "version": 1, "worlds": list, "changes": changes }).to_string()
}

/// Writes the file (temporary file and rename).
pub(crate) fn write(path: &Path, text: &str) -> Result<(), String> {
    let tmp = PathBuf::from(format!("{}.tmp", path.display()));
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, path))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::{Changes, Friend, World};
    use hybrid_protocol::types::Uuid;

    #[test]
    fn round_trip() {
        let dir = std::env::temp_dir().join(format!("hybrid-worlds-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("worlds.json");
        assert_eq!(super::load(&path).unwrap(), (Vec::new(), Changes::new()));
        let worlds = vec![World {
            owner: Uuid(7),
            owner_name: "Owner".to_owned(),
            created: 1,
            last_used: 2,
            difficulty: "hard".to_owned(),
            port: Some(26001),
            invited: vec![
                Friend {
                    name: "Friend".to_owned(),
                    uuid: Some(Uuid(8)),
                },
                Friend {
                    name: "Later".to_owned(),
                    uuid: None,
                },
            ],
        }];
        let changes = Changes::from([(Uuid(7), vec![10, 20])]);
        super::write(&path, &super::render(&worlds, &changes)).unwrap();
        assert_eq!(super::load(&path).unwrap(), (worlds, changes));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
