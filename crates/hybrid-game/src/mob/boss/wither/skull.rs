//! Wither skulls: the projectiles the wither shoots.

use super::super::data;
use super::super::special::{SpecialData, SpecialTick};
use super::can_destroy;
use crate::effect::{EffectInstance, MobEffect};
use crate::level::explosion::BlockResistance;
use crate::mob::physics::{self, Blocks};
use crate::mob::{ExplosionRequest, MobData, WorldAction, atan2_deg, combat, living};
use crate::rules::Difficulty;
use crate::state::Entities;
use crate::state::damage::DamageSource;
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_nbt::{Compound, Tag};
use hybrid_world::entity::{EntityId, Rotation};

pub use crate::state::mob::boss::wither::skull::Skull;

/// `ProjectileUtil.rotateTowardsMovement(this, 0.2F)`.
fn rotate_towards_movement(rot: &mut Rotation, v: Vec3) {
    let hd = (v.x * v.x + v.z * v.z).sqrt();
    let x_target = (atan2_deg(v.y, hd) as f32) - 90.0;
    let y_target = (atan2_deg(v.z, v.x) as f32) + 90.0;
    let lerp = |old: f32, new: f32| {
        let mut old = old;
        while new - old < -180.0 {
            old -= 360.0;
        }
        while new - old >= 180.0 {
            old += 360.0;
        }
        old + (new - old) * 0.2
    };
    rot.x_rot = lerp(rot.x_rot, x_target);
    rot.y_rot = lerp(rot.y_rot, y_target);
}

/// Whether the skull can hit `other` (`Projectile.canHitEntity`).
fn can_hit(ents: &Entities, skull: &Skull, id: EntityId, other: EntityId) -> bool {
    other != id
        && crate::mob::projectile::can_hit_entity(ents, other, skull.owner, skull.left_owner)
}

/// Where the segment enters `b`, as a fraction (`AABB.clip`).
fn segment_box(from: Vec3, to: Vec3, b: &Aabb) -> Option<f64> {
    crate::mob::projectile::segment_box(from, to, b)
}

