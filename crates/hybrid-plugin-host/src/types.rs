//! Shared value types passed across the plugin host boundary.

/// A message for players.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text<'a> {
    /// Plain text.
    Plain(&'a str),
    /// A JSON text component.
    Json(&'a str),
}

impl<'a> Text<'a> {
    /// The text as given (plain or JSON).
    pub fn as_str(&self) -> &'a str {
        match *self {
            Text::Plain(s) | Text::Json(s) => s,
        }
    }
}

/// A new extra world (`world_create`, Bukkit's `WorldCreator`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldCreator<'a> {
    /// Name and folder.
    pub name: &'a str,
    /// One of [`hybrid_abi::worlds::environment`].
    pub environment: u32,
    /// The generator name or dimension key; empty for `normal`.
    pub generator: &'a str,
    /// `None`: random.
    pub seed: Option<i64>,
    /// Whether structures are generated.
    pub structures: bool,
    /// The dimension type key of a new world (a data pack's); empty for the environment's.
    pub dimension_type: &'a str,
    /// The spawn of a new world instead of the search (position, yaw).
    pub spawn: Option<([f64; 3], f32)>,
    /// The world type a plugin generator's built-in parts are (`flat`, `amplified`,
    /// `large_biomes`); empty for `normal`.
    pub base: &'a str,
}

/// Where an entity is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Location {
    /// The world.
    pub world: u32,
    /// The position.
    pub pos: [f64; 3],
    /// Yaw in degrees.
    pub yaw: f32,
    /// Pitch in degrees.
    pub pitch: f32,
}
