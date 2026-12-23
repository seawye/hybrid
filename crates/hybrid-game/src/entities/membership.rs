//! The seam where an entity enters or leaves the level (Vanilla's `ServerLevel.EntityCallbacks`
//! `onTrackingStart` / `onTrackingEnd`), run by every spawn ([`Entities::spawn_with`]) and
//! every removal ([`Entities::despawn`] and the like).
//!
//! What it does on entry:
//! - The entity's dynamic game event listeners (wardens, allays) register at once, so it
//!   hears the events of its own spawn ([`Entities::take_entered_listeners`]).
//! - `ChunkMap.addEntity` pairs it with the players that see it at once. The tracker pairs
//!   at fixed points of the tick, so the world's [`EntityCallbacks`] work out those players
//!   and the spawn packets right away (the state at entry, like Vanilla's). They go out the
//!   moment something is sent about the entity to its trackers before the tracker paired it
//!   ([`Entities::pair_now`]), or when it leaves before that: the world then sends its spawn
//!   and removal with its next delivery ([`Entities::send_ghosts`]). The tracker takes over
//!   what was sent ([`Entities::take_pending`]); what was not sent it pairs itself from the
//!   entity's state then.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hybrid_protocol::SharedPacket;
use hybrid_world::entity::{EntityFlags, EntityId, EntityStore};
use hybrid_world::tracking::SeenBy;

use super::{Entities, KindData};
use crate::level::game_event::Listener;
use crate::state::PlayerData;

pub(crate) use crate::state::entities::membership::Membership;
use crate::state::entities::membership::Pending;
pub use crate::state::entities::membership::{EntityCallbacks, Pairing};

impl std::fmt::Debug for Membership {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Membership")
            .field("callbacks", &self.callbacks.is_some())
            .field("pending", &self.pending.len())
            .field("ghosts", &self.ghosts.len())
            .field("paused", &self.paused)
            .field("listeners", &self.listeners.len())
            .field("plugin_denied", &self.plugin_denied)
            .finish()
    }
}

impl Entities {
    /// Installs the world's [`EntityCallbacks`] (`None`: entities pair at the tracker's next
    /// pairing only).
    pub fn set_entity_callbacks(&mut self, callbacks: Option<Arc<dyn EntityCallbacks>>) {
        self.membership.callbacks = callbacks;
        if self.membership.callbacks.is_none() {
            self.membership.pending.clear();
        }
    }

    /// Pauses the pairing at entry (`true`) while the entity phase walks: the effects a unit
    /// of the walk queues (sounds, particles) reach the players at the unit's end, and a spawn
    /// sent at entry would overtake them, so what the walk adds pairs at the tracker's next
    /// pairing. Listeners still register at entry.
    pub fn pause_pairing(&mut self, paused: bool) {
        self.membership.paused = paused;
    }

    /// `onTrackingStart` of the entity `id` that just entered.
    pub(super) fn entered(&mut self, id: EntityId) {
        let Some(pos) = self.store.get(id).map(|e| e.pos()) else {
            return;
        };
        if let Some(m) = self.mob_mut(id) {
            match m.kind {
                crate::mob::Kind::Warden => {
                    let moved = crate::mob::boss::warden::move_listener(m, id, pos);
                    self.membership.listeners.extend(moved);
                }
                crate::mob::Kind::Allay => {
                    let moved = crate::mob::fam::mount::allay::move_listeners(m, id, pos);
                    self.membership
                        .listeners
                        .extend(moved.into_iter().flatten());
                }
                _ => {}
            }
        }
        let Some(callbacks) = self.membership.callbacks.clone() else {
            return;
        };
        if self.membership.paused {
            return;
        }
        if let Some(pairing) = callbacks.entered(self, id) {
            self.membership.pending.insert(
                id,
                Pending {
                    pairing,
                    sent: AtomicBool::new(false),
                },
            );
        }
    }

    /// `addFreshEntity` of `id`, built and kept by the spawn event with `reason`: Paper's
    /// spawn record, and the pairing at once (`ChunkMap.addEntity`) with its state now, sent
    /// unless a player it pairs with is out of reach (in its own tick).
    pub(crate) fn added_fresh(&mut self, id: EntityId, reason: u32) {
        self.record_spawn(id, reason);
        self.pair_added(id);
    }

