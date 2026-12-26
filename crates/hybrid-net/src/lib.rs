//! Built-in network pipeline: listener, I/O threads, connection state machine (handshake,
//! status, login, configuration), authentication, rate limits, bounded queues and virtual
//! connections.
//!
//! The pipeline runs on its own small tokio runtime; the game never touches it. A connection
//! reaches the server only after configuration, as a [`Joined`] with a bounded inbound queue of
//! validated play packets and an [`Outbound`] handle.

pub mod accept_retry;
mod auth;
mod bodies;
pub mod bungee;
mod compression;
mod config;
mod configuration;
mod conn;
mod connections;
mod ending;
pub mod handover;
pub mod http;
mod limits;
mod outbound;
mod oversized;
mod player;
pub mod profiles;
pub mod query;
pub mod rcon;
mod resource_packs;
mod sent_log;
pub mod services;
mod status;
pub mod tunnel;
mod urgent;
pub mod velocity;

/// The play plugin channel on which a server asks the `hybrid-proxy` in front of it to run
/// one of the proxy's commands for the player (`portals.proxy-command`): the command line
/// without the slash, as UTF-8.
pub const PROXY_COMMAND_CHANNEL: &str = "hybrid:proxy_command";

pub use auth::{
    AuthResult, Authenticator, KeyPair, SessionServer, changed_profile, is_valid_player_name,
    off_io, properties_json, server_hash,
};
pub use bodies::{BodyReceiver, BodySender, body_channel};
pub use config::{
    ConfigureHook, ConfigureRequest, Hooks, HttpHandoff, HttpReceiver, HttpSender, IdleHook,
    NetConfig, RateLimit, ResourcePackInfo, StatusAnswer, StatusHook, StatusRequest,
};
pub use configuration::{ConfigurationData, network_tags};
pub use conn::rand_bytes;
pub use connections::{ConnectionError, Connections, NetMemory};
pub use hybrid_protocol::{Inbound, SharedPacket};
pub use limits::{
    AddressMap, Admission, ConnectionGuard, ConnectionLimiter, ConnectionLimits, IpNet, Slot,
    ip_key,
};
pub use outbound::{Outbound, TickGate};
pub use player::{ClientDetails, Injector, Joined, Latency, LoginCheck};
pub use resource_packs::{CLIENT_VERSION_CHANNEL, FILE as RESOURCE_PACKS_FILE, ResourcePacks};
pub use status::{MAX_STATUS, StatusCache, StatusInfo, status_fits};

use hybrid_protocol::text::{Component, style};
use hybrid_protocol::types::{GameProfile, Uuid};
use std::net::SocketAddr;

/// A client address as the log shows it: the address itself, or a placeholder with
/// `log-ips=false`. Every log line with a client address goes through it.
#[derive(Clone, Copy, Debug)]
pub struct LoggedAddr<A> {
    addr: A,
    show: bool,
}

impl<A: std::fmt::Display> std::fmt::Display for LoggedAddr<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.show {
            self.addr.fmt(f)
        } else {
            f.write_str("<ip address withheld>")
        }
    }
}

/// `addr` for a log line; `show` is `log-ips`.
pub fn logged_addr<A: std::fmt::Display>(addr: A, show: bool) -> LoggedAddr<A> {
    LoggedAddr { addr, show }
}
use std::sync::{Arc, PoisonError};
use tokio::sync::{Semaphore, mpsc};

/// Transfers to the new tunnel relay let in at once at most.
const MAX_RELAY_TRANSFERS: usize = 4096;

/// The longest [`Network::shutdown`] waits for the players' connections to end.
const SHUTDOWN_GRACE: std::time::Duration = std::time::Duration::from_secs(3);

