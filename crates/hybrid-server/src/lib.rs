//! The server: startup, slot wiring, tick loop, world threads, compute pool, autosave, shutdown,
//! watchdog and metrics.
//!
//! Threads (architecture section 3): the server thread runs the tick loop and the global
//! phases; in parallel mode every world has its own tick thread; one compute pool does all
//! background and parallel-phase work; the watchdog watches the tick deadline.

mod admin;
pub mod anti_xray;
mod backup_tool;
mod blocks;
mod border;
pub mod budget;
mod chat;
mod chunk_packets;
mod chunk_tickets;
#[cfg(test)]
mod client_view_bench_tests;
use hybrid_plugin_bridge::client_views;
mod commands;
pub mod compute;
pub mod control;
mod diagnostics;
pub mod eula;
pub mod events;
mod frame;
use hybrid_command_exec::{command_state, scoreboard, systems};
use hybrid_server_state::{
    access, clock, dimensions, host, level, player_list, tick_rate, world_values,
};
mod generator_choice;
mod global;
mod hardware;
mod mobs;
mod net;
mod net_sink;
mod open_files;
mod operator;
mod oversized_chunks;
mod packs;
mod players;
mod plugin_recipes;
mod plugins;
mod profiler;
mod progress;
mod server;
mod session_recording;
pub mod slot;
mod spawn_speed;
mod startup;
mod survival;
mod test_bot;
mod tunnel;
mod updates;
mod watchdog;
mod waypoints;
mod world;
mod world_elsewhere;
mod world_format;
mod world_setup;
mod world_updates;
mod worlds;

pub use backup_tool::{backup_export, backup_list, backup_restore};
pub use blocks::{ItemScratch, ItemSettings, WorldLevel, finish_item, game_data, tick_item};
pub use clock::Clock;
pub use commands::{console_suggestions, install_command_runner, run_command_on_level};
pub use compute::{Compute, ComputePool, InlineScheduler, Job, Scheduler, Scope};
pub use dimensions::Dimensions;
pub use events::{EventSink, ServerEvent, ServerStats, TunnelStatus};
pub use frame::Frame;
pub use global::Global;
pub use host::Host;
pub use hybrid_game::player::player_actor;
pub use hybrid_net::{Inherited, SleepHandover, VirtualConnection, VirtualOpener};
pub use level::{load_block_facts, load_damage_types};
pub use mobs::{player_entity_action, player_vehicle_input};
pub use net::VanillaPack;
pub use player_list::{PlayerEntry, PlayerList, Uuid};
pub use scoreboard::{convert_team, entity_team, swap_scoreboard, team_push};
pub use server::{
    Ended, GlobalTask, Server, ServerBuilder, ServerHandle, StartError, VANILLA_DIMENSIONS,
};
pub use session_recording::{
    FORMAT as SESSION_FORMAT, Untracked, bedrock_players, dimension_folder,
};
pub use slot::{Origin, Slot, SlotError};
pub use systems::{CommandStorage, swap_command_storage};
pub use tick_rate::TickRateManager;
pub use updates::{PluginBuild, plugin_build};
pub use watchdog::{Heartbeat, WatchState, Watchdog};
pub use world::{ServerWorld, TickContext, WorldId, WorldTask};
pub use world_format::{convert_world, export_world, upgrade_world};
/// The world simulation rules of a configuration on a level's settings, for scenario worlds
/// that run another profile than `vanilla` (the fluid fuzzer, #372).
#[cfg(feature = "test-support")]
pub use world_setup::apply_simulation_rules;
pub use world_setup::spawn_table;

#[cfg(feature = "embedding")]
pub mod embedding;

#[cfg(feature = "embedding")]
use embedding::{embedded, embedded_config, vanilla_cache};
#[cfg(not(feature = "embedding"))]
const fn embedded() -> bool {
    false
}
#[cfg(not(feature = "embedding"))]
const fn embedded_config(_: &mut hybrid_config::Config) {}
#[cfg(not(feature = "embedding"))]
fn vanilla_cache(dir: &std::path::Path) -> std::path::PathBuf {
    dir.join("cache")
}
