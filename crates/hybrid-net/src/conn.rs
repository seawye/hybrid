//! One connection: the state machine of handshake, status, login and configuration, then the
//! play read loop that validates and forwards packets to the world.

use crate::Shared;
use crate::auth::{AuthResult, is_valid_player_name};
use crate::connections::{Holds, LoginProfile};
use crate::limits::{ByteBudget, ConnectionGuard, RateLimiter, admit_bytes, operator_exempt};
use crate::outbound::{Out, Outbound};
use crate::player::{Injected, Latency};
use crate::velocity;

mod forwarded;
use hybrid_platform::time::{Duration, UNIX_EPOCH};
use hybrid_protocol::frame::{FrameDecoder, Limits};
use hybrid_protocol::packets::common::{ClientInfo, ResourcePackAction};
use hybrid_protocol::packets::handshake::Intent;
use hybrid_protocol::packets::{configuration as cfg, login, play, status};
use hybrid_protocol::sets::{
    ServerboundConfiguration, ServerboundHandshake, ServerboundLogin, ServerboundStatus,
};
use hybrid_protocol::tap::{PacketTap, Peer, Verdict};
use hybrid_protocol::text::{Component, JsonComponent, style};
use hybrid_protocol::types::{GameProfile, Identifier, RawBytes, Uuid};
use hybrid_protocol::{Bucket, Direction, Error, InboundSender, State};
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tokio::io::AsyncReadExt;
use tokio::sync::mpsc;
use tokio::time::Instant;

/// Why a connection ends.
#[derive(Debug)]
pub(crate) enum End {
    /// Malformed or unexpected input (SEC-05/07).
    Protocol(Error),
    /// The peer closed the connection, or the socket failed with this error.
    Closed(Option<std::io::ErrorKind>),
    /// A state deadline or the read timeout passed.
    Timeout,
    /// Disconnect with a message to the client.
    Kick(Box<Component>),
    /// The connection finished normally (status ping answered).
    Done,
    /// The server hands its connections to a new process ([`crate::Network::hand_over`]).
    Detach,
}

impl From<Error> for End {
    fn from(e: Error) -> Self {
        Self::Protocol(e)
    }
}

type Result<T> = std::result::Result<T, End>;

enum Source {
    Tcp {
        read: hybrid_platform::net::tcp::OwnedReadHalf,
        decoder: Box<FrameDecoder>,
        buf: Box<[u8]>,
    },
    Virtual {
        rx: mpsc::Receiver<Vec<u8>>,
        max: usize,
    },
}

enum Read {
    Bytes,
    Frame(Vec<u8>),
    /// Closed by the peer, or the read error.
    Eof(Option<std::io::ErrorKind>),
}

impl Source {
    async fn read(&mut self) -> Read {
        match self {
            Self::Tcp { read, decoder, buf } => match read.read(buf).await {
                Ok(0) => Read::Eof(None),
                Err(e) => Read::Eof(Some(e.kind())),
                Ok(n) => {
                    decoder.push(buf.get(..n).unwrap_or_default());
                    Read::Bytes
                }
            },
            Self::Virtual { rx, .. } => rx.recv().await.map_or(Read::Eof(None), Read::Frame),
        }
    }

    /// Heap bytes of the receive buffers.
    fn heap_bytes(&self) -> usize {
        match self {
            Self::Tcp { decoder, buf, .. } => decoder.heap_bytes().saturating_add(buf.len()),
            Self::Virtual { .. } => 0,
        }
    }

    fn set_state(&mut self, state: State) {
        match self {
            Self::Tcp { decoder, .. } => decoder.set_limits(state.limits()),
            Self::Virtual { max, .. } => *max = state.limits().max_uncompressed,
        }
    }
}

/// `rate-limit` (Vanilla's `RateKickingConnection`): packets of the current second and the
/// smoothed average of the last seconds.
struct PacketRate {
    second: Instant,
    received: u32,
    average: f32,
}

struct KeepAlive {
    enabled: bool,
    next: Instant,
    pending: Option<(i64, Instant)>,
    latency: Latency,
    /// In play until the game wrote its first packet: the `SentLog::written` count on
    /// entering play.
    login_mark: Option<usize>,
}

pub(crate) struct Conn {
    shared: Arc<Shared>,
    /// Held from entering play until the connection has ended ([`crate::ending`]).
    ending: Option<crate::ending::Guard>,
    addr: SocketAddr,
    source: Source,
    out: Outbound,
    state: State,
    deadline: Option<Instant>,
    last_read: Instant,
    rate: RateLimiter,
    /// Decompressed bytes the client may send (`max_inbound_bytes_per_second`).
    bytes: Option<ByteBudget>,
    keepalive: KeepAlive,
    vouched: Option<GameProfile>,
    /// What a Hybrid proxy in front vouched for about the player (with the secret).
    standing: Option<velocity::Standing>,
    guard: Option<ConnectionGuard>,
    /// An in-process client that takes all chunks at once (Vanilla's `memoryConnection`).
    memory: bool,
    /// Translates the packets of a client of an older version (multi-version layer).
    adapter: Option<hybrid_multiversion::ServerboundHalf>,
    /// Wakes the read loop when the adapter answered a packet in the client's place.
    adapter_wake: Option<Arc<tokio::sync::Notify>>,
    packet_rate: PacketRate,
    /// When the connection entered play, and the player's name.
    joined: Option<(Instant, String)>,
    /// This connection for the packet tap.
    peer: Peer,
    /// Packets plugins feed in as if the client sent them.
    injected: Option<Arc<Injected>>,
    /// Plugins that keep the connection in configuration.
    holds: Arc<Holds>,
    /// The profile an identity plugin gives the login (Floodgate).
    login_profile: Arc<LoginProfile>,
    /// Protocol, brand and packet counts for `/hybrid debug`.
    pub(crate) details: Arc<crate::player::ClientDetails>,
    /// [`crate::Shared::detach`].
    detach: tokio::sync::watch::Receiver<Option<Component>>,
    /// The profile and client information it joined with (for a handover).
    joined_with: Option<Box<(GameProfile, ClientInfo)>>,
    /// A player the previous server process handed over.
    adopted: Option<Box<handover::Adopted>>,
    /// The play session the world has the player in, and how many there were.
    session: Option<Arc<crate::outbound::Session>>,
    sessions: u32,
}

mod handover;
pub(crate) use handover::{adopt, unix_millis};

mod playing;

mod handshake_tap;
mod ping;
use ping::status_hook;
mod legacy_login;
mod verdict;
#[cfg(test)]
use handshake_tap::handshake_protocol;
use handshake_tap::tap_handshake;
use verdict::login_answer;

