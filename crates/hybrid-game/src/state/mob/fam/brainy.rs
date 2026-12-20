use crate::item::ItemStack;
use hybrid_base::BlockPos;
use hybrid_world::entity::EntityId;

/// The kind state of the family's mobs (in [`super::Ext::Brainy`]); each kind uses its
/// fields.
#[derive(Clone, Debug, Default, hybrid_macros::CutTracked)]
pub struct State {
    /// `attackAnimationRemainingTicks` (hoglins, zoglins).
    pub attack_anim: i32,
    /// `timeInOverworld` (piglins, brutes, hoglins).
    pub time_in_overworld: i32,
    /// `DATA_IMMUNE_TO_ZOMBIFICATION`.
    pub immune_to_zombification: bool,
    /// `cannotBeHunted` (hoglins), `cannotHunt` (piglins).
    pub cannot_hunt: bool,
    /// The piglin inventory (`SimpleContainer(8)`).
    pub inventory: crate::state::cut::Tracked<Vec<ItemStack>>,
    /// `DATA_IS_CHARGING_CROSSBOW`.
    pub charging_crossbow: bool,
    /// The loading sounds the crossbow played (piglins).
    pub crossbow_sounds: crate::state::crossbow::UseFlags,
    /// `DATA_IS_DANCING`.
    pub dancing: bool,
    /// `DATA_IS_SCREAMING_GOAT`, `DATA_HAS_LEFT_HORN`, `DATA_HAS_RIGHT_HORN`.
    pub screaming: bool,
    pub left_horn: bool,
    pub right_horn: bool,
    /// `lowerHeadTick` of goats.
    pub lower_head_tick: i32,
    /// Variant index (axolotl variant, frog variant registry id).
    pub variant: i32,
    /// `DATA_PLAYING_DEAD`.
    pub playing_dead: bool,
    /// `FROM_BUCKET`.
    pub from_bucket: bool,
    /// The frog's tongue target (`DATA_TONGUE_TARGET`).
    pub tongue_target: Option<EntityId>,
    /// The tadpole's own age (`Tadpole.age`).
    pub tadpole_age: i32,
    /// Armadillo state (0 idle, 1 rolling, 2 scared, 3 unrolling) and `inStateTicks`.
    pub armadillo_state: u8,
    pub in_state_ticks: i64,
    /// `scuteTime` (armadillos), `dropSeedAtTick` (sniffers).
    pub scute_time: i32,
    /// Sniffer state (0 idling, 1 feeling happy, 2 scenting, 3 sniffing, 4 searching, 5 digging,
    /// 6 rising).
    pub sniffer_state: u8,
    pub drop_seed_at_tick: i32,
    /// `LongJumpToRandomPos.jumpCandidates` and the not preferred ones of frogs.
    pub jump_candidates: Vec<(BlockPos, i32)>,
    pub not_preferred: Vec<(BlockPos, i32)>,
    /// A frog's amphibious path search ran: `AmphibiousNodeEvaluator.prepare` set the water
    /// path cost to 0 and `done` does not restore it. Not saved.
    pub water_malus_cleared: bool,
    /// The frog's tongue target as wire value (network id + 1, 0 for none).
    pub tongue_net_id: i32,
    /// The air supply before `baseTick` (axolotls drying out).
    pub pre_air: i32,
    /// A piglin's own barter currency besides gold ingots (Paper's `allowedBarterItems`,
    /// saved as `Bukkit.BarterList` with the foreign keys).
    pub barter_items: Vec<u16>,
    /// A piglin's own loved items besides `#piglin_loved` (Paper's `interestItems`, saved as
    /// `Bukkit.InterestList`).
    pub interest_items: Vec<u16>,
}

/// The family's goals (brain mobs have none).
#[derive(Clone, Copy, Debug)]
pub enum Goal {
    /// Never runs.
    Idle,
}

// --- Brain plug-ins (`brain::behavior::FamBehavior`, `brain::sensor::FamSensor`) ---------

/// The family's brain behaviours.
#[derive(Clone, Copy, Debug)]
pub enum Behavior {
    Piglin(piglin::Behavior),
    Goat(goat::Behavior),
    Axolotl(axolotl::Behavior),
    Frog(frog::Behavior),
    Armadillo(armadillo::Behavior),
    Sniffer(sniffer::Behavior),
}

