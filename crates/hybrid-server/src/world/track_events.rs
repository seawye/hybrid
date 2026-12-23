//! Paper's `PlayerTrackEntityEvent` and `PlayerUntrackEntityEvent` from the tracker's spawns
//! and removals, before they go out.

use hybrid_game::hook_events::{Tracked, track_entity, untrack_entity};
use hybrid_game::hooks::{EventKind, HookWorld};
use hybrid_world::entity::{EntityId, LevelChange};
use hybrid_world::tracking::EntityUpdate;

use super::ServerWorld;

impl ServerWorld {
    /// The plugins' track and untrack events of the tracker update in `entity_updates`, before
    /// it is sent: a removal fires the untrack event per viewer (an entity that left its world
    /// with its last place from the store's change log, so call this before the log is
    /// cleared), a spawn the track event per viewer. A cancelled track takes the viewer out of
    /// the spawn; the tracker counts it as shown, as Paper keeps it in `seenBy`. Nothing runs
    /// while no plugin listens.
    pub(super) fn tracking_events(&mut self) {
        let Some(hooks) = self.level.hooks() else {
            return;
        };
        let (track, untrack) = (
            hooks.wants(EventKind::PlayerTrackEntity),
            hooks.wants(EventKind::PlayerUntrackEntity),
        );
        if !track && !untrack {
            return;
        }
        let hooks = std::sync::Arc::clone(hooks);
        let world = HookWorld::of(&self.level);
        let store = &self.level.entities.store;
        let seen = self.level.entities.seen_by();
        let mut withheld = Vec::new();
        let dead = &mut self.survival.untracked_dead;
        for (index, message) in self.entity_updates.messages().iter().enumerate() {
            let viewers = self.entity_updates.viewers_of(message, seen);
            match message.update {
                EntityUpdate::Spawn {
                    kind,
                    uuid,
                    pos,
                    y_rot,
                    x_rot,
                    ..
                } if track => {
                    let entity = Tracked {
                        uuid,
                        network_id: message.network_id.0,
                        kind,
                        pos,
                        rot: (unpack(y_rot), unpack(x_rot)),
                    };
                    for &viewer in viewers {
                        if let Some(player) = store.get(viewer).map(|p| p.uuid())
                            && !track_entity(&*hooks, world, player, entity)
                        {
                            withheld.push((index, viewer));
                        }
                    }
                }
                EntityUpdate::Remove if untrack => {
                    if let Some(at) = dead.iter().position(|&d| d == message.entity) {
                        // Its trackers got the event at its death.
                        dead.swap_remove(at);
                        continue;
                    }
                    let Some((entity, removed)) =
                        untracked(&self.level.entities, message.entity, message.network_id)
                    else {
                        continue;
                    };
                    for &viewer in viewers {
                        if let Some(player) = store.get(viewer).map(|p| p.uuid()) {
                            untrack_entity(&*hooks, world, player, entity, removed);
                        }
                    }
                }
                _ => {}
            }
        }
        for (index, viewer) in withheld {
            self.entity_updates
                .withhold(index, viewer, self.level.entities.seen_by());
        }
    }
}

/// The entity a removal of the tracker is about: the one in the store, else the one that
/// left it (`true`), as the store's change log keeps it.
fn untracked(
    entities: &hybrid_game::entities::Entities,
    id: EntityId,
    network_id: hybrid_world::entity::NetworkId,
) -> Option<(Tracked, bool)> {
    if let Some(e) = entities
        .store
        .get(id)
        .filter(|e| e.network_id() == network_id)
    {
        let rot = e.rot();
        return Some((
            Tracked {
                uuid: e.uuid(),
                network_id: network_id.0,
                kind: e.kind(),
                pos: e.pos(),
                rot: (rot.y_rot, rot.x_rot),
            },
            false,
        ));
    }
    entities
        .store
        .changes()
        .iter()
        .rev()
        .find_map(|change| match change {
            LevelChange::Left(r) if r.id == id => Some((
                Tracked {
                    uuid: r.uuid,
                    network_id: r.network_id.0,
                    kind: r.kind,
                    pos: r.pos,
                    rot: (r.rot.y_rot, r.rot.x_rot),
                },
                true,
            )),
            _ => None,
        })
}

/// Degrees of a rotation the tracker packed into 256 steps.
fn unpack(packed: i8) -> f32 {
    f32::from(packed) * 360.0 / 256.0
}

/// Paper's `PlayerUntrackEntityEvent` of the player `viewer` for each entity it saw (`seen`,
/// their network ids), as `ChunkMap.removeEntity` → `TrackedEntity.removePlayer` fires it when
/// the player leaves the tracking without the tracker (death, respawn).
pub(crate) fn untrack_seen(
    level: &hybrid_game::level::Level,
    viewer: EntityId,
    seen: &[hybrid_world::entity::NetworkId],
) {
    let Some(hooks) = level.hooks_for(EventKind::PlayerUntrackEntity) else {
        return;
    };
    let entities = &level.entities;
    let Some(player) = entities.store.get(viewer).map(|p| p.uuid()) else {
        return;
    };
    let world = HookWorld::of(level);
    let mut wanted: Vec<i32> = seen.iter().map(|n| n.0).collect();
    wanted.sort_unstable();
    for id in entities.store.ids() {
        let Some(network_id) = entities.store.get(id).map(|e| e.network_id()) else {
            continue;
        };
        if wanted.binary_search(&network_id.0).is_ok()
            && let Some((entity, removed)) = untracked(entities, id, network_id)
        {
            untrack_entity(&*hooks, world, player, entity, removed);
        }
    }
}

/// Paper's `PlayerUntrackEntityEvent` of each of `viewers` for `entity`, as
/// `TrackedEntity.broadcastRemoved` fires it when the entity leaves the tracking without the
/// tracker (a player's death); whether it fired.
pub(crate) fn untrack_viewers(
    level: &hybrid_game::level::Level,
    viewers: &[EntityId],
    entity: EntityId,
) -> bool {
    let Some(hooks) = level.hooks_for(EventKind::PlayerUntrackEntity) else {
        return false;
    };
    let entities = &level.entities;
    let Some(network_id) = entities.store.get(entity).map(|e| e.network_id()) else {
        return false;
    };
    let Some((tracked, removed)) = untracked(entities, entity, network_id) else {
        return false;
    };
    let world = HookWorld::of(level);
    for &viewer in viewers {
        if let Some(player) = entities.store.get(viewer).map(|p| p.uuid()) {
            untrack_entity(&*hooks, world, player, tracked, removed);
        }
    }
    true
}
