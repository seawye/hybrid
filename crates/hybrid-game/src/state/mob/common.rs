use crate::state::callback::Tick;
use crate::state::mob::goals::TargetState;
use hybrid_base::{BlockPos, Vec3};
use hybrid_world::entity::{EntityId, KindSet};

/// Which entities a target or avoid goal considers (`Class<T>` plus the selector).
pub type TargetFilter = fn(&Tick<'_, '_>, EntityId) -> bool;

/// The entity types a [`TargetFilter`] can accept at all (its `Class<T>`): searches skip the
/// other entities of crowded sections without asking the filter, which would refuse them.
pub type TargetKinds = Option<&'static KindSet>;

/// A shared goal with its state.
#[derive(Clone, Copy, Debug)]
pub enum CommonGoal {
    /// `NearestAttackableTargetGoal(mob, type, interval, mustSee, mustReach, selector)`.
    /// `players_only` searches the players like `Player.class` does; else the living
    /// entities in the follow range box.
    NearestAttackable {
        state: TargetState,
        interval: i32,
        found: Option<EntityId>,
        filter: TargetFilter,
        /// The types `filter` accepts at most.
        kinds: TargetKinds,
        players_only: bool,
        /// What a subclass checks before `super.canUse` and `super.canContinueToUse`
        /// (`BeeBecomeAngryTargetGoal.beeCanTarget`), before the interval roll.
        precheck: Option<fn(&Tick<'_, '_>) -> bool>,
    },
    /// `AvoidEntityGoal(mob, type, maxDist, walkSpeed, sprintSpeed, predicate)`.
    Avoid {
        filter: TargetFilter,
        /// The types `filter` accepts at most.
        kinds: TargetKinds,
        max_dist: f32,
        walk: f64,
        sprint: f64,
        to_avoid: Option<EntityId>,
        /// Where `to_avoid` was last seen: Vanilla keeps measuring to a removed entity's
        /// last position until the path ends.
        avoid_pos: Vec3,
    },
    /// `RangedAttackGoal(mob, speed, intervalMin, intervalMax, radius)`; the attack is the
    /// family's `perform_ranged_attack`.
    Ranged {
        speed: f64,
        intervals: RangedIntervals,
        radius: f32,
        /// `stopWhenInRange`: it stands still once the target is in range and seen.
        stop_in_range: bool,
        attack_time: i32,
        see_time: i32,
        target: Option<EntityId>,
    },
    /// `MoveTowardsRestrictionGoal(mob, speed)`.
    MoveTowardsRestriction { speed: f64, wanted: Vec3 },
    /// `ResetUniversalAngerTargetGoal(mob, alertOthersOfSameType)`.
    ResetUniversalAnger {
        alert_same_type: bool,
        last_hurt: i32,
    },
    /// The movement goals (strolling, swimming, flying, doors, ...) of `movement.rs`.
    Move(crate::state::mob::movement::MoveGoal),
}

/// The attack intervals of a [`CommonGoal::Ranged`] (`attackIntervalMin`/`Max`).
#[derive(Clone, Copy, Debug)]
pub enum RangedIntervals {
    /// Fixed minimum and maximum.
    Fixed(i32, i32),
    /// Read from the mob when used (difficulty dependent intervals).
    Of(fn(&Tick<'_, '_>) -> (i32, i32)),
}

/// The state of a `MoveToBlockGoal` subclass; family goals embed it and call its methods
/// from their `canUse`, `start`, `tick` (`requiresUpdateEveryTick`, flags `MOVE | JUMP`).
#[derive(Clone, Copy, Debug)]
pub struct MoveToBlock {
    pub speed: f64,
    pub next_start_tick: i32,
    pub try_ticks: i32,
    pub max_stay_ticks: i32,
    pub block_pos: BlockPos,
    pub reached_target: bool,
    pub search_range: i32,
    pub vertical_search_range: i32,
    pub vertical_search_start: i32,
}
