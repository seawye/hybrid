//! Wind charges (`AbstractWindCharge`, `WindCharge`, `BreezeWindCharge`): straight flying
//! projectiles without gravity or drag that burst into a knockback-only explosion where they
//! hit (radius 1.2 with 1.22 times the knockback for players' charges, 3 for breezes').

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::random::RandomSource;
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::names;
use hybrid_nbt::Compound;
use hybrid_world::entity::{EntityId, Rotation};

use crate::mob::missile::{MissileData, MissileKind, MissileTick};
use crate::mob::{WindBurst, WorldAction, combat};
use crate::state::damage::DamageSource;

/// `MissileData.ints[0]`: `WindCharge.noDeflectTicks`.
const NO_DEFLECT: usize = 0;

/// `WindCharge.deflect` refuses while `noDeflectTicks` run (a fresh player's charge).
pub(crate) fn refuses_deflection(d: &MissileData) -> bool {
    d.kind == MissileKind::WindCharge && d.ints[NO_DEFLECT] > 0
}

/// `Projectile.getMovementToShoot(x, y, z, pow, uncertainty)` with a random.
pub fn movement_to_shoot(
    random: &mut impl RandomSource,
    dir: Vec3,
    pow: f32,
    uncertainty: f32,
) -> Vec3 {
    let n = dir.normalize();
    let spread = 0.017_227_5 * f64::from(uncertainty);
    let v = Vec3::new(
        n.x + random.triangle(0.0, spread),
        n.y + random.triangle(0.0, spread),
        n.z + random.triangle(0.0, spread),
    );
    v * f64::from(pow)
}

/// The rotation of a projectile flying along `v` (`Projectile.shoot`'s `setYRot`/`setXRot`).
pub fn rotation_of(v: Vec3) -> Rotation {
    let h = (v.x * v.x + v.z * v.z).sqrt();
    let y_rot = crate::mob::atan2_deg(v.x, v.z) as f32;
    let x_rot = crate::mob::atan2_deg(v.y, h) as f32;
    Rotation {
        y_rot,
        x_rot,
        y_head_rot: 0.0,
    }
}

/// A new wind charge of `kind` from its owner.
pub fn new_charge(kind: MissileKind) -> MissileData {
    let mut d = MissileData::new(kind);
    // `accelerationPower = 0`.
    d.acceleration = 0.0;
    if kind == MissileKind::WindCharge {
        d.ints[NO_DEFLECT] = 5;
    }
    d
}

/// `WindChargeItem.use`: a wind charge from the player's eyes (`spawnProjectileFromRotation`
/// with power 1.5), the throw sound, the use statistic and one item less.
pub fn player_throw(
    ents: &mut crate::state::Entities,
    env: &mut crate::state::context::Env<'_>,
    network_ids: &hybrid_world::entity::NetworkIds,
    player: EntityId,
    stack: &mut crate::item::ItemStack,
) {
    let Some(pos) = ents.store.get(player).map(|e| e.pos()) else {
        return;
    };
    let eye = crate::mob::missile::eye_height(ents, player);
    if crate::mob::missile::spawn_from_rotation(
        env.seeds,
        ents,
        network_ids,
        player,
        Vec3::new(pos.x, pos.y + eye, pos.z),
        0.0,
        1.5,
        1.0,
        new_charge(MissileKind::WindCharge),
    )
    .is_none()
    {
        // A plugin cancelled the launch: the item stays.
        return;
    }
    let pitch = 0.4 / (env.random.next_float() * 0.4 + 0.8);
    crate::output::play_sound(
        env.out,
        None,
        pos,
        names::sound_event::ENTITY_WIND_CHARGE_THROW,
        hybrid_protocol::packets::play::clientbound::SoundSource::Neutral,
        0.5,
        pitch,
        crate::output::sound_seed(env.seeds),
    );
    let infinite = ents.player_mut(player).is_some_and(|p| {
        p.stats.award(
            crate::stats::Stat::of(crate::stats::StatType::Used, stack.item),
            1,
        );
        p.game_mode == hybrid_config::GameMode::Creative
    });
    if !infinite {
        stack.shrink(1);
    }
}

