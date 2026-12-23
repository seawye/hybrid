//! The zombie variants (`Zombie` subclasses): husks, drowned, zombie villagers, zombified
//! piglins, and giants. The classic zombie shares the finalization, the attributes, the
//! reinforcements and the drowning conversion from here.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::item::ids as items;
use hybrid_data::names;
use hybrid_world::entity::{Dimensions, EntityFlags, EntityId};

use super::{Goal, HurtBy, Melee, State, goal, sound, state, state_mut};
use crate::effect as effects;
use crate::item::{EquipmentSlot, ItemStack};
use crate::mob::animal::Interaction;
use crate::mob::common::{self, CommonGoal, MoveToBlock};
use crate::mob::equipment::{self, PickupRules};
use crate::mob::fam::{Hurt, Interact, SpawnContext, SpawnReason};
use crate::mob::goals::{self, MeleeKind};
use crate::mob::nav::{self, MoveKind, NavKind};
use crate::mob::{Environment, Kind, MobData, Tick, kinds, randompos};
use crate::rules::{Difficulty, Rule};
use crate::state::Level;

mod conversion;
mod finalize;
mod frostbite;
mod persist;
mod spear;
pub use conversion::*;
pub use finalize::*;
pub use frostbite::frostbite_throw;
pub use persist::*;
pub use spear::*;

pub use crate::state::mob::fam::undead::zombies::{VillageWalk, ZombieState};

impl ZombieState {
    /// `SPAWN_REINFORCEMENTS_CHANCE`'s value from its base and modifiers (`-0.05F` per charge).
    pub fn refresh_reinforcement(&mut self) {
        let charge = f64::from(0.05_f32);
        let mut v = self.reinforcement_base + self.leader_reinforcement;
        if self.caller_charge {
            v -= charge;
        }
        if self.callee_charge {
            v -= charge;
        }
        self.reinforcement = v.clamp(0.0, 1.0);
    }
}

fn village_mut(m: &mut MobData) -> &mut VillageWalk {
    zs_mut(m).village.get_or_insert_with(Box::default)
}

/// Every `Zombie` (the classic one too).
pub fn is_zombie(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Zombie
            | Kind::Husk
            | Kind::Frostbite
            | Kind::Drowned
            | Kind::ZombieVillager
            | Kind::ZombifiedPiglin
    )
}

/// The zombie state, created on first use.
pub fn zs_mut(m: &mut MobData) -> &mut ZombieState {
    let s = state_mut(m);
    if !matches!(s, State::Zombie(_)) {
        *s = State::Zombie(Box::default());
    }
    match s {
        State::Zombie(z) => z,
        _ => unreachable!("the zombie state was just set"),
    }
}

/// The zombie state, read only.
pub fn zs(m: &MobData) -> Option<&ZombieState> {
    match state(m) {
        State::Zombie(z) => Some(z),
        _ => None,
    }
}

/// `SPEED_MODIFIER_BABY`: +50 % of the base speed.
pub fn baby_speed(m: &mut MobData, baby: bool) {
    let base = crate::mob::Attrs::of(m.kind.type_id()).movement_speed * 0.5;
    if baby {
        m.attrs.movement_speed += base;
    } else {
        m.attrs.movement_speed -= base;
    }
}

// --- Properties -------------------------------------------------------------------------

pub fn ambient_sound(m: &MobData) -> Option<&'static str> {
    Some(match m.kind {
        Kind::Husk => names::sound_event::ENTITY_HUSK_AMBIENT,
        Kind::Frostbite => names::sound_event::ENTITY_FROSTBITE_AMBIENT,
        Kind::Drowned if m.fluids.in_water() => names::sound_event::ENTITY_DROWNED_AMBIENT_WATER,
        Kind::Drowned => names::sound_event::ENTITY_DROWNED_AMBIENT,
        Kind::ZombieVillager => names::sound_event::ENTITY_ZOMBIE_VILLAGER_AMBIENT,
        // `isAngry`: an anger end time is set (it is reset when the anger ends).
        Kind::ZombifiedPiglin if m.anger_end > 0 => {
            names::sound_event::ENTITY_ZOMBIFIED_PIGLIN_ANGRY
        }
        Kind::ZombifiedPiglin => names::sound_event::ENTITY_ZOMBIFIED_PIGLIN_AMBIENT,
        _ => return None,
    })
}

pub fn hurt_sound(_data: Option<&hybrid_gamedata::GameData>, m: &MobData) -> &'static str {
    match m.kind {
        Kind::Husk => names::sound_event::ENTITY_HUSK_HURT,
        Kind::Frostbite => names::sound_event::ENTITY_FROSTBITE_HURT,
        Kind::Drowned if m.fluids.in_water() => names::sound_event::ENTITY_DROWNED_HURT_WATER,
        Kind::Drowned => names::sound_event::ENTITY_DROWNED_HURT,
        Kind::ZombieVillager => names::sound_event::ENTITY_ZOMBIE_VILLAGER_HURT,
        Kind::ZombifiedPiglin => names::sound_event::ENTITY_ZOMBIFIED_PIGLIN_HURT,
        // `Giant` keeps `Monster.getHurtSound`.
        Kind::Giant => names::sound_event::ENTITY_HOSTILE_HURT,
        _ => names::sound_event::ENTITY_GENERIC_HURT,
    }
}

pub fn death_sound(_data: Option<&hybrid_gamedata::GameData>, m: &MobData) -> &'static str {
    match m.kind {
        Kind::Husk => names::sound_event::ENTITY_HUSK_DEATH,
        Kind::Frostbite => names::sound_event::ENTITY_FROSTBITE_DEATH,
        Kind::Drowned if m.fluids.in_water() => names::sound_event::ENTITY_DROWNED_DEATH_WATER,
        Kind::Drowned => names::sound_event::ENTITY_DROWNED_DEATH,
        Kind::ZombieVillager => names::sound_event::ENTITY_ZOMBIE_VILLAGER_DEATH,
        Kind::ZombifiedPiglin => names::sound_event::ENTITY_ZOMBIFIED_PIGLIN_DEATH,
        Kind::Giant => names::sound_event::ENTITY_HOSTILE_DEATH,
        _ => names::sound_event::ENTITY_GENERIC_DEATH,
    }
}

/// `Zombie.getBaseExperienceReward`: 5, babies 2.5 times, plus the equipment bonus.
pub fn experience_reward(m: &mut MobData) -> i32 {
    let mut xp = 5;
    if m.baby && is_zombie(m.kind) {
        {
            xp = (f64::from(xp) * 2.5) as i32;
        }
    }
    equipment_experience(m, xp)
}

