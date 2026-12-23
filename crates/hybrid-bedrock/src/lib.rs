//! Bedrock Edition frontend (architecture 14.2).
//!
//! Accepts Bedrock clients over RakNet (UDP) or NetherNet (WebRTC on the same UDP port, signaling
//! over TCP), verifies their Xbox Live login, encrypts the connection and translates between
//! Bedrock packets and Java packets of the current version. Each Bedrock player becomes a
//! virtual connection (14.1) to the server, so the core stays Java-only and every translated
//! packet passes the same validation as a Java client's. The frontend runs on its own small
//! runtime and can run inside the server or a proxy.
//!
//! Translated: join, chunks (blocks, water layer, biomes), movement, other players (Bedrock
//! skins, Java skins from the texture server) and mobs with their flags, names, equipment and
//! effects, item entities, falling blocks and TNT, vehicles and riding, server authoritative
//! block breaking and placing, pistons, the inventory (item stack requests as Java clicks,
//! creative slots, the creative palette), every Java container menu (chests, crafting, furnaces,
//! anvils, trading and the rest) with the recipes, interacting with and attacking entities,
//! knockback, explosions, health, hunger, experience, death and respawn, dimension changes and
//! server switches behind a proxy, time and weather, the world border, particles and sounds that
//! have a Bedrock counterpart, chat, commands (the Java command tree with syntax hints), titles,
//! boss bars, scoreboards and teams, advancements, maps, dialogs, game mode and abilities. Biome
//! changes (`/fillbiome`) reach a Bedrock player as the whole chunk again, as Bedrock cannot
//! replace a chunk's biomes; removed recipes as the whole crafting data again, as Bedrock cannot
//! take single recipes back; the border warning time widens the particle wall of a moving
//! border. Sounds and particles Bedrock lacks take the closest Bedrock one (the pufferfish
//! sting as a bee sting, landing drips as falling ones, ...). Forms are offered to plugins
//! through [`Forms`].
//!
//! Not translated, for want of a Bedrock counterpart: statistics (Bedrock has no statistics
//! screen and nothing in its menus to ask for one), custom chat completions (Bedrock completes
//! commands only), deleted chat messages (Bedrock cannot take a chat line back), the tab list
//! header and footer (Bedrock's player list has neither), and particles and sounds with nothing
//! close on Bedrock or that need options Bedrock effects cannot take (block, item, dust and
//! potion colours, vibrations and trails, the pufferfish puffing up).

#![forbid(unsafe_code)]

mod batch;
mod blockentity;
mod budget;
mod chunk;
pub mod client;
mod commands;
mod data;
mod dump;
mod entity;
pub mod forms;
mod io;
mod items;
mod lan;
mod login;
mod looks;
mod names;
mod nbt;
mod nethernet;
mod num;
mod packets;
mod png;
mod properties;
mod raknet;
mod recipes;
mod session;
mod skin;
mod skin_cache;
mod text;
pub mod version;

use hybrid_platform::time::{Duration, Instant};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use hybrid_net::{ConnectionGuard, ConnectionLimiter, VirtualConnection, logged_addr};
use hybrid_platform::net::{TcpListener, UdpSocket};
use hybrid_protocol::types::GameProfile;
use rustc_hash::FxHashMap;
use tokio::sync::mpsc;

pub use forms::{BedrockPlayer, FormHandler, Forms, SendError};
pub use raknet::Limits as RakNetLimits;
pub use version::Version;

/// Opens the Java connection of a Bedrock player (a virtual connection in the server).
pub type Connector = Arc<dyn Fn(GameProfile, SocketAddr) -> VirtualConnection + Send + Sync>;

