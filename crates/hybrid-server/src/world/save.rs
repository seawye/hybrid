//! A world's save (`saveEverything`): the players, the dimension's saved data and the chunks,
//! in full or as a journal cut.

use super::ServerWorld;

impl ServerWorld {
    /// Saves the world like Vanilla (`saveEverything`): the players always, the chunks and the
    /// dimension's saved data unless `skip_chunks` (`/save-off`). `flush` waits until the
    /// chunks are written and committed (shutdown, `/save-all flush`); otherwise a save round
    /// starts that captures them from the remaining time of the next ticks. Without `full`
    /// but with the journal it writes as a journal cut (`Level::save_cut`).
    pub(crate) fn save(&mut self, flush: bool, skip_chunks: bool, full: bool) {
        log::debug!("Saving {} (flush: {flush})", self.dimension);
        self.players.save_all(&self.level);
        if skip_chunks {
            // Like the main world's, with `/save-off` too.
            self.save_values();
        } else {
            self.fire_save();
            let journal = self.frame.global.world.level.writer().journal().is_some();
            self.save_world_with(flush, full || flush || !journal);
        }
    }

    pub(crate) fn fire_save(&self) {
        if let Some(hooks) = self
            .level
            .hooks_for(hybrid_game::hooks::EventKind::WorldSave)
        {
            hooks.event(
                hybrid_game::hooks::HookWorld::of(&self.level),
                &mut hybrid_game::hooks::Event::new(hybrid_game::hooks::EventKind::WorldSave),
            );
        }
    }

    /// Saves the world's own game rules, weather, clocks and difficulty; the main world's are
    /// saved with the server's ([`crate::level::LevelState::save`]).
    fn save_values(&self) {
        let world = &self.frame.global.world;
        if self.id == super::WorldId(0) {
            return;
        }
        world
            .level
            .save_values(self.own_values.as_ref(), &self.data);
        // `/setworldspawn` gives a world of the default world a spawn of its own as well then.
        if self.own_values.is_some()
            && self.extra_spawn.is_none()
            && let Some(at) = self.level.own_spawn.get()
        {
            let spawn = hybrid_storage::level_dat::Spawn {
                dimension: self.dimension.clone(),
                pos: at.pos.map(hybrid_base::math::floor),
                yaw: at.yaw,
                pitch: at.pitch,
            };
            crate::plugins::block_spawn::store_own_spawn(&self.data, world.extra_data, &spawn);
        }
    }

    /// Takes the values of its own the world was opened with ([`Self::save_values`]).
    pub(crate) fn set_own_values(
        &mut self,
        own: Option<hybrid_server_state::world_values::OwnValues>,
    ) {
        self.own_values = own;
    }

    pub(crate) fn save_world(&mut self, flush: bool) {
        self.save_world_with(flush, true);
    }

    fn save_world_with(&mut self, flush: bool, full: bool) {
        self.save_values();
        if let Some(border) = self.level.border.take_dirty() {
            self.data.write(crate::border::SAVED_DATA, border.to_nbt());
        }
        if self.level.structure_refs().take_dirty() {
            self.data.write(
                hybrid_game::level::STRUCTURE_REFS_SAVED_DATA,
                self.level.structure_refs().to_nbt(),
            );
        }
        if self.level.forced.take_dirty() | std::mem::take(&mut self.tickets_dirty) {
            crate::chunk_tickets::save(&self.data, &self.level, &self.saved_tickets());
        }
        if let (Some(extra), Some(spawn)) = (&mut self.extra_spawn, self.level.own_spawn.get())
            && extra.submitted != spawn
        {
            extra.save(
                spawn,
                &self.dimension,
                &self.data,
                &self.frame.global.world.level,
                &self.level.values,
            );
        }
        self.data.save();
        if full {
            self.level.save(flush);
        } else {
            self.level.save_cut(&hybrid_game::level::inline_fork);
        }
    }
}
