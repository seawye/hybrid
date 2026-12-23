//! `Parrot`: taming with seeds, cookies poison it, flying wander to trees, following other
//! mobs, imitating hostile mobs and landing on its owner's shoulder.

use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::names;
use hybrid_world::entity::EntityId;

use super::{
    G, Goal as FamGoal, Interact, SpawnContext, consume, dirty, event, fam, in_tag, st_mut,
};
use crate::mob::animal::Interaction;
use crate::mob::fam::SpawnReason;
use crate::mob::goals::{flag, reduced};
use crate::mob::kinds::Kind;
use crate::mob::nav::{MoveKind, NavKind};
use crate::mob::{MobData, Tick, nav, randompos};
use crate::rules::Difficulty;
use crate::state::Level;

pub use crate::state::mob::fam::companion::parrot::Goal;

pub fn flags(g: &Goal) -> u8 {
    match g {
        Goal::Wander { .. } => flag::MOVE,
        Goal::FollowMob { .. } => flag::MOVE | flag::LOOK,
        Goal::LandOnShoulder { .. } => 0,
    }
}

/// `registerGoals` and the flying navigation of the parrot.
pub fn register_goals(m: &mut MobData) {
    let g = &mut m.goals;
    g.add(
        0,
        fam(FamGoal::TamePanic {
            speed: 1.25,
            env_only: false,
            pos: Vec3::ZERO,
        }),
    );
    g.add(0, G::Float);
    g.add(1, G::look_at_player(8.0));
    g.add(2, G::SitWhenOrdered);
    g.add(2, G::follow_owner(1.0, 5.0, 1.0));
    g.add(
        2,
        fam(FamGoal::Parrot(Goal::Wander {
            speed: 1.0,
            wanted: Vec3::ZERO,
        })),
    );
    g.add(
        3,
        fam(FamGoal::Parrot(Goal::LandOnShoulder { sitting: false })),
    );
    g.add(
        3,
        fam(FamGoal::Parrot(Goal::FollowMob {
            following: None,
            recalc: 0,
        })),
    );
    m.nav.kind = NavKind::Flying;
    m.nav.can_open_doors = false;
    m.nav.can_float = true;
    m.move_ctl.kind = MoveKind::Flying {
        max_turn: 10,
        hovers: false,
    };
}

/// `finalizeSpawn`: a random variant, never a baby.
pub fn finalize_spawn(
    m: &mut MobData,
    _ctx: &mut SpawnContext<'_>,
    random: &mut crate::mob::fam::SpawnRandom,
) {
    m.variant = random.next_int_bounded(5);
}

