//! Chunk tickets, simulation tickets and the level changes they cause.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "view and simulation distances are clamped to 2..32, chunk levels fit u8"
)]

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

#[derive(Clone, Copy)]
pub(super) enum Source {
    Player,
    Pregen,
    Other,
}

impl Chunks {
    /// Adds a ticket: chunks within `33 - level` of `pos` become full, one ring further at
    /// least lit; what is missing is generated (forced chunks: level 31, Vanilla's `ChunkLevel.byStatus(ENTITY_TICKING)`).
    pub fn add_ticket(&mut self, pos: ChunkPos, level: u8) -> TicketId {
        self.add_shaped_ticket(pos, level, TicketShape::Square, Source::Other)
    }

    /// Adds a player's load ticket at `pos`: Vanilla's `PLAYER_LOADING` ticket at
    /// [`Chunks::player_ticket_level`], in the shape of [`ChunkSettings::player_area`].
    pub fn add_player_ticket(&mut self, pos: ChunkPos) -> TicketId {
        self.add_shaped_ticket(
            pos,
            self.player_ticket_level(),
            self.player_shape.clone(),
            Source::Player,
        )
    }

    /// Adds the load ticket ahead of a fast player (the circle shape's lead): the chunks the
    /// client will see there, without the simulation distance's square, since no simulation
    /// ticket follows it.
    pub fn add_lead_ticket(&mut self, pos: ChunkPos) -> TicketId {
        let level = match &self.lead_shape {
            TicketShape::Square => self.player_ticket_level(),
            TicketShape::Area(area) => area.full_level(),
        };
        self.add_shaped_ticket(pos, level, self.lead_shape.clone(), Source::Player)
    }

    fn add_shaped_ticket(
        &mut self,
        pos: ChunkPos,
        level: u8,
        shape: TicketShape,
        source: Source,
    ) -> TicketId {
        let blocking = self.settings.blocking_tickets && level <= FULL_LEVEL;
        let radius = shape.reach(level, FULL_LEVEL);
        let full: Vec<ChunkPos> = if blocking {
            (-radius..=radius)
                .flat_map(|dz| (-radius..=radius).map(move |dx| (dx, dz)))
                .filter(|&(dx, dz)| shape.given(level, dx, dz) <= FULL_LEVEL)
                .map(|(dx, dz)| ChunkPos::new(pos.x + dx, pos.z + dz))
                .collect()
        } else {
            Vec::new()
        };
        let id = self.insert_from(pos, level, shape, source);
        if blocking {
            self.run_blocking(false, |c, _| full.iter().all(|&p| c.is_full_at(p)));
        }
        id
    }

    /// [`Chunks::add_ticket`] that never waits for its chunks, also with
    /// [`ChunkSettings::blocking_tickets`]: a ticket Vanilla adds without a synchronous
    /// `getChunk` (the dragon fight's), whose chunks load with the next run of the chunk
    /// system.
    pub fn add_ticket_deferred(&mut self, pos: ChunkPos, level: u8) -> TicketId {
        self.insert_ticket(pos, level, TicketShape::Square)
    }

    /// A deferred ticket from the pregeneration driver. Only generation steps within
    /// its reach can run in groups, and only while this world has no player load tickets.
    pub fn add_pregen_ticket(&mut self, pos: ChunkPos, level: u8) -> TicketId {
        if self.settings.pregen_group_side <= 1 {
            return self.add_ticket_deferred(pos, level);
        }
        self.insert_from(pos, level, TicketShape::Square, Source::Pregen)
    }

    /// Vanilla's `getChunk(x, z, status, true)` on the server thread for every chunk of
    /// `positions` at once: a ticket at the level that asks for `status` (`ChunkLevel.byStatus`)
    /// for each, then waits until they all reached it. Returns the tickets (Vanilla's expire with
    /// the next purge: remove them then) and whether the chunks got there.
    pub fn add_tickets_for_status(
        &mut self,
        positions: &[ChunkPos],
        status: ChunkStatus,
    ) -> (Vec<TicketId>, bool) {
        let level = (0..=MAX_LEVEL)
            .rev()
            .find(|&l| required_status(l).is_some_and(|s| s >= status))
            .unwrap_or(FULL_LEVEL);
        let ids = positions
            .iter()
            .map(|&pos| self.insert_ticket(pos, level, TicketShape::Square))
            .collect();
        let reached = self.run_blocking(true, |c, system| {
            positions.iter().all(|pos| {
                c.holders.contains_key(pos) || system.status(*pos).is_some_and(|s| s >= status)
            })
        });
        (ids, reached)
    }

