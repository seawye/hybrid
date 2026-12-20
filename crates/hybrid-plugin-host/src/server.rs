//! What the plugin host itself needs from the server, beyond the plugin API ([`crate::api`]).

use crate::{WorldTask, api};

/// The server as the host uses it: every `[global]` function of the plugin API
/// ([`api::Server`]) plus the services the host needs for its own work.
pub trait ServerHost: api::Server {
    /// Runs a job on a background thread (background tasks).
    fn spawn_background(&self, job: Box<dyn FnOnce() + Send>);
    /// Saves and stops the server (a provider failed).
    fn shutdown(&self, reason: &str);
    /// Queues `task` for a world's owner, run between the world's ticks; `false` for an
    /// unknown or unloaded world. A task that cannot run any more (the world unloads, the
    /// server stops) is dropped unrun.
    fn run_on_world(&self, world: u32, task: WorldTask) -> bool;
    /// A plugin was disabled: the server drops what it holds for it (chunk tickets).
    fn plugin_disabled(&self, plugin: &str);
    /// Whether a player is an operator (the fallback of permission checks).
    fn is_operator(&self, player: u128) -> bool;
    /// The index of an online player's world (task owners that follow a player).
    fn player_world(&self, player: u128) -> Option<u32>;
    /// Queues a plugin's chunk request to its world (`hybrid.chunks` 1.1 `request`); the
    /// world reports it with `token` to [`crate::PluginHost::chunk_requests_done`] once it
    /// ended.
    fn request_chunk(
        &self,
        _request: crate::ChunkRequest<'_>,
    ) -> Result<(), hybrid_abi::Status> {
        Err(hybrid_abi::status::UNSUPPORTED)
    }
}

impl dyn ServerHost {
    /// The server as the plugin API sees it.
    pub(crate) fn api(&self) -> &dyn api::Server {
        self
    }
}
