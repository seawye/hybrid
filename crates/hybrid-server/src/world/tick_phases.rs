//! The phases of [`ServerWorld::tick`], split off to keep it readable; they run in this order.

use hybrid_data::names;
use hybrid_platform::time::Instant;
use std::sync::Arc;

use hybrid_game::level::{Phases, TileRun};
use hybrid_game::survival::{Difficulty, Rule};

use super::{ServerWorld, TickContext, effective_spawn, tickets};

impl ServerWorld {
    /// The players' packets, then the plugins' tasks: the first part of [`ServerWorld::tick`].
    /// Returns when the tick started.
    #[inline]
    pub(super) fn tick_network_in(&mut self, ctx: &mut TickContext<'_>) -> Instant {
        let started = self.network_in_ahead(ctx);
        self.network_in_rest(ctx);
        started
    }

    /// [`ServerWorld::tick_network_in`] up to the chat messages and commands of the tick's
    /// packets, which run before the other packets. Returns when the tick started.
    fn network_in_ahead(&mut self, ctx: &mut TickContext<'_>) -> Instant {
        debug_assert_eq!(ctx.world, self.id);
        if self.survival.compute.is_none() {
            self.survival.compute = Some(ctx.compute.clone());
        }
        self.level.entities.elsewhere.set_tick(ctx.tick);
        self.place_ready_spawns(ctx.global, ctx.frame);
        if self.memory_released && self.level.entities.all_players().next().is_some() {
            // Players are back: the generator is built ahead, off the tick.
            self.prepare_generator();
        }
        let plugins = ctx.global.plugin.plugins.clone();
        let positions = plugins
            .wants(hybrid_abi::events::event::PLAYERS_MOVED)
            .then(|| self.player_positions());
        self.profiling = ctx.global.diagnostics.stats.profiler.is_active();
        self.mobs.profiling = self.profiling;
        if self.profiling || self.level.timings.is_some() {
            self.begin_profile_tick();
        }
        let started = hybrid_platform::time::now();
        self.session_duties(ctx.global);
        let protection = self.players.level_spawn_protection(ctx.global, &self.level);
        if self.level.settings.spawn_protection != protection {
            self.level.settings.spawn_protection = protection;
        }
        self.moved_from = positions;
        self.level.set_game_time(ctx.packet_time);
        self.players
            .begin_input(&mut self.level, ctx.global, ctx.frame, self.id);
        started
    }

    /// The rest of [`ServerWorld::tick_network_in`]: the other packets, then the plugins'
    /// tasks.
    fn network_in_rest(&mut self, ctx: &mut TickContext<'_>) {
        let positions = self.moved_from.take();
        self.handle_player_packets(ctx, false);
        self.players_moved(ctx, positions);
        lap!(self, NetworkIn);
        let frame = Arc::clone(&self.frame);
        crate::plugins::chunks::report_saved(self, &*frame);
        let plugins = ctx.global.plugin.plugins.clone();
        plugins.run_world_tasks(&mut crate::plugins::PluginWorld(self, &*frame), ctx.tick);
        lap!(self, Plugins);
    }

    /// A phase boundary: the plugin writes queued in the phase that a step's level could not
    /// make (they need the world's ports) apply here with the whole world, then the threads
    /// that wait for the world get it (`docs/architecture/plugin-world-access.md`). In
    /// sequential mode the other worlds, which do not tick now, serve theirs as well.
    pub(super) fn plugin_phase_end(&mut self, ctx: &mut TickContext<'_>) {
        self.apply_plugin_writes(ctx);
        let (global, time) = (ctx.global, ctx.global.world.level.game_time());
        ctx.each_other_world(|other| other.serve_plugin_calls(global, Some(time)));
    }