    pub(super) fn insert_ticket(
        &mut self,
        pos: ChunkPos,
        level: u8,
        shape: TicketShape,
    ) -> TicketId {
        self.insert_from(pos, level, shape, Source::Other)
    }

    fn insert_from(
        &mut self,
        pos: ChunkPos,
        level: u8,
        shape: TicketShape,
        source: Source,
    ) -> TicketId {
        match source {
            Source::Player => self.player_centers.push(pos),
            Source::Pregen => self.pregen.add(pos, level, &shape, &mut Vec::new()),
            Source::Other => {}
        }
        let id = TicketId(self.next_ticket);
        self.next_ticket += 1;
        self.levels.add(pos, level, &shape, &mut self.level_changes);
        self.tickets.insert(id, (pos, level, shape, source));
        id
    }

    /// Removes a ticket.
    pub fn remove_ticket(&mut self, id: TicketId) {
        if let Some((pos, level, shape, source)) = self.tickets.remove(&id) {
            match source {
                Source::Player => {
                    if let Some(i) = self.player_centers.iter().position(|&p| p == pos) {
                        self.player_centers.swap_remove(i);
                    }
                }
                Source::Pregen => self.pregen.remove(pos, level, &shape, &mut Vec::new()),
                Source::Other => {}
            }
            self.levels
                .remove(pos, level, &shape, &mut self.level_changes);
        }
    }

    /// Moves a ticket to `pos` (a player changing chunk): only the chunks whose level changes
    /// are touched.
    pub fn move_ticket(&mut self, id: TicketId, pos: ChunkPos) {
        if let Some((from, level, shape, source)) = self.tickets.get_mut(&id) {
            match source {
                Source::Pregen => self
                    .pregen
                    .shift(*from, pos, *level, shape, &mut Vec::new()),
                Source::Player => {
                    if let Some(center) = self.player_centers.iter_mut().find(|p| **p == *from) {
                        *center = pos;
                    }
                }
                Source::Other => {}
            }
            self.levels
                .shift(*from, pos, *level, shape, &mut self.level_changes);
            *from = pos;
        }
    }

    /// The ticket level of a player's load ticket at its centre chunk: Vanilla's
    /// `PlayerTicketTracker` puts a `PLAYER_LOADING` ticket at entity-ticking level (31) on
    /// every chunk within the view distance, so chunks one further block tick (and are spawn
    /// candidates) and two further are full. A circle ([`ChunkSettings::player_area`]) has
    /// its own level: the one at which its full chunks are the client view.
    pub fn player_ticket_level(&self) -> u8 {
        match &self.player_shape {
            TicketShape::Square => {
                ENTITY_TICKING_LEVEL.saturating_sub(self.settings.view_distance as u8)
            }
            TicketShape::Area(area) => area.full_level(),
        }
    }

    /// How far (Chebyshev distance in chunks) a player's load ticket keeps chunks full.
    pub fn player_full_radius(&self) -> i32 {
        match &self.player_shape {
            TicketShape::Square => i32::from(FULL_LEVEL - self.player_ticket_level()),
            TicketShape::Area(area) => area.full_radius(),
        }
    }

    /// The ticket level of a chunk (above [`MAX_TICKET_LEVEL`]: no ticket reaches it).
    pub fn level(&self, pos: ChunkPos) -> u8 {
        self.levels.level(pos)
    }

    /// Adds a simulation ticket: chunks within `31 - level` of `pos` tick entities and random
    /// ticks, one chunk further block ticks.
    pub fn add_simulation_ticket(&mut self, pos: ChunkPos, level: u8) -> TicketId {
        let id = TicketId(self.next_ticket);
        self.next_ticket += 1;
        self.simulation_tickets.insert(id, (pos, level));
        self.simulation.add_ticket(pos, level);
        self.simulation.run_updates();
        self.ticking_epoch += 1;
        id
    }

    /// Removes a simulation ticket.
    pub fn remove_simulation_ticket(&mut self, id: TicketId) {
        if let Some((pos, level)) = self.simulation_tickets.remove(&id) {
            self.simulation.remove_ticket(pos, level);
            self.simulation.run_updates();
            self.ticking_epoch += 1;
        }
    }

