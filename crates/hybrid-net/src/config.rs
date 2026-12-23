//! Settings of the built-in network pipeline. Every knob has a documented default; the server
//! maps them from its configuration files.

use hybrid_protocol::Bucket;
use std::net::SocketAddr;
use std::time::Duration;

/// Token bucket of one rate-limit class: `rate` packet costs per second, bursts up to `burst`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RateLimit {
    pub rate: f32,
    pub burst: f32,
}

impl RateLimit {
    /// The buckets of Paper's packet limiter (`packet-limiter.all-packets`): `rate` packets per
    /// second averaged over `interval` seconds (Paper: 500 over 7 s). Movement, interaction,
    /// inventory, answers to the server's pings and everything else each get that rate; chat,
    /// commands and plugin messages keep tighter buckets (the game throttles chat and commands
    /// on top, like Vanilla).
    pub fn buckets(rate: f32, interval: f32) -> [RateLimit; Bucket::COUNT] {
        let all = RateLimit {
            rate,
            burst: rate * interval,
        };
        let r = |rate: f32, burst: f32| RateLimit { rate, burst };
        // Default, KeepAlive, Movement, Chat, Command, Interact, Inventory, Payload.
        [
            all,
            all,
            all,
            r(10.0, 40.0),
            r(20.0, 60.0),
            all,
            all,
            r(50.0, 200.0),
        ]
    }
}

/// The server resource pack (`resource-pack*` and `require-resource-pack` of
/// `server.properties`, Vanilla's `ServerResourcePackInfo`).
#[derive(Debug, Clone, PartialEq)]
pub struct ResourcePackInfo {
    pub id: hybrid_protocol::types::Uuid,
    pub url: String,
    /// SHA-1 in hex; empty without one.
    pub hash: String,
    /// Players who decline it are kicked.
    pub required: bool,
    pub prompt: Option<hybrid_protocol::text::Component>,
}

