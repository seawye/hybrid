//! The connection tick of a world's players (`ServerGamePacketListenerImpl.tick`).

use hybrid_game::level::Level;
use hybrid_game::player::{self, Body};
use hybrid_world::entity::{EntityFlags, EntityId};

use super::{LATENCY_UPDATE_TICKS, WorldBlocks, WorldPlayers};
use crate::compute::Compute;
use crate::global::Global;
use crate::player_list::Uuid;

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
        blocks: &mut WorldBlocks<'_>,
        compute: &Compute,
    ) {
        crate::commands::answer_suggestions(&mut level.entities, &global.parts(), &**frame, world);
        for (uuid, reconfigured) in std::mem::take(&mut self.left) {
            crate::scoreboard::left(&global.parts(), uuid);
            crate::client_views::left(&**frame, uuid, reconfigured);
            crate::plugins::remove_player_snapshot(&global.plugin, uuid);
            global.systems.game.bossbars().player_disconnected(uuid);
            if let Some(entry) = global.roster.players.remove(Uuid(uuid)) {
                global
                    .roster
                    .players
                    .broadcast(&player::player_info_remove(uuid), None);
                if !reconfigured {
                    crate::plugins::connection_close(&**frame, &entry);
                }
            }
        }
        self.tick_players(level, global, frame, world, blocks);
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
        self.waypoints
            .tick(entities, global, compute, &global.plugin.packet_tap, tick);
        // `PlayerList.tick`: latencies for the tab list. The first world sends them for all.
        if tick.is_multiple_of(LATENCY_UPDATE_TICKS)
            && self.level.dimension.as_str() == "minecraft:overworld"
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
            let tick = float_tick(&level.entities, id);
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
