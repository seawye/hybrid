//! Joining players: their spawn chunk, prepared spawns and placing them in the world.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

impl ServerWorld {
    /// Commit the live data file of an online player in this world.
    pub(crate) fn save_player_data(&self, global: &Global, uuid: u128) -> std::io::Result<bool> {
        let Some(id) = self.level.entities.player_by_uuid(uuid) else {
            return Ok(false);
        };
        self.players.save_data_now(&self.level, global, id)
    }

    pub(crate) fn restore_saved(
        &mut self,
        global: &Global,
        player: u128,
        stack: hybrid_game::item::ItemStack,
        receipt: u128,
    ) -> std::io::Result<bool> {
        self.players
            .restore_saved(&mut self.level, global, player, stack, receipt)
    }

    /// Paper's `Player.loadData` on an online player of this world: its saved data over the
    /// live state ([`WorldPlayers::reload_player`]). A saved position other than the live one
    /// moves the player there in this world as the server corrects a client that is
    /// elsewhere (a teleport of cause `UNKNOWN`, with its event). `false` for a player that is
    /// not in this world.
    ///
    /// [`WorldPlayers::reload_player`]: crate::players::WorldPlayers::reload_player
    pub(crate) fn reload_player(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        uuid: u128,
    ) -> std::io::Result<bool> {
        let Some(id) = self.level.entities.player_by_uuid(uuid) else {
            return Ok(false);
        };
        let Some((pos, y_rot, x_rot)) = self.players.reload_player(&mut self.level, global, id)?
        else {
            return Ok(true);
        };
        if let Some(target) = crate::commands::local_target(&self.level.entities, self.id, id) {
            let cause = hybrid_abi::events::teleport_cause::UNKNOWN;
            let _ = crate::commands::exec::teleport_local(
                &mut self.level,
                &global.parts(),
                &**frame,
                &target,
                pos,
                0,
                y_rot,
                x_rot,
                cause,
            );
        }
        Ok(true)
    }

    /// The chunk a joining player appears in: its saved position, else the world spawn.
    pub(super) fn spawn_chunk(&self, saved: Option<[f64; 3]>) -> ChunkPos {
        let pos = saved.map_or(self.players.level.spawn.0, |p| {
            hybrid_base::Vec3::new(p[0], p[1], p[2])
        });
        ChunkPos::new(
            hybrid_base::math::floor(pos.x) >> 4,
            hybrid_base::math::floor(pos.z) >> 4,
        )
    }

    /// `PrepareSpawnTask`: an admitted login's spawn chunks (around `saved`, else the world
    /// spawn) start loading while the client configures; [`ServerWorld::join_player`] takes
    /// the ticket over. It goes [`PREPARED_SPAWN_TIMEOUT`] ticks after the connection ended.
    pub(crate) fn prepare_spawn(
        &mut self,
        uuid: u128,
        saved: Option<[f64; 3]>,
        connection: std::sync::Weak<hybrid_net::ClientDetails>,
    ) {
        let chunk = self.spawn_chunk(saved);
        let ticket = self
            .level
            .chunks
            .add_ticket(chunk, FULL_LEVEL - PREPARE_CHUNK_RADIUS);
        if let Some(old) = self.spawn_prepared.iter().position(|p| p.uuid == uuid) {
            let old = self.spawn_prepared.swap_remove(old);
            self.level.chunks.remove_ticket(old.ticket);
        }
        self.spawn_prepared.push(PreparedSpawn {
            uuid,
            ticket,
            chunk,
            connection,
            closed_at: None,
        });
        self.update_urgent_spawns();
    }

