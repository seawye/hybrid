//! What the server receives from a connection: the login to decide on, then the player that
//! finished configuration and enters play.

use crate::limits::Via;
use crate::outbound::Outbound;
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use tokio::sync::{Notify, oneshot};

use hybrid_protocol::packets::common::ClientInfo;
use hybrid_protocol::packets::handshake::{plain_host, sent_host};
use hybrid_protocol::text::Component;
use hybrid_protocol::types::GameProfile;

/// A login waiting for the server's decision before `LoginFinished` (Vanilla's
/// `verifyLoginAndFinishConnectionSetup` → `PlayerList.canPlayerLogin` on the server thread):
/// bans, whitelist, player limit, plugins. The connection waits until [`LoginCheck::admit`] or
/// [`LoginCheck::refuse`], at most until its login timeout; dropping the check unanswered
/// refuses the login.
#[derive(Debug)]
pub struct LoginCheck {
    /// Authenticated (or vouched-for) profile; what a pre-login plugin puts in its place is
    /// the profile the connection logs in with.
    pub profile: GameProfile,
    /// Remote address.
    pub address: SocketAddr,
    /// Whether this is a virtual connection (in-memory, Bedrock, proxy edge).
    pub is_virtual: bool,
    /// An in-process client (Vanilla's `memoryConnection`).
    pub memory: bool,
    /// What the Hybrid proxy in front signed about the player (admin); `None`
    /// without such a proxy.
    pub proxy: Option<crate::velocity::Standing>,
    /// Alive as long as the connection is: what the server prepares for the login (the spawn
    /// chunks) can end with it.
    pub connection: std::sync::Weak<ClientDetails>,
    pub(crate) answer: oneshot::Sender<LoginAnswer>,
}

/// The server's answer to a [`LoginCheck`].
#[derive(Debug)]
pub(crate) enum LoginAnswer {
    /// Logged in with `profile` (a pre-login plugin may have changed it); `overridden` when
    /// the server let the player in against its own rules.
    Admit {
        overridden: bool,
        profile: Box<GameProfile>,
    },
    /// Refused with this reason, sent as `LoginDisconnect`.
    Refuse(Box<Component>),
}

impl LoginCheck {
    /// Lets the player log in with [`Self::profile`]. `overridden`: the server's rules refused
    /// it and something else (a plugin) let it in anyway; it comes back as
    /// [`Joined::login_overridden`].
    pub fn admit(self, overridden: bool) {
        let _ = self.answer.send(LoginAnswer::Admit {
            overridden,
            profile: Box::new(self.profile),
        });
    }

    /// Refuses the login with `reason` (the client's login disconnect screen).
    pub fn refuse(self, reason: Component) {
        let _ = self.answer.send(LoginAnswer::Refuse(Box::new(reason)));
    }
}

/// A player connection handed to the server. Dropping `inbound`'s sender (the connection
/// ending) shows up as a disconnected channel.
#[derive(Debug)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent facts about the joining connection"
)]
pub struct Joined {
    /// Authenticated (or vouched-for) profile; what a pre-login plugin puts in its place is
    /// the profile the connection logs in with.
    pub profile: GameProfile,
    /// Settings the client sent during configuration.
    pub client_info: ClientInfo,
    /// Remote address.
    pub address: SocketAddr,
    /// Whether this is a virtual connection (in-memory, Bedrock, proxy edge).
    pub is_virtual: bool,
    /// An in-process client that takes all pending chunks at once (Vanilla's
    /// `memoryConnection`). Virtual connections of remote clients (Bedrock) are not.
    pub memory: bool,
    /// Validated play packets, bounded (SEC-17); drained by the world between ticks.
    pub inbound: hybrid_protocol::InboundReceiver,
    /// Packets to the client.
    pub outbound: Outbound,
    /// Smoothed keepalive round trip.
    pub latency: Latency,
    /// Protocol version, brand and packet counts of the client.
    pub details: Arc<ClientDetails>,
    /// Feeds packets into the connection as if the client sent them.
    pub injector: Injector,
    /// The server's login check admitted the player against its own rules
    /// ([`LoginCheck::admit`]).
    pub login_overridden: bool,
    /// The handshake's intent was a transfer from another server (`cookie.transferred()`).
    pub transferred: bool,
}

/// Feeds play packets into a connection as if its client sent them (a plugin's
/// `packet_receive`, `ProtocolLib`'s `receiveClientPacket`). The connection's read loop takes
/// them between the client's packets: they pass the packet listeners (unless skipped), the
/// validating decoder and the rate limits like the client's own, and reach the world through
/// the one inbound queue, so the world still sees the connection end when the queue closes.
/// Cheap to clone; holds the connection only weakly.
#[derive(Debug, Clone, Default)]
pub struct Injector(Weak<Injected>);

/// The packets fed into one connection, waiting for its read loop.
#[derive(Debug)]
pub(crate) struct Injected {
    /// Bodies (`id` + fields, the server's protocol version) and whether they skip the
    /// packet listeners.
    queue: Mutex<VecDeque<(Vec<u8>, bool)>>,
    /// Wakes the read loop.
    pub(crate) ready: Notify,
    /// At most this many wait (SEC-17).
    max: usize,
}

impl Injected {
    pub(crate) fn new(max: usize) -> Arc<Self> {
        Arc::new(Self {
            queue: Mutex::new(VecDeque::new()),
            ready: Notify::new(),
            max: max.max(1),
        })
    }

    pub(crate) fn injector(self: &Arc<Self>) -> Injector {
        Injector(Arc::downgrade(self))
    }

