//! Tunnel client (#673): makes the server reachable through a relay without port forwarding.
//!
//! The server connects outward to the relay over TLS 1.3 and proves its Ed25519 key (kept in
//! `tunnel.key` in the server folder); the relay names the address players join. For every
//! player the relay asks for a stream: the server opens a plain TCP connection to the relay,
//! reads the PROXY protocol v2 header with the player's address and hands the connection to
//! the network like an accepted one. The relay signs the header with a key of the TLS connection
//! (see `signed`); a relay from before that is trusted because the server opened the connection
//! itself. The protocol is described in the relay's `PROTOCOL.md`.
//!
//! The relay host may stand for several relays (#679): the server probes them, connects to the
//! best one with room and fails over to the next (see `select`).
//!
//! A public relay may ask for a captcha once before a new tunnel: it refuses with a link to its
//! captcha page that carries this server's random ticket. The owner opens it (the console and
//! `/hybrid tunnel` show it), and the server, retrying every few seconds with the same
//! ticket, is let in once it is solved. The relay then hands out a pass bound to the key and
//! renews it while the tunnel is online; it is kept in `tunnel.pass`, so restarts and short
//! drops reconnect without another captcha. A browser page may solve the ticket before the
//! start and hand it over in `HYBRID_TUNNEL_TICKET`.
//!
//! The relay may ask the tunnel to move (after a long session, or when its traffic budget runs
//! low): the server opens a new connection to the best relay that takes it (the same relay when
//! it is the only one), keeps the old one open, transfers the players of the old one to the
//! address they joined (the server thread does it, see [`Tunnel::handoff`]) and closes the old
//! connection once they left. When no other relay takes it, the old connection stays.

mod select;
mod signed;

use hybrid_platform::time::{Duration, Instant};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ring::signature::{Ed25519KeyPair, KeyPair};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, watch};
use tokio_rustls::rustls;
use tokio_rustls::rustls::client::danger::{
    HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier,
};
use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName, UnixTime};

use crate::StreamAcceptor;
use signed::{ALPN_SIGNED, StreamKey};

/// The file of the key pair in the server folder.
pub const KEY_FILE: &str = "tunnel.key";
/// The file of the relay's latest pass in the server folder.
pub const PASS_FILE: &str = "tunnel.pass";
/// Environment variable with a captcha ticket a browser page solved before the start.
pub const TICKET_ENV: &str = "HYBRID_TUNNEL_TICKET";
/// Wait between attempts while the relay waits for its captcha.
const CAPTCHA_RETRY: Duration = Duration::from_secs(5);
const ALPN: &[u8] = b"soulshale-relay/1";
/// The control protocol of relays without [`MoveAsk`].
const VERSION: u16 = 1;
/// The control protocol with the relay's Move message, tried first.
const VERSION_MOVE: u16 = 2;
/// The relay asks to move: the session reached its longest time.
const MOVE_SESSION: u8 = 1;
/// A handed-off connection stays open at least this long (players still logging in through
/// it are transferred once they joined), and at most this long.
const HANDOFF_MIN: Duration = Duration::from_secs(5);
const HANDOFF_MAX: Duration = Duration::from_secs(90);
const STREAM_MAGIC: &[u8; 8] = b"SSRSTRM1";
const MAX_FRAME: usize = 1024;
const EXPORTER_LABEL: &[u8] = b"EXPORTER-soulshale-relay-auth";
const AUTH_CONTEXT: &[u8] = b"soulshale-relay auth v1\0";
const PROXY_SIGNATURE: &[u8; 12] = b"\r\n\r\n\0\r\nQUIT\n";
/// Connecting, the TLS handshake, the authentication and opening a stream each get this.
const STEP_TIMEOUT: Duration = Duration::from_secs(10);
/// Player streams being opened at once at most: more open requests of the relay are dropped
/// (each holds a socket for up to [`STEP_TIMEOUT`]), so a relay cannot use up the server's
/// descriptors.
const MAX_OPENING: usize = 256;
/// Keep-alive interval; the connection is given up after three without a frame.
const KEEPALIVE: Duration = Duration::from_secs(15);
/// Longest wait between attempts.
const MAX_BACKOFF_SECS: u64 = 300;
/// An attempt that stayed online this long starts the backoff over.
const STABLE: Duration = Duration::from_secs(60);

/// What the tunnel connects with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TunnelSettings {
    /// The relay's tunnel port, `host:port`.
    pub relay: String,
    /// Requested own name (empty = the relay's default for the key).
    pub name: String,
    /// SHA-256 fingerprint of a self-signed relay certificate (hex; empty = web PKI).
    pub fingerprint: String,
    /// Id of the one relay to use when the relay host stands for several (empty = the best).
    pub pin: String,
    /// The server folder (`tunnel.key`).
    pub dir: PathBuf,
    /// Server software and version, told to the relay.
    pub software: String,
}

/// Where the tunnel stands.
#[derive(Debug, Clone)]
pub enum TunnelState {
    /// Connecting to the relay.
    Connecting {
        /// Attempt since the last stable connection.
        attempt: u32,
    },
    /// Online: players join `address`.
    Online {
        /// Tunnel name.
        name: String,
        /// The address players join.
        address: String,
        /// Players the relay lets through at once.
        max_players: u32,
        /// Since when.
        since: Instant,
        /// The relay it is connected to (id or address, and the time to it).
        relay: String,
    },
    /// Waiting before the next attempt.
    Retrying {
        /// Why the last attempt failed or ended.
        error: String,
        /// When the next attempt starts.
        at: Instant,
    },
    /// The relay wants a captcha solved once: the owner opens `link` in a browser; the server
    /// keeps trying and connects by itself afterwards.
    Captcha {
        /// The relay's captcha page for this server (empty when the relay named none).
        link: String,
        /// The relay's message.
        message: String,
    },
    /// Stopped: the relay refused in a way only the operator can change (name taken or not
    /// allowed, banned, another protocol version, the same key elsewhere).
    Refused {
        /// The relay's refusal code.
        code: u8,
        /// The relay's message.
        message: String,
    },
}

