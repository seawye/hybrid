//! The non-living entities of the bosses: wither skulls, end crystals and dragon fireballs
//! (the dragon's breath clouds are [`crate::effect::cloud`]s), and thrown potions
//! ([`crate::effect::thrown`]). Their data lives in
//! [`Entities::specials`]; they tick in the world's entity tick like mobs.

use hybrid_data::entity::{EntityTypeId, ids};
use hybrid_nbt::Compound;
use hybrid_world::entity::EntityId;

use super::{dragon, wither};
use crate::mob::MobContext;
use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;
use crate::state::motion::FluidTracking;

pub use crate::state::mob::boss::special::SpecialData;

/// Whether entities of `kind` carry [`SpecialData`].
pub fn is_special_kind(kind: EntityTypeId) -> bool {
    kind == ids::WITHER_SKULL
        || kind == ids::END_CRYSTAL
        || kind == ids::DRAGON_FIREBALL
        || crate::effect::thrown::is_thrown_potion(kind)
        || kind == ids::OMINOUS_ITEM_SPAWNER
}

pub use crate::state::context::SpecialTick;

impl std::fmt::Debug for SpecialTick<'_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpecialTick")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// One tick of a special entity; it is despawned by the caller when it queued itself in
/// [`MobContext::discarded`].
pub fn tick(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
) {
    let Some(data) = ents.special(id) else {
        return;
    };
    let f: fn(&mut SpecialTick<'_, '_>) = match data {
        SpecialData::WitherSkull(_) => wither::tick_skull,
        SpecialData::EndCrystal(_) => dragon::tick_crystal,
        SpecialData::DragonFireball(_) => dragon::tick_fireball,
        SpecialData::ThrownPotion(_) => crate::effect::thrown::tick,
        // Ticked with the whole level (`trial_spawner::tick_item_spawner`).
        SpecialData::OminousItemSpawner(_) => return,
    };
    let mut t = SpecialTick {
        level,
        ents,
        env,
        cx,
        id,
    };
    f(&mut t);
}

/// The fluid contact and the random's state of a special entity that flies.
fn flight(data: &mut SpecialData) -> Option<(&mut FluidTracking, &mut i64)> {
    match data {
        SpecialData::WitherSkull(s) => Some((&mut s.fluids, &mut s.random_state)),
        SpecialData::DragonFireball(f) => Some((&mut f.fluids, &mut f.random_state)),
        SpecialData::ThrownPotion(p) => Some((&mut p.fluids, &mut p.random_state)),
        SpecialData::EndCrystal(_) | SpecialData::OminousItemSpawner(_) => None,
    }
}

/// The own random of a loaded special entity (`Entity.random`) starts from `seed`.
pub fn seed(data: &mut SpecialData, seed: i64) {
    if let Some((_, state)) = flight(data) {
        *state = hybrid_base::random::LegacyRandom::new(seed).state();
    }
}

/// `Entity.updateFluidInteraction` of `baseTick`, where the entity is now
/// ([`crate::mob::projectile::flight_fluids`]).
pub fn update_fluids(t: &mut SpecialTick<'_, '_>) {
    let Some((fluids, state)) = t.ents.special_mut(t.id).and_then(flight) else {
        return;
    };
    let state = (*fluids, *state);
    let new =
        crate::mob::projectile::stored_flight_fluids(t.level, t.ents, t.env, t.id, state, true);
    if new != state
        && let Some((fluids, state)) = t.ents.special_mut(t.id).and_then(flight)
    {
        (*fluids, *state) = new;
    }
}

/// The owner a special entity's spawn packet names (`Projectile.getAddEntityPacket`).
pub fn spawn_owner(data: &SpecialData) -> Option<EntityId> {
    match data {
        SpecialData::ThrownPotion(p) => p.owner,
        _ => None,
    }
}

