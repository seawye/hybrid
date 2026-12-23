use crate::state::mob::boss::dragon::phase::Phase;
pub(crate) use crystal::{Crystal, Fireball};
pub(crate) use fight::{DragonEvent, FightView};
use hybrid_base::{BlockPos, Vec3};
use hybrid_world::entity::EntityId;

/// `DragonFlightHistory`: the last 64 heights and yaws.
#[derive(Clone, Debug, PartialEq)]
pub struct FlightHistory {
    pub(crate) samples: [(f64, f32); 64],
    pub(crate) head: i32,
}

/// The dragon's state.
#[derive(Clone, Debug)]
pub struct State {
    pub phase: Phase,
    pub phases: phase::Phases,
    pub history: FlightHistory,
    /// Part positions (feet).
    pub parts: [Vec3; 8],
    pub flap_time: f32,
    pub o_flap_time: f32,
    pub in_wall: bool,
    pub death_time: i32,
    /// The experience of its death when plugins were asked about it.
    pub death_experience: Option<i32>,
    pub y_rot_a: f32,
    pub nearest_crystal: Option<EntityId>,
    /// `fightOrigin`.
    pub fight_origin: BlockPos,
    /// Paper's podium override (`setPodium`; not saved): the dragon lands there instead.
    pub podium: Option<BlockPos>,
    /// `dragonFight != null`: this dragon belongs to the world's fight.
    pub in_fight: bool,
    pub sitting_damage_received: f32,
    pub graph: Option<path::Graph>,
    /// The part the next hit lands on (`hurt(part, ...)`); the body when unset.
    pub hit_part: Option<usize>,
    /// Health before the current hit, for the sitting damage.
    pub(crate) health_before: f32,
}

/// The fight state names entities, positions and numbers, never stacks.
impl crate::state::cut::CutState for State {}
pub(crate) mod crystal {
    use hybrid_base::BlockPos;
    use hybrid_world::entity::EntityId;

    /// The kind data of an `end_crystal`.
    #[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
    pub struct Crystal {
        /// `DATA_BEAM_TARGET`.
        pub beam_target: Option<BlockPos>,
        /// `DATA_SHOW_BOTTOM`.
        pub show_bottom: bool,
        /// `time` (client animation; counted like Vanilla).
        pub time: i32,
        /// `invulnerable` (`setPermanentlyInvulnerable`).
        pub invulnerable: bool,
        /// Removed during this tick (`isRemoved`).
        pub removed: bool,
    }

    /// The kind data of a `dragon_fireball`.
    #[derive(Clone, Debug, Default, PartialEq, hybrid_macros::CutTracked)]
    pub struct Fireball {
        pub owner: Option<EntityId>,
        pub owner_uuid: Option<u128>,
        /// `accelerationPower`.
        pub acceleration_power: f64,
        /// `leftOwner`.
        pub left_owner: bool,
        /// `hasBeenShot`.
        pub has_been_shot: bool,
        pub tick_count: i32,
        /// The fluid contact of the last `baseTick`.
        pub fluids: crate::state::motion::FluidTracking,
        /// The state of its own random (`Entity.random`).
        pub random_state: i64,
    }
}

pub(crate) mod fight {
    use crate::state::damage::DamageSource;
    use hybrid_base::BlockPos;
    use hybrid_world::entity::EntityId;

    /// What the dragon reads of its fight.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct FightView {
        pub dragon_uuid: Option<u128>,
        pub alive_crystals: i32,
        pub previously_killed: bool,
    }

    /// What the dragon and the crystals tell the fight (handled right after their tick).
    #[derive(Clone, Debug, PartialEq)]
    pub enum DragonEvent {
        /// `updateDragon`: the bar's progress (and the custom name), the dragon was seen.
        Update {
            uuid: u128,
            progress: f32,
            name: Option<hybrid_protocol::text::Component>,
        },
        /// `setDragonKilled`.
        Killed { uuid: u128 },
        /// `onCrystalDestroyed`.
        CrystalDestroyed {
            crystal: EntityId,
            uuid: u128,
            pos: BlockPos,
            source: DamageSource,
        },
    }
}

pub(crate) mod path {
    /// A graph node (`Node`): a block position.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Node {
        pub x: i32,
        pub y: i32,
        pub z: i32,
    }

    /// A path through the graph (`Path`): its nodes and the index of the next one.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Path {
        pub nodes: Vec<Node>,
        pub next: usize,
    }

    /// The 24 nodes, computed once from the terrain (`findClosestNode`'s lazy setup).
    #[derive(Clone, Debug, PartialEq)]
    pub struct Graph {
        pub nodes: [Node; 24],
    }
}

pub(crate) mod phase {
    use crate::state::mob::boss::dragon::path::Path;
    use hybrid_base::Vec3;
    use hybrid_world::entity::EntityId;

    /// `EnderDragonPhase` by id.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Phase {
        HoldingPattern,
        StrafePlayer,
        LandingApproach,
        Landing,
        Takeoff,
        SittingFlaming,
        SittingScanning,
        SittingAttacking,
        ChargingPlayer,
        Dying,
        Hover,
    }

    /// A phase that flies along a path to a target.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Wander {
        pub path: Option<Path>,
        pub target: Option<Vec3>,
        pub clockwise: bool,
    }

    /// `DragonStrafePlayerPhase`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Strafe {
        pub fireball_charge: i32,
        pub path: Option<Path>,
        pub target: Option<Vec3>,
        pub attack_target: Option<EntityId>,
        pub clockwise: bool,
    }

    /// `DragonTakeoffPhase`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Takeoff {
        pub first_tick: bool,
        pub path: Option<Path>,
        pub target: Option<Vec3>,
    }

    /// `DragonSittingFlamingPhase`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Flaming {
        pub ticks: i32,
        pub count: i32,
        pub flame: Option<EntityId>,
    }

    /// `DragonChargePlayerPhase`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Charge {
        pub target: Option<Vec3>,
        pub time_since: i32,
    }

    /// `DragonDeathPhase`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Dying {
        pub target: Option<Vec3>,
        pub time: i32,
    }

    /// The state of every phase.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Phases {
        pub holding: Wander,
        pub strafe: Strafe,
        pub approach: Wander,
        pub landing: Option<Vec3>,
        pub takeoff: Takeoff,
        pub flaming: Flaming,
        pub scanning_time: i32,
        pub attacking_ticks: i32,
        pub charge: Charge,
        pub dying: Dying,
        pub hover: Option<Vec3>,
    }
}