/// State shared by all connections.
pub(crate) struct Shared {
    pub(crate) config: NetConfig,
    pub(crate) status: StatusCache,
    pub(crate) keys: Option<KeyPair>,
    pub(crate) authenticator: Arc<dyn Authenticator>,
    /// Replaced when `/reload` changes the tags.
    configuration: std::sync::RwLock<Arc<ConfigurationData>>,
    pub(crate) limiter: Arc<ConnectionLimiter>,
    pub(crate) auth_permits: Semaphore,
    /// RSA decryptions of older clients' logins running at once (on blocking threads).
    pub(crate) rsa_permits: Semaphore,
    pub(crate) logins: std::sync::mpsc::SyncSender<LoginCheck>,
    pub(crate) joins: std::sync::mpsc::SyncSender<Joined>,
    /// Wakes the server thread after a login or join arrived ([`Network::set_arrival_waker`]).
    arrival_waker: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>>,
    /// A status request came since the server last took it ([`Network::take_join_hint`]).
    join_hint: std::sync::atomic::AtomicBool,
    pub(crate) session_id: Uuid,
    /// The open connections, for plugins that talk to a connection in any state.
    pub(crate) connections: Connections,
    /// Set by [`Network::hand_over`]: every connection ends, players in play detach into
    /// `handed`, the others are kicked with this message.
    pub(crate) detach: tokio::sync::watch::Sender<Option<Component>>,
    pub(crate) handed: std::sync::Mutex<Vec<handover::Handed>>,
    /// Players a previous server process handed over that have not joined (or left) yet.
    pub(crate) adopting: std::sync::atomic::AtomicUsize,
    /// Connections in play (their [`Conn`](conn::Conn) has not ended yet).
    pub(crate) in_play: std::sync::atomic::AtomicUsize,
    /// Connections in play and those still ending, for [`Network::shutdown`].
    pub(crate) ending: Arc<ending::Ending>,
    /// Addresses of players the server transferred to its new tunnel relay, until when their
    /// transfer is let in ([`StreamAcceptor::expect_transfer`]).
    relay_transfers: std::sync::Mutex<Vec<(std::net::IpAddr, hybrid_platform::time::Instant)>>,
}

impl Shared {
    /// Whether a transfer from `ip` may log in: `accepts-transfers`, or a player the server
    /// itself sent to its new tunnel relay that came back through the tunnel.
    pub(crate) fn takes_transfer(&self, details: &ClientDetails, ip: std::net::IpAddr) -> bool {
        if self.config.accepts_transfers {
            return true;
        }
        let now = hybrid_platform::time::now();
        details.tunnel() != 0
            && self
                .relay_transfers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .any(|(at, until)| *at == ip && now < *until)
    }

    /// Tells the server thread that [`Arrivals`] has something new.
    pub(crate) fn wake_server(&self) {
        if let Some(wake) = self.arrival_waker.get() {
            wake();
        }
    }

    /// A client asked for the status (the server list pings before a join): wakes the server
    /// thread once until it takes the hint, so it can build ahead what a join needs.
    pub(crate) fn hint_join(&self) {
        if !self
            .join_hint
            .swap(true, std::sync::atomic::Ordering::AcqRel)
        {
            self.wake_server();
        }
    }

    /// The current configuration data.
    pub(crate) fn configuration(&self) -> Arc<ConfigurationData> {
        Arc::clone(
            &self
                .configuration
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }
}

/// A virtual connection (architecture 14.1): packet bodies (`id` + fields, current protocol,
/// uncompressed, unencrypted) in both directions, for an identity the creator vouches for. The
/// peer talks like a Java client from the handshake on; login skips encryption and the session
/// server and uses the vouched profile.
#[derive(Debug)]
pub struct VirtualConnection {
    /// Packets to the server (bounded).
    pub to_server: mpsc::Sender<Vec<u8>>,
    /// Packets from the server (bounded).
    pub from_server: BodyReceiver,
}

/// Opens virtual connections (Bedrock layer, proxies, tests). Cheap to clone.
#[derive(Clone)]
pub struct VirtualOpener {
    runtime: tokio::runtime::Handle,
    shared: Arc<Shared>,
}

impl std::fmt::Debug for VirtualOpener {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VirtualOpener").finish_non_exhaustive()
    }
}

impl VirtualOpener {
    /// Opens a virtual connection for a vouched-for in-process client (all chunks at once).
    pub fn open(&self, profile: GameProfile, address: SocketAddr) -> VirtualConnection {
        self.open_with(profile, address, true, usize::MAX)
    }

    /// Opens a virtual connection for a vouched-for remote client (a Bedrock player): chunks
    /// are paced by `chunk_batch_received` like for a TCP client.
    pub fn open_remote(&self, profile: GameProfile, address: SocketAddr) -> VirtualConnection {
        self.open_with(profile, address, false, usize::MAX)
    }

    /// The embedding boundary accepts frames up to two MiB. Keep at most four
    /// incoming bodies and one outgoing body outside the byte-accounted queues.
    pub fn open_embedded(
        &self,
        profile: GameProfile,
        address: SocketAddr,
        paced: bool,
    ) -> VirtualConnection {
        self.open_with(profile, address, !paced, 4)
    }

