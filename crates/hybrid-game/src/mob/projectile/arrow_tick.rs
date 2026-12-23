//! The arrow tick: flight, hits, sticking and pickup state.

use crate::actions::{DecorationActions, Game};
use hybrid_data::names;

use super::super::physics::{self, Blocks};
use super::super::{MobContext, atan2_deg, combat};
use super::ArrowData;
use super::{
    aabb_clip, add_stuck_arrow, can_hit_entity, fire_effects, fire_ticks, hit_sound, in_rain,
    inside_blocks, lerp_rotation, outside_owner_range, weapon_hit_values,
};
use crate::output::play_sound;
use crate::state::Entities;
use crate::state::Level;
use crate::state::advancements::view::RemoteAward;
use crate::state::context::Env;
use crate::state::damage::DamageSource;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{Aabb, BlockPos, Vec3, math::ceil};
use hybrid_data::block::BlockState;
use hybrid_data::entity::{EntityTypeId, ids as entity_ids};
use hybrid_protocol::packets::play::clientbound::SoundSource;
use hybrid_world::entity::{EntityFlags, EntityId, Rotation};

/// `AbstractArrow.tick` (with `Projectile.tick`'s owner check) and `Arrow.tick`.
pub fn tick_arrow(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
) {
    let Some(mut a) = ents.arrow(id).cloned() else {
        return;
    };
    // `getOwner`: the owner by its UUID.
    if a.owner_uuid.is_none() {
        a.owner_uuid = a.owner.and_then(|o| ents.store.get(o)).map(|e| e.uuid());
    }
    a.owner = super::super::missile::resolve_owner(ents, a.owner, a.owner_uuid);
    let Some(e) = ents.store.get(id) else {
        return;
    };
    // The synched values (`ID_FLAGS`, `PIERCE_LEVEL`, `IN_GROUND`): only a change of one marks
    // the data dirty. The client restarts its shake on every `IN_GROUND` it receives.
    let synched = (a.crit, a.pierce_level, a.in_ground);
    let mut color_changed = false;
    let mut pos = e.pos();
    let start = pos;
    let start_box = e.aabb();
    let mut velocity = e.velocity();
    let mut rot = e.rot();
    let (kind, network_id) = (e.kind(), e.network_id().0);
    let no_gravity = e.flags().contains(EntityFlags::NO_GRAVITY);
    let mut random = LegacyRandom::from_state(a.random_state);
    a.tick_count += 1;
    let block_pos = BlockPos::containing(pos.x, pos.y, pos.z);
    let state = level.block(block_pos);
    if !state.is_air() && inside_collision(state, block_pos, pos) {
        velocity = Vec3::ZERO;
        a.in_ground = true;
    }
    if a.shake > 0 {
        a.shake -= 1;
    }
    // `isInWaterOrRain`: `clearFire`.
    if a.fire > 0 && (a.fluids.in_water || in_rain(level, pos)) {
        a.fire = 0;
    }
    let mut discard = false;
    if a.in_ground {
        let h = ArrowHit {
            id,
            kind,
            a: &mut a,
            pos,
            velocity: &mut velocity,
            rot: &mut rot,
            random: &mut random,
        };
        discard = tick_in_ground(level, ents, env, cx, h, state, (start_box, start));
    } else {
        a.in_ground_time = 0;
        // The step and the rotation use the motion from the start of the tick.
        let movement = velocity;
        let in_water = a.fluids.in_water;
        if in_water {
            velocity = velocity * f64::from(0.6_f32);
        }
        let y_rot = atan2_deg(movement.x, movement.z) as f32;
        let hd = (movement.x * movement.x + movement.z * movement.z).sqrt();
        let x_rot = atan2_deg(movement.y, hd) as f32;
        rot.x_rot = lerp_rotation(rot.x_rot, x_rot);
        rot.y_rot = lerp_rotation(rot.y_rot, y_rot);
        // `checkLeftOwner`.
        if !a.left_owner {
            let aabb = e
                .aabb()
                .expand_towards(velocity.x, velocity.y, velocity.z)
                .inflate(1.0, 1.0, 1.0);
            a.left_owner = outside_owner_range(ents, a.owner, &aabb);
        }
        let to = pos + movement;
        let block_hit = physics::clip(level as &dyn Blocks, pos, to);
        let end = block_hit.map_or(to, |(_, p)| p);
        let area = e
            .aabb()
            .expand_towards(velocity.x, velocity.y, velocity.z)
            .inflate(1.0, 1.0, 1.0);
        let mut hits = find_hits(level, ents, env, &a, id, area, (pos, end));
        // `stepMoveAndHit`: the entities on the way, nearest first, are hit one after the
        // other until one stops the arrow; a piercing arrow then flies on.
        hits.sort_by(|x, y| x.1.total_cmp(&y.1));
        pos = hits.first().map_or(end, |hit| hit.2);
        let mut h = ArrowHit {
            id,
            kind,
            a: &mut a,
            pos,
            velocity: &mut velocity,
            rot: &mut rot,
            random: &mut random,
        };
        step_effects(level, ents, env, cx, &mut h, (start_box, start));
        let (hit_any, dropped, deflected) = hit_entities(level, ents, env, cx, &mut h, &hits);
        if dropped {
            // `onHitEntity`'s discard: plugins see `HIT` (pushed below with the others).
            cx.discard_causes
                .insert(id, crate::gameplay_actions::remove_cause::HIT);
        }
        discard |= dropped;
        // A piercing arrow that went through everything on its way: no entity it has not
        // pierced is left, so it goes on to the block or the end of its step.
        let flies_on = !hit_any || (!discard && !deflected && h.a.pierce_level > 0);
        if flies_on && !hits.is_empty() {
            h.pos = end;
            step_effects(level, ents, env, cx, &mut h, (start_box, pos));
        }
        let block_hit = block_hit.filter(|&(hit_pos, at)| {
            !flies_on
                || super::super::missile::hit_event(
                    level,
                    ents,
                    id,
                    h.a.owner,
                    super::super::missile::HitWhat::Block(hit_pos, at),
                )
        });
        if flies_on && let Some(block) = block_hit {
            arrow_hit_block(level, ents, env, cx, &mut h, block);
        } else if flies_on {
            h.pos = to;
        }
        after_step(
            level,
            env,
            &mut h,
            (start_box, start),
            (in_water, no_gravity),
        );
        pos = h.pos;
    }
    a.random_state = random.state();
    // `Arrow.tick`: a tipped arrow in the ground for 600 ticks loses its potion.
    if kind == entity_ids::ARROW
        && a.in_ground
        && a.in_ground_time >= 600
        && a.potion() != crate::effect::potion::PotionContents::default()
    {
        lose_potion(env, &mut a, id, network_id);
        color_changed = true;
    }
    if discard || !ents.store.contains(id) {
        cx.discarded.push(id);
        return;
    }
    if let Some(mut e) = ents.store.get_mut(id) {
        e.set_pos(pos);
        e.set_velocity(velocity);
        e.set_rot(rot);
        // `setSharedFlagOnFire`.
        e.set_flags(EntityFlags::ON_FIRE, a.fire > 0);
        if color_changed || synched != (a.crit, a.pierce_level, a.in_ground) {
            e.mark_data_dirty();
        }
    }
    if let Some(d) = ents.arrow_mut(id) {
        *d = a;
    }
}

