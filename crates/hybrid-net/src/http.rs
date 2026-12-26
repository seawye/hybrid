//! HTTP connections of the game port that plugins answer (`hybrid.network` 1.5), as Paper
//! plugins do with a Netty handler on the server channel (a resource pack server).
//!
//! [`HttpPlugins`] is shared by the plugin host and the network: the host sets whether any
//! handler is there ([`HttpPlugins::set_wanted`], only when one comes or goes) and installs
//! where requests go ([`HttpPlugins::install`]); the network owns the connections (socket, head
//! and write buffers, timeouts) in its table by connection number. Without a handler (and
//! without Bedrock's `NetherNet` on the port) the game port does not look at a connection's
//! first bytes at all.
//!
//! A connection that starts with `GET `, `HEAD` or `POST` has its head read (at most
//! [`MAX_HEAD`] bytes within the handshake timeout, else 431 or closed) while it still counts
//! as a pending Java connection. The head goes to the handlers in turn; the first that takes it
//! owns the connection: it leaves the Java connections' limits and counts in a pool of its own
//! until it is closed ([`MAX_TAKEN`] in total, [`MAX_TAKEN_PER_IP`] per address), so HTTP
//! clients never take the place of players. A connection no handler takes goes to `NetherNet`
//! with what was read, or is closed.

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::limits::{ConnectionLimits, IpNet, Via};
use crate::{ConnectionGuard, ConnectionLimiter, Shared};

/// Bytes of a request head at most.
pub const MAX_HEAD: usize = 8192;
/// Bytes a connection buffers for writing at most.
pub const MAX_BUFFERED: usize = 4 << 20;
/// How long a taken connection may go without reading or writing.
pub const IDLE: Duration = Duration::from_secs(30);
/// Taken connections per address group ([`crate::ip_key`]) at once, fewer once more than half
/// of [`MAX_TAKEN`] are open; loopback and the trusted proxies are not limited.
pub const MAX_TAKEN_PER_IP: u32 = 8;
/// Taken connections at once. When they are all open, a newcomer takes the place of the oldest
/// connection of the address group that holds the most.
pub const MAX_TAKEN: usize = 512;
/// Bytes a client has to take within [`IDLE`] while an answer waits for it.
const MIN_WINDOW_BYTES: usize = 16 * 1024;

/// The answer to a head over [`MAX_HEAD`].
const TOO_LONG: &[u8] =
    b"HTTP/1.1 431 Request Header Fields Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
/// No plugin: no one asked or took the connection.
const NOBODY: u32 = u32::MAX;

/// Who took a connection: the plugin (its host-local number) and its handler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HttpTaker {
    /// The plugin; its connections close when it is unloaded.
    pub plugin: u32,
    /// The handler that gets the connection's events.
    pub handler: u64,
}

/// An event of a taken connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpEvent {
    /// Bytes the client sent.
    Data,
    /// The write buffer has room again after a write was refused.
    Writable,
    /// The connection is closed; its last event.
    Closed,
}

/// Where the network offers HTTP requests: the plugins' handlers. Calls run on network
/// threads that may block (other connections go on meanwhile).
pub trait HttpHandlers: Send + Sync {
    /// Offers a request with its head to the handlers in turn; the first that took it. `ask`
    /// runs before each handler with its plugin ([`HttpPlugins`] then takes its writes).
    fn request(
        &self,
        connection: u64,
        address: SocketAddr,
        head: &[u8],
        ask: &mut dyn FnMut(u32),
    ) -> Option<HttpTaker>;
    /// Passes an event of a taken connection to the handler that took it.
    fn event(
        &self,
        taker: HttpTaker,
        event: HttpEvent,
        connection: u64,
        address: SocketAddr,
        data: &[u8],
    );
}

/// Why a write or close was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpError {
    /// No such connection of the plugin, or it is closed or closing.
    NotFound,
    /// The write buffer is full; [`HttpEvent::Writable`] follows.
    Limit,
    /// More than [`MAX_BUFFERED`] bytes at once.
    TooLong,
}

/// What waits to be written to a connection.
#[derive(Default)]
struct Out {
    queue: VecDeque<Vec<u8>>,
    /// Bytes queued and not yet written to the socket.
    buffered: usize,
    /// A write was refused: [`HttpEvent::Writable`] follows once half the buffer is free.
    full: bool,
    /// Close once the queue is written.
    closing: bool,
    /// Its plugin is gone: close at once, without events.
    dropped: bool,
}

