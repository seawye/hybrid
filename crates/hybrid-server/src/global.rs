//! Server-wide state that worlds can read and change through narrow methods (architecture 4.7).

use std::sync::{Arc, OnceLock, Weak};

pub use hybrid_command_exec::Systems;
pub use hybrid_plugin_bridge::PluginParts;
pub use hybrid_server_state::parts::{ChatTypes, GameSlot, Roster, Ticking, WorldState};

/// Server-wide state shared with all worlds: named parts, each with one owner that changes
/// it, and the server frame's own fields. Everything else reads the parts.
#[derive(Debug)]
pub struct Global {
    /// Online players, operators, chat settings. Owner: login and the player handling.
    pub roster: Roster,
    /// Game time, game rules, dimensions, game data. Owner: the level and world handling.
    pub world: WorldState,
    /// Scoreboard, functions, tags, data packs, the command tree. Owner: data packs and
    /// command execution.
    pub systems: Systems,
    /// The server clock and `/tick`'s state. Owner: the tick loop.
    pub ticking: Ticking,
    /// Uptime, CPU samples, profiler, session recordings. Owner: diagnostics.
    pub diagnostics: ServerDiagnostics,
    /// The plugins and what they hold. Owner: the plugin bridge.
    pub plugin: PluginParts,
    /// Connections, frontends, server list data and console texts. Owner: the network layer.
    pub edge: Edge,
    /// The program around the server ([`crate::ServerBuilder::host`]).
    pub(crate) host: crate::Host,
    /// This value itself, for work handed to other worlds.
    pub(crate) this: Weak<Global>,
}

/// What the server reports about itself. Owner: diagnostics.
#[derive(Debug)]
pub struct ServerDiagnostics {
    /// Uptime, CPU samples and the profiler of `/hybrid`.
    pub(crate) stats: crate::diagnostics::Diagnostics,
    /// `debug.session-recording`: the running session of every world.
    pub(crate) session: crate::session_recording::Recorder,
    /// A count of the own commands run that may change what a session replay compares
    /// ([`hybrid_command_exec::syntax::HybridOp::changes_replay`]), for session recordings.
    pub(crate) own_interventions: std::sync::atomic::AtomicU64,
}

/// Connections, frontends and what the server tells clients and the console about itself.
/// Owner: the network layer.
#[derive(Debug)]
pub struct Edge {
    /// The Bedrock frontend's forms and players; set once it runs.
    pub(crate) bedrock: OnceLock<hybrid_bedrock::Forms>,
    /// The open connections by number (plugins talk to a connection in any state); set once
    /// the network runs.
    pub(crate) connections: OnceLock<hybrid_net::Connections>,
    /// The server's version as `hybrid --version` shows it (`/version`, Query).
    pub(crate) version: String,
    /// A message of the day a plugin set, for the server list to take over.
    pub(crate) motd: std::sync::Mutex<Option<hybrid_protocol::text::Component>>,
    /// `server_data` with the server list's MOTD and icon, sent to joining players
    /// (`ServerPlayer.sendServerStatus`).
    pub(crate) server_data: std::sync::RwLock<Arc<hybrid_protocol::SharedPacket>>,
    /// The server icon (a 64x64 PNG) of `server_data`.
    pub(crate) server_icon: Option<Vec<u8>>,
    /// Vanilla's English translations, for texts of the console and RCON.
    pub(crate) language: Arc<hybrid_protocol::text::Language>,
    /// `broadcast-console-to-ops`.
    pub(crate) broadcast_console_to_ops: bool,
    /// `broadcast-rcon-to-ops`.
    pub(crate) broadcast_rcon_to_ops: bool,
}

impl Edge {
    /// `Component.getString` in English, as the console and RCON show texts.
    pub(crate) fn english(&self, text: &hybrid_protocol::text::Component) -> String {
        text.to_string_in(&|key| self.language.get(key).map(str::to_owned))
    }

    /// [`Self::english`] with colours as `§` codes, for the server console (the logger shows
    /// them as terminal colours or strips them).
    pub(crate) fn console_text(&self, text: &hybrid_protocol::text::Component) -> String {
        text.to_legacy_in(&|key| self.language.get(key).map(str::to_owned))
    }
}

impl Global {
    /// A shared reference to this value (for tasks on other worlds).
    pub fn arc(&self) -> Option<Arc<Global>> {
        self.this.upgrade()
    }

    /// The parts command execution uses.
    pub fn parts(&self) -> hybrid_command_exec::Parts<'_> {
        hybrid_command_exec::Parts {
            roster: &self.roster,
            world: &self.world,
            systems: &self.systems,
            ticking: &self.ticking,
        }
    }
}
