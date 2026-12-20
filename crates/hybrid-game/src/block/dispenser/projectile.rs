//! The projectiles a dispenser (or a trial spawner) shoots from a projectile item
//! (`ProjectileItem`).

use crate::actions::{
    FireworkActions, Game, MobMissile, MobMount, MobProjectile, MobWildlife, ThrownEffects,
};

use hybrid_base::{Direction, Vec3};
use hybrid_data::item::ids as items;

use super::{SOUND_BLOCKS, Source, sound_id};
use crate::item::{self, ItemStack};
use crate::state::Level;
use hybrid_base::random::RandomSource;

/// The dispense configuration of a projectile item (`ProjectileItem.createDispenseConfig`):
/// uncertainty, power and the level event that replaces the dispense sound (if any).
pub fn projectile_item_config(stack: &ItemStack) -> Option<(f32, f32, Option<i32>)> {
    let id = item::item_id(stack);
    let projectile = [
        items::ARROW,
        items::TIPPED_ARROW,
        items::SPECTRAL_ARROW,
        items::EGG,
        items::BLUE_EGG,
        items::BROWN_EGG,
        items::SNOWBALL,
        items::EXPERIENCE_BOTTLE,
        items::SPLASH_POTION,
        items::LINGERING_POTION,
        items::FIREWORK_ROCKET,
        items::FIRE_CHARGE,
        items::WIND_CHARGE,
    ]
    .contains(&id);
    if !projectile {
        return None;
    }
    let (_, _, uncertainty, power, event) = projectile_config(stack);
    let event = (id == items::WIND_CHARGE || id == items::FIRE_CHARGE).then_some(event);
    Some((uncertainty, power, event))
}

/// `ProjectileItem.asProjectile(level, at, stack, direction)` and
/// `Projectile.spawnProjectileUsingShoot(projectile, level, stack, step, power, uncertainty)`:
/// the projectile of `stack` at `at`, shot along `direction`. Returns the new entity.
pub fn spawn_projectile_item(
    level: &mut Level,
    at: Vec3,
    direction: Direction,
    stack: &ItemStack,
    power: f32,
    uncertainty: f32,
) -> Option<hybrid_world::entity::EntityId> {
    use crate::state::mob::missile::MissileData;
    use crate::state::mob::missile::MissileKind;
    use hybrid_base::random::{LegacyRandom, RandomSource};
    let [sx, sy, sz] = direction.normal();
    let (sx, sy, sz) = (f64::from(sx), f64::from(sy), f64::from(sz));
    let dir = Vec3::new(sx, sy, sz);
    let network_ids = std::sync::Arc::clone(level.network_ids_arc());
    let id = item::item_id(stack);
    if [items::ARROW, items::TIPPED_ARROW, items::SPECTRAL_ARROW].contains(&id) {
        // `new Arrow(level, x, y, z, stack, null)` with `pickup = ALLOWED`.
        let seeds = level.seeds.clone();
        return level.with_spawn_world(|entities, level, network_ids| {
            Game::shoot_arrow(
                &seeds,
                level.and_then(crate::state::Level::game_data),
                entities,
                level,
                network_ids,
                at,
                dir,
                (power, uncertainty, Vec3::ZERO),
                None,
                None,
                &stack.with_count(1),
                false,
                1,
            )
        });
    }
    if id == items::FIREWORK_ROCKET {
        // `new FireworkRocketEntity(level, stack, x, y, z, true)`, then `shoot`.
        let rocket = Game::spawn_rocket(
            &level.seeds,
            &mut level.entities,
            &network_ids,
            None,
            at,
            &stack.with_count(1),
            None,
            Some(Vec3::ZERO),
        );
        shoot_missile(level, rocket, dir, power, uncertainty);
        return Some(rocket);
    }
    if id == items::SPLASH_POTION || id == items::LINGERING_POTION {
        // `ThrowablePotionItem.createPotion` at the position, then `shoot`.
        let seeds = level.seeds.clone();
        return level.with_spawn_world(|entities, level, network_ids| {
            Game::spawn_shot(
                &seeds,
                entities,
                level,
                network_ids,
                at,
                stack,
                dir,
                power,
                uncertainty,
            )
        });
    }
    let data = if id == items::WIND_CHARGE || id == items::FIRE_CHARGE {
        // `WindChargeItem` / `FireChargeItem.asProjectile`: a direction around the facing from
        // the level random (the following `shoot` replaces the movement).
        let r = level.random();
        let _ = (
            r.triangle(sx, 0.114_850_000_000_000_01),
            r.triangle(sy, 0.114_850_000_000_000_01),
            r.triangle(sz, 0.114_850_000_000_000_01),
        );
        if id == items::WIND_CHARGE {
            Game::new_charge(MissileKind::WindCharge)
        } else {
            let mut d = MissileData::new(MissileKind::SmallFireball);
            *d.item = stack.with_count(1);
            d
        }
    } else {
        let kind = Game::thrown_kind(stack)?;
        let mut d = MissileData::new(kind);
        *d.item = stack.with_count(1);
        d
    };
    let mut own = LegacyRandom::new(crate::seeds::new_entity_seed(&level.seeds));
    let (velocity, rot) = Game::shoot(&mut own, dir, power, uncertainty);
    let mut data = data;
    data.random_state = own.state();
    Some(Game::missile_spawn(
        &mut level.entities,
        &network_ids,
        crate::seeds::new_uuid(&level.seeds),
        at,
        velocity,
        rot,
        data,
    ))
}

