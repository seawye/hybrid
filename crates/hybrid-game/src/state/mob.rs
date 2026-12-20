use crate::mob_kind::Kind;

use crate::state::motion::FluidContact;
use crate::state::motion::LeashRef;

use hybrid_base::random::LegacyRandom;
use hybrid_base::{BlockPos, Vec3};
use hybrid_item::damage::DamageKind;
use hybrid_world::entity::EntityId;

/// The attribute values a mob uses (`AttributeMap` with the base values and the spawn
/// modifiers folded in).
#[derive(Clone, Copy, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct Attrs {
    pub max_health: f64,
    pub movement_speed: f64,
    pub flying_speed: f64,
    pub follow_range: f64,
    pub attack_damage: f64,
    pub attack_knockback: f64,
    pub armor: f64,
    pub armor_toughness: f64,
    pub knockback_resistance: f64,
    pub step_height: f64,
    pub jump_strength: f64,
    pub gravity: f64,
    pub safe_fall_distance: f64,
    pub fall_damage_multiplier: f64,
    pub water_movement_efficiency: f64,
    pub movement_efficiency: f64,
    pub friction_modifier: f64,
    pub air_drag_modifier: f64,
    pub explosion_knockback_resistance: f64,
}

/// The kind data of a mob (`Dense<MobData>`).
///
/// This is the record every mob carries: what every living mob ticks, plus the layers several
/// families share (breeding, taming, steering, anger, equipment). State that only one kind or
/// one family has lives in [`MobData::ext`] (a family's state, [`fam::classic`] for the kinds
/// without a family) or [`MobData::boss`], never here: a new kind adds its fields there, and
/// the test `mob_data_size` keeps this record from growing unnoticed.
#[derive(Clone, Debug, hybrid_macros::CutTracked)]
pub struct MobData {
    pub kind: Kind,
    /// The yaw `LivingEntity`'s constructor drew; a mob only placed with `snapTo` keeps it as
    /// its head yaw.
    pub constructor_y_rot: f32,
    /// The entity's own random (`Entity.random`).
    pub random: LegacyRandom,
    pub attrs: Attrs,
    pub health: f32,
    pub tick_count: i32,
    pub hurt_time: i32,
    /// `damageCooldownTime`.
    pub damage_cooldown: i32,
    /// `Entity.invulnerableTime`: ticks of full invulnerability (`isTemporarilyInvulnerable`).
    pub invulnerable_time: i32,
    pub last_hurt: f32,
    pub death_time: i32,
    pub dead: bool,
    /// Removed during its own tick (`isRemoved`); the world despawns it after the tick.
    pub removed: bool,
    /// Removed by `checkDespawn` (Bukkit's removal cause `DESPAWN`).
    pub despawned: bool,
    /// Removed by `kill` without dying (an armor stand): Bukkit's removal cause `DEATH`.
    pub killed: bool,
    pub no_action_time: i32,
    pub fall_distance: f64,
    pub fire_ticks: i32,
    pub(crate) extinguish_sound_cooldown: u8,
    pub air: i32,
    /// `getTicksFrozen` (`DATA_TICKS_FROZEN`).
    pub ticks_frozen: i32,
    /// `isInPowderSnow` (set by powder snow this tick) and `wasInPowderSnow`.
    pub in_powder_snow: bool,
    pub was_in_powder_snow: bool,
    pub y_body_rot: f32,
    pub speed: f32,
    pub xxa: f32,
    pub yya: f32,
    pub zza: f32,
    pub jumping: bool,
    pub no_jump_delay: i32,
    pub horizontal_collision: bool,
    pub vertical_collision: bool,
    /// `mainSupportingBlockPos` and `onGroundNoBlocks` (`Entity.checkSupportingBlock`).
    pub supporting: Option<BlockPos>,
    pub ground_no_blocks: bool,
    pub fluids: FluidContact,
    pub stuck_speed: Vec3,
    /// The last damage and the game time it was taken (`lastDamageSource`, `lastDamageStamp`).
    pub last_damage: Option<(DamageKind, i64)>,
    /// The causing entity of the last damage (`lastDamageSource.getEntity()`).
    pub last_damage_cause: Option<EntityId>,
    pub last_hurt_by_player: Option<EntityId>,
    pub last_hurt_by_player_time: i32,
    /// `lastHurtByPlayer` while it is a player in another world (the owner of a projectile
    /// that hit; `last_hurt_by_player` is then `None`). Boxed: rare, and every mob carries the
    /// field.
    pub last_hurt_by_remote: Option<Box<crate::state::damage::RemoteCause>>,
    pub last_hurt_by_mob: Option<EntityId>,
    pub last_hurt_by_mob_time: i32,
    pub last_hurt_mob: Option<EntityId>,
    pub persistent: bool,
    pub no_ai: bool,
    pub silent: bool,
    /// Plugin visibility survives the next sync of the mob's effects.
    pub persistent_invisible: bool,
    /// The location based enchantment effects (`activeLocationDependentEnchantments`), once
    /// its equipment had any.
    pub location: Option<Box<crate::state::enchant::location::LocationState>>,
    pub ambient_sound_time: i32,
    pub target: Option<EntityId>,
    pub aggressive: bool,
    pub goals: goals::GoalSelector,
    pub targets: goals::GoalSelector,
    pub nav: nav::Navigation,
    pub move_ctl: nav::move_control::MoveControl,
    pub look: nav::look::LookControl,
    pub jump: bool,
    pub body: nav::look::BodyRotation,
    /// `Sensing`: line of sight results of this tick.
    pub seen: Vec<EntityId>,
    pub unseen: Vec<EntityId>,
    /// `AgeableMob.age`: negative for babies.
    pub age: i32,
    pub in_love: i32,
    pub baby: bool,
    /// `AgeableMob.AGE_LOCKED` (golden dandelion) and `ageLockParticleTimer`.
    pub age_locked: bool,
    pub age_lock_timer: u8,
    /// Ticks the mob draws its bow (`useItemRemaining` counted up), `-1` when not using it.
    pub using_item: i32,
    /// `Entity.lastKnownPosition` (`None` before the first tick).
    pub last_known_pos: Option<Vec3>,
    /// `Entity.lastKnownSpeed`: the movement between the starts of the last two ticks.
    pub known_speed: Vec3,
    /// `recentKineticEnemies`: the entities a kinetic weapon in use hit, with the game time.
    pub stabbed: Vec<(EntityId, i64)>,
    pub sheared: crate::state::cut::Tracked<bool>,
    pub climbing: bool,
    /// The path a melee goal computed in `canUse` for its `start`.
    pub goal_path: Option<path::Path>,
    /// Index into the `minecraft:*_variant` registry (pigs, cows, chickens); 0 = default.
    pub variant: i32,
    /// Index into the `minecraft:{pig,cow,chicken}_sound_variant` registry (`classic` by
    /// default, see [`kinds::classic_sound_variant`]).
    pub sound_variant: u8,
    pub xp_reward: i32,
    /// The last block position (`lastPos`).
    pub last_pos: BlockPos,
    /// `activeEffects` with their attribute modifiers.
    pub effects: crate::state::effect::active::ActiveEffects,
    /// `getAbsorptionAmount`.
    pub absorption: f32,
    /// The attribute values without effect modifiers while modifiers are active; `attrs`
    /// holds the modified values then.
    pub base_attrs: Option<Box<Attrs>>,
    /// `ItemBasedSteering`: boosting, the ticks boosted and the boost length
    /// (`DATA_BOOST_TIME`).
    pub boosting: bool,
    pub boost_time: i32,
    pub boost_total: i32,
    /// `getCustomName`, encoded as the `custom_name` component (network NBT).
    pub custom_name: Option<Box<[u8]>>,
    /// `TamableAnimal`: the owner's UUID, tame, ordered to sit, sitting pose.
    pub owner: Option<u128>,
    pub tame: bool,
    pub order_to_sit: bool,
    pub in_sitting_pose: bool,
    /// `loveCause`: the player who fed it.
    pub love_cause: Option<u128>,
    /// `forcedAge` and `forcedAgeTimer` (babies fed to grow).
    pub forced_age: i32,
    pub forced_age_timer: i32,
    /// A leash read from NBT, attached once its holder is there.
    pub pending_leash: Option<LeashRef>,
    /// The equipment slots and their drop chances.
    pub equipment: equipment::Equipment,
    /// `canPickUpLoot`.
    pub can_pick_up_loot: bool,
    /// `isLeftHanded`.
    pub left_handed: bool,
    /// The amount of the `random_spawn_bonus` follow range modifier `Mob.finalizeSpawn` added
    /// (folded into `attrs.follow_range`; 0 without one), for the saved `attributes`.
    pub spawn_bonus: f64,
    /// `PathfinderMob.restrictTo`: the home position and radius (`-1` = none).
    pub restrict_center: BlockPos,
    pub restrict_radius: i32,
    /// The brain of brain AI mobs (`Brain`), `None` for goal AI mobs.
    pub brain: Option<Box<brain::Brain>>,
    /// The state of a family kind.
    pub ext: fam::Ext,
    /// `Zombie.canBreakDoors` (and the other door breakers).
    pub can_break_doors: bool,
    /// `NeutralMob`: the game time the anger ends (`-1` = none) and whom it is angry at.
    pub anger_end: i64,
    pub anger_target: Option<u128>,
    /// `discardFriction` (long jumps of brain mobs).
    pub discard_friction: bool,
    /// `moveDist` and `nextStep`: when the next step makes a vibration.
    pub move_dist: f32,
    pub next_step: f32,
    /// `flyDist` and `nextFlap` (chickens and parrots flap when the flight passes it).
    pub fly_dist: f32,
    pub next_flap: f32,
    /// `crystalSoundIntensity` and `lastCrystalSoundPlayTick` (the amethyst chime of steps).
    pub crystal_intensity: f32,
    pub last_crystal_tick: i32,
    /// The state of bosses and the other kinds with their own machinery.
    pub boss: boss::Ext,
    /// The last world tick the mob counts as active for `performance.activation-range` (in
    /// range of a player, immune or woken up; see [`activation`]). Not saved.
    pub active_until: u64,
    /// `Entity.boardingCooldown`: ticks before the mob can get on a vehicle by itself again
    /// (60 after it got off). Not saved.
    pub boarding_cooldown: i32,
    /// `FollowOwnerGoal` runs: its `start` set the water path cost to 0 (`stop` restores it).
    pub follow_water_free: bool,
}