    /// The spawn areas of the logins and joins still waiting for them, the destinations of
    /// players arriving from another world or through a portal, and the arrivals of players
    /// that jumped in the circle shape, go before all other chunk work
    /// ([`Chunks::set_urgent`]): a join into new terrain does not wait behind the views of the
    /// players already online. Only the order of the work changes.
    pub(super) fn update_urgent_spawns(&mut self) {
        let mut areas: Vec<(ChunkPos, u8)> = Vec::new();
        let centers = self
            .spawn_waiting
            .iter()
            .map(|(_, center, _)| *center)
            .chain(self.spawn_prepared.iter().map(|p| p.chunk));
        for center in centers {
            if areas.len() >= MAX_FOCUS {
                break;
            }
            if !areas.iter().any(|(c, _)| *c == center) {
                areas.push((center, PREPARE_CHUNK_RADIUS));
            }
        }
        // Players coming from another world (or through a portal), waiting for their
        // destination.
        for (center, radius) in self.arrival_areas() {
            if areas.len() >= MAX_FOCUS {
                break;
            }
            if !areas.iter().any(|(c, _)| *c == center) {
                areas.push((center, radius));
            }
        }
        // Players that jumped, in the circle shape (`super::lead`).
        for center in self.leads.arrivals() {
            if areas.len() >= MAX_FOCUS {
                break;
            }
            if !areas.iter().any(|(c, _)| *c == center) {
                areas.push((center, super::lead::ARRIVAL_RADIUS));
            }
        }
        self.level.chunks.set_urgent(&areas);
    }

    /// `performance.chunks.warm-spawn`: from now on the chunks around the world spawn stay
    /// loaded below full (no ticks, no live entities; generated first in new terrain), so a
    /// joining player there only waits for them to become full. Called by the server after
    /// the start; the area follows the world spawn.
    pub(crate) fn warm_spawn(&mut self) {
        self.warm_spawn.0 = true;
        self.update_warm_spawn();
    }

    /// Places, moves or removes the tickets of [`ServerWorld::warm_spawn`].
    pub(super) fn update_warm_spawn(&mut self) {
        let wanted =
            (self.warm_spawn.0 && self.rules.chunks.warm_spawn).then(|| self.spawn_chunk(None));
        let current = self.warm_spawn.1.as_ref().map(|(center, _)| *center);
        if wanted == current {
            return;
        }
        let chunks = &mut self.level.chunks;
        if let Some((_, tickets)) = self.warm_spawn.1.take() {
            for ticket in tickets {
                chunks.remove_ticket(ticket);
            }
        }
        self.warm_spawn.1 = wanted.map(|center| {
            let r = WARM_SPAWN_RADIUS;
            let tickets = (-r..=r)
                .flat_map(|dz| (-r..=r).map(move |dx| (dx, dz)))
                .map(|(dx, dz)| {
                    let pos = ChunkPos::new(center.x.wrapping_add(dx), center.z.wrapping_add(dz));
                    chunks.add_ticket_deferred(pos, MAX_TICKET_LEVEL)
                })
                .collect();
            (center, tickets)
        });
    }

    /// Drops the prepared spawn tickets whose connection ended [`PREPARED_SPAWN_TIMEOUT`]
    /// ticks ago.
    pub(super) fn expire_prepared_spawns(&mut self, now: u64) {
        let before = self.spawn_prepared.len();
        let chunks = &mut self.level.chunks;
        self.spawn_prepared.retain_mut(|p| {
            if p.connection.strong_count() > 0 {
                return true;
            }
            let closed = *p.closed_at.get_or_insert(now);
            if now.saturating_sub(closed) < PREPARED_SPAWN_TIMEOUT {
                return true;
            }
            chunks.remove_ticket(p.ticket);
            false
        });
        if self.spawn_prepared.len() != before {
            self.update_urgent_spawns();
        }
    }

    /// Places the waiting joins whose spawn chunks are full, once the advancements are not
    /// being read in the background: the world's thread waits for neither.
    pub(super) fn place_ready_spawns(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
    ) {
        if self.spawn_waiting.is_empty() || !global.systems.game.advancements_ready() {
            return;
        }
        let radius = i32::from(PREPARE_CHUNK_RADIUS);
        let chunks = &self.level.chunks;
        let mut finished = Vec::new();
        for (ticket, center, arrival) in std::mem::take(&mut self.spawn_waiting) {
            let mut ready = true;
            let blocked = (-radius..=radius).any(|dz| {
                (-radius..=radius).any(|dx| {
                    let pos = ChunkPos::new(center.x + dx, center.z + dz);
                    ready = ready && chunks.is_full(pos);
                    !ready && chunks.blocked_by_refusal(pos)
                })
            });
            if ready || blocked {
                finished.push((ticket, arrival, blocked));
            } else {
                self.spawn_waiting.push((ticket, center, arrival));
            }
        }
        if !finished.is_empty() {
            self.update_urgent_spawns();
        }
        for (ticket, arrival, blocked) in finished {
            if blocked {
                let uuid = crate::player_list::Uuid(arrival.uuid);
                log::warn!(
                    "Cannot place {} in {}: unreadable spawn chunks",
                    arrival.profile.name,
                    self.dimension()
                );
                arrival.sink.kick(hybrid_protocol::text::Component::text(
                    "Your spawn area cannot be read. Please contact the server administrator.",
                ));
                if let Some(entry) = global.roster.players.remove(uuid) {
                    crate::plugins::remove_player_snapshot(&global.plugin, arrival.uuid);
                    crate::plugins::connection_close(&**frame, &entry);
                }
            } else {
                self.place_player(global, frame, arrival);
            }
            self.level.chunks.remove_ticket(ticket);
        }
    }

