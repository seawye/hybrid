use hybrid_nbt::Compound;

/// The entities on a player's shoulders.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shoulders {
    /// `shoulderEntityLeft` (empty: none).
    pub left: Compound,
    /// `shoulderEntityRight` (empty: none).
    pub right: Compound,
    /// `timeEntitySatOnShoulder`: the game time the last one landed.
    pub sat_at: i64,
}