/// The packet tap's verdict on a received body: one load and branch without listeners.
#[inline]
fn tap_in(
    tap: &PacketTap,
    peer: Peer,
    state: State,
    body: &[u8],
    accepted: &hybrid_multiversion::Accepted,
) -> Verdict<Vec<u8>> {
    if !tap.active(Direction::Serverbound) {
        Verdict::Pass
    } else if state == State::Handshake {
        tap_handshake(tap, peer, body, accepted)
    } else {
        tap.serverbound(peer, state, body)
    }
}

/// Decodes a received body and returns it from `recv_packet`, unless a packet listener
/// cancelled it; a listener's replacement is decoded and validated like the client's packet.
macro_rules! deliver {
    ($conn:ident, $decode:ident, $play:ident, $body:expr) => {{
        let body: &[u8] = $body;
        let config = &$conn.shared.config;
        let tap = &config.tap;
        match $conn.out.inbound(tap, || {
            tap_in(tap, $conn.peer, $conn.state, body, &config.multiversion)
        }) {
            Verdict::Pass => return Ok(Some($decode(body)?)),
            Verdict::Replace(replaced) => return Ok(Some($decode(&replaced)?)),
            Verdict::Drop => playing::note_drop($play, body),
        }
    }};
}

/// Resolves when the multi-version layer answered a packet in the client's place; never
/// without an adapter.
async fn adapter_ready(wake: Option<&tokio::sync::Notify>) {
    match wake {
        Some(wake) => wake.notified().await,
        None => std::future::pending().await,
    }
}

/// Resolves when the last plugin that kept the connection in configuration released it.
async fn released(holds: &Holds) {
    holds.released.notified().await;
}

/// Resolves when the connection limiter gave the connection's pending place to a newcomer;
/// never once it joined or without a guard.
async fn evicted(guard: Option<&ConnectionGuard>) {
    match guard {
        Some(guard) => guard.evicted().await,
        None => std::future::pending().await,
    }
}

/// Resolves when a plugin fed a packet into the connection; never without an injector.
async fn injected_ready(injected: Option<&Injected>) {
    match injected {
        Some(injected) => injected.ready.notified().await,
        None => std::future::pending().await,
    }
}

/// A timeout or invalid packet this soon after joining is logged as a warning: the join
/// itself most likely went wrong.
const EARLY_DROP: Duration = Duration::from_secs(10);
/// Last packets summarised in the one-line drop log.
const LAST_PACKETS_ON_CLOSE: usize = 24;
/// Packet kinds named in that summary.
const SUMMARY_KINDS: usize = 4;

impl Conn {
    pub(crate) fn tcp(
        shared: Arc<Shared>,
        addr: SocketAddr,
        read: hybrid_platform::net::tcp::OwnedReadHalf,
        out: Outbound,
        guard: ConnectionGuard,
    ) -> Self {
        let mut decoder = Box::new(FrameDecoder::new());
        // Legacy forwarding and plugins that read the handshake (Floodgate) carry data in its
        // host name, which may then be as long as Paper reads it.
        if shared.config.bungee_forwarding || shared.config.tap.active(Direction::Serverbound) {
            decoder.set_limits(Limits::HANDSHAKE_LONG_HOST);
        }
        let source = Source::Tcp {
            read,
            decoder,
            buf: vec![0; 8192].into_boxed_slice(),
        };
        Self::new(shared, addr, source, out, None, Some(guard))
    }

    pub(crate) fn virtual_(
        shared: Arc<Shared>,
        addr: SocketAddr,
        rx: mpsc::Receiver<Vec<u8>>,
        out: Outbound,
        profile: GameProfile,
        memory: bool,
    ) -> Self {
        let source = Source::Virtual {
            rx,
            max: State::Handshake.limits().max_uncompressed,
        };
        let mut conn = Self::new(shared, addr, source, out, Some(profile), None);
        conn.memory = memory;
        conn
    }

    fn new(
        shared: Arc<Shared>,
        addr: SocketAddr,
        source: Source,
        out: Outbound,
        vouched: Option<GameProfile>,
        guard: Option<ConnectionGuard>,
    ) -> Self {
        let now = Instant::now();
        let shared_max_inbound = shared.config.max_inbound_packets;
        let rate = RateLimiter::new(shared.config.rate_limits);
        let bytes = ByteBudget::new(
            shared.config.max_inbound_bytes_per_second,
            hybrid_protocol::compress::MAX_UNCOMPRESSED,
        );
        let connection = out.connection();
        let details = Arc::new(crate::player::ClientDetails::new(out.sent_log()));
        let detach = shared.detach.subscribe();
        // Proxy forwarding gives the identities: plugins cannot override them.
        let login_profile = LoginProfile::new(
            shared.config.bungee_forwarding || shared.config.forwarding_secret.is_some(),
        );
        Self {
            deadline: now.checked_add(shared.config.status_timeout),
            shared,
            addr,
            source,
            out,
            state: State::Handshake,
            last_read: now,
            rate,
            bytes,
            keepalive: KeepAlive {
                enabled: false,
                next: now,
                pending: None,
                latency: Latency::default(),
                login_mark: None,
            },
            vouched,
            standing: None,
            guard,
            memory: false,
            adapter: None,
            adapter_wake: None,
            packet_rate: PacketRate {
                second: now,
                received: 0,
                average: 0.0,
            },
            joined: None,
            peer: Peer {
                connection,
                player: 0,
                address: Some(addr),
            },
            injected: Some(Injected::new(shared_max_inbound)),
            holds: Holds::new(),
            login_profile,
            details,
            detach,
            joined_with: None,
            adopted: None,
            session: None,
            sessions: 0,
            ending: None,
        }
    }

