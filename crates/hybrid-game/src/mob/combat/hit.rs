//! Pause a hit after the mob's filters so an outside caller can lend the entire level.

use super::{
    ArmorStand, DamageSource, Entities, EntityId, Env, Game, Kind, Level, MobContext, apply_hit,
    damage_event, immune_to_damage, invulnerable_to, kinds, tag, with_projectile_motion,
    within_cooldown,
};

/// A filtered hit. The damage listener runs once, before the hit is applied.
#[derive(Debug)]
pub struct MobHurt {
    target: EntityId,
    source: DamageSource,
    damage: Result<f32, bool>,
    enderman_after: bool,
    thrown_potion: Option<bool>,
    warden: bool,
}

impl MobHurt {
    /// Apply the kind's filters and cooldown before asking plugins.
    pub fn start(
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        target: EntityId,
        source: DamageSource,
        amount: f32,
    ) -> Self {
        let source = with_projectile_motion(ents, source);
        // `EnderMan.hurtServer`: after `super.hurtServer`, whatever it returned (also while
        // invulnerable after a hit), damage not caused by a living entity makes it teleport.
        // A projectile (not while riding) makes it dodge instead; a thrown potion only hurts with
        // water and then always makes it try to teleport away (`repeatedlyTryToTeleport`).
        let enderman_after = ents.mob(target).is_some_and(|m| m.kind == Kind::Enderman)
            && !(env.types.is(source.kind, tag::IS_PROJECTILE)
                && ents.vehicle_of(target).is_none())
            && !invulnerable_to(ents, env, target, &source)
            && !immune_to_damage(ents, env, target, &source);
        let thrown_potion = if enderman_after {
            crate::effect::thrown::enderman_potion_hurts(env.data, ents, source.direct)
        } else {
            None
        };
        let warden = ents.mob(target).is_some_and(|m| m.kind == Kind::Warden);
        let damage = filter(level, ents, env, cx, target, source, amount);
        Self {
            target,
            source,
            damage,
            enderman_after,
            thrown_potion,
            warden,
        }
    }

    /// The listener sees the current entities and blocks together.
    pub fn ask(
        &mut self,
        world: crate::hooks::DamageWorld<'_>,
        hooks: &dyn crate::hooks::GameHooks,
        data: Option<&hybrid_gamedata::GameData>,
        types: &crate::state::damage::DamageTypes,
    ) {
        if let Ok(amount) = self.damage {
            self.damage =
                damage_event(world, hooks, data, types, self.target, &self.source, amount)
                    .ok_or(false);
        }
    }

    /// Reacquire the target and apply the result once, including the kind's follow-up.
    pub fn finish(
        self,
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
    ) -> bool {
        let Self {
            target,
            source,
            damage,
            enderman_after,
            thrown_potion,
            warden,
        } = self;
        let took = match damage {
            Ok(amount) => apply_hit(level, ents, env, cx, target, source, amount),
            Err(took) => took,
        };
        // `Warden.hurtServer`: the anger after `super.hurtServer`, whatever it returned.
        if warden {
            crate::mob::boss::warden::after_hurt(ents, env, target, &source);
        }
        match (enderman_after, thrown_potion) {
            (true, None) => kinds::after_hurt(level, ents, env, cx, target, source),
            (true, Some(true)) => kinds::enderman_dodge(level, ents, env, cx, target),
            _ => {}
        }
        took
    }
}

fn filter(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    source: DamageSource,
    amount: f32,
) -> Result<f32, bool> {
    let kind = source.kind;
    let types = env.types;
    if ents.mob(target).is_some_and(|m| m.kind == Kind::ArmorStand) {
        return Err(Game::stand_hurt(
            level, ents, env, cx, target, &source, amount,
        ));
    }
    if crate::mob::entity_nbt::invulnerable_to(ents, types, target, &source) {
        return Err(false);
    }
    if let Some(took) =
        crate::mob::fam::undead::cubes::sulfur_hurt(level, ents, env, target, &source, amount)
    {
        return Err(took);
    }
    if invulnerable_to(ents, env, target, &source) || immune_to_damage(ents, env, target, &source) {
        return Err(false);
    }
    if ents
        .mob(target)
        .is_some_and(crate::mob::MobData::is_dead_or_dying)
    {
        return Err(false);
    }
    let amount = crate::mob::boss::filter_hurt(level, ents, env, cx, target, &source, amount)?;
    let Some(m) = ents.mob_mut(target) else {
        return Err(false);
    };
    if m.is_dead_or_dying() {
        return Err(false);
    }
    if types.is(kind, tag::IS_FIRE)
        && m.effects
            .has(hybrid_item::effect::MobEffect::FIRE_RESISTANCE)
    {
        return Err(false);
    }
    let mob_kind = m.kind;
    let mut amount = amount;
    // `EnderMan.hurtServer`: a thrown potion only hurts with water and always makes it try to
    // teleport away.
    let thrown_potion = if mob_kind == Kind::Enderman {
        crate::effect::thrown::enderman_potion_hurts(env.data, ents, source.direct)
    } else {
        None
    };
    if mob_kind == Kind::Enderman
        && types.is(kind, tag::IS_PROJECTILE)
        && ents.vehicle_of(target).is_none()
    {
        // `EnderMan.hurtServer`: projectiles make it teleport instead (not while riding).
        kinds::enderman_dodge(level, ents, env, cx, target);
        return Err(false);
    }
    if thrown_potion == Some(false) {
        kinds::enderman_dodge(level, ents, env, cx, target);
        return Err(false);
    }
    if mob_kind.family() != crate::mob::Family::Classic {
        let mut h = crate::mob::fam::Hurt {
            level,
            ents,
            env,
            cx,
            target,
            source,
        };
        match crate::mob::fam::hurt_filter(&mut h, mob_kind, amount) {
            Some(a) => amount = a,
            None => return Err(false),
        }
    }
    if within_cooldown(ents, types, target, kind, amount) {
        return Err(false);
    }
    Ok(amount)
}
