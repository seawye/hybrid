//! Joining players and their incoming packets.

use super::{
    AHEAD_PART, Arrival, PACKETS_PER_TICK, SpawnProtection, WorldBlocks, WorldPlayers, actor_of,
    arrival, body_of, chunk_of, game_mode, works_ahead,
};
use crate::blocks::WorldLevel;
use crate::compute::Compute;
use crate::global::Global;
use crate::player_list::Uuid;
use arrival::{load_motion, load_post_effects, load_tags};
use game_mode::game_mode_by_id;
use hybrid_base::hash::FxHashSet;
use hybrid_base::{BlockPos, ChunkPos, Vec3};
use hybrid_config::{GameMode, WorldRules};
use hybrid_game::advancements::PlayerAdvancements;
use hybrid_game::entities::{Entities, PERSISTENT_DATA};
use hybrid_game::inventory::{Drop, PlayerInventory};
use hybrid_game::item::ItemStack;
use hybrid_game::level::Level;
use hybrid_game::player::{
    self, Actor, Body, ChatContext, ChunkView, Connection, EQUIPMENT_SLOTS, Handled, MoveContext,
    PacketSink, PlayContext, PlayerData, PlayerState, Swing, effective_view_distance, throw_item,
};
use hybrid_game::stats::{Stat, StatType, StatsCounter, custom};
use hybrid_game::survival::Survival;
use hybrid_nbt::Tag;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::{
    ContainerSetSlot, SetChunkCacheRadius, SetHeldSlot, SetSimulationDistance, SwingAnimation,
};
use hybrid_protocol::packets::play::serverbound::Hand;
use hybrid_protocol::text::style;
use hybrid_world::entity::{Dimensions, EntityFlags, EntityId, Rotation};
use std::sync::Arc;

impl WorldPlayers {
    /// `placeNewPlayer`: spawns the player and sends the join sequence. The player is already
    /// in the global player list. `fresh_spawn` is where a new player lands.
    #[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
    pub(crate) fn join(
        &mut self,
        entities: &mut Entities,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        world: crate::world::WorldId,
        arrival: Arrival,
        fresh_spawn: Option<Vec3>,
        weather: &[hybrid_protocol::packets::play::clientbound::GameEvent],
        state: &player::LevelPackets,
    ) {
        let mut arrival = arrival;
        // Visitors of the former creative forks get their game mode from before back.
        if let Some(mode) = frame.operator.retired.take_game_mode(arrival.uuid) {
            arrival.game_mode = mode;
        }
        // A new `Player` keeps `enchantmentSeed` 0 (only a load draws one), like Vanilla.
        let mut survival = arrival
            .saved
            .as_ref()
            .map_or_else(Survival::default, |saved| Survival::load(&saved.other));
        // `loadGameTypes` → `updatePlayerAbilities`: creative keeps the saved flying state.
        survival.update_abilities(arrival.game_mode);
        let (pos, rot, on_ground) = match &arrival.saved {
            Some(saved) => (
                Vec3::new(saved.pos[0], saved.pos[1], saved.pos[2]),
                (saved.rotation[0], saved.rotation[1]),
                saved.on_ground,
            ),
            None => match &arrival.spawn_at {
                Some(at) => (at.pos, at.rot, true),
                None => (
                    fresh_spawn.unwrap_or(self.level.spawn.0),
                    (self.level.spawn.1, 0.0),
                    true,
                ),
            },
        };
        let center = chunk_of(pos);
        let view_distance = effective_view_distance(&arrival.client, self.view_distance);
        let sink = arrival.sink;
        let name = arrival.profile.name.clone();
        let resumed = arrival.details.as_ref().and_then(|d| d.resumed());
        let inventory = arrival
            .saved
            .as_ref()
            .map(|saved| PlayerInventory::load(&saved.other))
            .unwrap_or_default();
        let post_effects = arrival
            .saved
            .as_ref()
            .map(|saved| load_post_effects(&saved.other))
            .unwrap_or_default();
        let (stats, mut advancements, recipe_book) = load_progress(
            global,
            arrival.uuid,
            arrival.saved.as_ref(),
            arrival.stats.as_deref(),
            arrival.advancements.as_deref(),
            &name,
        );
        advancements.done_gate = Some(crate::progress::done_gate(
            Arc::downgrade(&frame.global),
            name.clone(),
            arrival.uuid,
        ));
        self.store
            .joined(arrival.uuid, arrival.saved.as_ref(), &arrival.profile.name);
        global
            .roster
            .access
            .remember_user(arrival.uuid, &arrival.profile.name);
        let saved = arrival.saved.as_ref().map(|saved| &saved.other);
        let (previous_game_mode, tags, persistent, motion) =
            load_saved_extras(global, arrival.uuid, saved);
        let mut data = PlayerData {
            stats,
            advancements,
            recipe_book,
            inventory,
            last_equipment: std::array::from_fn(|_| ItemStack::EMPTY),
            profile: arrival.profile,
            game_mode: arrival.game_mode,
            previous_game_mode,
            client: arrival.client,
            chunk_view: ChunkView {
                center,
                view_distance,
            },
            connection: Connection::new(
                Arc::clone(&sink),
                arrival.inbound,
                pos,
                arrival.memory_connection,
                arrival.virtual_connection,
                &global.roster.chat,
                Arc::clone(&arrival.inbox),
            ),
            survival,
            post_effects,
        };
        // Published for the other worlds through the player list entry.
        if let Some((_, presence)) = global.roster.players.presence(Uuid(arrival.uuid)) {
            data.connection.presence = presence;
        }
        data.connection.paper.transferred = arrival.transferred;
        let id = entities.spawn_player(
            &global.roster.network_ids,
            arrival.uuid,
            pos,
            Rotation {
                y_rot: rot.0,
                x_rot: rot.1,
                y_head_rot: rot.0,
            },
            data,
        );
        entities.set_tags(id, tags);
        entities.set_persistent_data(id, persistent);
        entities.record_player_origin(id);
        let Some(mut entity) = entities.store.get_mut(id) else {
            return;
        };
        entity.set_flags(EntityFlags::ON_GROUND, on_ground);
        entity.set_velocity(motion);
        // A new `ServerPlayer`'s values (its health) are dirty until the tracker sends them.
        entity.mark_data_dirty();
        let network_id = entity.as_ref().network_id().0;
        let mut body = body_of(entities, id);
        let Some(player) = entities.player_mut(id) else {
            return;
        };
        let info = JoinInfo {
            world,
            uuid: arrival.uuid,
            name: &name,
            address: &arrival.address,
            network_id,
            sink: &sink,
            resumed,
            pos,
            rot,
            transferred: arrival.transferred,
            center,
            view_distance,
            state,
            weather,
        };
        self.send_login(global, player, &info);
        self.send_join(global, frame, player, &mut body, &info);
    }

