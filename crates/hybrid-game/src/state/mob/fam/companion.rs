use crate::item::ItemStack;
use crate::state::mob::common::CommonGoal;
use hybrid_base::Vec3;
use hybrid_world::entity::EntityId;

/// The kind state of the companion mobs (in [`super::Ext::Companion`]).
#[derive(Clone, Debug, Default, hybrid_macros::CutTracked)]
pub struct State {
    // --- `AbstractHorse` / `AbstractChestedHorse` / `Llama` ---
    /// `DATA_ID_FLAGS` (2 tamed, 8 bred, 16 eating, 32 standing, 64 mouth open).
    pub horse_flags: u8,
    pub temper: i32,
    pub eating_counter: i32,
    pub mouth_counter: i32,
    pub stand_counter: i32,
    /// `standAnim` and `standAnimO`: the rearing animation, which lifts and moves the rider.
    pub stand_anim: f32,
    pub stand_anim_o: f32,
    /// `yHeadRotO` and `xRotO`: the head yaw and pitch at the start of the last tick
    /// (`getViewYRot(0)`, `getViewXRot(0)`), which a new rider takes (`addPassenger`).
    pub view_rot_o: [f32; 2],
    pub sprint_counter: i32,
    /// `AbstractHorse.gallopSoundCounter`.
    pub gallop_counter: i32,
    /// `allowStandSliding`.
    pub stand_sliding: bool,
    /// `AbstractChestedHorse.hasChest`.
    pub chest: bool,
    /// The mount inventory (`inventory`, without the equipment slots).
    pub inventory: crate::state::cut::Tracked<Vec<ItemStack>>,
    /// `Llama.strength` (1–5).
    pub strength: i32,
    pub did_spit: bool,
    pub caravan_head: Option<EntityId>,
    pub caravan_tail: Option<EntityId>,
    /// `SkeletonHorse.isTrap` and `trapTime`.
    pub trap: bool,
    pub trap_time: i32,
    /// `TraderLlama.despawnDelay`.
    pub despawn_delay: i32,
    // --- Tamable animals ---
    /// `DATA_COLLAR_COLOR` (dye id; red = 14).
    pub collar: u8,
    /// Index into the `*_sound_variant` registry.
    pub sound_variant: u8,
    /// `Wolf.isInterested` (begging).
    pub interested: bool,
    pub wet: bool,
    pub shaking: bool,
    pub shake_anim: f32,
    /// `Cat.isLying`, `isRelaxStateOne`.
    pub lying: bool,
    pub relax_one: bool,
    /// `Ocelot.isTrusting`.
    pub trusting: bool,
    // --- Fox ---
    /// `DATA_FLAGS_ID` of the fox (1 sitting, 4 crouching, 8 interested, 16 pouncing,
    /// 32 sleeping, 64 faceplanted, 128 defending).
    pub fox_flags: u8,
    pub trusted: [Option<u128>; 2],
    pub ticks_since_eaten: i32,
    /// The effects of the food in the mouth are running (`finishUsingItem`).
    pub eating: bool,
    /// `crouchAmount`: grows by 0.2 a tick while crouching, up to 5 (`isFullyCrouched`).
    pub crouch_amount: f32,
    // --- Panda ---
    pub main_gene: u8,
    pub hidden_gene: u8,
    /// `DATA_ID_FLAGS` (2 sneezing, 4 rolling, 8 sitting, 16 on back).
    pub panda_flags: u8,
    pub unhappy: i32,
    pub sneeze: i32,
    pub eat: i32,
    pub roll_counter: i32,
    /// `rollDelta` (x, z).
    pub roll_delta: (f64, f64),
    /// `gotBamboo`, `didBite`: the hurt-by goal lets go of the target.
    pub got_bamboo: bool,
    pub did_bite: bool,
    // --- Polar bear ---
    pub standing: bool,
    pub warning_sound_ticks: i32,
    // --- Rabbit ---
    pub more_carrot_ticks: i32,
    pub jump_ticks: i32,
    pub jump_duration: i32,
    pub jump_delay_ticks: i32,
    pub was_on_ground: bool,
    // --- Parrot ---
    pub flap: f32,
}

/// A guard on a shared goal (the subclasses that only add a condition).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cond {
    /// `NonTameRandomTargetGoal`: only while not tamed.
    NotTame,
    /// Only while not trusting (ocelots avoid players).
    NotTrusting,
    /// Only adults.
    NotBaby,
}

