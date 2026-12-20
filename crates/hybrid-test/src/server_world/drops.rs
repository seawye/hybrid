//! The items the setup of a snapshot's world drops, discarded like the recorder does
//! (`ParityHooks.collectUnseeded`): leaf litter that cannot stay in a chunk the snapshot lacks
//! pops while the world settles, with unique entity seeds and a level random the scenario has
//! not seeded yet, so their motion and position cannot match Vanilla's.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

use hybrid_data::entity::ids;
use hybrid_game::seeds::ParitySeeds;
use hybrid_server::{Server, WorldId};
use hybrid_world::entity::EntityId;

use crate::scenario::WorldSpec;

/// `seeds`, collecting what the setup of `spec`'s snapshot world with its entities creates.
pub(super) fn collecting(
    spec: &WorldSpec,
    seeds: Arc<Mutex<ParitySeeds>>,
) -> Arc<Mutex<ParitySeeds>> {
    if spec.snapshot.is_some() && spec.snapshot_entities {
        seeds
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .collect_unseeded();
    }
    seeds
}

/// Discards the items created with a unique seed since [`collecting`] from `worlds`, after the
/// settle; the collection stops.
pub(super) fn discard(server: &mut Server, worlds: &[WorldId]) {
    let Some(&first) = worlds.first() else {
        return;
    };
    let level = server.world(first).level_mut();
    let dropped: HashSet<u128> = level
        .seeds
        .parity_mut()
        .take_unseeded()
        .into_iter()
        .collect();
    if dropped.is_empty() {
        return;
    }
    for &id in worlds {
        let level = server.world(id).level_mut();
        let store = &level.entities.store;
        let items: Vec<EntityId> = store
            .ids()
            .filter(|&e| {
                store
                    .get(e)
                    .is_some_and(|e| e.kind() == ids::ITEM && dropped.contains(&e.uuid()))
            })
            .collect();
        if items.is_empty() {
            continue;
        }
        for e in items {
            level.entities.despawn(e);
        }
        level.tick_entity_manager();
    }
}
