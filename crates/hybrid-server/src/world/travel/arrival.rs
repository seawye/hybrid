//! Ender pearls, placing arriving travellers, landing search and portal tickets.

use super::super::ServerWorld;
use super::step::Leaver;
use super::{
    KEEP_ALL_DATA, KEEP_MOTION_AND_ROTATION, PORTAL_TICKET_TICKS, PORTAL_TRAVEL_SOUND,
    PortalTicket, Route, Traveller, landing, main_dimension, placement, respawn_dimension,
};
use crate::global::Global;
use hybrid_base::{BlockPos, ChunkPos, Vec3};
use hybrid_block::HorizontalAxis;
use hybrid_config::GameMode;
use hybrid_data::names;
use hybrid_game::level::SavedTickets;
use hybrid_game::mob;
use hybrid_game::player::{self, Body, ChunkView, PacketSink, effective_view_distance};
use hybrid_game::portal::{self, EntryPortal};
use hybrid_game::survival::{GameRules, Rule};
use hybrid_protocol::packets::play::clientbound::{
    RemoveEntities, Respawn, SetChunkCacheRadius, SetExperience, SetHeldSlot,
    SetSimulationDistance, relative,
};
use hybrid_protocol::types::VarIntList;
use hybrid_world::chunks::FULL_LEVEL;
use hybrid_world::entity::{EntityFlags, EntityId, Rotation};
use landing::Landing;
use placement::{containing, free_position};
use std::sync::Arc;

impl ServerWorld {
    /// `loadAndSpawnEnderPearls` of a joining player: each pearl into its world, with an
    /// ender pearl ticket.
    pub(crate) fn load_pearls(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        pearls: Vec<hybrid_nbt::Compound>,
    ) {
        for tag in pearls {
            let dimension = match tag.get(mob::DIMENSION_TAG) {
                Some(hybrid_nbt::Tag::String(d)) => d.clone(),
                _ => continue,
            };
            if dimension == self.dimension {
                self.load_pearl(&tag);
                continue;
            }
            let Some(world) = global.world.dimensions.world(&dimension) else {
                log::warn!(
                    "Trying to load ender pearl without level ({dimension}) being loaded, skipping"
                );
                continue;
            };
            frame.run_in_world(world, move |world: &mut ServerWorld| {
                world.load_pearl(&tag);
            });
        }
    }

    /// The ender pearls here of a player that died in another world vanish
    /// (`ender_pearls_vanish_on_death`).
    pub(crate) fn discard_pearls_of(&mut self, uuid: u128) {
        let dead = self.level.entities.player_by_uuid(uuid).is_none_or(|id| {
            self.level
                .entities
                .player(id)
                .is_some_and(|p| p.survival.is_dead_or_dying() && !p.survival.portal.won_game)
        });
        if dead {
            mob::take_owned(&mut self.level.entities, uuid, "");
        }
    }

    /// A rocket of another world attached to a player here: the boost while the player
    /// glides, or the explosion damage in the next entity tick.
    pub(crate) fn rocket_from_elsewhere(&mut self, rocket: hybrid_game::firework::RocketElsewhere) {
        let Some(id) = hybrid_game::firework::rocket_target(&self.level.entities, &rocket) else {
            return;
        };
        match rocket.hurt {
            None => hybrid_game::firework::boost_from_elsewhere(&mut self.level.entities, id),
            Some(hurt) => self.level.output().rocket_hurts.push((id, hurt)),
        }
    }

    /// The ender pearls here of a player that left from another world.
    pub(crate) fn add_pearls_of(&mut self, uuid: u128) {
        self.players.add_pearls(&mut self.level, uuid);
    }

    fn load_pearl(&mut self, tag: &hybrid_nbt::Compound) {
        let level_data = self.level.game_data_arc().cloned();
        let network_ids = Arc::clone(self.level.network_ids_arc());
        match mob::spawn_saved(
            &self.level.seeds,
            level_data.as_deref(),
            &mut self.level.entities,
            &network_ids,
            tag,
        ) {
            Some(chunk) => self.place_pearl_ticket(chunk),
            None => log::warn!(
                "Failed to spawn player ender pearl in level ({}), skipping",
                self.dimension
            ),
        }
    }

    /// `ServerPlayer.placeEnderPearlTicket`: the chunks within 2 of `chunk` stay loaded and
    /// ticking for 40 ticks (`TicketType.ENDER_PEARL`); placing it again extends it.
    pub(super) fn place_pearl_ticket(&mut self, chunk: ChunkPos) {
        let until = self.ticks + mob::TICKET_TICKS;
        if let Some(entry) = self.pearl_tickets.get_mut(&chunk) {
            entry.0 = until;
            return;
        }
        let level = FULL_LEVEL - u8::try_from(mob::TICKET_RADIUS).unwrap_or(0);
        let chunks = &mut self.level.chunks;
        let ticket = chunks.add_ticket(chunk, level);
        let simulation = chunks.add_simulation_ticket(chunk, level);
        self.pearl_tickets
            .insert(chunk, (until, ticket, simulation));
    }