/// `WitherSkull.tick` (`AbstractHurtingProjectile.tick`).
pub fn tick_skull(t: &mut SpecialTick<'_, '_>) {
    let id = t.id;
    let Some(SpecialData::WitherSkull(skull)) = t.ents.special(id) else {
        return;
    };
    let mut skull = (**skull).clone();
    let Some(e) = t.ents.store.get(id) else {
        return;
    };
    let mut pos = e.pos();
    let mut velocity = e.velocity();
    let mut rot = e.rot();
    let aabb = e.aabb();
    skull.tick_count += 1;
    let block = BlockPos::containing(pos.x, pos.y, pos.z);
    // `applyInertia`; `isInWater()`: what the last tick's `baseTick` saw.
    let inertia = if skull.fluids.in_water {
        f64::from(0.8_f32)
    } else if skull.dangerous {
        f64::from(0.73_f32)
    } else {
        f64::from(0.95_f32)
    };
    velocity = (velocity + velocity.normalize() * skull.acceleration_power) * inertia;
    // `getOwner`: by its UUID (also after a load), never a removed entity (the skull flies on
    // without one); only an unloaded chunk discards it
    // (`(owner == null || !owner.isRemoved()) && hasChunkAt`).
    if skull.owner_uuid.is_none() {
        skull.owner_uuid = skull
            .owner
            .and_then(|o| t.ents.store.get(o))
            .map(|e| e.uuid());
    }
    skull.owner = crate::mob::missile::resolve_owner(t.ents, skull.owner, skull.owner_uuid)
        .filter(|&o| t.ents.mob(o).is_none_or(|m| !m.removed));
    if !t.level.is_loaded(block) {
        t.cx.discarded.push(id);
        return;
    }
    // `ProjectileUtil.getHitResultOnMoveVector` with the collider clip.
    let to = pos + velocity;
    let block_hit = physics::clip(t.level as &dyn Blocks, pos, to);
    let end = block_hit.map_or(to, |(_, p)| p);
    let margin = f64::from(((skull.tick_count - 2) as f32 / 20.0).clamp(0.0, 0.3));
    let area = aabb
        .expand_towards(velocity.x, velocity.y, velocity.z)
        .inflate(1.0, 1.0, 1.0);
    let mut best: Option<(EntityId, f64, Vec3)> = None;
    {
        let ents = &*t.ents;
        ents.store.for_each_in(&area, false, |other| {
            if !can_hit(ents, &skull, id, other) {
                return;
            }
            let Some(oe) = ents.store.get(other) else {
                return;
            };
            let grown = oe.aabb().inflate(margin, margin, margin);
            if let Some(f) = segment_box(pos, end, &grown) {
                let hit = pos + (end - pos) * f;
                let d = pos.distance_to_sqr(hit);
                if best.is_none_or(|(_, bd, _)| d < bd) {
                    best = Some((other, d, hit));
                }
            }
        });
    }
    let hit_entity = best.map(|(other, _, at)| (other, at));
    // Bukkit's `ProjectileHitEvent`: a cancelled hit is ignored, the skull flies on.
    let hit_event = |what| crate::mob::missile::hit_event(t.level, t.ents, id, skull.owner, what);
    let hit_entity =
        hit_entity.filter(|&(target, _)| hit_event(crate::mob::missile::HitWhat::Entity(target)));
    let block_hit = block_hit.filter(|&(block, at)| {
        hit_entity.is_some() || hit_event(crate::mob::missile::HitWhat::Block(block, at))
    });
    let new_pos = match (hit_entity, block_hit) {
        (Some((_, at)), _) => at,
        (None, Some((_, at))) => at,
        (None, None) => to,
    };
    rotate_towards_movement(&mut rot, velocity);
    pos = new_pos;
    if let Some(mut e) = t.ents.store.get_mut(id) {
        e.set_pos(pos);
        e.set_velocity(velocity);
        e.set_rot(rot);
    }
    // `Projectile.tick` (`super.tick()` after the move): the first tick posts
    // `PROJECTILE_SHOOT` from the shooter, then `checkLeftOwner` with the moved box.
    if !std::mem::replace(&mut skull.has_been_shot, true) {
        crate::mob::missile::shoot_event(t.env.out, pos, skull.owner);
    }
    if !skull.left_owner
        && let Some(moved) = t.ents.store.get(id).map(|e| e.aabb())
    {
        let area = moved
            .expand_towards(velocity.x, velocity.y, velocity.z)
            .inflate(1.0, 1.0, 1.0);
        skull.left_owner = crate::mob::projectile::outside_owner_range(t.ents, skull.owner, &area);
    }
    (skull.fluids, skull.random_state) = crate::mob::projectile::stored_flight_fluids(
        t.level,
        t.ents,
        t.env,
        id,
        (skull.fluids, skull.random_state),
        true,
    );
    if let Some(SpecialData::WitherSkull(s)) = t.ents.special_mut(id) {
        **s = skull.clone();
    }
    let hit = hit_entity.is_some() || block_hit.is_some();
    if !hit {
        return;
    }
    skull_hit(t, &skull, hit_entity, block_hit, pos);
}

/// Paper's `Projectile.hitEntity` of a wither skull: its hit on `target` at `at`, the
/// explosion where it is, then it is gone; false for another entity.
pub(crate) fn forced_skull_hit(t: &mut SpecialTick<'_, '_>, target: EntityId, at: Vec3) -> bool {
    let Some(SpecialData::WitherSkull(skull)) = t.ents.special(t.id) else {
        return false;
    };
    let skull = (**skull).clone();
    let Some(pos) = t.ents.store.get(t.id).map(|e| e.pos()) else {
        return false;
    };
    skull_hit(t, &skull, Some((target, at)), None, pos);
    true
}

/// `onHit` of a skull that hit something: `onHitEntity` or `onHitBlock`, `PROJECTILE_LAND`,
/// then the explosion at `pos`; the skull is gone.
fn skull_hit(
    t: &mut SpecialTick<'_, '_>,
    skull: &Skull,
    hit_entity: Option<(EntityId, Vec3)>,
    block_hit: Option<(BlockPos, Vec3)>,
    pos: Vec3,
) {
    let id = t.id;
    if let Some((target, _)) = hit_entity {
        // `Projectile.onHit`: a `#redirectable_projectile` it hits flies off along the
        // owner's look.
        crate::mob::attack::aim_deflect(t.ents, target, skull.owner, skull.owner);
        skull_hit_entity(t, skull, target);
        let at = hit_entity.map_or(pos, |(_, at)| at);
        crate::mob::missile::land_event(t.env.out, t.level, id, skull.owner, None, at);
    } else if let Some((block, at)) = block_hit {
        // `Projectile.onHitBlock`: the block's `onProjectileHit`, then `PROJECTILE_LAND`.
        crate::mob::missile::hit_block(t.level, t.cx, id, block, at);
        crate::mob::missile::land_event(t.env.out, t.level, id, skull.owner, Some(block), at);
    }
    // `onHit`: the explosion, then the skull is gone.
    // `getIndirectSourceEntity`: the living owner.
    let indirect = skull
        .owner
        .filter(|&o| t.ents.mob(o).is_some() || t.ents.player(o).is_some());
    if let Some((radius, fire)) = crate::gameplay_actions::explosion_prime(t.ents, id, 1.0, false) {
        t.cx.actions.push(WorldAction::Explode(ExplosionRequest {
            source: Some(id),
            indirect,
            pos,
            radius,
            mob: true,
            resistance: if skull.dangerous {
                BlockResistance::DangerousWitherSkull
            } else {
                BlockResistance::Default
            },
            fire,
        }));
    }
    t.cx.discard_hit(id);
}