/// The family's goals.
#[derive(Clone, Copy, Debug)]
pub enum Goal {
    /// Never runs.
    Idle,
    /// A shared goal behind a condition.
    Guard(Cond, CommonGoal),
    /// `TamableAnimal.TamableAnimalPanicGoal` (and the plain `PanicGoal` with the
    /// environmental causes): `env_only` panics only from fire, lava, freezing and the like.
    TamePanic {
        speed: f64,
        env_only: bool,
        pos: Vec3,
    },
    Horse(horse::Goal),
    Llama(llama::Goal),
    Wolf(wolf::Goal),
    Feline(feline::Goal),
    Parrot(parrot::Goal),
    Fox(fox::Goal),
    Panda(panda::Goal),
    Bear(polar_bear::Goal),
    Rabbit(rabbit::Goal),
    /// `ClimbOnTopOfPowderSnowGoal` (rabbits and foxes).
    ClimbPowderSnow,
}
pub(crate) mod feline {
    use crate::state::mob::common::MoveToBlock;
    use hybrid_base::{BlockPos, Vec3};
    use hybrid_world::entity::EntityId;

    /// The feline goals.
    #[derive(Clone, Copy, Debug)]
    pub enum Goal {
        /// `CatRelaxOnOwnerGoal`.
        RelaxOnOwner {
            owner: Option<EntityId>,
            goal_pos: Option<BlockPos>,
            on_bed_ticks: i32,
        },
        /// `CatLieOnBlockGoal`.
        LieOnBlock(MoveToBlock),
        /// `CatSitOnBlockGoal`.
        SitOnBlock(MoveToBlock),
        /// `OcelotAttackGoal`.
        Attack {
            target: Option<EntityId>,
            attack_time: i32,
        },
        /// `Cat.CatTemptGoal` (scares, only untamed cats, a selected player is not scary).
        CatTempt(Tempt),
        /// `Ocelot.OcelotTemptGoal` (scares while not trusting).
        OcelotTempt(Tempt),
    }

    /// The state of a feline `TemptGoal(canScare = true)`.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Tempt {
        pub(crate) player: Option<EntityId>,
        pub(crate) calm_down: i32,
        /// `px`, `py`, `pz`: the player's position while it is farther than 6 blocks.
        pub(crate) at: Vec3,
        /// `pRotX`, `pRotY`.
        pub(crate) rot: (f32, f32),
        /// `CatTemptGoal.selectedPlayer`.
        pub(crate) selected: Option<EntityId>,
    }
}

pub(crate) mod fox {
    use crate::state::mob::common::{CommonGoal, MoveToBlock};
    use crate::state::mob::goals::TargetState;
    use hybrid_base::{BlockPos, Vec3};
    use hybrid_world::entity::EntityId;

    /// The fox goals.
    #[derive(Clone, Copy, Debug)]
    pub enum Goal {
        /// `FoxFloatGoal` (clears the states).
        Float,
        /// `FaceplantGoal`.
        Faceplant { countdown: i32 },
        /// `FoxPanicGoal` (not while defending).
        Panic { pos: Vec3 },
        /// `AvoidEntityGoal` while not defending.
        Avoid(CommonGoal),
        /// `StalkPreyGoal`.
        StalkPrey,
        /// `FoxPounceGoal`.
        Pounce,
        /// `SeekShelterGoal`.
        SeekShelter { interval: i32, wanted: Vec3 },
        /// `FoxMeleeAttackGoal` guard (the melee itself is the shared goal).
        Sleep { countdown: i32 },
        /// `FoxStrollThroughVillageGoal`: the reduced interval and the wanted village spot.
        StrollThroughVillage {
            interval: i32,
            wanted: Option<BlockPos>,
        },
        /// `FoxEatBerriesGoal`.
        EatBerries { base: MoveToBlock, waited: i32 },
        /// `FoxSearchForItemsGoal`.
        SearchForItems,
        /// `PerchAndSearchGoal`.
        PerchAndSearch {
            rel_x: f64,
            rel_z: f64,
            look_time: i32,
            looks_remaining: i32,
        },
        /// `DefendTrustedTargetGoal`.
        DefendTrusted {
            state: TargetState,
            timestamp: i32,
            found: Option<EntityId>,
        },
    }
}

pub(crate) mod horse {
    use hybrid_base::Vec3;