/// One tick of a wind charge (`AbstractWindCharge.tick`, `AbstractHurtingProjectile.tick`).
pub fn tick(t: &mut MissileTick<'_, '_>) {
    let Some(kind) = t.ents.missile(t.id).map(|d| d.kind) else {
        return;
    };
    if !matches!(
        kind,
        MissileKind::WindCharge | MissileKind::BreezeWindCharge
    ) {
        return;
    }
    let Some((pos, mut velocity)) = t.core().map(|e| (e.pos(), e.velocity())) else {
        return;
    };
    // Above the build height plus 30: it bursts.
    if pos.y > f64::from(t.level.max_y() + 30) {
        burst(t, pos);
        discard(t);
        return;
    }
    // `getOwner`: never a removed entity (then the charge flies on without an owner; the
    // `owner.isRemoved()` discard of `AbstractHurtingProjectile.tick` can't happen).
    let owner = t
        .ents
        .missile(t.id)
        .and_then(|d| crate::mob::missile::resolve_owner(t.ents, d.owner, d.owner_uuid));
    // `applyInertia` with inertia 1: thrown charges keep their speed, a deflected one
    // (`accelerationPower` 0.1) speeds up.
    let acceleration = t.ents.missile(t.id).map_or(0.0, |d| d.acceleration);
    if acceleration != 0.0 {
        let n = if velocity.length() < 1.0e-5 {
            Vec3::ZERO
        } else {
            velocity.normalize()
        };
        velocity = velocity + n * acceleration;
        if let Some(mut e) = t.ents.store.get_mut(t.id) {
            e.set_velocity(velocity);
        }
    }
    let to = pos + velocity;
    let block_hit = crate::mob::physics::clip(t.level, pos, to);
    let end = block_hit.map_or(to, |(_, at)| at);
    let entity_hit = hit_entity(t, pos, end, kind, owner);
    // Bukkit's `ProjectileHitEvent`: a cancelled hit is ignored, the charge flies on.
    let hit_event = |what| crate::mob::missile::hit_event(t.level, t.ents, t.id, owner, what);
    let entity_hit =
        entity_hit.filter(|&(target, _)| hit_event(crate::mob::missile::HitWhat::Entity(target)));
    let block_hit = block_hit.filter(|&(block, at)| {
        entity_hit.is_some() || hit_event(crate::mob::missile::HitWhat::Block(block, at))
    });
    let new_pos = match (entity_hit, block_hit) {
        (Some((_, at)), _) => at,
        (None, Some((_, at))) => at,
        (None, None) => to,
    };
    // `rotateTowardsMovement(this, 0.2)`.
    if let Some(mut e) = t.ents.store.get_mut(t.id) {
        let mut rot = e.as_ref().rot();
        let target = rotation_of(velocity);
        rot.y_rot += (target.y_rot - rot.y_rot) * 0.2;
        rot.x_rot += (target.x_rot - rot.x_rot) * 0.2;
        e.set_rot(rot);
        e.set_pos(new_pos);
    }
    crate::mob::missile::shoot_after_move(t);
    update_left_owner(t, owner, velocity);
    crate::mob::missile::update_fluids(t);
    if let Some(d) = t.data()
        && d.ints[NO_DEFLECT] > 0
    {
        d.ints[NO_DEFLECT] -= 1;
    }
    if let Some((target, hit)) = entity_hit {
        // `Projectile.onHit`: a `#redirectable_projectile` it hits flies off along the
        // owner's look.
        crate::mob::attack::aim_deflect(t.ents, target, owner, owner);
        on_hit_entity(t, target, owner, new_pos);
        crate::mob::missile::land_event(t.env.out, t.level, t.id, owner, None, hit);
        discard(t);
    } else if let Some((block, at)) = block_hit {
        // `onHitBlock`: `super.onHitBlock`, then the burst a quarter block out of the hit face.
        crate::mob::missile::hit_block(t.level, t.cx, t.id, block, at);
        let normal = face_normal(block, at);
        burst(t, at + normal * 0.25);
        crate::mob::missile::land_event(t.env.out, t.level, t.id, owner, Some(block), at);
        discard(t);
    }
}

/// The normal of the face of `block` the point `at` lies on.
fn face_normal(block: BlockPos, at: Vec3) -> Vec3 {
    let local = Vec3::new(
        at.x - f64::from(block.x),
        at.y - f64::from(block.y),
        at.z - f64::from(block.z),
    );
    let candidates = [
        (local.x.abs(), Vec3::new(-1.0, 0.0, 0.0)),
        ((1.0 - local.x).abs(), Vec3::new(1.0, 0.0, 0.0)),
        (local.y.abs(), Vec3::new(0.0, -1.0, 0.0)),
        ((1.0 - local.y).abs(), Vec3::new(0.0, 1.0, 0.0)),
        (local.z.abs(), Vec3::new(0.0, 0.0, -1.0)),
        ((1.0 - local.z).abs(), Vec3::new(0.0, 0.0, 1.0)),
    ];
    candidates
        .iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(Vec3::ZERO, |c| c.1)
}

