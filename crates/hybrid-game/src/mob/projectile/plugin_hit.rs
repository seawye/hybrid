//! Plugin hits of projectiles: Paper's `Projectile.hitEntity`, `canHitEntity` and
//! `ThrownPotion.splash`, each with the projectile family's own code.

use crate::actions::{FireworkActions, FishingActions, Game};

use hybrid_base::Vec3;
use hybrid_world::entity::EntityId;

use crate::mob::MobContext;
use crate::mob::boss::special::{SpecialData, SpecialTick};
use crate::mob::missile::{HitWhat, MissileKind, MissileTick};
use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;

/// Where the data of a projectile lives.
#[derive(Clone, Copy)]
enum Shot {
    Arrow,
    Missile(MissileKind),
    Special,
}

/// The projectile `id` with its owner and whether it left the owner; none for an entity that
/// is no `Projectile` (evoker fangs, eyes of ender, crystals).
fn shot(ents: &Entities, id: EntityId) -> Option<(Shot, Option<EntityId>, bool)> {
    if let Some(a) = ents.arrow(id) {
        return Some((Shot::Arrow, a.owner, a.left_owner));
    }
    if let Some(d) = ents.missile(id) {
        let projectile = !matches!(d.kind, MissileKind::EvokerFangs | MissileKind::EyeOfEnder);
        return projectile.then_some((Shot::Missile(d.kind), d.owner, d.left_owner));
    }
    match ents.special(id)? {
        SpecialData::WitherSkull(s) => Some((Shot::Special, s.owner, s.left_owner)),
        SpecialData::DragonFireball(f) => Some((Shot::Special, f.owner, f.left_owner)),
        SpecialData::ThrownPotion(p) => Some((Shot::Special, p.owner, p.left_owner)),
        _ => None,
    }
}

/// Paper's `Projectile.hitEntity`: the projectile `id` hits `target` now, hit at `at` (else
/// where the projectile is), after Bukkit's hit event, with its family's entity hit. None for
/// an entity that is no projectile, a removed one or a target missing from this world; false
/// when the hit event was cancelled.
pub fn plugin_hit(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
    target: EntityId,
    at: Option<Vec3>,
) -> Option<bool> {
    let (shot, owner, _) = shot(ents, id)?;
    if target == id || !ents.store.contains(target) || ents.missile(id).is_some_and(|d| d.removed) {
        return None;
    }
    let at = match at {
        Some(at) => at,
        None => ents.store.get(id)?.pos(),
    };
    if !crate::mob::missile::hit_event(level, ents, id, owner, HitWhat::Entity(target)) {
        return Some(false);
    }
    match shot {
        Shot::Arrow => {
            super::forced_arrow_hit(level, ents, env, cx, id, target, at);
        }
        Shot::Missile(kind) => {
            let mut t = MissileTick {
                level,
                ents,
                env,
                cx,
                id,
            };
            missile_hit(&mut t, kind, target, at);
            // The world despawns what was removed during the hit (as after a tick).
            if ents.missile(id).is_some_and(|d| d.removed) {
                cx.discarded.push(id);
            }
        }
        Shot::Special => {
            let mut t = SpecialTick {
                level,
                ents,
                env,
                cx,
                id,
            };
            special_hit(&mut t, target, at);
        }
    }
    Some(true)
}

/// The entity hit of a missile family; the families whose tick lets a breeze turn them back
/// (`hitTargetOrDeflectSelf`) are deflected instead.
fn missile_hit(t: &mut MissileTick<'_, '_>, kind: MissileKind, target: EntityId, at: Vec3) -> bool {
    use crate::mob::fam::companion::llama;
    use crate::mob::fam::illager::missiles;
    use crate::mob::fam::mount::wind;
    use crate::mob::fam::undead::trident;
    use crate::mob::fam::wildlife::snowball;
    let deflecting = matches!(
        kind,
        MissileKind::Snowball
            | MissileKind::IceBall
            | MissileKind::Egg
            | MissileKind::ExperienceBottle
            | MissileKind::EnderPearl
            | MissileKind::FireworkRocket
            | MissileKind::Trident
    );
    if deflecting
        && crate::mob::missile::deflects(t.level.game_data(), t.ents, target, kind.type_id())
    {
        snowball::deflect(t, target);
        return true;
    }
    match kind {
        MissileKind::Snowball
        | MissileKind::IceBall
        | MissileKind::Egg
        | MissileKind::ExperienceBottle
        | MissileKind::EnderPearl => snowball::forced_hit(t, target, at),
        MissileKind::SmallFireball | MissileKind::Fireball | MissileKind::ShulkerBullet => {
            missiles::forced_hit(t, target, at)
        }
        MissileKind::LlamaSpit => llama::forced_spit_hit(t, target, at),
        MissileKind::FireworkRocket => Game::firework_forced_hit(t, target, at),
        MissileKind::FishingBobber => Game::fishing_forced_hit(t.ents, t.id, target),
        MissileKind::Trident => trident::forced_hit(t, target, at),
        MissileKind::WindCharge | MissileKind::BreezeWindCharge => wind::forced_hit(t, target, at),
        // Thrown potions are specials; fangs and eyes of ender are no projectiles.
        MissileKind::SplashPotion
        | MissileKind::LingeringPotion
        | MissileKind::EvokerFangs
        | MissileKind::EyeOfEnder => false,
    }
}

/// The entity hit of a wither skull, a dragon fireball or a thrown potion.
fn special_hit(t: &mut SpecialTick<'_, '_>, target: EntityId, at: Vec3) -> bool {
    match t.ents.special(t.id) {
        Some(SpecialData::WitherSkull(_)) => {
            crate::mob::boss::wither::forced_skull_hit(t, target, at)
        }
        Some(SpecialData::DragonFireball(_)) => {
            crate::mob::boss::dragon::crystal::forced_hit(t, target, at)
        }
        Some(SpecialData::ThrownPotion(_)) => {
            crate::effect::thrown::forced_hit(t, Some(target), at)
        }
        _ => false,
    }
}

/// Paper's `Projectile.canHitEntity`: whether the projectile `id` could hit `target`
/// (`canHitEntity` with its owner: alive, pickable, not a spectator, not of its owner's root
/// vehicle before it left; an arrow not what it pierced; a dragon fireball not the dragon).
/// None for an entity that is no projectile or a target missing from this world.
pub fn plugin_can_hit(ents: &Entities, id: EntityId, target: EntityId) -> Option<bool> {
    let (shot, owner, left_owner) = shot(ents, id)?;
    if !ents.store.contains(target) {
        return None;
    }
    let can = target != id && super::can_hit_entity(ents, target, owner, left_owner);
    let own = match shot {
        Shot::Arrow => ents.arrow(id).is_some_and(|a| !a.pierced.contains(&target)),
        Shot::Special if matches!(ents.special(id), Some(SpecialData::DragonFireball(_))) => ents
            .mob(target)
            .is_none_or(|m| m.kind != crate::mob::Kind::EnderDragon),
        Shot::Missile(_) | Shot::Special => true,
    };
    Some(can && own)
}

/// Paper's `ThrownPotion.splash`: the thrown potion `id` breaks where it is (`onHit` without
/// a hit entity, its events included); false for another entity.
pub fn splash_now(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
) -> bool {
    let Some(at) = ents.store.get(id).map(|e| e.pos()) else {
        return false;
    };
    let mut t = SpecialTick {
        level,
        ents,
        env,
        cx,
        id,
    };
    crate::effect::thrown::forced_hit(&mut t, None, at)
}