    /// The pairing at once of `id`, just added ([`Self::added_fresh`]).
    pub(crate) fn pair_added(&mut self, id: EntityId) {
        let Some(callbacks) = self.membership.callbacks.clone() else {
            return;
        };
        if self.membership.paused {
            return;
        }
        if self
            .membership
            .pending
            .get(&id)
            .is_some_and(|p| p.sent.load(Ordering::Relaxed))
        {
            return;
        }
        match callbacks.entered(self, id) {
            Some(pairing) => {
                self.membership.pending.insert(
                    id,
                    Pending {
                        pairing,
                        sent: AtomicBool::new(false),
                    },
                );
                self.pair_now(id);
            }
            None => {
                self.membership.pending.remove(&id);
            }
        }
    }

    /// `onTrackingEnd` of the entity `id` about to leave: paired at entry but not taken over
    /// by the tracker, it becomes a ghost ([`Entities::send_ghosts`]). `sent_ever` is false for a spawn a plugin
    /// cancelled: nobody ever gets it.
    pub(super) fn leaving(&mut self, id: EntityId, sent_ever: bool) {
        if self.membership.pending.is_empty() {
            return;
        }
        let Some(pending) = self.membership.pending.remove(&id) else {
            return;
        };
        if sent_ever {
            self.membership.ghosts.push((id, pending));
        }
    }

    /// The players paired at entry with `id`, an entity the tracker has not taken over yet,
    /// after sending them its spawn packets if they do not have them: a packet to its
    /// trackers goes to them (`sendToTrackingPlayers` right after `addEntity`). `None` for
    /// other entities.
    pub fn pair_now(&self, id: EntityId) -> Option<&[EntityId]> {
        if self.membership.pending.is_empty() && self.membership.ghosts.is_empty() {
            return None;
        }
        let ghost = || {
            let ghosts = &self.membership.ghosts;
            ghosts
                .iter()
                .find(|(ghost, _)| *ghost == id)
                .map(|(_, p)| p)
        };
        let pending = self.membership.pending.get(&id).or_else(ghost)?;
        self.send_spawn(id, pending)
            .then_some(pending.pairing.viewers.as_slice())
    }

    /// The players `id` is shown to now (`ServerEntity.seenBy`), without sending anything:
    /// those of the tracker's last update for an entity it tracks, else those it was paired
    /// with at entry ([`Entities::pair_now`]), else none.
    pub fn viewers(&self, id: EntityId) -> &[EntityId] {
        if self.seen_by.tracks(id) {
            return self.seen_by.get(id);
        }
        if self.membership.pending.is_empty() && self.membership.ghosts.is_empty() {
            return &[];
        }
        let ghosts = &self.membership.ghosts;
        self.membership
            .pending
            .get(&id)
            .or_else(|| ghosts.iter().find(|(g, _)| *g == id).map(|(_, p)| p))
            .map_or(&[], |p| p.pairing.viewers.as_slice())
    }

    /// Whether the player `viewer` may see `entity`, both in this world (`Player.canSee`;
    /// [`hybrid_world::tracking::may_see`]). Two flag checks while no plugin hides anything.
    pub fn may_see(&self, viewer: EntityId, entity: EntityId) -> bool {
        let Some(e) = self.store.get(entity) else {
            return true;
        };
        let told = (self.player(viewer)).and_then(|p| p.connection.presence.told(e.uuid()));
        viewer == entity
            || hybrid_world::tracking::may_see(
                told,
                e.flags().contains(EntityFlags::HIDDEN_BY_DEFAULT),
            )
    }

    /// Takes `viewer` off the players paired at entry with `id`; its network id when that
    /// player already has the spawn, for the removal the caller sends.
    pub fn unpair_at_entry(
        &mut self,
        id: EntityId,
        viewer: EntityId,
    ) -> Option<hybrid_world::entity::NetworkId> {
        let pending = self.membership.pending.get_mut(&id)?;
        let at = pending.pairing.viewers.iter().position(|&v| v == viewer)?;
        pending.pairing.viewers.remove(at);
        let sent = pending.sent.load(Ordering::Relaxed);
        self.store.get(id).filter(|_| sent).map(|e| e.network_id())
    }