/// `Mob.getBaseExperienceReward`'s equipment bonus: 1–3 per worn item that is not a
/// guaranteed drop (every slot but the saddle, `canIncreaseExperience`).
pub fn equipment_experience(m: &mut MobData, xp: i32) -> i32 {
    if xp <= 0 {
        return xp;
    }
    let mut result = xp;
    for slot in &equipment::SLOTS[..7] {
        let i = usize::from(slot.ordinal());
        if !m.equipment.items[i].is_empty() && m.equipment.drop_chances[i] <= 1.0 {
            result += 1 + m.random.next_int_bounded(3);
        }
    }
    result
}

/// Babies have the extracted `BABY_DIMENSIONS` ([`crate::mob::kinds::baby_dimensions`]).
pub fn dimensions(_m: &MobData) -> Option<Dimensions> {
    None
}

// --- Spawn rules ------------------------------------------------------------------------

/// `Mob.checkMobSpawnRules`.
pub fn mob_rules(kind: Kind, level: &Level, pos: BlockPos, reason: SpawnReason) -> bool {
    let below = BlockPos::new(pos.x, pos.y - 1, pos.z);
    is_spawner(reason) || crate::mob::spawn::valid_spawn_floor(level.block(below), kind.type_id())
}

/// `EntitySpawnReason.isSpawner`.
pub fn is_spawner(reason: SpawnReason) -> bool {
    matches!(reason, SpawnReason::Spawner | SpawnReason::TrialSpawner)
}

/// `Monster.checkMonsterSpawnRules`.
pub fn monster_rules(
    kind: Kind,
    level: &Level,
    env: &Environment,
    pos: BlockPos,
    random: &mut LegacyRandom,
    reason: SpawnReason,
) -> bool {
    (reason == SpawnReason::TrialSpawner
        || crate::mob::spawn::is_dark_enough_to_spawn(level, env, pos, random))
        && mob_rules(kind, level, pos, reason)
}

/// `Monster.checkSurfaceMonstersSpawnRules`.
pub fn surface_monster_rules(
    kind: Kind,
    level: &Level,
    env: &Environment,
    pos: BlockPos,
    random: &mut LegacyRandom,
    reason: SpawnReason,
) -> bool {
    monster_rules(kind, level, env, pos, random, reason)
        && (is_spawner(reason) || crate::mob::can_see_sky(level, pos))
}

/// `Monster.checkColdVariantSpawnRules`: in `#spawns_cold_variants_underground` biomes like
/// any monster, elsewhere only under the open sky above the powder snow.
pub fn cold_variant_rules(
    kind: Kind,
    level: &Level,
    env: &Environment,
    pos: BlockPos,
    random: &mut LegacyRandom,
    reason: SpawnReason,
) -> bool {
    let can_spawn = monster_rules(kind, level, env, pos, random, reason);
    if biome_is(
        level,
        pos,
        hybrid_data::tags::biome::SPAWNS_COLD_VARIANTS_UNDERGROUND,
    ) {
        return can_spawn;
    }
    let mut sky = BlockPos::new(pos.x, pos.y + 1, pos.z);
    while level.block(sky).block().name() == names::block::POWDER_SNOW {
        sky = BlockPos::new(sky.x, sky.y + 1, sky.z);
    }
    can_spawn
        && (is_spawner(reason)
            || crate::mob::can_see_sky(level, BlockPos::new(sky.x, sky.y - 1, sky.z)))
}

pub fn check_spawn_rules(
    kind: Kind,
    level: &Level,
    env: &Environment,
    pos: BlockPos,
    random: &mut LegacyRandom,
    reason: SpawnReason,
) -> bool {
    match kind {
        Kind::Husk => surface_monster_rules(kind, level, env, pos, random, reason),
        Kind::Frostbite => cold_variant_rules(kind, level, env, pos, random, reason),
        Kind::Drowned => drowned_spawn_rules(level, env, pos, random, reason),
        Kind::ZombifiedPiglin => {
            // `checkZombifiedPiglinSpawnRules`: anywhere but on nether wart blocks.
            level
                .block(BlockPos::new(pos.x, pos.y - 1, pos.z))
                .block()
                .name()
                != names::block::NETHER_WART_BLOCK
        }
        _ => monster_rules(kind, level, env, pos, random, reason),
    }
}

/// `Drowned.checkDrownedSpawnRules`.
fn drowned_spawn_rules(
    level: &Level,
    env: &Environment,
    pos: BlockPos,
    random: &mut LegacyRandom,
    reason: SpawnReason,
) -> bool {
    let below = BlockPos::new(pos.x, pos.y - 1, pos.z);
    if !crate::mob::is_water(level.block(below)) && !is_spawner(reason) {
        return false;
    }
    let can_spawn = (reason == SpawnReason::TrialSpawner
        || crate::mob::spawn::is_dark_enough_to_spawn(level, env, pos, random))
        && (is_spawner(reason) || crate::mob::is_water(level.block(pos)));
    if can_spawn && (is_spawner(reason) || reason == SpawnReason::Reinforcement) {
        return true;
    }
    let frequent = biome_is(
        level,
        pos,
        hybrid_data::tags::biome::MORE_FREQUENT_DROWNED_SPAWNS,
    );
    if frequent {
        random.next_int_bounded(15) == 0 && can_spawn
    } else {
        random.next_int_bounded(40) == 0 && pos.y < env.sea_level - 5 && can_spawn
    }
}

/// Whether the biome at `pos` is in a tag (with the installed spawn table).
pub fn biome_is(level: &Level, pos: BlockPos, tag: hybrid_data::tags::BiomeTag) -> bool {
    crate::mob::spawn::biome_at(level, pos).is_some_and(|b| b.is(tag))
}

// --- Setup ------------------------------------------------------------------------------

pub fn init(m: &mut MobData) {
    zs_mut(m);
    match m.kind {
        Kind::Drowned => {
            m.nav.kind = NavKind::Amphibious;
            m.move_ctl.kind = MoveKind::Custom;
        }
        Kind::ZombieVillager => {
            // `initializeZombieVillagerData`: plains, a random profession, level 1. It runs in
            // `defineSynchedData`, inside the `Entity` constructor, before the entity's random
            // gets its seed: the draw is not from the mob's random.
            let professions = hybrid_data::registry::VILLAGER_PROFESSION.entries.len();
            let p = hybrid_base::random::LegacyRandom::new(
                crate::seeds::generate_unique_seed().cast_signed(),
            )
            .next_int_bounded(i32::try_from(professions).unwrap_or(1).max(1));
            let plains = hybrid_data::registry::VILLAGER_TYPE
                .id(names::villager_type::PLAINS)
                .unwrap_or(0);
            let z = zs_mut(m);
            z.villager_type = plains;
            z.profession = u16::try_from(p).unwrap_or(0);
            z.villager_level = 1;
        }
        _ => {}
    }
}

