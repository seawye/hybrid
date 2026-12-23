//! The packets that tell the clients a world's difficulty, time and weather, shared by the
//! commands that change them and the server's tick.

use hybrid_game::level::WorldValues;
use hybrid_protocol::packets::play::clientbound::{ChangeDifficulty, SetTime};
use hybrid_server_state::parts::WorldState;

use crate::{Parts, WorldId};

/// `ClientboundChangeDifficultyPacket` of a world.
pub fn change_difficulty(state: &WorldState, world: WorldId) -> ChangeDifficulty {
    ChangeDifficulty {
        difficulty: state.values(world).difficulty().id(),
        locked: state.level.difficulty_locked(),
    }
}

/// The current `set_time` with all clocks of a world (`createFullSyncPacket`).
pub fn full_time_sync(state: &WorldState, world: WorldId) -> SetTime {
    let values = state.values(world);
    let advance = values.advance_time();
    values.clocks().full_sync(state.level.game_time(), advance)
}

/// The `set_time` after `clock` of a world changed.
pub fn clock_update(state: &WorldState, world: WorldId, clock: usize) -> SetTime {
    let values = state.values(world);
    let advance = values.advance_time();
    values
        .clocks()
        .update_packet(clock, state.level.game_time(), advance)
}

/// The worlds a change in `world` reaches: those that have the changed part of its values
/// (`same`) as well. All of them (Vanilla's `broadcastAll`) unless each world has its own.
pub fn sharing(
    state: &WorldState,
    world: WorldId,
    same: fn(&WorldValues, &WorldValues) -> bool,
) -> impl Fn(WorldId) -> bool + '_ {
    move |other| other == world || same(state.values(world), state.values(other))
}

/// Sends the difficulty of `world` to the players it applies to.
pub fn broadcast_difficulty(global: &Parts<'_>, world: WorldId) {
    global.roster.players.broadcast_in(
        &change_difficulty(global.world, world),
        sharing(global.world, world, WorldValues::same_difficulty),
    );
}

/// Sends a clock packet of `world` to the players on its clocks, with their own time to those
/// that have one.
pub fn broadcast_time(global: &Parts<'_>, world: WorldId, packet: &SetTime) {
    global.roster.players.broadcast_time(
        packet,
        sharing(global.world, world, WorldValues::same_clocks),
        |world| global.world.dimensions.default_clock(world),
    );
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