/// Settings of the frontend.
#[derive(Debug, Clone)]
pub struct BedrockConfig {
    /// UDP address to listen on.
    pub bind: SocketAddr,
    /// Require an Xbox Live identity. Off accepts any claimed identity: tests only.
    pub online_mode: bool,
    /// Oldest accepted Bedrock network protocol (0: every supported one, see
    /// [`version::SUPPORTED`]).
    pub min_protocol: i32,
    /// Prefix of Bedrock players' Java names.
    pub name_prefix: String,
    /// World name shown in the client.
    pub world_name: String,
    /// Connections at the same time.
    pub max_connections: u32,
    /// Connections per IP address (`RakNet` and `NetherNet` together).
    pub max_connections_per_ip: u32,
    /// Connections that are not playing yet (logins in progress), a share of
    /// `max_connections` so that half-open logins cannot take every slot.
    pub max_pending_logins: u32,
    /// Time to complete the login.
    pub login_timeout: Duration,
    /// Time without any datagram after which a peer is dropped.
    pub idle_timeout: Duration,
    /// Largest game batch after decompression (also the largest RakNet message).
    pub max_batch_size: usize,
    /// Packets in one batch.
    pub max_packets_per_batch: usize,
    /// Packets per second from one client.
    pub max_packets_per_second: u32,
    /// Batches below this many bytes are sent uncompressed.
    pub compression_threshold: u16,
    /// DEFLATE level (1-12).
    pub compression_level: i32,
    /// Largest chunk radius granted.
    pub max_view_distance: u8,
    /// Translated sections kept for all players.
    pub chunk_cache_sections: usize,
    /// Unacknowledged bytes after which chunk batches wait.
    pub chunk_backlog: usize,
    /// RakNet limits.
    pub raknet: raknet::Limits,
    /// Key file of the server's NetherNet identity (clients remember the key; `None`: a new
    /// key every start).
    pub identity_file: Option<std::path::PathBuf>,
    /// The Java server's English translations, to show its texts (empty: translation keys).
    pub language: Arc<hybrid_protocol::text::Language>,
    /// Directory for a debug dump of every session's packets (default: `HYBRID_BEDROCK_DUMP`,
    /// unset = no dump).
    pub packet_dump: Option<std::path::PathBuf>,
    /// `log-ips`: client addresses in the log.
    pub log_ips: bool,
    /// Where to answer NetherNet LAN discovery (`None`: off, nothing is bound).
    pub lan_discovery: Option<SocketAddr>,
    /// Where the attack cooldown shows (`bedrock.attack-indicator`).
    pub attack_indicator: AttackIndicator,
}

/// Where the attack cooldown indicator shows (the Java client draws it at the crosshair).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AttackIndicator {
    /// The action bar above the hotbar; the server's action bar texts win.
    #[default]
    ActionBar,
    /// One title above the crosshair.
    Title,
    Off,
}

impl Default for BedrockConfig {
    fn default() -> Self {
        Self {
            bind: SocketAddr::from(([0, 0, 0, 0], 19132)),
            online_mode: true,
            min_protocol: 0,
            name_prefix: ".".into(),
            world_name: "Hybrid".into(),
            max_connections: 1000,
            max_connections_per_ip: 8,
            max_pending_logins: 64,
            login_timeout: Duration::from_secs(30),
            idle_timeout: Duration::from_secs(15),
            max_batch_size: 4 << 20,
            max_packets_per_batch: 1024,
            max_packets_per_second: 1000,
            compression_threshold: 256,
            compression_level: 6,
            max_view_distance: 12,
            chunk_cache_sections: 16_384,
            chunk_backlog: 512 << 10,
            raknet: raknet::Limits::default(),
            identity_file: None,
            language: Arc::default(),
            packet_dump: dump::dir_from_env(),
            log_ips: true,
            lan_discovery: None,
            attack_indicator: AttackIndicator::default(),
        }
    }
}

impl BedrockConfig {
    /// Whether clients of `protocol` may join (it must also be supported).
    pub fn accepts(&self, protocol: i32) -> bool {
        protocol >= self.min_protocol
    }

    /// The oldest and the newest accepted version.
    pub fn accepted_range(&self) -> (&'static Version, &'static Version) {
        let oldest = version::SUPPORTED
            .iter()
            .copied()
            .find(|v| self.accepts(v.protocol))
            .unwrap_or_else(Version::latest);
        (oldest, Version::latest())
    }
}

/// Server list values, updated by the server.
#[derive(Debug)]
pub struct Status {
    motd: RwLock<String>,
    online: AtomicU32,
    max: AtomicU32,
}

