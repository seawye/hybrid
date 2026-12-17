//! The `minecraft:instrument` registry (goat horns).

/// One `minecraft:instrument` entry (`Instrument`).
#[derive(Clone, Debug, PartialEq)]
pub struct Instrument {
    /// `sound_event` id.
    pub sound: String,
    /// `use_duration` in seconds.
    pub use_duration: f32,
    /// `range` in blocks.
    pub range: f32,
    /// `durability_damage`.
    pub durability_damage: i32,
}

impl Instrument {
    /// Reads a registry entry.
    pub fn from_json(json: &serde_json::Value) -> Option<Instrument> {
        let sound = match json.get("sound_event")? {
            serde_json::Value::String(s) => s.clone(),
            other => other.get("sound_id")?.as_str()?.to_owned(),
        };
        #[allow(
            clippy::as_conversions,
            clippy::cast_possible_truncation,
            reason = "Java's primitive cast"
        )]
        Some(Instrument {
            sound,
            use_duration: json.get("use_duration")?.as_f64()? as f32,
            range: json.get("range")?.as_f64()? as f32,
            durability_damage: json
                .get("durability_damage")
                .and_then(serde_json::Value::as_i64)
                .and_then(|v| i32::try_from(v).ok())
                .unwrap_or(0),
        })
    }
}