/// `MOB_SOUND_MAP`: the imitable mob kinds and their imitated sounds.
const MOB_SOUNDS: &[(Kind, &str)] = &[
    (Kind::Blaze, names::sound_event::ENTITY_PARROT_IMITATE_BLAZE),
    (
        Kind::Bogged,
        names::sound_event::ENTITY_PARROT_IMITATE_BOGGED,
    ),
    (
        Kind::Breeze,
        names::sound_event::ENTITY_PARROT_IMITATE_BREEZE,
    ),
    (
        Kind::CamelHusk,
        names::sound_event::ENTITY_PARROT_IMITATE_CAMEL_HUSK,
    ),
    (
        Kind::CaveSpider,
        names::sound_event::ENTITY_PARROT_IMITATE_SPIDER,
    ),
    (
        Kind::Creaking,
        names::sound_event::ENTITY_PARROT_IMITATE_CREAKING,
    ),
    (
        Kind::Creeper,
        names::sound_event::ENTITY_PARROT_IMITATE_CREEPER,
    ),
    (
        Kind::Drowned,
        names::sound_event::ENTITY_PARROT_IMITATE_DROWNED,
    ),
    (
        Kind::ElderGuardian,
        names::sound_event::ENTITY_PARROT_IMITATE_ELDER_GUARDIAN,
    ),
    (
        Kind::EnderDragon,
        names::sound_event::ENTITY_PARROT_IMITATE_ENDER_DRAGON,
    ),
    (
        Kind::Endermite,
        names::sound_event::ENTITY_PARROT_IMITATE_ENDERMITE,
    ),
    (
        Kind::Evoker,
        names::sound_event::ENTITY_PARROT_IMITATE_EVOKER,
    ),
    (
        Kind::Frostbite,
        names::sound_event::ENTITY_PARROT_IMITATE_FROSTBITE,
    ),
    (Kind::Ghast, names::sound_event::ENTITY_PARROT_IMITATE_GHAST),
    (Kind::HappyGhast, "minecraft:intentionally_empty"),
    (
        Kind::Guardian,
        names::sound_event::ENTITY_PARROT_IMITATE_GUARDIAN,
    ),
    (
        Kind::Hoglin,
        names::sound_event::ENTITY_PARROT_IMITATE_HOGLIN,
    ),
    (Kind::Husk, names::sound_event::ENTITY_PARROT_IMITATE_HUSK),
    (
        Kind::Illusioner,
        names::sound_event::ENTITY_PARROT_IMITATE_ILLUSIONER,
    ),
    (
        Kind::MagmaCube,
        names::sound_event::ENTITY_PARROT_IMITATE_MAGMA_CUBE,
    ),
    (
        Kind::Parched,
        names::sound_event::ENTITY_PARROT_IMITATE_PARCHED,
    ),
    (
        Kind::Phantom,
        names::sound_event::ENTITY_PARROT_IMITATE_PHANTOM,
    ),
    (
        Kind::Piglin,
        names::sound_event::ENTITY_PARROT_IMITATE_PIGLIN,
    ),
    (
        Kind::PiglinBrute,
        names::sound_event::ENTITY_PARROT_IMITATE_PIGLIN_BRUTE,
    ),
    (
        Kind::Pillager,
        names::sound_event::ENTITY_PARROT_IMITATE_PILLAGER,
    ),
    (
        Kind::Ravager,
        names::sound_event::ENTITY_PARROT_IMITATE_RAVAGER,
    ),
    (
        Kind::Shulker,
        names::sound_event::ENTITY_PARROT_IMITATE_SHULKER,
    ),
    (
        Kind::Silverfish,
        names::sound_event::ENTITY_PARROT_IMITATE_SILVERFISH,
    ),
    (
        Kind::Skeleton,
        names::sound_event::ENTITY_PARROT_IMITATE_SKELETON,
    ),
    (Kind::Slime, names::sound_event::ENTITY_PARROT_IMITATE_SLIME),
    (
        Kind::Spider,
        names::sound_event::ENTITY_PARROT_IMITATE_SPIDER,
    ),
    (Kind::Stray, names::sound_event::ENTITY_PARROT_IMITATE_STRAY),
    (Kind::Vex, names::sound_event::ENTITY_PARROT_IMITATE_VEX),
    (
        Kind::Vindicator,
        names::sound_event::ENTITY_PARROT_IMITATE_VINDICATOR,
    ),
    (
        Kind::Warden,
        names::sound_event::ENTITY_PARROT_IMITATE_WARDEN,
    ),
    (Kind::Witch, names::sound_event::ENTITY_PARROT_IMITATE_WITCH),
    (
        Kind::Wither,
        names::sound_event::ENTITY_PARROT_IMITATE_WITHER,
    ),
    (
        Kind::WitherSkeleton,
        names::sound_event::ENTITY_PARROT_IMITATE_WITHER_SKELETON,
    ),
    (
        Kind::Zoglin,
        names::sound_event::ENTITY_PARROT_IMITATE_ZOGLIN,
    ),
    (
        Kind::Zombie,
        names::sound_event::ENTITY_PARROT_IMITATE_ZOMBIE,
    ),
    (
        Kind::ZombieHorse,
        names::sound_event::ENTITY_PARROT_IMITATE_ZOMBIE_HORSE,
    ),
    (
        Kind::ZombieNautilus,
        names::sound_event::ENTITY_PARROT_IMITATE_ZOMBIE_NAUTILUS,
    ),
    (
        Kind::ZombieVillager,
        names::sound_event::ENTITY_PARROT_IMITATE_ZOMBIE_VILLAGER,
    ),
];

/// The imitated sound of a mob kind (`MOB_SOUND_MAP`).
pub fn imitated_sound(kind: Kind) -> Option<&'static str> {
    MOB_SOUNDS.iter().find(|(k, _)| *k == kind).map(|(_, s)| *s)
}