/// Whether `pos` is inside the collision shape of `state` at `block_pos` (the arrow then
/// stops in the ground).
#[inline]
fn inside_collision(state: BlockState, block_pos: BlockPos, pos: Vec3) -> bool {
    let mut moved = Vec::new();
    let offset = crate::mob::physics::collision_offset(state, block_pos.x, block_pos.z);
    for b in crate::mob::physics::moved_shape(state.collision_shape(), offset, &mut moved) {
        let shape = Aabb::new(
            f64::from(block_pos.x) + b[0],
            f64::from(block_pos.y) + b[1],
            f64::from(block_pos.z) + b[2],
            f64::from(block_pos.x) + b[3],
            f64::from(block_pos.y) + b[4],
            f64::from(block_pos.z) + b[5],
        );
        if shape.contains(pos.x, pos.y, pos.z) {
            return true;
        }
    }
    false
}

/// The tick of an arrow in the ground: it falls when its block changed and nothing holds it,
/// else it despawns after a while; true when it is discarded.
#[inline]
fn tick_in_ground(
    level: &Level,
    ents: &Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    ArrowHit {
        id,
        a,
        pos,
        velocity,
        random,
        ..
    }: ArrowHit<'_>,
    state: BlockState,
    (start_box, start): (Aabb, Vec3),
) -> bool {
    let mut discard = false;
    let falls = a.last_state != Some(state) && {
        let probe = Aabb::new(pos.x, pos.y, pos.z, pos.x, pos.y, pos.z).inflate(0.06, 0.06, 0.06);
        physics::no_collision(&level.view(), &probe, &mut cx.boxes)
    };
    if falls {
        a.in_ground = false;
        *velocity = velocity.multiply(
            f64::from(random.next_float() * 0.2),
            f64::from(random.next_float() * 0.2),
            f64::from(random.next_float() * 0.2),
        );
        a.life = 0;
    } else {
        a.life += 1;
        if a.life >= cx.settings.arrow_despawn_ticks {
            discard = true;
        }
    }
    a.in_ground_time += 1;
    if !discard {
        inside_blocks(level, cx, id, start_box, start, pos);
        fire_effects(
            (level, ents),
            id,
            a,
            random,
            env,
            cx,
            (start_box, start, pos, *velocity),
        );
    }
    discard
}

