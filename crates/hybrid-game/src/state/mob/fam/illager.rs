use crate::item::ItemStack;
use crate::state::mob::common::CommonGoal;
use crate::state::mob::goals::TargetState;
use hybrid_base::BlockPos;
use hybrid_world::entity::EntityId;

/// The kind state of the family's mobs (in [`Ext::Illager`]); each kind uses its part.
#[derive(Clone, Debug, hybrid_macros::CutTracked)]
pub struct State {
    // `PatrollingMonster` and `Raider`.
    pub patrol_target: Option<BlockPos>,
    pub patrol_leader: bool,
    pub patrolling: bool,
    pub celebrating: bool,
    pub can_join_raid: bool,
    pub wave: i32,
    /// `Raider.raid`: the id of the raid in the level's raids.
    pub raid: Option<i32>,
    /// `ticksOutsideRaid`.
    pub ticks_outside_raid: i32,
    /// `ObtainRaidLeaderBannerGoal.unreachableBannerCache`: banner item and until when.
    pub banner_cache: Vec<(EntityId, i64)>,
    // Witch.
    pub drinking: bool,
    pub using_time: i32,
    pub heal_cooldown: i32,
    pub speed_before_drinking: Option<f64>,
    // Pillager.
    pub charging_crossbow: bool,
    /// The pillager's `SimpleContainer(5)` (`Inventory`); `None` while empty.
    pub inventory: crate::state::cut::Tracked<Option<Box<[ItemStack; 5]>>>,
    /// The loading sounds the crossbow played.
    pub crossbow_sounds: crate::state::crossbow::UseFlags,
    // Vindicator.
    pub johnny: bool,
    // Spellcasters.
    pub spell_ticks: i32,
    pub spell: u8,
    pub wololo_target: Option<EntityId>,
    // Vex.
    pub owner: Option<u128>,
    /// The owner entity once found (checked against `owner`).
    pub owner_id: Option<EntityId>,
    pub bound_origin: Option<BlockPos>,
    pub life_ticks: Option<i32>,
    pub vex_flags: u8,
    // Ravager.
    pub attack_tick: i32,
    pub stunned_tick: i32,
    pub roar_tick: i32,
    /// `randomStrollGoal.trigger()`.
    pub stroll_triggered: bool,
    // Ghast.
    pub ghast_charging: bool,
    pub explosion_power: i32,
    pub float_duration: i32,
    // Blaze.
    pub blaze_flags: u8,
    pub allowed_height_offset: f32,
    pub next_height_offset_change_tick: i32,
    // Shulker.
    /// `Direction` 3D id: down, up, north, south, west, east.
    pub attach_face: u8,
    pub peek: u8,
    pub color: u8,
    pub current_peek: f32,
    pub old_peek: f32,
}

/// A gate of a target goal (`canUse` checks before the search).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    /// `NearestAttackableWitchTargetGoal`: only while the witch heals no raider.
    WitchCanAttack,
    /// `VindicatorJohnnyAttackGoal`: only for Johnny.
    Johnny,
    /// `ShulkerNearestAttackGoal`: never in peaceful.
    NotPeaceful,
    /// `ShulkerDefenseAttackGoal`: only for a shulker in a scoreboard team.
    InTeam,
}

