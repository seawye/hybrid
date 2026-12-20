//! The world's side of the level seam ([`hybrid_game::entities::EntityCallbacks`]):
//! `ChunkMap.addEntity` pairs an entity with the players that see it the moment it enters,
//! and the tracker takes over what was sent at its next pairing.

use std::sync::Arc;

use hybrid_data::entity::{ENTITY_TYPES, EntityTypeId, ids};
use hybrid_game::entities::{Entities, EntityCallbacks, Pairing};
use hybrid_game::player::encode_update;
use hybrid_world::entity::{EntityFlags, EntityId};
use hybrid_world::tracking::{EntityTracker, EntityUpdate, Message, Viewer, spawn_of};

use super::ServerWorld;

/// [`EntityCallbacks`] of a world whose tracker pairs at once
/// ([`EntityTracker::pairs_at_once`]): the players an entering entity is shown to by the
/// tracker's rule (`TrackedEntity.updatePlayer`), with its range per type.
pub(super) struct PairAtOnce {
    /// Tracking range in blocks per entity type.
    ranges: Box<[i32]>,
}

impl PairAtOnce {
    /// The callbacks for `tracker`; `None` if it does not pair at once.
    pub(super) fn of(tracker: &dyn EntityTracker) -> Option<Arc<dyn EntityCallbacks>> {
        if !tracker.pairs_at_once() {
            return None;
        }
        let ranges = (0..ENTITY_TYPES.len())
            .map(|i| tracker.range(EntityTypeId(u16::try_from(i).unwrap_or(u16::MAX))))
            .collect();
        Some(Arc::new(PairAtOnce { ranges }))
    }

    /// The players within tracking range of `id` whose chunk view currently holds it.
    fn viewers_of(&self, entities: &Entities, id: EntityId) -> Vec<EntityId> {
        let Some(e) = entities.store.get(id) else {
            return Vec::new();
        };
        let Some(range) = self.ranges.get(usize::from(e.kind().0)).copied() else {
            return Vec::new();
        };
        if range <= 0 {
            return Vec::new();
        }
        let range = f64::from(range);
        let (pos, uuid) = (e.pos(), e.uuid());
        let hidden = e.flags().contains(EntityFlags::HIDDEN_BY_DEFAULT);
        let chunk = hybrid_base::ChunkPos::new(
            hybrid_base::math::floor(pos.x) >> 4,
            hybrid_base::math::floor(pos.z) >> 4,
        );
        let mut viewers = Vec::new();
        entities.store.players_around(pos, range, |viewer| {
            if viewer == id {
                return false;
            }
            let (Some(player), Some(at)) = (
                entities.player(viewer),
                entities.store.get(viewer).map(|p| p.pos()),
            ) else {
                return false;
            };
            // A removed player (dead and gone, or respawning) left the tracking.
            if player.survival.removed {
                return false;
            }
            let (dx, dz) = (at.x - pos.x, at.z - pos.z);
            let view = Viewer {
                entity: viewer,
                view_center: player.chunk_view.center,
                view_distance: player.chunk_view.view_distance,
                sent_radius: 0,
            };
            let chunks = &player.connection.chunks;
            let shown = chunks
                .entity_overrides
                .get(&uuid)
                .copied()
                .unwrap_or(!hidden);
            if shown
                && dx * dx + dz * dz <= range * range
                && view.sees_chunk(chunk)
                && !chunks.is_pending(chunk)
            {
                viewers.push(viewer);
            }
            false
        });
        viewers
    }
}

impl EntityCallbacks for PairAtOnce {
    fn entered(&self, entities: &Entities, id: EntityId) -> Option<Pairing> {
        let e = entities.store.get(id)?;
        // Players pair through their join and respawn.
        if e.kind() == ids::PLAYER {
            return None;
        }
        let viewers = self.viewers_of(entities, id);
        if viewers.is_empty() {
            return None;
        }
        let network_id = e.network_id();
        let spawn = spawn_of(&e);
        let packets = encode_update(&Message::unaddressed(id, network_id, spawn), entities)?;
        let remove = encode_update(
            &Message::unaddressed(id, network_id, EntityUpdate::Remove),
            entities,
        )?
        .into_iter()
        .next()?;
        Some(Pairing {
            viewers,
            spawn,
            packets,
            remove,
        })
    }

    fn viewers(&self, entities: &Entities, id: EntityId) -> Vec<EntityId> {
        self.viewers_of(entities, id)
    }
}

impl ServerWorld {
    /// Before the tracker pairs: what was sent about ghosts (entities paired at entry that
    /// left again) goes out, then their spawns and removals. Returns the entities whose spawn
    /// went out when they entered, for the tracker to adopt; it pairs the others itself from
    /// the change log.
    pub(super) fn take_over_entries(
        &mut self,
        global: &crate::global::Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
    ) -> Vec<(EntityId, Pairing)> {
        if self.level.entities.has_ghosts() {
            // Their tracking effects before their removal.
            self.survival.deliver(&mut self.level, global, frame);
        }
        let pending = self.level.entities.take_pending();
        self.level.entities.send_ghosts();
        pending
            .into_iter()
            .filter_map(|(id, pairing, sent)| sent.then_some((id, pairing)))
            .collect()
    }

    /// Checks (with debug assertions: tests and parity scenarios) that the tracker tracks
    /// exactly the store's entities after it paired: an entity that entered or left by a
    /// path past the change log would show here.
    pub(super) fn check_tracked(&self) {
        if !cfg!(debug_assertions) {
            return;
        }
        let tracker = &*self.survival.tracker;
        let store = &self.level.entities.store;
        let Some(count) = tracker.tracked_count() else {
            return;
        };
        let untracked = store.ids().find(|&id| !tracker.tracks(id));
        debug_assert!(
            untracked.is_none() && count == store.len(),
            "tracker out of step with the entity store: {count} tracked, {} in the store, \
             untracked {untracked:?}",
            store.len(),
        );
    }
}