    /// The players each tracked entity is shown to (`seenBy` of the tracker's last update).
    #[inline]
    pub fn seen_by(&self) -> &SeenBy {
        &self.seen_by
    }

    /// What the world's entity tracker reads of the entities, and their `seenBy`, which only
    /// it changes.
    pub fn tracking_parts(&mut self) -> (TrackerView<'_>, &mut SeenBy) {
        let view = TrackerView {
            store: &self.store,
            kinds: &self.kinds,
        };
        (view, &mut self.seen_by)
    }

    /// Sends the spawn packets of `pending` to its viewers unless they have them; whether
    /// they have them. Nothing goes out while one of them is out of reach (its data lent to
    /// its own tick): all of them get it, or the tracker pairs it later.
    fn send_spawn(&self, id: EntityId, pending: &Pending) -> bool {
        if pending.sent.load(Ordering::Relaxed) {
            return true;
        }
        let viewers = &pending.pairing.viewers;
        if viewers.iter().any(|&v| self.player(v).is_none()) {
            return false;
        }
        if !pending.sent.swap(true, Ordering::Relaxed) {
            self.send_spawn_packets(id, &pending.pairing);
        }
        true
    }

    /// Sends the spawn packets of `pairing` to its viewers but to those whose
    /// `PlayerTrackEntityEvent` a plugin cancelled; the tracker still counts them as viewers,
    /// as Paper keeps them in `seenBy`.
    fn send_spawn_packets(&self, id: EntityId, pairing: &Pairing) {
        let hooks = self.hooks_for(crate::hooks::EventKind::PlayerTrackEntity);
        let entity = hooks
            .as_ref()
            .and_then(|_| tracked_of(&pairing.spawn, self.network_id_of(id)));
        let (Some(hooks), Some(entity)) = (hooks, entity) else {
            self.send_to(&pairing.viewers, &pairing.packets);
            return;
        };
        let world = crate::hooks::HookWorld {
            entities: Some(self),
            ..crate::hooks::HookWorld::default()
        };
        for &viewer in &pairing.viewers {
            let shown = self
                .store
                .get(viewer)
                .is_none_or(|p| crate::hook_events::track_entity(&*hooks, world, p.uuid(), entity));
            if shown {
                self.send_to(std::slice::from_ref(&viewer), &pairing.packets);
            }
        }
    }

    /// Paper's `PlayerUntrackEntityEvent` of the viewers of a ghost `id` (an entity paired at
    /// entry that left before the tracker took it over), with its last place from the store's
    /// change log.
    fn untrack_ghost(&self, id: EntityId, pairing: &Pairing) {
        let Some(hooks) = self.hooks_for(crate::hooks::EventKind::PlayerUntrackEntity) else {
            return;
        };
        let left = self.left(id);
        let Some(mut entity) = tracked_of(&pairing.spawn, self.network_id_of(id)) else {
            return;
        };
        if let Some(r) = left {
            entity.pos = r.pos;
            entity.rot = (r.rot.y_rot, r.rot.x_rot);
        }
        let world = crate::hooks::HookWorld {
            entities: Some(self),
            ..crate::hooks::HookWorld::default()
        };
        for &viewer in &pairing.viewers {
            if let Some(player) = self.store.get(viewer) {
                crate::hook_events::untrack_entity(&*hooks, world, player.uuid(), entity, true);
            }
        }
    }

    /// The network id of `id`, in the store or left it this step ([`Self::left`]).
    fn network_id_of(&self, id: EntityId) -> i32 {
        self.store
            .get(id)
            .map(|e| e.network_id().0)
            .or_else(|| self.left(id).map(|r| r.network_id.0))
            .unwrap_or(0)
    }

    /// The removal of `id` in the store's change log, when it left the store this step.
    fn left(&self, id: EntityId) -> Option<&hybrid_world::entity::Removed> {
        self.store.changes().iter().rev().find_map(|c| match c {
            hybrid_world::entity::LevelChange::Left(r) if r.id == id => Some(r),
            _ => None,
        })
    }

    /// Whether `id` was paired at entry and the tracker has not taken it over yet (it is
    /// pending, or left as a ghost): [`Entities::pair_now`] knows its viewers.
    #[inline]
    pub fn paired_at_entry(&self, id: EntityId) -> bool {
        (!self.membership.pending.is_empty() && self.membership.pending.contains_key(&id))
            || self.is_ghost(id)
    }

