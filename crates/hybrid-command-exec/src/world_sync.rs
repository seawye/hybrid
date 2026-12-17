//! The packets that tell the clients a world's difficulty, time and weather, shared by the
//! commands that change them and the server's tick.

use hybrid_game::survival::Rule;
use hybrid_protocol::packets::play::clientbound::{ChangeDifficulty, SetTime};
use hybrid_server_state::level::LevelState;

use crate::Parts;

/// `ClientboundChangeDifficultyPacket`.
pub fn change_difficulty(level: &LevelState) -> ChangeDifficulty {
    ChangeDifficulty {
        difficulty: level.difficulty().id(),
        locked: level.difficulty_locked(),
    }
}

/// The current `set_time` with all clocks (`createFullSyncPacket`).
pub fn full_time_sync(level: &LevelState) -> SetTime {
    let advance = level.rules().bool(Rule::ADVANCE_TIME);
    level.clocks().full_sync(level.game_time(), advance)
}

/// The `set_time` after `clock` changed.
pub fn clock_update(level: &LevelState, clock: usize) -> SetTime {
    let advance = level.rules().bool(Rule::ADVANCE_TIME);
    level
        .clocks()
        .update_packet(clock, level.game_time(), advance)
}

/// Sends `packet` to every player of the server (`broadcastAll`).
pub fn broadcast_all<P: hybrid_protocol::Packet>(global: &Parts<'_>, packet: &P) {
    global.roster.players.broadcast(packet, None);
}

/// Sends a clock packet to all players, with their own time to those that have one.
pub fn broadcast_time(global: &Parts<'_>, packet: &SetTime) {
    global
        .roster
        .players
        .broadcast_time(packet, |world| global.world.dimensions.default_clock(world));
}

/// The `weather` code of a world's weather for plugins (thunder needs rain).
pub fn weather_code(raining: bool, thundering: bool) -> u32 {
    use hybrid_abi::worlds::weather;
    match (raining, thundering) {
        (false, _) => weather::CLEAR,
        (true, false) => weather::RAIN,
        (true, true) => weather::THUNDER,
    }
}

/// The thunder flag before and now for `WEATHER_CHANGE` (`weather_thunder`).
pub fn thunder_bits(before: bool, now: bool) -> u32 {
    use hybrid_abi::events::weather_thunder;
    (if before { weather_thunder::BEFORE } else { 0 })
        | (if now { weather_thunder::NOW } else { 0 })
}