    /// The login part of `placeNewPlayer` ([`WorldPlayers::join`]): the log line, the login,
    /// difficulty and abilities packets.
    fn send_login(&self, global: &Global, player: &PlayerData, info: &JoinInfo<'_>) {
        let network_id = info.network_id;
        log::info!(
            "{}[{}] logged in with entity id {network_id} at ({}, {}, {})",
            style::console(style::NAME, info.name),
            info.address,
            info.pos.x,
            info.pos.y,
            info.pos.z
        );
        arrival::initial_client_options(
            global,
            self.level.dimension.as_str(),
            info.uuid,
            &player.client,
        );
        let rules = global.world.level.rules().clone();
        player::send_login(
            info.sink.as_ref(),
            &self.level,
            network_id,
            player,
            global.roster.chat.enforce_secure,
            &rules,
        );
        info.sink
            .send(&crate::survival::change_difficulty(&global.world.level));
        player::send_abilities(info.sink.as_ref(), &player.survival);
    }

    /// Finish placing the player and synchronize their initial view.
    fn send_join(
        &self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        player: &mut PlayerData,
        body: &mut Body,
        info: &JoinInfo<'_>,
    ) {
        let source = crate::commands::CommandSource::new(
            frame.shared(),
            crate::commands::SourceKind::Player {
                uuid: info.uuid,
                name: info.name.to_owned(),
                sink: Arc::clone(info.sink),
            },
            crate::commands::permission_level(&global.parts(), info.uuid),
            info.world,
            info.pos,
            info.rot,
            None,
        );

        let send_recipes = |player: &PlayerData| {
            info.sink.send(&SetHeldSlot {
                slot: i32::try_from(player.inventory.selected).unwrap_or(0),
            });
            let recipes = Arc::clone(
                &global
                    .world
                    .recipes_packet
                    .read()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
            info.sink.send_shared(&recipes);
        };
        let send_book = |player: &PlayerData| {
            let game = global.world.game();
            let (settings, book) = player.recipe_book.initial(Some(&game), &game.recipes.book);
            info.sink.send(&settings);
            info.sink.send(&book);
        };
        let send_level = || {
            player::send_level_info(
                info.sink.as_ref(),
                &self.level,
                info.state,
                &crate::survival::full_time_sync(&global.world.level),
                info.weather,
            );
        };
        if self.purpur_join {
            send_recipes(player);
            info.sink.send(&crate::commands::permission_event(
                info.network_id,
                source.level,
            ));
            send_book(player);
        } else {
            crate::commands::send_permissions(
                &global.parts(),
                info.sink.as_ref(),
                info.network_id,
                &source,
            );
        }
        crate::client_views::send_scoreboard(&**frame, info.sink.as_ref(), info.uuid);
        // `CustomBossEvents.onPlayerConnect`.
        let mut bars = Vec::new();
        global
            .systems
            .game
            .bossbars()
            .player_connected(info.uuid, &mut bars);
        for (_, packet) in bars {
            info.sink.send_shared(&packet);
        }
        if !self.purpur_join {
            announce_join(global, info);
        }
        let connection = &mut player.connection;
        connection
            .movement
            .teleport(body, info.pos, info.rot.0, info.rot.1, info.sink.as_ref());
        if !info.transferred {
            let data = global
                .edge
                .server_data
                .read()
                .map_or_else(|e| Arc::clone(&e.into_inner()), |d| Arc::clone(&d));
            info.sink.send_shared(&data);
        }
        if self.purpur_join {
            send_level();
            send_join_inventory(&mut player.inventory, info.sink.as_ref());
            announce_join(global, info);
        }
        // The tab list: everyone to the new player (itself included), the new player to everyone else.
        let entries = global.roster.players.info_entries_for(Uuid(info.uuid));
        info.sink.send(&player::player_info_add(&entries));
        if let Some(own) = entries.iter().find(|e| e.uuid == info.uuid) {
            global
                .roster
                .players
                .broadcast_info(&player::player_info_add([own]), Some(Uuid(info.uuid)));
        }
        if !self.purpur_join {
            send_level();
        }
        crate::client_views::joined(&**frame, info.sink.as_ref(), info.uuid);
        if self.purpur_join {
            info.sink.send(&SetChunkCacheRadius {
                radius: self.level.view_distance,
            });
            info.sink.send(&SetSimulationDistance {
                distance: self.level.simulation_distance,
            });
        }
        connection
            .chunks
            .update_view(info.center, info.view_distance, info.sink.as_ref());
        if self.purpur_join {
            send_level();
            crate::commands::send_post_effects(player);
            send_join_inventory(&mut player.inventory, info.sink.as_ref());
        } else {
            send_recipes(player);
            send_book(player);
            player.inventory.send_all(info.sink.as_ref());
        }
        for (last, slot) in player.last_equipment.iter_mut().zip(EQUIPMENT_SLOTS) {
            *last = player.inventory.equipment(slot).clone();
        }
        // The first `collectEquipmentChanges`: the equipment's attribute modifiers.
        player.survival.equipment_modifiers = hybrid_game::effect::attribute::Modifiers::default();
        if let Some(update) = hybrid_game::effect::player_equipment_update(
            Some(&*global.world.game()),
            info.network_id,
            player,
            true,
            &[],
        ) {
            info.sink.send(&update);
        }
        if self.purpur_join {
            info.sink
                .send(&crate::commands::tree_packet(&global.parts(), &source));
        } else if !player.post_effects.is_empty() {
            crate::commands::send_post_effects(player);
        }
    }

    /// Handles the queued packets of all players (Vanilla handles them between ticks), applies
    /// their effects to the entities and moves chunk views. `resume`: only the packets that
    /// waited for the players' entity actions, after the world ran them
    /// ([`WorldPlayers::waiting`]).
    #[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
    pub(crate) fn handle_packets(
        &mut self,
        level: &mut Level,
        rules: &WorldRules,
        runs_normally: bool,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        world: crate::world::WorldId,
        blocks: &mut WorldBlocks<'_>,
        compute: &Compute,
        resume: bool,
    ) {
        self.waiting = false;
        let (movement_check, elytra_movement_check) = {
            use hybrid_game::survival::Rule;
            let game_rules = global.world.level.rules();
            (
                game_rules.bool(Rule::PLAYER_MOVEMENT_CHECK),
                game_rules.bool(Rule::ELYTRA_MOVEMENT_CHECK),
            )
        };
        let ctx = MoveContext {
            runs_normally,
            rules: &rules.movement,
            no_wrong_move_check: false,
            no_physics: false,
            dims: Dimensions::of(hybrid_data::entity::ids::PLAYER),
            blocks: None,
            movement_check,
            too_fast_exempt: false,
            fall_distance: 0.0,
            fly_speed: 0.05,
            staying_on_surface: false,
            elytra_movement_check,
            ahead: None,
            allow_flight: global.world.allow_flight,
            may_fly: false,
            chunks: None,
            sleeping: false,
            fail_move: None,
            solids: None,
            resend_block: None,
        };
        let protection = self.spawn_protection(global, level);
        let dimension_name = self.level.dimension.clone();
        let dimension_name = dimension_name.as_str();
        // The player kind data leaves the level while the packets are handled, so the block
        // handlers can change the level (`setBlock` with its updates) meanwhile. Nothing in
        // between adds or removes players.
        if !resume {
            self.begin_input(level, global, frame, world);
        }
        let mut players = level.entities.lend_players();
        let ahead = !resume && self.collide_ahead(&mut players, level, ctx, compute);
        // The holders of leads (`FenceBlock.useWithoutItem` ties their mobs to fences).
        let lead_holders: FxHashSet<EntityId> =
            level.entities.all_leashes().map(|(_, h)| h).collect();
        level.begin_path_target_loan();
        let mut spectators = FxHashSet::default();
        for (id, player) in players.iter() {
            level.update_lent_path_target(id, player);
            if player.unseen() {
                spectators.insert(id);
            }
        }
        let mut tick = PacketTick {
            frame,
            rules,
            global,
            world,
            ctx,
            protection,
            dimension_name,
            lead_holders,
            spectators,
            ahead,
            resume,
            swings: Vec::new(),
        };
        // Vanilla sends the sounds, level events and particles of a packet while it handles
        // it, between what the handler sends its player directly.
        level.output().live.begin(
            players
                .iter()
                .map(|(id, p)| (id, std::sync::Arc::clone(&p.connection.sink))),
        );
        let peers = players.len() > 1 && crate::world::shared_input(global);
        for row in 0..players.len() {
            let Some(&id) = players.rows().0.get(row) else {
                continue;
            };
            let Ok(index) = u32::try_from(row) else {
                continue;
            };
            with_packet_player(level, &mut players, index, id, peers, |player, level| {
                if !resume || player.connection.waiting() {
                    self.handle_player(&mut tick, level, row, id, player);
                    level.update_lent_path_target(id, player);
                    self.waiting |= player.connection.waiting();
                }
            });
        }
        level.output().live.end();
        let swings = tick.swings;
        level.entities.restore_players(players);
        level.end_path_target_loan();
        hybrid_game::block::push_up_deferred(level);
        // The bed and anchor clicks, then `STOP_SLEEPING`.
        {
            let hooks = crate::plugins::hooks(global, dimension_name);
            hybrid_game::survival::run_block_uses(level, &hooks);
            let leaving: Vec<EntityId> = level
                .entities
                .all_players_mut()
                .filter_map(|(id, p)| std::mem::take(&mut p.connection.leave_bed).then_some(id))
                .collect();
            for id in leaving {
                hybrid_game::survival::stop_sleep_in_bed(level, id, false, true, &hooks);
            }
        }
        let entities = &mut level.entities;
        send_swings(entities, blocks.tracker, swings);
        for id in std::mem::take(&mut self.chatting) {
            self.chat_requests(level, global, frame, id, world);
        }
        for (id, reason) in std::mem::take(&mut self.leaving) {
            let how = match reason {
                Some(reason) => super::tick::Leave::Kick(reason),
                None => super::tick::Leave::Disconnected,
            };
            self.leave_now_or_joint(level, global, frame, id, how);
        }
        for id in std::mem::take(&mut self.reconfiguring) {
            self.leave_now_or_joint(level, global, frame, id, super::tick::Leave::Reconfigure);
        }
        if !resume {
            self.began = false;
            global
                .diagnostics
                .session
                .end_tick(world, &level.entities, global);
        }
    }

    /// The start of the tick's packets: the session recording's tick, then the chat messages
    /// and commands, which run before the other packets. Once per tick.
    pub(crate) fn begin_input(
        &mut self,
        level: &mut Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        world: crate::world::WorldId,
    ) {
        if std::mem::replace(&mut self.began, true) {
            return;
        }
        let dimension_name = self.level.dimension.clone();
        global.diagnostics.session.begin_tick(
            world,
            dimension_name.as_str(),
            &mut level.entities,
            global,
        );
        self.chat_ahead(level, global, frame, world);
    }

    /// The chat messages and commands of this tick's packets, handled and run before the
    /// other packets ([`hybrid_game::player::Connection::handle_chat_ahead`]).
    fn chat_ahead(
        &mut self,
        level: &mut Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        world: crate::world::WorldId,
    ) {
        let mut players = level.entities.lend_players();
        for (id, player) in players.iter_mut() {
            let Some(uuid) = level.entities.store.get(id).map(|e| e.uuid()) else {
                continue;
            };
            let chat = ChatContext {
                uuid,
                name: &player.profile.name,
                settings: &global.roster.chat,
            };
            player.connection.handle_chat_ahead(PACKETS_PER_TICK, chat);
            if !player.connection.chat.requests.is_empty() {
                self.chatting.push(id);
            }
        }
        level.entities.restore_players(players);
        for id in std::mem::take(&mut self.chatting) {
            self.chat_requests(level, global, frame, id, world);
        }
    }

    /// Some player's packets of this tick wait for its entity actions: the world runs them,
    /// then [`WorldPlayers::handle_packets`] with `resume`.
    pub(crate) fn waiting(&self) -> bool {
        self.waiting
    }

    /// One player's packets of [`WorldPlayers::handle_packets`] and what they change of its
    /// entity, its client options and chunk view.
    #[inline]
    fn handle_player(
        &mut self,
        t: &mut PacketTick<'_>,
        level: &mut Level,
        row: usize,
        id: EntityId,
        player: &mut PlayerData,
    ) {
        player.connection.play.fast_break_check = t.rules.digging.fast_break_check;
        player.connection.guard.immobile_check = t.rules.interaction.immobile_check;
        player.connection.guard.throttle = t.rules.interaction.throttle;
        let Some(entity) = level.entities.store.get(id) else {
            return;
        };
        let flags = entity.flags();
        let rot = entity.rot();
        let before = PlayerState {
            body: Body {
                pos: entity.pos(),
                velocity: entity.velocity(),
                y_rot: rot.y_rot,
                x_rot: rot.x_rot,
                on_ground: flags.contains(EntityFlags::ON_GROUND),
                horizontal_collision: false,
                fall_flying: flags.contains(EntityFlags::FALL_FLYING),
            },
            shift_key_down: flags.contains(EntityFlags::CROUCHING),
            sprinting: flags.contains(EntityFlags::SPRINTING),
            client: None,
            respawn: false,
            flying: player.survival.flying,
        };
        let mut state = before.clone();
        let mut actor = actor_of(
            &entity,
            player.game_mode,
            &player.survival,
            &player.inventory,
            t.global,
        );
        actor.respawn_here = player
            .survival
            .respawn
            .as_ref()
            .filter(|r| r.dimension == t.dimension_name)
            .map(|r| r.pos);
        actor.leads_mobs = t.lead_holders.contains(&id);
        let (aabb, dims) = (entity.aabb(), entity.dims());
        let may_fly = hybrid_game::player::may_fly(player);
        let me = PacketPlayer {
            row,
            id,
            uuid: entity.uuid(),
            aabb,
            dims,
            may_fly,
            actor,
        };
        let (handled, actor, hands) = self.play_packets(t, level, player, &me, &mut state);
        let global = t.global;
        global
            .diagnostics
            .session
            .packets(id, player, &level.entities, global);
        t.swings.extend(hands.into_iter().map(|h| (id, h)));
        let handled = idle_timeout(global, t.world, player, actor.uuid, handled);
        match handled {
            Handled::Ok => {}
            Handled::Disconnected => self.leaving.push((id, None)),
            Handled::Kick(reason) => self.leaving.push((id, Some(reason))),
            Handled::Reconfigure => self.reconfiguring.push(id),
        }
        hybrid_game::player::client_options(level, actor.uuid, &player.client, &state);
        self.apply_state(level, global, id, player, state, &before);
    }

    /// The packet handling of one player ([`WorldPlayers::handle_player`]): returns how it
    /// went, the actor as the handlers left it and the hand swings.
    #[inline]
    fn play_packets(
        &self,
        t: &mut PacketTick<'_>,
        level: &mut Level,
        player: &mut PlayerData,
        me: &PacketPlayer,
        state: &mut PlayerState,
    ) -> (Handled, Actor, Vec<(Hand, Swing)>) {
        let PacketPlayer {
            row,
            id,
            uuid,
            aabb,
            dims,
            may_fly,
            mut actor,
        } = *me;
        let global = t.global;
        let chat = ChatContext {
            uuid,
            name: &player.profile.name,
            settings: &global.roster.chat,
        };
        let op = actor.permission_level > 0;
        let protection = t.protection;
        let protected = |pos: BlockPos| protection.protects(pos, op);
        let mut drops: Vec<Drop> = Vec::new();
        let mut hands: Vec<(Hand, Swing)> = Vec::new();
        let player_uuid = chat.uuid;
        let mut level = WorldLevel {
            level: &mut *level,
            spectators: &t.spectators,
            actor: Some((id, aabb)),
            dimension: t.dimension_name,
        };
        let hooks =
            crate::plugins::hooks(global, self.level.dimension.as_str()).with_frame(t.frame);
        // `ServerPlayer.tick` before the player's packets and `doTick`: the inventory
        // listener notices what a plugin changed since the last tick (Paper's
        // `PlayerInventorySlotChangeEvent`) before `detectEquipmentUpdates`.
        let slot_change = hybrid_game::hooks::EventKind::InventorySlotChange;
        if hybrid_game::hooks::GameHooks::wants(&hooks, slot_change) {
            player
                .advancements
                .check_inventory(&player.inventory, Some((&hooks, player_uuid)));
        }
        let ctx = MoveContext {
            no_wrong_move_check: matches!(
                player.game_mode,
                GameMode::Spectator | GameMode::Creative
            ),
            no_physics: player.game_mode == GameMode::Spectator,
            dims,
            ahead: t.ahead.then(|| self.moves_ahead.get(row)).flatten(),
            may_fly,
            sleeping: player.survival.sleeping_pos.is_some(),
            fall_distance: player.survival.fall_distance,
            fly_speed: if player.survival.flying {
                player.survival.abilities.flying_speed
            } else {
                0.05
            },
            too_fast_exempt: t
                .ctx
                .rules
                .too_fast_exempts(&player.profile.name, player_uuid),
            ..t.ctx
        };
        let mut play = PlayContext {
            level: &mut level,
            inventory: &mut player.inventory,
            survival: Some(&mut player.survival),
            recipe_book: Some(&mut player.recipe_book),
            actor,
            data: &global.world.game(),
            spawn_protected: &protected,
            drops: &mut drops,
            swings: &mut hands,
            hooks: &hooks,
            stats: Some(std::cell::RefCell::new(&mut player.stats)),
            advancements: Some(&mut player.advancements),
            connection: Some(hybrid_game::hooks::LentConnection::new(
                &player.connection,
                state.flying,
            )),
        };
        let handled = if t.resume {
            player
                .connection
                .resume_packets(state, ctx, chat, &mut play)
        } else {
            player
                .connection
                .handle_packets(state, ctx, chat, &mut play, PACKETS_PER_TICK)
        };
        actor = play.actor;
        handle_drops(&mut play, &player.connection);
        (handled, actor, hands)
    }

    /// What one player's handled packets change of its entity, flying, client options,
    /// respawn, chat and chunk view ([`WorldPlayers::handle_player`]).
    #[inline]
    fn apply_state(
        &mut self,
        level: &mut Level,
        global: &Global,
        id: EntityId,
        player: &mut PlayerData,
        state: PlayerState,
        before: &PlayerState,
    ) {
        let Some(mut entity) = level.entities.store.get_mut(id) else {
            return;
        };
        let body = state.body;
        if body.pos != before.body.pos {
            entity.set_pos(body.pos);
        }
        if body.velocity != before.body.velocity {
            entity.set_velocity(body.velocity);
        }
        // By bits: a teleport turns -0.0 into 0.0, which `!=` would not see.
        if body.y_rot.to_bits() != before.body.y_rot.to_bits()
            || body.x_rot.to_bits() != before.body.x_rot.to_bits()
        {
            entity.set_rot(Rotation {
                y_rot: body.y_rot,
                x_rot: body.x_rot,
                y_head_rot: entity.as_ref().rot().y_head_rot,
            });
        }
        entity.set_flags(EntityFlags::ON_GROUND, body.on_ground);
        entity.set_flags(EntityFlags::SPRINTING, state.sprinting);
        player.survival.flying = state.flying;
        if state.shift_key_down != before.shift_key_down {
            // `setShiftKeyDown`; the pose follows in the player's tick
            // (`Player.updatePlayerPose`, with Bukkit's `EntityPoseChangeEvent`).
            entity.set_flags(EntityFlags::CROUCHING, state.shift_key_down);
        }
        if let Some(client) = state.client {
            if client.model_customisation != player.client.model_customisation
                || client.main_hand != player.client.main_hand
            {
                entity.mark_data_dirty();
            }
            global.roster.players.set_client_options(
                Uuid(entity.as_ref().uuid()),
                client.model_customisation,
                client.allows_listing,
            );
            player.client = client;
        }
        if state.respawn {
            self.respawns.push(id);
        }
        if !player.connection.chat.requests.is_empty() {
            self.chatting.push(id);
        }
        let view = ChunkView {
            center: chunk_of(body.pos),
            view_distance: player
                .connection
                .paper
                .view_distance(&player.client, self.view_distance),
        };
        if view != player.chunk_view {
            player.chunk_view = view;
            player.connection.chunks.update_view(
                view.center,
                view.view_distance,
                player.connection.sink.as_ref(),
            );
        }
    }

    /// Takes the players' packets of this tick and works out the collisions of their moves
    /// ahead, in parallel on the tick phase threads against the blocks as they are now
    /// ([`Connection::take_ahead`]); the handling in player order takes an answer only while
    /// the blocks are unchanged and collides anew otherwise, so every connection sees the same
    /// as with one thread. Only with several threads and enough players; returns whether it
    /// ran.
    ///
    /// [`Connection::take_ahead`]: hybrid_game::player::Connection::take_ahead
    fn collide_ahead(
        &mut self,
        players: &mut hybrid_world::entity::Dense<hybrid_game::player::PlayerData>,
        level: &Level,
        ctx: MoveContext<'_>,
        compute: &Compute,
    ) -> bool {
        if !works_ahead(compute, players.len()) {
            if !self.moves_ahead.is_empty() {
                self.moves_ahead = Vec::new();
            }
            return false;
        }
        self.moves_ahead.clear();
        self.moves_ahead
            .resize(players.len(), hybrid_game::player::MovesAhead::default());
        let store = &level.entities.store;
        let (ids, rows) = players.rows_mut();
        if let Some(moves) = self.moves_ahead.get_mut(..rows.len()) {
            collide_players(compute, store, level, ctx, ids, rows, moves);
        }
        true
    }
}

/// Keep the acting player out of the level, preserving the row order used by collision
/// jobs. A menu backed by another player's slots needs the exclusive menu loan.
fn with_packet_player(
    level: &mut Level,
    players: &mut hybrid_world::entity::Dense<PlayerData>,
    row: u32,
    id: EntityId,
    peers: bool,
    f: impl FnOnce(&mut PlayerData, &mut Level),
) {
    if !peers || players.get(row).and_then(|p| p.inventory.container.as_ref()).is_some_and(|menu| {
        matches!(menu.storage, hybrid_game::menu::Storage::Player(owner, _) if owner != id)
    }) {
        hybrid_game::menu::with_menu_owner(level, players, row, f);
        return;
    }
    let Some((mut actor, moved)) = players.swap_remove(row) else {
        return;
    };
    let last = u32::try_from(players.len()).unwrap_or(u32::MAX);
    if let Some(other) = moved {
        level.entities.store.set_kind_row(other, row);
        level.entities.store.set_kind_row(id, last);
    }
    level.entities.restore_players(std::mem::take(players));
    f(&mut actor, level);
    *players = level.entities.lend_players();
    players.restore_row(row, id, actor);
    if let Some(other) = moved {
        level.entities.store.set_kind_row(other, last);
        level.entities.store.set_kind_row(id, row);
    }
}

/// The stacks the handled packets of one player dropped ([`WorldPlayers::play_packets`]),
/// with Bukkit's `PlayerDropItemEvent` and the drop statistics.
#[inline]
fn handle_drops(play: &mut PlayContext<'_>, connection: &Connection) {
    let drops = std::mem::take(play.drops);
    let hooks = play.hooks;
    for (i, mut drop) in drops.into_iter().enumerate() {
        // Thrown from where the player was when its packet dropped it.
        let actor = connection.drop_actor(&play.actor, i);
        // `LivingEntity.drop`: a stack to drop swings the main hand.
        if !drop.stack.is_empty() {
            play.swings.push((
                hybrid_protocol::packets::play::serverbound::Hand::MainHand,
                Swing::Drop,
            ));
        }
        // Bukkit's `PlayerDropItemEvent` with the item entity before it joins the
        // world: cancelled, the stack goes back into the inventory (what no longer
        // fits still falls).
        if drop.thrown
            && !drop.stack.is_empty()
            && hybrid_game::hooks::GameHooks::wants(
                hooks,
                hybrid_game::hooks::EventKind::PlayerDropItem,
            )
        {
            let (item, count) = (drop.stack.item, drop.stack.count);
            match hybrid_game::player::throw_item_event(
                play,
                &actor,
                std::mem::take(&mut drop.stack),
            ) {
                Ok(false) => continue,
                Ok(true) => {
                    play.award_stat(Stat::of(StatType::Dropped, item), count);
                    play.award_stat(custom::DROP, 1);
                    continue;
                }
                Err(mut back) => {
                    let selected = play.inventory.selected;
                    play.inventory.add(Some(selected), &mut back, false);
                    play.inventory.add(None, &mut back, false);
                    if back.is_empty() {
                        continue;
                    }
                    drop.stack = back;
                }
            }
        }
        // `ServerPlayer.drop` of a stack thrown from the hand.
        if drop.thrown
            && !drop.stack.is_empty()
            && let Some(stats) = play.stats.as_mut().map(std::cell::RefCell::get_mut)
        {
            stats.award(
                Stat::of(StatType::Dropped, drop.stack.item),
                drop.stack.count,
            );
            stats.award(custom::DROP, 1);
        }
        if let Some(survival) = &mut play.survival {
            throw_item(play.level, &actor, drop, &mut survival.random);
        }
    }
}

/// `player-idle-timeout` (`ServerGamePacketListenerImpl.tick`; not while the end credits
/// show): a player idle for too long is kicked.
#[inline]
fn idle_timeout(
    global: &Global,
    world: crate::world::WorldId,
    player: &PlayerData,
    uuid: u128,
    handled: Handled,
) -> Handled {
    let idle_minutes = u64::try_from(global.roster.access.idle_timeout()).unwrap_or(0);
    match handled {
        Handled::Ok
            if idle_minutes > 0
                && !player.survival.portal.won_game
                && player.connection.last_action.elapsed()
                    > std::time::Duration::from_secs(idle_minutes.saturating_mul(60)) =>
        {
            let reason = hybrid_protocol::text::Component::translatable(
                "multiplayer.disconnect.idling",
                vec![],
            );
            match crate::plugins::player_kick(
                &global.plugin.plugins,
                u32::from(world.0),
                uuid,
                reason,
            ) {
                Some(reason) => Handled::Kick(Box::new(reason)),
                None => Handled::Ok,
            }
        }
        other => other,
    }
}

/// Hand swings go to the players that see the swinging one (`sendToTrackingPlayers`).
fn send_swings(
    entities: &mut Entities,
    tracker: &dyn hybrid_world::tracking::EntityTracker,
    swings: Vec<(EntityId, (Hand, Swing))>,
) {
    for (id, (hand, swing)) in swings {
        let Some(network_id) = entities.store.get(id).map(|e| e.network_id().0) else {
            continue;
        };
        let Some((kind, duration)) = entities.player_mut(id).and_then(|p| swing.start(p)) else {
            continue;
        };
        let packet = SharedPacket::of(&SwingAnimation {
            entity_id: network_id,
            hand,
            kind,
            duration,
        });
        for viewer in super::trackers_of(tracker, entities, id) {
            if let Some(p) = entities.player(*viewer) {
                p.connection.sink.send_shared(&packet);
            }
        }
        // `sendToTrackingPlayersAndSelf` for a `SUCCESS_SERVER` use.
        if swing == Swing::UseServer
            && let Some(p) = entities.player(id)
        {
            p.connection.sink.send_shared(&packet);
        }
    }
}

/// What [`WorldPlayers::handle_packets`] has for all players of one tick.
struct PacketTick<'a> {
    frame: &'a crate::frame::Frame,
    rules: &'a WorldRules,
    global: &'a Global,
    world: crate::world::WorldId,
    ctx: MoveContext<'a>,
    protection: SpawnProtection,
    dimension_name: &'a str,
    /// The holders of leads (`FenceBlock.useWithoutItem` ties their mobs to fences).
    lead_holders: FxHashSet<EntityId>,
    spectators: FxHashSet<EntityId>,
    /// Whether the collisions of the moves were worked out ahead.
    ahead: bool,
    /// Only the packets that waited for the entity actions ([`WorldPlayers::handle_packets`]).
    resume: bool,
    swings: Vec<(EntityId, (Hand, Swing))>,
}