/// Network settings.
#[derive(Debug, Clone)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent switches of server.properties and hybrid.toml"
)]
pub struct NetConfig {
    /// Address to listen on. Default `0.0.0.0:25565`.
    pub bind: SocketAddr,
    /// I/O threads of the network runtime. Default 2.
    pub io_threads: usize,
    /// Online mode: authenticate with the session server and encrypt. Default true (SEC-14).
    pub online_mode: bool,
    /// Pass the client address to the session server (`prevent-proxy-connections`). Default false.
    pub prevent_proxy_connections: bool,
    /// Compression threshold in bytes; negative turns compression off. Default 256.
    pub compression_threshold: i32,
    /// libdeflate level for outbound packets (1..=12). Default 4.
    pub compression_level: i32,
    /// `network.compression-level = "auto"`: large shared packets (chunk packets) of a
    /// connection whose link is the bottleneck get a slower, smaller level that keeps up with
    /// the link. Off: always `compression_level`. Default on.
    pub auto_compression: bool,
    /// Accept logins of clients transferred from another server. Default false.
    pub accepts_transfers: bool,
    /// Maximum open connections in total. Default 1024.
    pub max_connections: usize,
    /// Maximum connections per IP address that are not yet playing. Default 8 (SEC-18).
    pub max_pending_per_ip: u32,
    /// Maximum connections that are not yet playing, in total: logins that never finish cannot
    /// take the slots of players. Default 256.
    pub max_pending_connections: usize,
    /// New connections per IP address (IPv6: per /64) within 10 seconds; more are closed at
    /// once. Loopback addresses and a proxy that proved itself with valid forwarding data are
    /// exempt. 0 turns the throttle off. Default 40.
    pub max_new_connections_per_ip: u32,
    /// Decompressed bytes per second a client may send, with bursts of eight seconds plus one
    /// largest packet; above it the client is kicked like for too many packets. 0 turns the
    /// limit off. Default 1 MiB.
    pub max_inbound_bytes_per_second: u32,
    /// A socket that accepts no byte of a pending write for this long is closed. Default 30 s.
    pub write_timeout: Duration,
    /// Maximum concurrent session-server requests. Default 16.
    pub max_concurrent_auth: usize,
    /// Time allowed for handshake and status. Default 10 s.
    pub status_timeout: Duration,
    /// Time allowed for the login state (Vanilla: 600 ticks). Default 30 s.
    pub login_timeout: Duration,
    /// Time allowed for the configuration state. Default 60 s.
    pub configuration_timeout: Duration,
    /// Disconnect after this long without any packet (Vanilla's read timeout). Default 30 s.
    pub read_timeout: Duration,
    /// Keepalive interval and timeout (Vanilla: 15 s). Default 15 s.
    pub keepalive_interval: Duration,
    /// Timeout of the session-server request. Default 10 s.
    pub auth_timeout: Duration,
    /// Outbound bytes queued per connection before it is dropped as not reading (SEC-17).
    /// Default 8 MiB.
    pub max_outbound_bytes: usize,
    /// Inbound play packets queued per connection for the world (SEC-17); a full queue kicks.
    /// Default 4096 (about a minute of a playing client's packets, so server lag spikes never
    /// kick).
    pub max_inbound_packets: usize,
    /// Leave out a packet too large to send instead of closing the connection (a menu's
    /// content goes slot by slot). Chat packets are always left out, like in Vanilla. Default
    /// false (Vanilla).
    pub degrade_oversized_packets: bool,
    /// Joined connections waiting for the server (SEC-18). Default 256.
    pub max_pending_joins: usize,
    /// Rate limit per bucket, indexed by [`Bucket::index`] (SEC-16).
    pub rate_limits: [RateLimit; Bucket::COUNT],
    /// Server brand sent in configuration. Default "hybrid".
    pub brand: String,
    /// Secret of Velocity modern forwarding; with it, identities come from the proxy. Default
    /// none (off).
    pub forwarding_secret: Option<crate::velocity::Secret>,
    /// `BungeeCord` (legacy) forwarding: identities come unsigned from the handshake. Default
    /// false.
    pub bungee_forwarding: bool,
    /// With legacy forwarding, the `BungeeGuard` tokens one of which the proxy must present.
    /// Default none (unchecked).
    pub bungeeguard_tokens: Option<crate::bungee::Tokens>,
    /// Addresses or networks of the proxies (and NAT gateways) in front of the server: exempt
    /// from the per-address limits, and with legacy forwarding the only sources whose
    /// forwarded data is accepted. Default none.
    pub trusted_proxies: Vec<crate::limits::IpNet>,
    /// With forwarding on, also accept clients that connect directly (they log in normally).
    /// Default false: direct connections are refused (SEC-14).
    pub allow_direct_connections: bool,
    /// Login names may only use letters, digits, `_` and `.`. Default false (Vanilla: every
    /// printable ASCII character).
    pub reasonable_player_names: bool,
    /// Older client versions accepted through the multi-version layer. Default none.
    pub multiversion: hybrid_multiversion::Accepted,
    /// Answer server list pings (`enable-status`). Default true.
    pub enable_status: bool,
    /// Average packets per second after which a connection is kicked (`rate-limit`); 0 turns
    /// the check off. Default 0.
    pub rate_limit: u32,
    /// Show client addresses in the log (`log-ips`). Default true.
    pub log_ips: bool,
    /// The resource pack sent in configuration. Default none.
    pub resource_pack: Option<ResourcePackInfo>,
    /// The packs of single client versions, sent instead of `resource_pack`. Default none.
    pub resource_packs: crate::ResourcePacks,
    /// Links sent in configuration (`bug-report-link`). Default none.
    pub server_links: Vec<hybrid_protocol::packets::common::ServerLink>,
    /// Plugin channels the server receives, announced with `minecraft:register` in
    /// configuration. Default none.
    pub channels: Vec<&'static str>,
    /// Codes of conduct by lower-case language (`enable-code-of-conduct`). Default none.
    pub code_of_conduct: std::collections::BTreeMap<String, String>,
    /// The packet tap: where plugins listen on packets. Default: no listeners.
    pub tap: std::sync::Arc<hybrid_protocol::tap::PacketTap>,
    /// Runs on an I/O thread each time it runs out of work (the server hands back what the
    /// thread's allocator heap keeps). Default none.
    pub on_idle: Option<IdleHook>,
    /// Asked before a status request is answered (plugins' server list ping). Default none:
    /// the cached status goes out as it is.
    pub status_hook: Option<std::sync::Arc<dyn StatusHook>>,
    /// Asked which resource packs a client in its configuration gets besides the server's own
    /// (plugins). Default none.
    pub configure_hook: Option<std::sync::Arc<dyn ConfigureHook>>,
    /// Held by the server while its tick runs: the connections' writers start at its end
    /// instead of taking the core from it (machines with less than two cores). Default none:
    /// a flush wakes its writer at once.
    pub tick_gate: Option<std::sync::Arc<crate::TickGate>>,
    /// Connections on the game port that start with a plain HTTP request (`GET `, `HEAD` or `POST`)
    /// go here instead of being read as Minecraft: the Bedrock frontend's `NetherNet`
    /// signaling when Bedrock shares the Java port. Default none: every connection is
    /// Minecraft and nothing waits for its first bytes.
    pub http: Option<HttpSender>,
    /// The plugins' HTTP handlers of the game port: while one is there, connections that
    /// start with a plain HTTP request go to them first ([`crate::http`]). Default none.
    pub http_plugins: Option<std::sync::Arc<crate::http::HttpPlugins>>,
}

/// See [`NetConfig::http`]: an HTTP connection of the game port, its peer address and what was
/// read of it already (the head a plugin handler declined; usually nothing).
pub type HttpHandoff = (
    hybrid_platform::net::blocking::TcpStream,
    SocketAddr,
    Vec<u8>,
);
/// See [`NetConfig::http`].
pub type HttpSender = tokio::sync::mpsc::Sender<HttpHandoff>;
/// The receiving end of [`HttpSender`].
pub type HttpReceiver = tokio::sync::mpsc::Receiver<HttpHandoff>;

