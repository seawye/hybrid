use crate::state::mob::path;
use crate::state::mob::path::{Path, PathMob, Search};
use hybrid_base::{BlockPos, Vec3};

/// Which `PathNavigation` a mob uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavKind {
    /// `GroundPathNavigation`.
    #[default]
    Ground,
    /// `WallClimberNavigation` (spiders).
    WallClimber,
    /// `WaterBoundPathNavigation` (fish, squids, dolphins, guardians); `breaching` lets
    /// dolphins path through the surface.
    Water { breaching: bool },
    /// `AmphibiousPathNavigation` (turtles, axolotls, frogs, drowned).
    Amphibious,
    /// `FlyingPathNavigation` (bees, parrots, allays, vexes).
    Flying,
    /// No path navigation: the mob steers itself (ghasts, phantoms, slimes).
    None,
}

/// Which `MoveControl` a mob uses.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum MoveKind {
    /// `MoveControl`.
    #[default]
    Default,
    /// `FlyingMoveControl(mob, maxTurn, hoversInPlace)`.
    Flying { max_turn: i32, hovers: bool },
    /// `SmoothSwimmingMoveControl(mob, maxTurnX, maxTurnY, inWaterSpeedModifier,
    /// outsideWaterSpeedModifier, applyGravity)`.
    SmoothSwimming {
        max_turn_x: i32,
        max_turn_y: i32,
        in_water_speed: f32,
        outside_water_speed: f32,
        apply_gravity: bool,
    },
    /// The family's own control (`FamilyHooks::move_control`).
    Custom,
}

/// Which `LookControl` a mob uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LookKind {
    /// `LookControl`.
    #[default]
    Default,
    /// `SmoothSwimmingLookControl(mob, maxYRotFromCenter)`.
    SmoothSwimming { max_y_rot: i32 },
    /// The family's own control (`FamilyHooks::look_control`).
    Custom,
}

/// Kind specific differences of a navigation (the `PathNavigation` subclasses of single
/// mobs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavVariant {
    #[default]
    Default,
    /// `TurtlePathNavigation`: while the turtle travels (`travelPos`), only water is a stable
    /// destination.
    Turtle,
    /// `FrogPathNavigation` with `FrogNodeEvaluator(true)`.
    Frog,
    /// `StriderPathNavigation`: lava is a stable destination.
    Strider,
    /// The bee's flying navigation: a block below is a stable destination.
    Bee,
    /// The baby happy ghast's `BabyFlyingPathNavigation`: fluids do not block a direct move.
    BabyHappyGhast,
}

/// The state of a mob's `PathNavigation` (ground by default, see [`NavKind`]).
#[derive(Clone, Debug, hybrid_macros::CutTracked)]
pub struct Navigation {
    /// The navigation type.
    pub kind: NavKind,
    /// Kind specific differences.
    pub variant: NavVariant,
    pub path: Option<Path>,
    pub speed_modifier: f64,
    pub(crate) tick: i32,
    pub(crate) last_stuck_check: i32,
    pub(crate) last_stuck_check_pos: Vec3,
    pub(crate) timeout_cached_node: BlockPos,
    pub(crate) timeout_timer: i64,
    pub(crate) last_timeout_check: i64,
    pub(crate) timeout_limit: f64,
    pub(crate) max_distance_to_waypoint: f32,
    pub(crate) has_delayed_recomputation: bool,
    pub(crate) time_last_recompute: i64,
    pub(crate) target_pos: Option<BlockPos>,
    pub(crate) reach_range: i32,
    pub(crate) max_visited_nodes: i32,
    pub(crate) required_path_length: f32,
    /// `maxVisitedNodesMultiplier` (bees search further for their hive).
    pub max_visited_nodes_multiplier: f32,
    /// `WallClimberNavigation.pathToPosition`.
    pub(crate) path_to_position: Option<BlockPos>,
    pub is_stuck: bool,
    pub avoid_sun: bool,
    pub can_float: bool,
    pub can_open_doors: bool,
    pub can_pass_doors: bool,
    /// `canWalkOverFences` (camels).
    pub can_walk_over_fences: bool,
    /// `canStandOnFluid(lava)` (striders).
    pub stands_on_lava: bool,
    /// `canPathToTargetsBelowSurface` (copper golems moving items).
    pub can_path_below_surface: bool,
    /// The navigation does not tick (a bee pollinating).
    pub paused: bool,
    /// A `moveTo` waits for the parallel path phase (`performance.mobs.parallel-pathfinding`,
    /// [`PathQueue`]); `stop` and a newer path cancel it.
    pub(crate) move_queued: bool,
}

/// The searches of `performance.mobs.parallel-pathfinding` of one world: queued during the
/// entities' tick, computed in parallel lanes against the world after it, and delivered to
/// the mobs in the order they asked. Each search is a pure function of the world and the
/// request, so the paths do not depend on the number of lanes.
#[derive(Debug, Default)]
pub struct PathQueue {
    /// Searches are queued (the rule is on and the tick phases have more than one thread).
    pub enabled: bool,
    pub(crate) requests: Vec<PathRequest>,
    pub(crate) lanes: Vec<PathLane>,
    /// The lanes of the running phase.
    pub(crate) used: usize,
    pub(crate) ticket: u32,
    /// Reserved nodes the searches did not use, for the next tick's budget.
    pub(crate) carry: u64,
    /// The waiting searches and their results by the mob whose navigation asked.
    pub(crate) pending: hybrid_base::hash::FxHashMap<hybrid_world::entity::EntityId, Deferred>,
    /// The game time of the newest request.
    pub(crate) now: i64,
    /// Phases run, for the periodic sweep of old entries.
    pub(crate) phases: u32,
}

