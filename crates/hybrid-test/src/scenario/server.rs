//! The scenario's `"server"` settings.

use serde_json::Value;

/// Server settings (`"server"`, written by session replays from the recorded server): what
/// `server.properties` sets on a dedicated server, the same on both servers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServerSpec {
    /// `spawn-protection` around `spawn` (0: none); only while the server has `operators`.
    pub spawn_protection: i32,
    /// Whether the server has operators (`isUnderSpawnProtection` protects nothing without).
    pub operators: bool,
    /// The world spawn (also set with `setworldspawn` by the scenario).
    pub spawn: Option<[i32; 3]>,
    /// `allow-flight`; `None` keeps the parity server's default (allowed).
    pub allow_flight: Option<bool>,
    /// `max-chained-neighbor-updates`; `None` keeps the default.
    pub max_chained_neighbor_updates: Option<i32>,
    /// `entity-broadcast-range-percentage`; `None` keeps the default (100).
    pub entity_broadcast_range_percentage: Option<i32>,
}

impl ServerSpec {
    pub(super) fn parse(v: Option<&Value>) -> Result<ServerSpec, String> {
        let Some(v) = v.filter(|v| !v.is_null()) else {
            return Ok(ServerSpec::default());
        };
        let int = |key: &str| -> Result<Option<i32>, String> {
            v.get(key)
                .filter(|x| !x.is_null())
                .map(|x| {
                    x.as_i64()
                        .and_then(|i| i32::try_from(i).ok())
                        .ok_or_else(|| format!("server.{key}: not an integer"))
                })
                .transpose()
        };
        let spawn = match v.get("spawn").filter(|x| !x.is_null()) {
            None => None,
            Some(p) => {
                let coord = |i: usize| {
                    p.get(i)
                        .and_then(Value::as_i64)
                        .and_then(|c| i32::try_from(c).ok())
                };
                match (coord(0), coord(1), coord(2)) {
                    (Some(px), Some(py), Some(pz)) => Some([px, py, pz]),
                    _ => return Err("server.spawn: not [x, y, z]".to_owned()),
                }
            }
        };
        Ok(ServerSpec {
            spawn_protection: int("spawn_protection")?.unwrap_or(0),
            operators: v.get("operators").and_then(Value::as_bool).unwrap_or(false),
            spawn,
            allow_flight: v.get("allow_flight").and_then(Value::as_bool),
            max_chained_neighbor_updates: int("max_chained_neighbor_updates")?,
            entity_broadcast_range_percentage: int("entity_broadcast_range_percentage")?,
        })
    }
}