/// `Zombie.registerGoals` / `addBehaviourGoals` of the variants (`MoveThroughVillageGoal`
/// comes with the villages).
pub fn register_goals(m: &mut MobData) {
    let g = &mut m.goals;
    let tg = &mut m.targets;
    if m.kind != Kind::Giant {
        // `Zombie.registerGoals` before `addBehaviourGoals`, for every zombie.
        g.add(4, crate::mob::movement::MoveGoal::zombie_turtle_egg());
    }
    match m.kind {
        Kind::Giant => {}
        Kind::Frostbite => frostbite::register_goals(m),
        Kind::Drowned => {
            g.add(8, goals::Goal::look_at_player(8.0));
            g.add(8, goals::Goal::random_look());
            g.add(
                1,
                goal(Goal::DrownedGoToWater {
                    speed: 1.0,
                    wanted: Vec3::ZERO,
                }),
            );
            g.add(
                2,
                goal(Goal::DrownedTrident(CommonGoal::ranged(1.0, 40, 40, 10.0))),
            );
            g.add(
                2,
                goal(Goal::DrownedMelee(Melee::new(
                    MeleeKind::Zombie,
                    1.0,
                    false,
                ))),
            );
            g.add(5, goal(Goal::DrownedGoToBeach(MoveToBlock::new(1.0, 8, 2))));
            g.add(
                6,
                goal(Goal::DrownedSwimUp {
                    speed: 1.0,
                    stuck: false,
                }),
            );
            g.add(7, crate::mob::movement::MoveGoal::random_stroll(1.0, 120));
            tg.add(1, goal(Goal::HurtByIgnoringDrowned(HurtBy::new(true))));
            tg.add(
                2,
                goals::Goal::Common(CommonGoal::nearest(10, true, drowned_ok_player)),
            );
            tg.add(
                3,
                goals::Goal::Common(
                    CommonGoal::nearest(10, false, common::villager).of_kinds(&common::VILLAGERS),
                ),
            );
            tg.add(
                3,
                goals::Goal::Common(
                    CommonGoal::nearest(10, true, common::iron_golem)
                        .of_kinds(&common::IRON_GOLEMS),
                ),
            );
            tg.add(
                3,
                goals::Goal::Common(
                    CommonGoal::nearest(10, true, axolotl).of_kinds(&common::AXOLOTLS),
                ),
            );
            tg.add(
                5,
                goals::Goal::Common(
                    CommonGoal::nearest(10, true, common::baby_turtle_on_land)
                        .of_kinds(&common::TURTLES),
                ),
            );
        }
        Kind::ZombifiedPiglin => {
            g.add(8, goals::Goal::look_at_player(8.0));
            g.add(8, goals::Goal::random_look());
            g.add(1, goal(Goal::SpearUse(SpearUse::new(1.0, 1.0, 10.0, 2.0))));
            g.add(2, goals::Goal::melee(MeleeKind::Zombie, 1.0, false));
            g.add(7, goals::Goal::stroll(1.0));
            tg.add(1, goals::Goal::hurt_by(true));
            tg.add(
                2,
                goals::Goal::Common(CommonGoal::nearest(10, true, common::angry_at)),
            );
            tg.add(
                3,
                goals::Goal::Common(CommonGoal::ResetUniversalAnger {
                    alert_same_type: true,
                    last_hurt: 0,
                }),
            );
        }
        _ => {
            g.add(8, goals::Goal::look_at_player(8.0));
            g.add(8, goals::Goal::random_look());
            g.add(2, goal(Goal::SpearUse(SpearUse::new(1.0, 1.0, 10.0, 2.0))));
            g.add(3, goals::Goal::melee(MeleeKind::Zombie, 1.0, false));
            g.add(
                6,
                goal(Goal::MoveThroughVillage {
                    poi: BlockPos::ZERO,
                }),
            );
            g.add(7, goals::Goal::stroll(1.0));
            tg.add(1, goals::Goal::hurt_by(true));
            tg.add(2, goals::Goal::nearest_player(true));
            tg.add(
                3,
                goals::Goal::Common(
                    CommonGoal::nearest(10, false, common::villager).of_kinds(&common::VILLAGERS),
                ),
            );
            tg.add(
                3,
                goals::Goal::Common(
                    CommonGoal::nearest(10, true, common::iron_golem)
                        .of_kinds(&common::IRON_GOLEMS),
                ),
            );
            tg.add(
                5,
                goals::Goal::Common(
                    CommonGoal::nearest(10, true, common::baby_turtle_on_land)
                        .of_kinds(&common::TURTLES),
                ),
            );
        }
    }
}

fn axolotl(t: &Tick<'_, '_>, id: crate::mob::EntityId) -> bool {
    common::mob_of(t, id, Kind::Axolotl)
}

/// `Drowned.okTarget` for players: at night, or the player is in water.
fn drowned_ok_player(t: &Tick<'_, '_>, id: crate::mob::EntityId) -> bool {
    t.ents.player(id).is_some() && drowned_ok_target(t, id)
}

/// `Drowned.okTarget`.
fn drowned_ok_target(t: &Tick<'_, '_>, id: crate::mob::EntityId) -> bool {
    let in_water = t.ents.mob(id).map_or_else(
        || {
            t.ents
                .player(id)
                .is_some_and(|p| p.survival.fluids.in_water())
        },
        |m| m.fluids.in_water(),
    );
    !t.cx.env.is_bright_outside() || in_water
}

pub fn before_tick(t: &mut Tick<'_, '_>) {
    if t.mob_ref().kind == Kind::ZombieVillager {
        cure_tick(t);
    }
}

pub fn after_tick(t: &mut Tick<'_, '_>) {
    conversion_tick(t);
}

pub fn ai_step(t: &mut Tick<'_, '_>) {
    if t.mob_ref().kind == Kind::Drowned {
        // `updateSwimming`.
        let swim = t.mob_ref().fluids.eye_in_water && wants_to_swim(t) && !t.mob_ref().no_ai;
        let flags = t.core().flags();
        if flags.contains(EntityFlags::SWIMMING) != swim {
            t.core_mut().set_flags(EntityFlags::SWIMMING, swim);
        }
    }
}

pub fn custom_server_ai_step(t: &mut Tick<'_, '_>) {
    if t.mob_ref().kind == Kind::ZombifiedPiglin {
        piglin_server_ai_step(t);
    }
}

/// `Drowned.wantsToSwim`.
fn wants_to_swim(t: &Tick<'_, '_>) -> bool {
    let m = t.mob_ref();
    if zs(m).is_some_and(|z| z.searching_for_land) {
        return true;
    }
    t.target().is_some_and(|id| {
        t.ents.mob(id).map_or_else(
            || {
                t.ents
                    .player(id)
                    .is_some_and(|p| p.survival.fluids.in_water())
            },
            |o| o.fluids.in_water(),
        )
    })
}