/// One HTTP connection in the table.
struct HttpConn {
    /// The plugin that took the connection; [`NOBODY`] while it is offered.
    owner: AtomicU32,
    /// The plugin asked about it in the running offer; [`NOBODY`] outside one.
    asked: AtomicU32,
    out: Mutex<Out>,
    wake: tokio::sync::Notify,
}

impl HttpConn {
    fn new() -> Self {
        Self {
            owner: AtomicU32::new(NOBODY),
            asked: AtomicU32::new(NOBODY),
            out: Mutex::default(),
            wake: tokio::sync::Notify::new(),
        }
    }

    fn out(&self) -> std::sync::MutexGuard<'_, Out> {
        self.out.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn belongs_to(&self, plugin: u32) -> bool {
        plugin != NOBODY
            && (self.owner.load(Ordering::Acquire) == plugin
                || self.asked.load(Ordering::Acquire) == plugin)
    }

    /// The offer goes to `plugin` next: what the plugin asked before wrote is dropped.
    fn ask(&self, plugin: u32) {
        self.asked.store(plugin, Ordering::Release);
        let mut out = self.out();
        let dropped = out.dropped;
        *out = Out {
            dropped,
            ..Out::default()
        };
    }

    /// `n` bytes went to the socket; whether the buffer has room again after a refusal.
    fn wrote(&self, n: usize) -> bool {
        let mut out = self.out();
        out.buffered = out.buffered.saturating_sub(n);
        if out.full && out.buffered <= MAX_BUFFERED / 2 {
            out.full = false;
            return true;
        }
        false
    }
}

/// The plugins' HTTP connections of the game port.
pub struct HttpPlugins {
    wanted: AtomicBool,
    handlers: OnceLock<Arc<dyn HttpHandlers>>,
    conns: RwLock<HashMap<u64, Arc<HttpConn>>>,
    /// The places of taken connections (a taken one stays "pending" there, so it can be
    /// evicted).
    taken: Arc<ConnectionLimiter>,
}

impl Default for HttpPlugins {
    fn default() -> Self {
        Self::with_room(MAX_TAKEN)
    }
}