impl Status {
    /// Initial values.
    pub fn new(motd: &str, max: u32) -> Self {
        Self {
            motd: RwLock::new(motd.into()),
            online: AtomicU32::new(0),
            max: AtomicU32::new(max),
        }
    }

    /// Sets the online player count.
    pub fn set_online(&self, n: u32) {
        self.online.store(n, Ordering::Relaxed);
    }

    /// Sets the maximum player count.
    pub fn set_max(&self, n: u32) {
        self.max.store(n, Ordering::Relaxed);
    }

    /// Sets the message of the day (first line).
    pub fn set_motd(&self, motd: &str) {
        if let Ok(mut g) = self.motd.write() {
            *g = motd.into();
        }
    }

    /// Message of the day, online and maximum players.
    fn values(&self) -> (String, u32, u32) {
        (
            self.motd.read().map(|m| m.clone()).unwrap_or_default(),
            self.online.load(Ordering::Relaxed),
            self.max.load(Ordering::Relaxed),
        )
    }

    fn pong_text(&self, guid: i64, port: u16) -> String {
        let clean = |s: &str| -> String {
            s.chars()
                .filter(|c| *c != ';' && !c.is_control())
                .take(64)
                .collect()
        };
        let motd = self.motd.read().map(|m| clean(&m)).unwrap_or_default();
        format!(
            "MCPE;{motd};{};{};{};{};{guid};Hybrid;Survival;1;{port};{port};0;",
            Version::latest().protocol,
            Version::latest().name(),
            self.online.load(Ordering::Relaxed),
            self.max.load(Ordering::Relaxed),
        )
    }
}

/// The running frontend.
pub struct Frontend {
    runtime: tokio::runtime::Runtime,
    local_addr: SocketAddr,
    forms: Forms,
    shared: Arc<session::Shared>,
    socket: Arc<UdpSocket>,
    /// The `NetherNet` signaling listener's accept loop and a second descriptor of it.
    signaling: Option<(
        tokio::task::AbortHandle,
        Option<hybrid_platform::net::blocking::TcpListener>,
    )>,
    /// The LAN discovery task (`bedrock.lan-discovery`).
    lan: Option<tokio::task::AbortHandle>,
}

impl std::fmt::Debug for Frontend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Frontend")
            .field("local_addr", &self.local_addr)
            .finish_non_exhaustive()
    }
}

impl Frontend {
    /// Binds the UDP socket and starts accepting Bedrock players.
    pub fn start(
        config: BedrockConfig,
        connector: Connector,
        status: Arc<Status>,
        threads: usize,
    ) -> std::io::Result<Self> {
        Self::start_inherited(config, connector, status, threads, None, None)
    }