/// `Drowned.DrownedMoveControl.tick`.
pub fn move_control(t: &mut Tick<'_, '_>) -> bool {
    if t.mob_ref().kind != Kind::Drowned {
        return false;
    }
    let target_higher = t
        .target()
        .and_then(|id| t.other(id))
        .is_some_and(|o| o.pos.y > t.pos().y);
    if wants_to_swim(t) && t.mob_ref().fluids.in_water() {
        if target_higher || zs(t.mob_ref()).is_some_and(|z| z.searching_for_land) {
            let v = t.velocity();
            t.set_velocity(Vec3::new(v.x, v.y + 0.002, v.z));
        }
        let ctl = t.mob_ref().move_ctl;
        if ctl.operation != nav::Operation::MoveTo || t.nav_ref().is_done() {
            // `setSpeed(0)`: also the forward input.
            let m = t.mob();
            m.speed = 0.0;
            m.zza = 0.0;
            return true;
        }
        let p = t.pos();
        let (xd, mut yd, zd) = (ctl.wanted.x - p.x, ctl.wanted.y - p.y, ctl.wanted.z - p.z);
        let dd = (xd * xd + yd * yd + zd * zd).sqrt();
        yd /= dd;
        let y_rot_d = crate::mob::atan2_deg(zd, xd) as f32 - 90.0;
        let mut rot = t.core().rot();
        rot.y_rot = nav::rotlerp(rot.y_rot, y_rot_d, 90.0);
        t.core_mut().set_rot(rot);
        t.mob().y_body_rot = rot.y_rot;
        let target_speed = (ctl.speed_modifier * t.mob_ref().attrs.movement_speed) as f32;
        let speed = t.mob_ref().speed + 0.125 * (target_speed - t.mob_ref().speed);
        let m = t.mob();
        m.speed = speed;
        m.zza = speed;
        let s = f64::from(speed);
        let v = t.velocity();
        t.set_velocity(Vec3::new(
            v.x + s * xd * 0.005,
            v.y + s * yd * 0.1,
            v.z + s * zd * 0.005,
        ));
    } else {
        if !t.on_ground() {
            let v = t.velocity();
            t.set_velocity(Vec3::new(v.x, v.y - 0.008, v.z));
        }
        t.mob().move_ctl.kind = MoveKind::Default;
        nav::tick_move_control(t);
        if t.exists() {
            t.mob().move_ctl.kind = MoveKind::Custom;
        }
    }
    true
}

/// `Drowned.travelInWater`: swimming drowned glide.
pub fn travel(t: &mut Tick<'_, '_>, input: Vec3) -> bool {
    if t.mob_ref().kind != Kind::Drowned
        || !t.mob_ref().fluids.eye_in_water
        || !wants_to_swim(t)
        || !t.mob_ref().fluids.in_water()
    {
        return false;
    }
    crate::mob::living::move_relative(t, 0.01, input);
    let v = t.velocity();
    crate::mob::living::move_self(t, v);
    if t.exists() {
        let v = t.velocity();
        t.set_velocity(v * 0.9);
    }
    true
}

/// `Drowned.performRangedAttack`: throws a trident.
pub fn drowned_throw_trident(t: &mut Tick<'_, '_>, target: EntityId, _power: f32) {
    let Some(o) = t.other(target) else {
        return;
    };
    let main = t.mob_ref().equipment.get(EquipmentSlot::MainHand).clone();
    let item = if !main.is_empty() && main.item == items::TRIDENT.0 {
        main
    } else {
        ItemStack::new(items::TRIDENT.0, 1)
    };
    let p = t.pos();
    let start = Vec3::new(p.x, t.eye_y() - f64::from(0.1_f32), p.z);
    let xd = o.pos.x - p.x;
    let target_y = o.pos.y + f64::from(o.height) * 0.333_333_333_333_333_3;
    let yd = target_y - start.y;
    let zd = o.pos.z - p.z;
    let dist = (xd * xd + zd * zd).sqrt();
    let uncertainty = (14 - t.env.difficulty as i32 * 4) as f32;
    super::trident::throw(
        t,
        start,
        // `getTrajectoryCorrectionFactor`: the trident's gravity 0.05 times 4 (26.4).
        Vec3::new(xd, yd + dist * (0.05 * 4.0), zd),
        item,
        uncertainty,
    );
    let pitch = 1.0 / (t.mob().random.next_float() * 0.4 + 0.8);
    sound(t, names::sound_event::ENTITY_DROWNED_SHOOT, 1.0, pitch);
}

/// `closeToNextPos`: the path's target is within 2 blocks.
fn close_to_next_pos(t: &Tick<'_, '_>) -> bool {
    let Some(path) = t.nav_ref().path.as_ref() else {
        return false;
    };
    let target = path.target;
    let p = t.pos();
    let (dx, dy, dz) = (
        f64::from(target.x) - p.x,
        f64::from(target.y) - p.y,
        f64::from(target.z) - p.z,
    );
    dx * dx + dy * dy + dz * dz < 4.0
}

/// `DrownedGoToBeachGoal.isValidTarget`: two free blocks above a block to stand on.
fn beach_target(t: &Tick<'_, '_>, pos: BlockPos) -> bool {
    let above = BlockPos::new(pos.x, pos.y + 1, pos.z);
    let above2 = BlockPos::new(pos.x, pos.y + 2, pos.z);
    if !t.level.block(above).is_air() || !t.level.block(above2).is_air() {
        return false;
    }
    // `entityCanStandOn`: a sturdy top face.
    t.level.block(pos).misc().sturdy_full & 2 != 0
}

// --- Zombified piglins ----------------------------------------------------------------------

/// `ZombifiedPiglin.customServerAiStep` (with `setTarget`'s anger sound and alert timers,
/// sampled when a target appears).
/// `ZombifiedPiglin.setTarget` for a first target: `FIRST_ANGER_SOUND_DELAY` and
/// `ALERT_INTERVAL`.
pub(crate) fn piglin_first_target(m: &mut MobData) {
    let first = m.random.next_int_between_inclusive(0, 20);
    let alert = m.random.next_int_between_inclusive(80, 120);
    let z = zs_mut(m);
    z.first_anger_sound_in = first;
    z.next_alert = alert;
}

