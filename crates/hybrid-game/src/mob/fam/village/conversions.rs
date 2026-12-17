//! Villager conversions: into a zombie villager (`convertVillagerToZombieVillager`) and into a
//! witch (`thunderHit`).

use hybrid_base::BlockPos;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_world::entity::EntityId;

use super::super::{SpawnContext, SpawnReason};
use super::state;
use super::villager::{release_all_pois, vs};
use crate::mob::{Kind, Tick, WorldAction};
use crate::rules::Difficulty;

/// `Zombie.killedEntity` → `convertVillagerToZombieVillager`: a villager killed by a zombie
/// on Normal (half of the time) or Hard. Returns whether it converted.
pub(super) fn killed_by_zombie(t: &mut Tick<'_, '_>, killer: EntityId) -> bool {
    let difficulty = t.env.difficulty;
    if !matches!(difficulty, Difficulty::Normal | Difficulty::Hard) {
        return false;
    }
    let Some(km) = t.ents.mob(killer) else {
        return false;
    };
    if !crate::mob::fam::undead::zombies::is_zombie(km.kind) {
        return false;
    }
    if difficulty != Difficulty::Hard
        && t.ents
            .mob_mut(killer)
            .is_some_and(|m| m.random.next_boolean())
    {
        return false;
    }
    let killer_silent = t.ents.mob(killer).is_some_and(|m| m.silent);
    let killer_pos = t.ents.store.get(killer).map(|e| e.pos());
    let converted = zombify(t);
    if converted.is_some()
        && !killer_silent
        && let Some(p) = killer_pos
    {
        t.cx.actions.push(WorldAction::LevelEvent(
            1026,
            BlockPos::containing(p.x, p.y, p.z),
            0,
        ));
    }
    converted.is_some()
}

/// `convertVillagerToZombieVillager` without the killer's sound: the villager becomes a zombie
/// villager with its data, gossips, offers and experience; `None` when a plugin cancelled it.
pub fn zombify(t: &mut Tick<'_, '_>) -> Option<EntityId> {
    let difficulty = t.env.difficulty;
    let v = vs(t.mob_ref()).clone();
    let xp = state(t.mob_ref()).merchant.villager_xp;
    // `villager.getOffers().copy()`: offers nobody looked at yet are generated first.
    let id = t.id;
    super::merchant::ensure_offers_in(t.level, t.ents, id, t.env.random);
    let offers = state(t.mob_ref())
        .merchant
        .offers
        .clone()
        .unwrap_or_default();
    let env = t.cx.env;
    let pos = t.block_pos();
    let mut random = std::mem::replace(t.env.random, LegacyRandom::new(0));
    let level = t.level;
    let converted = crate::mob::fam::undead::convert_to(
        t,
        Kind::ZombieVillager,
        true,
        true,
        crate::hooks::codes::transform_reason::INFECTION,
        |z| {
            crate::mob::fam::undead::zombies::set_villager_data(
                z,
                v.villager_type,
                v.profession,
                v.level,
                v.data_finalized,
            );
            let mut ctx = SpawnContext::simple(difficulty, SpawnReason::Conversion);
            ctx.env = env;
            ctx.pos = pos;
            ctx.level = Some(level);
            crate::mob::fam::undead::zombies::finalize_converted(
                t.level.game_data(),
                z,
                &mut ctx,
                &mut random,
            );
            crate::mob::fam::undead::zombies::set_villager_data(
                z,
                v.villager_type,
                v.profession,
                v.level,
                v.data_finalized,
            );
            crate::mob::fam::undead::zombies::set_villager_trades(z, v.gossips.clone(), offers, xp);
        },
    );
    *t.env.random = random;
    converted
}

/// `thunderHit`: a witch outside peaceful.
pub(super) fn struck_by_lightning(t: &mut Tick<'_, '_>) -> bool {
    let difficulty = t.env.difficulty;
    if difficulty == Difficulty::Peaceful {
        return false;
    }
    let env = t.cx.env;
    let pos = t.block_pos();
    let mut random = std::mem::replace(t.env.random, LegacyRandom::new(0));
    let level = t.level;
    let id = crate::mob::fam::undead::convert_to(
        t,
        Kind::Witch,
        false,
        false,
        crate::hooks::codes::transform_reason::LIGHTNING,
        |w| {
            crate::mob::spawn::finalize(
                level,
                None,
                &env,
                w,
                pos,
                difficulty,
                0,
                SpawnReason::Conversion,
                &mut random,
            );
            w.persistent = true;
        },
    );
    *t.env.random = random;
    if id.is_some() {
        // `releaseAllPois` in the conversion callback: not when a plugin cancelled it.
        release_all_pois(t);
    }
    id.is_some()
}