    /// This world's part of [`Self::plugin_phase_end`].
    fn apply_plugin_writes(&mut self, ctx: &TickContext<'_>) {
        // Without queued writes or waiting threads one relaxed load; no slot without plugins.
        if self.level.plugin_phase_due()
            && let Some(slot) = crate::plugins::world_slot(ctx.global, self.id)
        {
            let frame = Arc::clone(&self.frame);
            slot.safe_point(&mut crate::plugins::PluginWorld(self, &*frame), true, None);
        }
    }

    /// Lends this world whole to the threads that wait for it (H): between ticks, and in the
    /// stretches of a tick without a phase boundary. `time`: the game time of another world's
    /// tick, which this world runs on then (`DerivedLevelData`).
    pub(crate) fn serve_plugin_calls(&mut self, global: &crate::global::Global, time: Option<i64>) {
        let Some(slot) =
            crate::plugins::world_slot(global, self.id).filter(|s| s.handover.pending())
        else {
            return;
        };
        if let Some(time) = time {
            self.level.set_game_time(time);
        }
        let frame = Arc::clone(&self.frame);
        slot.handover
            .serve(&mut crate::plugins::PluginWorld(self, &*frame), true);
    }

    /// The plugins' `PLAYERS_MOVED` of the players that moved since `before`.
    fn players_moved(&mut self, ctx: &TickContext<'_>, before: Option<Vec<(u128, [f64; 3])>>) {
        let Some(before) = before else {
            return;
        };
        let moves: Vec<(u128, [f64; 3], [f64; 3])> = self
            .player_positions()
            .into_iter()
            .filter_map(|(uuid, to)| {
                let (_, from) = before.iter().find(|(u, _)| *u == uuid)?;
                (*from != to).then_some((uuid, *from, to))
            })
            .collect();
        lap!(self, NetworkIn);
        let plugins = ctx.global.plugin.plugins.clone();
        let frame = Arc::clone(&self.frame);
        plugins.players_moved(&mut crate::plugins::PluginWorld(self, &*frame), &moves);
        lap!(self, Plugins);
    }

    /// The players' queued packets through their handlers, with what the handlers change of
    /// the world at once (part of [`ServerWorld::tick_network_in`]). `resume`: only the
    /// packets that waited for the players' entity actions.
    fn handle_player_packets(&mut self, ctx: &mut TickContext<'_>, resume: bool) {
        // Vanilla handles every world's packets between ticks: on the time before the overworld
        // advances it, also where the overworld's tick already moved this level onto the new
        // time (`TickContext::with_other_levels`).
        self.level.set_game_time(ctx.packet_time);
        self.players.handle_packets(
            &mut self.level,
            &self.rules,
            ctx.runs_normally,
            ctx.global,
            ctx.frame,
            self.id,
            ctx.compute,
            resume,
        );
        self.pair_added(ctx.global, ctx.frame);
        self.move_tickets_after_packets();
        // `handleTestInstanceBlockAction` of the players' packets.
        crate::commands::gametest::handle_actions(&mut crate::commands::Env {
            frame: &*self.frame,
            level: &mut self.level,
            global: &ctx.global.parts(),
            world: self.id,
            others: hybrid_command_exec::OtherLevels::none(),
        });
    }

    /// What the handled packets left for the world: the moves, the entity actions and the
    /// respawns (part of [`ServerWorld::tick_level_state`]). Packets that waited for the
    /// entity actions (an inventory change after a queued item use) follow in the same tick,
    /// as Vanilla handles each packet in order, with what they leave in turn.
    fn apply_player_actions(&mut self, ctx: &mut TickContext<'_>) {
        self.apply_player_actions_once(ctx);
        for _ in 0..hybrid_game::player::RESUME_ROUNDS {
            if !self.players.waiting() {
                break;
            }
            let positions = ctx
                .global
                .plugin
                .plugins
                .wants(hybrid_abi::events::event::PLAYERS_MOVED)
                .then(|| self.player_positions());
            self.handle_player_packets(ctx, true);
            self.players_moved(ctx, positions);
            self.apply_player_actions_once(ctx);
        }
    }

