//! Enchantment effects of attacks: post-attack, hit-block and entity effects.

use crate::actions::{EnchantActions, ExperienceOrbActions, Game};

use super::super::MobContext;
use super::super::combat::{self, entity_source};
use super::{combat_data, facts, hurt_equipment, post_attack, static_sound};
use crate::item::EquipmentSlot;
use crate::output::Effect;
use crate::state::Entities;
use crate::state::Level;
use crate::state::damage::DamageSource;
use crate::survival::player::{self, Env};
use hybrid_base::Vec3;
use hybrid_base::random::RandomSource;
use hybrid_gamedata::enchant::EnchantContext;
use hybrid_gamedata::enchant::EntityEffect;
use hybrid_gamedata::enchant::Party;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::SetEntityMotion;
use hybrid_protocol::types::LpVec3;
use hybrid_world::entity::{EntityFlags, EntityId};

/// `EnchantmentHelper.doPostAttackEffects(level, victim, source)`: [`post_attack`] with the
/// weapon of the source's living cause (`DamageSource.getWeaponItem`, its main hand).
pub fn post_attack_effects(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    victim: EntityId,
    source: &DamageSource,
) {
    let weapon = source.cause.and_then(|c| {
        ents.mob(c)
            .map(|m| m.equipment.get(EquipmentSlot::MainHand).clone())
            .or_else(|| ents.player(c).map(|p| p.inventory.selected_item().clone()))
    });
    post_attack(level, ents, env, cx, victim, source, weapon.as_ref());
}

/// `EnchantmentHelper.onHitBlock` of a projectile (`hitBlockEnchantmentEffects`): the
/// `hit_block` effects of `weapon` whose requirements hold for the projectile, the hit
/// position clamped into the block and the hit block (Channeling on lightning rods). A player
/// that starts to break a block (`ServerPlayerGameMode.handleBlockBreakAction`) is both the
/// entity and the owner, with its main hand as the slot and the state it hit.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn hit_block_effects(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    weapon: &crate::item::ItemStack,
    projectile: EntityId,
    owner: Option<EntityId>,
    slot: Option<EquipmentSlot>,
    block: hybrid_base::BlockPos,
    state: hybrid_data::block::BlockState,
    at: Vec3,
) {
    if weapon.is_empty() {
        return;
    }
    let combat = combat_data(env.data);
    if !combat
        .enchants
        .of(weapon)
        .any(|(e, _)| !e.hit_block.is_empty())
    {
        return;
    }
    let sees_sky = super::super::can_see_sky(level, block);
    // `blockHitContext`: the projectile, the hit position and the hit block.
    let effects = {
        let ecx = EnchantContext {
            types: env.types,
            tags: combat,
            this: facts(env.data, ents, projectile),
            attacker: None,
            direct_attacker: None,
            attacking_player: None,
            source: None,
            raining: level.is_raining(),
            thundering: level.is_thundering(),
            location: Some((state, sees_sky)),
            enchantment_active: None,
            block_state: Some(state),
        };
        combat
            .enchants
            .hit_block_effects(env.data, weapon, &ecx, env.random)
    };
    let clamp = |v: f64, b: i32| v.clamp(f64::from(b), f64::from(b) + 1.0);
    let pos = Vec3::new(
        clamp(at.x, block.x),
        clamp(at.y, block.y),
        clamp(at.z, block.z),
    );
    // `EnchantedItemInUse(weapon, null, owner)`: a living owner.
    let owner = owner.filter(|&o| ents.mob(o).is_some() || ents.player(o).is_some());
    for (effect, ench_level) in effects {
        run_entity_effect_at(
            level, ents, env, cx, &effect, ench_level, projectile, pos, owner, slot,
        );
    }
}

/// The entity a post attack effect affects (`TargetedConditionalEffect.affected`).
pub(super) fn affected_entity(
    affected: Party,
    victim: EntityId,
    source: &DamageSource,
) -> Option<EntityId> {
    match affected {
        Party::Attacker => source.cause,
        Party::DamagingEntity => source.direct,
        Party::Victim => Some(victim),
    }
}

/// `EnchantmentEntityEffect.apply` of a post attack effect on `target`; `item` is the owner
/// and slot of the enchanted item (`EnchantedItemInUse`).
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub(super) fn run_entity_effect(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    effect: &EntityEffect,
    ench_level: i32,
    target: EntityId,
    item: Option<(EntityId, EquipmentSlot)>,
) {
    let Some(pos) = ents.store.get(target).map(|e| e.pos()) else {
        return;
    };
    let (owner, slot) = item.map_or((None, None), |(o, s)| (Some(o), Some(s)));
    run_entity_effect_at(
        level, ents, env, cx, effect, ench_level, target, pos, owner, slot,
    );
}