    /// [`Frontend::start`] on the sockets a previous server process handed over
    /// ([`Frontend::hand_over`]) when they are bound to the configured address. With `java`,
    /// Bedrock shares the port with the Java listener, which owns TCP: the `NetherNet`
    /// signaling comes from it ([`hybrid_net::NetConfig::http`]) instead of a listener of
    /// its own.
    pub fn start_inherited(
        config: BedrockConfig,
        connector: Connector,
        status: Arc<Status>,
        threads: usize,
        inherited: Option<hybrid_net::handover::BedrockSockets>,
        java: Option<hybrid_net::HttpReceiver>,
    ) -> std::io::Result<Self> {
        login::check_name_prefix(&config.name_prefix)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
        #[expect(
            clippy::disallowed_methods,
            reason = "its threads get the server's stack below"
        )]
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .thread_stack_size(hybrid_platform::thread::STACK)
            .worker_threads(threads.max(1))
            .thread_name("hybrid-bedrock")
            .enable_io()
            .enable_time()
            .build()?;
        let inherited = inherited.filter(|s| s.udp.local_addr().ok() == Some(config.bind));
        let (socket, inherited_signaling) = match inherited {
            Some(s) => {
                s.udp.set_nonblocking(true)?;
                let _guard = runtime.enter();
                (UdpSocket::from_std(s.udp)?, s.signaling)
            }
            None => (
                runtime.block_on(hybrid_platform::net::bind_udp(config.bind))?,
                None,
            ),
        };
        let local_addr = socket.local_addr()?;
        let inherited_signaling = inherited_signaling
            .filter(|l| l.local_addr().ok() == Some(local_addr))
            .and_then(|l| {
                l.set_nonblocking(true).ok()?;
                let _guard = runtime.enter();
                TcpListener::from_std(l).ok()
            });
        // NetherNet signaling on the same port over TCP (clients since 1.26.60 need it).
        let signaling = match java {
            Some(java) => Some(nethernet::Incoming::Java(java)),
            None => match inherited_signaling.map_or_else(
                || runtime.block_on(hybrid_platform::net::listen(local_addr)),
                Ok,
            ) {
                Ok(l) => Some(nethernet::Incoming::Listener(l)),
                Err(e) => {
                    log::warn!(
                        "Bedrock NetherNet signaling cannot listen on TCP {local_addr}: {e}; Bedrock 1.26.60 and newer cannot join"
                    );
                    None
                }
            },
        };
        // A RakNet session's address, or `None` when a NetherNet session ended.
        let (closed_tx, closed_rx) = mpsc::unbounded_channel::<Option<SocketAddr>>();
        let hub = Arc::new(nethernet::Hub::new(
            config.identity_file.as_deref(),
            closed_tx.clone(),
        ));
        let keys = Arc::new(login::TokenKeys::default());
        if config.online_mode {
            login::spawn_key_refresh(Arc::clone(&keys), runtime.handle());
        } else {
            log::warn!("Bedrock online mode is off: Bedrock identities are not verified");
        }
        let accepted: Vec<String> = version::SUPPORTED
            .iter()
            .filter(|v| config.accepts(v.protocol))
            .map(|v| format!("{} (protocol {})", v.releases, v.protocol))
            .collect();
        log::info!(
            "Bedrock listening on UDP {local_addr}{} for {}",
            match &signaling {
                Some(nethernet::Incoming::Listener(_)) => " and TCP (NetherNet)",
                Some(nethernet::Incoming::Java(_)) => " and TCP (NetherNet, shared with Java)",
                None => "",
            },
            accepted.join(", ")
        );
        let entity_types = entity_types();
        let forms = Arc::new(forms::FormRegistry::default());
        let shared = Arc::new(session::Shared {
            cache: chunk::ChunkCache::new(config.chunk_cache_sections),
            pending: places(config.max_pending_logins, config.max_connections_per_ip),
            offered: places(
                MAX_OFFERED,
                MAX_OFFERED_PER_IP.min(config.max_connections_per_ip),
            ),
            config,
            connector,
            keys,
            skins: Mutex::new(FxHashMap::default()),
            plain: Arc::new(skin::Skin::plain()),
            status,
            guid: i64::from_ne_bytes(hybrid_net::rand_bytes()),
            entity_types,
            java_skins: Arc::default(),
            forms: Arc::clone(&forms),
            tags: Mutex::default(),
            names: names::Names::default(),
            joins: Mutex::default(),
            skin_bytes: Mutex::new(session::skin_budget()),
            restarting: std::sync::atomic::AtomicBool::new(false),
        });
        let socket = Arc::new(socket);
        let signaling = signaling.map(|incoming| {
            let copy = match &incoming {
                nethernet::Incoming::Listener(l) => second_descriptor(l),
                nethernet::Incoming::Java(_) => None,
            };
            let task = runtime.spawn(nethernet::serve(
                incoming,
                Arc::clone(&shared),
                Arc::clone(&hub),
                Arc::clone(&socket),
            ));
            (task.abort_handle(), copy)
        });
        let lan = shared.config.lan_discovery.map(|bind| {
            runtime
                .spawn(lan::run(
                    bind,
                    Arc::clone(&shared),
                    Arc::clone(&hub),
                    Arc::clone(&socket),
                ))
                .abort_handle()
        });
        runtime.spawn(listen(
            Arc::clone(&socket),
            Arc::clone(&shared),
            hub,
            closed_tx,
            closed_rx,
        ));
        Ok(Self {
            runtime,
            shared,
            socket,
            signaling,
            lan,
            local_addr,
            forms: Forms(forms),
        })
    }

    /// Sends forms to the frontend's players.
    pub fn forms(&self) -> Forms {
        self.forms.clone()
    }

    /// The bound address.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// A restart that keeps the players (`restart.keep-players`): from now on the players are
    /// sent back to the address they joined (`transfer`) instead of being disconnected, no new
    /// connection is accepted, and the sockets are returned for the new server process, where
    /// the players' connection attempts wait meanwhile.
    pub fn hand_over(&self) -> Option<hybrid_net::handover::BedrockSockets> {
        self.shared.restarting.store(true, Ordering::Release);
        // The next process binds the discovery port (it retries while this one lets it go).
        if let Some(lan) = &self.lan {
            lan.abort();
        }
        let signaling = self.signaling.as_ref().and_then(|(task, copy)| {
            task.abort();
            copy.as_ref().and_then(|l| l.try_clone().ok())
        });
        Some(hybrid_net::handover::BedrockSockets {
            udp: udp_copy(&self.socket)?,
            signaling,
        })
    }

    /// Stops the frontend and drops all Bedrock connections.
    pub fn shutdown(self) {
        self.runtime.shutdown_timeout(Duration::from_secs(1));
    }
}