/// A goal of the family.
#[derive(Clone, Copy, Debug)]
pub enum Goal {
    /// Never runs.
    Idle,
    /// `PatrollingMonster.LongDistancePatrolGoal`.
    Patrol(raider::Patrol),
    /// `Raider.HoldGroundAttackGoal`.
    HoldGround { radius_sqr: f32 },
    /// `HurtByTargetGoal(this, Raider.class)` (and other ignore lists).
    HurtBy(raider::HurtBy),
    /// `LookAtPlayerGoal(this, Mob.class or Guardian.class, distance, probability)`.
    LookAt(raider::LookAt),
    /// `RandomStrollGoal` (no water avoidance).
    Stroll(raider::Stroll),
    /// A shared goal that also locks looking (`setFlags(MOVE, LOOK)`).
    Locked(CommonGoal),
    /// A `NearestAttackableTargetGoal` with a gate.
    Target { inner: CommonGoal, gate: Gate },
    /// `VindicatorBreakDoorGoal` (`breaker`) and `RaiderOpenDoorGoal`: door goals that only
    /// run during an active raid.
    RaidDoor { inner: CommonGoal, breaker: bool },
    /// `Raider.ObtainRaidLeaderBannerGoal`.
    ObtainBanner { banner: Option<EntityId> },
    /// `PathfindToRaidGoal`.
    PathfindToRaid { recruitment_tick: i32 },
    /// `Raider.RaiderMoveThroughVillageGoal(1.05, 1)`.
    MoveThroughVillage(raider::MoveThroughVillage),
    /// `Raider.RaiderCelebration`.
    Celebration,
    /// `NearestHealableRaiderTargetGoal`.
    WitchHeal(CommonGoal),
    /// `RangedCrossbowAttackGoal`.
    Crossbow(pillager::Crossbow),
    /// `SpellcasterCastingSpellGoal`.
    SpellCasting,
    /// `SpellcasterUseSpellGoal` and its spells.
    Spell(spellcaster::UseSpell),
    /// `VexChargeAttackGoal`.
    VexCharge,
    /// `VexRandomMoveGoal`.
    VexRandomMove,
    /// `VexCopyOwnerTargetGoal`.
    VexCopyOwner(TargetState),
    /// `Ghast.RandomFloatAroundGoal`.
    GhastFloat,
    /// `Ghast.GhastLookGoal`.
    GhastLook,
    /// `Ghast.GhastShootFireballGoal`.
    GhastShoot { charge_time: i32 },
    /// `Blaze.BlazeAttackGoal`.
    BlazeAttack(blaze::Attack),
    /// `Shulker.ShulkerAttackGoal`.
    ShulkerAttack { attack_time: i32 },
    /// `Shulker.ShulkerPeekGoal`.
    ShulkerPeek { peek_time: i32 },
}
pub(crate) mod blaze {
    /// `BlazeAttackGoal` state.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Attack {
        pub attack_step: i32,
        pub attack_time: i32,
        pub last_seen: i32,
    }
}

pub(crate) mod pillager {
    /// The crossbow state of `RangedCrossbowAttackGoal`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum CrossbowState {
        Uncharged,
        Charging,
        Charged,
        ReadyToAttack,
    }

    /// `RangedCrossbowAttackGoal(mob, speed, radius)`.
    #[derive(Clone, Copy, Debug)]
    pub struct Crossbow {
        pub speed: f64,
        pub radius_sqr: f32,
        pub state: CrossbowState,
        pub see_time: i32,
        pub attack_delay: i32,
        pub update_path_delay: i32,
    }
}

pub(crate) mod raider {
    use crate::mob_kind::Kind;
    use crate::state::mob::goals::TargetState;
    use hybrid_base::{BlockPos, Vec3};
    use hybrid_world::entity::EntityId;

    /// `LongDistancePatrolGoal` state.
    #[derive(Clone, Copy, Debug)]
    pub struct Patrol {
        pub speed: f64,
        pub leader_speed: f64,
        pub cooldown_until: i64,
    }

    /// Whose hits a [`HurtBy`] ignores.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Ignore {
        /// `Raider.class`.
        Raiders,
        /// Mobs of one kind (`this.getClass()`).
        Kind(Kind),
    }

    /// `HurtByTargetGoal(mob, ignore...)`.
    #[derive(Clone, Copy, Debug)]
    pub struct HurtBy {
        pub state: TargetState,
        pub timestamp: i32,
        pub alert: bool,
        pub ignore: Ignore,
    }

    /// Which mobs a [`LookAt`] looks at.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum LookFilter {
        /// `Mob.class`.
        AnyMob,
        /// `Guardian.class`.
        Guardian,
        /// One kind (`Strider.class`).
        Kind(Kind),
    }

    /// `LookAtPlayerGoal(mob, Mob.class or Guardian.class, distance, probability)`.
    #[derive(Clone, Copy, Debug)]
    pub struct LookAt {
        pub distance: f32,
        pub probability: f32,
        pub filter: LookFilter,
        pub look_at: Option<EntityId>,
        pub time: i32,
    }

    /// `RandomStrollGoal(mob, speed, interval)`.
    #[derive(Clone, Copy, Debug)]
    pub struct Stroll {
        pub speed: f64,
        pub interval: i32,
        pub wanted: Vec3,
        /// Also locks looking (the guardian's stroll).
        pub look: bool,
    }

    /// `RaiderMoveThroughVillageGoal` state: the home it walks to and the last homes it reached.
    #[derive(Clone, Copy, Debug)]
    pub struct MoveThroughVillage {
        pub poi: BlockPos,
        pub visited: [BlockPos; 3],
        pub visited_len: u8,
        pub stuck: bool,
    }
}

pub(crate) mod spellcaster {
    /// `SpellcasterUseSpellGoal` with its spell.
    #[derive(Clone, Copy, Debug)]
    pub struct UseSpell {
        pub spell: u8,
        pub warmup: i32,
        pub next_attack_tick: i32,
        /// `IllusionerBlindnessSpellGoal.lastTargetId` (network id).
        pub last_target: i32,
    }
}
