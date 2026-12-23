//! The connection tick of a world's players (`ServerGamePacketListenerImpl.tick`).

use hybrid_data::names;
use hybrid_game::level::Level;
use hybrid_game::player::{self, Body};
use hybrid_world::entity::{EntityFlags, EntityId};

use super::{LATENCY_UPDATE_TICKS, WorldPlayers};
use crate::compute::Compute;
use crate::global::Global;
use crate::player_list::{PlayerEntry, Uuid};

impl crate::world::ServerWorld {
    /// The start of the players' connection tick ([`WorldPlayers::tick_connections`]): the
    /// command suggestions they asked for, then the players who left leave the player list
    /// (Paper's `PlayerConnectionCloseEvent`). This world waits held meanwhile: the event's
    /// handlers read the players and blocks of every world, this one too (H).
    pub(crate) fn close_connections(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
    ) {
        let id = self.id();
        let entities = &mut self.level_mut().entities;
        crate::commands::answer_suggestions(entities, &global.parts(), &**frame, id);
        self.close_left(global, frame);
    }

    /// The players who left this world leave the player list (Paper's
    /// `PlayerConnectionCloseEvent`), as [`Self::close_connections`] does.
    pub(crate) fn close_left(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
    ) {
        for entry in self.unlist_left(global, frame) {
            crate::plugins::holding(global, self, || {
                crate::plugins::connection_close(&**frame, &entry, None);
            });
        }
        let players = &global.roster.players;
        for (uuid, listed) in std::mem::take(&mut self.players.unlisted) {
            // Back already: its new entry replaced the old one at the clients.
            if !players.contains(Uuid(uuid)) {
                let remove = hybrid_protocol::SharedPacket::of(&player::player_info_remove(uuid));
                players.broadcast_all_to(&[remove], |to| listed.contains(&to));
            }
        }
    }

    /// Takes the players who left this world off the player list; the ones whose connection
    /// ended. Their tab list entries go with [`Self::close_left`], after the entity removal.
    pub(crate) fn unlist_left(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
    ) -> Vec<PlayerEntry> {
        let mut closed = Vec::new();
        for (uuid, reconfigured) in std::mem::take(&mut self.players.left) {
            crate::scoreboard::left(&global.parts(), uuid);
            crate::client_views::left(&**frame, uuid, reconfigured);
            global.systems.game.bossbars().player_disconnected(uuid);
            let listed = global.roster.players.listed_at(Uuid(uuid));
            if let Some(entry) = global.roster.players.remove(Uuid(uuid)) {
                self.players.unlisted.push((uuid, listed));
                if !reconfigured {
                    closed.push(entry);
                }
            }
        }
        closed
    }
}

impl WorldPlayers {
    /// The connection tick (`ServerGamePacketListenerImpl.tick`) after the world tick.
    #[allow(
        clippy::too_many_arguments,
        reason = "shared state and frame are separate parameters"
    )]
    pub(crate) fn tick_connections(
        &mut self,
        level: &mut Level,
        tick: u64,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        world: crate::world::WorldId,
        compute: &Compute,
    ) {
        self.tick_players(level, global, frame, world);
        crate::progress::tick_location(
            level,
            global,
            frame,
            world,
            self.level.dimension.as_str(),
            compute,
            &self.structures,
        );
        let entities = &mut level.entities;
        let (store, kinds) = entities.split_kinds();
        let mut floating = Vec::new();
        for (id, player) in kinds.players.iter_mut() {
            if player.survival.portal.departing {
                continue;
            }
            if player.connection.recorded.is_some() {
                global.diagnostics.session.damage(player);
            }
            if let Some(entity) = store.get(id) {
                let body = Body {
                    pos: entity.pos(),
                    velocity: entity.velocity(),
                    y_rot: entity.rot().y_rot,
                    x_rot: entity.rot().x_rot,
                    on_ground: entity.flags().contains(EntityFlags::ON_GROUND),
                    horizontal_collision: false,
                    fall_flying: entity.flags().contains(EntityFlags::FALL_FLYING),
                };
                player.connection.movement.tick(&body);
            }
            if player.connection.movement.floating.active() {
                floating.push(id);
            } else {
                player.connection.movement.floating.rest();
            }
            player.connection.chat.chat_spam.tick();
            player.connection.chat.command_spam.tick();
        }
        self.kick_floating(level, global, frame, world, floating);
        let entities = &mut level.entities;
        let tap = &global.plugin.packet_tap;
        self.waypoints
            .tick(entities, (global, world), compute, tap, tick);
        // `PlayerList.tick`: latencies for the tab list. The first world sends them for all.
        if tick.is_multiple_of(LATENCY_UPDATE_TICKS)
            && self.level.dimension.as_str() == names::dimension::OVERWORLD
        {
            let entries = global.roster.players.info_entries();
            if !entries.is_empty() {
                let update = hybrid_protocol::packets::play::clientbound::PlayerInfoUpdate {
                    actions:
                        hybrid_protocol::packets::play::clientbound::info_action::UPDATE_LATENCY,
                    ..player::player_info_add(&entries)
                };
                global.roster.players.broadcast_info(&update, None);
            }
        }
    }

    /// The progress part of the players' `ServerPlayer.tick` in the level tick, before the
    /// entity tracking: statistics, advancement triggers (`TICK` and the checks), the recipes
    /// they unlock, `containerMenu.broadcastChanges` and `advancements.flushDirty`.
    /// `broadcastChanges` fires the inventory's container listener (`inventory_changed`) before
    /// each slot packet, so its slot packets follow the rewards of the checks.
    pub(crate) fn tick_progress(
        &mut self,
        level: &mut Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        world: crate::world::WorldId,
        compute: &Compute,
    ) {
        crate::progress::tick(
            level,
            global,
            frame,
            world,
            self.level.dimension.as_str(),
            compute,
            &self.structures,
        );
        super::tick::broadcast_inventories_rest(level);
        crate::progress::flush(level);
    }

    /// The floating part of the connection tick for the players that float
    /// (`hybrid_game::player::floating`): those that floated too long are kicked.
    fn kick_floating(
        &mut self,
        level: &mut Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        world: crate::world::WorldId,
        floating: Vec<EntityId>,
    ) {
        use hybrid_game::player::{Kick, float_tick};
        for id in floating {
            let tick = float_tick(level, id);
            let Some(player) = level.entities.player_mut(id) else {
                continue;
            };
            let Some(Kick(reason)) =
                tick.and_then(|t| player.connection.movement.floating.tick(&t))
            else {
                continue;
            };
            let Some(uuid) = level.entities.store.get(id).map(|e| e.uuid()) else {
                continue;
            };
            if let Some(reason) = crate::plugins::player_kick(
                &global.plugin.plugins,
                u32::from(world.0),
                uuid,
                *reason,
            ) {
                if global
                    .plugin
                    .plugins
                    .wants(hybrid_abi::events::event::PLAYER_LEAVE)
                {
                    // Disconnect now. The shared input phase processes the closed connection.
                    if let Some(player) = level.entities.player(id) {
                        player.connection.sink.kick(reason);
                    }
                } else {
                    self.leave(level, global, frame, id, Some(Box::new(reason)));
                }
            }
        }
    }
}