/// A second descriptor of a listening socket, kept for [`Frontend::hand_over`].
fn second_descriptor(
    listener: &TcpListener,
) -> Option<hybrid_platform::net::blocking::TcpListener> {
    hybrid_platform::net::duplicate_listener(listener).ok()
}

fn udp_copy(socket: &UdpSocket) -> Option<hybrid_platform::net::blocking::UdpSocket> {
    hybrid_platform::net::duplicate_udp(socket).ok()
}

/// Entity identifiers the client knows (from the `available_actor_identifiers` data).
pub(crate) fn entity_types() -> rustc_hash::FxHashSet<String> {
    let bytes = data::ENTITY_IDENTIFIERS;
    let mut set = rustc_hash::FxHashSet::default();
    let needle = b"minecraft:";
    let mut i = 0usize;
    while let Some(pos) = bytes
        .get(i..)
        .and_then(|rest| rest.windows(needle.len()).position(|w| w == needle))
    {
        let start = i.saturating_add(pos);
        let end = bytes
            .get(start..)
            .unwrap_or_default()
            .iter()
            .position(|b| !(b.is_ascii_lowercase() || b.is_ascii_digit() || b"_:.".contains(b)))
            .map_or(bytes.len(), |n| start.saturating_add(n));
        if let Some(s) = bytes
            .get(start..end)
            .and_then(|s| std::str::from_utf8(s).ok())
        {
            set.insert(s.to_owned());
        }
        i = end.max(start.saturating_add(1));
    }
    set
}

/// Sessions from LAN discovery offers whose client has not sent a datagram yet, in total and
/// per address (the address of an offer is not verified).
const MAX_OFFERED: u32 = 16;
const MAX_OFFERED_PER_IP: u32 = 4;

/// Places of connections that are not playing yet: `max` in total, `per_ip` for one address
/// group, fewer when most are taken.
pub(crate) fn places(max: u32, per_ip: u32) -> Arc<ConnectionLimiter> {
    ConnectionLimiter::new(usize::try_from(max).unwrap_or(usize::MAX), per_ip)
}

/// Runs its closure when dropped, also when the task that holds it panics.
pub(crate) struct Defer<F: FnOnce()>(pub Option<F>);

impl<F: FnOnce()> Drop for Defer<F> {
    fn drop(&mut self) {
        if let Some(f) = self.0.take() {
            f();
        }
    }
}

/// Unconnected requests (pings, handshake starts) answered per network and second.
const UNCONNECTED_PER_NETWORK: u32 = 50;
/// Pongs at once and per second in total (bounds what spoofed pings make the server send) ...
const PONGS: (usize, usize) = (500, 2000);
/// ... except the first ping of each network in a second, which has these as well. They come
/// back all the time, so many networks share them instead of the first ones taking all of a second.
const RESERVED_PONGS: (usize, usize) = (1500, 6000);

/// A connected peer as the listener sees it: its session's datagram queue.
enum Peer {
    Rak(nethernet::Inbox),
    Net(nethernet::Inbox),
}