/// Performance knobs of the entity tick (rules of `performance.*`). The default is Vanilla.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MobSettings {
    /// Path finding nodes all mobs of a world may visit per tick; `0` = unlimited (Vanilla).
    pub path_nodes_per_tick: u32,
    /// Path searches run in the parallel path phase after the entities' tick
    /// ([`nav::PathQueue`]); off by default (Vanilla).
    pub parallel_pathfinding: bool,
    /// The activation range (`performance.activation-range.*`); off by default (Vanilla).
    pub activation: activation::ActivationSettings,
    /// Entities a mob pushes per tick; `None` = all (Vanilla).
    pub max_entity_collisions: Option<u32>,
    /// Ticks an arrow stays stuck in a block (Vanilla 1200).
    pub arrow_despawn_ticks: i32,
    /// Distance to the nearest player beyond which a mob despawns at once; `None` = its
    /// category's (Vanilla).
    pub hard_despawn_range: Option<f64>,
    /// Distance to the nearest player beyond which an idle mob may despawn (Vanilla 32).
    pub soft_despawn_range: f64,
    /// Primed TNT ticked per world tick; `None` = all (Vanilla).
    pub max_tnt_per_tick: Option<u32>,
    /// Factor on the scan interval of brain sensors (Vanilla 1).
    pub sensor_interval_scale: u8,
    /// Ticks between the checks whether a villager is trapped and skips its AI; `None` = off
    /// (Vanilla).
    pub villager_lobotomy: Option<u16>,
}

pub(crate) mod activation;
pub(crate) mod animal;
pub(crate) mod boss;
pub(crate) mod brain;
pub(crate) mod common;
pub(crate) mod entity_nbt;
pub(crate) mod equipment;
pub(crate) mod fam;
pub(crate) mod goals;
pub(crate) mod missile;
pub(crate) mod movement;
pub(crate) mod nav;
pub(crate) mod path;

pub(crate) mod projectile;

pub(crate) mod world_action;