    /// Whether entities paired at entry left before the tracker took them over.
    #[inline]
    pub fn has_ghosts(&self) -> bool {
        !self.membership.ghosts.is_empty()
    }

    /// Whether `id` left as a ghost that has not gone out yet ([`Entities::send_ghosts`]).
    pub fn is_ghost(&self, id: EntityId) -> bool {
        self.membership.ghosts.iter().any(|(ghost, _)| *ghost == id)
    }

    /// Sends the ghosts' spawns (where not sent yet) and removals and forgets them: they
    /// entered and left between two pairings of the tracker. The world calls it after it
    /// delivered what was sent about them ([`Entities::pair_now`]), and before the tracker
    /// pairs.
    pub fn send_ghosts(&mut self) {
        if self.membership.ghosts.is_empty() {
            return;
        }
        let ghosts = std::mem::take(&mut self.membership.ghosts);
        for (id, ghost) in &ghosts {
            // Players that left meanwhile get neither.
            if !ghost.sent.swap(true, Ordering::Relaxed) {
                self.send_spawn_packets(*id, &ghost.pairing);
            }
            let pairing = &ghost.pairing;
            self.untrack_ghost(*id, pairing);
            self.send_to(&pairing.viewers, std::slice::from_ref(&pairing.remove));
        }
    }

    /// The entities paired at entry that the tracker takes over now, with whether their
    /// viewers got the spawn: those that did are adopted with these viewers, the others the
    /// tracker pairs from their current state. Entities that left meanwhile without
    /// [`Entities::leaving`] become ghosts.
    pub fn take_pending(&mut self) -> Vec<(EntityId, Pairing, bool)> {
        if self.membership.pending.is_empty() {
            return Vec::new();
        }
        let pending = std::mem::take(&mut self.membership.pending);
        let mut out = Vec::with_capacity(self.membership.pending.len());
        for (id, pending) in pending {
            if self.store.contains(id) {
                out.push((id, pending.pairing, pending.sent.into_inner()));
            } else {
                self.membership.ghosts.push((id, pending));
            }
        }
        out
    }

    /// The game event listener registrations of the entities that entered since the last
    /// call (the level applies them before any game event goes out).
    pub fn take_entered_listeners(&mut self) -> Vec<(Option<Listener>, Listener)> {
        std::mem::take(&mut self.membership.listeners)
    }

    /// Whether listener registrations wait ([`Entities::take_entered_listeners`]).
    #[inline]
    pub fn has_entered_listeners(&self) -> bool {
        !self.membership.listeners.is_empty()
    }

    /// Sends `packets` to the players `viewers` that are still here.
    fn send_to(&self, viewers: &[EntityId], packets: &[Arc<SharedPacket>]) {
        for &viewer in viewers {
            if let Some(player) = self.player(viewer) {
                for packet in packets {
                    player.connection.sink.send_shared(packet);
                }
            }
        }
    }
}

/// The entity of a spawn update with its network id, for the track events.
fn tracked_of(
    spawn: &hybrid_world::tracking::EntityUpdate,
    network_id: i32,
) -> Option<crate::hook_events::Tracked> {
    let hybrid_world::tracking::EntityUpdate::Spawn {
        kind,
        uuid,
        pos,
        y_rot,
        x_rot,
        ..
    } = *spawn
    else {
        return None;
    };
    let unpack = |packed: i8| f32::from(packed) * 360.0 / 256.0;
    Some(crate::hook_events::Tracked {
        uuid,
        network_id,
        kind,
        pos,
        rot: (unpack(y_rot), unpack(x_rot)),
    })
}

/// What the world's entity tracker reads of the entities while it changes their `seenBy`
/// ([`Entities::tracking_parts`]): the store and the players.
#[derive(Clone, Copy, Debug)]
pub struct TrackerView<'a> {
    /// The core store.
    pub store: &'a EntityStore,
    kinds: &'a KindData,
}

impl<'a> TrackerView<'a> {
    /// The player data of an entity, `None` if it is no (live) player ([`Entities::player`]).
    #[inline]
    pub fn player(self, id: EntityId) -> Option<&'a PlayerData> {
        super::player_in(self.store, self.kinds, id)
    }
}
