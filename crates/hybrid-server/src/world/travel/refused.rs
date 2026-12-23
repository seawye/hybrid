//! Entities whose portal has no landing on the other side (`getPortalDestination` is `null`: no
//! exit portal, and none may be built): they stay in their world. Where the target is at hand
//! the landing is known before the entity leaves ([`ServerWorld::send_entity`]); one that left
//! already, because the worlds tick in parallel or the target's chunks were not loaded, goes
//! back to where it was.

use std::sync::{Arc, Mutex, PoisonError};

use super::{EntityTraveller, Route, arrival_area, portal};
use crate::global::Global;
use crate::player_list::Uuid;
use crate::world::{ServerWorld, TickContext, WorldId};

/// The entities on their way back to their world, by UUID: they are in no world and wait in
/// none, only in the queue of their own. Changed only by the way's own guard ([`OnItsWay`]).
#[derive(Debug, Default, Clone)]
pub(crate) struct Returning(Arc<Mutex<Vec<u128>>>);

impl Returning {
    /// Whether the entity `uuid` is on its way back.
    pub(crate) fn contains(&self, uuid: u128) -> bool {
        self.lock().contains(&uuid)
    }

    fn start(&self, uuid: u128) -> OnItsWay {
        self.lock().push(uuid);
        OnItsWay(self.clone(), uuid)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<u128>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Names one entity in [`Returning`] while it lives.
struct OnItsWay(Returning, u128);

impl Drop for OnItsWay {
    fn drop(&mut self) {
        let mut all = self.0.lock();
        if let Some(i) = all.iter().position(|&uuid| uuid == self.1) {
            all.swap_remove(i);
        }
    }
}

impl ServerWorld {
    /// Whether an entity could land in `target` by `route` right now: that world is at hand and
    /// has the chunks.
    pub(super) fn lands_at_once(
        &self,
        ctx: &TickContext<'_>,
        target: WorldId,
        route: &Route,
    ) -> bool {
        if target == self.id {
            return self.has_area_of(route);
        }
        ctx.others
            .and_then(|others| others.with(target.index(), |w| w.has_area_of(route)))
            .unwrap_or(false)
    }

    fn has_area_of(&self, route: &Route) -> bool {
        let area = match route {
            Route::NetherPortal {
                scaled, to_nether, ..
            } => {
                let approx = self
                    .level
                    .border
                    .clamp_to_bounds(scaled.x, scaled.y, scaled.z);
                Some((approx.chunk(), portal::search_chunk_radius(*to_nether)))
            }
            route => arrival_area(route),
        };
        area.is_none_or(|(center, radius)| self.area_loaded(center, radius))
    }

    /// Sends an entity that found no landing here back to its world. Its journal transit goes
    /// with it, so no save point is made until it is there, and its world is not unloaded
    /// meanwhile ([`Self::may_send_back_to`], then the queued task).
    pub(super) fn send_back(&mut self, global: &Global, traveller: EntityTraveller) {
        let Some(home) = traveller.home else {
            return;
        };
        if home == self.id {
            self.take_back(global, traveller);
            return;
        }
        let uuid = hybrid_game::mob::uuid_of(&traveller.nbt).unwrap_or(0);
        let way = global.returning.start(uuid);
        let sent = self.frame.run_in_world(home, move |world| {
            let global = Arc::clone(&world.frame.global);
            world.take_back(&global, traveller);
            drop(way);
        });
        if !sent {
            log::error!("Entity {uuid:032x} found no way back to its world");
        }
    }

    /// Whether an entity that waits here for its destination would go back to `world`.
    pub(crate) fn may_send_back_to(&self, world: WorldId) -> bool {
        let home = Some(world);
        self.entity_arrivals
            .iter()
            .any(|w| w.traveller.home == home)
    }

    /// The entity is back where it was, as it was, on portal cooldown (Vanilla sets it before
    /// it looks for the destination).
    fn take_back(&mut self, global: &Global, traveller: EntityTraveller) {
        let EntityTraveller {
            _transit,
            nbt,
            cooldown,
            ..
        } = traveller;
        let Some(id) = self.level.load_travelled_entity(nbt) else {
            return;
        };
        self.level.travelled(id);
        hybrid_game::mob::ender_pearl_arrived(&mut self.level.entities, id, |uuid| {
            global.roster.players.contains(Uuid(uuid))
        });
        self.set_portal_cooldown(id, cooldown);
    }
}
