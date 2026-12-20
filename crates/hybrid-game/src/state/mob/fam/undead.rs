use crate::mob_kind::Kind;
use crate::state::MobData;
use crate::state::mob::common::CommonGoal;
use crate::state::mob::goals;
use crate::state::mob::goals::TargetState;
use skeletons::SkeletonState;
use hybrid_base::{BlockPos, Vec3};
use hybrid_world::entity::EntityId;

/// The kind state of the family's mobs (in [`super::Ext::Undead`]).
#[derive(Clone, Debug, Default, hybrid_macros::CutTracked)]
pub enum State {
    #[default]
    None,
    /// Boxed: the largest record of the family, it would size every mob's [`super::Ext`].
    Zombie(Box<zombies::ZombieState>),
    Skeleton(skeletons::SkeletonState),
    Arthropod(arthropods::ArthropodState),
    Cube(cubes::CubeState),
    Phantom(phantom::PhantomState),
}

/// The fields of a `MeleeAttackGoal` a family goal carries (a family goal can not hold a
/// [`goals::Goal`] itself).
#[derive(Clone, Copy, Debug)]
pub struct Melee {
    pub kind: goals::MeleeKind,
    pub speed: f64,
    pub follow_unseen: bool,
    /// `attackInterval`.
    pub interval: i32,
    pub(crate) pathed: Vec3,
    pub(crate) recalc: i32,
    pub(crate) attack_in: i32,
    pub(crate) last_can_use: i64,
    pub(crate) raise_arm: i32,
}

/// The fields of a `HurtByTargetGoal`.
#[derive(Clone, Copy, Debug)]
pub struct HurtBy {
    pub(crate) state: TargetState,
    pub(crate) timestamp: i32,
    pub(crate) alert: bool,
}

/// The family's goals.
#[derive(Clone, Copy, Debug)]
pub enum Goal {
    /// Never runs.
    Idle,
    /// `Drowned.DrownedAttackGoal`: the zombie attack while the target is fine to attack.
    DrownedMelee(Melee),
    /// `Drowned.DrownedTridentAttackGoal`.
    DrownedTrident(CommonGoal),
    /// `RangedZombie.RangedZombieRangedAttackGoal` of frostbites.
    FrostbiteRanged(CommonGoal),
    /// `Drowned.DrownedGoToWaterGoal`.
    DrownedGoToWater { speed: f64, wanted: Vec3 },
    /// `Drowned.DrownedGoToBeachGoal`.
    DrownedGoToBeach(crate::state::mob::common::MoveToBlock),
    /// `Drowned.DrownedSwimUpGoal`.
    DrownedSwimUp { speed: f64, stuck: bool },
    /// `HurtByTargetGoal(this, Drowned.class)`: damage by drowned does not count.
    HurtByIgnoringDrowned(HurtBy),
    /// `SpearUseGoal(mob, 1.0, 1.0, 10.0F, 2.0F)` of the zombies.
    SpearUse(zombies::spear::SpearUse),
    /// `MoveThroughVillageGoal(mob, 1.0, true, 4, canBreakDoors)` of the zombies.
    MoveThroughVillage { poi: BlockPos },
    /// The melee goal of a skeleton without a bow (`AbstractSkeleton.meleeGoal`).
    SkeletonMelee(Melee),
    /// `Spider.SpiderTargetGoal` for other targets than players.
    SpiderTarget(CommonGoal),
    /// `Silverfish.SilverfishWakeUpFriendsGoal`.
    SilverfishWakeUpFriends,
    /// `Silverfish.SilverfishMergeWithStoneGoal`.
    SilverfishMergeWithStone {
        wanted: Vec3,
        direction: u8,
        do_merge: bool,
    },
    /// `CubeMobFloatGoal`.
    CubeFloat,
    /// `CubeMobAttackGoal`.
    CubeAttack { grow_tired: i32 },
    /// `CubeMobRandomDirectionGoal`.
    CubeRandomDirection { chosen: f32, next: i32 },
    /// `CubeMobKeepOnJumpingGoal`.
    CubeKeepOnJumping,
    /// `SulfurCube.SulfurCubeTemptGoal`.
    SulfurTempt {
        player: Option<EntityId>,
        calm_down: i32,
    },
    /// `SulfurCube.SulfurCubeSearchForItemsGoal`.
    SulfurCubeSearchForItems { item: Option<EntityId> },
    /// `Phantom.PhantomAttackStrategyGoal`.
    PhantomAttackStrategy { next_sweep: i32 },
    /// `Phantom.PhantomSweepAttackGoal`.
    PhantomSweep {
        scared_of_cat: bool,
        cat_search: i32,
    },
    /// `Phantom.PhantomCircleAroundAnchorGoal`.
    PhantomCircle {
        angle: f32,
        distance: f32,
        height: f32,
        clockwise: f32,
    },
    /// `Phantom.PhantomAttackPlayerTargetGoal`.
    PhantomTargetPlayer { next_scan: i32 },
}
pub(crate) mod arthropods {
    /// The state of a silverfish or endermite.
    #[derive(Clone, Debug, Default, hybrid_macros::CutTracked)]
    pub struct ArthropodState {
        /// `SilverfishWakeUpFriendsGoal.lookForFriends`.
        pub look_for_friends: i32,
        /// `Endermite.life`.
        pub life: i32,
    }
}