/// `EnchantmentEntityEffect.apply(level, enchantmentLevel, item, entity, position)`: `owner`
/// and `slot` are those of the enchanted item (`EnchantedItemInUse`; a projectile's weapon
/// has no slot).
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub(crate) fn run_entity_effect_at(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    effect: &EntityEffect,
    ench_level: i32,
    target: EntityId,
    pos: Vec3,
    owner: Option<EntityId>,
    slot: Option<EquipmentSlot>,
) {
    match effect {
        EntityEffect::Ignite(seconds) => {
            // `igniteForSeconds`: `Mth.floor(seconds * 20)` ticks.
            let ticks = (seconds.calculate(ench_level) * 20.0).floor() as i32;
            super::super::living::ignite_by(env.data, ents, target, ticks, owner);
        }
        EntityEffect::ApplyMobEffect {
            effects,
            min_duration,
            max_duration,
            min_amplifier,
            max_amplifier,
        } => {
            crate::effect::living::apply_mob_effect(
                level,
                ents,
                env,
                cx,
                target,
                effects,
                (
                    min_duration.calculate(ench_level),
                    max_duration.calculate(ench_level),
                ),
                (
                    min_amplifier.calculate(ench_level),
                    max_amplifier.calculate(ench_level),
                ),
            );
        }
        EntityEffect::DamageEntity {
            damage_type,
            min_damage,
            max_damage,
        } => {
            let (min, max) = (
                min_damage.calculate(ench_level),
                max_damage.calculate(ench_level),
            );
            // `Mth.randomBetween(entity.getRandom(), min, max)`.
            let roll = if let Some(m) = ents.mob_mut(target) {
                m.random.next_float()
            } else if let Some(p) = ents.player_mut(target) {
                p.survival.random.next_float()
            } else {
                Game::with_entity_random(env.seeds, hybrid_base::RandomSource::next_float)
            };
            let amount = roll * (max - min) + min;
            let Some(kind) = env.types.kind(damage_type) else {
                return;
            };
            // `new DamageSource(type, item.owner())`.
            let source = match owner {
                Some(o) => entity_source(ents, kind, o, o),
                None => DamageSource::of(kind),
            };
            combat::hurt(level, ents, env, cx, target, source, amount);
        }
        EntityEffect::ChangeItemDamage(amount) => {
            let amount = amount.calculate(ench_level) as i32;
            if let (Some(owner), Some(slot)) = (owner, slot) {
                hurt_equipment(ents, env, owner, slot, amount);
            }
        }
        EntityEffect::AllOf(list) => {
            for e in list {
                run_entity_effect_at(
                    level, ents, env, cx, e, ench_level, target, pos, owner, slot,
                );
            }
        }
        EntityEffect::WindBurst {
            radius,
            knockback,
            sound,
        } => {
            cx.actions.push(super::super::WorldAction::WindBurst(
                super::super::WindBurst {
                    source: None,
                    pos,
                    radius: *radius,
                    knockback: f64::from(knockback.calculate(ench_level)),
                    sound: static_sound(sound),
                },
            ));
        }
        EntityEffect::PlaySound {
            sounds,
            volume,
            pitch,
        } => {
            if let Some((sound, source, volume, pitch)) =
                Game::enchant_sound(env.seeds, ents, sounds, volume, pitch, ench_level, target)
            {
                crate::output::play_sound(
                    env.out,
                    None,
                    pos,
                    &sound,
                    source,
                    volume,
                    pitch,
                    crate::output::sound_seed(env.seeds),
                );
            }
        }
        EntityEffect::SpawnParticles(p) => {
            if let Some(packet) = Game::spawn_particles(env.seeds, ents, p, target, pos) {
                cx.actions
                    .push(super::super::WorldAction::Particles(Box::new(packet)));
            }
        }
        EntityEffect::World(w) => {
            let action = Game::enchant_action(w, ench_level, target, pos, owner, env.types);
            cx.actions
                .push(super::super::WorldAction::Enchant(Box::new(action)));
        }
        EntityEffect::ApplyExhaustion(amount) => {
            if let Some(p) = ents.player_mut(target) {
                player::cause_food_exhaustion(
                    p,
                    amount.calculate(ench_level),
                    crate::gameplay_events::exhaustion_reason::UNKNOWN,
                );
            }
        }
        EntityEffect::ApplyImpulse {
            direction,
            coordinate_scale,
            magnitude,
        } => apply_impulse(
            ents,
            env,
            target,
            *direction,
            *coordinate_scale,
            magnitude.calculate(ench_level),
        ),
        EntityEffect::Attribute(_) | EntityEffect::Unsupported => {}
    }
}