/// `Projectile.shoot` of a spawned missile with its own random.
fn shoot_missile(
    level: &mut Level,
    id: hybrid_world::entity::EntityId,
    dir: Vec3,
    power: f32,
    uncertainty: f32,
) {
    use hybrid_base::random::LegacyRandom;
    let Some(state) = level.entities.missile(id).map(|d| d.random_state) else {
        return;
    };
    let mut own = LegacyRandom::from_state(state);
    let (velocity, rot) = Game::shoot(&mut own, dir, power, uncertainty);
    if let Some(d) = level.entities.missile_mut(id) {
        d.random_state = own.state();
    }
    if let Some(mut e) = level.entities.store.get_mut(id) {
        e.set_velocity(velocity);
        e.set_rot(rot);
    }
}

/// `ProjectileItem.createDispenseConfig` of a dispensed projectile: the offset of the start
/// from the dispenser's centre along its facing and up, the uncertainty, the power and the
/// launch level event.
fn projectile_config(stack: &ItemStack) -> (f64, f64, f32, f32, i32) {
    let id = item::item_id(stack);
    if id == items::FIREWORK_ROCKET {
        // `getEntityJustOutsideOfBlockPos`.
        (0.500_009_999_999_747_4, 0.0, 1.0, 0.5, 1004)
    } else if id == items::WIND_CHARGE {
        (1.0, 0.0, 6.666_666_5, 1.0, 1051)
    } else if id == items::FIRE_CHARGE {
        (1.0, 0.0, 6.666_666_5, 1.0, 1018)
    } else if id == items::EXPERIENCE_BOTTLE
        || id == items::SPLASH_POTION
        || id == items::LINGERING_POTION
    {
        (f64::from(0.7_f32), 0.1, 6.0 * 0.5, 1.1 * 1.25, 1002)
    } else {
        // `scale` is `0.7F` widened to a double.
        (f64::from(0.7_f32), 0.1, 6.0, 1.1, 1002)
    }
}

/// `ShootProjectileDispenseBehavior.playSuccessSound`: the launch sound half a block out of
/// the dispenser's face, its volume and pitch sampled from the level random.
pub(super) fn play_launch_sound(level: &mut Level, source: Source, stack: &ItemStack) {
    let id = item::item_id(stack);
    let (name, volume, pitch) = if id == items::FIRE_CHARGE {
        // `trapezoid(0.8, 1.2, plateau 0)`.
        let a = level.random().next_float();
        let b = level.random().next_float();
        ("entity.blaze.shoot", 2.0, 0.8 + a * 0.2 + b * 0.2)
    } else if id == items::WIND_CHARGE {
        // `uniform(1/3, 0.5)` (`Mth.randomBetween`).
        let a = level.random().next_float();
        let (min, max) = (0.333_333_34_f32, 0.5_f32);
        ("entity.wind_charge.throw", 0.5, a * (max - min) + min)
    } else if id == items::FIREWORK_ROCKET {
        ("entity.firework_rocket.shoot", 1.0, 1.2)
    } else {
        ("block.dispenser.launch", 1.0, 1.2)
    };
    let [sx, sy, sz] = source.facing.normal();
    let at = Vec3::new(
        f64::from(source.pos.x) + 0.5 + 0.5 * f64::from(sx),
        f64::from(source.pos.y) + 0.5 + 0.5 * f64::from(sy),
        f64::from(source.pos.z) + 0.5 + 0.5 * f64::from(sz),
    );
    level.play_sound(
        None,
        at.x,
        at.y,
        at.z,
        sound_id(name),
        SOUND_BLOCKS,
        volume,
        pitch,
    );
}

/// `ProjectileDispenseBehavior.execute`: `asProjectile` at the dispense position, then
/// `spawnProjectileUsingShoot` along the facing.
pub(super) fn shoot_projectile(level: &mut Level, source: Source, stack: &ItemStack) {
    let (scale, up, uncertainty, power, _) = projectile_config(stack);
    let [sx, sy, sz] = source.facing.normal();
    let (sx, sy, sz) = (f64::from(sx), f64::from(sy), f64::from(sz));
    let at = Vec3::new(
        f64::from(source.pos.x) + 0.5 + scale * sx,
        f64::from(source.pos.y) + 0.5 + scale * sy + up,
        f64::from(source.pos.z) + 0.5 + scale * sz,
    );
    let _ = spawn_projectile_item(level, at, source.facing, stack, power, uncertainty);
}
