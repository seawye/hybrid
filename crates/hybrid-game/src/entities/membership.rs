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
use hybrid_world::entity::EntityId;

use super::Entities;
use crate::level::game_event::Listener;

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

    pub(crate) fn pairing_paused(&self) -> bool {
        self.membership.paused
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
                // A plugin can still set visibility and metadata in this tick. Let
                // the tracker batch the final display with its other updates. Keep
                // the pending entry so effects can force an ordered spawn first.
                if reason != crate::hooks::codes::spawn_reason::PLUGIN
                    || !self.store.get(id).is_some_and(|e| {
                        use hybrid_data::entity::ids;
                        matches!(
                            e.kind(),
                            ids::BLOCK_DISPLAY | ids::ITEM_DISPLAY | ids::TEXT_DISPLAY
                        )
                    })
                {
                    self.pair_now(id);
                }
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
        self.send_spawn(pending)
            .then_some(pending.pairing.viewers.as_slice())
    }

    /// Sends the spawn packets of `pending` to its viewers unless they have them; whether
    /// they have them. Nothing goes out while one of them is out of reach (its data lent to
    /// its own tick): all of them get it, or the tracker pairs it later.
    fn send_spawn(&self, pending: &Pending) -> bool {
        if pending.sent.load(Ordering::Relaxed) {
            return true;
        }
        let viewers = &pending.pairing.viewers;
        if viewers.iter().any(|&v| self.player(v).is_none()) {
            return false;
        }
        if !pending.sent.swap(true, Ordering::Relaxed) {
            self.send_to(viewers, &pending.pairing.packets);
        }
        true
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
        for (_, ghost) in &ghosts {
            // Players that left meanwhile get neither.
            if !ghost.sent.swap(true, Ordering::Relaxed) {
                self.send_to(&ghost.pairing.viewers, &ghost.pairing.packets);
            }
            let pairing = &ghost.pairing;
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
        let mut out = Vec::with_capacity(pending.len());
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
