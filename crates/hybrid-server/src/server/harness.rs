//! What the parity harness drives: the tick loop without its clock, the worlds, and players without a network.

#[cfg(any(test, feature = "test-support"))]
#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// A score for the parity harness: objective, holder, value, locked.
#[cfg(feature = "test-support")]
pub type ScoreLine = (String, String, i32, bool);

/// What the parity harness of `hybrid-test` drives (feature `test-support`): the tick loop
/// without its clock, the worlds, and players without a network.
#[cfg(feature = "test-support")]
impl ServerBuilder {
    /// Parity harness mode: every chunk ticket loads its chunks before the tick goes on
    /// ([`ChunkSettings::blocking_tickets`]), like Vanilla's synchronous loads.
    pub fn harness(&mut self) -> &mut Self {
        self.harness = true;
        self
    }

    /// Every level shares the seed streams `seeds` (parity scenarios: new entities, shuffled
    /// behaviour lists and the wandering trader spawner take Vanilla's recorded seeds).
    pub fn parity_seeds(
        &mut self,
        seeds: Arc<std::sync::Mutex<hybrid_game::seeds::ParitySeeds>>,
    ) -> &mut Self {
        self.parity_seeds = Some(seeds);
        self
    }

    /// Wraps the provider that fills the `chunk-generator` slot (the built-in one unless a
    /// plugin fills it), e.g. to serve some dimensions from it and others from a test
    /// generator.
    pub fn wrap_chunk_generator(
        &mut self,
        wrap: impl FnOnce(Box<dyn ChunkGeneratorProvider>) -> Box<dyn ChunkGeneratorProvider>
        + Send
        + 'static,
    ) -> &mut Self {
        self.wrap_generator = Some(GeneratorWrap(Box::new(wrap)));
        self
    }
}

#[cfg(feature = "test-support")]
impl Server {
    /// One iteration of [`Server::run`] without the clock: the messages that arrived while it
    /// waited, the tick, then the work queued during the tick.
    pub fn step(&mut self) {
        self.wait_until_next_tick(0, true);
        self.tick_server();
        self.wait_until_next_tick(0, true);
    }

