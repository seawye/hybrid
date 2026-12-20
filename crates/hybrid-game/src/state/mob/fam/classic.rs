use hybrid_data::block::BlockState;

/// `Creeper`: the fuse and the charge.
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct Creeper {
    pub swell: i32,
    pub old_swell: i32,
    /// `DATA_SWELL_DIR`: `-1` idle, `1` swelling.
    pub swell_dir: i32,
    /// `maxSwell` (`Fuse`).
    pub max_swell: i32,
    pub explosion_radius: i32,
    pub powered: bool,
    pub ignited: bool,
    /// Keep the inline family state below the alignment of a u128.
    pub(crate) igniter_bytes: [u8; 16],
    /// `droppedSkulls`: a charged creeper's kill dropped its head.
    pub dropped_skulls: bool,
}

/// `Sheep`: the wool colour and the eat animation.
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct Sheep {
    /// `DyeColor` id.
    pub color: u8,
    /// `eatAnimationTick`.
    pub eat_animation: i32,
}

/// `Chicken`: the egg timer and the jockey flag.
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct Chicken {
    /// `eggTime`.
    pub egg_time: i32,
    /// `isChickenJockey`.
    pub jockey: bool,
    /// `flapSpeed`.
    pub flap_speed: f32,
}

/// `EnderMan`: the carried block and the stare.
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct Enderman {
    /// `DATA_CARRY_STATE`.
    pub carried: crate::state::cut::Tracked<Option<BlockState>>,
    /// `DATA_CREEPY`.
    pub creepy: bool,
    /// `DATA_STARED_AT` (only plugins set it: the server plays the stare sound itself).
    pub stared_at: bool,
    /// `targetChangeTime`.
    pub target_change_time: i32,
    /// `SPEED_MODIFIER_ATTACKING` (+0.15) is on.
    pub attack_speed: bool,
}

/// The state of a classic kind that has one.
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
pub enum State {
    Creeper(Creeper),
    Sheep(Sheep),
    Chicken(Chicken),
    Enderman(Enderman),
}