    /// The horse goals.
    #[derive(Clone, Copy, Debug)]
    pub enum Goal {
        /// `RunAroundLikeCrazyGoal`: an untamed horse with a rider bucks until tamed.
        RunAround { speed: f64, pos: Vec3 },
        /// `RandomStandGoal`.
        RandomStand { next_stand: i32 },
        /// `SkeletonTrapGoal`.
        SkeletonTrap,
    }
}

pub(crate) mod llama {
    use crate::state::mob::goals::TargetState;
    use hybrid_world::entity::EntityId;

    /// The llama goals.
    #[derive(Clone, Copy, Debug)]
    pub enum Goal {
        /// `LlamaFollowCaravanGoal`.
        FollowCaravan { speed: f64, dist_check: i32 },
        /// `LlamaAttackWolfGoal`: untamed wolves within a quarter of the follow range.
        AttackWolf {
            state: TargetState,
            found: Option<EntityId>,
        },
        /// `TraderLlamaDefendWanderingTraderGoal`.
        DefendTrader {
            state: TargetState,
            timestamp: i32,
            found: Option<EntityId>,
        },
    }
}

pub(crate) mod panda {
    use crate::state::mob::common::CommonGoal;
    use hybrid_base::Vec3;

    /// The panda goals.
    #[derive(Clone, Copy, Debug)]
    pub enum Goal {
        /// `PandaPanicGoal` (environmental causes; ends when sitting).
        Panic { pos: Vec3 },
        /// `PandaBreedGoal`'s bamboo check before the shared breed goal.
        BreedCheck { unhappy_cooldown: i32 },
        /// `PandaAvoidGoal` (worried pandas).
        Avoid(CommonGoal),
        /// `PandaSitGoal`.
        Sit { cooldown: i32 },
        /// `PandaLieOnBackGoal`.
        LieOnBack { cooldown: i32 },
        /// `PandaSneezeGoal`.
        Sneeze,
        /// `PandaRollGoal`.
        Roll,
    }
}

pub(crate) mod parrot {
    use hybrid_base::Vec3;
    use hybrid_world::entity::EntityId;

    /// The parrot goals.
    #[derive(Clone, Copy, Debug)]
    pub enum Goal {
        /// `ParrotWanderGoal` (`WaterAvoidingRandomFlyingGoal` preferring trees).
        Wander { speed: f64, wanted: Vec3 },
        /// `FollowMobGoal(mob, 1.0, 3.0, 7.0)`.
        FollowMob {
            following: Option<EntityId>,
            recalc: i32,
        },
        /// `LandOnOwnersShoulderGoal`.
        LandOnShoulder {
            /// `isSittingOnShoulder`.
            sitting: bool,
        },
    }
}

pub(crate) mod polar_bear {
    use crate::state::mob::goals::TargetState;
    use hybrid_base::Vec3;
    use hybrid_world::entity::EntityId;

    /// The polar bear goals.
    #[derive(Clone, Copy, Debug)]
    pub enum Goal {
        /// `PanicGoal` (any cause for cubs, environmental for adults).
        Panic { pos: Vec3 },
        /// `PolarBearAttackPlayersGoal`: adults near cubs attack players within half the range.
        AttackPlayers {
            state: TargetState,
            found: Option<EntityId>,
        },
    }
}

pub(crate) mod rabbit {
    use crate::state::mob::common::{CommonGoal, MoveToBlock};
    use hybrid_base::Vec3;

    /// The rabbit goals.
    #[derive(Clone, Copy, Debug)]
    pub enum Goal {
        /// `RabbitPanicGoal`.
        Panic { pos: Vec3 },
        /// `RabbitAvoidEntityGoal` (not for killer bunnies).
        Avoid(CommonGoal),
        /// `RaidGardenGoal`.
        RaidGarden {
            base: MoveToBlock,
            wants_to_raid: bool,
            can_raid: bool,
        },
    }
}

pub(crate) mod wolf {
    use crate::state::mob::common::CommonGoal;
    use hybrid_world::entity::EntityId;

    /// The wolf goals.
    #[derive(Clone, Copy, Debug)]
    pub enum Goal {
        /// `WolfAvoidEntityGoal` (untamed wolves flee strong llamas).
        AvoidLlama(CommonGoal),
        /// `BegGoal`.
        Beg {
            player: Option<EntityId>,
            look_time: i32,
        },
    }
}