/// The player of [`WorldPlayers::play_packets`].
struct PacketPlayer {
    row: usize,
    id: EntityId,
    uuid: u128,
    aabb: hybrid_base::Aabb,
    dims: Dimensions,
    may_fly: bool,
    actor: Actor,
}

/// The collisions ahead (`collide_ahead`) of the players, in parts on the tick phase threads.
fn collide_players(
    compute: &Compute,
    store: &hybrid_world::entity::EntityStore,
    level: &Level,
    ctx: MoveContext<'_>,
    ids: &[EntityId],
    rows: &mut [hybrid_game::player::PlayerData],
    moves: &mut [hybrid_game::player::MovesAhead],
) {
    compute.parts_zip(rows, moves, AHEAD_PART, |offset, rows, out| {
        for (i, (player, out)) in rows.iter_mut().zip(out).enumerate() {
            let Some(entity) = ids.get(offset + i).and_then(|&id| store.get(id)) else {
                continue;
            };
            let flags = entity.flags();
            let rot = entity.rot();
            let body = Body {
                pos: entity.pos(),
                velocity: entity.velocity(),
                y_rot: rot.y_rot,
                x_rot: rot.x_rot,
                on_ground: flags.contains(EntityFlags::ON_GROUND),
                horizontal_collision: false,
                fall_flying: flags.contains(EntityFlags::FALL_FLYING),
            };
            let ctx = MoveContext {
                no_wrong_move_check: matches!(
                    player.game_mode,
                    GameMode::Spectator | GameMode::Creative
                ),
                no_physics: player.game_mode == GameMode::Spectator,
                dims: entity.dims(),
                blocks: Some(level),
                sleeping: player.survival.sleeping_pos.is_some(),
                fall_distance: player.survival.fall_distance,
                fly_speed: if player.survival.flying {
                    player.survival.abilities.flying_speed
                } else {
                    0.05
                },
                staying_on_surface: flags.contains(EntityFlags::CROUCHING)
                    && !player.survival.flying,
                ..ctx
            };
            player
                .connection
                .take_ahead(PACKETS_PER_TICK, &body, ctx, out);
        }
    });
}

