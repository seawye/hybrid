//! Native C ABI `scp.core` service table exposed via `hybrid_plugin::provide_service`.

use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

use hybrid_plugin::abi::Uuid;

/// Service name registered with `hybrid_plugin::provide_service`.
pub const SERVICE_NAME: &str = "scp.core";
/// Current `scp.core` ABI service version.
pub const SERVICE_VERSION: u32 = 1;

static CURRENT_PHASE: AtomicU8 = AtomicU8::new(0);
static ACTIVE_PLAYERS: AtomicU32 = AtomicU32::new(0);
static CURRENT_TICK: AtomicU32 = AtomicU32::new(0);

/// Version 1 `repr(C)` service table for `scp.core`.
#[repr(C)]
#[derive(Debug)]
pub struct ScpCoreService {
    /// Returns the current round phase (`0 = Lobby`, `1 = ActiveRound`, `2 = RoundEnding`).
    pub round_phase: extern "C" fn() -> u8,
    /// Returns the number of tracked online SCP players.
    pub player_count: extern "C" fn() -> u32,
    /// Returns the current round elapsed ticks (20 TPS).
    pub round_ticks: extern "C" fn() -> u32,
    /// Returns [`scp_protocol::RoleId::Spectator`] as `u8` (`0`) for cross-plugin role queries.
    pub default_spectator_role: extern "C" fn(_player: Uuid) -> u8,
}

extern "C" fn get_round_phase() -> u8 {
    CURRENT_PHASE.load(Ordering::Relaxed)
}

extern "C" fn get_player_count() -> u32 {
    ACTIVE_PLAYERS.load(Ordering::Relaxed)
}

extern "C" fn get_round_ticks() -> u32 {
    CURRENT_TICK.load(Ordering::Relaxed)
}

extern "C" fn get_default_spectator(_player: Uuid) -> u8 {
    scp_protocol::RoleId::Spectator.as_u8()
}

/// Static C ABI table registered with `hybrid_plugin::provide_service`.
pub static SCP_CORE_SERVICE: ScpCoreService = ScpCoreService {
    round_phase: get_round_phase,
    player_count: get_player_count,
    round_ticks: get_round_ticks,
    default_spectator_role: get_default_spectator,
};

/// Updates atomic snapshots published by [`SCP_CORE_SERVICE`].
pub fn publish_snapshot(phase: u8, players: u32, ticks: u32) {
    CURRENT_PHASE.store(phase, Ordering::Relaxed);
    ACTIVE_PLAYERS.store(players, Ordering::Relaxed);
    CURRENT_TICK.store(ticks, Ordering::Relaxed);
}