/// A status request as [`StatusHook::answer`] sees it.
#[derive(Debug, Clone, Copy)]
pub struct StatusRequest<'a> {
    /// The client's address.
    pub address: SocketAddr,
    /// The host name the client connected to, as its handshake sent it (with all that clients
    /// and proxies append).
    pub host: &'a str,
    /// The port the client connected to.
    pub port: u16,
    /// The client's protocol version.
    pub protocol: i32,
}

/// What a [`StatusHook`] answers a status request with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusAnswer {
    /// The cached status.
    Cached,
    /// This status JSON instead.
    Json(String),
    /// No answer: the connection is closed (the server looks offline).
    Refuse,
}

/// See [`NetConfig::status_hook`].
pub trait StatusHook: Send + Sync + std::fmt::Debug {
    /// Whether the hook wants to see status requests now (one cheap check per request; the
    /// cached status goes out at once otherwise).
    fn wants(&self) -> bool;
    /// The answer to a request, `json` the cached status; runs on a blocking thread and may
    /// wait.
    fn answer(&self, request: StatusRequest<'_>, json: &str) -> StatusAnswer;
}

/// A client in its configuration, as [`ConfigureHook::ask`] gets it.
#[derive(Debug)]
pub struct ConfigureRequest {
    /// The player who joins.
    pub player: hybrid_protocol::types::Uuid,
    pub name: String,
    /// The client's address.
    pub address: SocketAddr,
    /// The `host:port` the client connected to; empty when unknown.
    pub host: String,
    /// The client's language; empty when it has not sent it.
    pub locale: String,
    /// The client's own protocol version.
    pub protocol: i32,
    /// The connection's number.
    pub connection: u64,
    /// Takes the packs. Closed once the connection stopped waiting (it left, or the time is
    /// over); dropping it means none.
    pub answer: tokio::sync::oneshot::Sender<Vec<ResourcePackInfo>>,
}

/// See [`NetConfig::configure_hook`].
pub trait ConfigureHook: Send + Sync + std::fmt::Debug {
    /// Whether the hook wants to be asked now (one cheap check per joining client).
    fn wants(&self) -> bool;
    /// Takes a request; must return at once and answer from another thread.
    fn ask(&self, request: ConfigureRequest);
}

/// The hooks through which the server's plugins take part in the network.
#[derive(Debug, Clone, Default)]
pub struct Hooks {
    /// See [`NetConfig::status_hook`].
    pub status: Option<std::sync::Arc<dyn StatusHook>>,
    /// See [`NetConfig::configure_hook`].
    pub configure: Option<std::sync::Arc<dyn ConfigureHook>>,
}

/// See [`NetConfig::on_idle`].
#[derive(Clone)]
pub struct IdleHook(pub std::sync::Arc<dyn Fn() + Send + Sync>);

impl std::fmt::Debug for IdleHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("IdleHook")
    }
}

impl Default for NetConfig {
    fn default() -> Self {
        Self {
            bind: SocketAddr::from(([0, 0, 0, 0], 25565)),
            io_threads: 2,
            online_mode: true,
            prevent_proxy_connections: false,
            compression_threshold: 256,
            compression_level: 4,
            auto_compression: true,
            accepts_transfers: false,
            max_connections: 1024,
            max_pending_per_ip: 8,
            max_pending_connections: 256,
            max_new_connections_per_ip: 40,
            max_inbound_bytes_per_second: 1 << 20,
            write_timeout: Duration::from_secs(30),
            max_concurrent_auth: 16,
            status_timeout: Duration::from_secs(10),
            login_timeout: Duration::from_secs(30),
            configuration_timeout: Duration::from_secs(60),
            read_timeout: Duration::from_secs(30),
            keepalive_interval: Duration::from_secs(15),
            auth_timeout: Duration::from_secs(10),
            max_outbound_bytes: 8 << 20,
            max_inbound_packets: 4096,
            degrade_oversized_packets: false,
            max_pending_joins: 256,
            rate_limits: RateLimit::buckets(500.0, 7.0),
            brand: "hybrid".into(),
            forwarding_secret: None,
            bungee_forwarding: false,
            bungeeguard_tokens: None,
            trusted_proxies: Vec::new(),
            allow_direct_connections: false,
            reasonable_player_names: false,
            multiversion: hybrid_multiversion::Accepted::default(),
            enable_status: true,
            rate_limit: 0,
            log_ips: true,
            resource_pack: None,
            resource_packs: crate::ResourcePacks::default(),
            server_links: Vec::new(),
            channels: Vec::new(),
            code_of_conduct: std::collections::BTreeMap::new(),
            tap: std::sync::Arc::default(),
            on_idle: None,
            status_hook: None,
            configure_hook: None,
            tick_gate: None,
            http: None,
            http_plugins: None,
        }
    }
}