    /// [`ServerWorld::apply_player_actions`] of the packets handled so far.
    fn apply_player_actions_once(&mut self, ctx: &mut TickContext<'_>) {
        self.survival
            .moves(&mut self.level, ctx.global, ctx.frame, &self.dimension);
        self.post_player_game_events();
        let mut actions = crate::mobs::PlayerActions::take(&mut self.level);
        while !actions.is_empty() {
            // Writes that wait for the whole world (a spawn) apply between two actions too.
            self.apply_plugin_writes(ctx);
            self.mobs.player_actions(
                &mut actions,
                &mut self.level,
                &mut self.survival,
                ctx.global,
                ctx.frame,
                &self.dimension,
            );
        }
        // `handleAttack`, `handleInteract`: their game events reach the listeners at once, so
        // a sculk sensor picks the vibration in this tick's block entity tick.
        self.post_survival_game_events();
        self.pair_added(ctx.global, ctx.frame);
        for (id, by_plugin) in self.players.take_respawns() {
            self.respawn(ctx, id, by_plugin);
        }
    }

    /// The players' queued packets handled now, between ticks, as Vanilla handles each packet
    /// when it arrives (parity harness): the handlers, then what they left for the world. The
    /// next tick finds their queues empty.
    #[cfg(feature = "test-support")]
    pub(crate) fn handle_packets_between_ticks(&mut self, ctx: &mut TickContext<'_>) {
        // No joint input phase follows that the packets could wait for.
        super::clear_shared_input(ctx.global);
        self.handle_player_packets(ctx, false);
        self.apply_player_actions(ctx);
        // A respawn creates a new player after the movement packets moved existing tickets.
        self.update_player_tickets(tickets::spectators_generate_chunks(&self.level));
    }

    /// `MinecraftServer.forceGameTimeSynchronization` (every 20 ticks): Vanilla handles the
    /// players' packets between ticks and runs the functions before it, so what they made goes
    /// out first.
    fn send_time_sync(&mut self, ctx: &TickContext<'_>) {
        crate::world_updates::WorldUpdates::send_events(
            &mut self.level,
            ctx.global,
            ctx.frame,
            self.id,
        );
        let sync = ctx
            .global
            .world
            .level
            .time_sync
            .load(std::sync::atomic::Ordering::Relaxed);
        if sync != i64::MIN {
            let packet = hybrid_protocol::SharedPacket::of(&crate::survival::game_time_sync(sync));
            for (_, player) in self.level.entities.all_players() {
                player.connection.sink.send_shared(&packet);
            }
        }
    }

    /// The players as this tick ends, for the plugin callbacks of the other worlds until the
    /// next tick ends (only while plugins listen to events).
    pub(super) fn publish_player_values(&self, ctx: &TickContext<'_>) {
        if !ctx.global.plugin.plugins.listens() {
            return;
        }
        let Some(generation) = ctx.global.world.dimensions.generation(self.id) else {
            return;
        };
        let entities = &self.level.entities;
        for (id, player) in entities.all_players() {
            if let Some(values) =
                hybrid_plugin_bridge::player_values(entities, id, self.id.0, generation)
            {
                player.connection.presence.publish_values(ctx.tick, values);
            }
        }
    }

    /// The world's first part of the joint input phase: the joins and the tick's chat
    /// messages and commands; what plugins listen to waits for the server
    /// ([`WorldPlayers::take_joint`](crate::players::WorldPlayers::take_joint)).
    pub(crate) fn shared_input_ahead(&mut self, ctx: &mut TickContext<'_>) {
        self.phase.start();
        self.players.set_joint(true);
        self.input_started = Some(self.network_in_ahead(ctx));
        self.players.set_joint(false);
    }