pub(crate) mod cubes {
    use crate::item::ItemStack;

    /// The state of a cube mob.
    #[derive(Clone, Debug, hybrid_macros::CutTracked)]
    pub struct CubeState {
        /// `ID_SIZE` (1–127).
        pub size: i32,
        /// Slime.setSize assigns the experience reward, even for size one.
        pub(crate) size_initialized: bool,
        pub was_on_ground: bool,
        /// `CubeMobMoveControl`: the wanted yaw, whether it attacks and the jump delay.
        pub move_yaw: f32,
        pub aggressive: bool,
        pub jump_delay: i32,
        /// `SulfurCube`: from a bucket, the pickup timer, the push sound cooldown and the fuse.
        pub from_bucket: bool,
        pub pickup_timer: i32,
        pub fuse: i32,
        /// `MAX_FUSE`: the fuse it was primed with (client data).
        pub max_fuse: i32,
        pub push_sound_cooldown: i32,
        /// `permanentlyInvulnerable`: set when primed.
        pub invulnerable: bool,
        /// `lastEquipmentItems[BODY]`: the body item the last equipment check saw.
        pub last_body: ItemStack,
        /// What the archetypes of the swallowed block give it.
        pub traits: Traits,
        /// `SulfurCube`: whether it was a baby at its last `aiStep` (not saved), to see the age
        /// boundary.
        pub was_baby: bool,
    }

    /// The effects of the archetypes of a sulfur cube's swallowed block (`floatsInLiquids`,
    /// `explosionData`, `contactDamages`, `knockbackModifier`, `soundSettings` and the
    /// bounciness attribute).
    #[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
    pub struct Traits {
        pub floats: bool,
        /// Power, causes fire, fuse.
        pub explosion: Option<(u8, bool, i32)>,
        /// The archetypes whose contact damage it deals, in registry order (indices into the
        /// game data's [`Archetypes`]).
        pub contact: Vec<usize>,
        /// Horizontal and vertical power of a hit.
        pub knockback: (f32, f32),
        /// The archetype whose sound settings it uses; `None` for the default ones.
        pub sounds: Option<usize>,
        pub bounciness: f64,
    }
}

pub(crate) mod phantom {
    use hybrid_base::{BlockPos, Vec3};

    /// `Phantom.AttackPhase`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum AttackPhase {
        #[default]
        Circle,
        Swoop,
    }

    /// The state of a phantom.
    #[derive(Clone, Debug, hybrid_macros::CutTracked)]
    pub struct PhantomState {
        /// `ID_SIZE` (0–64).
        pub size: i32,
        pub anchor: Option<BlockPos>,
        pub move_target: Vec3,
        pub phase: AttackPhase,
        /// `PhantomMoveControl.speed`.
        pub speed: f32,
    }
}

pub(crate) mod skeletons {
    /// The state of a skeleton.
    #[derive(Clone, Debug, Default, hybrid_macros::CutTracked)]
    pub struct SkeletonState {
        /// The powder snow conversion of the classic skeleton (`FreezingTime`,
        /// `StrayConversionTime`, `DATA_STRAY_CONVERSION_ID`).
        pub freeze_time: i32,
        pub conversion_time: i32,
        pub converting: bool,
        /// `Bogged.isSheared`.
        pub sheared: crate::state::cut::Tracked<bool>,
        /// `reassessWeaponGoal` is due (after loading or picking up a weapon).
        pub reassess: bool,
    }
}

pub(crate) mod zombies {
    use conversion::Conversion;
    use hybrid_base::BlockPos;