    /// Runs the connection to its end; one log line per abnormal end (SEC-08).
    pub(crate) async fn run(mut self) {
        let connections = self.shared.connections.clone();
        let injector = self
            .injected
            .as_ref()
            .map(Injected::injector)
            .unwrap_or_default();
        connections.add(
            self.peer.connection,
            self.out.clone(),
            injector,
            Arc::clone(&self.holds),
            Arc::clone(&self.login_profile),
        );
        let cleanup = crate::connections::Cleanup {
            connections,
            connection: self.peer.connection,
            out: self.out.clone(),
        };
        let end = self.drive().await;
        let end = self.hand_over(end).await;
        cleanup.connections.remove(self.peer.connection);
        let end = match end {
            Ok(()) => End::Done,
            Err(e) => e,
        };
        self.report_drop(&end);
        let socket_failed = matches!(end, End::Closed(Some(_)));
        match end {
            End::Done | End::Closed(_) | End::Detach => {}
            End::Kick(reason) => {
                let reason = *reason;
                match &self.joined {
                    Some((_, name)) => {
                        log::info!("{name} ({}) disconnected: {}", self.shown(), reason.plain());
                    }
                    None => log::debug!(
                        "{}: disconnected in {:?}: {}",
                        self.shown(),
                        self.state,
                        reason.plain()
                    ),
                }
                self.send_disconnect(&reason);
            }
            End::Timeout => {
                log::debug!("{}: timed out in {:?}", self.shown(), self.state);
                self.send_disconnect(&Component::translatable("disconnect.timeout", vec![]));
            }
            End::Protocol(e) => {
                log::debug!("{}: protocol error in {:?}: {e}", self.shown(), self.state);
                self.send_disconnect(&Component::translatable(
                    "disconnect.genericReason",
                    vec![Component::text("Invalid packet")],
                ));
            }
        }
        self.out.close();
        let drain = match self.source {
            Source::Tcp { read, .. } if self.joined.is_some() && !socket_failed => Some(read),
            _ => None,
        };
        if let Some(ending) = self.ending.take() {
            let out = self.out;
            tokio::spawn(async move {
                let drained = async {
                    if let Some(read) = drain {
                        crate::outbound::drain(read).await;
                    }
                };
                tokio::join!(drained, out.written());
                drop(ending);
            });
        } else if let Some(read) = drain {
            tokio::spawn(crate::outbound::drain(read));
        }
    }

    /// Logs why a connection ended without a kick. A Java client sends no reason when it gives
    /// up on a packet it cannot handle, so the packets it was sent last are the best hint
    /// (#135): one line with a summary of them, the full list at debug (#563). A timeout or an
    /// invalid packet soon after joining points to a server problem (warn), as does the
    /// connection closing itself (outbound limit, failed write; #601); later timeouts, invalid
    /// packets and connection errors in play are info; a clean close is how a client quits
    /// (Vanilla logs only "<name> lost connection"), so it stays at debug.
    fn report_drop(&self, end: &End) {
        let cause = self.out.close_cause();
        let why = match end {
            End::Done | End::Detach => return,
            End::Kick(reason) => {
                if matches!(self.state, State::Login | State::Configuration) {
                    log::info!(
                        "{} disconnected in {:?}: {}",
                        self.shown(),
                        self.state,
                        reason.plain()
                    );
                }
                return;
            }
            End::Closed(None) if self.out.is_closed() => match cause {
                Some(cause) => format!("closed by the server: {cause}"),
                // A kick from the world, which logs its reason.
                None => return,
            },
            End::Closed(None) => "closed by the client".to_owned(),
            End::Closed(Some(kind)) => format!("connection error: {kind}"),
            End::Timeout => "timed out".to_owned(),
            End::Protocol(e) => format!("invalid packet: {e}"),
        };
        let sent = self.out.sent_log();
        let early = match (&self.joined, end) {
            (Some((at, _)), End::Timeout | End::Protocol(_)) => at.elapsed() < EARLY_DROP,
            _ => false,
        };
        let early_client_close = matches!(
            (&self.joined, end),
            (Some((at, _)), End::Closed(None)) if at.elapsed() < EARLY_DROP
        );
        let pre_play_error = self.joined.is_none()
            && matches!(self.state, State::Login | State::Configuration)
            && matches!(end, End::Timeout | End::Protocol(_) | End::Closed(Some(_)));
        let level = match (&self.joined, end) {
            _ if early || cause.is_some() => log::Level::Warn,
            (Some(_), End::Closed(Some(_)) | End::Timeout | End::Protocol(_)) => log::Level::Info,
            _ if early_client_close || pre_play_error => log::Level::Info,
            _ => log::Level::Debug,
        };
        if level != log::Level::Debug && log::log_enabled!(level) {
            if let Some((at, name)) = &self.joined {
                log::log!(
                    level,
                    "{}{name} ({}) dropped {:.1}s after joining in {:?}: {why}; last packets: {}",
                    if early { "Suspicious disconnect: " } else { "" },
                    self.shown(),
                    at.elapsed().as_secs_f32(),
                    self.state,
                    sent.summary(LAST_PACKETS_ON_CLOSE, SUMMARY_KINDS)
                );
            } else {
                log::log!(
                    level,
                    "{} dropped in {:?}: {why}; last packets: {}",
                    self.shown(),
                    self.state,
                    sent.summary(LAST_PACKETS_ON_CLOSE, SUMMARY_KINDS)
                );
            }
        }
        if log::log_enabled!(log::Level::Debug) {
            let after = self
                .joined
                .as_ref()
                .map(|(at, name)| {
                    format!("{name}, {:.1}s after joining", at.elapsed().as_secs_f32())
                })
                .unwrap_or_default();
            log::debug!(
                "{} ({:?}{}{after}): {why}; last packets sent: {}",
                self.shown(),
                self.state,
                if after.is_empty() { "" } else { ", " },
                sent.dump()
            );
        }
    }

    fn send_disconnect(&self, reason: &Component) {
        match self.state {
            State::Handshake | State::Status => {}
            State::Login => {
                self.out.send(&login::LoginDisconnect {
                    reason: JsonComponent(reason.clone()),
                });
            }
            State::Configuration => {
                self.out.send(&cfg::clientbound::Disconnect {
                    reason: reason.clone(),
                });
            }
            State::Play => {
                self.out.send(&play::clientbound::Disconnect {
                    reason: reason.clone(),
                });
            }
        }
    }

    fn enter(&mut self, state: State, timeout: Option<Duration>) {
        self.state = state;
        self.out.control(Out::State(state));
        self.source.set_state(state);
        self.out.sent_log().set_state(state);
        self.deadline = timeout.and_then(|t| Instant::now().checked_add(t));
        self.keepalive.enabled = matches!(state, State::Configuration | State::Play);
        // Like Vanilla's new packet listener per state: a keepalive of the previous state is
        // not waited for any more, and the first one goes out one interval after entering
        // (`ServerCommonPacketListenerImpl.keepAliveTime`). The client answers a keepalive on
        // its network thread; one sent at once can arrive before the client switched its
        // outbound protocol, and the client then disconnects with "Pipeline has no outbound
        // protocol configured" (#135).
        self.keepalive.pending = None;
        // Vanilla sends `login` right when the play listener is created; here the game sends
        // it once it placed the player, which can take longer than an interval under load. A
        // keepalive before `login` breaks the client, so the play keepalive starts after the
        // game wrote its first packet.
        self.keepalive.login_mark = (state == State::Play).then(|| self.out.sent_log().written());
        let now = Instant::now();
        self.keepalive.next = now
            .checked_add(self.shared.config.keepalive_interval)
            .unwrap_or(now);
    }

