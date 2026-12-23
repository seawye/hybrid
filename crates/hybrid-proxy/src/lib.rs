//! `hybrid-proxy`: a Velocity-compatible proxy (architecture 14.4, phase 1).
//!
//! The proxy terminates the client's encryption and compression, authenticates players with
//! the session server, and logs them in to backends with Velocity "modern" forwarding. In play
//! it relays packet bodies with no work beyond framing, and switches servers through Vanilla's
//! reconfiguration (`start_configuration` → configuration → play), so the client never
//! reconnects. A lost backend sends the player to the next server of the try order.
//!
//! Hybrid backends accept a trusted link (negotiated with the forwarding secret): they
//! compress for the client's threshold, and the proxy passes their frames on unchanged instead
//! of inflating and deflating every packet. Other backends keep the re-encoding relay.
//!
//! With `[bedrock]` enabled, the `hybrid-bedrock` frontend runs in the proxy: each Bedrock
//! player becomes a virtual connection that the proxy logs in with the identity the frontend
//! verified and forwards like a Java player.

mod admin;
mod backend;
mod bungee;
mod client;
pub mod config;
mod handover;
mod haproxy;
mod link;
mod ondemand;
mod session;
mod worlds;
mod zlib;

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use hybrid_net::{
    AddressMap, Authenticator, ConnectionLimiter, KeyPair, SessionServer, StatusCache, StatusInfo,
};
use hybrid_protocol::text::Component;
use hybrid_protocol::types::Uuid;
use tokio::sync::Semaphore;

use config::PingPassthrough;
pub use config::ProxyConfig;
pub use handover::Inherited;
pub use haproxy::Cidr;

/// How long a backend's server list answer is reused (ping pass-through).
const PING_CACHE: Duration = Duration::from_secs(1);

/// Time a connection has to send its PROXY protocol header.
const HAPROXY_TIMEOUT: Duration = Duration::from_secs(5);
/// Address groups the login throttle tracks per generation.
const THROTTLE_TRACKED: usize = 16_384;

/// A player on the proxy.
#[derive(Debug, Clone)]
pub(crate) struct Online {
    pub(crate) name: String,
    pub(crate) server: Option<Arc<str>>,
    /// In play there (not configuring).
    pub(crate) playing: bool,
    pub(crate) address: SocketAddr,
    /// Orders to the player's session (commands, plugin messages of other players).
    pub(crate) control: tokio::sync::mpsc::Sender<Control>,
    /// Host and port the client connected with, if it can be transferred (1.20.5 and newer).
    pub(crate) transfer_to: Option<(Arc<str>, u16)>,
}

/// An order to a player's session from elsewhere on the proxy.
#[derive(Debug)]
pub(crate) enum Control {
    /// Connect to this server.
    Send(Arc<str>),
    /// Show a chat message.
    Chat(Component),
    /// Disconnect with this reason.
    Kick(Component),
    /// Send this `BungeeCord` plugin message to the player's current server.
    Payload(Vec<u8>),
    /// Reconnect to this host and port (the new proxy process after `proxy upgrade`).
    Transfer(Arc<str>, u16),
}

/// Orders queued per session; more are dropped.
pub(crate) const CONTROL_QUEUE: usize = 64;

/// A backend's server list answer and when it was asked.
type Ping = (Instant, Option<Arc<str>>);

/// State shared by all connections.
pub(crate) struct Shared {
    /// The configuration; replaced by a reload.
    config: RwLock<Arc<ProxyConfig>>,
    pub(crate) keys: Option<KeyPair>,
    pub(crate) authenticator: Arc<dyn Authenticator>,
    pub(crate) auth_permits: Semaphore,
    /// RSA decryptions of older clients' logins running at once (on blocking threads).
    pub(crate) rsa_permits: Semaphore,
    pub(crate) limiter: Arc<ConnectionLimiter>,
    /// Last login per IP address group (connection rate limit, SEC-18).
    throttle: Mutex<AddressMap<Instant>>,
    pub(crate) players: Mutex<HashMap<Uuid, Online>>,
    pub(crate) status: StatusCache,
    /// Server list values of the Bedrock frontend.
    bedrock_status: Arc<hybrid_bedrock::Status>,
    pub(crate) session_id: Uuid,
    /// Backends' server list answers by server name, with the time they were asked.
    pings: Mutex<HashMap<String, Ping>>,
    /// Connections still sending their PROXY protocol header: bounded in total like
    /// connections, and per load balancer address.
    headers: Arc<ConnectionLimiter>,
    /// Player names for the query listener, when it runs.
    query: Option<Arc<hybrid_net::query::QueryPlayers>>,
    /// Servers started on demand.
    pub(crate) on_demand: Arc<ondemand::OnDemand>,
    /// Personal worlds, when `[worlds]` is enabled.
    pub(crate) worlds: Option<Arc<worlds::Worlds>>,
    /// Upgrades without disconnects (`proxy upgrade`).
    pub(crate) handover: handover::Handover,
    /// The Bedrock frontend, when it runs.
    bedrock: Mutex<Option<hybrid_bedrock::Frontend>>,
}

