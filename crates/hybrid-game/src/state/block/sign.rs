use hybrid_protocol::text::Component;

/// One side of a sign (`SignText`).
#[derive(Clone, Debug, PartialEq)]
pub struct SignText {
    /// The four lines.
    pub messages: [Component; 4],
    /// `filtered_messages`: the lines for players with text filtering, when they differ.
    pub filtered: Option<Box<[Component; 4]>>,
    /// `color`: a dye colour name.
    pub color: &'static str,
    /// `has_glowing_text`.
    pub glowing: bool,
}

/// A sign block entity.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sign {
    /// `front_text`.
    pub front: SignText,
    /// `back_text`.
    pub back: SignText,
    /// `is_waxed`.
    pub waxed: bool,
    /// `playerWhoMayEdit`.
    pub editor: Option<u128>,
    /// `allow_op_features`: the click commands run (signs of old worlds, set by the data fixers).
    pub allow_op_features: bool,
}