    /// Receives and decodes the next packet and counts it for `rate-limit`.
    async fn recv<T>(&mut self, decode: fn(&[u8]) -> hybrid_protocol::Result<T>) -> Result<T> {
        loop {
            if let Some(packet) = self.recv_or_released(decode, None).await? {
                return Ok(packet);
            }
        }
    }

    /// [`Conn::recv`], or `None` when the last configuration hold was released meanwhile.
    async fn recv_or_released<T>(
        &mut self,
        decode: fn(&[u8]) -> hybrid_protocol::Result<T>,
        play: Option<&InboundSender>,
    ) -> Result<Option<T>> {
        let packet = self.recv_packet(decode, play).await?;
        if packet.is_some() {
            self.details.count_received();
            self.count_packet()?;
        }
        Ok(packet)
    }

    /// `Connection.tickSecond` of `RateKickingConnection`: once per second the average is
    /// `lerp(0.75, received, average)`; above `rate-limit` the connection is kicked.
    fn count_packet(&mut self) -> Result<()> {
        let limit = self.shared.config.rate_limit;
        if limit == 0 {
            return Ok(());
        }
        let r = &mut self.packet_rate;
        let elapsed = Instant::now().saturating_duration_since(r.second).as_secs();
        if elapsed > 0 {
            #[allow(
                clippy::as_conversions,
                clippy::cast_precision_loss,
                reason = "a packet count, exact up to 2^24"
            )]
            let received = r.received as f32;
            r.average += 0.75 * (received - r.average);
            // Seconds without packets.
            for _ in 1..elapsed.min(16) {
                r.average *= 0.25;
            }
            r.received = 0;
            r.second = r
                .second
                .checked_add(Duration::from_secs(elapsed))
                .unwrap_or(r.second);
            #[allow(
                clippy::as_conversions,
                clippy::cast_precision_loss,
                reason = "a limit far below 2^24, exact as a float"
            )]
            if r.average > limit as f32 {
                log::warn!(
                    "Player exceeded rate-limit (sent {} packets per second)",
                    r.average
                );
                return Err(exceeded_rate());
            }
        }
        r.received = r.received.saturating_add(1);
        Ok(())
    }

    /// The player's name for the log, or the client's address before the login.
    fn who(&self) -> String {
        match (&self.joined, self.shared.config.log_ips) {
            (Some((_, name)), _) => name.clone(),
            (None, true) => self.addr.to_string(),
            (None, false) => "A client".to_owned(),
        }
    }

    /// The client's address for a log line ([`crate::logged_addr`]).
    fn shown(&self) -> crate::LoggedAddr<SocketAddr> {
        crate::logged_addr(self.addr, self.shared.config.log_ips)
    }

    /// A packet listener cancelled a received packet: it still counts against the rate
    /// limits (SEC-16), so cancelling cannot be used to flood the server.
    fn cancelled(&mut self) -> Result<()> {
        self.count_packet()?;
        self.rate((Bucket::Default, 1))
    }

    /// Receives and decodes the next packet, handling timeouts and keepalives while waiting;
    /// `None` when the last configuration hold was released.
    async fn recv_packet<T>(
        &mut self,
        decode: fn(&[u8]) -> hybrid_protocol::Result<T>,
        play: Option<&InboundSender>,
    ) -> Result<Option<T>> {
        loop {
            // Packets a plugin fed in: validated and counted like the client's own.
            if let Some((body, skip_listeners)) = self.injected.as_ref().and_then(|i| i.take()) {
                if skip_listeners {
                    return Ok(Some(decode(&body)?));
                }
                deliver!(self, decode, play, &body);
                self.cancelled()?;
                continue;
            }
            // Packets the multi-version layer added to the last one come first.
            if let Some(t) = self.adapter.as_mut().and_then(|a| a.pending()) {
                deliver!(self, decode, play, t);
                self.cancelled()?;
                continue;
            }
            if let Source::Tcp { decoder, .. } = &mut self.source
                && let Some(frame) = decoder.next_frame()?
            {
                if !admit_bytes(&mut self.bytes, frame.len(), self.details.rate_exempt()).await {
                    log::warn!("{} exceeded the inbound byte limit", self.who());
                    return Err(exceeded_rate());
                }
                match &mut self.adapter {
                    None => deliver!(self, decode, play, frame),
                    // Packets the translation drops count against the rate limits too.
                    Some(a) => {
                        if let Some(t) = a.translate(frame)? {
                            deliver!(self, decode, play, t);
                        }
                    }
                }
                self.cancelled()?;
                continue;
            }
            let read_deadline = self.last_read.checked_add(self.shared.config.read_timeout);
            let mut wake = [self.deadline, read_deadline].into_iter().flatten().min();
            if self.keepalive.enabled {
                let ka = match self.keepalive.pending {
                    Some((_, sent)) => sent.checked_add(self.shared.config.keepalive_interval),
                    None => Some(self.keepalive.next),
                };
                wake = [wake, ka].into_iter().flatten().min();
            }
            let wake = wake.unwrap_or_else(Instant::now);
            tokio::select! {
                r = self.source.read() => {
                    self.last_read = Instant::now();
                    match r {
                        Read::Bytes => {
                            self.out.buffers().read.store(self.source.heap_bytes(), std::sync::atomic::Ordering::Relaxed);
                        }
                        Read::Eof(e) => return Err(End::Closed(e)),
                        Read::Frame(f) => {
                            let max = match &self.source { Source::Virtual { max, .. } => *max, Source::Tcp { .. } => 0 };
                            if f.len() > max {
                                return Err(Error::TooLong { what: "frame", len: f.len(), max }.into());
                            }
                            if !admit_bytes(&mut self.bytes, f.len(), self.details.rate_exempt()).await {
                                log::warn!("{} exceeded the inbound byte limit", self.who());
                                return Err(exceeded_rate());
                            }
                            match &mut self.adapter {
                                None => deliver!(self, decode, play, &f),
                                Some(a) => {
                                    if let Some(t) = a.translate(&f)? {
                                        deliver!(self, decode, play, t);
                                    }
                                }
                            }
                            self.cancelled()?;
                        }
                    }
                }
                () = tokio::time::sleep_until(wake) => self.tick()?,
                () = injected_ready(self.injected.as_deref()) => {}
                () = adapter_ready(self.adapter_wake.as_deref()) => {}
                () = released(&self.holds) => return Ok(None),
                () = evicted(self.guard.as_ref()) => return Err(End::Timeout),
                () = handover::detaching(&mut self.detach) => return Err(End::Detach),
            }
        }
    }

    fn tick(&mut self) -> Result<()> {
        let now = Instant::now();
        // A client whose join the world has not taken yet (a slow server) has nothing to send:
        // its read timeout starts when the game writes to it (#601).
        if let Some(mark) = self.keepalive.login_mark
            && self.out.sent_log().written() == mark
        {
            self.last_read = now;
        }
        if self.deadline.is_some_and(|d| now >= d)
            || self
                .last_read
                .checked_add(self.shared.config.read_timeout)
                .is_some_and(|d| now >= d)
        {
            return Err(End::Timeout);
        }
        if !self.keepalive.enabled || self.back_to_configuration() {
            return Ok(());
        }
        if let Some(mark) = self.keepalive.login_mark {
            if self.out.sent_log().written() == mark {
                if now >= self.keepalive.next {
                    self.keepalive.next = now
                        .checked_add(self.shared.config.keepalive_interval)
                        .unwrap_or(now);
                }
                return Ok(());
            }
            self.keepalive.login_mark = None;
        }
        match self.keepalive.pending {
            Some((_, sent))
                if now.saturating_duration_since(sent) >= self.shared.config.keepalive_interval =>
            {
                Err(End::Timeout)
            }
            None if now >= self.keepalive.next => {
                let id = i64::try_from(
                    hybrid_platform::time::wall()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis(),
                )
                .unwrap_or_default();
                self.keepalive.pending = Some((id, now));
                self.keepalive.next = now
                    .checked_add(self.shared.config.keepalive_interval)
                    .unwrap_or(now);
                if self.state == State::Play {
                    self.out.send(&play::clientbound::KeepAlive { id });
                } else {
                    self.out.send(&cfg::clientbound::KeepAlive { id });
                }
                Ok(())
            }
            Some(_) | None => Ok(()),
        }
    }

    fn keepalive_answer(&mut self, id: i64) -> Result<()> {
        match self.keepalive.pending {
            Some((expected, sent)) if expected == id => {
                let rtt = u32::try_from(Instant::now().saturating_duration_since(sent).as_millis())
                    .unwrap_or(u32::MAX);
                let old = self.keepalive.latency.0.load(Ordering::Relaxed);
                let smoothed = (u64::from(old)
                    .saturating_mul(3)
                    .saturating_add(u64::from(rtt)))
                    / 4;
                self.keepalive.latency.0.store(
                    u32::try_from(smoothed).unwrap_or(u32::MAX),
                    Ordering::Relaxed,
                );
                self.keepalive.pending = None;
                Ok(())
            }
            _ => Err(End::Timeout),
        }
    }

    fn rate(&mut self, cost: (hybrid_protocol::Bucket, u16)) -> Result<()> {
        if (operator_exempt(cost.0) && self.details.rate_exempt()) || self.rate.take(cost.0, cost.1)
        {
            Ok(())
        } else {
            log::warn!(
                "{} exceeded the packet rate limit of {:?} packets",
                self.who(),
                cost.0
            );
            Err(exceeded_rate())
        }
    }

    async fn drive(&mut self) -> Result<()> {
        if let Some(adopted) = self.adopted.take() {
            return self.resume(*adopted).await;
        }
        let decode: fn(&[u8]) -> hybrid_protocol::Result<ServerboundHandshake> =
            if self.shared.config.bungee_forwarding {
                crate::bungee::decode_handshake
            } else {
                ServerboundHandshake::decode
            };
        let ServerboundHandshake::Intention(hs) = self.recv(decode).await?;
        match hs.intent {
            // `repliesToStatus`: without it the connection is closed at once.
            Intent::Status if !self.shared.config.enable_status => Err(End::Done),
            Intent::Status => self.status(hs.protocol_version, &hs.host, hs.port).await,
            Intent::Login | Intent::Transfer => {
                self.enter(State::Login, Some(self.shared.config.login_timeout));
                self.details.set_protocol(hs.protocol_version);
                self.details.set_virtual_host(&hs.host, hs.port);
                if hs.protocol_version != hybrid_protocol::PROTOCOL_VERSION
                    && let Some(adapter) = self
                        .shared
                        .config
                        .multiversion
                        .adapter(hs.protocol_version, State::Login)
                {
                    self.install_adapter(adapter);
                } else if hs.protocol_version != hybrid_protocol::PROTOCOL_VERSION {
                    log::info!(
                        "{} refused: client protocol {}, this server speaks {} ({}); older \
                         clients join only with multiversion.versions",
                        self.shown(),
                        hs.protocol_version,
                        hybrid_protocol::PROTOCOL_VERSION,
                        hybrid_protocol::VERSION_ID
                    );
                    let key = if hs.protocol_version < 754 {
                        "multiplayer.disconnect.outdated_client"
                    } else {
                        "multiplayer.disconnect.incompatible"
                    };
                    return Err(kick(Component::translatable(
                        key,
                        vec![Component::text(hybrid_protocol::VERSION_ID)],
                    )));
                }
                if hs.intent == Intent::Transfer
                    && !self.shared.takes_transfer(&self.details, self.addr.ip())
                {
                    return Err(kick(Component::translatable(
                        "multiplayer.disconnect.transfers_disabled",
                        vec![],
                    )));
                }
                let config = &self.shared.config;
                let legacy =
                    crate::bungee::accept(config, &hs.host, self.addr.ip()).map_err(|text| {
                        log::warn!("{}: {text} (BungeeCord forwarding)", self.shown());
                        kick(Component::text(text))
                    })?;
                if let Some(f) = &legacy {
                    // A valid token proves a proxy, like a valid Velocity forward.
                    if config.bungeeguard_tokens.is_some() {
                        self.shared.limiter.trust(self.addr.ip());
                    }
                    self.addr = SocketAddr::new(f.address, self.addr.port());
                }
                let (profile, overridden) = self.login(legacy).await?;
                self.peer.player = profile.id.0;
                self.peer.address = Some(self.addr);
                self.out.control(Out::Player(profile.id.0, self.addr));
                let client_info = self.configure(ClientInfo::default(), false).await?;
                let transferred = hs.intent == Intent::Transfer;
                self.play_on(profile, client_info, overridden, transferred)
                    .await
            }
        }
    }

    async fn status(&mut self, protocol: i32, host: &str, port: u16) -> Result<()> {
        self.enter(State::Status, Some(self.shared.config.status_timeout));
        let mut answered = false;
        loop {
            match self.recv(ServerboundStatus::decode).await? {
                ServerboundStatus::StatusRequest(_) if !answered => {
                    answered = true;
                    // Game clients send their protocol version; health checks and monitoring
                    // tools (`hybrid health` sends -1) ping without one and never join.
                    if protocol > 0 {
                        self.shared.hint_join();
                    }
                    let json = self.shared.status.get();
                    let hook = self.shared.config.status_hook.clone();
                    let request = (self.addr, protocol, host.to_owned(), port);
                    let Some(json) = status_hook(hook, request, json).await else {
                        return Err(End::Done);
                    };
                    // Clients of an accepted older version see the server as compatible.
                    let json = if protocol != hybrid_protocol::PROTOCOL_VERSION
                        && self.shared.config.multiversion.version(protocol).is_some()
                    {
                        hybrid_multiversion::status_json(&json, protocol)
                    } else {
                        json.to_string()
                    };
                    self.out.send(&status::StatusResponse { json });
                }
                ServerboundStatus::PingRequest(p) => {
                    self.out.send(&status::PongResponse { time: p.time });
                    return Err(End::Done);
                }
                ServerboundStatus::StatusRequest(_) => {
                    return Err(Error::Invalid("second status request").into());
                }
            }
        }
    }

    /// The login state; the profile and whether the server admitted it against its rules.
    async fn login(
        &mut self,
        legacy: Option<crate::bungee::Forwarded>,
    ) -> Result<(GameProfile, bool)> {
        let hello = match self.recv(ServerboundLogin::decode).await? {
            ServerboundLogin::Hello(hello) => hello,
            other => return Err(unexpected_login(&other, "expected login hello")),
        };
        // Cheap checks before any RSA or network work (SEC-18).
        let reasonable = |n: &str| {
            n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
        };
        if !is_valid_player_name(&hello.name)
            || (self.shared.config.reasonable_player_names && !reasonable(&hello.name))
        {
            return Err(kick(Component::translatable(
                "multiplayer.disconnect.invalid_player_data",
                vec![],
            )));
        }
        let shared = Arc::clone(&self.shared);
        let mut threshold = self.shared.config.compression_threshold;
        let before_key_exchange = self.before_key_exchange();
        // Set by a plugin while the hello passed the packet listeners; none after this.
        let given = self.login_profile.close();
        let profile = if let Some(profile) = self.vouched.clone() {
            profile
        } else if let Some(f) = legacy {
            GameProfile {
                id: f.id,
                name: hello.name,
                properties: f.properties,
            }
        } else if let Some(f) = self.forwarded(&hello.name).await? {
            // A trusted Hybrid proxy relays frames unchanged if they are compressed for its
            // client: use its threshold.
            if let Some(t) = f.link {
                threshold = t;
            }
            self.standing = f.standing;
            f.profile
        } else if let Some(profile) = given {
            // An identity plugin vouches for it (it checked its own data): no authentication.
            log::debug!(
                "{}: login of {} with a plugin's profile",
                self.shown(),
                profile.name
            );
            profile
        } else if shared.keys.is_some() && before_key_exchange {
            self.legacy_encrypted_login(hello.name).await?
        } else if shared.keys.is_some() {
            self.encrypted_login(hello.name).await?
        } else {
            log::debug!("{}: offline-mode login of {}", self.shown(), hello.name);
            GameProfile {
                id: Uuid::offline(&hello.name),
                name: hello.name,
                properties: Vec::new(),
            }
        };

        let (overridden, profile) = self.verify_login(profile).await?;
        // 26.4: `setup_compression` only announces the threshold; both ends turn compression
        // on after `login_acknowledged` (the flag in `login_finished`).
        let compress = threshold >= 0 && self.vouched.is_none();
        // Clients of versions before 26.4 (the multi-version layer) turn compression on as
        // soon as the threshold arrives.
        let early = compress && before_key_exchange;
        if compress {
            self.out.send(&login::SetupCompression { threshold });
        }
        if early {
            self.compress(threshold);
        }
        self.out.send(&login::LoginFinished {
            profile: profile.clone(),
            session_id: self.shared.session_id,
            options: if compress {
                login::options::COMPRESSION
            } else {
                0
            },
        });
        // Answers to requests we never send are protocol errors, like in Vanilla.
        match self.recv(ServerboundLogin::decode).await? {
            ServerboundLogin::LoginAcknowledged(_) => {}
            other => return Err(unexpected_login(&other, "unexpected login packet")),
        }
        if compress && !early {
            self.compress(threshold);
        }
        log::info!(
            "{} ({}) logged in from {}",
            style::console(style::NAME, &profile.name),
            profile.id,
            self.shown()
        );
        Ok((profile, overridden))
    }

    /// The online-mode login of 26.4 (`ServerLoginPacketListenerImpl.handleHello` to
    /// `handleOptionsEnabled`): X25519 key exchange, the client's integrity proof, the session
    /// server join with the authentication digest, then encryption on both ends once the
    /// client confirmed `apply_options`.
    async fn encrypted_login(&mut self, name: String) -> Result<GameProfile> {
        // The exchange is bound to the client's protocol number (a translated 26.4 client's).
        let exchange = hybrid_protocol::session::Exchange::server(self.client_protocol(), true)
            .map_err(|_| Error::Invalid("key exchange"))?;
        self.out.send(&login::KeyRequest {
            salt: exchange.salt(),
            server_id: hybrid_protocol::session::SERVER_NAME.to_owned(),
            server_key: RawBytes(exchange.public_key().to_vec()),
            should_authenticate: true,
        });
        // The client asks the session server now; open our connection to it meanwhile.
        let auth = Arc::clone(&self.shared.authenticator);
        drop(tokio::task::spawn_blocking(move || auth.prepare()));
        let key = match self.recv(ServerboundLogin::decode).await? {
            ServerboundLogin::Key(key) => key,
            other => return Err(unexpected_login(&other, "expected key")),
        };
        let keys = exchange
            .finish(&key.client_key.0, &name)
            .map_err(|_| Error::Invalid("client key"))?;
        if !keys.verify_integrity(&key.signature.0) {
            log::warn!("{}: key signature mismatch", self.shown());
            return Err(Error::Invalid("key signature").into());
        }
        let profile = self.authenticate(name, keys.auth_digest()).await?;
        self.out.send(&login::ApplyOptions {
            options: login::options::ENCRYPTION,
        });
        match self.recv(ServerboundLogin::decode).await? {
            ServerboundLogin::OptionsApplied(_) => {}
            other => return Err(unexpected_login(&other, "expected options_applied")),
        }
        let (s2c, c2s) = keys.ivs();
        if let Source::Tcp { decoder, .. } = &mut self.source {
            decoder.enable_encryption_iv(keys.client_to_server(), &c2s);
        }
        self.out
            .control(Out::Encryption(*keys.server_to_client(), s2c));
        Ok(profile)
    }

    async fn authenticate(&mut self, name: String, hash: String) -> Result<GameProfile> {
        let acquire = self.shared.auth_permits.acquire();
        let _permit = match self.deadline {
            Some(deadline) => tokio::time::timeout_at(deadline, acquire)
                .await
                .map_err(|_| End::Timeout)?,
            None => acquire.await,
        }
        .map_err(|_| End::Closed(None))?;
        let auth = Arc::clone(&self.shared.authenticator);
        let ip = self
            .shared
            .config
            .prevent_proxy_connections
            .then(|| self.addr.ip());
        let task = tokio::task::spawn_blocking(move || {
            let r = auth.authenticate(&name, &hash, ip);
            (name, r)
        });
        let (name, result) = task.await.map_err(|_| End::Closed(None))?;
        match result {
            AuthResult::Verified(p) if p.name.eq_ignore_ascii_case(&name) => Ok(p),
            AuthResult::Verified(_) | AuthResult::Unverified => Err(kick(Component::translatable(
                "multiplayer.disconnect.unverified_username",
                vec![],
            ))),
            AuthResult::Unavailable => Err(kick(Component::translatable(
                "multiplayer.disconnect.authservers_down",
                vec![],
            ))),
        }
    }

    /// Translates for a client of an older version from here (multi-version layer).
    fn install_adapter(&mut self, adapter: hybrid_multiversion::Adapter) {
        let (serverbound, clientbound) = adapter.split();
        let wake = Arc::new(tokio::sync::Notify::new());
        let notify = Arc::clone(&wake);
        serverbound.on_reply(move || notify.notify_one());
        self.adapter_wake = Some(wake);
        self.adapter = Some(serverbound);
        self.out.control(Out::Adapter(Box::new(clientbound)));
    }

    /// The configuration phase; `info` until the client sends its information. `again`: the
    /// world sent the player back (`switchToConfig`); like Vanilla's `returnToWorld`, only the
    /// plugins' holds run then, the client keeps what it was sent before.
    async fn configure(&mut self, mut info: ClientInfo, again: bool) -> Result<ClientInfo> {
        self.enter(
            State::Configuration,
            Some(self.shared.config.configuration_timeout),
        );
        let data = self.shared.configuration();
        let mut registry_sent = false;
        let mut task = if again {
            self.next_task(Task::ResourcePack, &info)
        } else {
            self.start_configuration(&data);
            Task::KnownPacks
        };
        loop {
            let Some(packet) = self
                .recv_or_released(ServerboundConfiguration::decode, None)
                .await?
            else {
                if task == Task::Plugins && self.holds.is_free() {
                    task = self.finish_configuration();
                }
                continue;
            };
            self.rate(packet.cost())?;
            match packet {
                ServerboundConfiguration::ClientInformation(c) => info = c.0,
                ServerboundConfiguration::SelectKnownPacks(p) if task == Task::KnownPacks => {
                    let registries = if p.packs == data.offered_packs {
                        &data.registries_known
                    } else {
                        &data.registries_full
                    };
                    for r in registries {
                        self.out.send_shared(r);
                    }
                    self.out.send_shared(&data.tags);
                    task = self.next_task(Task::KnownPacks, &info);
                }
                ServerboundConfiguration::AcceptCodeOfConduct(_) if task == Task::CodeOfConduct => {
                    task = self.next_task(Task::CodeOfConduct, &info);
                }
                ServerboundConfiguration::ResourcePack(p) => {
                    self.resource_pack_answer(p.action)?;
                    if task == Task::ResourcePack && is_terminal(p.action) {
                        task = self.next_task(Task::ResourcePack, &info);
                    }
                }
                ServerboundConfiguration::FinishConfiguration(_) if task == Task::Join => {
                    self.holds.close();
                    return Ok(info);
                }
                ServerboundConfiguration::KeepAlive(k) => self.keepalive_answer(k.id)?,
                ServerboundConfiguration::CustomPayload(p) => {
                    if task == Task::KnownPacks
                        && !registry_sent
                        && self.adapter.is_none()
                        && let Some(packet) = data.registry_response(&p)
                    {
                        self.out.send_shared(packet);
                        registry_sent = true;
                    }
                    if p.channel.as_str() == "minecraft:brand"
                        && let Ok(brand) =
                            hybrid_protocol::codec::Reader::new(&p.data.0).string(128)
                    {
                        self.details.set_brand(brand);
                    }
                }
                // `handleCookieResponse`: the server never asks for cookies.
                ServerboundConfiguration::CookieResponse(_) => return Err(unexpected_query()),
                ServerboundConfiguration::Pong(_)
                | ServerboundConfiguration::CustomClickAction(_) => {}
                ServerboundConfiguration::SelectKnownPacks(_)
                | ServerboundConfiguration::AcceptCodeOfConduct(_)
                | ServerboundConfiguration::FinishConfiguration(_) => {
                    return Err(Error::Invalid("unexpected configuration packet").into());
                }
            }
        }
    }

    /// `startConfiguration`: the brand, channels, links, features and the known packs; the
    /// task queue starts with the answer to the packs.
    fn start_configuration(&self, data: &crate::ConfigurationData) {
        let mut brand = Vec::new();
        hybrid_protocol::codec::write_str(&mut brand, &self.shared.config.brand);
        self.out.send(&cfg::clientbound::CustomPayload {
            channel: Identifier::vanilla("brand"),
            data: RawBytes(brand),
        });
        let config = &self.shared.config;
        if !config.channels.is_empty() {
            self.out.send(&cfg::clientbound::CustomPayload {
                channel: Identifier::vanilla("register"),
                data: RawBytes(config.channels.join("\0").into_bytes()),
            });
        }
        if !config.server_links.is_empty() {
            self.out.send(&cfg::clientbound::ServerLinks {
                links: config.server_links.clone(),
            });
        }
        self.out.send_shared(&data.features);
        self.out.send_shared(&data.select_known_packs);
    }

    /// Starts the configuration task after `done` and returns it: the code of conduct, the
    /// resource pack, then joining (`finish_configuration`).
    fn next_task(&mut self, done: Task, info: &ClientInfo) -> Task {
        let config = &self.shared.config;
        // Clients of the multi-version layer older than 1.21.9 cannot show (or accept) it.
        let shows_conduct = self
            .adapter
            .as_ref()
            .is_none_or(|a| a.version().has_code_of_conduct());
        if done < Task::CodeOfConduct && !config.code_of_conduct.is_empty() && shows_conduct {
            let text = config
                .code_of_conduct
                .get(&info.language.to_lowercase())
                .or_else(|| config.code_of_conduct.get("en_us"))
                .or_else(|| config.code_of_conduct.values().next())
                .cloned()
                .unwrap_or_default();
            self.out.send(&cfg::clientbound::CodeOfConduct { text });
            return Task::CodeOfConduct;
        }
        if done < Task::ResourcePack
            && let Some(pack) = &config.resource_pack
        {
            self.out.send(&cfg::clientbound::ResourcePackPush {
                id: pack.id,
                url: pack.url.clone(),
                hash: pack.hash.clone(),
                required: pack.required,
                prompt: pack.prompt.clone(),
            });
            return Task::ResourcePack;
        }
        if !self.holds.is_free() {
            return Task::Plugins;
        }
        self.finish_configuration()
    }

    /// Sends `finish_configuration`: the client joins once it answers.
    fn finish_configuration(&mut self) -> Task {
        self.holds.close();
        self.out.send(&cfg::clientbound::FinishConfiguration);
        // The client is in play after `finish_configuration`: a configuration keepalive sent
        // now would reach it as an unknown play packet.
        self.keepalive.enabled = false;
        Task::Join
    }

    /// `handleResourcePackResponse`: declining a required pack kicks.
    fn resource_pack_answer(&self, action: ResourcePackAction) -> Result<()> {
        if action == ResourcePackAction::Declined
            && self
                .shared
                .config
                .resource_pack
                .as_ref()
                .is_some_and(|p| p.required)
        {
            return Err(kick(Component::translatable(
                "multiplayer.requiredTexturePrompt.disconnect",
                vec![],
            )));
        }
        Ok(())
    }
}

