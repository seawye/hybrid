use hybrid_protocol::text::Component;

/// The data of a `SkullBlockEntity`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skull {
    /// `profile` (a `minecraft:profile` value).
    pub profile: Option<Box<[u8]>>,
    /// `note_block_sound`.
    pub note_block_sound: Option<String>,
    /// `custom_name`.
    pub custom_name: Option<Component>,
}

/// The data of a `BannerBlockEntity` (the base colour is the block's).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Banner {
    /// `patterns` (a `minecraft:banner_patterns` value; `None` for no layers).
    pub patterns: Option<Box<[u8]>>,
    /// `CustomName`.
    pub custom_name: Option<Component>,
}