    /// Synchronous command travel between worlds already lent to a plugin task. Finish all
    /// fallible preparation before removing the player from its world. While one of the two
    /// worlds fires events, the other waits held, so their plugin calls reach it (H). A
    /// handler that moves the destination drops `relatives`.
    pub(crate) fn move_player_now(
        &mut self,
        global: &Global,
        uuid: u128,
        target: &mut Self,
        to: &hybrid_abi::Location,
        mut relatives: i32,
    ) -> Result<(), hybrid_abi::Status> {
        use hybrid_abi::status;
        use hybrid_game::hooks::{EventKind, HookWorld, Place};

        let entities = &self.level.entities;
        let id = entities.player_by_uuid(uuid).ok_or(status::NOT_FOUND)?;
        if entities.player(id).is_none_or(|p| {
            p.survival.is_dead_or_dying()
                || p.survival.portal.won_game
                || p.connection.sink.is_closed()
        }) || target.level.entities.player_by_uuid(uuid).is_some()
        {
            return Err(status::DENIED);
        }
        let pos = Vec3::new(to.pos.x, to.pos.y, to.pos.z);
        if !placement::valid_destination(pos) || !to.yaw.is_finite() || !to.pitch.is_finite() {
            return Err(status::INVALID_ARGUMENT);
        }
        let wanted = Place {
            world: Some(to.world.index),
            ..Place::looking(pos, to.yaw, to.pitch)
        };
        let mut place = wanted;
        if let Some(hooks) = self.level.hooks_for(EventKind::PlayerTeleport) {
            place = crate::plugins::holding(global, target, || {
                player::teleport_event(
                    Some(&*hooks),
                    HookWorld::of(&self.level),
                    id,
                    hybrid_abi::events::teleport_cause::PLUGIN,
                    place,
                )
            })
            .ok_or(status::DENIED)?;
        }
        if place.world != Some(to.world.index) || !placement::valid_destination(place.vec()) {
            return Err(status::DENIED);
        }
        if place != wanted {
            relatives = 0;
        }
        let route = Route::Command {
            pos: place.vec(),
            y_rot: hybrid_base::math::wrap_degrees_f(place.yaw),
            x_rot: hybrid_base::math::wrap_degrees_f(place.pitch),
            relatives: relatives & super::KEEP_MOTION,
        };
        self.load_destination(global, target, &route)?;
        let departure = self.departure(id, target.id, route).drop_motion();
        let pair = super::step::Pair::Two {
            source: self,
            target,
        };
        if super::step::step(global, pair, departure).is_some() {
            return Err(status::NOT_LOADED);
        }
        Ok(())
    }

    /// Loads the chunks `route` needs in the lent world `target`.
    pub(super) fn load_destination(
        &mut self,
        global: &Global,
        target: &mut Self,
        route: &Route,
    ) -> Result<(), hybrid_abi::Status> {
        use hybrid_abi::status;
        let (center, radius) = super::arrival_area(route).ok_or(status::ERROR)?;
        crate::plugins::holding(global, self, || {
            for x in center.x - radius..=center.x + radius {
                for z in center.z - radius..=center.z + radius {
                    target.level.load_chunk(ChunkPos::new(x, z));
                }
            }
        });
        if target.area_loaded(center, radius) {
            Ok(())
        } else {
            Err(status::NOT_LOADED)
        }
    }

    pub(super) fn place_arrivals(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
    ) {
        for wait in std::mem::take(&mut self.entity_arrivals) {
            if let Some((center, radius, ticket)) = wait.area {
                // A chunk that cannot be read never loads: the entity arrives without it, as
                // no world can be saved while something waits between worlds.
                if !self.area_loaded(center, radius) && !self.area_refused(center, radius) {
                    self.entity_arrivals.push(wait);
                    continue;
                }
                self.level.chunks.remove_ticket(ticket);
            }
            self.place_entity(global, frame, wait.traveller);
        }
    }

    /// Whether every chunk within `radius` of `center` is full.
    pub(super) fn area_loaded(&self, center: ChunkPos, radius: i32) -> bool {
        (center.x - radius..=center.x + radius).all(|x| {
            (center.z - radius..=center.z + radius)
                .all(|z| self.level.chunks.chunk(ChunkPos::new(x, z)).is_some())
        })
    }

    /// Whether a chunk within `radius` of `center` cannot be read.
    fn area_refused(&self, center: ChunkPos, radius: i32) -> bool {
        (center.x - radius..=center.x + radius).any(|x| {
            (center.z - radius..=center.z + radius)
                .any(|z| self.level.chunks.blocked_by_refusal(ChunkPos::new(x, z)))
        })
    }