fn piglin_server_ai_step(t: &mut Tick<'_, '_>) {
    let game_time = t.env.game_time;
    if common::is_angry(t.mob_ref(), game_time) {
        let m = t.mob();
        if !m.baby && !zs(m).is_some_and(|z| z.speed_bonus) {
            m.attrs.movement_speed += 0.05;
            zs_mut(m).speed_bonus = true;
        }
        let z = zs_mut(t.mob());
        if z.first_anger_sound_in > 0 {
            z.first_anger_sound_in -= 1;
            if z.first_anger_sound_in == 0 {
                let volume = 2.0;
                let pitch = crate::mob::combat::voice_pitch(t.mob()) * 1.8;
                sound(
                    t,
                    names::sound_event::ENTITY_ZOMBIFIED_PIGLIN_ANGRY,
                    volume,
                    pitch,
                );
            }
        }
    } else if zs(t.mob_ref()).is_some_and(|z| z.speed_bonus) {
        let m = t.mob();
        m.attrs.movement_speed -= 0.05;
        zs_mut(m).speed_bonus = false;
    }
    let range = crate::mob::fam::anger_range(Kind::ZombifiedPiglin);
    common::update_persistent_anger(t, true, range);
    if let Some(target) = t.target() {
        let z = zs_mut(t.mob());
        if z.next_alert > 0 {
            z.next_alert -= 1;
        } else {
            if crate::mob::living::has_line_of_sight(t, target) {
                alert_others(t, target);
            }
            let next = t.mob().random.next_int_between_inclusive(80, 120);
            zs_mut(t.mob()).next_alert = next;
        }
    }
}

/// `ZombifiedPiglin.alertOthers`: the zombified piglins around without a target take it.
fn alert_others(t: &mut Tick<'_, '_>, target: EntityId) {
    let within = t.mob_ref().attrs.follow_range;
    let p = t.pos();
    let area = hybrid_base::Aabb::new(p.x, p.y, p.z, p.x + 1.0, p.y + 1.0, p.z + 1.0)
        .inflate(within, 10.0, within);
    let mut ids = std::mem::take(&mut t.cx.ids);
    ids.clear();
    t.ents.store.for_each_in(&area, false, |id| ids.push(id));
    for &id in &ids {
        if id == t.id {
            continue;
        }
        let alerted = t
            .ents
            .mob(id)
            .is_some_and(|m| m.kind == Kind::ZombifiedPiglin)
            && !goals::has_target(t.ents, t.env.difficulty, id)
            && !crate::mob::attack::is_allied(t.ents, t.env, id, target);
        if alerted {
            goals::alert_other(t, id, target);
        }
    }
    t.cx.ids = ids;
}

// --- Combat ---------------------------------------------------------------------------------

pub fn do_hurt_target(t: &mut Tick<'_, '_>, target: EntityId) -> Option<bool> {
    let hit = crate::mob::combat::base_mob_attack(t.level.game_data(), t, target);
    if !hit {
        return Some(false);
    }
    let kind = t.mob_ref().kind;
    if kind == Kind::Giant {
        return Some(true);
    }
    let diff = crate::level::difficulty::at(t.level, t.block_pos()).effective;
    let empty = t
        .mob_ref()
        .equipment
        .get(EquipmentSlot::MainHand)
        .is_empty();
    // `Zombie.doHurtTarget`: a burning zombie with an empty hand sets its target on fire.
    if empty && t.mob_ref().is_on_fire() && t.mob().random.next_float() < diff * 0.3 {
        crate::mob::living::ignite_by(
            t.level.game_data(),
            t.ents,
            target,
            2 * diff as i32 * 20,
            Some(t.id),
        );
    }
    if kind == Kind::Husk && empty {
        let ticks = 140 * diff as i32;
        let me = t.id;
        super::add_effect(
            t.level.game_data(),
            t.ents,
            target,
            effects::EffectInstance::new(effects::MobEffect::HUNGER, ticks, 0),
            Some(me),
        );
    }
    if kind == Kind::Frostbite {
        frostbite::freeze_target(t, target);
    }
    Some(true)
}

pub fn hurt_filter(_h: &mut Hurt<'_, '_>, amount: f32) -> Option<f32> {
    Some(amount)
}

pub fn after_hurt(h: &mut Hurt<'_, '_>, _amount: f32) {
    reinforcements(h);
}

/// `Zombie.hurtServer`'s reinforcements on Hard.
pub fn reinforcements(h: &mut Hurt<'_, '_>) {
    if h.env.difficulty != Difficulty::Hard {
        return;
    }
    let source = h.source;
    let Some(m) = h.ents.mob(h.target) else {
        return;
    };
    // Also on the killing blow: `super.hurtServer` returned true.
    if !is_zombie(m.kind) {
        return;
    }
    let kind = m.kind;
    let Some(target) = m
        .target
        .filter(|_| goals::has_target(h.ents, h.env.difficulty, h.target))
        .or_else(|| super::living_cause(h, &source))
    else {
        return;
    };
    let chance = zs(m).map_or(0.0, |z| z.reinforcement);
    let Some(pos) = h.ents.store.get(h.target).map(|e| e.pos()) else {
        return;
    };
    let Some(m) = h.ents.mob_mut(h.target) else {
        return;
    };
    // `level.isSpawningMonsters()` after the chance roll.
    if f64::from(m.random.next_float()) >= chance
        || !h.env.rules.bool(Rule::SPAWN_MOBS)
        || !h.env.rules.bool(Rule::SPAWN_MONSTERS)
    {
        return;
    }
    let seed = crate::seeds::new_entity_seed(&h.level.seeds);
    let mut new = MobData::new(kind, seed);
    let (x, y, z) = (
        hybrid_base::math::floor(pos.x),
        hybrid_base::math::floor(pos.y),
        hybrid_base::math::floor(pos.z),
    );
    for _ in 0..50 {
        #[allow(
            clippy::expect_used,
            reason = "the target was checked to be a mob above"
        )]
        let r = &mut h.ents.mob_mut(h.target).expect("checked above").random;
        let mut off = || {
            let d = r.next_int_between_inclusive(7, 40);
            d * r.next_int_between_inclusive(-1, 1)
        };
        let (xt, yt, zt) = (x + off(), y + off(), z + off());
        let spawn = BlockPos::new(xt, yt, zt);
        if !placement_ok(h.level, kind, spawn) {
            continue;
        }
        // `checkSpawnRules(..., level.getRandom())`.
        // The real level: at night the open surface is dark enough.
        let level_env = h.level.spawner_env.env;
        if !crate::mob::fam::check_spawn_rules(
            kind,
            h.level,
            &level_env,
            spawn,
            h.env.random,
            SpawnReason::Reinforcement,
        ) {
            continue;
        }
        let at = Vec3::new(f64::from(xt), f64::from(yt), f64::from(zt));
        if player_within(h, at, 7.0)
            || !unobstructed(h, kind, at)
            || !super::box_free(h.level, kind, at, kind == Kind::Drowned)
        {
            continue;
        }
        // `setTarget`: `asValidTarget` drops a creative or spectator attacker.
        if crate::mob::goals::valid_for_others(h.ents, target) {
            crate::mob::goals::assign_target(&mut new, false, Some(target));
        }
        let mut ctx = SpawnContext::at(h.level, spawn, SpawnReason::Reinforcement);
        kinds::finalize_spawn(h.level.game_data(), &mut new, &mut ctx, h.env.random);
        let z = zs_mut(&mut new);
        z.callee_charge = true;
        z.refresh_reinforcement();
        let uuid = crate::seeds::new_uuid(&h.level.seeds);
        // `setPos` only: `LivingEntity`'s constructor yaw, the head facing it, the body at 0.
        let y_rot = crate::mob::constructor_y_rot(seed);
        let rot = hybrid_world::entity::Rotation {
            y_rot,
            x_rot: 0.0,
            y_head_rot: y_rot,
        };
        let id = crate::mob::spawn(h.ents, h.level.network_ids(), uuid, at, rot, new);
        let parent = h.ents.store.get(h.target).map_or(0, |e| e.uuid());
        if !h.spawned(id, crate::hooks::codes::spawn_reason::REINFORCEMENT, parent) {
            return;
        }
        super::spawn_extras(
            h.ents,
            h.level,
            id,
            at,
            ctx.extra,
            SpawnReason::Reinforcement,
        );
        if let Some(m) = h.ents.mob_mut(h.target) {
            let z = zs_mut(m);
            z.caller_charge = true;
            z.refresh_reinforcement();
        }
        return;
    }
    // No place was free: the created zombie took its entity id all the same.
    let _ = h.level.network_ids().next();
}

