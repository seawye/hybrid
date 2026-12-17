//! Persistence operations while the global owner holds every world between ticks.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, PoisonError};

use hybrid_abi::{Status, WorldHandle, status};
use hybrid_base::hash::FxHashMap;

use super::{LentWorlds, WorldId, Worlds};
use crate::server::{Route, Routes};

/// Detach the route without holding the routing lock over callbacks or I/O.
/// Unwinding or refusing the unload restores it.
struct Closing {
    routes: Routes,
    id: WorldId,
    route: Option<Arc<Route>>,
}

impl Closing {
    fn begin(routes: &Routes, id: WorldId) -> Result<Self, Status> {
        let mut slots = routes.write().unwrap_or_else(PoisonError::into_inner);
        let slot = slots.get_mut(id.index()).ok_or(status::NOT_FOUND)?;
        if slot.as_ref().is_none_or(|r| Arc::strong_count(r) != 1) {
            return Err(status::DENIED);
        }
        Ok(Self {
            routes: Arc::clone(routes),
            id,
            route: slot.take(),
        })
    }
}

impl Drop for Closing {
    fn drop(&mut self) {
        if let Some(route) = self.route.take() {
            let mut slots = self.routes.write().unwrap_or_else(PoisonError::into_inner);
            if let Some(slot) = slots.get_mut(self.id.index()) {
                *slot = Some(route);
            }
        }
    }
}