impl Shared {
    /// Whether the player is one of the proxy's admins.
    pub(crate) fn is_admin(&self, id: Uuid, name: &str) -> bool {
        self.config().is_admin(name, &id.to_string())
    }

    /// What the proxy vouches for about the player at a server's login.
    pub(crate) fn standing(&self, id: Uuid, name: &str) -> hybrid_net::velocity::Standing {
        hybrid_net::velocity::Standing {
            admin: self.is_admin(id, name),
        }
    }

    /// The current configuration.
    pub(crate) fn config(&self) -> Arc<ProxyConfig> {
        match self.config.read() {
            Ok(c) => Arc::clone(&c),
            Err(e) => Arc::clone(&e.into_inner()),
        }
    }

    /// Reads the configuration again from its folder.
    pub(crate) fn reload(&self) -> Result<(), String> {
        let old = self.config();
        let Some(dir) = old.dir.as_deref() else {
            return Err("the configuration was not loaded from a folder".to_owned());
        };
        let new = ProxyConfig::load(dir)?;
        let restart = [
            ("bind", old.bind != new.bind),
            ("io-threads", old.io_threads != new.io_threads),
            (
                "limits.max-connections",
                old.limits.max_connections != new.limits.max_connections,
            ),
            (
                "limits.max-pending-per-ip",
                old.limits.max_pending_per_ip != new.limits.max_pending_per_ip,
            ),
            (
                "limits.max-pending-connections",
                old.limits.max_pending_connections != new.limits.max_pending_connections,
            ),
            (
                "limits.max-new-connections-per-ip",
                old.limits.max_new_connections_per_ip != new.limits.max_new_connections_per_ip,
            ),
            (
                "limits.max-concurrent-auth",
                old.limits.max_concurrent_auth != new.limits.max_concurrent_auth,
            ),
            (
                "bedrock",
                format!("{:?}", old.bedrock) != format!("{:?}", new.bedrock),
            ),
            ("query", old.query != new.query),
            ("worlds.enabled", old.worlds.enabled != new.worlds.enabled),
            ("worlds.folder", old.worlds.folder != new.worlds.folder),
        ];
        for (key, changed) in restart {
            if changed {
                log::warn!(
                    "{key} changed: this takes effect after a restart or \"proxy upgrade\" \
                     (which disconnects nobody)"
                );
            }
        }
        if let Some(worlds) = &self.worlds
            && new.worlds.enabled
            && new.worlds.folder == old.worlds.folder
        {
            worlds.set_settings(&new.worlds);
        }
        if !new.online_mode && old.online_mode {
            log::warn!("The proxy runs in offline mode: player identities are not verified");
        }
        for warning in new.permission_warnings() {
            log::warn!("{warning}");
        }
        match self.config.write() {
            Ok(mut c) => *c = Arc::new(new),
            Err(e) => *e.into_inner() = Arc::new(new),
        }
        if let Ok(players) = self.players.lock() {
            self.update_status(&players);
        }
        log::info!("Reloaded the configuration");
        Ok(())
    }

    /// Sends an order to the player named `name` (any case); `false` if nobody has that name.
    pub(crate) fn control_by_name(&self, name: &str, order: Control) -> bool {
        let sender = self.players.lock().ok().and_then(|players| {
            players
                .values()
                .find(|p| p.name.eq_ignore_ascii_case(name))
                .map(|p| p.control.clone())
        });
        sender.is_some_and(|s| s.try_send(order).is_ok())
    }