impl std::fmt::Debug for HttpPlugins {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpPlugins")
            .field("wanted", &self.wanted.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl HttpPlugins {
    /// Room for `max` taken connections.
    fn with_room(max: usize) -> Self {
        let taken = ConnectionLimiter::with_limits(ConnectionLimits {
            max_pending: max,
            ..ConnectionLimits::new(usize::MAX, MAX_TAKEN_PER_IP)
        });
        let plugins = Self {
            wanted: AtomicBool::default(),
            handlers: OnceLock::new(),
            conns: RwLock::default(),
            taken,
        };
        plugins.trust(&[]);
        plugins
    }

    /// Exempts `networks` (proxies, NAT gateways) and loopback from [`MAX_TAKEN_PER_IP`].
    pub(crate) fn trust(&self, networks: &[IpNet]) {
        let loopback = ["127.0.0.0/8", "::1"].into_iter().filter_map(IpNet::parse);
        self.taken
            .set_trusted_networks(loopback.chain(networks.iter().copied()).collect());
    }

    /// Sets where requests go; once.
    pub fn install(&self, handlers: Arc<dyn HttpHandlers>) {
        let _ = self.handlers.set(handlers);
    }

    /// Whether the game port looks for HTTP requests (a handler is there). Each new connection
    /// reads it once.
    pub fn set_wanted(&self, wanted: bool) {
        self.wanted.store(wanted, Ordering::Release);
    }

    /// Whether a new connection is looked at.
    pub(crate) fn wanted(&self) -> bool {
        self.wanted.load(Ordering::Acquire) && self.handlers.get().is_some()
    }

    fn conn(&self, connection: u64, plugin: u32) -> Result<Arc<HttpConn>, HttpError> {
        self.conns
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&connection)
            .filter(|c| c.belongs_to(plugin))
            .cloned()
            .ok_or(HttpError::NotFound)
    }

    /// Queues `data` for a connection `plugin` took or is asked about.
    pub fn write(&self, plugin: u32, connection: u64, data: &[u8]) -> Result<(), HttpError> {
        if data.len() > MAX_BUFFERED {
            return Err(HttpError::TooLong);
        }
        let conn = self.conn(connection, plugin)?;
        let mut out = conn.out();
        if out.closing || out.dropped {
            return Err(HttpError::NotFound);
        }
        if out.buffered.saturating_add(data.len()) > MAX_BUFFERED {
            out.full = true;
            return Err(HttpError::Limit);
        }
        if !data.is_empty() {
            out.buffered = out.buffered.saturating_add(data.len());
            out.queue.push_back(data.to_vec());
            drop(out);
            conn.wake.notify_one();
        }
        Ok(())
    }

    /// Closes a connection `plugin` took once what it wrote is sent.
    pub fn close(&self, plugin: u32, connection: u64) -> Result<(), HttpError> {
        let conn = self.conn(connection, plugin)?;
        let mut out = conn.out();
        if out.closing || out.dropped {
            return Err(HttpError::NotFound);
        }
        out.closing = true;
        drop(out);
        conn.wake.notify_one();
        Ok(())
    }

    /// Closes every connection of `plugin` at once, without further events.
    pub fn drop_plugin(&self, plugin: u32) {
        let conns: Vec<Arc<HttpConn>> = self
            .conns
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .filter(|c| c.belongs_to(plugin))
            .cloned()
            .collect();
        for conn in conns {
            conn.out().dropped = true;
            conn.wake.notify_one();
        }
    }

    /// Open connections in the table (tests).
    #[cfg(test)]
    fn open(&self) -> usize {
        self.conns
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}

/// Runs a plugin call off the I/O worker's core: the runtime moves the worker's other tasks
/// to another thread while it blocks.
fn off_worker<R>(f: impl FnOnce() -> R) -> R {
    match tokio::runtime::Handle::try_current() {
        Ok(h) if h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => {
            tokio::task::block_in_place(f)
        }
        _ => f(),
    }
}

/// A request head as it was read.
enum Head {
    /// What was read and where the head ends (after its empty line).
    Complete(Vec<u8>, usize),
    /// Longer than [`MAX_HEAD`].
    TooLong,
}

/// Reads a request head; `None` when the client closes first.
async fn read_head(socket: &mut hybrid_platform::net::TcpStream) -> Option<Head> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 2048];
    loop {
        let n = socket.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        let from = buf.len().saturating_sub(3);
        buf.extend_from_slice(chunk.get(..n).unwrap_or_default());
        let tail = buf.get(from..).unwrap_or_default();
        if let Some(i) = tail.windows(4).position(|w| w == b"\r\n\r\n") {
            let end = from.saturating_add(i).saturating_add(4);
            return Some(if end > MAX_HEAD {
                Head::TooLong
            } else {
                Head::Complete(buf, end)
            });
        }
        if buf.len() >= MAX_HEAD {
            return Some(Head::TooLong);
        }
    }
}

/// A connection no plugin takes: `NetherNet` gets it with what was read when it shares the
/// port, else it is closed (as Minecraft's decoder closes it).
pub(crate) fn decline(
    shared: &Shared,
    socket: hybrid_platform::net::TcpStream,
    addr: SocketAddr,
    read: Vec<u8>,
    guard: ConnectionGuard,
) {
    // `NetherNet` keeps its own limits; the Java slot is free again.
    drop(guard);
    if let Some(http) = &shared.config.http
        && let Ok(socket) = socket.into_std()
    {
        let _ = http.try_send((socket, addr, read));
    }
}