/// `SpawnPlacements.isSpawnPositionOk` of a zombie kind (in water for drowned).
fn placement_ok(level: &Level, kind: Kind, pos: BlockPos) -> bool {
    if kind == Kind::Drowned {
        let above = BlockPos::new(pos.x, pos.y + 1, pos.z);
        crate::mob::is_water(level.block(pos))
            && !level
                .block(above)
                .has(hybrid_data::block::flags::REDSTONE_CONDUCTOR)
    } else {
        crate::mob::spawn::spawn_position_ok(level, kind.type_id(), pos)
    }
}

/// `level.isUnobstructed(reinforcement)`: no entity that blocks building in its box.
fn unobstructed(h: &Hurt<'_, '_>, kind: Kind, at: Vec3) -> bool {
    let aabb = Dimensions::of(kind.type_id()).bounding_box(at);
    let mut blocked = false;
    h.ents.store.for_each_in(&aabb, false, |id| {
        blocked |= crate::block::dispenser::entity_blocks_building(h.ents, id);
    });
    !blocked
}

/// `hasNearbyAlivePlayer(x, y, z, range)`.
fn player_within(h: &Hurt<'_, '_>, at: Vec3, range: f64) -> bool {
    let area = hybrid_base::Aabb::new(
        at.x - range,
        at.y - range,
        at.z - range,
        at.x + range,
        at.y + range,
        at.z + range,
    );
    let mut found = false;
    h.ents.store.for_each_in(&area, true, |id| {
        if let (Some(p), Some(e)) = (h.ents.player(id), h.ents.store.get(id))
            && !p.survival.is_dead_or_dying()
            && !p.unseen()
            && e.pos().distance_to_sqr(at) < range * range
        {
            found = true;
        }
    });
    found
}

pub fn on_die(_h: &mut Hurt<'_, '_>) {}

// --- Players ----------------------------------------------------------------------------

pub fn interact(ix: &mut Interact<'_, '_>) -> Interaction {
    let Some(m) = ix.ents.mob(ix.target) else {
        return Interaction::Pass;
    };
    if m.kind != Kind::ZombieVillager
        || crate::item::item_id(ix.stack).name() != names::item::GOLDEN_APPLE
    {
        return Interaction::Pass;
    }
    if !m.effects.has(effects::MobEffect::WEAKNESS) {
        return Interaction::Consume;
    }
    crate::mob::animal::use_item(ix.ents, ix.player, ix.hand);
    let starter = ix.ents.store.get(ix.player).map(|e| e.uuid());
    let difficulty = ix.env.difficulty;
    let Some(m) = ix.ents.mob_mut(ix.target) else {
        return Interaction::Success;
    };
    let time = m.random.next_int_bounded(2401) + 3600;
    start_curing(ix.level.game_data(), m, starter, time, difficulty);
    crate::mob::animal::entity_event(ix.ents, ix.env, ix.target, 16);
    if let Some(mut e) = ix.ents.store.get_mut(ix.target) {
        e.mark_data_dirty();
    }
    Interaction::Success
}

/// `startConverting`: weakness goes, strength for the cure time.
fn start_curing(
    data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
    starter: Option<u128>,
    time: i32,
    difficulty: Difficulty,
) {
    let z = zs_mut(m);
    z.cure_starter = starter;
    z.cure_time = time;
    z.curing = true;
    m.effects.remove(effects::MobEffect::WEAKNESS);
    // `Math.min(difficulty.getId() - 1, 0)`: level 0 (no zombie villagers in peaceful).
    let _ = difficulty;
    let amplifier = 0;
    effects::living::add_to_mob(
        data,
        m,
        effects::EffectInstance::new(effects::MobEffect::STRENGTH, time, amplifier),
    );
}

/// `ZombieVillager.removeWhenFarAway`: not while curing or with trade experience.
pub fn zombie_villager_removes_when_far(m: &MobData) -> bool {
    zs(m).is_none_or(|z| !z.curing && z.villager_xp == 0)
}