    /// Places the traveller at `landing` (the hand-over step found it before the traveller
    /// left its world).
    pub(super) fn place(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        mut traveller: Traveller,
        landing: Landing,
    ) {
        let keep_all = match traveller.route {
            Route::Respawn { keep_all, .. } => Some(keep_all),
            _ => None,
        };
        let pearl = match traveller.route {
            Route::Pearl(arrival) => Some((arrival, (traveller.pos, traveller.y_rot))),
            _ => None,
        };
        let from_world = traveller.from;
        let traveller_uuid = traveller.uuid;
        let cause = match traveller.route {
            Route::Respawn { .. } => crate::session_recording::Cause::Respawn,
            Route::Pearl(_) => crate::session_recording::Cause::EnderPearl,
            Route::Command { .. } => crate::session_recording::Cause::Teleport,
            _ => crate::session_recording::Cause::Portal,
        };
        // Vanilla teleports inside the player's tick (`handlePortal`): the rest of that tick
        // runs here.
        let finish_tick = matches!(
            traveller.route,
            Route::NetherPortal { .. } | Route::EndPlatform | Route::Spawn
        );
        let spawn_route = matches!(traveller.route, Route::Spawn);
        let defer_tree = defers_tree(global);
        self.arrival_data(global, &mut traveller, keep_all);
        let data = &mut traveller.data;
        // A respawn position that is gone (`NO_RESPAWN_BLOCK_AVAILABLE`): cleared, the world
        // spawn stands in.
        let respawn_missing = keep_all.is_some() && landing.missing;
        if respawn_missing {
            data.survival.respawn = None;
        }
        data.survival.reset_sent();
        data.survival.teleported();
        data.connection.chunks.reset();
        let sink = Arc::clone(&data.connection.sink);
        let body = self.send_arrival(
            global,
            frame,
            &mut traveller,
            &landing,
            &sink,
            keep_all,
            spawn_route,
        );
        let view = traveller.data.chunk_view;
        let Traveller {
            sprinting,
            pose,
            uuid,
            network_id,
            data,
            tags,
            persistent,
            mount,
            attributes,
            sent_data,
            ..
        } = traveller;
        let id = self.level.entities.spawn_player_as(
            network_id,
            uuid,
            body.pos,
            Rotation {
                y_rot: body.y_rot,
                x_rot: body.x_rot,
                y_head_rot: body.y_rot,
            },
            data,
        );
        global.diagnostics.session.arrived(
            self.id,
            self.dimension(),
            uuid,
            id,
            network_id.0,
            cause,
            body.pos,
            Rotation {
                y_rot: body.y_rot,
                x_rot: body.x_rot,
                y_head_rot: body.y_rot,
            },
        );
        self.level.entities.set_tags(id, tags);
        self.level.entities.set_persistent_data(id, persistent);
        if let Some(mut entity) = self.level.entities.store.get_mut(id) {
            entity.set_flags(EntityFlags::SPRINTING, sprinting);
            if let Some((pose, dims)) = pose {
                entity.set_pose(pose);
                entity.set_dims(dims);
            }
            entity.set_velocity(body.velocity);
            entity.set_flags(EntityFlags::ON_GROUND, false);
            entity.mark_data_dirty();
        }
        if let Some(sent) = sent_data {
            self.fan_out.restore_sent(id, sent);
        }
        self.players
            .add_dirty_attributes(&mut self.level.entities, id, attributes);
        let anchor = self.send_placed(
            global,
            frame,
            id,
            network_id.0,
            keep_all,
            &sink,
            view,
            traveller_uuid,
        );
        if from_world != self.id {
            send_world_rules(sink.as_ref(), &self.level.values.rules, network_id.0);
        }
        let Some(player) = self.level.entities.player_mut(id) else {
            return;
        };
        send_arrival_sounds(&sink, anchor, landing.sound);
        // `handleClientCommand(PERFORM_RESPAWN)`: a hardcore death respawns as a spectator.
        if keep_all == Some(false) && self.players.level.hardcore {
            player::set_game_mode(player, GameMode::Spectator, false, || {
                crate::commands::exec::broadcast_game_mode(
                    &global.parts(),
                    uuid,
                    GameMode::Spectator,
                );
            });
        }
        if let Some(pos) = landing.ticket {
            self.place_portal_ticket(pos);
        }
        if let Some((arrival, from)) = pearl {
            self.pearl_landed(global, frame, id, arrival, from);
        }
        if defer_tree {
            let now = global
                .server_tick
                .load(std::sync::atomic::Ordering::Relaxed);
            self.deferred_trees.push((now + 1, uuid));
        }
        // Plugins see the player in its place: a respawn, or the arrival in another world
        // (`PlayerChangedWorldEvent` inside `teleport`, before the rest of the player's tick
        // and the riding of a vehicle that came along).
        let respawned = keep_all.is_some();
        if respawned || from_world != self.id {
            let plugins = global.plugin.plugins.clone();
            plugins.player_world(
                respawned,
                &mut crate::plugins::PluginWorld(self, &**frame),
                uuid,
                u32::from(from_world.0),
                [body.pos.x, body.pos.y, body.pos.z],
                [body.y_rot, body.x_rot],
            );
        }
        self.finish_arrival(global, frame, id, mount, finish_tick);
    }

