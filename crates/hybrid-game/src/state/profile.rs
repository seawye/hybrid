/// One property of a game profile (`textures` carries the skin).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileProperty {
    /// Name, e.g. `textures`.
    pub name: String,
    /// Base64 value.
    pub value: String,
    /// Mojang's signature, if any.
    pub signature: Option<String>,
}

/// A player's game profile. The UUID lives in the core columns.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameProfile {
    /// Player name.
    pub name: String,
    /// Properties (skin and cape).
    pub properties: Vec<ProfileProperty>,
}