/// The UDP loop: unconnected messages here, connected datagrams to their session task.
async fn listen(
    socket: Arc<UdpSocket>,
    shared: Arc<session::Shared>,
    hub: Arc<nethernet::Hub>,
    closed_tx: mpsc::UnboundedSender<Option<SocketAddr>>,
    mut closed_rx: mpsc::UnboundedReceiver<Option<SocketAddr>>,
) {
    let mut buf = vec![0u8; 2048];
    let mut peers: FxHashMap<SocketAddr, Peer> = FxHashMap::default();
    // RakNet sessions (NetherNet sessions are counted by the hub; both share its per-address
    // counts).
    let mut rak_sessions = 0u32;
    let mut unconnected = raknet::PerNetwork::new(
        Duration::from_secs(1),
        UNCONNECTED_PER_NETWORK,
        hybrid_platform::time::now(),
    );
    let mut cookies = raknet::Cookies::new(hybrid_platform::time::now());
    let guid = shared.guid;
    let port = socket.local_addr().map_or(0, |a| a.port());
    let start = hybrid_platform::time::now();
    let mut pongs = budget::Budget::new(PONGS, start);
    let mut reserved_pongs = budget::Budget::new(RESERVED_PONGS, start);
    // Refused handshakes are logged at most every few seconds (spoofed floods cannot spam).
    let mut refusal_logged: Option<Instant> = None;
    let mut log_refusal = |now: Instant, message: std::fmt::Arguments<'_>| {
        if refusal_logged.is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_secs(5))
        {
            refusal_logged = Some(now);
            log::warn!("{message}");
        }
    };
    loop {
        let (n, from) = tokio::select! {
            r = socket.recv_from(&mut buf) => match r {
                Ok(v) => v,
                Err(e) => {
                    // ICMP errors of earlier sends surface here on some systems.
                    log::trace!("Bedrock UDP receive error: {e}");
                    continue;
                }
            },
            Some(closed) = closed_rx.recv() => {
                match closed {
                    Some(addr) => {
                        if let Some(Peer::Rak(_)) = peers.remove(&addr) {
                            rak_sessions = rak_sessions.saturating_sub(1);
                            hub.release_ip(addr.ip());
                        }
                    }
                    None => peers.retain(|_, p| match p {
                        Peer::Net(tx) => !tx.is_closed(),
                        Peer::Rak(_) => true,
                    }),
                }
                continue;
            }
        };
        let data = buf.get(..n).unwrap_or_default();
        let Some(&kind) = data.first() else {
            continue;
        };
        match peers.get(&from) {
            // A full queue drops the datagram; RakNet and SCTP recover.
            Some(Peer::Rak(tx)) if kind & 0x80 != 0 => {
                let _ = tx.try_send((from, data.to_vec()));
                continue;
            }
            Some(Peer::Net(tx)) => {
                let _ = tx.try_send((from, data.to_vec()));
                continue;
            }
            _ => {}
        }
        // Restarting: new connections wait for the next server process; pings are answered.
        if shared.restarting.load(Ordering::Acquire) && !peers.contains_key(&from) && !ping(kind) {
            continue;
        }
        // The first STUN request of a NetherNet client names its session; it never takes over
        // the address of another peer.
        if !peers.contains_key(&from)
            && let Some(tx) = hub.route(data)
        {
            let _ = tx.try_send((from, data.to_vec()));
            peers.insert(from, Peer::Net(tx));
            continue;
        }
        let (now, shown) = (
            hybrid_platform::time::now(),
            logged_addr(from, shared.config.log_ips),
        );
        cookies.rotate(now);
        let unanswered = matches!(
            kind,
            raknet::id::UNCONNECTED_PING
                | raknet::id::UNCONNECTED_PING_OPEN
                | raknet::id::OPEN_CONNECTION_REQUEST_1
        );
        let mut network_count = 0;
        if unanswered {
            match unconnected.count(from.ip(), now) {
                Some(n) => network_count = n,
                None => continue,
            }
        }
        match kind {
            raknet::id::UNCONNECTED_PING | raknet::id::UNCONNECTED_PING_OPEN => {
                pongs.refill(now);
                reserved_pongs.refill(now);
                if !(pongs.take(1) || network_count <= 1 && reserved_pongs.take(1)) {
                    continue;
                }
                if let Some(pong) = raknet::pong(data, guid, &shared.status.pong_text(guid, port)) {
                    let _ = socket.try_send_to(&pong, from);
                }
            }
            raknet::id::OPEN_CONNECTION_REQUEST_1 => {
                let Some((protocol, mtu)) = raknet::parse_request_1(data) else {
                    continue;
                };
                if protocol != raknet::PROTOCOL {
                    log_refusal(
                        now,
                        format_args!(
                            "Bedrock client {shown} uses RakNet protocol {protocol}, not {}",
                            raknet::PROTOCOL
                        ),
                    );
                    let _ = socket.try_send_to(&raknet::incompatible(guid), from);
                    continue;
                }
                let mtu = mtu.clamp(raknet::MIN_MTU, raknet::MAX_MTU);
                let _ = socket.try_send_to(&raknet::reply_1(guid, cookies.issue(from), mtu), from);
            }
            raknet::id::OPEN_CONNECTION_REQUEST_2 => {
                let Some((cookie, mtu, _client)) = raknet::parse_request_2(data) else {
                    continue;
                };
                if !cookies.check(from, cookie) {
                    log::debug!("Bedrock handshake from {shown} with a stale cookie");
                    continue;
                }
                let mtu = mtu.clamp(raknet::MIN_MTU, raknet::MAX_MTU);
                if let std::collections::hash_map::Entry::Vacant(slot) = peers.entry(from) {
                    let pending = match admit_rak(&shared, &hub, rak_sessions, from) {
                        Ok(p) => p,
                        Err(why) => {
                            log_refusal(
                                now,
                                format_args!("Bedrock connection from {shown} refused: {why}"),
                            );
                            continue;
                        }
                    };
                    let tx = spawn_rak(&shared, &socket, &closed_tx, from, mtu, pending);
                    slot.insert(Peer::Rak(tx));
                    rak_sessions = rak_sessions.saturating_add(1);
                }
                let _ = socket.try_send_to(&raknet::reply_2(guid, from, mtu), from);
            }
            _ => {}
        }
    }
}