/// What [`WorldPlayers::join`] hands to the packets of the join sequence.
struct JoinInfo<'a> {
    world: crate::world::WorldId,
    uuid: u128,
    name: &'a str,
    address: &'a str,
    network_id: i32,
    sink: &'a Arc<dyn PacketSink>,
    resumed: Option<std::time::Duration>,
    pos: Vec3,
    rot: (f32, f32),
    transferred: bool,
    center: ChunkPos,
    view_distance: i32,
    state: &'a player::LevelPackets,
    weather: &'a [hybrid_protocol::packets::play::clientbound::GameEvent],
}

/// The statistics, advancements and recipe book of a joining player
/// ([`WorldPlayers::join`]).
fn load_progress(
    global: &Global,
    uuid: u128,
    saved: Option<&hybrid_storage::player_data::PlayerData>,
    stats: Option<&str>,
    advancements: Option<&str>,
    name: &str,
) -> (
    StatsCounter,
    PlayerAdvancements,
    hybrid_game::recipe::book::PlayerRecipeBook,
) {
    let mut stats = match stats.map(StatsCounter::from_json) {
        Some(Ok(stats)) => stats,
        Some(Err(e)) => {
            log::error!("Couldn't parse statistics of {name}: {e}");
            StatsCounter::default()
        }
        None => StatsCounter::default(),
    };
    stats.mark_all_dirty();
    let mut advancements =
        PlayerAdvancements::load(global.systems.game.advancements(), advancements);
    advancements.grant_gate = Some(crate::plugins::grant_gate(&global.plugin, uuid));
    let recipe_book = match (
        saved
            .and_then(|saved| saved.other.get("recipeBook"))
            .and_then(hybrid_nbt::Tag::as_compound),
        Some(&*global.world.game()),
    ) {
        (Some(c), Some(d)) => hybrid_game::recipe::book::PlayerRecipeBook::load(c, &d.recipes.book),
        _ => hybrid_game::recipe::book::PlayerRecipeBook::default(),
    };
    (stats, advancements, recipe_book)
}