    /// The world's second part of the joint input phase: the other packets and what they
    /// leave for the world.
    pub(crate) fn shared_input_rest(&mut self, ctx: &mut TickContext<'_>) {
        self.players.set_joint(true);
        self.network_in_rest(ctx);
        self.tick_actions(ctx);
        self.players.set_joint(false);
        lap!(self, Players);
        let started = self
            .input_started
            .take()
            .unwrap_or_else(hybrid_platform::time::now);
        self.input_time = Some(started.elapsed());
    }

    pub(super) fn tick_actions(&mut self, ctx: &mut TickContext<'_>) {
        self.survival.tick_time = (ctx.runs_normally && self.id.0 != 0).then(|| ctx.level_time());
        self.apply_player_actions(ctx);
    }

    /// Travel, functions, time sync, weather, scheduled ticks and raids.
    #[inline]
    pub(super) fn tick_level_state(&mut self, ctx: &mut TickContext<'_>) {
        self.tick_travel(ctx.global);
        lap!(self, Players);
        if self.id.0 == 0 && ctx.runs_normally {
            // `ServerFunctionManager.tick`: the data pack functions run as the server in the
            // overworld before the clocks and the worlds tick.
            ctx.with_other_levels(|others| {
                crate::commands::tick_functions(
                    &mut self.level,
                    &ctx.global.parts(),
                    &**ctx.frame,
                    self.id,
                    others,
                );
            });
            lap!(self, Functions);
        }
        self.send_time_sync(ctx);
        let (level, survival, dim) = (&mut self.level, &mut self.survival, &self.dimension);
        self.mobs
            .flush_dragon_events(level, survival, ctx.global, ctx.frame, dim);
        // The rules block behaviour reads (sculk shriekers).
        let values = Arc::clone(&self.level.values);
        self.level.settings.peaceful = values.difficulty() == Difficulty::Peaceful;
        self.level.settings.spawn_wardens = values.rules.bool(Rule::SPAWN_WARDENS);
        self.level.set_handling_tick(true);
        if ctx.runs_normally {
            // `advanceWeatherCycle`, then `tickTime`: the overworld advances the shared game
            // time, every world runs on it. The world border moves first.
            self.level.tick_border();
            self.survival
                .tick_level(&mut self.level, ctx.global, &self.dimension);
            self.level.set_weather(self.survival.weather);
            self.level.settings.apply_game_rules(&values.rules);
            self.skip_night(ctx.global);
            self.mobs.update_environment(
                &mut self.level,
                &self.survival,
                ctx.global,
                &self.dimension,
            );
            crate::mobs::update_level_facts(&mut self.level, ctx.global, &self.dimension);
            let level = &mut self.level;
            // Not the shared time: with the worlds ticking in parallel, the overworld may not
            // have advanced it yet when another world gets here.
            level.set_game_time(ctx.level_time());
            if let Some(mobs) = &self.mobs.structure_mobs {
                mobs.publish(level);
            }
            if self.id.0 == 0 {
                ctx.with_other_levels(|others| {
                    crate::commands::tick_scheduled(
                        level,
                        &ctx.global.parts(),
                        &**ctx.frame,
                        self.id,
                        others,
                    );
                });
            }
            lap!(self, WorldState);
            // Command blocks run here: `execute in` continues in the other world at once.
            ctx.lend_other_levels(&self.lent, || self.level.run_scheduled_ticks());
            lap!(self, BlockTicks);
            // `raids.tick`.
            self.mobs.tick_raids(
                &mut self.level,
                &mut self.survival,
                ctx.global,
                ctx.frame,
                &self.dimension,
            );
            lap!(self, Raids);
        }
    }