/// What zombies pick up (`canHoldItem`, `wantsToPickUp`, preferred weapons).
pub fn pick_up_items(t: &mut Tick<'_, '_>) {
    // `Zombie.canHoldItem`: a baby riding something takes no eggs.
    let riding_baby = t.mob_ref().baby && t.ents.vehicle_of(t.id).is_some();
    let rules = match (t.mob_ref().kind, riding_baby) {
        (Kind::Giant, _) => return,
        (Kind::Drowned, false) => PickupRules {
            wants: |d, _, s| {
                zombie_wants(d, false, s) && !in_tag(d, s, hybrid_data::tags::item::SPEARS)
            },
            preferred_weapon: Some(hybrid_data::tags::item::DROWNED_PREFERRED_WEAPONS),
        },
        (Kind::Drowned, true) => PickupRules {
            wants: |d, _, s| {
                zombie_wants(d, true, s) && !in_tag(d, s, hybrid_data::tags::item::SPEARS)
            },
            preferred_weapon: Some(hybrid_data::tags::item::DROWNED_PREFERRED_WEAPONS),
        },
        (Kind::Frostbite, false) => PickupRules {
            wants: |d, _, s| zombie_wants(d, false, s),
            preferred_weapon: Some(hybrid_data::tags::item::FROSTBITE_PREFERRED_WEAPONS),
        },
        (Kind::Frostbite, true) => PickupRules {
            wants: |d, _, s| zombie_wants(d, true, s),
            preferred_weapon: Some(hybrid_data::tags::item::FROSTBITE_PREFERRED_WEAPONS),
        },
        (Kind::ZombifiedPiglin, false) => PickupRules {
            wants: |d, _, s| zombie_can_hold(d, false, s),
            preferred_weapon: None,
        },
        (Kind::ZombifiedPiglin, true) => PickupRules {
            wants: |d, _, s| zombie_can_hold(d, true, s),
            preferred_weapon: None,
        },
        (_, false) => PickupRules {
            wants: |d, _, s| zombie_wants(d, false, s),
            preferred_weapon: None,
        },
        (_, true) => PickupRules {
            wants: |d, _, s| zombie_wants(d, true, s),
            preferred_weapon: None,
        },
    };
    equipment::pick_up_items(t, &rules, None, (1.0, 0.0, 1.0));
}

fn in_tag(
    data: Option<&hybrid_gamedata::GameData>,
    s: &ItemStack,
    tag: hybrid_data::tags::ItemTag,
) -> bool {
    data.is_some_and(|d| d.tags.item(s.item, tag))
}

/// `Zombie.canHoldItem`: babies riding something do not take eggs.
fn zombie_can_hold(
    data: Option<&hybrid_gamedata::GameData>,
    riding_baby: bool,
    s: &ItemStack,
) -> bool {
    !(riding_baby && in_tag(data, s, hybrid_data::tags::item::EGGS))
}

/// `Zombie.wantsToPickUp`: never glow ink sacs.
fn zombie_wants(
    data: Option<&hybrid_gamedata::GameData>,
    riding_baby: bool,
    s: &ItemStack,
) -> bool {
    crate::item::item_id(s).name() != names::item::GLOW_INK_SAC
        && zombie_can_hold(data, riding_baby, s)
}

// --- Client data and storage ------------------------------------------------------------

/// `BlockPos.closerToCenterThan(pos, dist)`.
fn closer_to_center(p: BlockPos, pos: Vec3, dist: f64) -> bool {
    let c = Vec3::new(
        f64::from(p.x) + 0.5,
        f64::from(p.y) + 0.5,
        f64::from(p.z) + 0.5,
    );
    c.distance_to_sqr(pos) < dist * dist
}

/// `MoveThroughVillageGoal(mob, 1.0, true, 4, this::canBreakDoors).canUse`: at night near a
/// village, a path to an occupied village point of interest it has not visited yet.
fn village_can_use(t: &mut Tick<'_, '_>, poi: &mut BlockPos) -> bool {
    if !t.mob_ref().nav.is_ground() {
        return false;
    }
    // `updateVisited`.
    if let Some(v) = zs_mut(t.mob()).village.as_deref_mut()
        && v.visited.len() > 15
    {
        v.visited.remove(0);
    }
    if t.cx.env.is_bright_outside() {
        return false;
    }
    let pos = t.block_pos();
    if !t.ents.poi.is_close_to_village(pos, 6) {
        return false;
    }
    let visited = zs(t.mob_ref())
        .and_then(|z| z.village.as_ref())
        .map(|v| v.visited.clone())
        .unwrap_or_default();
    let find = |t: &Tick<'_, '_>, at: BlockPos| {
        t.ents.poi.find(
            crate::poi::PoiType::is_village,
            |p| !visited.contains(&p),
            at,
            10,
            crate::poi::Occupancy::IsOccupied,
        )
    };
    let land = randompos::land_pos_weighted(t, 15, 7, |t, p| {
        if !t.ents.poi.is_village(p) {
            return f64::NEG_INFINITY;
        }
        find(t, p).map_or(f64::NEG_INFINITY, |q| -q.dist_sqr(pos))
    });
    let Some(land) = land else {
        return false;
    };
    let Some(target) = find(t, BlockPos::containing(land.x, land.y, land.z)) else {
        return false;
    };
    *poi = target;
    let doors = t.mob_ref().can_break_doors;
    t.mob().nav.can_open_doors = doors;
    let mut path = nav::create_path_to(t, target, 0);
    t.mob().nav.can_open_doors = true;
    if path.is_none() {
        let towards = randompos::bottom_center(target);
        let Some(step) = randompos::default_pos_towards(t, 10, 7, towards, randompos::half_pi())
        else {
            return false;
        };
        t.mob().nav.can_open_doors = doors;
        path = nav::create_path_to(t, BlockPos::containing(step.x, step.y, step.z), 0);
        t.mob().nav.can_open_doors = true;
        if path.is_none() {
            return false;
        }
    }
    if let Some(p) = &path {
        let door = p.nodes.iter().find(|n| {
            crate::mob::movement::is_wooden_door(t.level.block(BlockPos::new(n.x, n.y + 1, n.z)))
        });
        if let Some(n) = door {
            let at = BlockPos::new(n.x, n.y, n.z);
            path = nav::create_path_to(t, at, 0);
        }
    }
    let found = path.is_some();
    village_mut(t.mob()).path = path;
    found
}

pub fn goal_flags(g: &Goal) -> u8 {
    use crate::mob::goals::flag::{JUMP, LOOK, MOVE, TARGET};
    match g {
        Goal::DrownedMelee(_) => MOVE | LOOK,
        Goal::DrownedTrident(c) | Goal::FrostbiteRanged(c) => c.flags(),
        Goal::DrownedGoToWater { .. } => MOVE,
        Goal::DrownedGoToBeach(_) => MOVE | JUMP,
        Goal::HurtByIgnoringDrowned(_) => TARGET,
        Goal::SpearUse(_) => MOVE | LOOK,
        Goal::MoveThroughVillage { .. } => MOVE,
        _ => 0,
    }
}

pub fn goal_every_tick(g: &Goal) -> bool {
    matches!(
        g,
        Goal::DrownedMelee(_)
            | Goal::DrownedTrident(_)
            | Goal::FrostbiteRanged(_)
            | Goal::DrownedGoToBeach(_)
    )
}

