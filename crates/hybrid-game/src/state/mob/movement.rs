use crate::rules::Difficulty;
use crate::state::mob::common::MoveToBlock;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::BlockId;

/// Which positions a wandering goal picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WanderMode {
    /// `RandomStrollGoal`: `DefaultRandomPos.getPos(mob, 10, 7)`.
    Stroll,
    /// `RandomSwimmingGoal`: `BehaviorUtils.getRandomSwimmablePos(mob, 10, 7)`.
    Swim,
    /// `WaterAvoidingRandomFlyingGoal`: hovering above the ground ahead, else air or water.
    Fly,
}

/// The state of a door goal (`DoorInteractGoal`).
#[derive(Clone, Copy, Debug)]
pub struct DoorState {
    pub pos: BlockPos,
    pub has_door: bool,
    pub passed: bool,
    pub open_dir_x: f32,
    pub open_dir_z: f32,
}

/// The sounds of a block removing goal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoveSounds {
    /// No sounds (`RemoveBlockGoal`).
    None,
    /// `ZombieAttackTurtleEggGoal`: `zombie.destroy_egg` while trampling,
    /// `turtle_egg.break` at the end.
    ZombieEgg,
}

/// A shared movement goal with its state.
#[derive(Clone, Copy, Debug)]
pub enum MoveGoal {
    /// `RandomStrollGoal(mob, speed, interval, checkNoActionTime)` and its subclasses.
    Wander {
        mode: WanderMode,
        speed: f64,
        interval: i32,
        check_no_action_time: bool,
        force: bool,
        wanted: Vec3,
    },
    /// `TryFindLiquidGoal(mob, WATER or LAVA)`.
    TryFindLiquid { lava: bool },
    /// `BreathAirGoal` (not interruptable).
    BreathAir,
    /// `ClimbOnTopOfPowderSnowGoal`.
    ClimbOnTopOfPowderSnow,
    /// `OpenDoorGoal(mob, closeDoorAfter)`.
    OpenDoor {
        door: DoorState,
        close: bool,
        forget_time: i32,
    },
    /// `BreakDoorGoal(mob, seconds, validDifficulties)`.
    BreakDoor {
        door: DoorState,
        break_time: i32,
        last_progress: i32,
        door_break_time: i32,
        valid: fn(Difficulty) -> bool,
    },
    /// `RemoveBlockGoal(block, mob, speed, verticalSearchRange)`.
    RemoveBlock {
        mtb: MoveToBlock,
        block: BlockId,
        ticks_since_reached: i32,
        sounds: RemoveSounds,
        accepted_distance: f64,
    },
}