/// `getAmbientSound` → `getAmbient(level, level.getRandom())`.
pub fn ambient_sound(t: &mut Tick<'_, '_>) -> &'static str {
    ambient(t.env.difficulty, &mut *t.env.random)
}

/// `Parrot.getAmbient(level, random)`: one in a thousand an imitated sound of a random
/// imitable kind (Vanilla's order of that map is a hash order).
pub fn ambient(difficulty: Difficulty, random: &mut impl RandomSource) -> &'static str {
    if difficulty != Difficulty::Peaceful && random.next_int_bounded(1000) == 0 {
        let n = i32::try_from(MOB_SOUNDS.len()).unwrap_or(i32::MAX);
        let i = usize::try_from(random.next_int_bounded(n)).unwrap_or(0);
        return MOB_SOUNDS[i].1;
    }
    names::sound_event::ENTITY_PARROT_AMBIENT
}

/// `Parrot.aiStep`: imitating nearby hostiles, the slow fall while flapping.
/// `Parrot.aiStep` before `super.aiStep()`: now and then it imitates a mob nearby (with the
/// level's random).
pub fn ai_step_start(t: &mut Tick<'_, '_>) {
    if t.env.random.next_int_bounded(400) == 0 {
        imitate_nearby(t);
    }
}

pub fn ai_step(t: &mut Tick<'_, '_>) {
    let v = t.velocity();
    if !t.on_ground() && v.y < 0.0 {
        t.set_velocity(v.multiply(1.0, 0.6, 1.0));
    }
    let delta = if t.on_ground() { -0.3 } else { 1.2 };
    let flap = &mut st_mut(t.mob()).flap;
    *flap = (*flap + delta).clamp(0.0, 1.0);
}

/// `imitateNearbyMobs`: half the time a sound of a random imitable mob within 20 blocks.
fn imitate_nearby(t: &mut Tick<'_, '_>) {
    if !t.mob_ref().is_alive() || t.mob_ref().silent {
        return;
    }
    let area = t.aabb().inflate(20.0, 20.0, 20.0);
    let mut ids = std::mem::take(&mut t.cx.ids);
    let found = imitation(t.ents, &area, &mut *t.env.random, &mut ids);
    t.cx.ids = ids;
    if let Some((s, pitch)) = found {
        crate::mob::kinds::play_sound(t, s, 0.7, pitch);
    }
}

/// `imitateNearbyMobs` of a living, non-silent entity whose box inflated by 20 is `area`,
/// with the level's `random`: the imitated sound and its pitch, `None` when it plays none
/// (`ids` is scratch space).
pub fn imitation(
    ents: &crate::state::Entities,
    area: &hybrid_base::Aabb,
    random: &mut impl RandomSource,
    ids: &mut Vec<EntityId>,
) -> Option<(&'static str, f32)> {
    if random.next_int_bounded(2) != 0 {
        return None;
    }
    ids.clear();
    ents.store.for_each_in(area, false, |id| {
        if ents
            .mob(id)
            .is_some_and(|m| imitated_sound(m.kind).is_some())
        {
            ids.push(id);
        }
    });
    if ids.is_empty() {
        return None;
    }
    let n = i32::try_from(ids.len()).unwrap_or(i32::MAX);
    let i = usize::try_from(random.next_int_bounded(n)).unwrap_or(0);
    let sound = ents
        .mob(ids[i])
        .filter(|m| !m.silent)
        .and_then(|m| imitated_sound(m.kind))?;
    let pitch = (random.next_float() - random.next_float()) * 0.2 + 1.0;
    Some((sound, pitch))
}

/// Parrots ignore `doHurtTarget` overrides.
pub fn do_hurt_target(_t: &mut Tick<'_, '_>, _target: EntityId) -> Option<bool> {
    None
}

