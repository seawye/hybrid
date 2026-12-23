use crate::state::mob::common::MoveToBlock;
use hybrid_base::{BlockPos, Vec3};
use hybrid_world::entity::EntityId;

/// The kind state of the family's mobs (in [`super::Ext::Wildlife`]). One flat record: each
/// kind uses its own fields.
#[derive(Clone, Debug, hybrid_macros::CutTracked)]
pub struct State {
    /// The air supply before `baseTick` (`WaterAnimal.handleAirSupply`).
    pub pre_air: i32,
    /// Was a baby last tick (turtles drop a scute when they grow up).
    pub was_baby: bool,
    // Fish.
    /// `Bucketable.fromBucket`.
    pub from_bucket: bool,
    /// `AbstractSchoolingFish.leader` and `schoolSize`.
    pub leader: Option<EntityId>,
    pub school_size: i32,
    /// Salmon size (0 small, 1 medium, 2 large), the packed tropical fish variant, the
    /// mooshroom type (0 red, 1 brown).
    pub variant: i32,
    /// `MushroomCow.lastLightningBoltUUID` (not saved).
    pub last_bolt: Option<u128>,
    /// `TropicalFish.isSchool`.
    pub is_school: bool,
    /// Pufferfish puff state, inflate counter and deflate timer.
    pub puff_state: i32,
    pub inflate_counter: i32,
    pub deflate_timer: i32,
    // Squids.
    pub tentacle_movement: f32,
    pub tentacle_speed: f32,
    pub rotate_speed: f32,
    pub movement_vector: Vec3,
    pub x_body_rot: f32,
    pub x_body_rot_o: f32,
    /// `yBodyRotO` (the body yaw after `baseTick`), for the ink's direction.
    pub y_body_rot_o: f32,
    /// `GlowSquid` dark ticks.
    pub dark_ticks: i32,
    // Dolphins.
    pub got_fish: bool,
    pub moistness: i32,
    pub treasure_pos: Option<BlockPos>,
    // Bees.
    /// `DATA_FLAGS_ID`: 2 rolling, 4 has stung, 8 has nectar.
    pub bee_flags: u8,
    pub time_since_sting: i32,
    pub ticks_without_nectar: i32,
    pub stay_out_of_hive: i32,
    pub crops_grown: i32,
    pub cooldown_hive: i32,
    pub cooldown_flower: i32,
    pub flower_pos: Option<BlockPos>,
    pub hive_pos: Option<BlockPos>,
    /// `BeeGoToHiveGoal.blacklistedTargets` (at most three, oldest first).
    pub hive_blacklist: Vec<BlockPos>,
    /// The nodes of `BeeGoToHiveGoal.lastPath`.
    pub hive_last_path: Option<Vec<crate::state::mob::path::PathNode>>,
    pub underwater_ticks: i32,
    pub pollinating: bool,
    // Turtles.
    pub home_pos: BlockPos,
    pub travel_pos: Option<BlockPos>,
    pub has_egg: bool,
    pub laying_egg: bool,
    pub lay_egg_counter: i32,
    pub going_home: bool,
    // Striders.
    pub suffocating: bool,
    // Golems.
    pub pumpkin: crate::state::cut::Tracked<bool>,
    pub player_created: bool,
    pub attack_animation: i32,
    pub offer_flower: i32,
    // Bats.
    pub resting: bool,
    pub bat_target: Option<BlockPos>,
    // Mooshrooms.
    /// `stew_effects`: the effect and its duration in ticks.
    pub stew_effects: Option<(hybrid_item::effect::MobEffect, i32)>,
}