    fn open_with(
        &self,
        profile: GameProfile,
        address: SocketAddr,
        memory: bool,
        bound: usize,
    ) -> VirtualConnection {
        let (to_server, server_rx) =
            mpsc::channel(self.shared.config.max_inbound_packets.max(1).min(bound));
        let capacity = if bound == usize::MAX {
            self.shared.config.max_inbound_packets.max(1)
        } else {
            1
        };
        // An in-process client is part of the server; everyone else may hold only so much.
        let bytes = if memory && bound == usize::MAX {
            usize::MAX
        } else {
            self.shared.config.max_outbound_bytes
        };
        let (client_tx, from_server) = body_channel(capacity, bytes);
        let tap = Arc::clone(&self.shared.config.tap);
        let connection = tap.next_connection();
        let (out, out_rx, queued) = Outbound::new(
            self.shared.config.max_outbound_bytes,
            connection,
            self.shared.config.tick_gate.clone(),
            self.shared.config.degrade_oversized_packets,
        );
        let sent = out.sent_log();
        let mut conn = conn::Conn::virtual_(
            Arc::clone(&self.shared),
            address,
            server_rx,
            out,
            profile,
            memory,
        );
        // In-process clients and those of an embedding host; the others are Bedrock players.
        conn.java = memory || bound != usize::MAX;
        self.runtime.spawn(outbound::virtual_writer(
            client_tx,
            out_rx,
            queued,
            sent,
            tap,
            hybrid_protocol::tap::Peer {
                connection,
                player: 0,
                address: Some(address),
            },
        ));
        self.runtime.spawn(conn.run());
        VirtualConnection {
            to_server,
            from_server,
        }
    }
}

/// Hands TCP connections that did not come through the listener (the tunnel, #673) to the
/// server like accepted ones: the same limits per address, the same pipeline. Cheap to clone.
#[derive(Clone)]
pub struct StreamAcceptor {
    runtime: tokio::runtime::Handle,
    shared: Arc<Shared>,
}

impl std::fmt::Debug for StreamAcceptor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StreamAcceptor").finish_non_exhaustive()
    }
}

impl StreamAcceptor {
    /// Serves `socket` as a connection of the player at `addr`.
    pub fn accept(&self, socket: hybrid_platform::net::TcpStream, addr: SocketAddr) {
        self.accept_tunnel(socket, addr, 0);
    }

    /// [`StreamAcceptor::accept`] for a stream of the tunnel's relay connection `connection`
    /// ([`ClientDetails::tunnel`]).
    pub fn accept_tunnel(
        &self,
        socket: hybrid_platform::net::TcpStream,
        addr: SocketAddr,
        connection: u32,
    ) {
        let _runtime = self.runtime.enter();
        serve(socket, addr, &self.shared, connection);
    }

    /// Lets a transfer from `ip` through the tunnel log in for the next three minutes, also
    /// without `accepts-transfers`: the server sent that player to its new tunnel relay.
    pub fn expect_transfer(&self, ip: std::net::IpAddr) {
        let now = hybrid_platform::time::now();
        let mut list = self
            .shared
            .relay_transfers
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        list.retain(|(at, until)| *at != ip && now < *until);
        if list.len() < MAX_RELAY_TRANSFERS {
            let until = now
                .checked_add(std::time::Duration::from_secs(180))
                .unwrap_or(now);
            list.push((ip, until));
        }
    }

    /// The network's runtime (the tunnel runs its tasks there).
    pub fn runtime(&self) -> &tokio::runtime::Handle {
        &self.runtime
    }
}

/// What connections hand to the server: logins waiting for its decision, then joined players.
/// Both are drained on the server thread every tick, and between ticks when the
/// [`Network::set_arrival_waker`] wakes it.
#[derive(Debug)]
pub struct Arrivals {
    /// Logins to admit or refuse before `LoginFinished`.
    pub logins: std::sync::mpsc::Receiver<LoginCheck>,
    /// Players that finished configuration.
    pub joins: std::sync::mpsc::Receiver<Joined>,
}

/// The running network pipeline.
pub struct Network {
    runtime: tokio::runtime::Runtime,
    shared: Arc<Shared>,
    local_addr: SocketAddr,
    /// The accept loop, stopped by [`Network::hand_over`] and [`Network::sleep_handover`].
    accept: tokio::task::AbortHandle,
    /// A second descriptor of the listening socket, for [`Network::sleep_handover`].
    #[cfg(unix)]
    listener: hybrid_platform::net::blocking::TcpListener,
}

/// The players a server took over from the previous process ([`Network::adopt`]) while it
/// starts: dropped before [`Adoption::finish`] (the start failed), it disconnects those that
/// have not joined yet with a message instead of closing their connections.
pub struct Adoption {
    shared: Option<Arc<Shared>>,
    runtime: tokio::runtime::Handle,
}

impl std::fmt::Debug for Adoption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Adoption").finish_non_exhaustive()
    }
}

impl Adoption {
    /// The server started (or stops normally): nothing more to do.
    pub fn finish(mut self) {
        self.shared = None;
    }
}