    /// Moves a simulation ticket to `pos`: like a player changing chunks in Vanilla
    /// (`ChunkMap.move`), the old ticket goes, the new one comes, then the levels update.
    pub fn move_simulation_ticket(&mut self, id: TicketId, pos: ChunkPos) {
        if let Some((from, level)) = self.simulation_tickets.get_mut(&id) {
            if *from == pos {
                return;
            }
            self.simulation.remove_ticket(*from, *level);
            self.simulation.add_ticket(pos, *level);
            self.simulation.run_updates();
            self.ticking_epoch += 1;
            *from = pos;
        }
    }

    /// The simulation ticket level that lets a player's surroundings tick
    /// (`DistanceManager.getPlayerTicketLevel`).
    pub fn player_simulation_level(&self) -> u8 {
        (i32::from(ENTITY_TICKING_LEVEL) - self.settings.simulation_distance).max(0) as u8
    }

    /// Whether a chunk is full and loaded to block ticking (Vanilla's ticking chunk: its
    /// ticking future completes once the 3 × 3 chunks around it are full; `getTickingChunk`).
    /// The holder level counts, not the simulation distance.
    pub fn is_ticking_chunk(&self, pos: ChunkPos) -> bool {
        self.holders
            .get(&pos)
            .is_some_and(|h| h.level <= BLOCK_TICKING_LEVEL)
            && neighbours_full(&self.holders, pos)
    }

    /// Moves on with every change that can change [`Chunks::is_block_ticking`] of any chunk:
    /// a holder added or removed, a holder level, entities loaded or a simulation ticket.
    /// While it stands still, every chunk's answer stays what it was.
    #[inline]
    pub fn ticking_epoch(&self) -> u64 {
        self.ticking_epoch
    }

    /// Whether scheduled ticks run in a chunk (`isPositionTickingWithEntitiesLoaded`).
    pub fn is_block_ticking(&self, pos: ChunkPos) -> bool {
        tick_check(&self.holders, &self.simulation, pos)
    }

    /// The ticket level of a chunk's holder (`ChunkHolder.getTicketLevel`), `None` without a
    /// holder. `LevelChunk.getFullStatus` follows it.
    pub fn holder_level(&self, pos: ChunkPos) -> Option<u8> {
        match self.holders.get(&pos) {
            Some(holder) => Some(holder.level),
            None => self.system.as_ref()?.level(pos),
        }
    }

    /// Whether the stored entities of a chunk are live (`areEntitiesLoaded`).
    pub fn entities_loaded(&self, pos: ChunkPos) -> bool {
        self.holders.get(&pos).is_some_and(|h| h.entities_loaded)
    }

    /// Whether a chunk's full status is entity ticking and its entities are live
    /// (`ExecuteCommand.isChunkLoaded`): `getFullStatus` follows the holder's ticket level, so
    /// level 32 around a level 31 ticket is block ticking only.
    pub fn is_entity_ticking_loaded(&self, pos: ChunkPos) -> bool {
        self.holders
            .get(&pos)
            .is_some_and(|h| h.level <= ENTITY_TICKING_LEVEL && h.entities_loaded)
    }

    /// Marks the stored entities of a loaded chunk live or not (`ChunkLoadStatus`).
    pub fn set_entities_loaded(&mut self, pos: ChunkPos, loaded: bool) {
        if let Some(holder) = self.holders.map_mut().get_mut(&pos) {
            holder.entities_loaded = loaded;
            self.ticking_epoch += 1;
        }
    }

    /// The chunks that get random ticks this tick (`forEachBlockTickingChunk`: entity ticking
    /// by simulation level and a ticking chunk), in Vanilla's order.
    pub fn random_ticking_chunks(&self, out: &mut Vec<ChunkPos>) {
        out.extend(
            self.simulation
                .iter()
                .filter(|&(pos, level)| level <= ENTITY_TICKING_LEVEL && self.is_ticking_chunk(pos))
                .map(|(pos, _)| pos),
        );
    }

    /// The chunks [`Self::random_ticking_chunks`] chooses from, by simulation level only;
    /// [`Self::is_random_ticking`] is the rest of its check. For phases that check the chunks
    /// on several threads (parallel chunk ticks).
    pub fn random_ticking_candidates(&self, out: &mut Vec<ChunkPos>) {
        out.extend(
            self.simulation
                .iter()
                .filter(|&(_, level)| level <= ENTITY_TICKING_LEVEL)
                .map(|(pos, _)| pos),
        );
    }

