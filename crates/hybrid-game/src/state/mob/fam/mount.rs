use hybrid_base::Vec3;

/// The kind state of the family's mobs (in [`super::Ext::Mount`]).
#[derive(Clone, Debug, Default, hybrid_macros::CutTracked)]
pub enum State {
    #[default]
    None,
    Camel(camel::Camel),
    HappyGhast(ghast::HappyGhast),
    Nautilus(nautilus::Nautilus),
    Allay(allay::Allay),
    CopperGolem(copper_golem::CopperGolem),
    Breeze(breeze::Breeze),
    Creaking(creaking::Creaking),
}

/// The family's goals (the adult happy ghast is the only one with goals; the others think
/// with their brain).
#[derive(Clone, Copy, Debug)]
pub enum Goal {
    /// Never runs.
    Idle,
    /// A goal of the adult happy ghast.
    Ghast(ghast::GhastGoal),
}

/// The family's brain behaviours (implemented in [`ai`]).
#[derive(Clone, Copy, Debug)]
pub enum Behavior {
    /// Never runs.
    Idle,
    /// `CamelAi.RandomSitting(minimalPoseTimeSec)`.
    CamelSitting { min_pose_ticks: i32 },
    /// `GoAndGiveItemsToTarget` of allays.
    GiveItems,
    /// `StayCloseToTarget` of allays.
    StayClose,
    /// `ChargeAttack` of nautiluses.
    Charge {
        speed: f32,
        zombie: bool,
        start: Vec3,
        velocity: Vec3,
    },
    /// The breeze's `Shoot`.
    BreezeShoot,
    /// The breeze's `LongJump`.
    BreezeLongJump,
    /// The breeze's `ShootWhenStuck`.
    BreezeShootWhenStuck,
    /// The breeze's `Slide`.
    BreezeSlide,
    /// The copper golem's `TransportItemsBetweenContainers`.
    GolemTransport(transport::Transport),
}

/// The family's brain sensors.
#[derive(Clone, Copy, Debug)]
pub enum Sensor {
    /// Never ticks.
    Idle,
    /// `BreezeAttackEntitySensor`.
    BreezeAttackEntity,
}
pub(crate) mod allay {
    use crate::item::ItemStack;
    use crate::state::block::sculk_vibration;
    use crate::state::block::sculk_vibration::VibrationData;
    use hybrid_base::{BlockPos, SectionPos};

    /// The allay part of a mob.
    #[derive(Clone, Debug, Default, PartialEq, hybrid_macros::CutTracked)]
    pub struct Allay {
        /// The one slot inventory (`SimpleContainer(1)`).
        pub inventory: crate::state::cut::Tracked<ItemStack>,
        /// `duplicationCooldown`.
        pub duplication_cooldown: i64,
        /// `DATA_DANCING`.
        pub dancing: bool,
        pub jukebox_pos: Option<BlockPos>,
        /// Paper's `forceDancing`: dances without a jukebox until a plugin stops it.
        pub force_dancing: bool,
        /// `vibrationData`.
        pub vibration: VibrationData,
        /// The source and projectile owner UUIDs of its vibrations (`VibrationInfo`).
        pub vibration_uuids: Option<Box<sculk_vibration::LoadedUuids>>,
        /// The section its two game event listeners are registered in.
        pub listener_section: Option<SectionPos>,
    }
}

pub(crate) mod breeze {
    /// The breeze part of a mob.
    #[derive(Clone, Debug, Default, PartialEq, hybrid_macros::CutTracked)]
    pub struct Breeze {
        /// `soundTick` of the whirl sound.
        pub sound_tick: i32,
        /// `jumpTrailStartedTick`.
        pub jump_trail: i32,
        /// `setDiscardFriction` during a long jump.
        pub discard_friction: bool,
        /// `positivesLeft` of the fight's `Sensor.wasEntityAttackableLastNTicks(body, 100)`.
        pub attackable_left: i32,
    }
}

pub(crate) mod camel {
    /// The camel part of a mob.
    #[derive(Clone, Debug, Default, PartialEq, hybrid_macros::CutTracked)]
    pub struct Camel {
        /// `DASH`.
        pub dash: bool,
        /// `LAST_POSE_CHANGE_TICK`: negative while sitting.
        pub last_pose_change_tick: i64,
        pub dash_cooldown: i32,
        /// `AbstractHorse` flags (`DATA_ID_FLAGS`): tame 2, bred 8, eating 16.
        pub horse_flags: u8,
        /// `Temper`.
        pub temper: i32,
        /// `eatingCounter`.
        pub eating_counter: i32,
        /// `yHeadRotO` and `xRotO`: the head yaw and pitch at the start of the last tick, which a
        /// new rider takes (`AbstractHorse.addPassenger`).
        pub view_rot_o: [f32; 2],
    }
}

