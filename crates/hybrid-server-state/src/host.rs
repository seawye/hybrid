//! The program around the server: the shell that runs it as its process (`hybrid`), or an
//! application that embeds it.

use std::path::PathBuf;

/// The tag of the development build this program is (`dev-YYYYMMDD-HHMM`, set as
/// `HYBRID_DEV_BUILD` by the dev build workflow); `None` for releases and own builds.
pub const DEV_BUILD: Option<&str> = option_env!("HYBRID_DEV_BUILD");

/// What the program around the server lets it do with the process (`ServerBuilder::host` of `hybrid-server`).
/// The default is an embedding application: the server replaces no program and keeps no
/// players across a restart.
#[derive(Clone, Debug, Default)]
pub struct Host {
    /// The program file of this process, which the server may replace with a downloaded update
    /// (`<program>.new`) and restart into with the players kept. `None`: updates are only
    /// announced and a restart disconnects the players.
    pub program: Option<PathBuf>,
    /// The static Linux build that started this program (`hybrid-gnu`) in its place to load
    /// the plugins: the program the server is started with, updated together with this one.
    pub launcher: Option<PathBuf>,
}

impl Host {
    /// The shell's host: the server is this process's program
    /// ([`hybrid_platform::process::program`]).
    pub fn this_program() -> Self {
        Self {
            program: hybrid_platform::process::program(),
            launcher: None,
        }
    }

    /// Whether a restart can keep the players connected: the server is its process's program
    /// and the target hands sockets over to the next one.
    pub fn hands_over(&self) -> bool {
        self.program.is_some() && hybrid_net::handover::SUPPORTED
    }
}