/// `ProjectileUtil.getEntityHitResult` along the move: the closest pickable entity whose box
/// (grown by the margin) the segment crosses, not the owner before it left, no other wind
/// charges or end crystals.
fn hit_entity(
    t: &MissileTick<'_, '_>,
    from: Vec3,
    to: Vec3,
    _kind: MissileKind,
    owner: Option<EntityId>,
) -> Option<(EntityId, Vec3)> {
    let (life, left) = t
        .ents
        .missile(t.id)
        .map_or((0, true), |d| (d.life, d.left_owner));
    // `computeMargin`: grows from 0 to 0.3 over the first ticks.
    let margin = ((life - 2) as f32 / 20.0).clamp(0.0, 0.3);
    let swept = Aabb::new(
        from.x.min(to.x),
        from.y.min(to.y),
        from.z.min(to.z),
        from.x.max(to.x),
        from.y.max(to.y),
        from.z.max(to.z),
    )
    .inflate(1.0, 1.0, 1.0);
    let mut best: Option<(EntityId, Vec3, f64)> = None;
    t.ents.store.for_each_in(&swept, false, |id| {
        // `AbstractWindCharge.canHitEntity`: no other wind charges, no end crystals.
        let excluded = matches!(
            t.ents.special(id),
            Some(crate::mob::boss::special::SpecialData::EndCrystal(_))
        ) || t.ents.missile(id).is_some_and(|d| {
            matches!(
                d.kind,
                MissileKind::WindCharge | MissileKind::BreezeWindCharge
            )
        });
        if id == t.id
            || excluded
            || !crate::mob::projectile::can_hit_entity(t.ents, id, owner, left)
        {
            return;
        }
        let Some(e) = t.ents.store.get(id) else {
            return;
        };
        let m = f64::from(margin);
        let b = e.aabb().inflate(m, m, m);
        if let Some(f) = segment_box(from, to, &b) {
            let at = from + (to - from) * f;
            let d = from.distance_to_sqr(at);
            if best.is_none_or(|(_, _, bd)| d < bd) {
                best = Some((id, at, d));
            }
        }
    });
    best.map(|(id, at, _)| (id, at))
}

/// Where the segment enters `b`, as a fraction (`AABB.clip`).
fn segment_box(from: Vec3, to: Vec3, b: &Aabb) -> Option<f64> {
    crate::mob::projectile::segment_box(from, to, b)
}

/// `Projectile.checkLeftOwner` (in `super.tick()`, after the move).
fn update_left_owner(t: &mut MissileTick<'_, '_>, owner: Option<EntityId>, velocity: Vec3) {
    let left = t.ents.missile(t.id).is_none_or(|d| d.left_owner);
    if left {
        return;
    }
    let Some(aabb) = t.core().map(|e| e.aabb()) else {
        return;
    };
    let probe = aabb
        .expand_towards(velocity.x, velocity.y, velocity.z)
        .inflate(1.0, 1.0, 1.0);
    if crate::mob::projectile::outside_owner_range(t.ents, owner, &probe)
        && let Some(d) = t.data()
    {
        d.left_owner = true;
    }
}

/// Paper's `Projectile.hitEntity` of a wind charge: its hit on `target` at `at` (the damage,
/// the burst, `PROJECTILE_LAND`), then it is gone; false for another kind.
pub(crate) fn forced_hit(t: &mut MissileTick<'_, '_>, target: EntityId, at: Vec3) -> bool {
    let Some(owner) = t
        .ents
        .missile(t.id)
        .filter(|d| {
            matches!(
                d.kind,
                MissileKind::WindCharge | MissileKind::BreezeWindCharge
            )
        })
        .map(|d| d.owner)
    else {
        return false;
    };
    crate::mob::attack::aim_deflect(t.ents, target, owner, owner);
    on_hit_entity(t, target, owner, at);
    crate::mob::missile::land_event(t.env.out, t.level, t.id, owner, None, at);
    discard(t);
    true
}