    /// The packets of the player once it is placed, up to the arrival sounds: a dimension
    /// change's triggers and abilities, a respawn's permissions and chunk centre, then the
    /// level info, the inventory, the equipment's attributes, the held slot and the post
    /// effects. Returns the respawn anchor's sound (`None` without one).
    #[allow(clippy::too_many_arguments, reason = "the parts of the arrival")]
    fn send_placed(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        id: EntityId,
        network_id: i32,
        keep_all: Option<bool>,
        sink: &Arc<dyn PacketSink>,
        view: ChunkView,
        traveller_uuid: u128,
    ) -> Option<(BlockPos, i64)> {
        if keep_all.is_none() {
            // `triggerDimensionChangeTriggers` awards at once (its announcement), then the
            // abilities.
            let dimension = global.world.dimensions.name_or_overworld(self.id);
            let mut env = crate::commands::Env {
                frame: &*self.frame,
                level: &mut self.level,
                global: &global.parts(),
                world: self.id,
                others: hybrid_command_exec::OtherLevels::none(),
            };
            crate::progress::settle(global, &mut env, dimension);
            if let Some(player) = self.level.entities.player(id) {
                player::send_abilities(sink.as_ref(), &player.survival);
            }
        }
        // `sendPlayerPermissionLevel` of a respawn: the operator level and the command tree
        // (a dimension change sent them before the player moved). A tree [`defers_tree`]
        // holds back goes out in the next tick only, so the player gets one tree.
        if keep_all.is_some()
            && let Some(source) = crate::commands::player_source(
                &self.level.entities,
                &global.parts(),
                &**frame,
                id,
                self.id,
            )
        {
            if defers_tree(global) {
                sink.send(&crate::commands::permission_event(network_id, source.level));
            } else {
                crate::commands::send_permissions(
                    &global.parts(),
                    sink.as_ref(),
                    network_id,
                    &source,
                );
            }
        }
        let anchor = self.respawn_anchor_sound(keep_all, id);
        let Some(player) = self.level.entities.player_mut(id) else {
            return anchor;
        };
        if keep_all.is_none() {
            // `sendLevelInfo`, `sendAllPlayerInfo`, then the transition's own effects.
            player::send_level_info(
                sink.as_ref(),
                &self.players.level,
                &crate::border::level_packets(&self.level.border, global),
                &crate::survival::time_for(global, traveller_uuid, self.id),
                &crate::survival::weather_for(global, traveller_uuid, self.survival.join_weather()),
            );
            crate::client_views::arrived(&**frame, sink.as_ref(), traveller_uuid);
        }
        if keep_all.is_some() {
            // `addRespawnedPlayer`: the chunk centre.
            player
                .connection
                .chunks
                .update_view(view.center, view.view_distance, sink.as_ref());
        }
        player.inventory.send_all(sink.as_ref());
        // A new client player (not after a dimension change, which keeps the attributes):
        // the equipment's attribute modifiers again.
        if keep_all != Some(true) {
            player.survival.equipment_modifiers =
                hybrid_game::effect::attribute::Modifiers::default();
            if let Some(update) = hybrid_game::effect::player_equipment_update(
                Some(&*global.world.game()),
                network_id,
                player,
                true,
                &[],
            ) {
                sink.send(&update);
            }
        }
        if keep_all.is_none() {
            // `sendAllPlayerInfo`, then `sendPostEffects`.
            sink.send(&SetHeldSlot {
                slot: i32::try_from(player.inventory.selected).unwrap_or(0),
            });
            crate::commands::send_post_effects(player);
        }
        anchor
    }

    /// `teleport(TeleportTransition)`'s dimension change triggers and a respawn's `restoreFrom`:
    /// the traveller's data before it is placed.
    fn arrival_data(&self, global: &Global, traveller: &mut Traveller, keep_all: Option<bool>) {
        let data = &mut traveller.data;
        // `teleport(TeleportTransition)`: `enteredNetherPosition` and
        // `triggerDimensionChangeTriggers` (`changed_dimension`, `nether_travel`) from the world
        // it left; a respawn (`PlayerList.respawn`) fires none. As on Paper, they go by the main
        // dimensions (an extra world's environment), and `changed_dimension` fires again with
        // the worlds' own keys where those differ.
        let dimensions = &global.world.dimensions;
        if keep_all.is_none()
            && traveller.from != self.id
            && let (Some(from), Some(to), Some(main_from), Some(main_to)) = (
                dimensions.name(traveller.from),
                dimensions.name(self.id),
                main_dimension(global, traveller.from),
                main_dimension(global, self.id),
            )
        {
            use hybrid_game::advancements::{Event, TriggerKind};
            let tracking = &mut data.survival.tracking;
            if main_from == names::dimension::OVERWORLD && main_to == names::dimension::THE_NETHER {
                tracking.entered_nether = Some(traveller.pos);
            }
            data.advancements.trigger(Event::ChangedDimension(
                main_from.to_owned(),
                main_to.to_owned(),
            ));
            if main_from != from || main_to != to {
                data.advancements
                    .trigger(Event::ChangedDimension(from.to_owned(), to.to_owned()));
            }
            if main_from == names::dimension::THE_NETHER
                && main_to == names::dimension::OVERWORLD
                && let Some(entered) = data.survival.tracking.entered_nether
            {
                let kind = TriggerKind::NETHER_TRAVEL;
                data.advancements
                    .trigger_with(kind, || Event::Distance(kind, entered));
            }
            if main_to != names::dimension::THE_NETHER {
                data.survival.tracking.entered_nether = None;
            }
        }
        if let Some(keep_all) = keep_all {
            data.connection.movement.floating.respawned();
            // `restoreFrom`: everything stays after the credits, else what death keeps.
            if keep_all {
                data.survival.portal.won_game = false;
                // `handleClientCommand(PERFORM_RESPAWN)` after the credits.
                data.advancements
                    .trigger(hybrid_game::advancements::Event::ChangedDimension(
                        names::dimension::THE_END.to_owned(),
                        names::dimension::OVERWORLD.to_owned(),
                    ));
            } else {
                // The world of the death decides, not this one: `keep_inventory` may differ.
                let died_in = global.world.values(traveller.from);
                let keep = died_in.rules.bool(Rule::KEEP_INVENTORY);
                if traveller.asked {
                    data.restore_all_but_inventory(keep);
                } else {
                    data.restore_after_death(keep);
                }
                // `restoreFrom` → `setGameModeForPlayer`: the new player's abilities.
                data.survival.update_abilities(data.game_mode);
            }
            // PlayerList.respawn constructs a new ServerPlayer even after the credits.
            data.connection.presence.respawned();
            // Its UUID comes from the profile and LivingEntity draws the initial yaw.
            let seed = self.level.seeds.entity_seed();
            let _ = self.level.seeds.parity_uuid();
            data.survival.random = hybrid_base::random::LegacyRandom::new(seed);
            hybrid_base::random::RandomSource::next_float(&mut data.survival.random);
        }
    }