pub fn goal_can_use(t: &mut Tick<'_, '_>, g: &mut Goal) -> bool {
    match g {
        Goal::MoveThroughVillage { poi } => village_can_use(t, poi),
        Goal::SpearUse(_) => spear_can_use(t),
        Goal::DrownedMelee(melee) => {
            melee.with(t, goals::can_use)
                && t.mob_ref()
                    .target
                    .is_some_and(|id| drowned_ok_target(t, id))
        }
        Goal::DrownedTrident(c) => {
            common::can_use(t, c) && t.mob_ref().equipment.holds(items::TRIDENT.0)
        }
        Goal::FrostbiteRanged(c) => frostbite::ranged_can_use(t, c),
        Goal::DrownedGoToWater { wanted, .. } => {
            if !t.cx.env.is_bright_outside() || t.mob_ref().fluids.in_water() {
                return false;
            }
            let pos = t.block_pos();
            for _ in 0..10 {
                let r = &mut t.mob().random;
                let dx = r.next_int_bounded(20) - 10;
                let dy = 2 - r.next_int_bounded(8);
                let dz = r.next_int_bounded(20) - 10;
                let p = BlockPos::new(pos.x + dx, pos.y + dy, pos.z + dz);
                if t.level.block(p).block() == hybrid_data::block::ids::WATER {
                    *wanted = randompos::bottom_center(p);
                    return true;
                }
            }
            false
        }
        Goal::DrownedGoToBeach(mtb) => {
            mtb.can_use(t, beach_target, MoveToBlock::default_next_start_tick)
                && !t.cx.env.is_bright_outside()
                && t.mob_ref().fluids.in_water()
                && t.pos().y >= f64::from(t.cx.env.sea_level - 3)
        }
        Goal::DrownedSwimUp { .. } => {
            !t.cx.env.is_bright_outside()
                && t.mob_ref().fluids.in_water()
                && t.pos().y < f64::from(t.cx.env.sea_level - 2)
        }
        Goal::HurtByIgnoringDrowned(h) => {
            let by = t.mob_ref().last_hurt_by_mob;
            if by.is_some_and(|b| t.ents.mob(b).is_some_and(|m| m.kind == Kind::Drowned)) {
                return false;
            }
            h.with(t, goals::can_use)
        }
        _ => false,
    }
}

pub fn goal_can_continue(t: &mut Tick<'_, '_>, g: &mut Goal) -> bool {
    match g {
        Goal::MoveThroughVillage { poi } => {
            !t.mob_ref().nav.is_done() && {
                let width = f64::from(t.core().dims().width);
                !closer_to_center(*poi, t.pos(), width + 4.0)
            }
        }
        Goal::SpearUse(s) => spear_can_continue(t, s),
        Goal::DrownedMelee(melee) => {
            melee.with(t, goals::can_continue)
                && t.mob_ref()
                    .target
                    .is_some_and(|id| drowned_ok_target(t, id))
        }
        Goal::DrownedTrident(c) => common::can_continue(t, c),
        Goal::FrostbiteRanged(c) => frostbite::ranged_can_continue(t, c),
        Goal::DrownedGoToWater { .. } => !t.nav_ref().is_done(),
        Goal::DrownedGoToBeach(mtb) => mtb.can_continue(t, beach_target),
        Goal::DrownedSwimUp { stuck, .. } => {
            !*stuck
                && !t.cx.env.is_bright_outside()
                && t.mob_ref().fluids.in_water()
                && t.pos().y < f64::from(t.cx.env.sea_level - 2)
        }
        Goal::HurtByIgnoringDrowned(h) => h.with(t, goals::can_continue),
        _ => false,
    }
}

pub fn goal_start(t: &mut Tick<'_, '_>, g: &mut Goal) {
    match g {
        Goal::MoveThroughVillage { .. } => {
            let path = village_mut(t.mob()).path.take();
            nav::move_to_path(t, path, 1.0);
        }
        Goal::SpearUse(s) => spear_start(t, s),
        Goal::DrownedMelee(melee) => melee.with(t, goals::start),
        Goal::DrownedTrident(c) => {
            common::start(t, c);
            goals::set_aggressive(t, true);
            crate::mob::projectile::start_using_item(t);
        }
        Goal::FrostbiteRanged(c) => frostbite::ranged_start(t, c),
        Goal::DrownedGoToWater { speed, wanted } => {
            nav::move_to_pos(t, *wanted, *speed);
        }
        Goal::DrownedGoToBeach(mtb) => {
            zs_mut(t.mob()).searching_for_land = false;
            mtb.start(t);
        }
        Goal::DrownedSwimUp { stuck, .. } => {
            zs_mut(t.mob()).searching_for_land = true;
            *stuck = false;
        }
        Goal::HurtByIgnoringDrowned(h) => h.with(t, goals::start),
        _ => {}
    }
}

pub fn goal_stop(t: &mut Tick<'_, '_>, g: &mut Goal) {
    match g {
        Goal::MoveThroughVillage { poi } => {
            if t.mob_ref().nav.is_done() || closer_to_center(*poi, t.pos(), 4.0) {
                let poi = *poi;
                village_mut(t.mob()).visited.push(poi);
            }
        }
        Goal::SpearUse(s) => spear_stop(t, s),
        Goal::DrownedMelee(melee) => melee.with(t, goals::stop),
        Goal::DrownedTrident(c) => {
            common::stop(t, c);
            crate::mob::projectile::stop_using_item(t);
            goals::set_aggressive(t, false);
        }
        Goal::FrostbiteRanged(c) => frostbite::ranged_stop(t, c),
        Goal::DrownedSwimUp { .. } => zs_mut(t.mob()).searching_for_land = false,
        Goal::HurtByIgnoringDrowned(h) => h.with(t, goals::stop),
        _ => {}
    }
}

pub fn goal_tick(t: &mut Tick<'_, '_>, g: &mut Goal) {
    match g {
        Goal::SpearUse(s) => spear_tick(t, s),
        Goal::DrownedMelee(melee) => melee.with(t, goals::tick),
        Goal::DrownedTrident(c) | Goal::FrostbiteRanged(c) => common::tick(t, c),
        Goal::DrownedGoToBeach(mtb) => {
            let b = mtb.block_pos;
            mtb.tick(t, BlockPos::new(b.x, b.y + 1, b.z), 1.0);
        }
        Goal::DrownedSwimUp { speed, stuck } => {
            let sea = t.cx.env.sea_level;
            if t.pos().y < f64::from(sea - 1) && (t.nav_ref().is_done() || close_to_next_pos(t)) {
                let p = t.pos();
                let towards = Vec3::new(p.x, f64::from(sea - 1), p.z);
                match randompos::default_pos_towards(t, 4, 8, towards, randompos::half_pi()) {
                    Some(next) => {
                        nav::move_to_pos(t, next, *speed);
                    }
                    None => *stuck = true,
                }
            }
        }
        Goal::HurtByIgnoringDrowned(h) => h.with(t, goals::tick),
        _ => {}
    }
}

#[cfg(test)]
mod tests;
