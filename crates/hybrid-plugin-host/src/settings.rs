//! The host's settings: what the server tells it at load.

use std::path::PathBuf;
use std::sync::Arc;

use crate::packets::Protocol;

/// Settings of the host (`plugins.*` in `hybrid.toml`).
#[derive(Clone, Default)]
pub struct Settings {
    /// Load plugins at all.
    pub enabled: bool,
    /// Start without a plugin that crashed the server at the last run (same build) until its
    /// library changes, instead of loading it again.
    pub skip_crashed: bool,
    /// Development mode: `hybrid plugin reload <id>` loads a new build at runtime.
    pub development: bool,
    /// Pinned SHA-256 hashes: `id=hex,id=hex`.
    pub pins: String,
    /// Names of plugins of any kind the server must not run without: while one is not running
    /// only operators can join ([`PluginHost::review_required`](crate::PluginHost::review_required)).
    pub required: Vec<String>,
    /// Ids of packages that are not loaded (the caller logs why).
    pub skip: Vec<String>,
    /// The server's data version (providers and plugins built for another one are refused).
    pub data_version: i32,
    /// Provides Mojang's server jar (`vanilla_server_jar`); `None` when the server has none.
    pub server_jar: Option<ServerJar>,
    /// Early-phase server services available during plugin `load` before worlds exist.
    pub early_server: Option<Arc<dyn crate::ServerHost>>,
    /// The server's packet protocol for packet listeners; `None` refuses them
    /// ([`PacketProtocol`](crate::PacketProtocol)).
    pub packet_protocol: Option<Protocol>,
    /// The network layer's side of the plugins' HTTP connections on the game port; `None`
    /// refuses HTTP handlers ([`HttpPort`](crate::http::HttpPort)).
    pub http_port: Option<crate::http::HttpPortRef>,
    /// The data-driven registries plugins may change in `load` (`data.modify_registry`), e.g.
    /// `minecraft:worldgen/biome`; empty refuses every change.
    pub data_registries: Vec<String>,
    /// What the server is (`data.game`).
    pub game: Game,
    /// The built-in event kinds the server fires (`events.fired_kinds`); `None` for every
    /// kind of the definition. Subscribing to another one answers `UNSUPPORTED`.
    pub fired_events: Option<Vec<u32>>,
}

impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Settings")
            .field("enabled", &self.enabled)
            .field("required", &self.required)
            .field("http_port", &self.http_port)
            .field("skip_crashed", &self.skip_crashed)
            .field("development", &self.development)
            .field("pins", &self.pins)
            .field("skip", &self.skip)
            .field("data_version", &self.data_version)
            .field("server_jar", &self.server_jar)
            .field(
                "early_server",
                &self.early_server.as_ref().map(|_| "ServerHost"),
            )
            .field("packet_protocol", &self.packet_protocol)
            .field("data_registries", &self.data_registries)
            .field("game", &self.game)
            .field("fired_events", &self.fired_events)
            .finish()
    }
}

/// What the server is, for plugins (`data.game`); the data version is
/// [`Settings::data_version`].
#[derive(Clone, Debug, Default)]
pub struct Game {
    /// The Minecraft version it implements, e.g. `26.3`.
    pub minecraft: String,
    /// The protocol version of its clients.
    pub protocol: i32,
    /// The server software's name.
    pub brand: String,
    /// The server software's version.
    pub version: String,
}

/// Returns the path of Mojang's server jar, downloading it first when needed.
#[derive(Clone)]
pub struct ServerJar(pub Arc<dyn Fn() -> Result<PathBuf, String> + Send + Sync>);

impl std::fmt::Debug for ServerJar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ServerJar")
    }
}