    /// Whether a chunk of [`Self::random_ticking_candidates`] ticks randomly.
    pub fn is_random_ticking(&self, pos: ChunkPos) -> bool {
        self.is_ticking_chunk(pos)
    }

    pub(super) fn apply_level_changes(&mut self, system: &mut system::ChunkSystem) {
        // Moving a generation ticket reports more changes; apply them too.
        while !self.level_changes.is_empty() {
            let mut changes = std::mem::take(&mut self.level_changes);
            self.keep_read_chunks(&changes);
            for change in &changes {
                self.apply_level_change(change.pos, system);
            }
            changes.clear();
            if self.level_changes.is_empty() {
                self.level_changes = changes;
            }
        }
    }

    /// Vanilla's reads of accessible chunks (`ServerChunkCache.getChunk(x, z, FULL, true)`)
    /// reset an `unknown` ticket at full level on every chunk they touch (#432). The ticket
    /// changes no level while the chunk's other tickets keep it at most full, so reads only
    /// stamp their chunks ([`Holders::stamp`]) and the ticket is made here, once a chunk read
    /// in the last two purges would leave full level without it.
    pub(super) fn keep_read_chunks(&mut self, changes: &[LevelChange]) {
        for change in changes {
            // The level can only leave full level through a source that leaves it.
            if change.old > FULL_LEVEL || change.new <= FULL_LEVEL {
                continue;
            }
            let pos = change.pos;
            let Some(read) = self
                .holders
                .get(&pos)
                .filter(|h| h.level <= FULL_LEVEL)
                .and_then(|h| self.holders.recent_read(h))
            else {
                continue;
            };
            // An existing ticket (also one made for an earlier change) keeps it at full level.
            if self.levels.level(pos).min(self.generation.level(pos)) <= FULL_LEVEL {
                continue;
            }
            let id = self.insert_ticket(pos, FULL_LEVEL, TicketShape::Square);
            self.unknown.insert(pos, (id, AtomicBool::new(read)));
            if !read {
                *self.unread.get_mut() += 1;
            }
        }
    }

    /// Brings a chunk's holder to its current level (the lower of ticket and generation level):
    /// a full chunk's here, any other's in the chunk system.
    pub(super) fn apply_level_change(&mut self, pos: ChunkPos, system: &mut system::ChunkSystem) {
        let ticket = self.levels.level(pos);
        if self.generation_tickets.contains_key(&pos) {
            // The pyramid of a chunk being generated follows its ticket level.
            self.set_generation_ticket(pos, generation_ticket_level(ticket));
        }
        let new = ticket.min(self.generation.level(pos));
        let old = match self.holders.get(&pos) {
            Some(holder) => holder.level,
            None => system.level(pos).unwrap_or(levels::UNLOADED),
        };
        if old == new {
            return;
        }
        self.ticking_changed = true;
        if visibility_of_level(old) != visibility_of_level(new) {
            self.visibility_check.push(pos);
        }
        if self.player_centers.is_empty() && self.revisits.active(self.tick) {
            let tick = self.tick;
            self.revisits.level_changed(pos, old, new, MAX_LEVEL, tick);
        }
        let unload_at = self.unload_at();
        let Some(holder) = self.holders.map_mut().get_mut(&pos) else {
            system.apply_level(pos, ticket, old, new, self);
            return;
        };
        holder.level = new;
        self.ticking_epoch += 1;
        if new <= MAX_LEVEL {
            holder.unload_at = None;
            self.unload_candidates.remove(&pos);
        } else {
            // At least one tick later: the game writes back what the chunk holds first.
            holder.unload_at = Some(unload_at);
            self.unload_candidates.insert(pos);
        }
        system.level_moved(pos, old, new, self);
    }

    /// Places, moves or (`None`) removes the generation ticket of a chunk.
    pub(super) fn set_generation_ticket(&mut self, pos: ChunkPos, level: Option<u8>) {
        let current = self.generation_tickets.get(&pos).copied();
        if current == level {
            return;
        }
        if let Some(current) = current {
            self.generation
                .remove(pos, current, &TicketShape::Square, &mut self.level_changes);
            self.generation_tickets.remove(&pos);
        }
        if let Some(level) = level {
            self.generation
                .add(pos, level, &TicketShape::Square, &mut self.level_changes);
            self.generation_tickets.insert(pos, level);
        }
    }

    // --- Synchronous loads ---------------------------------------------------------------
}