/// `Parrot.mobInteract`: seeds tame one in ten, cookies kill it, the owner sits it down.
pub fn interact(ix: &mut Interact<'_, '_>) -> Interaction {
    let Some(m) = ix.ents.mob(ix.target) else {
        return Interaction::Pass;
    };
    let tame = m.tame;
    if !tame
        && in_tag(
            ix.level.game_data(),
            ix.stack,
            hybrid_data::tags::item::PARROT_FOOD,
        )
    {
        consume(ix);
        let pitch = ix.ents.mob_mut(ix.target).map_or(1.0, |m| {
            1.0 + (m.random.next_float() - m.random.next_float()) * 0.2
        });
        super::sound(ix, names::sound_event::ENTITY_PARROT_EAT, 1.0, pitch);
        let owner = super::player_uuid(ix);
        let tamed = ix
            .ents
            .mob_mut(ix.target)
            .is_some_and(|m| m.random.next_int_bounded(10) == 0)
            && owner.is_none_or(|o| crate::mob::tame::tame_event(ix.ents, ix.target, o));
        if tamed {
            if let (Some(m), Some(o)) = (ix.ents.mob_mut(ix.target), owner) {
                super::tame_by(m, o);
            }
            let (target, player) = (ix.target, ix.player);
            crate::mob::tame::award_tame(ix.level.game_data(), ix.ents, target, player);
            event(ix, 7);
        } else {
            event(ix, 6);
        }
        dirty(ix);
        return Interaction::Success;
    }
    if in_tag(
        ix.level.game_data(),
        ix.stack,
        hybrid_data::tags::item::PARROT_POISONOUS_FOOD,
    ) {
        consume(ix);
        if let Some(m) = ix.ents.mob_mut(ix.target) {
            crate::effect::living::add_to_mob(
                ix.level.game_data(),
                m,
                hybrid_item::effect::EffectInstance::new(
                    hybrid_item::effect::MobEffect::POISON,
                    900,
                    0,
                ),
            );
        }
        let kind = ix.env.types.player_attack;
        let source = crate::mob::combat::entity_source(ix.ents, kind, ix.player, ix.player);
        crate::mob::combat::hurt(
            ix.level,
            ix.ents,
            ix.env,
            ix.cx,
            ix.target,
            source,
            f32::MAX,
        );
        return Interaction::Success;
    }
    let flying = ix.ents.store.get(ix.target).is_some_and(|e| {
        !e.flags()
            .contains(hybrid_world::entity::EntityFlags::ON_GROUND)
    });
    if !flying && tame && super::owned_by(ix) {
        if let Some(m) = ix.ents.mob_mut(ix.target) {
            m.order_to_sit = !m.order_to_sit;
        }
        return Interaction::Success;
    }
    super::animal_interact(ix)
}

/// `PathfinderMob.getWalkTargetValue` (parrots have no preference).
pub fn walk_target_value(_level: &Level, _pos: BlockPos) -> f64 {
    0.0
}

/// `checkParrotSpawnRules`: `#parrots_spawnable_on` below and bright enough.
pub fn spawn_rules(level: &Level, pos: BlockPos, reason: SpawnReason) -> bool {
    super::below_is(level, pos, &crate::block::place::tags::PARROTS_SPAWNABLE_ON)
        && super::bright_enough(level, pos, reason)
}

// --- Goals --------------------------------------------------------------------------------

/// `ParrotWanderGoal.getTreePos`: an empty spot on leaves or logs within 3 and 6 blocks.
fn tree_pos(t: &Tick<'_, '_>) -> Option<Vec3> {
    let p = t.pos();
    let me = t.block_pos();
    let (x0, y0, z0) = (
        hybrid_base::math::floor(p.x - 3.0),
        hybrid_base::math::floor(p.y - 6.0),
        hybrid_base::math::floor(p.z - 3.0),
    );
    let (x1, y1, z1) = (
        hybrid_base::math::floor(p.x + 3.0),
        hybrid_base::math::floor(p.y + 6.0),
        hybrid_base::math::floor(p.z + 3.0),
    );
    // `BlockPos.betweenClosed` order: x fastest, then y, then z.
    for z in z0..=z1 {
        for y in y0..=y1 {
            for x in x0..=x1 {
                let pos = BlockPos::new(x, y, z);
                if pos == me {
                    continue;
                }
                let below = t.level.block(BlockPos::new(x, y - 1, z));
                // `instanceof LeavesBlock || #logs`.
                let sit = below.block().name().ends_with("_leaves")
                    || crate::block::place::tags::LOGS.has(t.level.game_data(), below);
                if sit
                    && t.level.block(pos).is_air()
                    && t.level.block(BlockPos::new(x, y + 1, z)).is_air()
                {
                    return Some(randompos::bottom_center(pos));
                }
            }
        }
    }
    None
}