/// An entity the arrow hits on its step: the entity, its distance, where it is hit and the
/// dragon part.
type Hit = (EntityId, f64, Vec3, Option<usize>);

/// `findHitEntities`: the entities in `area` the arrow hits on its way from `pos` to `end`.
#[inline]
fn find_hits(
    level: &Level,
    ents: &Entities,
    env: &Env<'_>,
    a: &ArrowData,
    id: EntityId,
    area: Aabb,
    (pos, end): (Vec3, Vec3),
) -> Vec<Hit> {
    // `findHitEntities`: the hit entity nearest to the arrow (`computeMargin`).
    let margin = ((a.tick_count - 2) as f32 / 20.0).clamp(0.0, 0.3);
    let mut hits: Vec<Hit> = Vec::new();
    let mut dragons: Vec<EntityId> = Vec::new();
    ents.store
        .for_each_in(&area.inflate(12.0, 12.0, 12.0), false, |other| {
            if ents
                .mob(other)
                .is_some_and(|m| m.kind == super::super::Kind::EnderDragon)
            {
                dragons.push(other);
            }
        });
    ents.store.for_each_in(&area, false, |other| {
        if other == id || a.pierced.contains(&other) {
            return;
        }
        // `EnderDragon.isPickable` is false: arrows hit its parts.
        if dragons.contains(&other) {
            return;
        }
        if !can_hit_entity(ents, other, a.owner, a.left_owner) {
            return;
        }
        // `AbstractArrow.canHitEntity`: a player's arrow flies through the players it may
        // not hurt (`canHarmPlayer`).
        if ents.player(other).is_some()
            && let Some(owner) = a.owner.filter(|&o| ents.player(o).is_some())
            && !super::super::attack::can_harm_player(ents, env, owner, other)
        {
            return;
        }
        let Some(oe) = ents.store.get(other) else {
            return;
        };
        // `ProjectileUtil.getManyEntityHitResult`: the exact box, else the box grown by
        // the margin when the way from there to its centre is free.
        let bb = oe.aabb();
        let hit = aabb_clip(&bb, pos, end).or_else(|| {
            if margin <= 0.0 {
                return None;
            }
            let m = f64::from(margin);
            let outside = aabb_clip(&bb.inflate(m, m, m), pos, end)?;
            let towards = physics::clip(level as &dyn Blocks, outside, bb.center())
                .map_or(bb.center(), |(_, p)| p);
            aabb_clip(&bb, outside, towards).map(|_| outside)
        });
        if let Some(hit) = hit {
            hits.push((other, pos.distance_to_sqr(oe.pos()), hit, None));
        }
    });
    // `Level.getEntities` adds the dragon parts (`EnderDragonPart`) in the area last.
    for &dragon in &dragons {
        if a.pierced.contains(&dragon)
            || !crate::effect::thrown::can_be_hit(ents, dragon)
            || (!a.left_owner && a.owner == Some(dragon))
        {
            continue;
        }
        let Some(s) = ents.mob(dragon).and_then(|m| m.boss.dragon()) else {
            continue;
        };
        for i in 0..super::super::boss::dragon::PARTS.len() {
            let bb = s.part_box(i);
            if !bb.intersects(&area) {
                continue;
            }
            let hit = aabb_clip(&bb, pos, end).or_else(|| {
                if margin <= 0.0 {
                    return None;
                }
                let m = f64::from(margin);
                let outside = aabb_clip(&bb.inflate(m, m, m), pos, end)?;
                let towards = physics::clip(level as &dyn Blocks, outside, bb.center())
                    .map_or(bb.center(), |(_, p)| p);
                aabb_clip(&bb, outside, towards).map(|_| outside)
            });
            if let Some(hit) = hit {
                hits.push((dragon, pos.distance_to_sqr(s.parts[i]), hit, Some(i)));
            }
        }
    }
    hits
}