/// The configuration task waited for, in Vanilla's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Task {
    /// `SynchronizeRegistriesTask`: the answer to `select_known_packs`.
    KnownPacks,
    /// `ServerCodeOfConductConfigurationTask`.
    CodeOfConduct,
    /// `ServerResourcePackConfigurationTask`.
    ResourcePack,
    /// Plugins keep the client in configuration (Paper's configuration tasks).
    Plugins,
    /// `JoinWorldTask`: the client's `finish_configuration`.
    Join,
}

/// `ServerboundResourcePackPacket.Action.isTerminal`.
fn is_terminal(action: ResourcePackAction) -> bool {
    !matches!(
        action,
        ResourcePackAction::Accepted | ResourcePackAction::Downloaded
    )
}

/// The kick of a client that sends too much.
fn exceeded_rate() -> End {
    kick(Component::translatable(
        "disconnect.exceeded_packet_rate",
        vec![],
    ))
}

fn kick(reason: Component) -> End {
    End::Kick(Box::new(reason))
}

/// `DISCONNECT_UNEXPECTED_QUERY`: the answer to a cookie request the server never sent.
pub fn unexpected_query() -> End {
    kick(Component::translatable(
        "multiplayer.disconnect.unexpected_query_response",
        vec![],
    ))
}

/// The end for login packet `packet` arriving where another was expected: a cookie answer
/// kicks like Vanilla's `handleCookieResponse`, anything else is a protocol error.
fn unexpected_login(packet: &ServerboundLogin, what: &'static str) -> End {
    if matches!(packet, ServerboundLogin::CookieResponse(_)) {
        unexpected_query()
    } else {
        Error::Invalid(what).into()
    }
}