/// The previous game mode, tags, persistent data and motion of a joining player's saved data
/// ([`WorldPlayers::join`]); its locator bar icon goes to the waypoints.
fn load_saved_extras(
    global: &Global,
    uuid: u128,
    saved: Option<&hybrid_nbt::Compound>,
) -> (
    Option<GameMode>,
    Vec<String>,
    Option<hybrid_nbt::Compound>,
    Vec3,
) {
    let previous_game_mode = saved
        .and_then(|d| d.get("previousPlayerGameType"))
        .and_then(Tag::as_i64)
        .and_then(|v| i32::try_from(v).ok())
        .and_then(game_mode_by_id);
    let tags = saved.map(load_tags).unwrap_or_default();
    let persistent = saved.and_then(|d| match d.get(PERSISTENT_DATA) {
        Some(Tag::Compound(c)) => Some(c.clone()),
        _ => None,
    });
    let motion = saved.map_or(Vec3::ZERO, load_motion);
    let icon = saved
        .and_then(|d| d.get("locator_bar_icon"))
        .and_then(Tag::as_compound)
        .and_then(crate::command_state::WaypointIcon::from_nbt);
    if let Some(icon) = icon {
        global.systems.game.waypoints().insert(uuid, icon);
    }
    (previous_game_mode, tags, persistent, motion)
}

/// Purpur's inventory synchronizer follows full content with the crafting result.
fn send_join_inventory(inventory: &mut PlayerInventory, sink: &dyn PacketSink) {
    inventory.send_all(sink);
    sink.send(&ContainerSetSlot {
        container_id: 0,
        state_id: inventory.menu.next_state_id(),
        slot: 0,
        item: inventory.craft_result.clone(),
    });
}

fn announce_join(global: &Global, info: &JoinInfo<'_>) {
    // With join listeners the message goes out after them (they may change it).
    if let Some(pause) = info.resumed {
        let name = info.name;
        log::info!(
            "{name} is back after the restart ({:.1}s)",
            pause.as_secs_f64()
        );
        info.sink
            .send(&hybrid_protocol::packets::play::clientbound::SystemChat {
                content: crate::operator::restart::resumed_message(pause),
                overlay: false,
            });
    }
    if info.resumed.is_none()
        && !global
            .plugin
            .plugins
            .wants(hybrid_abi::events::event::PLAYER_JOIN)
    {
        global.roster.players.broadcast_system(
            player::joined_message(crate::scoreboard::display_name(
                &global.parts(),
                info.name,
                info.uuid,
            )),
            false,
            None,
        );
    }
}