/// `stepMoveAndHit`: hits the entities on the way one after the other until one stops the
/// arrow; returns whether one was hit, whether the arrow is gone and whether it turned back.
#[inline]
fn hit_entities(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    h: &mut ArrowHit<'_>,
    hits: &[Hit],
) -> (bool, bool, bool) {
    let mut discard = false;
    let mut deflected = false;
    // Whether an entity was hit: Bukkit's `ProjectileHitEvent` may make the arrow ignore
    // every one on its way.
    let mut hit_any = false;
    for &(target, _, hit, part) in hits {
        if !super::super::missile::hit_event(
            level,
            ents,
            h.id,
            h.a.owner,
            super::super::missile::HitWhat::Entity(target),
        ) {
            continue;
        }
        hit_any = true;
        match hit_entity(level, ents, env, cx, h, (target, hit, part)) {
            HitEnd::Next => {}
            HitEnd::Discard => {
                discard = true;
                break;
            }
            HitEnd::Deflected => {
                deflected = true;
                break;
            }
        }
    }
    (hit_any, discard, deflected)
}

/// `onHitBlock`: the arrow sticks in the block it hit at `at`.
#[inline]
fn arrow_hit_block(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    h: &mut ArrowHit<'_>,
    (hit_pos, at): (BlockPos, Vec3),
) {
    let id = h.id;
    let a = &mut *h.a;
    let velocity = &mut *h.velocity;
    let random = &mut *h.random;
    // `onHitBlock`.
    let sign = |v: f64| {
        if v > 0.0 {
            1.0
        } else if v < 0.0 {
            -1.0
        } else {
            0.0
        }
    };
    let offset =
        Vec3::new(sign(velocity.x), sign(velocity.y), sign(velocity.z)) * f64::from(0.05_f32);
    h.pos = at - offset;
    *velocity = Vec3::ZERO;
    a.last_state = Some(level.block(hit_pos));
    super::super::missile::hit_block(level, cx, id, hit_pos, at);
    if let Some(weapon) = &*a.weapon {
        super::super::attack::hit_block_effects(
            level,
            ents,
            env,
            cx,
            weapon,
            id,
            a.owner,
            None,
            hit_pos,
            level.block(hit_pos),
            at,
        );
    }
    let pitch = 1.2 / (random.next_float() * 0.2 + 0.9);
    let seed = crate::output::sound_seed(env.seeds);
    play_sound(
        env.out,
        None,
        h.pos,
        hit_sound(a),
        SoundSource::Neutral,
        1.0,
        pitch,
        seed,
    );
    super::super::missile::land_event(env.out, level, id, a.owner, Some(hit_pos), at);
    a.in_ground = true;
    a.shake = 7;
    a.crit = false;
    a.pierce_level = 0;
    a.crossbow_sound = false;
    // `resetPiercedEntities`.
    a.pierced.clear();
    a.pierced_killed.clear();
}

/// Block effects see the incoming velocity, before a hit can stop or deflect the arrow.
fn step_effects(
    level: &Level,
    ents: &Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    h: &mut ArrowHit<'_>,
    (start_box, start): (Aabb, Vec3),
) {
    inside_blocks(level, cx, h.id, start_box, start, h.pos);
    fire_effects(
        (level, ents),
        h.id,
        h.a,
        h.random,
        env,
        cx,
        (start_box, start, h.pos, *h.velocity),
    );
}

/// Apply inertia and gravity, the first tick's shoot event and base tick.
#[inline]
fn after_step(
    level: &Level,
    env: &mut Env<'_>,
    h: &mut ArrowHit<'_>,
    (start_box, start): (Aabb, Vec3),
    (in_water, no_gravity): (bool, bool),
) {
    let pos = h.pos;
    let a = &mut *h.a;
    let velocity = &mut *h.velocity;
    if !in_water {
        // `applyInertia(0.99F)`.
        *velocity = *velocity * f64::from(0.99_f32);
    }
    if !a.in_ground && !no_gravity {
        // `applyGravity`: `movement.add(0, -gravity, 0)` (turns -0.0 into 0.0); nothing with
        // `NoGravity` (gravity 0).
        *velocity = *velocity + Vec3::new(0.0, -0.05, 0.0);
    }
    // `super.tick()` (only in the air, after the move and the hits): the first tick posts
    // `PROJECTILE_SHOOT` from the shooter.
    if !std::mem::replace(&mut a.has_been_shot, true) {
        super::super::missile::shoot_event(env.out, pos, a.owner);
    }
    // `baseTick`: the water contact (`updateFluidInteraction`), then the
    // fire burns down while the arrow flies.
    let moved_box = start_box.offset(pos.x - start.x, pos.y - start.y, pos.z - start.z);
    super::flight_fluids(
        level,
        env,
        (h.id, h.kind),
        (pos, moved_box),
        velocity,
        &mut a.fluids,
        h.random,
        !a.in_ground,
    );
    if a.fire > 0 {
        a.fire -= 1;
    }
}