/// Hears the states a tunnel enters ([`Tunnel::start_observed`]).
pub type StateObserver = Arc<dyn Fn(&TunnelState) + Send + Sync>;

/// A running tunnel; stops when dropped.
#[derive(Debug)]
pub struct Tunnel {
    settings: TunnelSettings,
    state: Arc<Mutex<TunnelState>>,
    joins: Arc<AtomicU64>,
    stop: watch::Sender<bool>,
    handoff: Arc<Mutex<Option<Handoff>>>,
    acceptor: StreamAcceptor,
}

/// The relay asked the connection `conn` to move.
#[derive(Debug, Clone)]
struct MoveAsk {
    conn: u32,
    /// The relay it is connected to (its id; empty when unknown).
    relay: String,
    reason: u8,
}

/// Players of the connection `from` move to the new one.
#[derive(Debug)]
struct Handoff {
    from: u32,
    since: Instant,
    /// Players of `from` still on the server (counted by the server thread).
    left: Option<usize>,
    /// Players the server transferred.
    sent: std::collections::HashSet<u128>,
}

impl Tunnel {
    /// Loads (or creates) the key and starts connecting on the network's runtime.
    pub fn start(acceptor: &StreamAcceptor, settings: TunnelSettings) -> Result<Self, String> {
        Self::start_observed(acceptor, settings, None)
    }

    /// [`Tunnel::start`] that tells `observer` every state the tunnel enters, on the network
    /// runtime's threads as it happens (an embedder's status display).
    pub fn start_observed(
        acceptor: &StreamAcceptor,
        settings: TunnelSettings,
        observer: Option<StateObserver>,
    ) -> Result<Self, String> {
        let key = Arc::new(load_or_create_key(&settings.dir)?);
        let state = Arc::new(Mutex::new(TunnelState::Connecting { attempt: 0 }));
        let joins = Arc::new(AtomicU64::new(0));
        let (stop, stopped) = watch::channel(false);
        let ticket = hybrid_platform::env::var(TICKET_ENV)
            .ok()
            .filter(|t| t.len() == 32 && t.bytes().all(|b| b.is_ascii_hexdigit()));
        let pass = load_pass(&settings.dir, &settings.relay, unix_now());
        let handoff = Arc::new(Mutex::new(None));
        let (ask, asks) = mpsc::channel(4);
        let task = Task {
            acceptor: acceptor.clone(),
            settings: settings.clone(),
            key,
            state: Arc::clone(&state),
            joins: Arc::clone(&joins),
            opening: Arc::new(Semaphore::new(MAX_OPENING)),
            previous: Mutex::new(String::new()),
            version: AtomicU16::new(VERSION_MOVE),
            conns: AtomicU32::new(0),
            ask,
            handoff: Arc::clone(&handoff),
            observer,
            captcha: Mutex::new(Captcha {
                // A pass or a ticket from the page: this relay asks for captchas.
                known: pass.is_some() || ticket.is_some(),
                pass: pass.unwrap_or_default(),
                ticket: ticket.unwrap_or_else(|| hex(&crate::rand_bytes::<16>())),
                shown: String::new(),
            }),
            passes: Arc::default(),
        };
        acceptor
            .runtime()
            .spawn(async move { task.run(stopped, asks).await });
        Ok(Self {
            settings,
            state,
            joins,
            stop,
            handoff,
            acceptor: acceptor.clone(),
        })
    }

    /// While the tunnel moves to another relay: the relay connection whose players the server
    /// transfers now ([`crate::ClientDetails::tunnel`]), each once, to the address they joined
    /// (they come back through the new connection), then tells [`Tunnel::players_left`].
    pub fn handoff(&self) -> Option<u32> {
        lock(&self.handoff).as_ref().map(|h| h.from)
    }

    /// Whether the server transfers `player` (from `ip`) of the connection `from` now: true
    /// once per player, and then its transfer through the tunnel is let in, also without
    /// `accepts-transfers`.
    pub fn transfer(&self, from: u32, player: u128, ip: Option<std::net::IpAddr>) -> bool {
        let first = lock(&self.handoff)
            .as_mut()
            .filter(|h| h.from == from)
            .is_some_and(|h| h.sent.insert(player));
        if let Some(ip) = ip.filter(|_| first) {
            self.acceptor.expect_transfer(ip);
        }
        first
    }

    /// Players of the connection `from` still on the server: the old connection closes once
    /// none is left.
    pub fn players_left(&self, from: u32, left: usize) {
        if let Some(h) = lock(&self.handoff).as_mut().filter(|h| h.from == from) {
            h.left = Some(left);
        }
    }

    /// What the tunnel was started with.
    pub fn settings(&self) -> &TunnelSettings {
        &self.settings
    }

