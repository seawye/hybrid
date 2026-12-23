//! `players.refresh` (Paper's `CraftPlayer.refreshPlayer`): a player's own client sees the
//! player anew, in the same world and at the same place. Skin plugins use it after a profile
//! change: only a new client player shows the new skin to the player itself.

use super::ServerWorld;
use crate::global::Global;
use hybrid_game::player::{self, Body};
use hybrid_protocol::packets::play::clientbound::{Respawn, SetExperience, SetHeldSlot};
use hybrid_world::entity::EntityFlags;
use std::sync::Arc;

/// `ClientboundRespawnPacket.KEEP_ALL_DATA`: the new client player keeps attributes and data.
const KEEP_ALL_DATA: u8 = 3;

impl ServerWorld {
    /// Sends the player's own client its state again; with `respawn` first a respawn into
    /// this world and its place (`PlayerList.respawn`'s order, without moving the player or
    /// any event). The server's state does not change, so nothing can be copied or lost.
    /// False when the player is not in this world.
    pub(crate) fn refresh_player(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        player: u128,
        respawn: bool,
    ) -> bool {
        let world = self.id;
        let entities = &mut self.level.entities;
        let Some(id) = entities.player_by_uuid(player) else {
            return false;
        };
        let Some(entity) = entities.store.get(id) else {
            return false;
        };
        let (pos, rot, flags) = (entity.pos(), entity.rot(), entity.flags());
        let network_id = entity.network_id().0;
        let effects: Vec<_> = entities
            .mob(id)
            .map(|m| m.effects.iter().cloned().collect())
            .unwrap_or_default();
        let vehicle = entities.vehicle_of(id);
        let ride = vehicle.and_then(|v| hybrid_game::riding::passengers_packet(entities, v));
        let source = crate::commands::player_source(entities, &global.parts(), &**frame, id, world);
        let Some(data) = entities.player_mut(id) else {
            return false;
        };
        let sink = Arc::clone(&data.connection.sink);
        let info = &self.players.level;
        if respawn {
            sink.send(&Respawn {
                spawn: player::spawn_info(info, data),
                data_to_keep: KEEP_ALL_DATA,
            });
            // `internalTeleport` to where the player is: the client leaves its loading screen.
            let mut body = Body {
                pos,
                velocity: hybrid_base::Vec3::ZERO,
                y_rot: rot.y_rot,
                x_rot: rot.x_rot,
                on_ground: flags.contains(EntityFlags::ON_GROUND),
                horizontal_collision: false,
                fall_flying: flags.contains(EntityFlags::FALL_FLYING),
            };
            let movement = &mut data.connection.movement;
            movement.teleport_relative(&mut body, pos, rot.y_rot, rot.x_rot, 0, sink.as_ref());
            movement.reset_position(body.pos);
            movement.restart_client_load_timer();
            data.survival.teleported();
        }
        // `sendLevelInfo`: after a respawn (ours or a plugin's) the client needs its world again.
        player::send_spawn_position(sink.as_ref(), info);
        sink.send(&crate::survival::change_difficulty(&global.world, world));
        player::send_level_info(
            sink.as_ref(),
            info,
            &crate::border::level_packets(&self.level.border, global),
            &crate::survival::time_for(global, player, world),
            &crate::survival::weather_for(global, player, self.survival.join_weather()),
        );
        crate::client_views::arrived(&**frame, sink.as_ref(), player);
        sink.send(&SetExperience {
            progress: data.survival.xp.progress,
            level: data.survival.xp.level,
            total: data.survival.xp.total,
        });
        // `resetSentInfo`: health and food (and experience) again with the next tick.
        data.survival.reset_sent();
        player::send_abilities(sink.as_ref(), &data.survival);
        data.inventory.send_all(sink.as_ref());
        sink.send(&SetHeldSlot {
            slot: i32::try_from(data.inventory.selected).unwrap_or(0),
        });
        for e in &effects {
            sink.send(&hybrid_game::effect::living_update_packet(
                network_id, e, false,
            ));
        }
        if let Some(source) = source {
            crate::commands::send_permissions(&global.parts(), sink.as_ref(), network_id, &source);
        }
        if let Some(ride) = ride {
            sink.send(&ride);
        }
        true
    }
}