/// `Arrow.tick`'s potion reset: the clients see the particles stop (entity event 0) and the
/// arrow becomes a plain one.
#[inline]
fn lose_potion(env: &mut Env<'_>, a: &mut ArrowData, id: EntityId, network_id: i32) {
    env.out.push(crate::output::Effect::Tracking {
        entity: id,
        with_self: false,
        packet: hybrid_protocol::SharedPacket::of(
            &hybrid_protocol::packets::play::clientbound::EntityEvent {
                entity_id: network_id,
                event: 0,
            },
        ),
    });
    *a.item = crate::item::ItemStack::new(
        hybrid_data::registry::ITEM
            .id(names::item::ARROW)
            .unwrap_or(0),
        1,
    );
}

/// How the hit on one entity ended (`AbstractArrow.onHitEntity`).
enum HitEnd {
    /// Process the next entity already found on this step.
    Next,
    /// The arrow is gone.
    Discard,
    /// The target's own deflection stops this step.
    Deflected,
}

/// The arrow while it hits an entity: its data and the motion it changes.
struct ArrowHit<'a> {
    id: EntityId,
    kind: EntityTypeId,
    a: &'a mut ArrowData,
    /// Where the arrow is (the damage source's position).
    pos: Vec3,
    velocity: &'a mut Vec3,
    rot: &'a mut Rotation,
    random: &'a mut LegacyRandom,
}

/// Paper's `Projectile.hitEntity` of an arrow: `hitTargetOrDeflectSelf` on `target`, hit at
/// `at`, from where the arrow is; false for another entity.
pub(crate) fn forced_arrow_hit(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
    target: EntityId,
    at: Vec3,
) -> bool {
    let Some(mut a) = ents.arrow(id).cloned() else {
        return false;
    };
    let Some(e) = ents.store.get(id) else {
        return false;
    };
    let (pos, mut velocity, mut rot, kind) = (e.pos(), e.velocity(), e.rot(), e.kind());
    let synched = (a.crit, a.pierce_level, a.in_ground);
    let mut random = LegacyRandom::from_state(a.random_state);
    let mut h = ArrowHit {
        id,
        kind,
        a: &mut a,
        pos,
        velocity: &mut velocity,
        rot: &mut rot,
        random: &mut random,
    };
    let end = hit_entity(level, ents, env, cx, &mut h, (target, at, None));
    a.random_state = random.state();
    if matches!(end, HitEnd::Discard) {
        cx.discard_hit(id);
        return true;
    }
    if !ents.store.contains(id) {
        cx.discarded.push(id);
        return true;
    }
    if let Some(mut e) = ents.store.get_mut(id) {
        e.set_velocity(velocity);
        e.set_rot(rot);
        e.set_flags(EntityFlags::ON_FIRE, a.fire > 0);
        if synched != (a.crit, a.pierce_level, a.in_ground) {
            e.mark_data_dirty();
        }
    }
    if let Some(d) = ents.arrow_mut(id) {
        *d = a;
    }
    true
}