/// `ApplyEntityImpulse.apply`: `direction` turned by the entity's look
/// (`getLookQuaternion().transform`), scaled per axis and by `magnitude`, is added to its
/// motion; a player learns it at once, a living entity gets 10 ticks of impulse grace.
fn apply_impulse(
    ents: &mut Entities,
    env: &mut Env<'_>,
    target: EntityId,
    direction: [f64; 3],
    scale: [f64; 3],
    magnitude: f32,
) {
    let Some(rot) = ents.store.get(target).map(|e| e.rot()) else {
        return;
    };
    let d = look_transform(rot.x_rot, rot.y_rot, direction);
    let m = f64::from(magnitude);
    let impulse = Vec3::new(d.x * scale[0] * m, d.y * scale[1] * m, d.z * scale[2] * m);
    if !(impulse.x.is_finite() && impulse.y.is_finite() && impulse.z.is_finite()) {
        return;
    }
    let player = ents.player(target).is_some();
    let Some(mut e) = ents.store.get_mut(target) else {
        return;
    };
    let v = e.as_ref().velocity() + impulse;
    let network_id = e.as_ref().network_id().0;
    e.set_velocity(v);
    if player {
        env.out.push(Effect::To {
            player: target,
            packet: SharedPacket::of(&SetEntityMotion {
                entity_id: network_id,
                movement: LpVec3(hybrid_protocol::types::Vec3 {
                    x: v.x,
                    y: v.y,
                    z: v.z,
                }),
            }),
        });
    } else {
        // `syncVelocity`.
        e.set_flags(EntityFlags::HAS_IMPULSE, true);
    }
    // `applyPostImpulseGraceTime(10)`.
    if let Some(p) = ents.player_mut(target) {
        p.survival.impulse_grace = p.survival.impulse_grace.max(10);
    }
}

/// `Entity.calculateViewQuaternion(xRot, yRot).transform(v)`: JOML's
/// `Quaternionf().rotationY(-yRot°).rotateX(xRot°)` in floats applied to a double vector.
fn look_transform(x_rot: f32, y_rot: f32, v: [f64; 3]) -> Vec3 {
    const PI2: f32 = 6.283_185_5;
    // `org.joml.Math.sin` and `cosFromSin` without fast math.
    let sin = |a: f32| hybrid_base::jmath::sin(f64::from(a)) as f32;
    let cos_from_sin = |sin: f32, angle: f32| {
        let cos = f64::from(1.0 - sin * sin).sqrt() as f32;
        let a = angle + 1.570_796_4;
        let mut b = a - (a / PI2) as i32 as f32 * PI2;
        if b < 0.0 {
            b += PI2;
        }
        if b >= std::f32::consts::PI { -cos } else { cos }
    };
    let half = |a: f32| {
        let s = sin(a * 0.5);
        (s, cos_from_sin(s, a * 0.5))
    };
    // `rotationY`: (0, s, 0, c).
    let (sy, cy) = half(-y_rot * super::super::DEG_TO_RAD);
    let (x, y, z, w) = (0.0_f32, sy, 0.0_f32, cy);
    // `rotateX`.
    let (sx, cx) = half(x_rot * super::super::DEG_TO_RAD);
    let (x, y, z, w) = (
        w * sx + x * cx,
        y * cx + z * sx,
        z * cx - y * sx,
        w * cx - x * sx,
    );
    // `transform(double, double, double, Vector3d)`.
    let (xx, yy, zz, ww) = (x * x, y * y, z * z, w * w);
    let (xy, xz, yz, xw, zw, yw) = (x * y, x * z, y * z, x * w, z * w, y * w);
    let k = 1.0 / (xx + yy + zz + ww);
    let d = |f: f32| f64::from(f);
    let row = |a: f32, b: f32, c: f32| d(a) * v[0] + (d(b) * v[1] + d(c) * v[2]);
    Vec3::new(
        row(
            (xx - yy - zz + ww) * k,
            2.0 * (xy - zw) * k,
            2.0 * (xz + yw) * k,
        ),
        row(
            2.0 * (xy + zw) * k,
            (yy - xx - zz + ww) * k,
            2.0 * (yz - xw) * k,
        ),
        row(
            2.0 * (xz - yw) * k,
            2.0 * (yz + xw) * k,
            (zz - xx - yy + ww) * k,
        ),
    )
}