/// Random bytes from the OS.
pub fn rand_bytes<const N: usize>() -> [u8; N] {
    use rsa::rand_core::Rng;
    let mut b = [0u8; N];
    rsa::rand_core::UnwrapErr(hybrid_platform::random::SystemRng::default()).fill_bytes(&mut b);
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_protocol::tap::{Interceptor, Mask, Stage};
    use std::sync::Mutex;

    /// Records the protocol of the handshakes it sees and replaces them when asked to.
    #[derive(Default)]
    struct Listener {
        seen: Mutex<Vec<i32>>,
        replace: bool,
    }

    impl Interceptor for Listener {
        fn broadcast(&self, _: State, _: i32, _: &[u8]) -> Verdict<Vec<u8>> {
            Verdict::Pass
        }

        fn clientbound(&self, _: Peer, _: State, _: i32, _: &[u8]) -> Verdict<Vec<u8>> {
            Verdict::Pass
        }

        fn serverbound(&self, _: Peer, _: State, _: i32, body: &[u8]) -> Verdict<Vec<u8>> {
            if let (Ok(mut seen), Some(p)) = (self.seen.lock(), handshake_protocol(body)) {
                seen.push(p);
            }
            if self.replace {
                let mut b = body.to_vec();
                b.push(0);
                Verdict::Replace(b)
            } else {
                Verdict::Pass
            }
        }
    }

    fn tapped(listener: &Arc<Listener>) -> PacketTap {
        let tap = PacketTap::new();
        let interceptor: Arc<dyn Interceptor> = listener.clone();
        tap.install(interceptor);
        let mut mask = Mask::default();
        mask.set_all(Stage::Serverbound, State::Handshake);
        tap.store(&mask);
        tap
    }

    fn handshake(protocol: i32) -> Vec<u8> {
        let mut b = vec![0];
        hybrid_protocol::codec::write_varint(&mut b, protocol);
        b.extend_from_slice(&[
            9, b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't', 0x63, 0xdd, 2,
        ]);
        b
    }

    #[test]
    fn listeners_see_translated_clients_with_the_servers_version() {
        let native = hybrid_protocol::PROTOCOL_VERSION;
        let accepted = hybrid_multiversion::Accepted::all();
        let Some(old) = accepted.versions().first().map(|v| v.protocol) else {
            return;
        };
        let listener = Arc::new(Listener::default());
        let tap = tapped(&listener);
        let peer = Peer::default();
        assert_eq!(
            tap_in(&tap, peer, State::Handshake, &handshake(old), &accepted),
            Verdict::Pass
        );
        // A version the server does not translate reaches them as it is.
        assert_eq!(
            tap_in(&tap, peer, State::Handshake, &handshake(5), &accepted),
            Verdict::Pass
        );
        assert_eq!(
            listener.seen.lock().map(|s| s.clone()).ok(),
            Some(vec![native, 5])
        );

        // A handshake they replace keeps the client's version.
        let replacing = Arc::new(Listener {
            replace: true,
            ..Listener::default()
        });
        let tap = tapped(&replacing);
        let mut expected = handshake(old);
        expected.push(0);
        assert_eq!(
            tap_in(&tap, peer, State::Handshake, &handshake(old), &accepted),
            Verdict::Replace(expected)
        );
    }
}