impl LentWorlds<'_> {
    fn current(&mut self, handle: WorldHandle) -> Result<WorldId, Status> {
        let id = WorldId(u16::try_from(handle.index).map_err(|_| status::NOT_FOUND)?);
        let dims = &self.global.world.dimensions;
        if !self.lent_all
            || !dims.is_loaded(id)
            || dims.generation(id) != Some(handle.generation)
            || self.world(id.index()).is_none()
        {
            return Err(status::NOT_FOUND);
        }
        Ok(id)
    }

    fn removable(&mut self, handle: WorldHandle, saving: bool) -> Result<WorldId, Status> {
        let id = self.current(handle)?;
        if self.global.world.dimensions.folder(id).is_none()
            || self.server.backup_running()
            || self.server.frame.operator.pregen.of(id).is_some()
            || self
                .server
                .remote_menus
                .iter()
                .any(|m| m.home.index == handle.index || m.target.index == handle.index)
            || self
                .global
                .roster
                .players
                .presences()
                .iter()
                .any(|(_, w, _)| *w == id)
            || (!saving && self.global.world.level.level_writes.pending())
        {
            return Err(status::DENIED);
        }
        let world = self.world(id.index()).ok_or(status::NOT_FOUND)?;
        if world.occupied()
            || (!saving
                && (world.data.writes.pending() || world.level().chunks.outstanding_writes()))
        {
            return Err(status::DENIED);
        }
        Ok(id)
    }

    pub(super) fn save_checked(
        &mut self,
        handle: WorldHandle,
        flush: bool,
        unloading: bool,
    ) -> Result<(), Status> {
        let id = self.current(handle)?;
        self.world(id.index()).ok_or(status::NOT_FOUND)?.fire_save();
        if unloading {
            self.removable(handle, true)?;
        } else {
            self.current(handle)?;
        }
        let global = Arc::clone(&self.global);
        let level = &global.world.level;
        let world = self.world(id.index()).ok_or(status::NOT_FOUND)?;
        let data_errors = world.data.writes.failures();
        let level_errors = level.level_writes.failures();
        let result = catch_unwind(AssertUnwindSafe(|| {
            world.save_world(flush);
            level.save_level_dat();
        }));
        let mut ok = result.is_ok();
        if flush {
            ok &= level.writer().barrier();
            ok &= !world.data.writes.pending() && !level.level_writes.pending();
            if let Some(round) = world.level().chunks.unconfirmed_commit() {
                log::error!("Unconfirmed chunk commit {round} in {}", world.dimension());
                ok = false;
            }
        }
        if !ok
            || data_errors != world.data.writes.failures()
            || level_errors != level.level_writes.failures()
        {
            log::error!(
                "Partial save of {} (chunks, saved data or level.dat); retained writes will retry",
                world.dimension()
            );
            return Err(status::ERROR);
        }
        Ok(())
    }

    pub(super) fn unload_checked(&mut self, handle: WorldHandle, save: bool) -> Result<(), Status> {
        let id = self.removable(handle, save)?;
        let _queue = self.global.plugin.plugins.close_world_queue(handle.index)?;
        let mut closing = Closing::begin(&self.server.routes, id)?;
        let dims = &self.global.world.dimensions;
        let key = dims.name_or_overworld(id).to_owned();
        let name = dims.folder(id).ok_or(status::DENIED)?.to_owned();
        let mut ev = hybrid_game::hooks::Event {
            key: key.clone(),
            text: name.clone(),
            flags: u32::from(save),
            ..hybrid_game::hooks::Event::new(hybrid_game::hooks::EventKind::WorldUnload)
        };
        crate::plugins::hooks_of_world(&self.global, id).event(&mut ev);
        if ev.cancelled {
            return Err(status::DENIED);
        }
        self.removable(handle, save)?;
        if save {
            self.save_checked(handle, true, true)?;
            self.removable(handle, false)?;
        }
        let (world, thread) = match &mut self.server.worlds {
            Worlds::Sequential(worlds) => {
                let world = worlds
                    .get_mut(id.index())
                    .and_then(Option::take)
                    .ok_or(status::NOT_FOUND)?;
                (Box::new(world), None)
            }
            Worlds::Parallel(threads) => {
                let slot = threads
                    .get_mut(id.index())
                    .filter(|s| s.is_some())
                    .ok_or(status::NOT_FOUND)?;
                let mut lent = self
                    .lent
                    .get_mut(id.index())
                    .and_then(Option::take)
                    .ok_or(status::NOT_FOUND)?;
                let world = lent.world.take().ok_or(status::NOT_FOUND)?;
                drop(lent);
                (world, slot.take())
            }
        };
        closing.route = None;
        self.global.world.dimensions.set_loaded(id, false);
        let cleaned = catch_unwind(AssertUnwindSafe(|| {
            let joined = thread.is_none_or(|t| t.handle.join().is_ok());
            drop(world);
            self.server
                .factory
                .extra_gens
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&key);
            self.server
                .factory
                .terrains
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&key);
            joined
        }));
        if matches!(cleaned, Ok(true)) {
            self.server.extra_locks.remove(&id);
            log::info!("Unloaded world {name} ({key})");
        } else {
            log::error!("World {name} unloaded but cleanup failed, keeping the folder locked");
        }
        Ok(())
    }

    pub(super) fn save_sessions(&mut self) -> Result<(), Status> {
        if !self.lent_all {
            return Err(status::WRONG_OWNER);
        }
        let global = Arc::clone(&self.global);
        let mut online = FxHashMap::default();
        for (uuid, world, session) in global.roster.players.presences() {
            if !self.server.player_store.writable(uuid.0)
                || online.insert(uuid.0, (world, session)).is_some()
            {
                return Err(status::DENIED);
            }
        }
        // No callbacks or ticks can move a player between this pass and the writes.
        for id in global.world.dimensions.worlds() {
            let world = self.world(id.index()).ok_or(status::WRONG_OWNER)?;
            let entities = &world.level().entities;
            for (entity, player) in entities.all_players() {
                let uuid = entities.store.get(entity).ok_or(status::NOT_FOUND)?.uuid();
                let (owner, session) = online.remove(&uuid).ok_or(status::DENIED)?;
                if owner != id
                    || !Arc::ptr_eq(&session, &player.connection.presence)
                    || player.connection.sink.is_closed()
                {
                    return Err(status::DENIED);
                }
            }
        }
        if !online.is_empty() {
            return Err(status::DENIED);
        }
        let mut ok = true;
        for id in global.world.dimensions.worlds() {
            let world = self.world(id.index()).ok_or(status::WRONG_OWNER)?;
            ok &= world.players.save_all_now(world.level(), &global);
        }
        ok.then_some(()).ok_or(status::ERROR)
    }
}