/// `hitTargetOrDeflectSelf` and `AbstractArrow.onHitEntity` on `target`, hit at `hit` (a
/// dragon `part` passes the hit on to the dragon).
fn hit_entity(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    h: &mut ArrowHit<'_>,
    (target, hit, part): (EntityId, Vec3, Option<usize>),
) -> HitEnd {
    let (id, kind, pos) = (h.id, h.kind, h.pos);
    // `hitTargetOrDeflectSelf`: a breeze turns the arrow back, once in a row.
    if part.is_none() && super::super::missile::deflects(env.data, ents, target, kind) {
        if h.a.last_deflected != Some(target) {
            (*h.velocity, *h.rot) = super::super::missile::reverse(
                ents,
                env,
                target,
                *h.velocity,
                *h.rot,
                &mut *h.random,
            );
            h.a.last_deflected = Some(target);
        }
        return HitEnd::Deflected;
    }
    // `Projectile.onHit`: a `#redirectable_projectile` it hits flies off along the owner's
    // look (`onRedirectProjectile`).
    super::super::attack::aim_deflect(ents, target, h.a.owner, h.a.owner);
    // `onHit` posts `PROJECTILE_LAND` at the hit location after `onHitEntity`.
    super::super::missile::land_event(env.out, level, id, h.a.owner, None, hit);
    let velocity = *h.velocity;
    let pow = velocity.length_sqr().sqrt();
    let owner = h.a.owner.filter(|o| ents.store.contains(*o)).unwrap_or(id);
    let mut source = combat::entity_source(ents, env.types.arrow, owner, id);
    source.position = Some(pos);
    // `getOwner()` finds an owner in another world too (`getEntityInAnyDimension`).
    if h.a.owner.is_none()
        && let Some(remote) = ents.elsewhere.cause(h.a.owner_uuid)
    {
        source.cause = None;
        source.remote = Some(remote);
    }
    source.projectile_motion = Some(velocity);
    // `onHitEntity`: the weapon's `modifyDamage` (Power) against this target.
    let (arrow_damage, knockback) = match &*h.a.weapon {
        Some(w) => weapon_hit_values(ents, env, w, &source, pos, target, h.a.base_damage),
        None => (h.a.base_damage, h.a.knockback),
    };
    let mut damage = ceil((pow * arrow_damage).clamp(0.0, 2.147_483_647e9));
    if h.a.pierce_level > 0 {
        if h.a.pierced.len() > usize::from(h.a.pierce_level) {
            return HitEnd::Discard;
        }
        h.a.pierced.push(target);
    }
    if h.a.crit {
        let inc = h.random.next_int_bounded(damage / 2 + 2);
        damage = damage.saturating_add(inc);
    }
    // A dragon part passes the hit on (`EnderDragonPart.hurtServer`).
    if let Some(i) = part
        && let Some(s) = ents.mob_mut(target).and_then(|m| m.boss.dragon_mut())
    {
        s.hit_part = Some(i);
    }
    // `owner.setLastHurtMob(entity)`: mobs and players (their wolves join in).
    if let Some(owner) = h.a.owner {
        if let Some(m) = ents.mob_mut(owner) {
            m.last_hurt_mob = Some(target);
        } else if let Some(p) = ents.player_mut(owner) {
            p.survival.last_hurt_mob = Some((target, p.survival.tick_count));
        }
    }
    // A burning arrow sets the target on fire for 5 seconds before the hurt.
    let fire_before = fire_ticks(ents, target);
    if h.a.fire > 0 {
        super::super::living::ignite_by(env.data, ents, target, 100, Some(id));
    }
    let hurt = combat::hurt(level, ents, env, cx, target, source, damage as f32);
    // A perched dragon sets the arrow burning (`AbstractDragonSittingPhase.onHurt`).
    if let Some(d) = ents.arrow(id) {
        h.a.fire = h.a.fire.max(d.fire);
    }
    let living = part.is_none() && crate::effect::thrown::is_living(ents, target);
    if hurt && !living {
        // A vehicle, crystal or decoration: only the hit sound (`onHitEntity`).
        play_hit_sound(env, h);
        return if h.a.pierce_level == 0 {
            HitEnd::Discard
        } else {
            HitEnd::Next
        };
    }
    if hurt {
        return hit_living(level, ents, env, cx, h, (target, knockback, owner), &source);
    }
    if ents
        .mob(target)
        .is_some_and(|m| m.kind == super::super::Kind::Enderman)
    {
        return HitEnd::Next;
    }
    // `projectileReceivesSideEffectsOnHit(false)` (an enderman's is false: the arrow flies
    // on): the target's fire is put back. Deflected (`deflect(ProjectileDeflection.REVERSE,
    // ..., 0.2)`): back at half the power, turned by 170° to 190°.
    if let Some(before) = fire_before {
        if let Some(m) = ents.mob_mut(target) {
            m.fire_ticks = before;
        } else if let Some(p) = ents.player_mut(target) {
            p.survival.fire_ticks = before;
        }
    }
    let turn = 170.0 + h.random.next_float() * 20.0;
    *h.velocity = velocity * -0.1;
    h.rot.y_rot += turn;
    if h.velocity.length_sqr() < 1.0e-7 {
        // Stopped: it drops as an item if it may be picked up
        // (`spawnAtLocation(pickupItem, 0.1F)`).
        if h.a.pickup == 1 {
            Game::spawn_item(
                env,
                Vec3::new(pos.x, pos.y + f64::from(0.1_f32), pos.z),
                h.a.item.clone(),
                None,
            );
        }
        return HitEnd::Discard;
    }
    // A bounce inside onHitEntity still returns NONE from hitTargetOrDeflectSelf.
    HitEnd::Next
}

/// The arrow's hit sound where it is.
fn play_hit_sound(env: &mut Env<'_>, h: &mut ArrowHit<'_>) {
    let pitch = 1.2 / (h.random.next_float() * 0.2 + 0.9);
    let seed = crate::output::sound_seed(env.seeds);
    play_sound(
        env.out,
        None,
        h.pos,
        hit_sound(h.a),
        SoundSource::Neutral,
        1.0,
        pitch,
        seed,
    );
}