pub(crate) mod copper_golem {
    use hybrid_base::BlockPos;

    /// `WeatheringCopper.WeatherState`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Weather {
        #[default]
        Unaffected,
        Exposed,
        Weathered,
        Oxidized,
    }

    /// `CopperGolemState`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum GolemState {
        #[default]
        Idle,
        GettingItem,
        GettingNoItem,
        DroppingItem,
        DroppingNoItem,
    }

    /// The copper golem part of a mob.
    #[derive(Clone, Debug, Default, PartialEq, hybrid_macros::CutTracked)]
    pub struct CopperGolem {
        pub weather: Weather,
        pub state: GolemState,
        /// `nextWeatheringTick`.
        pub next_weathering_tick: i64,
        /// `TRANSPORT_ITEMS_COOLDOWN_TICKS` set in the constructor.
        pub transport_cooldown: i32,
        /// `openedChestPos` with the container whose lid it opened.
        pub opened_chest: Option<(
            BlockPos,
            crate::state::block::container::access::ContainerRef,
        )>,
        /// `lastLightningBoltUUID`, as the bolt's network id (0: none).
        pub last_lightning_bolt: i32,
    }
}

pub(crate) mod creaking {
    use hybrid_base::{BlockPos, Vec3};
    use hybrid_world::entity::EntityId;

    /// How the heart of a creaking was destroyed (`removeProtector(damageSource)`): the creaking
    /// dies by this source on its next tick (the level cannot run the mob's death itself).
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum HeartDeath {
        /// `damageSources().playerAttack(player)`: a player broke the heart.
        Player(EntityId),
        /// `ServerExplosion.getDamageSource()`: an explosion broke it.
        Explosion {
            source: Option<EntityId>,
            indirect: Option<EntityId>,
            center: Vec3,
        },
    }

    /// The creaking part of a mob.
    #[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
    pub struct Creaking {
        /// `CAN_MOVE`.
        pub can_move: bool,
        /// `IS_ACTIVE`.
        pub active: bool,
        /// `IS_TEARING_DOWN`.
        pub tearing_down: bool,
        /// `HOME_POS`: the creaking heart it belongs to.
        pub home: Option<BlockPos>,
        pub attack_animation: i32,
        pub invulnerability_animation: i32,
        pub player_stuck_counter: i32,
        /// The player it is activated for (`ATTACK_TARGET`).
        pub target: Option<EntityId>,
        /// `creakingDeathEffects` the heart asked for.
        pub pending_death: Option<HeartDeath>,
    }
}

pub(crate) mod ghast {
    use hybrid_world::entity::EntityId;

    /// The happy ghast part of a mob.
    #[derive(Clone, Debug, Default, PartialEq, hybrid_macros::CutTracked)]
    pub struct HappyGhast {
        pub leash_holder_time: i32,
        /// `serverStillTimeout`.
        pub still_timeout: i32,
        /// `IS_LEASH_HOLDER`.
        pub leash_holder: bool,
        /// `GhastMoveControl.floatDuration`.
        pub float_duration: i32,
    }

    /// A goal of the adult.
    #[derive(Clone, Copy, Debug)]
    pub enum GhastGoal {
        /// `HappyGhastFloatGoal`.
        Float,
        /// `TemptGoal.ForNonPathfinders(this, 1.0, ..., false, 7.0)`.
        Tempt {
            player: Option<EntityId>,
            calm_down: i32,
        },
        /// `Ghast.RandomFloatAroundGoal(this, 16)`.
        RandomFloat,
    }
}

pub(crate) mod nautilus {
    /// The nautilus part of a mob.
    #[derive(Clone, Debug, Default, PartialEq, hybrid_macros::CutTracked)]
    pub struct Nautilus {
        /// `DASH`.
        pub dash: bool,
        pub dash_cooldown: i32,
        /// The zombie nautilus variant (`minecraft:zombie_nautilus_variant` id: 0 temperate,
        /// 1 warm).
        pub variant: i32,
    }
}

pub(crate) mod transport {
    use hybrid_base::BlockPos;
    use hybrid_data::block::BlockState;

    /// `TransportItemState`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Phase {
        #[default]
        Travelling,
        Queuing,
        Interacting,
    }

    /// `ContainerInteractionState`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Reached {
        PickupItem,
        PickupNoItem,
        PlaceItem,
        PlaceNoItem,
    }

    /// The behaviour's own state (it survives stops, like the Java instance).
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct Transport {
        /// `target`: the container's position and the state it had when chosen.
        pub target: Option<(BlockPos, BlockState)>,
        /// `state`.
        pub phase: Phase,
        /// `interactionState`.
        pub interaction: Option<Reached>,
        /// `ticksSinceReachingTarget`.
        pub ticks: i32,
    }
}