    /// `PrepareSpawnTask.Ready.spawn`: places a player whose spawn chunks are ready.
    pub(super) fn place_player(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        arrival: crate::players::Arrival,
    ) {
        let weather = self.survival.join_weather();
        let (uuid, name) = (arrival.uuid, arrival.profile.name.clone());
        let back = arrival.resumed().is_some();
        let vehicle = arrival
            .saved
            .as_ref()
            .and_then(|saved| saved.other.get("RootVehicle"))
            .and_then(hybrid_nbt::Tag::as_compound)
            .cloned();
        let saved_pearls = arrival
            .saved
            .as_ref()
            .and_then(|saved| saved.other.get("ender_pearls"))
            .cloned();
        let state = crate::border::level_packets(&self.level.border, global);
        // `PrepareSpawnTask`: a new player lands around the world spawn
        // (`PlayerSpawnFinder.findSpawn`).
        let fresh = (arrival.saved.is_none() && arrival.spawn_at.is_none()).then(|| {
            let (spawn, _) = effective_spawn(&self.level, self.players.level.spawn);
            let radius = global
                .world
                .level
                .rules()
                .get(hybrid_game::survival::Rule::RESPAWN_RADIUS);
            hybrid_game::survival::find_spawn(
                &mut self.level,
                hybrid_base::BlockPos::containing(spawn.x, spawn.y, spawn.z),
                radius,
                crate::players::game_mode_by_id(global.world.level.default_game_type())
                    == Some(hybrid_config::GameMode::Adventure),
            )
        });
        self.players.join(
            &mut self.level.entities,
            global,
            frame,
            self.id,
            arrival,
            fresh,
            &weather,
            &state,
        );
        // `PrepareSpawnTask`: the player rides back in.
        if let Some(vehicle) = vehicle
            && let Some(id) = self.level.entities.player_by_uuid(uuid)
        {
            self.level.spawn_root_vehicle(id, &vehicle);
        }
        let pearls = self.players.take_saved_pearls(uuid, saved_pearls.as_ref());
        self.load_pearls(global, &std::sync::Arc::clone(&self.frame), pearls);
        let plugins = global.plugin.plugins.clone();
        if plugins.wants(hybrid_abi::events::event::PLAYER_JOIN) {
            let message = crate::players::joined_message(global, &name, uuid);
            let message = crate::plugins::player_message(&**frame, message, |json| {
                plugins.player_join(
                    &mut crate::plugins::PluginWorld(self, &**frame),
                    uuid,
                    &name,
                    json,
                )
            });
            if let Some(message) = message.filter(|_| !back) {
                global.roster.players.broadcast_system(message, false, None);
            }
        }
        // After the join listeners (they may move the player).
        if let Some(id) = self.level.entities.player_by_uuid(uuid) {
            WorldPlayers::send_first_chunks(
                &mut self.level.entities,
                id,
                &self
                    .packets
                    .source(&self.level.chunks, &self.level.block_entities),
                &self.rules.chunks,
            );
        }
        crate::plugins::publish_player_snapshots(
            &global.plugin,
            &global.roster.players,
            &self.level.entities,
        );
    }

    /// The UUIDs and positions of this world's players.
    pub(super) fn player_positions(&self) -> Vec<(u128, [f64; 3])> {
        let entities = &self.level.entities;
        entities
            .all_players()
            .filter_map(|(id, _)| {
                let e = entities.store.get(id)?;
                let pos = e.pos();
                Some((e.uuid(), [pos.x, pos.y, pos.z]))
            })
            .collect()
    }
}