/// `onHitEntity` after a living `target` was hurt: the stuck arrow, Punch, the post-hurt
/// effects, `KILLED_BY_ARROW` and the hit sounds.
fn hit_living(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    h: &mut ArrowHit<'_>,
    (target, knockback, owner): (EntityId, f32, EntityId),
    source: &DamageSource,
) -> HitEnd {
    let velocity = *h.velocity;
    // `setArrowCount(+1)` of a non-piercing hit: the arrows stuck in the body.
    if h.a.pierce_level == 0 {
        add_stuck_arrow(level, ents, target);
    }
    // `doKnockback`: Punch pushes along the arrow's flight.
    if knockback > 0.0 {
        let resist = super::super::attack::knockback_resistance(ents, target);
        let flat = Vec3::new(velocity.x, 0.0, velocity.z);
        if flat.length_sqr() > 0.0 {
            let push = flat.normalize() * (f64::from(knockback) * 0.6 * (1.0 - resist).max(0.0));
            if let Some(mut e) = ents.store.get_mut(target) {
                let v = e.as_ref().velocity();
                e.set_velocity(v + Vec3::new(push.x, 0.1, push.z));
                e.set_flags(EntityFlags::HAS_IMPULSE, true);
                e.set_flags(EntityFlags::HURT_MARKED, true);
            }
        }
    }
    // `doPostAttackEffectsWithItemSource` (the victim's equipment, the
    // weapon), then
    // `doPostHurtEffects`: the potion of an arrow, the glowing of a spectral one.
    let weapon = h.a.weapon.as_ref();
    super::super::attack::post_attack(level, ents, env, cx, target, source, weapon);
    if h.kind == entity_ids::SPECTRAL_ARROW {
        let glowing = hybrid_item::effect::EffectInstance::new(
            hybrid_item::effect::MobEffect::GLOWING,
            h.a.spectral_duration,
            0,
        );
        // `getEffectSource()`: the owner, else the arrow.
        crate::effect::living::add_to_entity_by(
            level,
            ents,
            env,
            cx,
            target,
            glowing,
            Some(owner),
            crate::effect::active::effect_cause::ARROW,
        );
    } else {
        crate::effect::cloud::arrow_hit(level, ents, env, cx, target, &h.a.item, owner);
    }
    arrow_kills(env.data, ents, h.a, target, source.remote);
    // `PLAY_ARROW_HIT_SOUND` to a player who shot another player (also from another world).
    let hit_sound = || {
        hybrid_protocol::SharedPacket::of(&hybrid_protocol::packets::play::clientbound::GameEvent {
            event: 6,
            param: 0.0,
        })
    };
    if let Some(owner) = h.a.owner
        && owner != target
        && ents.player(target).is_some()
        && ents.player(owner).is_some()
    {
        env.out.push(crate::output::Effect::To {
            player: owner,
            packet: hit_sound(),
        });
    } else if let Some(remote) = source.remote
        && ents.player(target).is_some()
    {
        ents.remote_awards.push(RemoteAward::Packet {
            player: remote.uuid,
            packet: hit_sound(),
        });
    }
    play_hit_sound(env, h);
    if h.a.pierce_level == 0 {
        HitEnd::Discard
    } else {
        HitEnd::Next
    }
}