impl PathQueue {
    /// Back to [`PathQueue::default`]; a queue nothing used since is left as it is.
    pub(crate) fn reset(&mut self) {
        // Every field by name: a new one must say when it is unused.
        let PathQueue {
            enabled,
            requests,
            lanes,
            used,
            ticket,
            carry,
            pending,
            now,
            phases,
        } = &*self;
        let unused = !enabled
            && requests.capacity() == 0
            && lanes.capacity() == 0
            && pending.capacity() == 0
            && (*used, *ticket, *carry, *now, *phases) == (0, 0, 0, 0, 0);
        if !unused {
            *self = Self::default();
        }
    }
}

/// One queued search.
#[derive(Debug)]
pub struct PathRequest {
    /// The mob whose navigation asked.
    pub(crate) owner: hybrid_world::entity::EntityId,
    pub(crate) ticket: u32,
    pub(crate) moving: bool,
    pub(crate) mob: PathMob,
    pub(crate) targets: Vec<BlockPos>,
    pub(crate) search: Search<'static>,
    pub(crate) random: hybrid_base::random::LegacyRandom,
    /// Nodes charged to the budget (`None`: unlimited).
    pub(crate) reserved: Option<u64>,
}

/// A thread's share of the searches: every `stride`th request from `first`, with its own
/// path finder.
#[derive(Debug, Default)]
pub struct PathLane {
    pub(crate) finder: path::PathFinder,
    pub(crate) first: usize,
    pub(crate) stride: usize,
    /// The path and the visited nodes per request of the lane, in order.
    pub(crate) results: Vec<(Option<Path>, u64)>,
}

/// The deferred searches of one navigation.
#[derive(Debug, Default)]
pub(crate) struct Deferred {
    pub(crate) moving: Option<PendingMove>,
    pub(crate) answer: Option<PendingAnswer>,
}

/// A `moveTo` whose search waits for the parallel path phase.
#[derive(Debug)]
pub(crate) struct PendingMove {
    pub(crate) ticket: u32,
    /// Game time of the request.
    pub(crate) at: i64,
    pub(crate) speed: f64,
    pub(crate) reach_range: i32,
    pub(crate) climb: Option<BlockPos>,
    /// The search's path once delivered (`Some(None)`: none found).
    #[allow(
        clippy::option_option,
        reason = "None: not delivered yet; Some(None): no path found"
    )]
    pub(crate) result: Option<Option<Path>>,
}

/// A `createPath` whose answer waits for the parallel path phase.
#[derive(Debug)]
pub(crate) struct PendingAnswer {
    pub(crate) ticket: u32,
    pub(crate) at: i64,
    pub(crate) targets: Vec<BlockPos>,
    pub(crate) reach_range: i32,
    pub(crate) max_path_length: Option<f32>,
    #[allow(
        clippy::option_option,
        reason = "None: not delivered yet; Some(None): no path found"
    )]
    pub(crate) result: Option<Option<Path>>,
}
pub(crate) mod look {
    use crate::state::mob::nav::LookKind;
    use hybrid_base::Vec3;

    /// `LookControl`.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct LookControl {
        /// The control type.
        pub kind: LookKind,
        pub wanted: Vec3,
        pub y_max_rot_speed: f32,
        pub x_max_rot_angle: f32,
        pub cooldown: i32,
    }

    /// `BodyRotationControl`.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct BodyRotation {
        pub(crate) head_stable_time: i32,
        pub(crate) last_stable_y_head_rot: f32,
    }
}

pub(crate) mod move_control {
    use crate::state::mob::nav::MoveKind;
    use hybrid_base::Vec3;

    /// `MoveControl.Operation`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Operation {
        #[default]
        Wait,
        MoveTo,
        Strafe,
        Jumping,
    }

    /// `MoveControl`.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct MoveControl {
        /// The control type.
        pub kind: MoveKind,
        pub wanted: Vec3,
        pub speed_modifier: f64,
        pub strafe_forwards: f32,
        pub strafe_right: f32,
        pub operation: Operation,
        /// `RabbitMoveControl`'s state; `None` for other controls.
        pub rabbit: Option<RabbitMove>,
    }

    /// `RabbitMoveControl`: the speed of the next hop and whether the rabbit is in water.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct RabbitMove {
        /// `nextJumpSpeed`: the last positive wanted speed.
        pub next_jump_speed: f64,
        /// `isInWater()`, kept current by the fluid update.
        pub in_water: bool,
    }
}

pub(crate) mod recompute {
    use hybrid_base::Vec3;
    use hybrid_world::entity::EntityId;

    /// The path checks of the navigating mobs for one batch of block changes ([`Level::block_batch`]).
    /// Between the changes of a batch nothing ticks, so no mob moves and no path advances: the
    /// checks are taken once, at the batch's first shape change, and kept up to date for the mobs
    /// the changes make recompute or delay. One batch of N changes reads each mob once instead of
    /// N times (the mob data is large and cold: a read is a cache miss).
    #[derive(Debug, Default)]
    pub(crate) struct PathBatch {
        pub(crate) built: bool,
        /// The pathing mobs in the set's order, with their check (`None`: no longer checked).
        pub(crate) checks: Vec<(EntityId, Option<(Vec3, f64)>)>,
    }
}