/// `WitherSkull.onHitEntity`.
fn skull_hit_entity(t: &mut SpecialTick<'_, '_>, skull: &Skull, target: EntityId) {
    let id = t.id;
    let owner = skull
        .owner
        .filter(|&o| t.ents.mob(o).is_some() || t.ents.player(o).is_some());
    let hurt = if let Some(owner) = owner {
        let source = combat::entity_source(t.ents, t.env.types.wither_skull, owner, id);
        let hurt = combat::hurt(t.level, t.ents, t.env, t.cx, target, source, 8.0);
        if hurt {
            let alive = t.ents.mob(target).is_some_and(MobData::is_alive)
                || t.ents
                    .player(target)
                    .is_some_and(|p| !p.survival.is_dead_or_dying());
            if alive {
                crate::mob::attack::post_attack_effects(
                    t.level, t.ents, t.env, t.cx, target, &source,
                );
            } else {
                // `livingOwner.heal(5.0F)`.
                let wither = crate::hook_events::regain_reason::WITHER;
                living::heal_entity(t.level, t.ents, owner, 5.0, wither);
            }
        }
        hurt
    } else {
        let mut source = DamageSource::of(t.env.types.magic);
        source.event_damager = Some(id);
        combat::hurt(t.level, t.ents, t.env, t.cx, target, source, 5.0)
    };
    let living = t.ents.mob(target).is_some() || t.ents.player(target).is_some();
    if hurt && living {
        let seconds = wither_seconds(t.env.difficulty);
        if seconds > 0 {
            let effect = EffectInstance::new(MobEffect::WITHER, 20 * seconds, 1);
            // `getEffectSource()`: the owner, else the skull.
            let by = skull
                .owner
                .filter(|&o| t.ents.store.contains(o))
                .or(Some(id));
            crate::effect::living::add_detached_by(
                t.level.game_data(),
                t.ents,
                target,
                effect,
                by,
                crate::effect::active::effect_cause::ATTACK,
            );
        }
    }
}

/// The wither effect of a skull hit by difficulty.
pub fn wither_seconds(difficulty: Difficulty) -> i32 {
    match difficulty {
        Difficulty::Normal => 10,
        Difficulty::Hard => 40,
        _ => 0,
    }
}

/// `WitherSkull.getBlockExplosionResistance`: dangerous skulls blow through blocks the wither
/// can destroy as if their resistance were at most 0.8.
pub fn skull_block_resistance(dangerous: bool, state: BlockState, resistance: f32) -> f32 {
    if dangerous && can_destroy(state) {
        resistance.min(0.8)
    } else {
        resistance
    }
}

/// The synched data of a wither skull: `DATA_DANGEROUS` (8).
pub fn skull_entity_data(out: &mut Vec<u8>, s: &Skull, all: bool) {
    data::boolean(out, 8, s.dangerous, false, all);
}

/// The skull's NBT (`Projectile` and `AbstractHurtingProjectile` fields and `dangerous`).
pub fn save_skull(s: &Skull, out: &mut Compound) {
    if let Some(uuid) = s.owner_uuid {
        out.insert("Owner", Tag::uuid(uuid));
    }
    if s.left_owner {
        out.insert("LeftOwner", true);
    }
    out.insert("HasBeenShot", s.has_been_shot);
    out.insert("acceleration_power", s.acceleration_power);
    out.insert("dangerous", s.dangerous);
}

/// Reads a skull's NBT.
pub fn load_skull(tag: &Compound) -> Skull {
    let owner_uuid = tag.get_uuid("Owner");
    Skull {
        owner: None,
        owner_uuid,
        dangerous: tag.get_bool_or("dangerous", false),
        acceleration_power: match tag.get("acceleration_power") {
            Some(Tag::Double(d)) if d.is_finite() => *d,
            _ => 0.1,
        },
        left_owner: tag.get_bool_or("LeftOwner", false),
        has_been_shot: tag.get_bool_or("HasBeenShot", false),
        tick_count: 0,
        fluids: crate::state::motion::FluidTracking::default(),
        random_state: 0,
    }
}