    /// The next packet fed in, if any.
    pub(crate) fn take(&self) -> Option<(Vec<u8>, bool)> {
        self.queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
    }
}

impl Injector {
    /// Queues a play packet body as if the client sent it; `skip_listeners` lets it pass the
    /// packet listeners. Returns false when the connection is gone or too many packets wait.
    pub fn inject(&self, body: Vec<u8>, skip_listeners: bool) -> bool {
        let Some(injected) = self.0.upgrade() else {
            return false;
        };
        {
            let mut queue = injected
                .queue
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if queue.len() >= injected.max {
                return false;
            }
            queue.push_back((body, skip_listeners));
        }
        injected.ready.notify_one();
        true
    }
}

/// What `/hybrid debug` shows of a connection (#250): the client's protocol version and
/// brand, set once, and the packets it sent and got, counted by the reader and the writer.
#[derive(Debug)]
pub struct ClientDetails {
    protocol: AtomicI32,
    brand: OnceLock<String>,
    /// The plain `host:port` and the one the client sent ([`ClientDetails::handshake_host`]).
    virtual_host: OnceLock<(String, String)>,
    resumed: OnceLock<std::time::Duration>,
    received: AtomicU64,
    sent: Arc<crate::sent_log::SentLog>,
    /// [`ClientDetails::set_rate_exempt`].
    rate_exempt: AtomicBool,
    /// The tunnel connection the client came through ([`ClientDetails::tunnel`]).
    tunnel: AtomicU32,
}

impl ClientDetails {
    pub(crate) fn new(sent: Arc<crate::sent_log::SentLog>) -> Self {
        ClientDetails {
            protocol: AtomicI32::new(hybrid_protocol::PROTOCOL_VERSION),
            brand: OnceLock::new(),
            virtual_host: OnceLock::new(),
            resumed: OnceLock::new(),
            received: AtomicU64::new(0),
            sent,
            rate_exempt: AtomicBool::new(false),
            tunnel: AtomicU32::new(0),
        }
    }

    pub(crate) fn set_tunnel(&self, connection: u32) {
        self.tunnel.store(connection, Ordering::Relaxed);
    }

    /// The relay connection of the tunnel the client came through (0 = not through the
    /// tunnel): a move to another relay transfers the players of the old one.
    pub fn tunnel(&self) -> u32 {
        self.tunnel.load(Ordering::Relaxed)
    }

    /// How the client's address is known.
    pub(crate) fn via(&self) -> Via {
        crate::via(self.tunnel())
    }

    /// The game marks an operator (Vanilla's spam throttle exempts them too): chat, command
    /// and plugin message volume never kicks it, and a burst beyond the inbound queue or the
    /// inbound byte limit makes the connection read slower instead of kicking. Set at the join
    /// and again whenever the player's permissions change.
    pub fn set_rate_exempt(&self, exempt: bool) {
        self.rate_exempt.store(exempt, Ordering::Relaxed);
    }

    pub(crate) fn rate_exempt(&self) -> bool {
        self.rate_exempt.load(Ordering::Relaxed)
    }

    pub(crate) fn set_protocol(&self, protocol: i32) {
        self.protocol.store(protocol, Ordering::Relaxed);
    }

    pub(crate) fn set_brand(&self, brand: &str) {
        let _ = self.brand.set(brand.to_owned());
    }

    /// Keeps the `host:port` the client connected to, from its handshake.
    pub(crate) fn set_virtual_host(&self, host: &str, port: u16) {
        let (plain, sent) = (plain_host(host), sent_host(host));
        let _ = self
            .virtual_host
            .set((format!("{plain}:{port}"), format!("{sent}:{port}")));
    }

    #[inline]
    pub(crate) fn count_received(&self) {
        self.received.fetch_add(1, Ordering::Relaxed);
    }

    /// The protocol version of the client (older ones through the multi-version layer).
    pub fn protocol(&self) -> i32 {
        self.protocol.load(Ordering::Relaxed)
    }

    /// The brand the client sent in configuration (`minecraft:brand`).
    pub fn brand(&self) -> Option<&str> {
        self.brand.get().map(String::as_str)
    }

    /// The `host:port` the client connected to, from its handshake ([`plain_host`]).
    pub fn virtual_host(&self) -> Option<&str> {
        self.virtual_host.get().map(|(plain, _)| plain.as_str())
    }

    /// [`ClientDetails::virtual_host`] with the host as the client sent it ([`sent_host`]):
    /// clients since 26.4 may append a query (`mc.example.org.?_o=example.org%3A25565:25565`).
    pub fn handshake_host(&self) -> Option<&str> {
        self.virtual_host.get().map(|(_, sent)| sent.as_str())
    }

    pub(crate) fn set_resumed(&self, pause: std::time::Duration) {
        let _ = self.resumed.set(pause);
    }

    /// A player a previous server process handed over (`restart.keep-players`): how long it
    /// waited from the old server's stop until this one took it back into the game.
    pub fn resumed(&self) -> Option<std::time::Duration> {
        self.resumed.get().copied()
    }

    /// Packets received from the client so far.
    pub fn packets_received(&self) -> u64 {
        self.received.load(Ordering::Relaxed)
    }

    /// Packets written to the client so far (a batch counts up to 32 of its frames).
    pub fn packets_sent(&self) -> u64 {
        u64::try_from(self.sent.written()).unwrap_or(u64::MAX)
    }
}

/// Keepalive latency in milliseconds, updated by the network thread.
#[derive(Debug, Clone, Default)]
pub struct Latency(pub(crate) Arc<AtomicU32>);

impl Latency {
    /// Current value in milliseconds.
    pub fn millis(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }
}
