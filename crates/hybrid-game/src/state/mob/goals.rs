use hybrid_base::Vec3;
use hybrid_world::entity::EntityId;

/// The shared state of target goals (`TargetGoal`).
#[derive(Clone, Copy, Debug)]
pub struct TargetState {
    pub must_see: bool,
    pub unseen_ticks: i32,
    pub unseen_memory: i32,
    pub target_mob: Option<EntityId>,
}

/// Which melee goal (`MeleeAttackGoal` and its subclasses).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeleeKind {
    Plain,
    Zombie,
    Spider,
}

/// A goal with its state.
#[derive(Clone, Copy, Debug)]
pub enum Goal {
    Float,
    Panic {
        speed: f64,
        pos: Vec3,
    },
    Stroll {
        speed: f64,
        interval: i32,
        probability: f32,
        wanted: Vec3,
    },
    LookAtPlayer {
        distance: f32,
        probability: f32,
        look_at: Option<EntityId>,
        time: i32,
    },
    RandomLook {
        rel_x: f64,
        rel_z: f64,
        time: i32,
    },
    Melee {
        kind: MeleeKind,
        speed: f64,
        follow_unseen: bool,
        /// `attackInterval` (20 unless given).
        interval: i32,
        pathed: Vec3,
        recalc: i32,
        attack_in: i32,
        last_can_use: i64,
        raise_arm: i32,
    },
    Swell,
    Leap {
        yd: f32,
        target: Option<EntityId>,
    },
    FleeSun {
        speed: f64,
        wanted: Vec3,
    },
    RestrictSun,
    Bow {
        speed: f64,
        interval_min: i32,
        radius_sqr: f32,
        attack_time: i32,
        see_time: i32,
        clockwise: bool,
        backwards: bool,
        strafing_time: i32,
    },
    EatBlock {
        tick: i32,
    },
    FollowParent {
        speed: f64,
        parent: Option<EntityId>,
        recalc: i32,
    },
    NearestTarget {
        state: TargetState,
        interval: i32,
        found: Option<EntityId>,
        /// `SpiderTargetGoal`: only in the dark.
        spider: bool,
    },
    HurtBy {
        state: TargetState,
        timestamp: i32,
        alert: bool,
    },
    EndermanFreeze {
        target: Option<EntityId>,
    },
    EndermanStare {
        state: TargetState,
        pending: Option<EntityId>,
        aggro_time: i32,
        teleport_time: i32,
    },
    /// `BreedGoal`.
    Breed {
        speed: f64,
        partner: Option<EntityId>,
        love_time: i32,
    },
    /// `TemptGoal` with the items that tempt.
    Tempt {
        speed: f64,
        items: TemptItems,
        player: Option<EntityId>,
        calm_down: i32,
    },
    /// `SitWhenOrderedToGoal`.
    SitWhenOrdered,
    /// `EndermanLeaveBlockGoal`.
    EndermanLeaveBlock,
    /// `EndermanTakeBlockGoal`.
    EndermanTakeBlock,
    /// `FollowOwnerGoal`.
    FollowOwner {
        speed: f64,
        start_distance: f32,
        stop_distance: f32,
        recalc: i32,
    },
    /// `OwnerHurtByTargetGoal`: attacks what hurt its owner.
    OwnerHurtBy {
        state: TargetState,
        timestamp: i32,
        found: Option<EntityId>,
    },
    /// `OwnerHurtTargetGoal`: attacks what its owner hurt.
    OwnerHurt {
        state: TargetState,
        timestamp: i32,
        found: Option<EntityId>,
    },
    /// A goal of a mob family (`mob/fam`).
    Fam(crate::state::mob::fam::FamGoal),
    /// A goal many families share (`mob/common.rs`).
    Common(crate::state::mob::common::CommonGoal),
    /// The goals of guardians (`super::boss::guardian`).
    Guardian(crate::state::mob::boss::guardian::GuardianGoal),
    /// The wither's own goals.
    Wither(crate::state::mob::boss::wither::WitherGoal),
}

/// The items of a [`Goal::Tempt`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemptItems {
    /// The animal's breeding food (`isFood`).
    Food,
    CarrotOnAStick,
    /// The items of an item tag (`minecraft:horse_tempt_items`).
    Tag(hybrid_data::tags::ItemTag),
}

/// `WrappedGoal`: a goal with its priority and whether it runs.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub priority: u8,
    pub running: bool,
    pub goal: Goal,
}

/// `GoalSelector`.
#[derive(Clone, Debug, hybrid_macros::CutTracked)]
pub struct GoalSelector {
    pub slots: Vec<Slot>,
    pub(crate) locked: [u8; 4],
    pub(crate) disabled: u8,
}
pub(crate) mod plugin {
    use crate::state::hooks::PluginGoal;
    use hybrid_base::hash::FxHashMap;
    use hybrid_world::entity::EntityId;
    use std::sync::Arc;

    /// One plugin goal of a mob (`WrappedGoal`).
    #[derive(Debug)]
    pub(crate) struct Slot {
        pub(crate) id: u64,
        pub(crate) goal: Arc<dyn PluginGoal>,
        pub(crate) running: bool,
    }

    /// The plugin goals of one mob and the Vanilla goals a plugin cleared.
    #[derive(Debug, Default)]
    pub(crate) struct MobGoals {
        pub(crate) goals: Vec<Slot>,
        pub(crate) targets: Vec<Slot>,
        /// `goal_clear` bits of the Vanilla goals to remove with the mob's next selector tick
        /// (stopping a running goal needs the tick).
        pub(crate) clear: u32,
        /// Keys of Vanilla goals of the goal selector to remove with its next tick.
        pub(crate) remove_goals: Vec<String>,
        /// Keys of Vanilla goals of the target selector to remove with its next tick.
        pub(crate) remove_targets: Vec<String>,
    }

    /// The plugin goals of the mobs of one world.
    #[derive(Debug, Default)]
    pub struct PluginGoals {
        pub(crate) mobs: FxHashMap<EntityId, MobGoals>,
        /// The last goal id handed out.
        pub(crate) next_id: u64,
    }
}