/// The family's brain sensors.
#[derive(Clone, Copy, Debug)]
pub enum Sensor {
    /// `PIGLIN_SPECIFIC_SENSOR`.
    PiglinSpecific,
    /// `PIGLIN_BRUTE_SPECIFIC_SENSOR`.
    PiglinBruteSpecific,
    /// `HOGLIN_SPECIFIC_SENSOR`.
    HoglinSpecific,
    /// `AXOLOTL_ATTACKABLES`.
    AxolotlAttackables,
    /// `FROG_ATTACKABLES`.
    FrogAttackables,
}
pub(crate) mod armadillo {
    /// The armadillo behaviours.
    #[derive(Clone, Copy, Debug)]
    pub enum Behavior {
        /// `ARMADILLO_ROLLING_OUT`.
        RollingOut,
        /// `ArmadilloBallUp`.
        BallUp {
            peek_timer: i32,
            danger_was_around: bool,
        },
    }
}

pub(crate) mod axolotl {
    /// The axolotl behaviours.
    #[derive(Clone, Copy, Debug)]
    pub enum Behavior {
        PlayDead,
        ValidatePlayDead,
    }
}

pub(crate) mod frog {
    /// The frog behaviours.
    #[derive(Clone, Copy, Debug)]
    pub enum Behavior {
        /// `Croak`.
        Croak { counter: i32 },
        /// `ShootTongue`: state 0 move to target, 1 catch, 2 eat, 3 done.
        ShootTongue {
            state: u8,
            eat_timer: i32,
            path_counter: i32,
        },
        /// `TryLaySpawnOnFluidNearLand(FROGSPAWN)`.
        LaySpawn,
        /// `TryFindLandNearLiquid.create(range, speed, FROG_TRIES_TO_FIND_LAND_NEAR)`.
        FindLandNearWater {
            range: i32,
            speed: f32,
            next_ok: i64,
        },
    }
}

pub(crate) mod goat {
    use hybrid_base::{BlockPos, Vec3};
    use hybrid_world::entity::EntityId;

    /// Which jumper's sounds and landing rules a long jump uses.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Jumper {
        Goat,
        Frog,
    }

    /// The goat behaviours (and the long jumps frogs share).
    #[derive(Clone, Copy, Debug)]
    pub enum Behavior {
        /// `PrepareRamNearestTarget`.
        PrepareRam {
            candidate: Option<(BlockPos, BlockPos, EntityId)>,
            reached_at: Option<i64>,
        },
        /// `RamTarget`.
        Ram { direction: Vec3 },
        /// `LongJumpMidJump(timeBetween, landingSound)`.
        MidJump { jumper: Jumper },
        /// `LongJumpToRandomPos` / `LongJumpToPreferredBlock`.
        LongJump {
            jumper: Jumper,
            initial: Option<Vec3>,
            chosen: Option<Vec3>,
            tries: i32,
            prepare_start: i64,
            wanting_preferred: bool,
        },
    }
}

pub(crate) mod piglin {
    /// The piglin behaviours.
    #[derive(Clone, Copy, Debug)]
    pub enum Behavior {
        StopHoldingItemIfNoLongerAdmiring,
        StartAdmiringItemIfSeen {
            duration: i32,
        },
        StartCelebratingIfTargetDead {
            duration: i32,
        },
        StartHuntingHoglin,
        RememberIfHoglinWasKilled,
        StopAdmiringIfItemTooFarAway {
            distance: i32,
        },
        StopAdmiringIfTired {
            max: i32,
            disable: i32,
        },
        /// `babySometimesRideBabyHoglin`: `CopyMemoryWithExpiry` with its ticker.
        BabyRideBabyHoglin {
            ticks: i32,
        },
        /// `CrossbowAttack`: state 0 uncharged, 1 charging, 2 charged, 3 ready.
        CrossbowAttack {
            state: u8,
            delay: i32,
        },
        SpearApproach {
            speed: f64,
            distance_sqr: f32,
        },
        SpearAttack {
            charge: f64,
            reposition: f64,
            radius_sqr: f32,
        },
        SpearRetreat {
            speed: f64,
        },
    }
}

pub(crate) mod sniffer {
    /// The sniffer behaviours.
    #[derive(Clone, Copy, Debug)]
    pub enum Behavior {
        Digging,
        FeelingHappy,
        FinishedDigging,
        Scenting,
        Searching,
        Sniffing,
    }
}