    /// The packets of the new client player (`PlayerList.respawn`) or of the dimension change
    /// (`ServerPlayer.teleport`) up to the abilities; returns the player's new body.
    #[allow(
        clippy::too_many_arguments,
        reason = "shared state and frame are separate parameters"
    )]
    fn send_arrival(
        &self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        traveller: &mut Traveller,
        landing: &Landing,
        sink: &Arc<dyn PacketSink>,
        keep_all: Option<bool>,
        spawn_route: bool,
    ) -> Body {
        let traveller_uuid = traveller.uuid;
        let respawn_missing = keep_all.is_some() && landing.missing;
        let data = &mut traveller.data;
        let info = &self.players.level;
        let mut body = Body {
            pos: traveller.pos,
            velocity: traveller.velocity,
            y_rot: traveller.y_rot,
            x_rot: traveller.x_rot,
            on_ground: false,
            horizontal_collision: false,
            fall_flying: false,
        };
        let respawn = Respawn {
            spawn: player::spawn_info(info, data),
            data_to_keep: keep_all.map_or(KEEP_ALL_DATA, u8::from),
        };
        let difficulty = crate::survival::change_difficulty(&global.world, self.id);
        let missing = hybrid_protocol::packets::play::clientbound::GameEvent {
            event:
                hybrid_protocol::packets::play::clientbound::GameEvent::NO_RESPAWN_BLOCK_AVAILABLE,
            param: 0.0,
        };
        if keep_all.is_some() {
            // `PlayerList.respawn`'s order: `restoreFrom` sets the game mode of the new player
            // (its abilities) first.
            player::send_abilities(sink.as_ref(), &data.survival);
            if respawn_missing {
                sink.send(&missing);
            }
            sink.send(&respawn);
            data.connection.movement.teleport_relative(
                &mut body,
                landing.pos,
                landing.y_rot,
                landing.x_rot,
                landing.relatives,
                sink.as_ref(),
            );
            player::send_spawn_position(sink.as_ref(), info);
            sink.send(&difficulty);
            sink.send(&SetExperience {
                progress: data.survival.xp.progress,
                level: data.survival.xp.level,
                total: data.survival.xp.total,
            });
            crate::commands::send_post_effects(data);
            player::send_level_info(
                sink.as_ref(),
                info,
                &crate::border::level_packets(&self.level.border, global),
                &crate::survival::time_for(global, traveller_uuid, self.id),
                &crate::survival::weather_for(global, traveller_uuid, self.survival.join_weather()),
            );
            crate::client_views::arrived(&**frame, sink.as_ref(), traveller_uuid);
            data.connection.movement.restart_client_load_timer();
            // The respawned player is a new `ServerPlayer`.
            data.connection.movement.clear_changing_dimension();
        } else {
            // `ServerPlayer.teleport` to another dimension; `triggerDimensionChangeTriggers`
            // forgets the Nether entry outside the Nether.
            if traveller.from != self.id {
                // `isChangingDimension` until the client accepts the teleport below.
                data.connection
                    .movement
                    .start_changing_dimension(global.world.level.java_plugins());
                let portal = &mut data.survival.portal;
                let main_to = main_dimension(global, self.id);
                let to_nether = main_to == Some(names::dimension::THE_NETHER);
                if to_nether
                    && main_dimension(global, traveller.from) == Some(names::dimension::OVERWORLD)
                {
                    portal.entered_nether_pos = Some(traveller.pos);
                } else if !to_nether {
                    portal.entered_nether_pos = None;
                }
            }
            // `TeleportTransition.missingRespawnBlock` out of the End: the bed or anchor is gone.
            if spawn_route && landing.missing {
                sink.send(&missing);
            }
            sink.send(&respawn);
            sink.send(&difficulty);
            // `sendPlayerPermissionLevel`: the operator level and the command tree.
            crate::commands::send_traveller_permissions(
                &global.parts(),
                &**frame,
                sink,
                traveller.network_id.0,
                traveller_uuid,
                data.profile.name.clone(),
                self.id,
                landing.pos,
                (landing.y_rot, landing.x_rot),
                !defers_tree(global),
            );
            // `removePlayerImmediately`: each entity the player saw is removed for it.
            for id in std::mem::take(&mut traveller.removed_entities) {
                sink.send(&RemoveEntities {
                    ids: VarIntList(vec![id]),
                });
            }
            data.connection.movement.teleport_relative(
                &mut body,
                landing.pos,
                landing.y_rot,
                landing.x_rot,
                landing.relatives,
                sink.as_ref(),
            );
        }
        data.connection.movement.reset_position(body.pos);
        // Worlds may have their own distances (`PlayerList.setViewDistance` and
        // `setSimulationDistance` at runtime in Vanilla): the client learns the new ones.
        let (view_distance, simulation_distance) = traveller.distances;
        if view_distance != info.view_distance {
            sink.send(&SetChunkCacheRadius {
                radius: info.view_distance,
            });
        }
        if simulation_distance != info.simulation_distance {
            sink.send(&SetSimulationDistance {
                distance: info.simulation_distance,
            });
        }
        let view = ChunkView {
            center: ChunkPos::new(
                hybrid_base::math::floor(body.pos.x) >> 4,
                hybrid_base::math::floor(body.pos.z) >> 4,
            ),
            view_distance: effective_view_distance(&data.client, self.players.view_distance()),
        };
        data.chunk_view = view;
        if keep_all.is_none() {
            // `addDuringTeleport` (the chunk centre); the triggers and the abilities follow
            // once the player is placed.
            data.connection
                .chunks
                .update_view(view.center, view.view_distance, sink.as_ref());
        }
        body
    }

    /// `PlayerList.respawn`: a respawn point that still is a respawn anchor plays its
    /// deplete sound to the player, seeded from the level random.
    fn respawn_anchor_sound(
        &mut self,
        keep_all: Option<bool>,
        id: EntityId,
    ) -> Option<(BlockPos, i64)> {
        keep_all
            .filter(|&k| !k)
            .and_then(|_| self.level.entities.player(id))
            .and_then(|p| p.survival.respawn.as_ref())
            .filter(|r| r.dimension == self.dimension)
            .map(|r| r.pos)
            .filter(|&pos| self.level.block(pos).block() == hybrid_data::block::ids::RESPAWN_ANCHOR)
            .map(|pos| {
                let seed = hybrid_base::random::RandomSource::next_long(self.level.random());
                (pos, seed)
            })
    }

    /// The rider's `startRiding` and the rest of the player's tick after a portal.
    fn finish_arrival(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        id: EntityId,
        mount: Option<u128>,
        finish_tick: bool,
    ) {
        // `startRiding(newEntity, true, false)` of a rider that came along with its vehicle.
        if let Some(vehicle) = mount.and_then(|u| self.level.entities.store.by_uuid(u)) {
            let dimension = self.dimension.clone();
            crate::survival::WorldSurvival::with_entities(
                &mut self.level,
                global,
                frame,
                &dimension,
                |_, ents, env, _| hybrid_game::riding::start_riding(ents, env, id, vehicle, true),
            );
        }
        if finish_tick {
            self.survival.finish_portal_tick(
                &mut self.level,
                self.mobs.cx_mut(),
                global,
                frame,
                &self.dimension,
                id,
            );
            self.mobs.after_player_ticks(
                &mut self.level,
                &mut self.survival,
                global,
                frame,
                &self.dimension,
            );
            self.players
                .touch_after_portal(&mut self.level, global, frame, self.id, id);
        }
    }

    /// The transition's destination in this world (`getPortalDestination`); `None` if there
    /// is none. `consume`: a respawn at an anchor uses its charge.
    pub(super) fn landing(
        &mut self,
        global: &Global,
        route: &Route,
        leaver: &Leaver,
        consume: bool,
    ) -> Option<Landing> {
        match route {
            Route::NetherPortal {
                approx,
                to_nether,
                entry,
                ..
            } => self.nether_landing(
                global,
                *approx,
                *to_nether,
                entry,
                leaver.width,
                leaver.height,
                leaver.spectator,
                leaver.uuid,
            ),
            Route::EndPlatform => {
                let spawn = portal::END_SPAWN_POINT;
                portal::create_end_platform(&mut self.level, spawn.offset(0, -1, 0));
                // Players arrive one block lower, on the platform.
                let pos = Vec3::new(
                    f64::from(spawn.x) + 0.5,
                    f64::from(spawn.y) - 1.0,
                    f64::from(spawn.z) + 0.5,
                );
                Some(Landing {
                    pos,
                    // `Direction.WEST.toYRot()`.
                    y_rot: 90.0,
                    x_rot: 0.0,
                    relatives: super::KEEP_MOTION | relative::X_ROT,
                    sound: true,
                    ticket: Some(containing(pos)),
                    missing: false,
                })
            }
            Route::Spawn | Route::Respawn { .. } => {
                // `findRespawnPositionAndUseSpawnBlock`: a respawn after death (not the End's
                // exit, not the return from the credits) uses an anchor charge.
                let consume = consume
                    && matches!(
                        route,
                        Route::Respawn {
                            keep_all: false,
                            ..
                        }
                    );
                let config = leaver
                    .respawn
                    .as_ref()
                    .filter(|r| r.dimension == self.dimension);
                let found = config.map(|r| {
                    hybrid_game::survival::find_respawn_and_use_spawn_block(
                        &mut self.level,
                        r,
                        consume,
                    )
                });
                if let Some(Some((pos, y_rot, x_rot))) = found {
                    return Some(Landing {
                        pos,
                        y_rot,
                        x_rot,
                        relatives: 0,
                        sound: false,
                        ticket: None,
                        missing: false,
                    });
                }
                // `TeleportTransition.createDefault` / `missingRespawnBlock`: around the world
                // spawn (`adjustSpawnLocation`).
                let (spawn, yaw) =
                    super::super::effective_spawn(&self.level, self.players.level.spawn);
                let radius = self
                    .level
                    .values
                    .rules
                    .get(hybrid_game::survival::Rule::RESPAWN_RADIUS);
                let pos = hybrid_game::survival::find_spawn(
                    &mut self.level,
                    BlockPos::containing(spawn.x, spawn.y, spawn.z),
                    radius,
                    crate::players::game_mode_by_id(global.world.level.default_game_type()),
                );
                Some(Landing {
                    pos,
                    y_rot: yaw,
                    x_rot: respawn_dimension(global).1,
                    relatives: 0,
                    sound: false,
                    ticket: None,
                    missing: found.is_some(),
                })
            }
            Route::Pearl(arrival) => Some(Landing {
                pos: arrival.pos,
                y_rot: 0.0,
                x_rot: 0.0,
                relatives: relative::Y_ROT | relative::X_ROT,
                sound: false,
                ticket: None,
                missing: false,
            }),
            &Route::Command {
                pos,
                y_rot,
                x_rot,
                relatives,
            } => Some(Landing {
                pos,
                y_rot: if relatives & relative::Y_ROT != 0 {
                    0.0
                } else {
                    y_rot
                },
                x_rot: if relatives & relative::X_ROT != 0 {
                    0.0
                } else {
                    x_rot
                },
                relatives,
                sound: false,
                ticket: None,
                missing: false,
            }),
            Route::Passenger(at) => Some(Landing {
                pos: at.pos,
                y_rot: at.y_rot,
                x_rot: at.x_rot,
                relatives: at.relatives,
                sound: at.sound,
                ticket: at.ticket,
                missing: false,
            }),
        }
    }

    /// `NetherPortalBlock.getExitPortal` in this world: the closest portal to `approx`, else a
    /// new one (not for spectators); the landing in it (`createDimensionTransition`). `entity`
    /// is the traveller's UUID (the creator of a new portal).
    #[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
    pub(super) fn nether_landing(
        &mut self,
        global: &Global,
        approx: BlockPos,
        to_nether: bool,
        entry: &EntryPortal,
        width: f32,
        height: f32,
        spectator: bool,
        entity: u128,
    ) -> Option<Landing> {
        let level = &mut self.level;
        // `getExitPortal`.
        let found = portal::find_closest_portal(level, approx, portal::search_radius(to_nether));
        let (exit, ticket) = if let Some(pos) = found {
            let state = level.block(pos);
            let axis = HorizontalAxis::of(state)?;
            let rect = portal::largest_rectangle_around(pos, axis, |p| level.block(p) == state);
            (rect, Some(pos))
        } else {
            if spectator {
                return None;
            }
            let logical_height = global
                .world
                .dimensions
                .facts(self.id)
                .map_or(256, |t| t.logical_height);
            // The player is still in its world (held): plugins reach it there.
            let created =
                portal::create_portal_by(level, approx, entry.axis, logical_height, entity, None);
            let Some(created) = created else {
                log::error!("Unable to create a portal, likely target out of worldborder");
                return None;
            };
            (created, None)
        };
        // `createDimensionTransition`.
        let exit_axis =
            HorizontalAxis::of(level.block(exit.min_corner)).unwrap_or(HorizontalAxis::X);
        let (pos, rotation) = portal::exit_position(&exit, exit_axis, entry, width, height);
        let pos = free_position(level, pos, width, height);
        Some(Landing {
            pos,
            y_rot: rotation,
            x_rot: 0.0,
            relatives: KEEP_MOTION_AND_ROTATION,
            sound: true,
            // A found exit keeps its own chunks loaded, a new one those at the player.
            ticket: Some(ticket.unwrap_or_else(|| containing(pos))),
            missing: false,
        })
    }

    /// `placePortalTicket`: the chunks within 3 of `pos` stay loaded and ticking for 300 ticks.
    pub(super) fn place_portal_ticket(&mut self, pos: BlockPos) {
        let level = FULL_LEVEL - u8::try_from(portal::PORTAL_TICKET_RADIUS).unwrap_or(0);
        self.add_portal_ticket(pos.chunk(), level, PORTAL_TICKET_TICKS);
    }

    /// Adds a portal ticket that expires after `ticks`. Like Vanilla's `TicketStorage.addTicket`
    /// a chunk holds one portal ticket per level: a second one only extends its time, so a
    /// stream of travellers through one portal keeps one ticket.
    fn add_portal_ticket(&mut self, pos: ChunkPos, level: u8, ticks: u64) {
        let until = self.ticks + ticks;
        if let Some(ticket) = self
            .portal_tickets
            .iter_mut()
            .find(|t| t.pos == pos && t.level == level)
        {
            if until > ticket.until {
                ticket.until = until;
                self.tickets_dirty = true;
            }
            return;
        }
        let chunks = &mut self.level.chunks;
        let load = chunks.add_ticket(pos, level);
        let simulation = chunks.add_simulation_ticket(pos, level);
        self.portal_tickets.push(PortalTicket {
            until,
            pos,
            level,
            load,
            simulation,
        });
        self.tickets_dirty = true;
    }

    /// Restores the saved chunk tickets besides the forced ones (`activateAllDeactivatedTickets`).
    pub(crate) fn restore_tickets(&mut self, saved: SavedTickets) {
        for t in &saved.portal {
            self.add_portal_ticket(t.pos, t.level, u64::try_from(t.ticks_left).unwrap_or(0));
        }
        self.kept_tickets = saved.kept;
        // Loading is not a change.
        self.tickets_dirty = false;
    }

    /// The saved chunk tickets besides the forced ones, with the portal tickets' remaining
    /// ticks.
    pub(crate) fn saved_tickets(&self) -> SavedTickets {
        let portal = self
            .portal_tickets
            .iter()
            .map(|t| hybrid_game::level::PortalTicket {
                pos: t.pos,
                level: t.level,
                ticks_left: i64::try_from(t.until.saturating_sub(self.ticks)).unwrap_or(i64::MAX),
            })
            .collect();
        SavedTickets {
            portal,
            kept: self.kept_tickets.clone(),
        }
    }
}