    /// Sends an order to every player for which `pick` is true; the number reached.
    pub(crate) fn control_all(
        &self,
        pick: impl Fn(&Online) -> bool,
        order: impl Fn() -> Control,
    ) -> usize {
        let senders: Vec<_> = match self.players.lock() {
            Ok(players) => players
                .values()
                .filter(|p| pick(p))
                .map(|p| p.control.clone())
                .collect(),
            Err(_) => return 0,
        };
        senders
            .iter()
            .filter(|s| s.try_send(order()).is_ok())
            .count()
    }

    /// Whether a login from `ip` is allowed now; records it.
    pub(crate) fn login_allowed(&self, ip: IpAddr) -> bool {
        let interval = self.config().limits.login_interval;
        if interval.is_zero() {
            return true;
        }
        let Ok(mut map) = self.throttle.lock() else {
            return false;
        };
        if map.window() != interval {
            // `proxy reload` changed the interval.
            *map = AddressMap::new(interval, THROTTLE_TRACKED);
        }
        let now = Instant::now();
        let mut fresh = false;
        let last = map.entry(ip, now, || {
            fresh = true;
            now
        });
        if fresh {
            return true;
        }
        if now.saturating_duration_since(*last) < interval {
            false
        } else {
            *last = now;
            true
        }
    }

    /// Renders the server list status from the player table.
    pub(crate) fn update_status(&self, players: &HashMap<Uuid, Online>) {
        let config = self.config();
        let visible = players.len();
        self.bedrock_status
            .set_online(u32::try_from(visible).unwrap_or(u32::MAX));
        self.status.update(&StatusInfo {
            description: Component::text(admin::legacy_colors(&config.motd)),
            max_players: config.max_players,
            online_players: i32::try_from(visible.saturating_add(self.handover.remote_total()))
                .unwrap_or(i32::MAX),
            sample: players
                .iter()
                .take(12)
                .map(|(id, p)| (p.name.clone(), *id))
                .collect(),
            favicon: config.favicon.clone(),
            enforces_secure_chat: true,
        });
    }

    /// The server list answer for a client that connected with `host`: the proxy's own, or
    /// with ping pass-through what the first server of the host's try order answers.
    pub(crate) async fn status_json(&self, host: &str) -> Arc<str> {
        let own = self.status.get();
        let config = self.config();
        let server = config
            .forced_hosts
            .get(host)
            .and_then(|list| list.first())
            .or(config.try_order.first());
        let Some((server, address)) = server.and_then(|s| config.servers.get_key_value(s)) else {
            return own;
        };
        if let Some(settings) = config.on_demand.get(server)
            && !self.on_demand_running(server, address, &config).await
        {
            // A stopped server is not started (nor asked) for the server list.
            if settings.offline_motd.is_empty() {
                return own;
            }
            let text = Component::text(admin::legacy_colors(&settings.offline_motd));
            let answer = serde_json::json!({ "description": text.to_json() }).to_string();
            return merge_description(&own, &answer).map_or(own, Arc::from);
        }
        if config.ping_passthrough == PingPassthrough::Disabled {
            return own;
        }
        let Some(backend) = self
            .backend_status(server, address, config.limits.connect_timeout)
            .await
        else {
            return own;
        };
        match config.ping_passthrough {
            PingPassthrough::All => backend,
            PingPassthrough::Disabled | PingPassthrough::Description => {
                merge_description(&own, &backend).map_or(own, Arc::from)
            }
        }
    }

    /// Whether server `name` on demand runs; one not looked at yet is pinged.
    async fn on_demand_running(&self, name: &str, address: &str, config: &ProxyConfig) -> bool {
        if self.on_demand.state(name) == ondemand::State::Unknown {
            let alive = self
                .backend_status(name, address, config.limits.connect_timeout)
                .await
                .is_some();
            self.on_demand.observe(name, alive);
        }
        self.on_demand.state(name) == ondemand::State::Running
    }

    /// A backend's server list answer, reused for [`PING_CACHE`]. While one is being asked,
    /// other requests get the previous answer, so a flood of pings does not reach backends.
    async fn backend_status(
        &self,
        server: &str,
        address: &str,
        timeout: Duration,
    ) -> Option<Arc<str>> {
        let now = Instant::now();
        {
            let mut pings = self.pings.lock().ok()?;
            match pings.get_mut(server) {
                Some((at, json)) if now.saturating_duration_since(*at) < PING_CACHE => {
                    return json.clone();
                }
                Some((at, _)) => *at = now,
                None => {
                    pings.insert(server.to_owned(), (now, None));
                }
            }
        }
        let json: Option<Arc<str>> = backend::status(address, timeout).await.map(Arc::from);
        if let Ok(mut pings) = self.pings.lock() {
            pings.insert(server.to_owned(), (Instant::now(), json.clone()));
        }
        json
    }