    /// A world (sequential dimensions only).
    ///
    /// # Panics
    ///
    /// If the dimensions tick in parallel or the world does not exist.
    #[allow(
        clippy::expect_used,
        clippy::panic,
        reason = "test-harness API with documented panics; the server itself never calls it"
    )]
    pub fn world(&mut self, id: WorldId) -> &mut ServerWorld {
        match &mut self.worlds {
            Worlds::Sequential(worlds) => worlds[id.index()].as_mut().expect("world not loaded"),
            Worlds::Parallel(_) => panic!("the harness needs sequential dimensions"),
        }
    }

    /// [`ServerWorld::move_player`] (`ServerChunkCache.move`) in a world (sequential
    /// dimensions only).
    ///
    /// # Panics
    ///
    /// If the dimensions tick in parallel or the world does not exist.
    #[allow(
        clippy::expect_used,
        clippy::panic,
        reason = "test-harness API with documented panics; the server itself never calls it"
    )]
    pub fn move_player(&mut self, world: WorldId, id: hybrid_world::entity::EntityId) {
        match &mut self.worlds {
            Worlds::Sequential(worlds) => worlds[world.index()]
                .as_mut()
                .expect("world not loaded")
                .move_player(id),
            Worlds::Parallel(_) => panic!("the harness needs sequential dimensions"),
        }
    }

    /// A world for reading (sequential dimensions only).
    ///
    /// # Panics
    ///
    /// If the dimensions tick in parallel or the world does not exist.
    #[allow(
        clippy::expect_used,
        clippy::panic,
        reason = "test-harness API with documented panics; the server itself never calls it"
    )]
    pub fn world_ref(&self, id: WorldId) -> &ServerWorld {
        match &self.worlds {
            Worlds::Sequential(worlds) => worlds[id.index()].as_ref().expect("world not loaded"),
            Worlds::Parallel(_) => panic!("the harness needs sequential dimensions"),
        }
    }

    /// Handles the players' queued packets now, between ticks, in every world (sequential
    /// dimensions only): Vanilla handles a client's packet when it arrives, so a command after
    /// it sees what it did.
    ///
    /// # Panics
    ///
    /// If the dimensions tick in parallel.
    #[allow(
        clippy::panic,
        reason = "test-harness API with documented panics; the server itself never calls it"
    )]
    pub fn handle_packets_now(&mut self) {
        // As the next tick would handle them.
        let tick = self.tick_count + 1;
        let packet_time = self.global.world.level.game_time();
        let runs_normally = self.global.ticking.tick_rate().runs_normally();
        let deadline = self.next_tick;
        let Worlds::Sequential(worlds) = &mut self.worlds else {
            panic!("the harness needs sequential dimensions");
        };
        let mut outboxes: Vec<Vec<(WorldId, WorldTask)>> = std::iter::repeat_with(Vec::new)
            .take(worlds.len())
            .collect();
        for (index, outbox) in outboxes.iter_mut().enumerate() {
            let (before, rest) = worlds.split_at_mut(index);
            let Some((Some(world), after)) = rest.split_first_mut() else {
                continue;
            };
            let others = crate::world::idle::IdleWorlds::new(before, after);
            let mut ctx = TickContext::new(
                world.id(),
                tick,
                packet_time,
                runs_normally,
                deadline,
                &self.compute,
                &self.global,
                &self.frame,
                outbox,
            )
            .with_others(&others);
            crate::world::idle::with_registered(&others, || {
                world.handle_packets_between_ticks(&mut ctx);
            });
        }
        for (target, op) in outboxes.into_iter().flatten() {
            self.run_in_world(target, op);
        }
    }

    /// Runs a console command now, as the global pre-phase runs one.
    pub fn command(&mut self, line: &str) {
        self.run_console_command(line);
    }

    /// Runs a command as the console at `pos` of the overworld now (parity scenarios) and
    /// returns what the console got (`msg <network JSON>`, `result <success> <value>`;
    /// sequential worlds only: a world thread runs it later).
    pub fn command_at(&mut self, line: &str, pos: hybrid_base::Vec3) -> Vec<String> {
        let global = Arc::clone(&self.global);
        let line = line.to_owned();
        let feedback = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&feedback);
        self.run_on_overworld(move |w, others| {
            crate::commands::run_console_command_at(w, others, &global.parts(), &line, pos, sink);
        });
        std::mem::take(&mut feedback.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The scoreboard's scores (objective, holder, value, locked) and the command storage
    /// (id, contents), for the parity harness's `"scores"` frames.
    pub fn scores_and_storage(&self) -> (Vec<ScoreLine>, Vec<(String, hybrid_nbt::Compound)>) {
        let scores = {
            let board = self.global.systems.game.scoreboard();
            board
                .holders()
                .flat_map(|holder| {
                    board.scores_of(holder).into_iter().flat_map(move |scores| {
                        scores.iter().map(move |(objective, score)| {
                            (
                                objective.clone(),
                                holder.to_owned(),
                                score.value,
                                score.locked,
                            )
                        })
                    })
                })
                .collect()
        };
        let storage = {
            let storage = self.global.systems.game.storage();
            storage
                .keys()
                .filter_map(|id| storage.get(id).map(|c| (id.clone(), c.clone())))
                .collect()
        };
        (scores, storage)
    }

    /// Makes the player `uuid` an operator like `PlayerList.op`: its client gets its new
    /// permission level and command tree.
    pub fn op_player(&self, uuid: u128, name: &str) {
        if self.global.roster.access.op(uuid, name) {
            crate::commands::permissions_changed(&self.global.parts(), &*self.frame, uuid);
        }
    }

    /// Sets the game mode the player list holds for the player `uuid`, whose mode the harness
    /// set on its entity directly (`setGameMode` updates both): commands and respawns read it.
    pub fn set_listed_game_mode(&self, uuid: u128, mode: hybrid_config::GameMode) {
        self.global
            .roster
            .players
            .update_info(crate::player_list::Uuid(uuid), |e| e.game_mode = mode);
    }

    /// Sets the server's tick count (`MinecraftServer.tickCount`), which times the game time
    /// sync among others.
    pub fn set_tick_count(&mut self, ticks: u64) {
        self.tick_count = ticks;
    }

    /// Sets the weather at once, without the fade (`setWeatherParameters(0, rain ? 1000000 : 0,
    /// rain, thunder)`, then the rain and thunder levels of every world with weather in full).
    pub fn set_weather(&mut self, rain: bool, thunder: bool) {
        self.global.world.level.values().weather().set(
            0,
            if rain { 1_000_000 } else { 0 },
            rain,
            thunder,
        );
        if let Worlds::Sequential(worlds) = &mut self.worlds {
            for world in worlds.iter_mut().flatten() {
                world
                    .survival
                    .set_full_weather(self.global.world.level.values());
            }
        }
    }

    /// Sets the game time of the server and every world (the overworld data's `setGameTime`).
    pub fn set_game_time(&mut self, time: i64) {
        self.global
            .world
            .level
            .game_time
            .store(time, std::sync::atomic::Ordering::Relaxed);
        if let Worlds::Sequential(worlds) = &mut self.worlds {
            for world in worlds.iter_mut().flatten() {
                world.level_mut().set_game_time(time);
            }
        }
    }

    /// Sets what the players of each world are told of its generator (`isFlat` of the world
    /// data, the level's `getSeaLevel`) for worlds whose chunks come from generators the
    /// world settings do not describe; the mobs' spawn rules read the same sea level.
    pub fn set_generator_info(&mut self, flat: bool, sea_level: impl Fn(&str) -> i32) {
        if let Worlds::Sequential(worlds) = &mut self.worlds {
            for world in worlds.iter_mut().flatten() {
                let level = &mut world.players.level;
                level.is_flat = flat;
                let sea = sea_level(level.dimension.as_str());
                level.sea_level = sea;
                let game = world.level_mut();
                if let Some(c) = game.climate().filter(|c| c.sea_level != sea) {
                    let climate = hybrid_game::block::Climate {
                        biomes: std::sync::Arc::clone(&c.biomes),
                        manager: c.manager,
                        sea_level: sea,
                    };
                    game.set_climate(std::sync::Arc::new(climate));
                }
            }
        }
    }

    /// A survival player without saved data joins like [`Server::accept`] admits one, on a
    /// connection nobody reads. Its packets go through the returned sender.
    pub fn join_without_network(
        &mut self,
        name: &str,
        uuid: u128,
    ) -> hybrid_protocol::InboundSender {
        self.join_unread(name, uuid, None, 2)
    }

    /// [`Server::join_without_network`] with the packets the player gets going to `sink`
    /// (what its client would receive).
    pub fn join_into_sink(
        &mut self,
        name: &str,
        uuid: u128,
        sink: Arc<dyn hybrid_game::player::PacketSink>,
    ) -> hybrid_protocol::InboundSender {
        self.join_unread(name, uuid, Some(sink), 2)
    }

    /// [`Server::join_without_network`] (or [`Server::join_into_sink`] with `sink`) of a client
    /// that asks for `view_distance` chunks (`ClientInformation.viewDistance`).
    pub fn join_with_view_distance(
        &mut self,
        name: &str,
        uuid: u128,
        sink: Option<Arc<dyn hybrid_game::player::PacketSink>>,
        view_distance: u8,
    ) -> hybrid_protocol::InboundSender {
        self.join_unread(name, uuid, sink, view_distance)
    }

    /// [`Server::join_with_view_distance`] of a player whose saved data puts it into
    /// `dimension` at `pos` facing `rot` (yaw, pitch), like a player that left there.
    pub fn join_in_dimension(
        &mut self,
        name: &str,
        uuid: u128,
        sink: Option<Arc<dyn hybrid_game::player::PacketSink>>,
        view_distance: u8,
        (dimension, pos, rot): (&str, [f64; 3], [f32; 2]),
    ) -> hybrid_protocol::InboundSender {
        let saved = hybrid_storage::player_data::PlayerData {
            pos,
            rotation: rot,
            dimension: dimension.to_owned(),
            ..Default::default()
        };
        self.join_saved(name, uuid, sink, view_distance, Some(saved), None)
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Server {
    /// [`Server::join_without_network`].
    pub(super) fn join_unread(
        &mut self,
        name: &str,
        uuid: u128,
        sink: Option<Arc<dyn hybrid_game::player::PacketSink>>,
        view_distance: u8,
    ) -> hybrid_protocol::InboundSender {
        self.join_saved(name, uuid, sink, view_distance, None, None)
    }

    /// [`Server::join_with_view_distance`] of a new player (no saved data) placed at `pos`
    /// facing `rot` (yaw, pitch) in `dimension`: its spawn chunks load there, not around the
    /// world spawn, like the parity recorder's player that joins without `PrepareSpawnTask`.
    pub fn join_new_at(
        &mut self,
        name: &str,
        uuid: u128,
        sink: Option<Arc<dyn hybrid_game::player::PacketSink>>,
        view_distance: u8,
        (dimension, pos, rot): (&str, [f64; 3], [f32; 2]),
    ) -> hybrid_protocol::InboundSender {
        let at = crate::players::SpawnAt {
            dimension: dimension.to_owned(),
            pos: hybrid_base::Vec3::new(pos[0], pos[1], pos[2]),
            rot: (rot[0], rot[1]),
        };
        self.join_saved(name, uuid, sink, view_distance, None, Some(at))
    }

    /// [`Server::join_unread`] with the player's `saved` data.
    pub(super) fn join_saved(
        &mut self,
        name: &str,
        uuid: u128,
        sink: Option<Arc<dyn hybrid_game::player::PacketSink>>,
        view_distance: u8,
        saved: Option<hybrid_storage::player_data::PlayerData>,
        spawn_at: Option<crate::players::SpawnAt>,
    ) -> hybrid_protocol::InboundSender {
        /// A connection nobody reads.
        struct Unread;
        impl hybrid_game::player::PacketSink for Unread {
            fn send_body(&self, _: Vec<u8>) -> bool {
                true
            }
            fn send_shared(&self, _: &Arc<hybrid_protocol::SharedPacket>) -> bool {
                true
            }
            fn close(&self) {}
            fn is_closed(&self) -> bool {
                false
            }
            fn latency_ms(&self) -> u32 {
                0
            }
        }
        // As many packets as the server handles in one tick: a scenario that queues more in a
        // tick fails at `try_send` instead of having the rest handled a tick late.
        let (tx, inbound) = hybrid_protocol::inbound_queue(crate::players::PACKETS_PER_TICK);
        let arrival = crate::players::Arrival {
            uuid,
            profile: hybrid_game::player::GameProfile {
                name: name.to_owned(),
                properties: Vec::new(),
            },
            client: hybrid_game::player::ClientInformation {
                view_distance,
                ..Default::default()
            },
            game_mode: hybrid_config::GameMode::Survival,
            sink: sink.unwrap_or_else(|| Arc::new(Unread)),
            inbound,
            memory_connection: true,
            virtual_connection: true,
            saved,
            stats: None,
            advancements: None,
            address: "harness".to_owned(),
            inbox: Arc::new(Mutex::new(hybrid_game::player::ChatInbox::default())),
            transferred: false,
            details: None,
            spawn_at,
        };
        self.place_new_player(arrival, std::net::SocketAddr::from(([127, 0, 0, 1], 0)));
        tx
    }
}
