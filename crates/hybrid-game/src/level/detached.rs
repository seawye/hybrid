//! Entities made, given their start values and saved in an [`Entities`] of their own, without a
//! level: spawn eggs of any type and the mobs of chunks being generated.

use hybrid_nbt::Compound;
use hybrid_world::entity::{EntityId, NetworkIds};

use super::entity_storage::load_one;
use crate::actions::{Game, MobKinds, MobNbt};
use crate::state::Entities;
use crate::state::entities::PERSISTENT_DATA;

/// What the kinds' own data does not hold of a saved entity.
pub(super) fn save_common(ents: &Entities, id: EntityId, nbt: &mut Compound) {
    crate::entity_nbt::save_base(ents, id, nbt);
    match ents.tags_nbt(id) {
        Some(tags) => nbt.insert("Tags", tags),
        None => {
            nbt.remove("Tags");
        }
    }
    match ents.persistent_data(id) {
        Some(data) => nbt.insert(PERSISTENT_DATA, data.clone()),
        None => {
            nbt.remove(PERSISTENT_DATA);
        }
    }
    if let Some(foreign) = ents.foreign_data(id) {
        nbt.insert_all(foreign);
    }
    ents.save_spawn_info(id, nbt);
}

/// `Entity.save` of a mob in `ents` that is in no level ([`load_detached`]), without its
/// passengers.
pub(crate) fn save_detached_mob(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &Entities,
    id: EntityId,
) -> Option<Compound> {
    let mut nbt = Game::save_mob(data, &ents.store.get(id)?, ents.mob(id)?);
    save_common(ents, id, &mut nbt);
    Some(nbt)
}

/// Runs `finalize` (`finalizeSpawn`) on a mob made from saved data. A `random_spawn_bonus` it
/// was saved with stays as it is.
pub(crate) fn finalize_loaded<R>(
    ents: &mut Entities,
    id: EntityId,
    finalize: impl FnOnce(&mut crate::state::MobData) -> R,
) -> Option<R> {
    let mut mob = ents.mob(id)?.clone();
    let before = mob.spawn_bonus;
    let kept = ents.extra(id).map_or(0.0, |x| x.attributes.spawn_bonus());
    if kept != 0.0 {
        mob.spawn_bonus = kept;
    }
    let result = finalize(&mut mob);
    if kept != 0.0 {
        mob.spawn_bonus = before;
    }
    let dims = Game::mob_dimensions(&mob);
    if let Some(m) = ents.mob_mut(id) {
        *m = mob;
    }
    if let Some(mut e) = ents.store.get_mut(id) {
        e.set_dims(dims);
    }
    Some(result)
}

/// `EntityType.create` + `Entity.load` of a new entity from `nbt` (without passengers) straight
/// into `ents`, for callers that hold the entities without their level (spawn eggs of any
/// type). Its constructor takes the next entity seed. `None` when the kind is not modelled or
/// the data makes no entity.
pub fn load_detached(
    seeds: &crate::seeds::Seeds,
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    network_ids: &NetworkIds,
    nbt: Compound,
) -> Option<EntityId> {
    let seed = crate::seeds::new_entity_seed(seeds);
    load_one(
        seeds,
        data,
        ents,
        network_ids,
        nbt,
        seed,
        Some(seed),
        &mut None,
    )
    .flatten()
}