    /// Where it stands.
    pub fn state(&self) -> TunnelState {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Player connections (joins and pings) that came through the tunnel.
    pub fn streams(&self) -> u64 {
        self.joins.load(Ordering::Relaxed)
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.stop.send_replace(true);
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Reads the key pair from the server folder, or creates it (readable by the owner only).
fn load_or_create_key(dir: &Path) -> Result<Ed25519KeyPair, String> {
    let path = dir.join(KEY_FILE);
    let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    match hybrid_platform::fs::read(&path) {
        Ok(bytes) => {
            return Ed25519KeyPair::from_pkcs8_maybe_unchecked(&bytes)
                .map_err(|e| fail(&format!("not a tunnel key ({e}); delete it for a new one")));
        }
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(fail(&e)),
        Err(_) => {}
    }
    let pkcs8 =
        Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).map_err(|e| fail(&e))?;
    let mut options = hybrid_platform::fs::OpenOptions::new();
    hybrid_platform::fs::owner_only(options.write(true).create_new(true));
    let mut file = options.open(&path).map_err(|e| fail(&e))?;
    std::io::Write::write_all(&mut file, pkcs8.as_ref()).map_err(|e| fail(&e))?;
    file.sync_all().map_err(|e| fail(&e))?;
    log::info!("Created the tunnel key {}", path.display());
    Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).map_err(|e| fail(&e))
}

/// Now as Unix seconds.
fn unix_now() -> u64 {
    hybrid_platform::time::wall()
        .duration_since(hybrid_platform::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(
        String::with_capacity(bytes.len().saturating_mul(2)),
        |mut s, b| {
            let _ = std::fmt::Write::write_fmt(&mut s, format_args!("{b:02x}"));
            s
        },
    )
}

/// The stored pass for `relay` when it is still valid at `now`.
fn load_pass(dir: &Path, relay: &str, now: u64) -> Option<String> {
    let text = hybrid_platform::fs::read_to_string(dir.join(PASS_FILE)).ok()?;
    let mut lines = text.lines();
    let (for_relay, pass, expires) = (lines.next()?, lines.next()?, lines.next()?);
    let expires: u64 = expires.trim().parse().ok()?;
    (for_relay == relay && now < expires && !pass.is_empty() && pass.len() <= 255)
        .then(|| pass.to_owned())
}

/// Keeps the relay's newest pass (owner only): relay, pass, expiry.
fn store_pass(dir: &Path, relay: &str, pass: &str, expires: u64) -> std::io::Result<()> {
    let path = dir.join(PASS_FILE);
    let tmp = dir.join(format!("{PASS_FILE}.tmp"));
    let mut options = hybrid_platform::fs::OpenOptions::new();
    hybrid_platform::fs::owner_only(options.write(true).create(true).truncate(true));
    let mut file = options.open(&tmp)?;
    std::io::Write::write_all(
        &mut file,
        format!("{relay}\n{pass}\n{expires}\n").as_bytes(),
    )?;
    file.sync_all()?;
    drop(file);
    hybrid_platform::fs::rename(&tmp, &path)
}

/// The passes on their way to [`PASS_FILE`]: only the newest one waits.
#[derive(Debug, Default)]
struct Passes(Mutex<PassQueue>);

#[derive(Debug, Default)]
struct PassQueue {
    /// Pass and expiry offered last.
    newest: Option<(String, u64)>,
    /// The newest one is not written yet.
    waiting: bool,
    /// A writer runs.
    writing: bool,
}

impl Passes {
    /// Takes a pass to write; whether the caller has to start a writer ([`Passes::write`]).
    fn offer(&self, pass: String, expires: u64) -> bool {
        let mut q = lock(&self.0);
        let new = Some((pass, expires));
        if q.newest == new {
            return false;
        }
        q.newest = new;
        q.waiting = true;
        !std::mem::replace(&mut q.writing, true)
    }

    /// Writes with `store` until nothing waits.
    fn write(&self, mut store: impl FnMut(&str, u64)) {
        loop {
            let next = {
                let mut q = lock(&self.0);
                if !std::mem::take(&mut q.waiting) {
                    q.writing = false;
                    return;
                }
                q.newest.clone()
            };
            if let Some((pass, expires)) = next {
                store(&pass, expires);
            }
        }
    }
}

/// The link in a captcha refusal: the first word that is an http(s) URL.
fn captcha_link(message: &str) -> String {
    message
        .split_whitespace()
        .find(|w| w.starts_with("https://") || w.starts_with("http://"))
        .map(|w| w.trim_end_matches(['.', ',', ')']).to_owned())
        .unwrap_or_default()
}

/// What the server shows a relay with a captcha.
#[derive(Debug)]
struct Captcha {
    /// The relay may ask for a captcha: the Hello carries pass and ticket.
    known: bool,
    /// The relay's newest pass (empty = none).
    pass: String,
    /// This server's ticket for the captcha page.
    ticket: String,
    /// The link logged last (each link is logged once).
    shown: String,
}

/// How a session ended.
enum End {
    /// Worth another attempt after at least this long.
    Retry(String, Duration),
    /// This relay cannot take the tunnel now: try the next one at once, and when none can, wait
    /// at least this long.
    Next(String, Duration),
    /// The relay wants a captcha solved first (its message with the link).
    Captcha(String),
    /// Only the operator can change it (with the relay's code).
    Stop(u8, String),
}

impl End {
    fn text(&self) -> &str {
        match self {
            Self::Retry(t, _) | Self::Next(t, _) | Self::Captcha(t) | Self::Stop(_, t) => t,
        }
    }
}

/// A session (or the connection handing its players over) in progress.
type SessionFuture<'a> = std::pin::Pin<Box<dyn std::future::Future<Output = End> + Send + 'a>>;

/// Waits for the connection handing its players over to end (never without one).
async fn ended(old: &mut Option<SessionFuture<'_>>) {
    match old {
        Some(f) => {
            f.await;
        }
        None => std::future::pending().await,
    }
}

/// What a refusal code means: another relay, retry after how long, or stop.
fn refusal(code: u8, message: String) -> End {
    let minute = Duration::from_secs(60);
    match code {
        // Full.
        6 => End::Next(message, minute),
        // Too many new keys or tunnels from this address.
        7 => End::Next(message, Duration::from_secs(MAX_BACKOFF_SECS)),
        // Closed by the relay's operator (also when the name changed).
        8 => End::Retry(message, minute),
        // The relay shuts down.
        9 => End::Next(message, Duration::ZERO),
        // The name registry or the name check cannot be reached.
        12 => End::Next(message, Duration::from_secs(30)),
        // A captcha first.
        13 => End::Captcha(message),
        _ => End::Stop(code, message),
    }
}

struct Task {
    acceptor: StreamAcceptor,
    settings: TunnelSettings,
    key: Arc<Ed25519KeyPair>,
    state: Arc<Mutex<TunnelState>>,
    joins: Arc<AtomicU64>,
    /// Player streams being opened ([`MAX_OPENING`]).
    opening: Arc<Semaphore>,
    /// Id of the relay used last.
    previous: Mutex<String>,
    /// The control protocol version of the hello ([`VERSION`] after a relay refused the newer,
    /// until the next attempt).
    version: AtomicU16,
    /// The last relay connection that came online (streams carry it, see
    /// [`crate::ClientDetails::tunnel`]).
    conns: AtomicU32,
    /// The online connection's relay asks it to move.
    ask: mpsc::Sender<MoveAsk>,
    /// The move in progress ([`Tunnel::handoff`]).
    handoff: Arc<Mutex<Option<Handoff>>>,
    /// Pass and ticket for relays with a captcha.
    captcha: Mutex<Captcha>,
    /// Writes of [`PASS_FILE`].
    passes: Arc<Passes>,
    /// Hears every state change ([`Tunnel::start_observed`]).
    observer: Option<StateObserver>,
}

impl Task {
    fn state(&self) -> TunnelState {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set(&self, state: TunnelState) {
        if let Some(observer) = &self.observer {
            observer(&state);
        }
        *self.state.lock().unwrap_or_else(PoisonError::into_inner) = state;
    }

    async fn run(&self, mut stop: watch::Receiver<bool>, mut asks: mpsc::Receiver<MoveAsk>) {
        let mut attempt: u32 = 0;
        // The connection handing its players over to the current one, until it closes.
        let mut old: Option<SessionFuture<'_>> = None;
        loop {
            // While the relay waits for its captcha, the link stays on show.
            if !matches!(self.state(), TunnelState::Captcha { .. }) {
                self.set(TunnelState::Connecting { attempt });
            }
            let started = hybrid_platform::time::now();
            let mut current: SessionFuture<'_> = Box::pin(self.session(None));
            // The move the current session makes (until the old connection closed).
            let mut moving: Option<MoveAsk> = None;
            let end = loop {
                tokio::select! {
                    end = &mut current => {
                        let failed = moving
                            .take()
                            .filter(|m| self.conns.load(Ordering::Relaxed) == m.conn);
                        match (failed, old.take()) {
                            // No relay took the moving tunnel: the old connection serves on.
                            (Some(_), Some(o)) => {
                                log::warn!("Tunnel: cannot move ({}); it stays on its relay", end.text());
                                current = o;
                            }
                            (_, o) => {
                                old = o;
                                break end;
                            }
                        }
                    }
                    Some(ask) = asks.recv(), if old.is_none() => {
                        if ask.conn == self.conns.load(Ordering::Relaxed) {
                            let next: SessionFuture<'_> = Box::pin(self.session(Some(ask.clone())));
                            old = Some(std::mem::replace(&mut current, next));
                            moving = Some(ask);
                        }
                    }
                    () = ended(&mut old) => {
                        old = None;
                        moving = None;
                        *lock(&self.handoff) = None;
                    }
                    _ = stop.changed() => return,
                }
            };
            let (error, min_wait) = match end {
                End::Retry(error, min_wait) | End::Next(error, min_wait) => (error, min_wait),
                End::Captcha(message) => {
                    if !self.await_captcha(message) {
                        // The relay is new to the server: at once again, with the ticket.
                        continue;
                    }
                    tokio::select! {
                        () = tokio::time::sleep(CAPTCHA_RETRY) => {}
                        _ = stop.changed() => return,
                    }
                    continue;
                }
                End::Stop(code, message) => {
                    log::warn!("Tunnel stopped: {message}");
                    self.set(TunnelState::Refused { code, message });
                    return;
                }
            };
            if started.elapsed() >= STABLE {
                attempt = 0;
            }
            let wait = backoff(attempt).max(min_wait);
            attempt = attempt.saturating_add(1);
            log::warn!(
                "Tunnel to {}: {error}; trying again in {} s",
                self.settings.relay,
                wait.as_secs()
            );
            self.set(TunnelState::Retrying {
                error,
                at: hybrid_platform::time::now()
                    .checked_add(wait)
                    .unwrap_or_else(hybrid_platform::time::now),
            });
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                _ = stop.changed() => return,
            }
        }
    }

    /// Shows the captcha link (logged once per link); the next attempts carry the ticket.
    /// False when the attempt carried no ticket yet (nothing to show then).
    fn await_captcha(&self, message: String) -> bool {
        let link = captcha_link(&message);
        let new = {
            let mut captcha = self.captcha.lock().unwrap_or_else(PoisonError::into_inner);
            if !captcha.known {
                captcha.known = true;
                return false;
            }
            captcha.pass.clear();
            let new = captcha.shown != link;
            captcha.shown.clone_from(&link);
            new
        };
        if new {
            log::warn!("Tunnel: {message}");
        }
        self.set(TunnelState::Captcha { link, message });
        true
    }

    /// Keeps a pass the relay sent. The file is written on a blocking thread, one write at a
    /// time and only for a pass that is not the stored one.
    fn keep_pass(&self, pass: String, expires: u64) {
        {
            let mut captcha = self.captcha.lock().unwrap_or_else(PoisonError::into_inner);
            captcha.known = true;
            captcha.pass.clone_from(&pass);
        }
        if self.passes.offer(pass, expires) {
            let (passes, settings) = (Arc::clone(&self.passes), self.settings.clone());
            tokio::task::spawn_blocking(move || {
                passes.write(|pass, expires| {
                    if let Err(e) = store_pass(&settings.dir, &settings.relay, pass, expires) {
                        log::warn!("Tunnel: cannot keep the relay's pass in {PASS_FILE}: {e}");
                    }
                });
            });
        }
    }

    /// One connection to the best relay that takes it, from connecting to its end. `moving`:
    /// the relay asked the online connection to move (this one takes its players over).
    async fn session(&self, moving: Option<MoveAsk>) -> End {
        let (relay, pin) = (&self.settings.relay, &self.settings.pin);
        let previous = lock(&self.previous).clone();
        let found = match &moving {
            None => select::candidates(relay, pin, &previous).await,
            // For the session's length the same relay may renew it; for the traffic, not.
            Some(m) if m.reason == MOVE_SESSION => select::for_move(relay, pin, "").await,
            Some(m) => select::for_move(relay, pin, &m.relay).await,
        };
        let list = match found {
            Ok(list) => list,
            Err(e) => return End::Retry(e, Duration::ZERO),
        };
        let config = match client_config(&self.settings.fingerprint) {
            Ok(c) => Arc::new(c),
            Err(e) => return End::Stop(0, e),
        };
        let mut failure = End::Retry(
            format!("{} has no relay", self.settings.relay),
            Duration::ZERO,
        );
        if moving.is_some() && list.is_empty() {
            return End::Next("no other relay takes it".into(), Duration::ZERO);
        }
        for candidate in list {
            // The newer protocol first, every time: a relay that refused it may have been
            // updated since (else the tunnel could never move again until a restart).
            self.version.store(VERSION_MOVE, Ordering::Relaxed);
            let mut end = self.attempt(&candidate, &config, moving.as_ref()).await;
            if self.version.load(Ordering::Relaxed) == VERSION && matches!(end, End::Next(..)) {
                // A relay before the Move message refused the newer hello: at once the older.
                end = self.attempt(&candidate, &config, moving.as_ref()).await;
            }
            match end {
                End::Next(error, wait) => {
                    log::info!("Tunnel: relay {}: {error}", candidate.label());
                    failure = End::Retry(error, wait);
                }
                end => return end,
            }
        }
        failure
    }

    /// One relay: connect, authenticate, then serve until the connection ends.
    async fn attempt(
        &self,
        relay: &select::Candidate,
        config: &Arc<rustls::ClientConfig>,
        moving: Option<&MoveAsk>,
    ) -> End {
        let next = |e: String| End::Next(e, Duration::ZERO);
        let addr = relay.addr;
        // A bad name (from a probe answer) fails this relay only, never the whole tunnel.
        let Ok(server_name) = ServerName::try_from(relay.tls_name.clone()) else {
            return next(format!("{} is not a host name", relay.tls_name));
        };
        let connected = tokio::time::timeout(STEP_TIMEOUT, async {
            let socket = hybrid_platform::net::connect(addr).await?;
            let _ = socket.set_nodelay(true);
            tokio_rustls::TlsConnector::from(Arc::clone(config))
                .connect(server_name, socket)
                .await
        })
        .await;
        let mut tls = match connected {
            Ok(Ok(tls)) => tls,
            Ok(Err(e)) => return next(format!("cannot connect to {addr}: {e}")),
            Err(_) => return next(format!("cannot connect to {addr}: timed out")),
        };
        let mut exporter = [0u8; 32];
        if tls
            .get_ref()
            .1
            .export_keying_material(&mut exporter, EXPORTER_LABEL, None)
            .is_err()
        {
            return next("TLS keying material unavailable".into());
        }
        let Ok(stream_key) = StreamKey::of(tls.get_ref().1) else {
            return next("TLS keying material unavailable".into());
        };
        let ready = tokio::time::timeout(STEP_TIMEOUT, self.handshake(&mut tls, &exporter)).await;
        let (name, address, max_players) = match ready {
            Ok(Ok(Ok(ready))) => ready,
            // A relay before the Move message: the older hello.
            Ok(Ok(Err(End::Stop(1, e)))) if self.version.load(Ordering::Relaxed) > VERSION => {
                self.version.store(VERSION, Ordering::Relaxed);
                return next(e);
            }
            Ok(Ok(Err(end))) => return end,
            Ok(Err(e)) => return next(format!("connection to the relay lost: {e}")),
            Err(_) => return next("the relay did not answer".into()),
        };
        log::info!(
            "Tunnel online via {}: players join {address} (up to {max_players} at once)",
            relay.label()
        );
        relay
            .id
            .clone_into(&mut self.previous.lock().unwrap_or_else(PoisonError::into_inner));
        let conn = self.conns.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        if let Some(m) = moving {
            log::info!("Tunnel moved: transferring the players of the old relay connection");
            *lock(&self.handoff) = Some(Handoff {
                from: m.conn,
                since: hybrid_platform::time::now(),
                left: None,
                sent: std::collections::HashSet::new(),
            });
        }
        self.set(TunnelState::Online {
            name,
            address,
            max_players,
            since: hybrid_platform::time::now(),
            relay: relay.label(),
        });
        self.online(tls, addr, conn, stream_key.map(Arc::new)).await
    }

    /// Ends once the players of the connection `conn` moved to a new one (or the handoff
    /// took too long).
    async fn handed_off(&self, conn: u32) {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if let Some(h) = lock(&self.handoff).as_ref().filter(|h| h.from == conn) {
                let took = h.since.elapsed();
                if took >= HANDOFF_MAX || (took >= HANDOFF_MIN && h.left == Some(0)) {
                    log::info!(
                        "Tunnel: closing the old relay connection ({} players left on it)",
                        h.left.unwrap_or(0)
                    );
                    return;
                }
            }
        }
    }

    /// Hello, challenge, signature: the tunnel's name, address and player limit, or the end.
    async fn handshake<S>(
        &self,
        tls: &mut S,
        exporter: &[u8; 32],
    ) -> std::io::Result<Result<(String, String, u32), End>>
    where
        S: AsyncRead + tokio::io::AsyncWrite + Unpin,
    {
        let mut hello = Vec::with_capacity(128);
        hello.extend_from_slice(&self.version.load(Ordering::Relaxed).to_be_bytes());
        hello.extend_from_slice(self.key.public_key().as_ref());
        put_str(&mut hello, &self.settings.name);
        put_str(&mut hello, &self.settings.software);
        {
            // Only for relays known to ask: older relays take no more fields.
            let captcha = self.captcha.lock().unwrap_or_else(PoisonError::into_inner);
            if captcha.known {
                put_str(&mut hello, &captcha.pass);
                put_str(&mut hello, &captcha.ticket);
            }
        }
        tls.write_all(&frame(1, &hello)?).await?;
        let mut buf = Vec::with_capacity(64);
        read_frame(tls, &mut buf).await?;
        let mut r = Reader(&buf);
        let nonce = match r.u8() {
            Some(0x81) => r.bytes(32).ok_or_else(invalid)?,
            Some(0x83) => return Ok(Err(refused(&mut r))),
            _ => return Err(invalid()),
        };
        let message = [AUTH_CONTEXT, nonce, exporter.as_slice()].concat();
        let signature = self.key.sign(&message);
        tls.write_all(&frame(2, signature.as_ref())?).await?;
        read_frame(tls, &mut buf).await?;
        let mut r = Reader(&buf);
        match r.u8() {
            Some(0x82) => {
                let name = r.str().ok_or_else(invalid)?;
                let address = r.str().ok_or_else(invalid)?;
                let max = r
                    .bytes(4)
                    .and_then(|b| b.try_into().ok())
                    .ok_or_else(invalid)?;
                Ok(Ok((name, address, u32::from_be_bytes(max))))
            }
            Some(0x83) => Ok(Err(refused(&mut r))),
            _ => Err(invalid()),
        }
    }

    /// The online tunnel: keep-alives and streams, until the relay closes it.
    async fn online<S>(
        &self,
        tls: S,
        relay: SocketAddr,
        conn: u32,
        stream_key: Option<Arc<StreamKey>>,
    ) -> End
    where
        S: AsyncRead + tokio::io::AsyncWrite + Unpin,
    {
        let (mut read, mut write) = tokio::io::split(tls);
        let (tx, mut rx) = mpsc::channel::<Vec<u8>>(16);
        let reader = async {
            let mut buf = Vec::with_capacity(64);
            loop {
                let got = tokio::time::timeout(
                    KEEPALIVE.saturating_mul(3),
                    read_frame(&mut read, &mut buf),
                )
                .await;
                match got {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => {
                        return End::Retry(
                            format!("connection to the relay lost: {e}"),
                            Duration::ZERO,
                        );
                    }
                    Err(_) => {
                        return End::Retry("the relay stopped answering".into(), Duration::ZERO);
                    }
                }
                let mut r = Reader(&buf);
                match r.u8() {
                    Some(0x84) => {
                        let Some(token) = r.bytes(16).and_then(|t| <[u8; 16]>::try_from(t).ok())
                        else {
                            return End::Retry("bad message from the relay".into(), Duration::ZERO);
                        };
                        let Some(permit) = opening_permit(&self.opening) else {
                            log::debug!("Tunnel: {MAX_OPENING} streams opening, one dropped");
                            continue;
                        };
                        self.joins.fetch_add(1, Ordering::Relaxed);
                        let acceptor = self.acceptor.clone();
                        let key = stream_key.clone();
                        tokio::spawn(async move {
                            match open_stream(relay, token, key.as_deref()).await {
                                Ok((socket, player)) => {
                                    acceptor.accept_tunnel(socket, player, conn);
                                }
                                Err(e) => log::debug!("Tunnel stream failed: {e}"),
                            }
                            drop(permit);
                        });
                    }
                    Some(0x85) => {
                        let mut pong = Vec::with_capacity(8);
                        pong.extend_from_slice(r.bytes(8).unwrap_or_default());
                        if let Ok(f) = frame(4, &pong)
                            && tx.try_send(f).is_err()
                        {
                            return End::Retry(
                                "the relay connection is stuck".into(),
                                Duration::ZERO,
                            );
                        }
                    }
                    Some(0x86) => {}
                    Some(0x87) => {
                        let pass = r.str().filter(|p| !p.is_empty());
                        let expires = r
                            .bytes(8)
                            .and_then(|b| <[u8; 8]>::try_from(b).ok())
                            .map(u64::from_be_bytes);
                        if let (Some(pass), Some(expires)) = (pass, expires) {
                            self.keep_pass(pass, expires);
                        }
                    }
                    Some(0x88) => {
                        let reason = r.u8().unwrap_or(0);
                        let _seconds = r.bytes(4);
                        let text = r.str().unwrap_or_default();
                        log::info!("Tunnel: the relay asks it to move: {text}");
                        let relay = lock(&self.previous).clone();
                        let _ = self.ask.try_send(MoveAsk {
                            conn,
                            relay,
                            reason,
                        });
                    }
                    Some(0x83) => return refused(&mut r),
                    _ => return End::Retry("bad message from the relay".into(), Duration::ZERO),
                }
            }
        };
        let writer = async {
            let mut tick = tokio::time::interval(KEEPALIVE);
            let mut n: u64 = 0;
            loop {
                let msg = tokio::select! {
                    m = rx.recv() => m,
                    _ = tick.tick() => {
                        n = n.wrapping_add(1);
                        frame(3, &n.to_be_bytes()).ok()
                    }
                };
                let Some(msg) = msg else { continue };
                let sent =
                    tokio::time::timeout(KEEPALIVE.saturating_mul(2), write.write_all(&msg)).await;
                if !matches!(sent, Ok(Ok(()))) {
                    return End::Retry("connection to the relay lost".into(), Duration::ZERO);
                }
            }
        };
        tokio::select! {
            end = reader => end,
            end = writer => end,
            () = self.handed_off(conn) => {
                End::Retry("its players moved to another relay connection".into(), Duration::ZERO)
            }
        }
    }
}

/// Wait before attempt `attempt`: 1, 2, 4, ... seconds up to five minutes, with a little
/// jitter so many servers do not come back at once.
fn backoff(attempt: u32) -> Duration {
    let secs = 1u64
        .checked_shl(attempt.min(9))
        .unwrap_or(MAX_BACKOFF_SECS)
        .min(MAX_BACKOFF_SECS);
    let [random] = crate::rand_bytes::<1>();
    let jitter = u64::from(random % 4);
    Duration::from_secs(secs.saturating_add(jitter))
}

fn invalid() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        "bad message from the relay",
    )
}