    /// The state of a zombie (any `Zombie` subclass, the classic one included).
    #[derive(Clone, Debug, Default, hybrid_macros::CutTracked)]
    pub struct ZombieState {
        /// `SPAWN_REINFORCEMENTS_CHANCE` with its modifiers.
        pub reinforcement: f64,
        /// Its base and its permanent modifiers: the leader bonus (0 = none) and the
        /// `reinforcement_caller_charge` / `reinforcement_callee_charge` of reinforcements.
        pub reinforcement_base: f64,
        pub leader_reinforcement: f64,
        pub caller_charge: bool,
        pub callee_charge: bool,
        /// The `handleAttributes` bonuses folded into `attrs` (0 = none), for the saved
        /// `attributes`: knockback resistance `random_spawn_bonus`, follow range
        /// `zombie_random_spawn_bonus` and max health `leader_zombie_bonus`.
        pub knockback_bonus: f64,
        pub follow_bonus: f64,
        pub leader_health: f64,
        /// The drowning conversion (`ConversionTracker`, `DATA_DROWNED_CONVERSION_ID`).
        pub drowning: Conversion,
        /// The freezing conversion (`DATA_FROSTBITE_CONVERSION_ID`).
        pub freezing: Conversion,
        /// `ZombieVillager`: the villager data (type and profession registry ids, level),
        /// whether it is final, the curing countdown, who started it and the villager's xp.
        pub villager_type: u16,
        pub profession: u16,
        pub villager_level: i32,
        pub data_finalized: bool,
        pub curing: bool,
        pub cure_time: i32,
        pub cure_starter: Option<u128>,
        pub villager_xp: i32,
        /// `ZombieVillager.gossips` and `tradeOffers` of the villager it was.
        pub gossips: Option<crate::state::mob::fam::village::gossip::Gossips>,
        pub offers: crate::state::cut::Tracked<Option<hybrid_gamedata::trading::MerchantOffers>>,
        /// `ZombifiedPiglin`: the first anger sound, the alert interval and whether the
        /// attacking speed bonus is on.
        pub first_anger_sound_in: i32,
        pub next_alert: i32,
        pub speed_bonus: bool,
        /// `RangedZombie.isRanged`: its ranged attack goal runs.
        pub ranged: bool,
        /// `Drowned.searchingForLand`.
        pub searching_for_land: bool,
        /// `setBaby` (also on load and for an unchanged age) looked up the movement speed
        /// instance: it is saved from then on.
        pub speed_instance: bool,
        /// `MoveThroughVillageGoal`: the village points of interest it reached (`visited`) and
        /// the path `canUse` made for `start` (boxed: only zombies near villages have it).
        pub village: Option<Box<VillageWalk>>,
    }

    /// The state of `MoveThroughVillageGoal`.
    #[derive(Clone, Debug, Default, hybrid_macros::CutTracked)]
    pub struct VillageWalk {
        pub visited: Vec<BlockPos>,
        pub path: Option<crate::state::mob::path::Path>,
    }
    pub(crate) mod conversion {
        /// The state of a `ConversionTracker`: the affliction time, the conversion countdown and
        /// whether it converts (its synched boolean).
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct Conversion {
            pub affliction: i32,
            pub time: i32,
            pub converting: bool,
        }
    }

    pub(crate) mod spear {
        use hybrid_base::Vec3;

        /// `SpearUseGoal`: approach the target, charge it with the spear lowered for the weapon's
        /// damage use duration, then back off and charge again (`SpearUseState`; `active` while the
        /// goal has a state).
        #[derive(Clone, Copy, Debug)]
        pub struct SpearUse {
            pub charge_speed: f64,
            pub reposition_speed: f64,
            pub approach_sqr: f32,
            pub in_range_sqr: f32,
            pub active: bool,
            pub engage_time: i32,
            pub fleeing_time: i32,
            pub away: Option<Vec3>,
            pub done: bool,
        }
    }
}

/// The state of a family mob, created on first use (the classic zombie and skeleton get theirs
/// when they first need it).
pub fn state_mut(m: &mut MobData) -> &mut State {
    if !matches!(m.ext, super::Ext::Undead(_)) {
        m.ext = super::Ext::Undead(State::None);
    }
    match &mut m.ext {
        super::Ext::Undead(s) => s,
        _ => unreachable!("the undead state was just set"),
    }
}

/// The skeletons of this family.
pub fn is_skeleton(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Stray | Kind::Bogged | Kind::Parched | Kind::WitherSkeleton
    )
}

/// `AbstractSkeleton.onEquipItem`: `reassessWeaponGoal`, done before the mob's next tick.
pub fn on_equip(m: &mut MobData) {
    if m.kind == Kind::Skeleton || is_skeleton(m.kind) {
        ss_mut(m).reassess = true;
    }
}

pub(crate) fn ss_mut(m: &mut MobData) -> &mut SkeletonState {
    let s = state_mut(m);
    if !matches!(s, State::Skeleton(_)) {
        *s = State::Skeleton(SkeletonState::default());
    }
    match s {
        State::Skeleton(k) => k,
        _ => unreachable!("the skeleton state was just set"),
    }
}
