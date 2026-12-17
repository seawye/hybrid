//! Server-wide calls: broadcasts, statistics, the server list text, access lists.

use hybrid_abi::server::ServerStats;

use crate::error::Result;
use crate::raw;
use crate::text::Text;

/// Sends a chat message to every player.
pub fn broadcast(message: impl Into<Text>) -> Result<()> {
    raw::server::broadcast(&message.into())
}

/// The server's tick times, players, entities and chunks.
pub fn stats() -> Result<ServerStats> {
    raw::server::stats()
}

/// Sets the text of the server list.
pub fn set_motd(motd: &Text) -> Result<()> {
    raw::server::set_motd(motd)
}