    /// The on-demand settings and address of server `name`: a configured server or a world.
    pub(crate) fn on_demand_target(&self, name: &str) -> Option<(Arc<config::OnDemand>, String)> {
        let config = self.config();
        if let Some(settings) = config.on_demand.get(name) {
            return Some((Arc::clone(settings), config.servers.get(name)?.clone()));
        }
        self.worlds.as_ref()?.idle_settings(name)
    }

    /// Records the server a player is on.
    pub(crate) fn set_server(&self, id: Uuid, server: Option<Arc<str>>) {
        if let Ok(mut players) = self.players.lock()
            && let Some(p) = players.get_mut(&id)
        {
            p.server = server;
            p.playing = false;
        }
    }

    /// Records whether a player is in play on their server or configuring.
    pub(crate) fn set_playing(&self, id: Uuid, playing: bool) {
        if let Ok(mut players) = self.players.lock()
            && let Some(p) = players.get_mut(&id)
        {
            p.playing = playing;
        }
    }
}

/// The proxy's server list answer with the description (and mod list) of a backend's.
fn merge_description(own: &str, backend: &str) -> Option<String> {
    let mut own: serde_json::Value = serde_json::from_str(own).ok()?;
    let backend: serde_json::Value = serde_json::from_str(backend).ok()?;
    let own_map = own.as_object_mut()?;
    for key in ["description", "modinfo", "forgeData"] {
        if let Some(v) = backend.get(key) {
            own_map.insert(key.to_owned(), v.clone());
        }
    }
    Some(own.to_string())
}

/// The running proxy.
pub struct Proxy {
    runtime: tokio::runtime::Runtime,
    shared: Arc<Shared>,
    local_addr: SocketAddr,
}

impl std::fmt::Debug for Proxy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Proxy")
            .field("local_addr", &self.local_addr)
            .finish_non_exhaustive()
    }
}

impl Proxy {
    /// Binds the listener and starts accepting.
    pub fn start(config: ProxyConfig) -> std::io::Result<Self> {
        Self::start_inherited(config, Inherited::default())
    }