    /// The chunk source: tickets, spawning and random ticks.
    #[inline]
    pub(super) fn tick_chunk_source(&mut self, ctx: &mut TickContext<'_>) {
        self.update_player_tickets(tickets::spectators_generate_chunks(&self.level));
        let level = &mut self.level;
        // `/save-off` (`ServerLevel.noSave`): chunks without tickets stay loaded.
        level.chunks.set_no_save(
            !ctx.global
                .world
                .level
                .auto_save
                .load(std::sync::atomic::Ordering::Relaxed),
        );
        if ctx.runs_normally {
            // `ServerChunkCache.tick`: tickets that time out go first.
            level.chunks.purge_stale_tickets();
        }
        let pregen = self.pregen.is_some();
        if pregen {
            crate::operator::pregen::admit(self, ctx.global);
        }
        let frame = Arc::clone(&self.frame);
        crate::plugins::tick_chunk_runtime(self, &*frame);
        if pregen {
            crate::operator::pregen::collect(self);
        }
        self.level.post_process();
        lap!(self, Chunks);
        let level = &mut self.level;
        if ctx.runs_normally {
            let (spawn, _) = effective_spawn(level, self.players.level.spawn);
            let spawn_point = (self.dimension == names::dimension::OVERWORLD)
                .then(|| hybrid_base::BlockPos::containing(spawn.x, spawn.y, spawn.z));
            // `performance.parallel-chunk-ticks`: spawning and random ticks run per tile on the
            // compute pool; off, or with one phase thread, both keep Vanilla's serial order.
            let compute = ctx.compute;
            let fork = move |n: usize, job: &(dyn Fn(usize) + Sync)| compute.for_each(n, job);
            let parallel = &self.rules.parallel_chunk_ticks;
            let tiles = (parallel.enabled && compute.phase_threads() > 1).then(|| TileRun {
                size: i32::from(parallel.tile_size),
                min_chunks: hybrid_game::level::MIN_CHUNKS,
                fork: &fork,
                threads: compute.phase_threads(),
                costs: Some(&self.tile_costs),
            });
            // `performance.threads.tick-phases`: the read-only parts of both in parallel.
            let phases = Phases {
                threads: compute.phase_threads(),
                fork: &fork,
            };
            self.mobs.spawn(level, spawn_point, tiles.as_ref(), &phases);
            lap!(self, Spawning);
            match &tiles {
                Some(run) => level.tick_chunks_tiled(&mut self.scratch, run),
                None => level.tick_chunks(&mut self.scratch, &phases),
            }
            lap!(self, RandomTicks);
            self.mobs.custom_spawn(level, ctx.global, &self.dimension);
        }
        self.updates.chunk_source_tick(level);
        lap!(self, Chunks);
    }

    /// Entity tracking, block events, the entities and block entities.
    #[inline]
    pub(super) fn tick_entity_phase(&mut self, ctx: &mut TickContext<'_>) {
        // `ServerChunkCache.tick` → `ChunkMap.tick`: the tracker pairs before the block events
        // and the entities tick.
        let plugins = &ctx.global.plugin.plugins;
        self.level
            .entities
            .drain_gone_network_ids(|gone| plugins.forget_viewed_entities(gone));
        self.track_entities(ctx.compute, ctx.global, ctx.frame);
        lap!(self, Tracking);
        if ctx.runs_normally {
            self.level.run_block_events();
            lap!(self, BlockEvents);
        }
        self.level.set_handling_tick(false);
        if ctx.runs_normally {
            self.ticks += 1;
            {
                // Command block minecarts.
                let (global, frame) = (ctx.global, ctx.frame);
                let lent = Arc::clone(&self.lent);
                // What the walk adds pairs after it (`Entities::pause_pairing`).
                self.level.entities.pause_pairing(true);
                ctx.lend_other_levels(&lent, || self.tick_entities(global, frame));
                self.level.entities.pause_pairing(false);
            }
            self.entity_travel(ctx);
            lap!(self, Entities);
            self.level.tick_block_entities();
            crate::scoreboard::entities_destroyed(&ctx.global.parts(), &mut self.level.entities);
            // Removed player NPCs leave the clients' player infos.
            if self.level.entities.has_npcs_gone() {
                for uuid in self.level.entities.take_npcs_gone() {
                    crate::border::broadcast_world(
                        self.level.entities.all_players(),
                        &hybrid_game::player::player_info_remove(uuid),
                    );
                }
            }
            lap!(self, BlockEntities);
            // `GameTestTicker.tick` for this world's tests.
            crate::commands::gametest::tick(&mut crate::commands::Env {
                frame: &*self.frame,
                level: &mut self.level,
                global: &ctx.global.parts(),
                world: self.id,
                others: hybrid_command_exec::OtherLevels::none(),
            });
            self.mobs.apply_magic_hurts(
                &mut self.level,
                &mut self.survival,
                ctx.global,
                &self.dimension,
            );
        } else {
            // `isEntityFrozen` never freezes players: their `ServerPlayer.tick` runs.
            let walk = self.players.walk(ctx.global, &self.dimension, &self.level);
            let players: Vec<_> = self
                .level
                .entities
                .all_players()
                .map(|(id, _)| id)
                .collect();
            let mut ents = std::mem::take(&mut self.level.entities);
            for id in players {
                walk.tick(&mut self.level, &mut ents, id);
            }
            self.level.entities = ents;
        }
        // `entityManager.tick()`: entities of chunks that became visible since the last tick load
        // now, those of synchronous loads since the last tick with the next one.
        self.level.tick_entity_manager();
        lap!(self, Entities);
    }

