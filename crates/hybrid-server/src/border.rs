//! The world border of a world on the server: loaded from and saved as the dimension's saved
//! data, and its packets (`PlayerList.addWorldborderListener`, `sendLevelInfo`).

use hybrid_game::level::{Settings, WorldBorder};
use hybrid_game::player::LevelPackets;
use hybrid_protocol::Packet;
use hybrid_protocol::packets::play::clientbound::{TickingState, TickingStep};
use hybrid_storage::saved_data::SavedDataStore;
use hybrid_world::entity::EntityId;

use crate::global::Global;

/// The id of the saved data (`WorldBorder.TYPE`).
pub(crate) const SAVED_DATA: &str = "minecraft:world_border";

/// `getWorldBorder` at start: the saved settings applied at `game_time`, with the server's
/// `max-world-size`.
pub(crate) fn load(data: &SavedDataStore, game_time: i64, max_world_size: i32) -> WorldBorder {
    let settings = match data.read(SAVED_DATA) {
        Ok(Some(compound)) => Settings::from_nbt(&compound),
        Ok(None) => Settings::default(),
        Err(e) => {
            log::error!("Cannot read {SAVED_DATA}: {e}");
            Settings::default()
        }
    };
    let mut border = WorldBorder::new(settings, game_time);
    border.set_absolute_max_size(max_world_size);
    border
}

pub(crate) use hybrid_game::level::initialize_packet as initialize;

/// The tick state packets (`ClientboundTickingStatePacket.from`, `ClientboundTickingStepPacket.from`).
pub(crate) fn ticking(global: &Global) -> (TickingState, TickingStep) {
    global.ticking.packets()
}

/// What `sendLevelInfo` sends of the border and the tick state.
pub(crate) fn level_packets(border: &WorldBorder, global: &Global) -> LevelPackets {
    let (ticking, step) = ticking(global);
    LevelPackets {
        border: initialize(border),
        ticking,
        step,
    }
}

/// A world border packet to the players of one world, except those a plugin gave their own
/// border (`hybrid.client`).
pub(crate) fn broadcast_border_shared(
    global: &Global,
    entities: &hybrid_game::entities::Entities,
    shared: &std::sync::Arc<hybrid_protocol::SharedPacket>,
) {
    let views = &global.plugin.client_views;
    // Without own borders every player gets it: no lookup per player.
    let skip_own = views.any_own_border();
    let players = entities.all_players().filter(|&(id, _)| {
        !skip_own
            || entities
                .store
                .get(id)
                .is_none_or(|e| !views.has_own_border(e.uuid()))
    });
    for (_, player) in players {
        player.connection.sink.send_shared(shared);
    }
}

/// `broadcastAll(packet, dimension)`: to the players of one world.
pub(crate) fn broadcast_world<'a>(
    players: impl Iterator<Item = (EntityId, &'a hybrid_game::player::PlayerData)>,
    packet: &impl Packet,
) {
    let shared = hybrid_protocol::SharedPacket::of(packet);
    for (_, player) in players {
        player.connection.sink.send_shared(&shared);
    }
}
