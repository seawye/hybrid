use crate::state::profile::GameProfile;

/// The NPC state of an entity ([`Entities::npc`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Npc {
    /// Whether its Vanilla goals, target selection and kind-specific AI run.
    pub ai: bool,
    /// A player NPC: its game profile and tab list entry.
    pub player: Option<Box<NpcPlayer>>,
}

/// What clients see of a player NPC besides its entity.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NpcPlayer {
    /// Name (at most 16 characters) and properties (`textures`: the skin).
    pub profile: GameProfile,
    /// Whether the tab list shows it.
    pub listed: bool,
}
