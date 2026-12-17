use crate::mob_kind::Kind;
use crate::state::callback::Tick;
use crate::state::mob::brain::memory::{MemoryStatus, MemoryType};
use hybrid_base::BlockPos;
use hybrid_world::entity::EntityId;

/// `Behavior.Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Stopped,
    Running,
}

/// A condition on the ticking mob.
pub type Cond = fn(&mut Tick<'_, '_>) -> bool;

/// A condition on another entity.
pub type EntityPred = fn(&Tick<'_, '_>, EntityId) -> bool;

/// Finds a target for the ticking mob.
pub type Finder = fn(&mut Tick<'_, '_>) -> Option<EntityId>;

/// Where a stroll goes (`RandomStroll.stroll`, `swim`, `fly`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrollMode {
    /// `LandRandomPos.getPos(h, v)`; `from_water` false skips it in water.
    Land { from_water: bool },
    /// `getTargetSwimPos`, only in water.
    Swim,
    /// `AirAndWaterRandomPos` towards the view direction.
    Fly,
}

/// Where a panicking animal flees (`AnimalPanic` position getter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanicMode {
    /// `LandRandomPos.getPos(5, 4)`.
    Land,
    /// `AirAndWaterRandomPos.getPos(5, 4, flyHeight, ...)`.
    Fly(i32),
}

