//! [`EntityTracker::adopt`](super::EntityTracker::adopt): an entity the world paired at once
//! (`ChunkMap.addEntity`) joins the tracker with the viewers that got its spawn.

use super::{
    ChunkTracker, EntityUpdate, SeenBy, SlotSet, SyncState, Tracked, TrackerInput, TrackerOutput,
    forget, index, viewer_of,
};
use crate::entity::{EntityFlags, EntityId};

impl ChunkTracker {
    /// Tracks `id` as seen by `seen_by`, starting from what `spawn` sent; the next
    /// [`super::EntityTracker::pair_changes`] re-checks its viewers like a new entity's. A
    /// player in `seen_by` that is no viewer of the tracker gets `Remove` at once, so no
    /// client keeps an entity the tracker does not know it has.
    pub(super) fn adopt_entity(
        &mut self,
        input: &TrackerInput<'_>,
        seen: &mut SeenBy,
        (id, seen_by, spawn): (EntityId, &[EntityId], &EntityUpdate),
        out: &mut TrackerOutput,
    ) {
        let EntityUpdate::Spawn {
            pos,
            velocity,
            y_rot,
            x_rot,
            y_head_rot,
            ..
        } = *spawn
        else {
            return;
        };
        let Some(row) = input.entities.row(id) else {
            return;
        };
        let core = input.entities.columns();
        let i = index(id);
        if self.tracked.len() <= i as usize {
            self.tracked.resize_with(i as usize + 1, || None);
        }
        if self.tracked[i as usize]
            .as_ref()
            .is_some_and(|t| t.id == id)
        {
            return;
        }
        if let Some(stale) = self.tracked[i as usize].take() {
            // An entity that left without a removal record: forget it like a removed one.
            forget(
                &stale,
                &mut self.entity_map,
                &mut self.by_chunk,
                &self.viewer_slot,
                &mut self.viewers,
                self.crowd.as_deref_mut(),
                seen,
                out,
            );
        }
        let section = core.section[row];
        let chunk = section.chunk();
        self.by_chunk.entry(chunk.as_long()).or_default().push(i);
        self.entity_map.insert(core.network_id[row].0, i);
        let mut entry = Tracked {
            id,
            row: u32::try_from(row).unwrap_or(u32::MAX),
            stamp: self.stamp,
            network_id: core.network_id[row],
            kind: core.kind[row],
            section: Some(section),
            chunk: Some(chunk),
            seen_slots: SlotSet::default(),
            sync: SyncState {
                base: pos,
                movement: velocity,
                y_rot,
                x_rot,
                y_head_rot,
                was_on_ground: core.flags[row].contains(EntityFlags::ON_GROUND),
                ..SyncState::new(core, row)
            },
        };
        seen.start(id, seen_by.len());
        let mut strangers = Vec::new();
        for &viewer in seen_by {
            let state = viewer_of(&self.viewer_slot, &self.viewers, viewer)
                .and_then(|slot| Some((slot, self.viewers.get_mut(slot as usize)?.as_mut()?)));
            let Some((slot, state)) = state else {
                strangers.push(viewer);
                continue;
            };
            if entry.seen_slots.contains(slot) {
                continue;
            }
            state.viewing.insert(i);
            entry.seen_slots.insert(slot);
            if let Some(list) = seen.list_mut(id) {
                list.push(viewer);
            }
            if let Some(crowd) = self.crowd.as_deref_mut() {
                crowd.pair_changed(i, slot, entry.kind, true);
            }
        }
        if !strangers.is_empty() {
            let span = out.push_viewers(strangers);
            out.push(id, entry.network_id, EntityUpdate::Remove, span);
        }
        self.tracked[i as usize] = Some(entry);
        self.adopted.push(i);
    }
}