pub fn can_use(t: &mut Tick<'_, '_>, g: &mut Goal) -> bool {
    match g {
        Goal::Wander { wanted, .. } => {
            if t.mob_ref().no_action_time >= 100 {
                return false;
            }
            if t.mob().random.next_int_bounded(reduced(120)) != 0 {
                return false;
            }
            let mut pos = None;
            if t.mob_ref().fluids.in_water() {
                pos = randompos::land_pos(t, 15, 15);
            }
            if t.mob().random.next_float() >= 0.001 {
                pos = tree_pos(t);
            }
            let pos = pos.or_else(|| randompos::water_avoiding_flying_pos(t));
            match pos {
                Some(p) => {
                    *wanted = p;
                    true
                }
                None => false,
            }
        }
        Goal::FollowMob { following, .. } => {
            let area = t.aabb().inflate(7.0, 7.0, 7.0);
            let me = t.id;
            let kind = t.mob_ref().kind;
            let mut found = None;
            let ents = &*t.ents;
            ents.store.for_each_in(&area, false, |id| {
                if found.is_some() || id == me {
                    return;
                }
                let visible = ents.store.get(id).is_some_and(|e| {
                    !e.flags()
                        .contains(hybrid_world::entity::EntityFlags::INVISIBLE)
                });
                if ents.mob(id).is_some_and(|m| m.kind != kind) && visible {
                    found = Some(id);
                }
            });
            *following = found;
            found.is_some()
        }
        Goal::LandOnShoulder { .. } => can_land_on_shoulder(t),
    }
}

/// `LandOnOwnersShoulderGoal.canUse`: the owner is a player here that is no spectator and not
/// in water, the parrot is not ordered to sit and rode no shoulder for 100 ticks
/// (`canSitOnShoulder`; `rideCooldownCounter` counts like `tickCount`).
fn can_land_on_shoulder(t: &Tick<'_, '_>) -> bool {
    let m = t.mob_ref();
    let Some(owner) = crate::mob::tame::owner_of(t.ents, m) else {
        return false;
    };
    let Some(p) = t.ents.player(owner) else {
        return false;
    };
    let can_be_sat_on = !p.unseen()
        && !p.survival.flying
        && !p.survival.fluids.in_water()
        && !p.survival.in_powder_snow;
    !m.order_to_sit && can_be_sat_on && m.tick_count > 100
}

/// `ShoulderRidingEntity.setEntityOnShoulder` with `ServerPlayer.setEntityOnShoulder`: the
/// parrot's NBT goes onto a free shoulder of a player on the ground, out of vehicles and
/// water, and the parrot leaves the world.
fn set_on_shoulder(t: &mut Tick<'_, '_>, owner: EntityId) -> bool {
    let on_ground = t.ents.store.get(owner).is_some_and(|e| {
        e.flags()
            .contains(hybrid_world::entity::EntityFlags::ON_GROUND)
    });
    let riding = t.ents.vehicle_of(owner).is_some();
    let Some(core) = t.ents.store.get(t.id) else {
        return false;
    };
    let tag = crate::mob::nbt::save_mob(t.level.game_data(), &core, t.mob_ref());
    let game_time = t.game_time();
    let Some(p) = t.ents.player_mut(owner) else {
        return false;
    };
    if riding || !on_ground || p.survival.fluids.in_water() || p.survival.in_powder_snow {
        return false;
    }
    if !p.survival.shoulders.put(tag, game_time) {
        return false;
    }
    if let Some(mut e) = t.ents.store.get_mut(owner) {
        e.mark_data_dirty();
    }
    t.mob().removed = true;
    true
}

pub fn can_continue(t: &mut Tick<'_, '_>, g: &mut Goal) -> bool {
    match g {
        Goal::Wander { .. } => !t.nav_ref().is_done() && t.ents.vehicle_of(t.id).is_none(),
        Goal::FollowMob { following, .. } => {
            let Some(o) = following.and_then(|id| t.other(id)) else {
                return false;
            };
            !t.nav_ref().is_done() && o.pos.distance_to_sqr(t.pos()) > 9.0
        }
        Goal::LandOnShoulder { .. } => can_land_on_shoulder(t),
    }
}