fn refused(r: &mut Reader<'_>) -> End {
    let code = r.u8().unwrap_or(0);
    let message = r.str().unwrap_or_default();
    refusal(code, message)
}

/// A place for one more player stream being opened, if fewer than [`MAX_OPENING`] are.
fn opening_permit(opening: &Arc<Semaphore>) -> Option<OwnedSemaphorePermit> {
    Arc::clone(opening).try_acquire_owned().ok()
}

/// Opens the stream of `token`; returns it with the player's address. With the connection's
/// `key` only a header the relay signed for this stream counts.
async fn open_stream(
    relay: SocketAddr,
    token: [u8; 16],
    key: Option<&StreamKey>,
) -> std::io::Result<(hybrid_platform::net::TcpStream, SocketAddr)> {
    tokio::time::timeout(STEP_TIMEOUT, async {
        let mut s = hybrid_platform::net::connect(relay).await?;
        let _ = s.set_nodelay(true);
        let mut greeting = [0u8; 24];
        let (magic, rest) = greeting.split_at_mut(8);
        magic.copy_from_slice(STREAM_MAGIC);
        rest.copy_from_slice(&token);
        s.write_all(&greeting).await?;
        let mut head = [0u8; 16];
        s.read_exact(&mut head).await?;
        let [.., hi, lo] = head;
        let len = usize::from(u16::from_be_bytes([hi, lo]));
        if len > 216 {
            return Err(invalid());
        }
        let mut body = vec![0u8; len];
        s.read_exact(&mut body).await?;
        if key.is_some_and(|k| !k.verify(&token, &head, &body)) {
            return Err(invalid());
        }
        let player = proxy_source(&head, &body).ok_or_else(invalid)?;
        Ok((s, player))
    })
    .await
    .map_err(|_| std::io::Error::from(std::io::ErrorKind::TimedOut))?
}

