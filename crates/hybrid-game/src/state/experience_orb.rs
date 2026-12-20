use hybrid_base::Vec3;
use hybrid_world::entity::EntityId;

/// The kind data of an experience orb.
#[derive(Clone, Copy, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct ExperienceOrbData {
    /// `DATA_VALUE`: experience per orb.
    pub value: i32,
    /// `count`: orbs merged into this one.
    pub count: i32,
    /// `age`.
    pub age: i32,
    /// `health`.
    pub health: i32,
    /// `followingPlayer`.
    pub following: Option<EntityId>,
    /// `tickCount`.
    pub tick_count: u32,
    /// `remainingFireTicks`: lava and fire set orbs burning.
    pub fire_ticks: i32,
    /// The state of the orb's own random (`Entity.random`).
    pub random_state: i64,
    /// `fallDistance`.
    pub fall_distance: f64,
    /// The last fluid update kept a fluid tracker (not saved; see `FluidContact::tracked`).
    pub fluid_tracked: bool,
    /// Made by `new ExperienceOrb(level, pos, roughly, value)` and not ticked yet: its
    /// `unstuckIfPossible` is due (see [`unstuck_if_possible`]).
    pub fresh: bool,
    /// `stuckSpeedMultiplier`: cobweb or powder snow slow the next move.
    pub stuck: Vec3,
    /// `mainSupportingBlockPos` (not saved): friction, speed factor and `stepOn` look at its
    /// column.
    pub supporting: crate::state::motion::SupportingBlock,
}