/// `AbstractWindCharge.onHitEntity`: 1 wind charge damage, then the burst.
fn on_hit_entity(t: &mut MissileTick<'_, '_>, target: EntityId, owner: Option<EntityId>, at: Vec3) {
    // `owner.setLastHurtMob(target)` of any living owner, players too.
    let living = crate::effect::thrown::is_living(t.ents, target);
    if let Some(o) = owner {
        if let Some(m) = t.ents.mob_mut(o) {
            m.last_hurt_mob = living.then_some(target);
        } else if let Some(p) = t.ents.player_mut(o) {
            p.survival.last_hurt_mob = living.then_some((target, p.survival.tick_count));
        }
    }
    let kind = t.env.types.wind_charge;
    let mut source = DamageSource::of(kind);
    source.direct = Some(t.id);
    source.cause = owner;
    source.position = Some(at);
    if combat::hurt(t.level, t.ents, t.env, t.cx, target, source, 1.0) && living {
        crate::mob::attack::post_attack_effects(t.level, t.ents, t.env, t.cx, target, &source);
    }
    let pos = t.core().map_or(at, |e| e.pos());
    burst(t, pos);
}

/// Paper's `AbstractWindCharge.explode()`: the burst where the charge is, then it goes.
/// `false` when `id` is no wind charge.
pub fn explode_now(
    level: &crate::state::Level,
    ents: &mut crate::state::Entities,
    env: &mut crate::state::context::Env<'_>,
    cx: &mut crate::mob::MobContext,
    id: EntityId,
) -> bool {
    let charge = ents.missile(id).is_some_and(|d| {
        matches!(
            d.kind,
            MissileKind::WindCharge | MissileKind::BreezeWindCharge
        )
    });
    let Some(pos) = ents.store.get(id).map(|e| e.pos()).filter(|_| charge) else {
        return false;
    };
    let mut t = MissileTick {
        level,
        ents,
        env,
        cx,
        id,
    };
    burst(&mut t, pos);
    t.cx.discarded.push(id);
    true
}

/// `explode(position)`: the knockback-only burst.
fn burst(t: &mut MissileTick<'_, '_>, pos: Vec3) {
    let breeze = t
        .ents
        .missile(t.id)
        .is_some_and(|d| d.kind == MissileKind::BreezeWindCharge);
    let (radius, knockback, sound) = if breeze {
        (3.0, 1.0, names::sound_event::ENTITY_BREEZE_WIND_BURST)
    } else {
        // `Optional.of(1.22F)`: a float.
        (
            1.2,
            f64::from(1.22_f32),
            names::sound_event::ENTITY_WIND_CHARGE_WIND_BURST,
        )
    };
    let id = t.id;
    t.cx.actions.push(WorldAction::WindBurst(WindBurst {
        source: Some(id),
        pos,
        radius,
        knockback,
        sound,
    }));
}

fn discard(t: &mut MissileTick<'_, '_>) {
    if let Some(d) = t.data() {
        d.removed = true;
    }
}

/// `AbstractHurtingProjectile.addAdditionalSaveData`: the acceleration power (0 for charges);
/// the deflection timer is not saved.
pub fn save(d: &MissileData, out: &mut Compound) {
    out.insert("acceleration_power", d.acceleration);
}

/// `AbstractHurtingProjectile.readAdditionalSaveData`: a missing acceleration power is 0.1.
pub fn load(d: &mut MissileData, tag: &Compound) {
    d.acceleration = crate::mob::entity_nbt::get_double(tag, "acceleration_power").unwrap_or(0.1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_enters_box() {
        let b = Aabb::new(1.0, -1.0, -1.0, 2.0, 1.0, 1.0);
        let f = segment_box(Vec3::ZERO, Vec3::new(4.0, 0.0, 0.0), &b).expect("hit");
        assert!((f - 0.25).abs() < 1e-9);
        assert!(segment_box(Vec3::ZERO, Vec3::new(0.0, 4.0, 0.0), &b).is_none());
    }

    #[test]
    fn shot_keeps_direction_without_spread() {
        let mut r = hybrid_base::random::LegacyRandom::new(1);
        let v = movement_to_shoot(&mut r, Vec3::new(3.0, 0.0, 4.0), 0.7, 0.0);
        assert!((v.length() - 0.7).abs() < 1e-6);
        let rot = rotation_of(Vec3::new(0.0, 0.0, 1.0));
        assert!(rot.y_rot.abs() < 1e-4);
        assert_eq!(
            face_normal(BlockPos::new(0, 0, 0), Vec3::new(0.5, 1.0, 0.5)),
            Vec3::new(0.0, 1.0, 0.0)
        );
    }

    #[test]
    fn new_charges_do_not_accelerate() {
        let d = new_charge(MissileKind::WindCharge);
        assert_eq!(d.acceleration, 0.0);
        assert_eq!(d.ints[NO_DEFLECT], 5);
    }
}