impl Drop for Adoption {
    fn drop(&mut self) {
        let Some(shared) = self.shared.take() else {
            return;
        };
        if shared.adopting.load(std::sync::atomic::Ordering::Acquire) == 0 {
            return;
        }
        shared.detach.send_replace(Some(handover::failed_message()));
        self.runtime.block_on(async move {
            let started = tokio::time::Instant::now();
            while shared.adopting.load(std::sync::atomic::Ordering::Acquire) > 0
                && started.elapsed() < std::time::Duration::from_secs(2)
            {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            // The writers send the `disconnect` after the connection ended.
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        });
    }
}

/// A listening socket and maybe a first connection that an earlier server of this process
/// handed over (sleep mode): nothing of the connection has been read yet.
#[derive(Debug)]
pub struct Inherited {
    pub listener: hybrid_platform::net::blocking::TcpListener,
    pub connection: Option<hybrid_platform::net::blocking::TcpStream>,
}

/// What a sleeping server needs to answer the server list and to wake.
#[derive(Debug)]
pub struct SleepHandover {
    /// The listening socket; it stays open after [`Network::shutdown`].
    pub listener: hybrid_platform::net::blocking::TcpListener,
    /// The server's protocol number.
    pub protocol: i32,
    /// The status JSON as it is now; `None` with `enable-status=false`.
    pub status: Option<String>,
    /// The protocol numbers of the accepted older versions: their clients get the status with
    /// their own number, so the server shows as compatible.
    pub protocols: Vec<i32>,
    /// The Unix second the server wakes at by itself (a scheduled task); `None`: only for a
    /// login or the console.
    pub wake_at: Option<i64>,
}

impl std::fmt::Debug for Network {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Network")
            .field("local_addr", &self.local_addr)
            .finish_non_exhaustive()
    }
}

impl Network {
    /// Binds the listener and starts the I/O threads. Logins to decide on and joined players
    /// arrive on the returned [`Arrivals`]. `authenticator` defaults to Mojang's session
    /// server in online mode.
    pub fn start(
        config: NetConfig,
        status: &StatusInfo,
        configuration: ConfigurationData,
        authenticator: Option<Arc<dyn Authenticator>>,
    ) -> std::io::Result<(Self, Arrivals)> {
        Self::start_inherited(config, status, configuration, authenticator, None)
    }