    /// The players' ticks with the portals they reach.
    #[inline]
    pub(super) fn tick_player_ticks(&mut self, ctx: &mut TickContext<'_>) {
        let mut portals = std::mem::take(&mut self.portal_requests);
        // The omen effects see the village and raids at the players (they tick without the
        // level); raid omens that ran out start their raids right after the players' ticks.
        self.level.flush_poi_changes();
        hybrid_game::raid::update_omen_views(&mut self.level.entities);
        {
            // `Player.tick`'s sleep part; the sleeping player list follows joins, leaves and
            // game mode changes.
            let hooks = crate::plugins::hooks(ctx.global, &self.dimension);
            hybrid_game::survival::update_sleeping_player_list(&mut self.level);
            hybrid_game::survival::tick_players(&mut self.level, &hooks);
        }
        // `applyEffectsFromBlocks` in the players' `aiStep`: Vanilla ticks the players in the
        // connection tick after the level tick, on the new game time.
        self.players_inside_blocks(ctx.compute);
        self.mark_departing(true);
        self.survival.do_tick(
            &mut self.level,
            self.mobs.cx_mut(),
            ctx.global,
            ctx.frame,
            &self.dimension,
            &mut portals,
        );
        self.mark_departing(false);
        // `BrushItem.onUseTick` in the players' `updateUsingItem`, after this tick's use tick.
        hybrid_game::player::using::tick_brushes(&mut self.level);
        self.mobs.after_player_ticks(
            &mut self.level,
            &mut self.survival,
            ctx.global,
            ctx.frame,
            &self.dimension,
        );
        // Where the players are, for the projectiles of the other worlds' next tick.
        hybrid_game::presence::publish(&self.level.entities, self.id.0, ctx.tick);
        let dimensions = &ctx.global.world.dimensions;
        if dimensions.players_wanted(self.id) {
            let players = hybrid_game::presence::positions(&self.level.entities).collect();
            dimensions.publish_players(self.id, players);
        }
        self.mobs.tick_player_items(
            &mut self.level,
            &mut self.survival,
            ctx.global,
            ctx.frame,
            &self.dimension,
        );
        self.start_pending_raids(ctx.global);
        for pos in portals.gateways.drain(..) {
            let state = self.level.block(pos);
            hybrid_game::block::trigger_gateway_cooldown(&mut self.level, pos, state);
        }
        for &(id, kind, entry) in &portals.travels {
            self.go_through_portal(ctx, id, kind, entry);
        }
        self.mark_portal_leavers(portals.travels.drain(..).map(|(id, ..)| id));
        self.portal_requests = portals;
        self.after_player_ticks(ctx.global, ctx.frame);
        lap!(self, PlayerTicks);
    }
}
