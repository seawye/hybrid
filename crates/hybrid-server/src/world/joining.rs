//! Joining players: their spawn chunk, prepared spawns and placing them in the world.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

impl ServerWorld {
    /// Paper's `Player.saveData`: commit the live data file of an online player in this world.
    /// While this world shares unsaved changes with another one (a traveller, a remote menu)
    /// only a joint save is consistent: the live state goes into the joint save this requests
    /// (also with automatic saving off), as Paper's call does not fail there.
    pub(crate) fn save_player_data(
        &mut self,
        global: &Global,
        uuid: u128,
    ) -> std::io::Result<bool> {
        let Some(id) = self.level.entities.player_by_uuid(uuid) else {
            return Ok(false);
        };
        let journal = global.world.level.writer().journal();
        if let Some(j) = journal
            && j.independent(self.id.0).is_err()
        {
            self.players.stage_reload(&self.level, global, id)?;
            j.request_explicit();
            return Ok(true);
        }
        match self.players.save_data_now(&self.level, global, id) {
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if !self.local_cut(global) {
                    self.players.stage_reload(&self.level, global, id)?;
                    if let Some(j) = journal {
                        j.request_explicit();
                    }
                    return Ok(true);
                }
                global
                    .world
                    .level
                    .writer()
                    .publish_local(self.id.0, self.dimension.clone())?;
                self.players.store.player_saved(uuid);
                Ok(true)
            }
            result => result,
        }
    }

    fn check_save_owner(&self, global: &Global) -> std::io::Result<()> {
        if let Some(j) = global.world.level.writer().journal() {
            j.independent(self.id.0)?;
        }
        Ok(())
    }

    /// Whether this world's players and regions form a consistent cut of their own now.
    fn local_cut(&mut self, global: &Global) -> bool {
        global.world.level.writer().journal().is_some()
            && !self.in_transit()
            && self.capture_group(global)
    }

    fn commit_local(&mut self, global: &Global) -> std::io::Result<()> {
        let writer = global.world.level.writer();
        if !self.local_cut(global) {
            return Err(std::io::Error::other(
                "incomplete player and world snapshot",
            ));
        }
        writer.publish_local(self.id.0, self.dimension.clone())
    }

    pub(crate) fn restore_saved(
        &mut self,
        global: &Global,
        player: u128,
        stack: hybrid_game::item::ItemStack,
        receipt: u128,
    ) -> std::io::Result<bool> {
        self.check_save_owner(global)?;
        match self
            .players
            .restore_saved(&mut self.level, global, player, stack.clone(), receipt)
        {
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                // Commit the pre-deposit state first. No staged write ever contains
                // the proposed deposit or its receipt.
                self.commit_local(global)?;
                self.players
                    .restore_saved(&mut self.level, global, player, stack, receipt)
            }
            result => result,
        }
    }

    /// Paper's `Player.loadData` on an online player of this world: its saved data over the
    /// live state ([`WorldPlayers::reload_player`]). `false` for a player that is not in this
    /// world.
    ///
    /// [`WorldPlayers::reload_player`]: crate::players::WorldPlayers::reload_player
    pub(crate) fn reload_player(&mut self, global: &Global, uuid: u128) -> std::io::Result<bool> {
        let Some(id) = self.level.entities.player_by_uuid(uuid) else {
            return Ok(false);
        };
        self.players.reload_player(&mut self.level, global, id)?;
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
        if self.spawn_waiting.is_empty() {
            return;
        }
        // Join events run in the joint input phase, which the ticks have while a join waits.
        if global
            .plugin
            .plugins
            .wants(hybrid_abi::events::event::PLAYER_JOIN)
        {
            wait_for_joint_input(global);
            if !self.players.in_joint() {
                return;
            }
        }
        if !global.systems.game.advancements_ready() {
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
                    crate::plugins::holding(global, self, || {
                        crate::plugins::connection_close(&**frame, &entry, None);
                    });
                }
            } else {
                self.place_player(global, frame, arrival);
            }
            self.level.chunks.remove_ticket(ticket);
        }
    }

    /// `placeNewPlayer` of a player a plugin places itself (`hybrid.fakeplayers`): its
    /// spawn chunks load now, as `getChunk` does, and it is placed before this returns. The
    /// arrival comes back when the chunks cannot be loaded.
    pub(crate) fn place_now(
        &mut self,
        global: &Global,
        arrival: crate::players::Arrival,
    ) -> Result<(), Box<crate::players::Arrival>> {
        let at = arrival.saved.as_ref().map(|saved| saved.pos).or_else(|| {
            arrival
                .spawn_at
                .as_ref()
                .map(|at| [at.pos.x, at.pos.y, at.pos.z])
        });
        let center = self.spawn_chunk(at);
        let radius = i32::from(PREPARE_CHUNK_RADIUS);
        let area = || {
            (-radius..=radius).flat_map(move |dz| {
                (-radius..=radius).map(move |dx| ChunkPos::new(center.x + dx, center.z + dz))
            })
        };
        for pos in area() {
            self.level.load_chunk(pos);
        }
        if !global.systems.game.advancements_ready()
            || !area().all(|pos| self.level.chunks.is_full(pos))
        {
            return Err(Box::new(arrival));
        }
        let frame = std::sync::Arc::clone(&self.frame);
        self.place_player(global, &frame, arrival);
        Ok(())
    }

    /// `PlayerList.remove` of a player a plugin placed itself: it quits at once (quit event,
    /// saved, out of the player list). False when it is not in this world.
    pub(crate) fn remove_now(&mut self, global: &Global, uuid: u128) -> bool {
        let Some(id) = self.level.entities.player_by_uuid(uuid) else {
            return false;
        };
        if let Some(player) = self.level.entities.player(id) {
            player.connection.sink.close();
        }
        let frame = std::sync::Arc::clone(&self.frame);
        self.players
            .leave(&mut self.level, global, &frame, id, None);
        // `PlayerList.remove`: out of the player list and the tab lists at once.
        self.close_left(global, &frame);
        true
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
        let menu = arrival
            .saved
            .as_ref()
            .and_then(|saved| saved.other.get("hybrid:menu_items"))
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
            let radius = self
                .level
                .values
                .rules
                .get(hybrid_game::survival::Rule::RESPAWN_RADIUS);
            hybrid_game::survival::find_spawn(
                &mut self.level,
                hybrid_base::BlockPos::containing(spawn.x, spawn.y, spawn.z),
                radius,
                crate::players::game_mode_by_id(global.world.level.default_game_type()),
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
        if let Some(hybrid_nbt::Tag::List(items)) = menu {
            self.recover_menu(uuid, &items);
        }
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
            if self.players.in_joint() {
                // The join event gets every world: the server runs it next.
                self.players
                    .queue_joint(crate::players::JointInput::Join { uuid, name, back });
                return;
            }
            let message = crate::players::joined_message(global, &name, uuid);
            let message = crate::plugins::player_message(&**frame, message, |json| {
                plugins.player_join(
                    hybrid_plugin_host::EventWorlds::Own(Some(&mut crate::plugins::PluginWorld(
                        self, &**frame,
                    ))),
                    uuid,
                    &name,
                    json,
                )
            });
            if let Some(message) = message.filter(|_| !back) {
                global
                    .roster
                    .players
                    .broadcast_join(crate::player_list::Uuid(uuid), message);
            }
            crate::players::send_player_list(global, frame, uuid);
        }
        self.send_joined_chunks(uuid);
    }

    /// The first chunks of a joined player still in this world, after the join listeners
    /// (they may move the player).
    pub(crate) fn send_joined_chunks(&mut self, uuid: u128) {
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
    }

    fn recover_menu(&mut self, uuid: u128, items: &hybrid_nbt::List) {
        let entities = &mut self.level.entities;
        let Some(id) = entities.player_by_uuid(uuid) else {
            return;
        };
        let Some(pos) = entities.store.get(id).map(|e| e.pos()) else {
            return;
        };
        let Some(player) = entities.player_mut(id) else {
            return;
        };
        let mut drops = Vec::new();
        for tag in items.0.iter().filter_map(hybrid_nbt::Tag::as_compound) {
            let stack = hybrid_game::inventory::stack_from_nbt(tag);
            player.inventory.place_back_unsent(stack, false, &mut drops);
        }
        hybrid_game::player::send_inventory(entities, id);
        for drop in drops {
            hybrid_game::block::spawn_item(
                &mut self.level,
                pos,
                drop.stack,
                hybrid_base::Vec3::default(),
                40,
                None,
            );
        }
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