/// The family's goals.
#[derive(Clone, Copy, Debug)]
pub enum Goal {
    /// Never runs.
    Idle,
    /// `RandomSwimmingGoal(mob, speed, interval)`; `fish` adds `FishSwimGoal`'s
    /// `canRandomSwim` (schooling followers do not swim on their own).
    Swim {
        speed: f64,
        interval: i32,
        fish: bool,
        wanted: Vec3,
    },
    /// `FollowFlockLeaderGoal`.
    FollowFlockLeader { recalc: i32, next_start: i32 },
    /// `PufferfishPuffGoal`.
    Puff,
    /// `SquidRandomMovementGoal`.
    SquidRandomMovement,
    /// `SquidFleeGoal`.
    SquidFlee { ticks: i32 },
    /// `TryFindWaterGoal`.
    TryFindWater,
    /// `BreathAirGoal`.
    BreathAir,
    /// `DolphinSwimToTreasureGoal`.
    DolphinSwimToTreasure {
        stuck: bool,
        /// Where the dolphin was when the search that still runs started.
        searching: Option<hybrid_base::BlockPos>,
    },
    /// `DolphinSwimWithPlayerGoal`.
    DolphinSwimWithPlayer {
        speed: f64,
        player: Option<EntityId>,
    },
    /// `DolphinJumpGoal(dolphin, interval)`.
    DolphinJump { interval: i32, breached: bool },
    /// `Dolphin.MoveToItemGoal`.
    DolphinMoveToItem { cooldown: i32 },
    /// `Dolphin.PlayWithItemsGoal`.
    DolphinPlayWithItems { cooldown: i32 },
    /// `FollowPlayerRiddenEntityGoal(mob, AbstractBoat.class)` (`nautilus` false) or
    /// `(mob, AbstractNautilus.class)`: no control flags.
    FollowRidden {
        nautilus: bool,
        following: Option<EntityId>,
        recalc: i32,
        in_direction: bool,
    },
    /// `MoveTowardsTargetGoal(mob, speed, within)`.
    MoveTowardsTarget {
        speed: f64,
        within: f32,
        target: Option<EntityId>,
        wanted: Vec3,
    },
    /// `TurtlePanicGoal`.
    TurtlePanic { speed: f64, pos: Vec3 },
    /// `TurtleBreedGoal`.
    TurtleBreed {
        speed: f64,
        partner: Option<EntityId>,
        love_time: i32,
    },
    /// `TurtleLayEggGoal`.
    TurtleLayEgg(MoveToBlock),
    /// `TurtleGoToWaterGoal`.
    TurtleGoToWater(MoveToBlock),
    /// `TurtleGoHomeGoal`.
    TurtleGoHome {
        speed: f64,
        stuck: bool,
        close_ticks: i32,
    },
    /// `TurtleTravelGoal`.
    TurtleTravel { speed: f64, stuck: bool },
    /// `TurtleRandomStrollGoal`.
    TurtleStroll {
        speed: f64,
        interval: i32,
        wanted: Vec3,
    },
    /// `StriderGoToLavaGoal`.
    StriderGoToLava(MoveToBlock),
    /// `BeePollinateGoal`.
    BeePollinate {
        successful: i32,
        last_sound: i32,
        hover: Vec3,
        has_hover: bool,
        ticks: i32,
    },
    /// `BeeGrowCropGoal`.
    BeeGrowCrop,
    /// `BeeWanderGoal`.
    BeeWander,
    /// `BeeGoToKnownFlowerGoal`.
    BeeGoToKnownFlower { travelling: i32 },
    /// `ValidateFlowerGoal` (its cooldown is rolled at construction).
    BeeValidateFlower { cooldown: i32, last_validate: i64 },
    /// `ValidateHiveGoal` (its cooldown is rolled at construction).
    BeeValidateHive { cooldown: i32, last_validate: i64 },
    /// `BeeEnterHiveGoal`.
    BeeEnterHive,
    /// `BeeLocateHiveGoal`.
    BeeLocateHive,
    /// `BeeGoToHiveGoal`.
    BeeGoToHive { travelling: i32, stuck: i32 },
    /// `GolemRandomStrollInVillageGoal(0.6)` and (`back`) `MoveBackToVillageGoal(0.6, false)`.
    GolemStroll {
        back: bool,
        speed: f64,
        interval: i32,
        wanted: Vec3,
    },
    /// `OfferFlowerGoal`.
    OfferFlower { target: Option<EntityId>, tick: i32 },
    /// `DefendVillageTargetGoal`: `candidate` is `potentialTarget`, kept between checks.
    DefendVillage {
        state: crate::state::mob::goals::TargetState,
        candidate: Option<EntityId>,
    },
}
