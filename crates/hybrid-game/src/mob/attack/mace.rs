//! Mace smash attacks: the fall-distance bonus and the area knockback.

use crate::actions::{ArmorStand, Game};
use hybrid_data::names;

use super::super::MobContext;
use super::{
    combat_data, damage_context, ents_is_player, is_allied, knockback_resistance, player_sound,
};
use crate::item::{self, ItemStack};
use crate::output::{Effect, play_sound};
use crate::state::Entities;
use crate::state::context::Env;
use crate::state::damage::DamageSource;
use hybrid_base::Vec3;
use hybrid_gamedata::enchant::Enchantments;
use hybrid_gamedata::predicate::EntityTags;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::SetEntityMotion;
use hybrid_protocol::types::LpVec3;
use hybrid_world::entity::{EntityFlags, EntityId};

/// `MaceItem.getAttackDamageBonus`: smash attacks add damage per fallen block.
pub(crate) fn mace_bonus(
    ents: &Entities,
    env: &mut Env<'_>,
    attacker: EntityId,
    target: EntityId,
    weapon: &ItemStack,
    source: &DamageSource,
    fall_distance: f64,
) -> f32 {
    if !can_smash_attack(ents, attacker, weapon) {
        return 0.0;
    }
    let f = fall_distance;
    let bonus = if f <= 3.0 {
        4.0 * f
    } else if f <= 8.0 {
        12.0 + 2.0 * (f - 3.0)
    } else {
        22.0 + f - 8.0
    };
    let combat = combat_data(env.data);
    let (enchants, tags): (&Enchantments, &dyn EntityTags) = (&combat.enchants, combat);
    let world = crate::loot::EnchantWorld::new(env.level, ents);
    let ecx = damage_context(&world, env.data, env.types, tags, target, source);
    let per_block =
        enchants.modify_fall_based_damage(env.data, weapon, &ecx, env.random, 0.0) * f as f32;

    bonus as f32 + per_block
}

/// `MaceItem.canSmashAttack` with a mace: falling more than 1.5 blocks, not gliding.
pub fn can_smash_attack(ents: &Entities, attacker: EntityId, weapon: &ItemStack) -> bool {
    if weapon.is_empty() || item::item_id(weapon).name() != names::item::MACE {
        return false;
    }
    let gliding = ents
        .store
        .get(attacker)
        .is_some_and(|e| e.flags().contains(EntityFlags::FALL_FLYING));
    let fall = ents.player(attacker).map_or_else(
        || ents.mob(attacker).map_or(0.0, |m| m.fall_distance),
        |p| p.survival.fall_distance,
    );
    fall > 1.5 && !gliding
}

/// `MaceItem.hurtEnemy` of a smash attack: the attacker stops falling (its later fall from the
/// impact point does not hurt), the smash sound, and the living entities within 3.5 blocks of
/// the target are knocked away.
pub(crate) fn mace_hurt_enemy(
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    attacker: EntityId,
    target: EntityId,
    fall_distance: f64,
) {
    let Some((apos, network_id)) = ents
        .store
        .get(attacker)
        .map(|e| (e.pos(), e.network_id().0))
    else {
        return;
    };
    if let Some(mut e) = ents.store.get_mut(attacker) {
        let v = e.as_ref().velocity();
        e.set_velocity(Vec3::new(v.x, f64::from(0.01_f32), v.z));
    }
    if let Some(p) = ents.player_mut(attacker) {
        // `setIgnoreFallDamageFromCurrentImpulse(true, calculateImpactPosition)`.
        let s = &mut p.survival;
        let impact = match s.impulse_impact {
            Some(i) if i.y <= apos.y => i,
            _ => apos,
        };
        s.impulse_grace = s.impulse_grace.max(40);
        s.impulse_impact = Some(impact);
    }
    if ents.player(attacker).is_some()
        && let Some(v) = ents.store.get(attacker).map(|e| e.velocity())
    {
        env.out.push(Effect::To {
            player: attacker,
            packet: SharedPacket::of(&SetEntityMotion {
                entity_id: network_id,
                movement: LpVec3(hybrid_protocol::types::Vec3 {
                    x: v.x,
                    y: v.y,
                    z: v.z,
                }),
            }),
        });
    }
    let Some((tpos, t_on_ground, tbox)) = ents.store.get(target).map(|e| {
        (
            e.pos(),
            e.flags().contains(EntityFlags::ON_GROUND),
            e.aabb(),
        )
    }) else {
        return;
    };
    if t_on_ground && let Some(p) = ents.player_mut(attacker) {
        p.survival.spawn_extra_particles_on_fall = true;
    }
    let sound = if t_on_ground {
        if fall_distance > 5.0 {
            names::sound_event::ITEM_MACE_SMASH_GROUND_HEAVY
        } else {
            names::sound_event::ITEM_MACE_SMASH_GROUND
        }
    } else {
        names::sound_event::ITEM_MACE_SMASH_AIR
    };
    match ents.mob(attacker) {
        Some(m) if m.silent => {}
        Some(m) => {
            let seed = crate::output::sound_seed(env.seeds);
            let source = m.kind.sound_source();
            play_sound(env.out, None, apos, sound, source, 1.0, 1.0, seed);
        }
        None => player_sound(env, apos, sound),
    }
    // `knockback`: the dust (level event 2013) and the push.
    let on_pos = hybrid_base::BlockPos::new(
        hybrid_base::math::floor(tpos.x),
        hybrid_base::math::floor(tpos.y - 0.2),
        hybrid_base::math::floor(tpos.z),
    );
    cx.actions
        .push(super::super::WorldAction::LevelEvent(2013, on_pos, 750));
    let mut near = Vec::new();
    ents.store
        .for_each_in(&tbox.inflate(3.5, 3.5, 3.5), false, |e| near.push(e));
    let target_uuid = ents.store.get(target).map(|e| e.uuid());
    for nearby in near {
        // `knockbackPredicate`: living, no spectator, neither attacker nor target, not allied
        // to the attacker, no tamed animal of the target, no marker armor stand, no flying
        // creative player.
        if nearby == attacker || nearby == target {
            continue;
        }
        let living = ents.mob(nearby).is_some()
            || ents.player(nearby).is_some_and(|p| {
                !(p.unseen()
                    || p.game_mode == hybrid_config::GameMode::Creative && p.survival.flying)
            });
        if !living || is_allied(ents, env, attacker, nearby) {
            continue;
        }
        if ents.mob(nearby).is_some_and(|m| {
            (m.tame && m.owner.is_some() && m.owner == target_uuid)
                || (Game::is_stand(m.kind) && Game::is_marker(m))
        }) {
            continue;
        }
        let Some(npos) = ents.store.get(nearby).map(|e| e.pos()) else {
            continue;
        };
        let direction = npos - tpos;
        if direction.length_sqr() > 3.5 * 3.5 {
            continue;
        }
        let resistance = knockback_resistance(ents, nearby);
        let power = (3.5 - direction.length())
            * f64::from(0.7_f32)
            * if fall_distance > 5.0 { 2.0 } else { 1.0 }
            * (1.0 - resistance);
        if power <= 0.0 {
            continue;
        }
        let k = direction.normalize() * power;
        if let Some(mut e) = ents.store.get_mut(nearby) {
            let v = e.as_ref().velocity();
            e.set_velocity(v + Vec3::new(k.x, f64::from(0.7_f32), k.z));
            e.set_flags(EntityFlags::HAS_IMPULSE, true);
            if ents_is_player(&e) {
                e.set_flags(EntityFlags::HURT_MARKED, true);
            }
        }
    }
}