    /// [`Proxy::start`] with what a predecessor handed this process ([`Inherited::take`]).
    pub fn start_inherited(config: ProxyConfig, mut inherited: Inherited) -> std::io::Result<Self> {
        let threads = match config.io_threads {
            0 => std::thread::available_parallelism().map_or(2, usize::from),
            n => n,
        };
        #[expect(
            clippy::disallowed_methods,
            reason = "its threads get the server's stack below"
        )]
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .thread_stack_size(hybrid_platform::thread::STACK)
            .worker_threads(threads)
            .max_blocking_threads(
                config
                    .limits
                    .max_concurrent_auth
                    .max(1)
                    .saturating_add(threads),
            )
            .thread_name("hybrid-proxy")
            .enable_io()
            .enable_time()
            .build()?;
        // Also in offline mode: a reload may turn online mode on.
        let keys = Some(KeyPair::generate().map_err(std::io::Error::other)?);
        if !config.online_mode {
            log::warn!("The proxy runs in offline mode: player identities are not verified");
        }
        for warning in config.permission_warnings() {
            log::warn!("{warning}");
        }
        let system = ondemand::System::default();
        for (name, input) in std::mem::take(&mut inherited.inputs) {
            system.adopt(name, input);
        }
        if config.secret.is_none() {
            log::warn!("No forwarding secret: backends cannot verify players");
        }
        let shared = Arc::new(Shared {
            keys,
            authenticator: Arc::new(SessionServer::new(std::time::Duration::from_secs(10))),
            auth_permits: Semaphore::new(config.limits.max_concurrent_auth.max(1)),
            rsa_permits: Semaphore::new(threads),
            limiter: ConnectionLimiter::with_limits(hybrid_net::ConnectionLimits {
                max_total: config.limits.max_connections,
                max_pending: config
                    .limits
                    .max_pending_connections
                    .min(config.limits.max_connections),
                max_pending_per_ip: config.limits.max_pending_per_ip,
                max_new_per_ip: config.limits.max_new_connections_per_ip,
                throttle_window: std::time::Duration::from_secs(10),
            }),
            throttle: Mutex::new(AddressMap::new(
                config.limits.login_interval,
                THROTTLE_TRACKED,
            )),
            players: Mutex::new(HashMap::new()),
            status: StatusCache::new(&StatusInfo::default()),
            bedrock_status: Arc::new(hybrid_bedrock::Status::new(
                &config.motd,
                u32::try_from(config.max_players).unwrap_or(0),
            )),
            session_id: Uuid(u128::from_be_bytes(hybrid_net::rand_bytes())),
            pings: Mutex::new(HashMap::new()),
            headers: ConnectionLimiter::new(
                config.limits.max_connections,
                u32::try_from(
                    config
                        .limits
                        .max_connections
                        .checked_div(4)
                        .unwrap_or(1)
                        .max(1),
                )
                .unwrap_or(u32::MAX),
            ),
            query: config
                .query
                .enabled
                .then(|| Arc::new(hybrid_net::query::QueryPlayers::default())),
            on_demand: Arc::new(ondemand::OnDemand::new(Arc::new(system))),
            worlds: open_worlds(&config)?,
            handover: handover::Handover::default(),
            bedrock: Mutex::new(None),
            config: RwLock::new(Arc::new(config)),
        });
        shared.update_status(&HashMap::new());
        let config = shared.config();
        let listener = match inherited.listener.take() {
            Some(l) if l.local_addr().is_ok_and(|a| same_bind(a, config.bind)) => l,
            _ => std::net::TcpListener::bind(config.bind)?,
        };
        listener.set_nonblocking(true)?;
        let copy = listener
            .try_clone()
            .inspect_err(|e| log::warn!("No copy of the listening socket for upgrades: {e}"))
            .ok();
        let listener = {
            let _runtime = runtime.enter();
            tokio::net::TcpListener::from_std(listener)?
        };
        let local_addr = listener.local_addr()?;
        // After an upgrade the UDP listeners are free once the previous process let them go.
        let wait = inherited.has_predecessor();
        if config.bedrock.enabled {
            start_bedrock(&shared, runtime.handle(), wait)?;
        }
        if let Some(names) = shared.query.clone() {
            start_query(&runtime, &shared, &config, names, wait)?;
        }
        if !config.on_demand.is_empty() || shared.worlds.is_some() {
            let _runtime = runtime.enter();
            ondemand::watch_idle(&shared);
        }
        let accept = runtime.spawn(accept_loop(listener, Arc::clone(&shared)));
        shared
            .handover
            .listening(copy, accept.abort_handle(), runtime.handle().clone());
        log::info!("Proxy listening on {local_addr}");
        handover::ready(&shared, &mut inherited);
        Ok(Self {
            runtime,
            shared,
            local_addr,
        })
    }

    /// Calls `notify` once this process ended its part after `proxy upgrade` (its last player
    /// left); the caller then ends the process.
    pub fn on_handed_over(&self, notify: impl FnOnce() + Send + 'static) {
        self.shared.handover.on_drained(Box::new(notify));
    }

    /// Set once a new process took over standard input (`proxy upgrade`): stop reading it.
    pub fn console_released(&self) -> Arc<std::sync::atomic::AtomicBool> {
        self.shared.handover.console_released()
    }

    /// Runs a console command (`help` lists them) and returns its output.
    pub fn console(&self, line: &str) -> String {
        admin::console(&self.shared, line)
    }

    /// The bound address.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// The UDP address of the Bedrock frontend, if it runs.
    pub fn bedrock_addr(&self) -> Option<SocketAddr> {
        self.shared
            .bedrock
            .lock()
            .ok()?
            .as_ref()
            .map(hybrid_bedrock::Frontend::local_addr)
    }

    /// Disconnects every player with a message and stops. After `proxy upgrade` the servers
    /// this process started keep running for the new process.
    pub fn shutdown(self) {
        let reason = || Control::Kick(Component::text("The proxy is shutting down."));
        if self.shared.control_all(|_| true, reason) > 0 {
            // Sessions send the reason and leave the table.
            let started = Instant::now();
            while started.elapsed() < Duration::from_secs(2)
                && self.shared.players.lock().is_ok_and(|p| !p.is_empty())
            {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        if let Some(worlds) = &self.shared.worlds
            && !self.shared.handover.busy()
        {
            // Worlds this proxy started save and stop before their processes lose it.
            let shared = Arc::clone(&self.shared);
            self.runtime.block_on(
                self.shared
                    .on_demand
                    .stop_all(worlds.running(), |name| shared.on_demand_target(name)),
            );
            worlds.flush();
        }
        let bedrock = self.shared.bedrock.lock().ok().and_then(|mut b| b.take());
        if let Some(frontend) = bedrock {
            frontend.shutdown();
        }
        self.runtime
            .shutdown_timeout(std::time::Duration::from_secs(1));
    }
}

/// Whether a listening socket bound to `actual` serves the configured `bind`.
fn same_bind(actual: SocketAddr, bind: SocketAddr) -> bool {
    actual == bind || (bind.port() == 0 && actual.ip() == bind.ip())
}

/// Pause between two tries to bind a UDP listener the previous process still holds.
const UDP_RETRY: Duration = Duration::from_secs(1);

/// Loads the personal worlds if `[worlds]` is enabled.
fn open_worlds(config: &ProxyConfig) -> std::io::Result<Option<Arc<worlds::Worlds>>> {
    if !config.worlds.enabled {
        return Ok(None);
    }
    let dir = config.dir.clone().unwrap_or_else(|| ".".into());
    worlds::Worlds::open(&config.worlds, &dir)
        .map(|w| Some(Arc::new(w)))
        .map_err(std::io::Error::other)
}

/// Starts the `GameSpy4` query listener and keeps its player names current.
fn start_query(
    runtime: &tokio::runtime::Runtime,
    shared: &Arc<Shared>,
    config: &ProxyConfig,
    names: Arc<hybrid_net::query::QueryPlayers>,
    wait: bool,
) -> std::io::Result<()> {
    let host_ip = match config.bind.ip() {
        ip if ip.is_unspecified() => "127.0.0.1".to_owned(),
        ip => ip.to_string(),
    };
    let query = hybrid_net::query::QueryConfig {
        bind: config.query.bind,
        motd: admin::legacy_colors(&config.motd),
        level_name: config.query.map.clone(),
        max_players: config.max_players,
        server_port: config.bind.port(),
        host_ip,
        max_packets_per_second: 20,
    };
    if wait {
        let names = Arc::clone(&names);
        runtime.spawn(async move {
            // The previous process answers until it ends.
            while hybrid_net::query::bind(query.clone(), Arc::clone(&names))
                .await
                .is_err()
            {
                tokio::time::sleep(UDP_RETRY).await;
            }
        });
    } else {
        runtime.block_on(hybrid_net::query::bind(query, Arc::clone(&names)))?;
    }
    // Once a second instead of on every join, so logins stay O(1).
    let shared = Arc::downgrade(shared);
    runtime.spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        loop {
            tick.tick().await;
            let Some(shared) = shared.upgrade() else {
                return;
            };
            let list: Vec<String> = match shared.players.lock() {
                Ok(players) => players.values().map(|p| p.name.clone()).collect(),
                Err(_) => continue,
            };
            names.set(list);
        }
    });
    Ok(())
}

