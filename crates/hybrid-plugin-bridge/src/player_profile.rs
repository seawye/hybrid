//! `players.set_profile` (Paper's `setPlayerProfile`): a player's profile name and skin change
//! while it plays. Everyone gets its tab list entry again and the players that see it see it
//! spawn again with the new skin.

use hybrid_base::math::pack_degrees;
use hybrid_plugin_host::api::{Error, Result};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::PlayerInfoRemove;
use hybrid_protocol::types::Uuid as WireUuid;
use hybrid_world::tracking::{EntityUpdate, Message};

use super::PluginWorld;
use crate::player_list::Uuid;

/// Changes the player's profile and shows it to everyone.
pub(super) fn set_profile(
    w: &mut PluginWorld<'_>,
    player: u128,
    name: &str,
    properties: &str,
) -> Result<()> {
    let length = name.chars().count();
    if !(1..=16).contains(&length) || name.chars().any(|c| c.is_control() || c == ' ') {
        return Err(Error::invalid("the name is no profile name"));
    }
    let properties = super::npcs::parse_properties(properties)
        .map_err(|_| Error::invalid("the properties are no profile properties"))?;
    let entities = w.0.entities_mut();
    let id = entities
        .player_by_uuid(player)
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    let p = entities
        .player_mut(id)
        .ok_or_else(|| Error::not_found("no such player"))?;
    name.clone_into(&mut p.profile.name);
    p.profile.properties = properties;
    let profile = p.profile.clone();
    let global = w.1;
    global
        .parts()
        .roster
        .players
        .update_info(Uuid(player), |e| e.profile = profile);
    // The tab list entry again (`ClientboundPlayerInfoRemovePacket` and the add).
    if let Some(entry) = global
        .parts()
        .roster
        .players
        .info_entries()
        .into_iter()
        .find(|e| e.uuid == player)
    {
        let remove = PlayerInfoRemove {
            ids: vec![WireUuid(player)],
        };
        let add = hybrid_game::player::player_info_add([&entry]);
        // Only to the clients that have the entry.
        let players = &global.parts().roster.players;
        let listed = players.listed_at(Uuid(player));
        let packets = [SharedPacket::of(&remove), SharedPacket::of(&add)];
        players.broadcast_all_to(&packets, |to| listed.contains(&to));
    }
    respawn_for_viewers(w, id);
    Ok(())
}

/// The players that see the player see it spawn again (`ChunkMap.TrackedEntity` removed and
/// paired again).
fn respawn_for_viewers(w: &mut PluginWorld<'_>, id: hybrid_world::entity::EntityId) {
    let viewers = w.0.seen_by(id).to_vec();
    let entities = w.0.entities();
    let Some(e) = entities.store.get(id) else {
        return;
    };
    let rot = e.rot();
    let spawn = Message::unaddressed(
        id,
        e.network_id(),
        EntityUpdate::Spawn {
            kind: e.kind(),
            uuid: e.uuid(),
            pos: e.pos(),
            velocity: e.velocity(),
            y_rot: pack_degrees(rot.y_rot),
            x_rot: pack_degrees(rot.x_rot),
            y_head_rot: pack_degrees(rot.y_head_rot),
        },
    );
    let remove = Message::unaddressed(id, e.network_id(), EntityUpdate::Remove);
    let encode = hybrid_game::player::encode_update;
    let packets: Vec<_> = [remove, spawn]
        .iter()
        .filter_map(|m| encode(m, entities))
        .flatten()
        .collect();
    for viewer in viewers {
        if let Some(p) = entities.player(viewer) {
            for packet in &packets {
                p.connection.sink.send_shared(packet);
            }
        }
    }
}