/// The source address of a PROXY protocol v2 header (`head` = its first 16 bytes).
fn proxy_source(head: &[u8; 16], body: &[u8]) -> Option<SocketAddr> {
    let (signature, rest) = head.split_first_chunk::<12>()?;
    if signature != PROXY_SIGNATURE || rest.first() != Some(&0x21) {
        return None;
    }
    let port = |at: usize| {
        let b = body.get(at..at.checked_add(2)?)?;
        Some(u16::from_be_bytes(b.try_into().ok()?))
    };
    match rest.get(1)? {
        0x11 => {
            let ip: [u8; 4] = body.get(..4)?.try_into().ok()?;
            Some(SocketAddr::from((ip, port(8)?)))
        }
        0x21 => {
            let ip: [u8; 16] = body.get(..16)?.try_into().ok()?;
            let ip = std::net::Ipv6Addr::from(ip);
            let ip = ip
                .to_ipv4_mapped()
                .map_or(std::net::IpAddr::V6(ip), std::net::IpAddr::V4);
            Some(SocketAddr::new(ip, port(32)?))
        }
        _ => None,
    }
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    let mut end = s.len().min(255);
    while !s.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    let s = s.get(..end).unwrap_or_default();
    out.push(u8::try_from(s.len()).unwrap_or(0));
    out.extend_from_slice(s.as_bytes());
}