/// Starts the Bedrock frontend: each Bedrock player becomes a virtual connection that the proxy
/// handles like a client after its login, with the identity the frontend verified.
fn start_bedrock(
    shared: &Arc<Shared>,
    runtime: &tokio::runtime::Handle,
    wait: bool,
) -> std::io::Result<()> {
    if !wait {
        let frontend = bedrock_frontend(shared, runtime.clone())?;
        if let Ok(mut b) = shared.bedrock.lock() {
            *b = Some(frontend);
        }
        return Ok(());
    }
    // The previous process lets the port go once this one took over.
    let weak = Arc::downgrade(shared);
    let runtime = runtime.clone();
    hybrid_platform::thread::named("bedrock-start".to_owned()).spawn(move || {
        for _ in 0..120 {
            let Some(shared) = weak.upgrade() else { return };
            match bedrock_frontend(&shared, runtime.clone()) {
                Ok(frontend) => {
                    if let Ok(mut b) = shared.bedrock.lock() {
                        *b = Some(frontend);
                    }
                    return;
                }
                Err(e) => log::debug!("Bedrock listener not free yet: {e}"),
            }
            drop(shared);
            std::thread::sleep(UDP_RETRY);
        }
        log::error!("The Bedrock listener could not be started");
    })?;
    Ok(())
}

/// Packet bytes that wait for a Bedrock player before its server is read no further.
const VIRTUAL_CLIENT_BYTES: usize = 8 << 20;