    /// [`Network::start`] on a listening socket (and its first connection) that an earlier
    /// server of this process handed over; without one it binds.
    pub fn start_inherited(
        config: NetConfig,
        status: &StatusInfo,
        configuration: ConfigurationData,
        authenticator: Option<Arc<dyn Authenticator>>,
        inherited: Option<Inherited>,
    ) -> std::io::Result<(Self, Arrivals)> {
        #[expect(
            clippy::disallowed_methods,
            reason = "its threads get the server's stack below"
        )]
        let mut builder = tokio::runtime::Builder::new_multi_thread();
        builder
            .thread_stack_size(hybrid_platform::thread::STACK)
            .worker_threads(config.io_threads.max(1))
            .max_blocking_threads(
                config
                    .max_concurrent_auth
                    .max(1)
                    .saturating_add(config.io_threads.max(1)),
            )
            .thread_name("hybrid-net")
            .enable_io()
            .enable_time();
        if let Some(hook) = config.on_idle.clone() {
            builder.on_thread_park(move || (hook.0)());
        }
        let runtime = builder.build()?;
        let keys = if config.online_mode {
            Some(KeyPair::generate().map_err(std::io::Error::other)?)
        } else {
            log::warn!("The server runs in offline mode: player identities are not verified");
            None
        };
        let authenticator =
            authenticator.unwrap_or_else(|| Arc::new(SessionServer::new(config.auth_timeout)));
        let (joins, joined) = std::sync::mpsc::sync_channel(config.max_pending_joins);
        let (logins, login_checks) = std::sync::mpsc::sync_channel(config.max_pending_joins);
        if let Some(plugins) = &config.http_plugins {
            plugins.trust(&config.trusted_proxies);
        }
        let shared = Arc::new(Shared {
            status: StatusCache::new(status),
            keys,
            authenticator,
            configuration: std::sync::RwLock::new(Arc::new(configuration)),
            limiter: {
                let limiter = ConnectionLimiter::with_limits(ConnectionLimits {
                    max_total: config.max_connections,
                    max_pending: config.max_pending_connections.min(config.max_connections),
                    max_pending_per_ip: config.max_pending_per_ip,
                    max_new_per_ip: config.max_new_connections_per_ip,
                    throttle_window: std::time::Duration::from_secs(10),
                });
                limiter.set_trusted_networks(config.trusted_proxies.clone());
                limiter
            },
            auth_permits: Semaphore::new(config.max_concurrent_auth.max(1)),
            rsa_permits: Semaphore::new(config.io_threads.max(1)),
            logins,
            joins,
            arrival_waker: std::sync::OnceLock::new(),
            join_hint: std::sync::atomic::AtomicBool::new(false),
            session_id: Uuid(u128::from_be_bytes(conn::rand_bytes())),
            connections: Connections::default(),
            detach: tokio::sync::watch::Sender::new(None),
            handed: std::sync::Mutex::new(Vec::new()),
            adopting: std::sync::atomic::AtomicUsize::new(0),
            in_play: std::sync::atomic::AtomicUsize::new(0),
            ending: Arc::default(),
            relay_transfers: std::sync::Mutex::default(),
            config,
        });
        let (listener, first) = match inherited {
            Some(Inherited {
                listener,
                connection,
            }) => {
                listener.set_nonblocking(true)?;
                let _context = runtime.enter();
                (
                    hybrid_platform::net::TcpListener::from_std(listener)?,
                    connection,
                )
            }
            None => (
                runtime.block_on(hybrid_platform::net::listen(shared.config.bind))?,
                None,
            ),
        };
        // WASI preview 1 tells no socket addresses: the configured one stands for it there.
        let local_addr = listener.local_addr().unwrap_or(shared.config.bind);
        #[cfg(unix)]
        let kept = hybrid_platform::net::duplicate_listener(&listener)?;
        if let Some(connection) = first {
            let shared = Arc::clone(&shared);
            runtime.spawn(async move {
                let socket = connection
                    .set_nonblocking(true)
                    .and_then(|()| hybrid_platform::net::TcpStream::from_std(connection));
                match socket.and_then(|socket| Ok((socket.peer_addr()?, socket))) {
                    Ok((addr, socket)) => serve(socket, addr, &shared, 0),
                    Err(e) => log::warn!("The connection that woke the server is lost: {e}"),
                }
            });
        }
        let accept = runtime
            .spawn(accept_loop(listener, Arc::clone(&shared)))
            .abort_handle();
        log::info!("Listening on {}", style::console(style::VALUE, local_addr));
        Ok((
            Self {
                runtime,
                shared,
                local_addr,
                accept,
                #[cfg(unix)]
                listener: kept,
            },
            Arrivals {
                logins: login_checks,
                joins: joined,
            },
        ))
    }

    /// The open connections by number: sending, feeding and configuration holds for plugins.
    pub fn connections(&self) -> Connections {
        self.shared.connections.clone()
    }

    /// The bound address.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// The status cache, for the server to update player counts and the description.
    pub fn status(&self) -> &StatusCache {
        &self.shared.status
    }

    /// Sets what wakes the server thread after a login or join was handed to [`Arrivals`],
    /// so it decides and places them between ticks instead of at the next tick (Vanilla runs
    /// `handleConfigurationFinished` through `server.execute`). Set once; later calls are
    /// ignored.
    pub fn set_arrival_waker(&self, wake: Box<dyn Fn() + Send + Sync>) {
        let _ = self.shared.arrival_waker.set(wake);
    }

    /// Whether a client asked for the status since the last call (a join may follow); the
    /// arrival waker woke the server thread for it.
    pub fn take_join_hint(&self) -> bool {
        self.shared
            .join_hint
            .swap(false, std::sync::atomic::Ordering::AcqRel)
    }

    /// Replaces the tags joining clients get (after `/reload`).
    pub fn set_tags(
        &self,
        tags: &hybrid_protocol::packets::configuration::clientbound::UpdateTags,
    ) {
        let mut current = self
            .shared
            .configuration
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *current = Arc::new(current.with_tags(tags));
    }

    /// Starts the RCON listener (`enable-rcon`); returns the bound address.
    pub fn start_rcon(
        &self,
        config: rcon::RconConfig,
        connect: rcon::RconConnect,
    ) -> std::io::Result<SocketAddr> {
        self.runtime.block_on(rcon::bind(config, connect))
    }

    /// Starts the Query listener (`enable-query`); returns the bound address.
    pub fn start_query(
        &self,
        config: query::QueryConfig,
        players: Arc<query::QueryPlayers>,
    ) -> std::io::Result<SocketAddr> {
        self.runtime.block_on(query::bind(config, players))
    }

    /// Opens a virtual connection for a vouched-for profile.
    pub fn open_virtual(&self, profile: GameProfile, address: SocketAddr) -> VirtualConnection {
        self.virtual_opener().open(profile, address)
    }

    /// A handle that opens virtual connections from any thread while the network runs.
    pub fn virtual_opener(&self) -> VirtualOpener {
        VirtualOpener {
            runtime: self.runtime.handle().clone(),
            shared: Arc::clone(&self.shared),
        }
    }

    /// A handle that hands connections arriving another way (the tunnel, #673) to the server.
    pub fn stream_acceptor(&self) -> StreamAcceptor {
        StreamAcceptor {
            runtime: self.runtime.handle().clone(),
            shared: Arc::clone(&self.shared),
        }
    }

    /// [`NetConfig::tick_gate`].
    pub fn tick_gate(&self) -> Option<&Arc<TickGate>> {
        self.shared.config.tick_gate.as_ref()
    }

    /// Wakes the I/O threads, so each runs [`NetConfig::on_idle`] when it parks again.
    pub fn idle_waker(&self) -> Box<dyn Fn() + Send + Sync> {
        let runtime = self.runtime.handle().clone();
        let threads = self.shared.config.io_threads.max(1);
        Box::new(move || {
            for _ in 0..threads {
                runtime.spawn(async {});
            }
        })
    }

    /// Takes over the players a previous server process handed over
    /// ([`handover::Package::inherited`]); its listening socket goes to
    /// [`Network::start_inherited`].
    /// The returned guard disconnects the players that have not joined yet with a message
    /// if it is dropped (the server failed to start); [`Adoption::finish`] ends it.
    pub fn adopt(&self, mut package: handover::Package) -> Adoption {
        for lost in &package.lost {
            log::error!("Lost a player at the restart, the others stay connected: {lost}");
        }
        let connections = std::mem::take(&mut package.connections);
        if !connections.is_empty() {
            log::info!(
                "Taking over {} players from the previous server process",
                connections.len()
            );
            let _runtime = self.runtime.enter();
            for handed in connections {
                conn::adopt(&self.shared, handed, package.started);
            }
        }
        Adoption {
            shared: Some(Arc::clone(&self.shared)),
            runtime: self.runtime.handle().clone(),
        }
    }

    /// Stops accepting and ends every connection for a restart that keeps the players: players
    /// in play are detached into the returned package, which a new server process takes over
    /// ([`handover::Package::exec`]); the other connections are kicked with `message`. Waits
    /// up to a few seconds for the connections to write what is queued.
    pub fn hand_over(&self, message: Component) -> handover::Package {
        self.accept.abort();
        #[cfg(unix)]
        let listener = self.listener.try_clone().ok();
        #[cfg(not(unix))]
        let listener = None;
        let started = conn::unix_millis();
        self.shared.detach.send_replace(Some(message));
        let shared = Arc::clone(&self.shared);
        self.runtime.block_on(async move {
            let started = tokio::time::Instant::now();
            while shared.in_play.load(std::sync::atomic::Ordering::Acquire) > 0
                && started.elapsed() < std::time::Duration::from_secs(5)
            {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        });
        let connections = std::mem::take(
            &mut *self
                .shared
                .handed
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        handover::Package {
            listener,
            connections,
            started,
            bedrock: None,
            lost: Vec::new(),
        }
    }

    /// What sleep mode needs, taken before [`Network::shutdown`]: the listening socket then
    /// keeps listening, and new connections wait in its backlog. Stops accepting at once: a
    /// login the stopping server accepted while it saves would close with it, and never wake
    /// the sleeping listener.
    #[cfg(unix)]
    pub fn sleep_handover(&self) -> std::io::Result<SleepHandover> {
        let config = &self.shared.config;
        let listener = self.listener.try_clone()?;
        self.accept.abort();
        Ok(SleepHandover {
            listener,
            protocol: hybrid_protocol::PROTOCOL_VERSION,
            status: config
                .enable_status
                .then(|| self.shared.status.get().to_string()),
            protocols: config.multiversion.protocols().collect(),
            wake_at: None,
        })
    }

    /// Sleep mode needs Unix: the listening socket is handed over across `exec`.
    #[cfg(not(unix))]
    pub fn sleep_handover(&self) -> std::io::Result<SleepHandover> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    /// Stops accepting and closes all connections. Waits up to [`SHUTDOWN_GRACE`] for the
    /// players' connections to end: a player kicked just before reads the disconnect message
    /// and the end of the stream, not a reset of a connection cut while it was written.
    pub fn shutdown(self) {
        self.accept.abort();
        let ending = Arc::clone(&self.shared.ending);
        self.runtime.block_on(async move {
            let _ = tokio::time::timeout(SHUTDOWN_GRACE, ending.idle()).await;
        });
        self.runtime
            .shutdown_timeout(std::time::Duration::from_secs(1));
    }
}

/// Limits the unsent bytes the kernel keeps for a connection before its writer waits
/// (`TCP_NOTSENT_LOWAT`, Linux only): a slow link shows as a waiting writer (and held-back
/// chunks) instead of seconds of data queued in the kernel in the order they were sent.
fn limit_unsent(socket: &hybrid_platform::net::TcpStream) {
    if let Err(e) = hybrid_platform::net::limit_unsent(socket, 128 * 1024) {
        log::debug!("TCP_NOTSENT_LOWAT: {e}");
    }
}

/// Sets up a TCP connection's socket and starts its writer; the read half and the sender.
fn open_tcp(
    shared: &Arc<Shared>,
    socket: hybrid_platform::net::TcpStream,
    addr: SocketAddr,
    slot: Arc<limits::Slot>,
) -> (hybrid_platform::net::tcp::OwnedReadHalf, Outbound) {
    let _ = socket.set_nodelay(true);
    limit_unsent(&socket);
    let (read, write) = socket.into_split();
    let tap = Arc::clone(&shared.config.tap);
    let connection = tap.next_connection();
    let (out, out_rx, queued) = Outbound::new(
        shared.config.max_outbound_bytes,
        connection,
        shared.config.tick_gate.clone(),
        shared.config.degrade_oversized_packets,
    );
    tokio::spawn(outbound::tcp_writer(
        write,
        out_rx,
        queued,
        compression::Levels {
            base: shared.config.compression_level,
            auto: shared.config.auto_compression,
        },
        out.sent_log(),
        tap,
        hybrid_protocol::tap::Peer {
            connection,
            player: 0,
            address: Some(addr),
        },
        outbound::Hold {
            slot,
            write_timeout: shared.config.write_timeout,
            degrade: shared.config.degrade_oversized_packets,
        },
    ));
    (read, out)
}

async fn accept_loop(listener: hybrid_platform::net::TcpListener, shared: Arc<Shared>) {
    let mut retry = accept_retry::AcceptRetry::default();
    loop {
        let (socket, addr) = match listener.accept().await {
            Ok(v) => v,
            Err(e) => {
                retry.failed("Network", log::Level::Warn, &e).await;
                continue;
            }
        };
        retry.succeeded();
        serve(socket, addr, &shared, 0);
    }
}

/// Starts the tasks of an accepted connection. Runs on the network runtime.
fn serve(
    socket: hybrid_platform::net::TcpStream,
    addr: SocketAddr,
    shared: &Arc<Shared>,
    tunnel: u32,
) {
    let guard = match shared.limiter.admit_or_wait(addr.ip(), via(tunnel)) {
        limits::Admission::Admitted(guard) => guard,
        // The pending pool is full for its address group (a burst of logins): wait for room
        // with the socket unread instead of closing it, at most as long as a handshake may
        // take.
        limits::Admission::Wait(wait) => {
            let shared = Arc::clone(shared);
            tokio::spawn(async move {
                if let Ok(Ok(guard)) =
                    tokio::time::timeout(shared.config.status_timeout, wait).await
                {
                    start(socket, addr, &shared, guard, tunnel);
                }
            });
            return;
        }
        // Over the total, throttle or waiting limit (SEC-18): close without reading anything.
        limits::Admission::Refused => return,
    };
    start(socket, addr, shared, guard, tunnel);
}

/// How the address of a connection is known that came through the tunnel's relay connection
/// `tunnel` (0: not through the tunnel).
fn via(tunnel: u32) -> limits::Via {
    if tunnel == 0 {
        limits::Via::Socket
    } else {
        limits::Via::Tunnel
    }
}

/// The time until `deadline` (none: as good as no limit).
fn time_left(deadline: Option<tokio::time::Instant>) -> std::time::Duration {
    deadline.map_or(std::time::Duration::MAX, |at| {
        at.saturating_duration_since(tokio::time::Instant::now())
    })
}

/// Starts the tasks of an admitted connection.
fn start(
    socket: hybrid_platform::net::TcpStream,
    addr: SocketAddr,
    shared: &Arc<Shared>,
    guard: ConnectionGuard,
    tunnel: u32,
) {
    // One deadline for everything before the handshake, whoever reads the first bytes.
    let deadline = tokio::time::Instant::now().checked_add(shared.config.status_timeout);
    // Read once: a connection keeps what it started with while handlers come and go.
    let plugins = shared
        .config
        .http_plugins
        .as_ref()
        .filter(|p| p.wanted())
        .cloned();
    if shared.config.http.is_none() && plugins.is_none() {
        let (read, out) = open_tcp(shared, socket, addr, guard.slot());
        let conn = conn::Conn::tcp(Arc::clone(shared), addr, read, out, guard, deadline);
        conn.details.set_tunnel(tunnel);
        tokio::spawn(conn.run());
        return;
    }
    let shared = Arc::clone(shared);
    tokio::spawn(async move {
        let http = tokio::select! {
            http = starts_with_http(&socket, time_left(deadline)) => http,
            () = guard.evicted() => return,
        };
        if http {
            match plugins {
                Some(plugins) => {
                    let from = (addr, via(tunnel));
                    http::serve(shared, socket, from, guard, plugins, time_left(deadline)).await;
                }
                None => http::decline(&shared, socket, addr, Vec::new(), guard),
            }
            return;
        }
        let (read, out) = open_tcp(&shared, socket, addr, guard.slot());
        let conn = conn::Conn::tcp(Arc::clone(&shared), addr, read, out, guard, deadline);
        conn.details.set_tunnel(tunnel);
        conn.run().await;
    });
}

/// The longest pause between two looks at a connection that sent only its first byte.
const SNIFF_POLL_MAX: std::time::Duration = std::time::Duration::from_millis(250);

/// Whether a connection starts with `GET `, `HEAD` or `POST`, without reading it. No Minecraft
/// connection does: its second byte would be packet id 0x45 or 0x4f of the handshake (0x00) or
/// of the legacy ping (0xfe). A client that sends nothing in time is left to the Minecraft
/// timeouts.
async fn starts_with_http(
    socket: &hybrid_platform::net::TcpStream,
    wait: std::time::Duration,
) -> bool {
    let sniff = async {
        let mut head = [0u8; 2];
        let mut wait = std::time::Duration::from_millis(5);
        loop {
            match socket.peek(&mut head).await {
                Ok(n) if n >= 2 => return matches!(&head, b"GE" | b"HE" | b"PO"),
                Ok(1) if matches!(head[0], b'G' | b'H' | b'P') => {
                    // The second byte is still on its way. The socket stays readable meanwhile,
                    // so look again now and then, ever less often.
                    tokio::time::sleep(wait).await;
                    wait = wait.saturating_mul(2).min(SNIFF_POLL_MAX);
                }
                _ => return false,
            }
        }
    };
    tokio::time::timeout(wait, sniff).await.unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::io::AsyncWriteExt;

    /// A login while the server stops for sleep mode (saving may take seconds) waits in the
    /// backlog for the sleeping listener instead of being accepted by the stopping server.
    #[cfg(unix)]
    #[test]
    fn connections_after_the_sleep_handover_wait_for_the_sleeping_listener() {
        use hybrid_protocol::packets::configuration::clientbound::UpdateTags;
        let config = super::NetConfig {
            bind: ([127, 0, 0, 1], 0).into(),
            ..super::NetConfig::default()
        };
        let tags = UpdateTags {
            registries: Vec::new(),
        };
        let configuration = super::ConfigurationData::new(Vec::new(), Vec::new(), &[], &[], &tags);
        let (network, _arrivals) =
            super::Network::start(config, &super::StatusInfo::default(), configuration, None)
                .expect("start");
        let handover = network.sleep_handover().expect("sleep handover");
        let client = std::net::TcpStream::connect(network.local_addr()).expect("connect");
        // Time for a still running accept loop to take the connection first.
        std::thread::sleep(Duration::from_millis(200));
        handover
            .listener
            .set_nonblocking(true)
            .expect("nonblocking");
        let (accepted, _) = handover
            .listener
            .accept()
            .expect("the stopping server took the connection");
        assert_eq!(
            accepted.peer_addr().expect("peer"),
            client.local_addr().expect("local")
        );
        network.shutdown();
    }

    /// What a client sends first, and whether the game port hands it to [`NetConfig::http`].
    #[tokio::test]
    async fn http_is_told_apart_from_minecraft() {
        let cases: [(&[u8], bool); 6] = [
            (b"GET /v1/join HTTP/1.1\r\n", true),
            (b"HEAD /pack.zip HTTP/1.1\r\n", true),
            (b"POST /v1/join/1 HTTP/1.1\r\n", true),
            // A handshake of length 71 ('G') and the legacy ping.
            (&[0x47, 0x00, 0xff, 0x05], false),
            (&[0xfe, 0x01, 0xfa], false),
            (b"PROXY TCP4 ", false),
        ];
        for (first, http) in cases {
            let listener = hybrid_platform::net::TcpListener::bind("127.0.0.1:0")
                .await
                .unwrap();
            let mut client =
                hybrid_platform::net::TcpStream::connect(listener.local_addr().unwrap())
                    .await
                    .unwrap();
            let (server, _) = listener.accept().await.unwrap();
            client.write_all(first).await.unwrap();
            assert_eq!(
                super::starts_with_http(&server, Duration::from_secs(5)).await,
                http,
                "{first:?}"
            );
        }
    }
}
