use crate::state::mob::goals::TargetState;
use hybrid_base::{BlockPos, Vec3};
use hybrid_world::entity::EntityId;

/// The kind state.
#[derive(Clone, Debug, Default, hybrid_macros::CutTracked)]
pub struct State {
    /// `DATA_ID_MOVING`: swimming under its move control (spikes retracted).
    pub moving: bool,
    /// `DATA_ID_ATTACK_TARGET`: network id of the beam's target, `0` without one.
    pub attack_target: i32,
    /// `Mob.homePosition` and `homeRadius` (elder guardians stay near where they started).
    pub home: Option<(BlockPos, i32)>,
}

// --- Goals --------------------------------------------------------------------------------

/// The guardian specific goals.
#[derive(Clone, Copy, Debug)]
pub enum GuardianGoal {
    /// `GuardianAttackGoal`.
    Attack { attack_time: i32 },
    /// `MoveTowardsRestrictionGoal(mob, 1.0)` (flags move and look).
    MoveTowardsRestriction { wanted: Vec3 },
    /// `RandomStrollGoal(mob, 1.0, interval)` (flags move and look).
    Stroll {
        interval: i32,
        wanted: Vec3,
        force_trigger: bool,
    },
    /// `LookAtPlayerGoal(mob, Guardian.class, 12.0F, 0.01F)`.
    LookAtGuardian {
        look_at: Option<EntityId>,
        time: i32,
    },
    /// `NearestAttackableTargetGoal(mob, LivingEntity.class, 10, true, false,
    /// GuardianAttackSelector)`.
    Target {
        state: TargetState,
        interval: i32,
        found: Option<EntityId>,
    },
}