/// Serves a connection that started with an HTTP request while handlers are there.
pub(crate) async fn serve(
    shared: Arc<Shared>,
    mut socket: hybrid_platform::net::TcpStream,
    (addr, via): (SocketAddr, Via),
    guard: ConnectionGuard,
    plugins: Arc<HttpPlugins>,
    timeout: Duration,
) {
    let Some(handlers) = plugins.handlers.get().cloned() else {
        decline(&shared, socket, addr, Vec::new(), guard);
        return;
    };
    let head = tokio::select! {
        head = tokio::time::timeout(timeout, read_head(&mut socket)) => head,
        () = guard.evicted() => return,
    };
    let (read, end) = match head {
        Ok(Some(Head::Complete(read, end))) => (read, end),
        Ok(Some(Head::TooLong)) => {
            let _ = socket.write_all(TOO_LONG).await;
            return;
        }
        _ => return,
    };
    let Some(slot) = plugins.taken.admit_via(addr.ip(), via) else {
        decline(&shared, socket, addr, read, guard);
        return;
    };
    let connection = shared.config.tap.next_connection();
    let conn = Arc::new(HttpConn::new());
    plugins
        .conns
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(connection, Arc::clone(&conn));
    let head = read.get(..end).unwrap_or_default();
    let taker = off_worker(|| handlers.request(connection, addr, head, &mut |p| conn.ask(p)));
    let Some(taker) = taker else {
        plugins.remove(connection);
        conn.ask(NOBODY);
        drop(slot);
        decline(&shared, socket, addr, read, guard);
        return;
    };
    conn.owner.store(taker.plugin, Ordering::Release);
    conn.asked.store(NOBODY, Ordering::Release);
    // Taken: it counts against the taken connections, the Java slot is free again.
    drop(guard);
    let deliver = |event: HttpEvent, data: &[u8]| {
        off_worker(|| handlers.event(taker, event, connection, addr, data));
    };
    let rest = read.get(end..).unwrap_or_default();
    let dropped = tokio::select! {
        dropped = run(&conn, socket, rest, IDLE, &deliver) => dropped,
        () = slot.evicted() => false,
    };
    plugins.remove(connection);
    if !dropped {
        deliver(HttpEvent::Closed, &[]);
    }
    drop(slot);
}

impl HttpPlugins {
    fn remove(&self, connection: u64) {
        let conn = self
            .conns
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&connection);
        if let Some(conn) = conn {
            conn.out().closing = true;
        }
    }
}

/// When a taken connection that reads and writes nothing from now on is closed.
fn idle_deadline(idle: Duration) -> tokio::time::Instant {
    let now = tokio::time::Instant::now();
    now.checked_add(idle).unwrap_or(now)
}

/// Moves a taken connection's bytes until it closes; whether its plugin was dropped (then no
/// event follows). `rest` came after the head and is the first [`HttpEvent::Data`]; `idle` is
/// [`IDLE`].
async fn run(
    conn: &HttpConn,
    socket: hybrid_platform::net::TcpStream,
    rest: &[u8],
    idle: Duration,
    deliver: &(dyn Fn(HttpEvent, &[u8]) + Sync),
) -> bool {
    if !rest.is_empty() {
        deliver(HttpEvent::Data, rest);
    }
    let (mut read, mut write) = socket.into_split();
    let mut input = vec![0u8; 16 * 1024];
    let mut chunk: Vec<u8> = Vec::new();
    let mut sent = 0;
    let mut deadline = idle_deadline(idle);
    // The client has to take `MIN_WINDOW_BYTES` until then while bytes wait for it.
    let mut pace: Option<(tokio::time::Instant, usize)> = None;
    loop {
        let close = {
            let mut out = conn.out();
            if out.dropped {
                return true;
            }
            if sent >= chunk.len() {
                sent = 0;
                chunk = out.queue.pop_front().unwrap_or_default();
            }
            chunk.is_empty() && out.closing
        };
        if close {
            let _ = write.shutdown().await;
            return false;
        }
        let writing = sent < chunk.len();
        let slow = match (writing, &mut pace) {
            (false, _) => {
                pace = None;
                idle_deadline(idle)
            }
            (true, Some((until, taken))) if *taken < MIN_WINDOW_BYTES => *until,
            (true, _) => {
                let until = idle_deadline(idle);
                pace = Some((until, 0));
                until
            }
        };
        tokio::select! {
            () = conn.wake.notified() => {}
            written = write.write(chunk.get(sent..).unwrap_or_default()), if writing => {
                match written {
                    Ok(n) if n > 0 => {
                        sent = sent.saturating_add(n);
                        if let Some((_, taken)) = &mut pace {
                            *taken = taken.saturating_add(n);
                        }
                        deadline = idle_deadline(idle);
                        if conn.wrote(n) {
                            deliver(HttpEvent::Writable, &[]);
                        }
                    }
                    _ => return false,
                }
            }
            got = read.read(&mut input) => {
                match got {
                    Ok(n) if n > 0 => {
                        deadline = idle_deadline(idle);
                        deliver(HttpEvent::Data, input.get(..n).unwrap_or_default());
                    }
                    // The client closed (Netty's channel goes inactive) or failed.
                    _ => return false,
                }
            }
            () = tokio::time::sleep_until(deadline.min(slow)) => return false,
        }
    }
}

#[cfg(test)]
mod tests;