fn bedrock_frontend(
    shared: &Arc<Shared>,
    runtime: tokio::runtime::Handle,
) -> std::io::Result<hybrid_bedrock::Frontend> {
    let proxy_config = shared.config();
    let b = &proxy_config.bedrock;
    let config = hybrid_bedrock::BedrockConfig {
        bind: b.bind,
        online_mode: b.online_mode,
        min_protocol: b.min_protocol,
        name_prefix: b.name_prefix.clone(),
        world_name: proxy_config.motd.clone(),
        max_connections: u32::try_from(proxy_config.limits.max_connections).unwrap_or(u32::MAX),
        max_connections_per_ip: b.max_connections_per_ip,
        max_packets_per_second: b.max_packets_per_second,
        max_view_distance: b.max_view_distance,
        chunk_cache_sections: b.chunk_cache_sections,
        identity_file: Some("bedrock-identity.key".into()),
        ..hybrid_bedrock::BedrockConfig::default()
    };
    let owner = Arc::clone(shared);
    let connector: hybrid_bedrock::Connector = Arc::new(move |profile, address| {
        let (to_server, from_client) = tokio::sync::mpsc::channel(256);
        let (to_client, from_server) = hybrid_net::body_channel(1024, VIRTUAL_CLIENT_BYTES);
        // The proxy's connection limits apply (SEC-18); a refused player sees its connection
        // close at once.
        if let Some(guard) = owner.limiter.admit(address.ip()) {
            runtime.spawn(client::handle_virtual(
                Arc::clone(&owner),
                from_client,
                to_client,
                address,
                guard,
                profile,
            ));
        }
        hybrid_net::VirtualConnection {
            to_server,
            from_server,
        }
    });
    hybrid_bedrock::Frontend::start(
        config,
        connector,
        Arc::clone(&shared.bedrock_status),
        b.threads,
    )
}

async fn accept_loop(listener: tokio::net::TcpListener, shared: Arc<Shared>) {
    let mut retry = hybrid_net::accept_retry::AcceptRetry::default();
    loop {
        let (socket, addr) = match listener.accept().await {
            Ok(v) => v,
            Err(e) => {
                retry.failed("Proxy", log::Level::Warn, &e).await;
                continue;
            }
        };
        retry.succeeded();
        let config = shared.config();
        if config.haproxy_protocol {
            // Only trusted load balancers may name another address.
            if !config.haproxy_trusted.iter().any(|c| c.contains(addr.ip())) {
                untrusted_header_peer(addr);
                continue;
            }
            // The limits apply to the address in the header: read it first, bounded.
            let Some(permit) = shared.headers.admit(addr.ip()) else {
                continue;
            };
            tokio::spawn(haproxy_connection(
                Arc::clone(&shared),
                socket,
                addr,
                permit,
            ));
            continue;
        }
        let Some(guard) = shared.limiter.admit(addr.ip()) else {
            // Over the total or per-IP limit (SEC-18): close without reading anything.
            continue;
        };
        tokio::spawn(client::handle(
            Arc::clone(&shared),
            socket,
            addr,
            guard,
            Vec::new(),
        ));
    }
}

/// Logs once that a peer outside `haproxy-trusted` was refused, so a load balancer with a
/// public address that is missing there is found.
fn untrusted_header_peer(addr: SocketAddr) {
    static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        log::debug!("{addr}: not in haproxy-trusted");
    } else {
        log::warn!(
            "Closed a connection from {addr}: haproxy-protocol is on and the address is not in \
             haproxy-trusted (logged once)"
        );
    }
}

/// A connection through a load balancer: the PROXY protocol header names the player's address.
async fn haproxy_connection(
    shared: Arc<Shared>,
    mut socket: tokio::net::TcpStream,
    peer: SocketAddr,
    permit: hybrid_net::ConnectionGuard,
) {
    let header = tokio::time::timeout(HAPROXY_TIMEOUT, haproxy::read(&mut socket)).await;
    drop(permit);
    let (source, rest) = match header {
        Ok(Ok((source, rest))) => (source.unwrap_or(peer), rest),
        Ok(Err(e)) => {
            log::debug!("{peer}: no valid PROXY protocol header: {e}");
            return;
        }
        Err(_) => return,
    };
    let Some(guard) = shared.limiter.admit(source.ip()) else {
        return;
    };
    Box::pin(client::handle(shared, socket, source, guard, rest)).await;
}