/// A control frame: length, type, payload.
fn frame(kind: u8, payload: &[u8]) -> std::io::Result<Vec<u8>> {
    let len = payload
        .len()
        .checked_add(1)
        .and_then(|n| u16::try_from(n).ok())
        .ok_or_else(invalid)?;
    let mut out = Vec::with_capacity(usize::from(len).saturating_add(2));
    out.extend_from_slice(&len.to_be_bytes());
    out.push(kind);
    out.extend_from_slice(payload);
    Ok(out)
}

async fn read_frame<R: AsyncRead + Unpin>(r: &mut R, buf: &mut Vec<u8>) -> std::io::Result<()> {
    let mut len = [0u8; 2];
    r.read_exact(&mut len).await?;
    let len = usize::from(u16::from_be_bytes(len));
    if len == 0 || len > MAX_FRAME {
        return Err(invalid());
    }
    buf.resize(len, 0);
    r.read_exact(buf).await?;
    Ok(())
}

/// Reads fields of a frame.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        self.bytes(1)?.first().copied()
    }

    fn str(&mut self) -> Option<String> {
        let n = usize::from(self.u8()?);
        String::from_utf8(self.bytes(n)?.to_vec()).ok()
    }
}

/// Checks the relay's certificate against a pinned SHA-256 fingerprint.
#[derive(Debug)]
struct Pinned {
    fingerprint: String,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let digest = ring::digest::digest(&ring::digest::SHA256, end_entity.as_ref());
        let hex = digest
            .as_ref()
            .iter()
            .fold(String::with_capacity(64), |mut s, b| {
                let _ = std::fmt::Write::write_fmt(&mut s, format_args!("{b:02x}"));
                s
            });
        if hex == self.fingerprint {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General(
                "the relay's certificate does not match tunnel.relay-fingerprint".into(),
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("TLS 1.2 is not used".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

#[allow(
    deprecated,
    reason = "newer rustls deprecates the ring provider for lacking post-quantum key exchange; \
              the control connection carries no player data"
)]
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// TLS 1.3 with the tunnel's ALPN (with signed streams, and the one of relays before them); the
/// web PKI, or a pinned fingerprint.
fn client_config(fingerprint: &str) -> Result<rustls::ClientConfig, String> {
    let provider = provider();
    let builder = rustls::ClientConfig::builder_with_provider(Arc::clone(&provider))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| e.to_string())?;
    let fingerprint = fingerprint.trim().replace(':', "").to_ascii_lowercase();
    let mut config = if fingerprint.is_empty() {
        let roots =
            rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        builder.with_root_certificates(roots).with_no_client_auth()
    } else {
        if fingerprint.len() != 64 || !fingerprint.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("tunnel.relay-fingerprint must be 64 hex digits (SHA-256)".into());
        }
        builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Pinned {
                fingerprint,
                provider,
            }))
            .with_no_client_auth()
    };
    config.alpn_protocols = vec![ALPN_SIGNED.to_vec(), ALPN.to_vec()];
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_opens_are_bounded() {
        let opening = Arc::new(Semaphore::new(MAX_OPENING));
        let held: Vec<_> = (0..MAX_OPENING)
            .map_while(|_| opening_permit(&opening))
            .collect();
        assert_eq!(held.len(), MAX_OPENING);
        assert!(opening_permit(&opening).is_none());
        drop(held);
        assert!(opening_permit(&opening).is_some());
    }

    #[test]
    fn proxy_headers() {
        let mut v4 = [0u8; 16];
        v4[..12].copy_from_slice(PROXY_SIGNATURE);
        v4[12] = 0x21;
        v4[13] = 0x11;
        v4[15] = 12;
        let body = [203, 0, 113, 7, 198, 51, 100, 1, 0xc7, 0x38, 0x63, 0xdd];
        assert_eq!(
            proxy_source(&v4, &body),
            Some("203.0.113.7:51000".parse().unwrap())
        );
        let mut v6 = v4;
        v6[13] = 0x21;
        let mut body6 = [0u8; 36];
        body6[..16].copy_from_slice(
            &"2001:db8::7"
                .parse::<std::net::Ipv6Addr>()
                .unwrap()
                .octets(),
        );
        body6[32..34].copy_from_slice(&51000u16.to_be_bytes());
        assert_eq!(
            proxy_source(&v6, &body6),
            Some("[2001:db8::7]:51000".parse().unwrap())
        );
        let mut bad = v4;
        bad[0] = b'G';
        assert_eq!(proxy_source(&bad, &body), None);
        assert_eq!(proxy_source(&v4, &body[..4]), None);
    }

    #[test]
    fn frames_and_names() {
        assert_eq!(frame(3, &[1, 2]).unwrap(), [0, 3, 3, 1, 2]);
        assert_eq!(
            select::host_of("tunnel.example.org:25580"),
            "tunnel.example.org"
        );
        let mut out = Vec::new();
        put_str(&mut out, &"ä".repeat(200));
        let (len, text) = out.split_first().unwrap();
        assert_eq!(usize::from(*len), text.len());
        assert!(std::str::from_utf8(text).is_ok());
        assert!(matches!(refusal(4, "taken".into()), End::Stop(4, _)));
        assert!(matches!(refusal(11, "names off".into()), End::Stop(11, _)));
        assert!(matches!(refusal(6, "full".into()), End::Next(..)));
        assert!(matches!(refusal(12, "registry".into()), End::Next(..)));
        assert!(matches!(refusal(13, "captcha".into()), End::Captcha(_)));
        assert_eq!(
            captcha_link(
                "Confirm: open https://relay.example.org:25581/captcha?t=ab12 in a browser."
            ),
            "https://relay.example.org:25581/captcha?t=ab12"
        );
        assert_eq!(captcha_link("update the server."), "");
        assert!(backoff(0) < Duration::from_secs(5));
        assert!(backoff(30) <= Duration::from_secs(MAX_BACKOFF_SECS + 3));
        assert!(client_config("zz").is_err());
        assert!(client_config("").is_ok());
    }

    #[test]
    fn the_pass_is_kept_per_relay_until_it_expires() {
        let dir = std::env::temp_dir().join(format!("hybrid-tunnel-pass-{}", std::process::id()));
        hybrid_platform::fs::create_dir_all(&dir).unwrap();
        assert_eq!(load_pass(&dir, "relay:25580", 10), None);
        store_pass(&dir, "relay:25580", "00aa", 100).unwrap();
        assert_eq!(load_pass(&dir, "relay:25580", 99).as_deref(), Some("00aa"));
        assert_eq!(load_pass(&dir, "relay:25580", 100), None);
        assert_eq!(load_pass(&dir, "other:25580", 10), None);
        store_pass(&dir, "relay:25580", "00bb", 200).unwrap();
        assert_eq!(load_pass(&dir, "relay:25580", 150).as_deref(), Some("00bb"));
        hybrid_platform::fs::remove_dir_all(&dir).unwrap();
    }

    /// A pass sent again is not written again, and of several that come during a write only the
    /// newest one is.
    #[test]
    fn a_pass_is_written_once() {
        let passes = Passes::default();
        assert!(passes.offer("a".into(), 1));
        assert!(!passes.offer("b".into(), 1), "the writer takes it");
        let mut written = Vec::new();
        passes.write(|pass, expires| {
            if written.is_empty() {
                assert!(!passes.offer("c".into(), 2));
                assert!(!passes.offer("d".into(), 3));
            }
            written.push((pass.to_owned(), expires));
        });
        assert_eq!(written, [("b".to_owned(), 1), ("d".to_owned(), 3)]);
        assert!(!passes.offer("d".into(), 3), "written already");
        assert!(passes.offer("d".into(), 4), "a new expiry");
    }

    #[test]
    fn the_key_is_created_once() {
        let dir = std::env::temp_dir().join(format!("hybrid-tunnel-key-{}", std::process::id()));
        hybrid_platform::fs::create_dir_all(&dir).unwrap();
        let a = load_or_create_key(&dir).unwrap();
        let b = load_or_create_key(&dir).unwrap();
        assert_eq!(a.public_key().as_ref(), b.public_key().as_ref());
        hybrid_platform::fs::remove_dir_all(&dir).unwrap();
    }
}
