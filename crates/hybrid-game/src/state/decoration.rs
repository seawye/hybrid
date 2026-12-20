use hybrid_nbt::Compound;

/// The kind data of a decoration entity.
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
pub enum DecorData {
    /// `item_frame` and `glow_item_frame`.
    Frame(Box<hanging::Frame>),
    Painting(hanging::Painting),
    Cushion(cushion::Cushion),
    /// `Marker`: no data, never sent to clients.
    Marker,
    Interaction(Box<display::Interaction>),
    /// `block_display`, `item_display` and `text_display`.
    Display(Box<display::Display>),
}

/// A decoration entity: its kind data and the `Entity` fields it keeps.
#[derive(Clone, Debug, hybrid_macros::CutTracked)]
pub struct Decor {
    pub data: DecorData,
    /// `getCustomName` as network NBT.
    pub name: Option<Box<[u8]>>,
    /// `isCustomNameVisible`.
    pub name_visible: bool,
    /// `isSilent`.
    pub silent: bool,
    /// `isInvulnerable`.
    pub invulnerable: bool,
    /// `tickCount`.
    pub tick_count: i32,
    /// The stored fields the game does not model (custom data, fire, …), written back.
    pub extra: crate::state::cut::Tracked<Compound>,
    /// The entity's own random (`Entity.random`, seeded from the entity seed stream).
    pub random: hybrid_base::random::LegacyRandom,
}
pub(crate) mod cushion;
pub(crate) mod display;
pub(crate) mod hanging;
pub(crate) mod stand;
