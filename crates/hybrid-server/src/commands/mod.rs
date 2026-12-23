//! Commands: their execution lives in `hybrid-command-exec` and is re-exported here; the
//! `/hybrid` subcommands that drive the server itself (administration, backups,
//! restarts, schedules, pregeneration, plugins, the tunnel) live here, behind the
//! server's command frame.

pub use hybrid_command_exec::*;

mod admin_cmd;
pub(crate) mod backup_cmd;
pub(crate) mod config_cmd;
pub(crate) mod hybrid_cmd;
mod hybrid_debug;
mod lag_cmd;
mod multiversion_cmd;
mod operator;
pub(crate) mod paper_cmd;
pub(crate) mod plugin_manager;
pub(crate) mod plugins_cmd;
mod pregen_cmd;
mod restart_cmd;
pub(crate) mod schedule_cmd;
mod tunnel_cmd;
mod update_cmd;

pub(crate) use hybrid_cmd::profile_finished;
pub(crate) use lag_cmd::lag_finished;
pub(crate) use operator::handle as handle_admin;