/// `KILLED_BY_ARROW`: a piercing arrow keeps what it killed (`piercedAndKilledEntities`); a
/// player's arrow fires the trigger with that list on every hit, else with what it hit if
/// that died.
fn arrow_kills(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    a: &mut ArrowData,
    target: EntityId,
    remote: Option<crate::state::damage::RemoteCause>,
) {
    use crate::advancements::{predicate::EntityView, trigger, view};
    let dead = ents.mob(target).map_or_else(
        || {
            ents.player(target)
                .is_some_and(|p| p.survival.is_dead_or_dying())
        },
        |m| !m.is_alive(),
    );
    let victim = ents
        .store
        .get(target)
        .map(|e| (target, e.kind().name(), e.pos()));
    if dead
        && a.pierce_level > 0
        && let Some(v) = victim
    {
        a.pierced_killed.push(v);
    }
    let victims = if a.pierce_level > 0 {
        Some(a.pierced_killed.clone())
    } else {
        victim.filter(|_| dead).map(|v| vec![v])
    };
    let Some(victims) = victims else {
        return;
    };
    let event = |ents: &Entities| {
        let mut types: Vec<&str> = victims.iter().map(|v| v.1).collect();
        types.sort_unstable();
        types.dedup();
        let views = victims
            .iter()
            .map(|&(id, kind, pos)| {
                view::snapshot(data, ents, id).map_or_else(|| EntityView::new(kind, pos), |v| *v)
            })
            .collect();
        trigger::Event::KilledByArrow(
            views,
            i32::try_from(types.len()).unwrap_or(i32::MAX),
            a.weapon.clone(),
        )
    };
    let kind = trigger::TriggerKind::KILLED_BY_ARROW;
    if let Some(player) = a.owner.filter(|&o| ents.player(o).is_some()) {
        view::fire(ents, player, kind, event);
    } else if let Some(remote) = remote {
        // Its world fires it if anything of the owner listens.
        let event = Box::new(event(ents));
        ents.remote_awards.push(RemoteAward::Trigger {
            player: remote.uuid,
            world: remote.world,
            kind,
            event,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::advancements::trigger::TriggerKind;
    use crate::state::presence::{Elsewhere, PlayersElsewhere, RemotePlayer};
    use crate::survival::player::{KillCredit, kill_credit_at};
    use hybrid_world::entity::NewEntity;
    use std::sync::Arc;

    const OWNER: u128 = 0x0123;

    /// The shooter, online in world 1.
    struct Away;
    impl PlayersElsewhere for Away {
        fn find(&self, uuid: u128) -> Option<RemotePlayer> {
            (uuid == OWNER).then_some(RemotePlayer {
                eye: Vec3::ZERO,
                pos: Vec3::ZERO,
                rot: (0.0, 0.0),
                alive: true,
                spectator: false,
                world: 1,
                velocity: Vec3::ZERO,
                fall_flying: false,
                rocket_hand: Vec3::ZERO,
                network_id: 7,
                lives: 0,
            })
        }
        fn name(&self, uuid: u128) -> Option<String> {
            (uuid == OWNER).then(|| "Archer".to_owned())
        }
    }

    /// An arrow whose shooter went to another world before it hit: `getOwner` finds the
    /// shooter there (`getEntityInAnyDimension`), so the shooter gets the kill of a mob
    /// (`awardKillScore`, `KILLED_BY_ARROW`) and the hit signal and kill credit of a player.
    #[test]
    fn arrow_owner_in_another_world_keeps_kill_credit() {
        let mut level = crate::level::tests::flat_level();
        level.entities.elsewhere = Elsewhere(Some(Arc::new(Away)));
        let network_ids = Arc::clone(level.network_ids_arc());
        let shoot = |level: &mut Level, at: Vec3, uuid: u128| {
            let mut data = ArrowData::shot(None, 2.0, 0, 1, crate::item::ItemStack::default());
            data.owner_uuid = Some(OWNER);
            data.left_owner = true;
            let from = at + Vec3::new(0.0, 2.5, 0.0);
            let new = NewEntity::new(entity_ids::ARROW, network_ids.next(), uuid, from);
            let arrow = level.entities.spawn_arrow(new, data);
            if let Some(mut e) = level.entities.store.get_mut(arrow) {
                e.set_velocity(Vec3::new(0.0, -2.0, 0.0));
            }
            arrow
        };
        let zombie_at = Vec3::new(0.5, -60.0, 0.5);
        let data = crate::mob::MobData::new(crate::mob::Kind::Zombie, 1);
        let rot = Rotation::default();
        let zombie = crate::mob::spawn(&mut level.entities, &network_ids, 5, zombie_at, rot, data);
        if let Some(m) = level.entities.mob_mut(zombie) {
            m.health = 1.0;
        }
        let player_at = Vec3::new(8.5, -60.0, 8.5);
        let player = crate::block::spawner_tests::add_player(
            &mut level,
            player_at,
            hybrid_config::GameMode::Survival,
        );
        if let Some(p) = level.entities.player_mut(player) {
            p.connection.movement.mark_client_loaded();
        }
        let zombie_arrow = shoot(&mut level, zombie_at, 11);
        let player_arrow = shoot(&mut level, player_at, 12);
        for _ in 0..4 {
            crate::level::mob_env::with_mob_env(&mut level, |level, ents, env, cx| {
                for arrow in [zombie_arrow, player_arrow] {
                    tick_arrow(level, ents, env, cx, arrow);
                }
            });
        }
        let awards = &level.entities.remote_awards;
        let kills: Vec<_> = awards
            .iter()
            .filter_map(|a| match a {
                RemoteAward::Kill(k) => Some((k.killer, k.world, k.victim, k.victim_kind)),
                _ => None,
            })
            .collect();
        assert_eq!(kills, vec![(OWNER, 1, 5, entity_ids::ZOMBIE)]);
        assert!(awards.iter().any(|a| matches!(
            a,
            RemoteAward::Trigger { player: OWNER, world: 1, kind, .. }
                if *kind == TriggerKind::KILLED_BY_ARROW
        )));
        assert!(
            awards
                .iter()
                .any(|a| matches!(a, RemoteAward::Packet { player: OWNER, .. }))
        );
        let s = &level.entities.player(player).expect("player").survival;
        assert!(s.health < 20.0);
        assert_eq!(kill_credit_at(s), Some(KillCredit::Elsewhere(OWNER, 1)));
        assert!(crate::survival::kill_credit_name(s).is_some());
    }
}