/// Whether the command tree of an arriving player goes out in the travel step of this world's
/// next tick (after the player's packets of that tick) instead of with the arrival: while a
/// plugin listens to the tree a player is sent, as Paper builds it off the main thread and
/// sends it, after `PlayerCommandSendEvent`, from a task of its next tick.
fn defers_tree(global: &Global) -> bool {
    global.plugin.plugins.listens_clientbound_play(
        <hybrid_protocol::packets::play::clientbound::Commands as hybrid_protocol::Packet>::ID,
    )
}

impl ServerWorld {
    /// Sends the command trees [`defers_tree`] held back once their tick came (to players
    /// still in this world; one that left got its tree from its next world).
    pub(super) fn send_deferred_trees(&mut self, global: &Global) {
        if self.deferred_trees.is_empty() {
            return;
        }
        let now = global
            .server_tick
            .load(std::sync::atomic::Ordering::Relaxed);
        let due: Vec<u128> = self
            .deferred_trees
            .iter()
            .filter(|&&(at, _)| at <= now)
            .map(|&(_, uuid)| uuid)
            .collect();
        self.deferred_trees.retain(|&(at, _)| at > now);
        let parts = global.parts();
        for uuid in due {
            let Some(id) = self.level.entities.player_by_uuid(uuid) else {
                continue;
            };
            let Some(sink) = self
                .level
                .entities
                .player(id)
                .map(|p| Arc::clone(&p.connection.sink))
            else {
                continue;
            };
            if let Some(source) = crate::commands::player_source(
                &self.level.entities,
                &parts,
                &*self.frame,
                id,
                self.id,
            ) {
                sink.send(&crate::commands::tree_packet(&parts, &source));
            }
        }
    }
}