pub fn start(t: &mut Tick<'_, '_>, g: &mut Goal) {
    match g {
        Goal::Wander { speed, wanted } => {
            nav::move_to_pos(t, *wanted, *speed);
        }
        Goal::FollowMob { recalc, .. } => *recalc = 0,
        Goal::LandOnShoulder { sitting } => *sitting = false,
    }
}

pub fn stop(t: &mut Tick<'_, '_>, g: &mut Goal) {
    match g {
        Goal::Wander { .. } => t.nav().stop(),
        Goal::FollowMob { following, .. } => {
            *following = None;
            t.nav().stop();
        }
        Goal::LandOnShoulder { .. } => {}
    }
}

pub fn tick(t: &mut Tick<'_, '_>, g: &mut Goal) {
    if let Goal::LandOnShoulder { sitting } = g {
        if *sitting || t.mob_ref().in_sitting_pose || t.ents.is_leashed(t.id) {
            return;
        }
        let owner = crate::mob::tame::owner_of(t.ents, t.mob_ref());
        if let Some(owner) = owner
            && t.ents.player(owner).is_some()
            && t.ents
                .store
                .get(owner)
                .is_some_and(|e| e.aabb().intersects(&t.aabb()))
        {
            *sitting = set_on_shoulder(t, owner);
        }
        return;
    }
    if let Goal::FollowMob { following, recalc } = g {
        if t.ents.is_leashed(t.id) {
            return;
        }
        let Some(o) = following.and_then(|id| t.other(id)) else {
            return;
        };
        t.mob()
            .look
            .set_look_at(Vec3::new(o.pos.x, o.eye_y, o.pos.z), 10.0, 40.0);
        *recalc -= 1;
        if *recalc > 0 {
            return;
        }
        *recalc = reduced(10);
        let p = t.pos();
        let d = p.distance_to_sqr(o.pos);
        if d > 9.0 {
            nav::move_to_entity(t, o.pos, 1, 1.0);
        } else {
            t.nav().stop();
            if d <= 3.0 {
                let back = Vec3::new(p.x - (o.pos.x - p.x), p.y, p.z - (o.pos.z - p.z));
                nav::move_to_pos(t, back, 1.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use hybrid_base::random::LegacyRandom;
    use hybrid_world::entity::{NetworkId, NewEntity};

    use super::*;

    fn spawn(ents: &mut crate::state::Entities, kind: Kind, nid: i32, x: f64) -> EntityId {
        let new = NewEntity::new(kind.type_id(), NetworkId(nid), 0, Vec3::new(x, 64.0, 0.0));
        ents.spawn_mob(new, MobData::new(kind, 1))
    }

    /// `imitateNearbyMobs` (also of a parrot on a player's shoulder): half the time a sound of
    /// an imitable mob within the area, never of the others, then its pitch.
    #[test]
    fn imitates_only_imitable_mobs() {
        let mut ents = crate::state::Entities::default();
        spawn(&mut ents, Kind::Cow, 1, 2.0);
        let area = hybrid_base::Aabb::new(-20.0, 44.0, -20.0, 20.0, 84.0, 20.0);
        let mut ids = Vec::new();
        for seed in 0..20 {
            let mut r = LegacyRandom::new(seed);
            assert_eq!(imitation(&ents, &area, &mut r, &mut ids), None);
        }
        spawn(&mut ents, Kind::Zombie, 2, 3.0);
        let mut found = 0;
        for i in 0..20_i64 {
            let seed = i.wrapping_mul(0x5DEE_CE66_D1CE_4E5B);
            let mut r = LegacyRandom::new(seed);
            let first_half = LegacyRandom::new(seed).next_int_bounded(2) == 0;
            let got = imitation(&ents, &area, &mut r, &mut ids);
            assert_eq!(got.is_some(), first_half);
            if let Some((sound, pitch)) = got {
                assert_eq!(sound, "minecraft:entity.parrot.imitate.zombie");
                assert!((0.8..=1.2).contains(&pitch));
                found += 1;
            }
        }
        assert!(found > 0);
    }
}
