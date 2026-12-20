use hybrid_protocol::text::Component;

/// `BedRule.Rule`: when a bed rule holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// `always`.
    Always,
    /// `when_dark`: `Level.isDarkOutside`.
    WhenDark,
    /// `never`.
    Never,
}

/// `BedRule`: the `gameplay/bed_rule` (`gameplay/straw_bed_rule`) attribute of a dimension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BedRule {
    /// `can_sleep`.
    pub can_sleep: When,
    /// `can_set_spawn`.
    pub can_set_spawn: When,
    /// `destroy_on_use`: the bed explodes (straw beds break) when used.
    pub destroy_on_use: bool,
    /// `destroy_on_leave`: the bed breaks when its sleeper leaves (straw beds).
    pub destroy_on_leave: bool,
    /// `error_message`: shown when sleeping is not possible.
    pub error_message: Option<Component>,
}

/// What a player's click on a bed or anchor asks of the player's side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerBlockUse {
    /// `AbstractBedBlock.useWithoutItem` on the bed whose head is at the position.
    Bed,
    /// A charged, working respawn anchor sets the player's respawn point.
    AnchorSpawn,
    /// Reply to the click once the bed has accepted or refused the sleeper.
    BlockUpdates(hybrid_base::Direction),
}