/// The respawn anchor's deplete sound and the portal travel sound of an arriving player.
fn send_arrival_sounds(sink: &Arc<dyn PacketSink>, anchor: Option<(BlockPos, i64)>, sound: bool) {
    if let Some((pos, seed)) = anchor {
        sink.send(&hybrid_protocol::packets::play::clientbound::Sound::at(
            hybrid_game::survival::sound_event(names::sound_event::BLOCK_RESPAWN_ANCHOR_DEPLETE),
            hybrid_protocol::packets::play::clientbound::SoundSource::Blocks,
            f64::from(pos.x),
            f64::from(pos.y),
            f64::from(pos.z),
            1.0,
            1.0,
            seed,
        ));
    }
    if sound {
        sink.send_shared(&Arc::new(hybrid_game::level::level_event_packet(
            PORTAL_TRAVEL_SOUND,
            BlockPos::new(0, 0, 0),
            0,
            false,
        )));
    }
}

/// What the client learned of the last world's game rules with its login, for a world with its
/// own (Paper's `PlayerList.sendAllPlayerInfo`): the reduced debug screen and no death screen.
fn send_world_rules(sink: &dyn PacketSink, rules: &GameRules, network_id: i32) {
    use hybrid_protocol::packets::play::clientbound::{EntityEvent, GameEvent};
    if !rules.of_one_world() {
        return;
    }
    sink.send(&EntityEvent {
        entity_id: network_id,
        event: if rules.bool(Rule::REDUCED_DEBUG_INFO) {
            22
        } else {
            23
        },
    });
    for (event, rule) in [
        (
            hybrid_game::survival::IMMEDIATE_RESPAWN,
            Rule::IMMEDIATE_RESPAWN,
        ),
        (
            hybrid_game::survival::LIMITED_CRAFTING,
            Rule::LIMITED_CRAFTING,
        ),
    ] {
        sink.send(&GameEvent {
            event,
            param: if rules.bool(rule) { 1.0 } else { 0.0 },
        });
    }
}