/// The synched data of a special entity after the entity's own (ids from 8 on).
pub fn entity_data(out: &mut Vec<u8>, data: &SpecialData, all: bool) {
    match data {
        SpecialData::EndCrystal(_) | SpecialData::DragonFireball(_) => {
            dragon::crystal::entity_data(out, data, all);
        }
        SpecialData::WitherSkull(s) => wither::skull_entity_data(out, s, all),
        SpecialData::ThrownPotion(p) => crate::effect::thrown::entity_data(out, p, all),
        SpecialData::OminousItemSpawner(s) => {
            crate::block::trial_spawner::item_spawner_entity_data(out, s, all);
        }
    }
}

/// `hurtServer` of a special entity (end crystals break; the others ignore hits).
pub fn hurt(
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
    source: &crate::state::damage::DamageSource,
    amount: f32,
) -> bool {
    match ents.special(id) {
        Some(SpecialData::EndCrystal(_)) => {
            dragon::crystal::hurt_crystal(ents, env, cx, id, source, amount)
        }
        _ => false,
    }
}

/// The entity NBT of a special entity's kind data; `None` when the entity is not saved.
pub fn save(data: &SpecialData, out: &mut Compound) -> Option<()> {
    match data {
        SpecialData::EndCrystal(_) | SpecialData::DragonFireball(_) => {
            dragon::crystal::save(data, out)
        }
        SpecialData::WitherSkull(s) => {
            wither::save_skull(s, out);
            Some(())
        }
        SpecialData::ThrownPotion(p) => {
            crate::effect::thrown::save(p, out);
            Some(())
        }
        SpecialData::OminousItemSpawner(s) => {
            crate::block::trial_spawner::save_item_spawner(s, out);
            Some(())
        }
    }
}

/// Reads the kind data of a special entity of `kind`; `None` for other kinds.
pub fn load(kind: EntityTypeId, tag: &Compound) -> Option<SpecialData> {
    if kind == ids::WITHER_SKULL {
        Some(SpecialData::WitherSkull(Box::new(wither::load_skull(tag))))
    } else if kind == ids::OMINOUS_ITEM_SPAWNER {
        Some(SpecialData::OminousItemSpawner(Box::new(
            crate::block::trial_spawner::load_item_spawner(tag),
        )))
    } else if crate::effect::thrown::is_thrown_potion(kind) {
        Some(SpecialData::ThrownPotion(Box::new(
            crate::effect::thrown::load(kind, tag),
        )))
    } else {
        dragon::crystal::load(kind, tag)
    }
}

/// `readAdditionalSaveData` into the live data of a special entity of `kind` (`/data merge`,
/// plugins): what [`save`] writes, as [`load`] reads it. The tick count, the crystal's
/// animation and removal, and the owner while its UUID stays, remain.
pub fn apply(data: &mut SpecialData, kind: EntityTypeId, tag: &Compound) {
    let Some(mut new) = load(kind, tag) else {
        return;
    };
    let keep =
        |owner: &mut Option<EntityId>, uuid: Option<u128>, old: Option<EntityId>, old_uuid| {
            if uuid == old_uuid {
                *owner = old;
            }
        };
    match (&mut new, &*data) {
        (SpecialData::WitherSkull(n), SpecialData::WitherSkull(o)) => {
            keep(&mut n.owner, n.owner_uuid, o.owner, o.owner_uuid);
            n.tick_count = o.tick_count;
            (n.fluids, n.random_state) = (o.fluids, o.random_state);
        }
        (SpecialData::EndCrystal(n), SpecialData::EndCrystal(o)) => {
            (n.time, n.removed) = (o.time, o.removed);
        }
        (SpecialData::DragonFireball(n), SpecialData::DragonFireball(o)) => {
            keep(&mut n.owner, n.owner_uuid, o.owner, o.owner_uuid);
            n.tick_count = o.tick_count;
            (n.fluids, n.random_state) = (o.fluids, o.random_state);
        }
        (SpecialData::ThrownPotion(n), SpecialData::ThrownPotion(o)) => {
            keep(&mut n.owner, n.owner_uuid, o.owner, o.owner_uuid);
            n.tick_count = o.tick_count;
            (n.fluids, n.random_state) = (o.fluids, o.random_state);
        }
        (SpecialData::OminousItemSpawner(n), SpecialData::OminousItemSpawner(o)) => {
            n.tick_count = o.tick_count;
        }
        _ => return,
    }
    *data = new;
}