/// A behaviour with its state.
#[derive(Clone, Copy, Debug)]
pub enum Behavior {
    /// `GateBehavior(entry, exitErased, order, running)` and `RunOne` (shuffled, run one).
    Gate {
        entry: &'static [(MemoryType, MemoryStatus)],
        exit: &'static [MemoryType],
        shuffled: bool,
        run_one: bool,
    },
    /// `TriggerGate.triggerGate`: a one shot that triggers its children.
    TriggerGate { shuffled: bool, run_one: bool },
    /// `BehaviorBuilder.triggerIf(predicate, behaviour)`: the child triggers when it holds.
    TriggerIf(Cond),
    /// `BehaviorBuilder.triggerIf(predicate)` alone.
    Check(Cond),
    /// `BehaviorBuilder.sequence(first, second)`: the children trigger in order.
    Sequence,
    /// `Swim(chance)`.
    Swim { chance: f32 },
    /// `LookAtTargetSink(min, max)`.
    LookAtTargetSink,
    /// `MoveToTargetSink(min, max)`.
    MoveToTargetSink {
        cooldown: i32,
        has_path: bool,
        last_target: Option<BlockPos>,
        speed: f32,
    },
    /// `CountDownCooldownTicks(memory)`.
    CountDownCooldown(MemoryType),
    /// `StartAttacking.create(condition, finder)`.
    StartAttacking { cond: Option<Cond>, finder: Finder },
    /// `StopAttackingIfTargetInvalid.create(stopWhen, onErased, tired)`.
    StopAttackingIfTargetInvalid {
        stop_when: Option<fn(&mut Tick<'_, '_>, EntityId) -> bool>,
        on_erased: Option<fn(&mut Tick<'_, '_>, EntityId)>,
        tired: bool,
    },
    /// `SetWalkTargetFromAttackTargetIfTargetOutOfReach(speed)`.
    WalkToAttackTarget {
        speed: f32,
        speed_fn: Option<fn(&Tick<'_, '_>) -> f32>,
    },
    /// `MeleeAttack.create(condition, cooldown)`.
    MeleeAttack { cond: Option<Cond>, cooldown: i32 },
    /// `SetEntityLookTarget.create(predicate, maxDist)`.
    LookAtEntity {
        filter: Option<EntityPred>,
        max_dist: f32,
    },
    /// `SetEntityLookTargetSometimes.create(maxDist, interval, predicate)`.
    LookAtEntitySometimes {
        filter: Option<EntityPred>,
        max_dist: f32,
        min: i32,
        max: i32,
        ticks: i32,
    },
    /// `RandomStroll`.
    Stroll {
        speed: f32,
        h: i32,
        v: i32,
        mode: StrollMode,
    },
    /// `SetWalkTargetFromLookTarget.create(condition, speed, closeEnough)`.
    WalkToLookTarget {
        cond: Option<Cond>,
        speed: f32,
        close: i32,
        speed_fn: Option<fn(&Tick<'_, '_>) -> f32>,
    },
    /// `DoNothing(min, max)`.
    DoNothing,
    /// `AnimalPanic(speed, ...)`.
    AnimalPanic {
        speed: f32,
        mode: PanicMode,
        /// The damage type tag bits that cause panic.
        causes: u64,
        /// Run before `start` (`ArmadilloPanic`, the sniffer's reset).
        on_start: Option<fn(&mut Tick<'_, '_>)>,
    },
    /// `AnimalMakeLove(partner, speed, closeEnough)`.
    AnimalMakeLove {
        partner: Kind,
        speed: f32,
        close: i32,
        spawn_at: i64,
        on_start: Option<fn(&mut Tick<'_, '_>)>,
    },
    /// `FollowTemptation(speed, closeEnough, lookInTheEyes)`.
    FollowTemptation {
        speed: fn(&Tick<'_, '_>) -> f32,
        close: f64,
        look_eyes: bool,
        close_fn: Option<fn(&Tick<'_, '_>) -> f64>,
        on_start: Option<fn(&mut Tick<'_, '_>)>,
    },
    /// `BabyFollowAdult.create(range, speed, memory, targetEye)`.
    BabyFollowAdult {
        min: i32,
        max: i32,
        speed: f32,
        memory: MemoryType,
        target_eye: bool,
        speed_fn: Option<fn(&Tick<'_, '_>) -> f32>,
    },
    /// `BecomePassiveIfMemoryPresent.create(memory, duration)`.
    BecomePassive { memory: MemoryType, duration: i32 },
    /// `EraseMemoryIf.create(predicate, memory)`.
    EraseMemoryIf { cond: Cond, memory: MemoryType },
    /// `CopyMemoryWithExpiry.create(predicate, source, target, duration)`.
    CopyMemoryWithExpiry {
        cond: Cond,
        source: MemoryType,
        target: MemoryType,
        min: i32,
        max: i32,
    },
    /// `GoToWantedItem.create(predicate, speed, interrupt, maxDist)`.
    GoToWantedItem {
        cond: Option<Cond>,
        speed: f32,
        interrupt: bool,
        max_dist: i32,
    },
    /// `SetWalkTargetAwayFrom.pos/entity(memory, speed, distance, interrupt)`.
    WalkAwayFrom {
        memory: MemoryType,
        speed: f32,
        distance: i32,
        interrupt: bool,
    },
    /// `StopBeingAngryIfTargetDead`.
    StopBeingAngryIfTargetDead,
    /// `InteractWithDoor.create()`: opens the doors on the path and closes them behind.
    InteractWithDoor {
        last_node: Option<BlockPos>,
        cooldown: i32,
    },
    /// `TryFindLand.create(range, speed)`.
    TryFindLand {
        range: i32,
        speed: f32,
        next_ok: i64,
    },
    /// `TryFindLiquid.create(range, speed, WATER)`.
    TryFindWater {
        range: i32,
        speed: f32,
        next_ok: i64,
    },
    /// `RandomLookAround(interval, maxYaw, minPitch, maxPitch)`.
    RandomLookAround {
        min: i32,
        max: i32,
        max_yaw: f32,
        min_pitch: f32,
        max_pitch: f32,
    },
    /// `StrollToPoi.create(memory, speed, closeEnough, maxDistance)`.
    StrollToPoi {
        memory: MemoryType,
        speed: f32,
        close: i32,
        max_dist: i32,
        next_ok: i64,
    },
    /// `StrollAroundPoi.create(memory, speed, maxDistance)`.
    StrollAroundPoi {
        memory: MemoryType,
        speed: f32,
        max_dist: i32,
        next_ok: i64,
    },
    /// `InteractWith.of(type, range, memory, speed, stopDistance)`.
    InteractWith {
        filter: EntityPred,
        range: i32,
        memory: MemoryType,
        speed: f32,
        stop: i32,
    },
    /// `SetLookAndInteract.create(type, range)`.
    SetLookAndInteract { filter: EntityPred, range: i32 },
    /// `GoToTargetLocation.create(memory, closeEnough, speed)`.
    GoToTargetLocation {
        memory: MemoryType,
        close: i32,
        speed: f32,
    },
    /// `BackUpIfTooClose.create(distance, strafeSpeed)`.
    BackUpIfTooClose { distance: i32, speed: f32 },
    /// `Mount.create(speed)`.
    Mount { speed: f32 },
    /// `DismountOrSkipMounting.create(maxDist, dontRideIf)`.
    Dismount {
        max_dist: i32,
        dont_ride_if: fn(&mut Tick<'_, '_>, EntityId) -> bool,
    },
    /// A family behaviour.
    Fam(FamBehavior),
}

/// A family behaviour.
#[derive(Clone, Copy, Debug)]
pub enum FamBehavior {
    Brainy(crate::state::mob::fam::brainy::Behavior),
    Mount(crate::state::mob::fam::mount::Behavior),
    Village(crate::state::mob::fam::village::ai::Behavior),
    Warden(crate::state::mob::boss::warden::ai::Behavior),
}