/// An unconnected ping (the server list).
fn ping(kind: u8) -> bool {
    matches!(
        kind,
        raknet::id::UNCONNECTED_PING | raknet::id::UNCONNECTED_PING_OPEN
    )
}

/// Admits a new `RakNet` peer: its slot among the logins, or why it is refused.
fn admit_rak(
    shared: &session::Shared,
    hub: &nethernet::Hub,
    rak_sessions: u32,
    from: SocketAddr,
) -> Result<ConnectionGuard, &'static str> {
    let config = &shared.config;
    if rak_sessions >= config.max_connections {
        return Err("too many connections");
    }
    let pending = shared
        .pending
        .admit(from.ip())
        .ok_or("too many logins in progress")?;
    if !hub.admit_ip(from.ip(), config.max_connections_per_ip) {
        return Err("too many connections from this address");
    }
    Ok(pending)
}

/// Starts the session of a new `RakNet` peer; its datagram queue. The UDP loop learns when it ends,
/// also when it panics.
fn spawn_rak(
    shared: &Arc<session::Shared>,
    socket: &Arc<UdpSocket>,
    closed: &mpsc::UnboundedSender<Option<SocketAddr>>,
    from: SocketAddr,
    mtu: u16,
    pending: ConnectionGuard,
) -> nethernet::Inbox {
    let (tx, rx) = mpsc::channel(512);
    let (shared, socket, closed) = (Arc::clone(shared), Arc::clone(socket), closed.clone());
    let link = session::Link::Rak(Box::new(raknet::RakConn::new(
        from,
        mtu,
        shared.config.raknet,
        hybrid_platform::time::now(),
    )));
    tokio::spawn(async move {
        let _closed = Defer(Some(move || {
            let _ = closed.send(Some(from));
        }));
        session::run(shared, socket, from, link, rx, pending).await;
    });
    tx
}
