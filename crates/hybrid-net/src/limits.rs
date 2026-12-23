//! Connection limits (SEC-18) and per-connection rate limiting (SEC-16).

use crate::config::RateLimit;
use hybrid_platform::time::{Duration, Instant};
use hybrid_protocol::Bucket;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

/// Limits of a [`ConnectionLimiter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionLimits {
    /// Open connections in total.
    pub max_total: usize,
    /// Connections not yet playing, in total (at most `max_total`), so connections that never
    /// finish their login cannot take every slot.
    pub max_pending: usize,
    /// Connections not yet playing per address group ([`ip_key`]).
    pub max_pending_per_ip: u32,
    /// New connections per address group within `throttle_window`; 0 turns the throttle off.
    /// Loopback addresses are not throttled.
    pub max_new_per_ip: u32,
    /// Window of `max_new_per_ip`.
    pub throttle_window: Duration,
}

impl ConnectionLimits {
    /// `max_total` connections, of them `max_pending_per_ip` pending per address group; no
    /// separate pending cap and no throttle.
    pub fn new(max_total: usize, max_pending_per_ip: u32) -> Self {
        Self {
            max_total,
            max_pending: max_total,
            max_pending_per_ip,
            max_new_per_ip: 0,
            throttle_window: Duration::from_secs(10),
        }
    }
}

/// Address groups tracked by the connection throttle per generation.
const THROTTLE_TRACKED: usize = 16_384;
/// Addresses exempt from the per-address limits at most ([`ConnectionLimiter::trust`]).
const MAX_TRUSTED: usize = 16;
/// Pending connections an IPv6 /48 may hold, as a multiple of the per-group (/64) limit: one
/// site usually holds a whole /48, so its /64s do not count as unrelated clients.
const WIDE_FACTOR: u32 = 4;
/// A pending connection younger than this is never evicted for a newcomer, so a slow but
/// honest login is not cut off.
const MIN_EVICT_AGE: Duration = Duration::from_secs(2);
/// Connections waiting for room in the pending pool, as a multiple of `max_pending`.
const WAITING_FACTOR: usize = 1;

/// A network of addresses: one address or a CIDR block such as `10.0.0.0/8`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IpNet {
    addr: IpAddr,
    prefix: u8,
}

impl IpNet {
    /// Parses `"192.0.2.7"`, `"192.0.2.0/24"`, `"2001:db8::/48"`.
    pub fn parse(text: &str) -> Option<Self> {
        let (addr, prefix) = match text.trim().split_once('/') {
            Some((a, p)) => (a.parse::<IpAddr>().ok()?, Some(p.parse::<u8>().ok()?)),
            None => (text.trim().parse::<IpAddr>().ok()?, None),
        };
        let addr = canonical(addr);
        let max = if addr.is_ipv4() { 32 } else { 128 };
        let prefix = prefix.unwrap_or(max);
        (prefix <= max).then_some(Self { addr, prefix })
    }

    /// Whether `ip` is in the network.
    pub fn contains(&self, ip: IpAddr) -> bool {
        match (self.addr, canonical(ip)) {
            (IpAddr::V4(net), IpAddr::V4(ip)) => {
                let mask = u32::MAX
                    .checked_shl(32u32.saturating_sub(u32::from(self.prefix)))
                    .unwrap_or(0);
                u32::from(net) & mask == u32::from(ip) & mask
            }
            (IpAddr::V6(net), IpAddr::V6(ip)) => {
                let mask = u128::MAX
                    .checked_shl(128u32.saturating_sub(u32::from(self.prefix)))
                    .unwrap_or(0);
                u128::from(net) & mask == u128::from(ip) & mask
            }
            _ => false,
        }
    }
}

/// An IPv4-mapped IPv6 address as IPv4, every other address as it is.
fn canonical(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        IpAddr::V4(_) => ip,
    }
}

/// The IPv6 /48 of an address, `None` for IPv4.
fn wide_key(ip: IpAddr) -> Option<IpAddr> {
    match canonical(ip) {
        IpAddr::V6(v6) => {
            let [a, b, c, ..] = v6.segments();
            Some(IpAddr::V6(Ipv6Addr::new(a, b, c, 0, 0, 0, 0, 0)))
        }
        IpAddr::V4(_) => None,
    }
}

/// A pending connection as the limiter sees it: it can be told to give up its place
/// ([`ConnectionGuard::evicted`]).
#[derive(Debug)]
struct Pending {
    key: IpAddr,
    wide: Option<IpAddr>,
    since: Instant,
    /// The pending counts were given back (joined, dropped or evicted); set under the lock.
    released: AtomicBool,
    via: Via,
    evict: tokio::sync::Notify,
}

/// How a connection's address is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Via {
    /// The address is the socket's peer.
    #[default]
    Socket,
    /// The relay of the tunnel named the address: it counts for the limits, but never as
    /// loopback or as a trusted proxy.
    Tunnel,
}

#[derive(Debug)]
struct LimiterState {
    total: usize,
    pending: usize,
    per_ip: HashMap<IpAddr, u32>,
    /// Pending connections per IPv6 /48.
    per_wide: HashMap<IpAddr, u32>,
    /// The pending connections, oldest first (released ones are pruned now and then).
    queue: Vec<Weak<Pending>>,
    /// Connections per address group in the current throttle window: (window start, count).
    recent: AddressMap<(Instant, u32)>,
    /// Address groups proven to be a trusted proxy.
    trusted: Vec<IpAddr>,
    /// Networks configured as trusted (proxies, NAT gateways).
    configured: Vec<IpNet>,
    /// Connections waiting for room in the pending pool, oldest first
    /// ([`Admission::Wait`]).
    waiting: std::collections::VecDeque<Waiter>,
}

/// A connection waiting for room in the pending pool: it gets its guard through `grant`.
#[derive(Debug)]
struct Waiter {
    ip: IpAddr,
    via: Via,
    grant: tokio::sync::oneshot::Sender<ConnectionGuard>,
}

/// What [`ConnectionLimiter::admit_or_wait`] decided for a new connection.
#[derive(Debug)]
pub enum Admission {
    /// Admitted at once.
    Admitted(ConnectionGuard),
    /// The pending pool has no room for the connection's address group right now: the guard
    /// comes once a pending connection joins or ends. Dropping the receiver gives up the wait.
    Wait(tokio::sync::oneshot::Receiver<ConnectionGuard>),
    /// Over a limit that waiting does not help (total, throttle, too many waiting).
    Refused,
}

impl LimiterState {
    fn is_trusted(&self, ip: IpAddr, via: Via) -> bool {
        via == Via::Socket
            && (self.trusted.contains(&ip_key(ip))
                || self.configured.iter().any(|n| n.contains(ip)))
    }

    /// Whether the per-address limits leave room for one more pending connection of `ip`
    /// (the pool's own cap is checked apart).
    fn has_room(&self, limits: &ConnectionLimits, ip: IpAddr, trusted: bool) -> bool {
        if trusted {
            return true;
        }
        let allowed = allowance(limits.max_pending_per_ip, self.pending, limits.max_pending);
        if self.per_ip.get(&ip_key(ip)).copied().unwrap_or(0) >= allowed {
            return false;
        }
        wide_key(ip).is_none_or(|w| {
            self.per_wide.get(&w).copied().unwrap_or(0) < allowed.saturating_mul(WIDE_FACTOR)
        })
    }

    /// Whether the throttle lets one more new connection of `ip` in; `count` counts it.
    /// `exempt`: a trusted or a loopback address.
    fn throttle(
        &mut self,
        limits: &ConnectionLimits,
        ip: IpAddr,
        exempt: bool,
        now: Instant,
        count: bool,
    ) -> bool {
        if limits.max_new_per_ip == 0 || exempt {
            return true;
        }
        let window = limits.throttle_window;
        let (since, n) = self.recent.entry(ip, now, || (now, 0));
        if now.saturating_duration_since(*since) >= window {
            *since = now;
            *n = 0;
        }
        if *n >= limits.max_new_per_ip {
            return false;
        }
        if count {
            *n = n.saturating_add(1);
        }
        true
    }

    /// Whether one more connection of address group `key` may wait for room: as many as
    /// the pool holds in total, and per address group as many as it may hold pending.
    fn may_wait(&mut self, limits: &ConnectionLimits, key: IpAddr, trusted: bool) -> bool {
        self.waiting.retain(|w| !w.grant.is_closed());
        if self.waiting.len() >= limits.max_pending.saturating_mul(WAITING_FACTOR) {
            return false;
        }
        let own = self.waiting.iter().filter(|w| ip_key(w.ip) == key).count();
        trusted || own < usize::try_from(limits.max_pending_per_ip).unwrap_or(usize::MAX)
    }

    /// Gives back the pending counts of `p` once.
    fn release(&mut self, p: &Pending) {
        if p.released.swap(true, Ordering::Relaxed) {
            return;
        }
        self.pending = self.pending.saturating_sub(1);
        decrement(&mut self.per_ip, p.key);
        if let Some(wide) = p.wide {
            decrement(&mut self.per_wide, wide);
        }
    }

    /// Makes room for a connection of address group `key` in a full pool: evicts the oldest
    /// pending connection of the group that holds the most, if that group holds more than
    /// `key`'s and the connection is older than [`MIN_EVICT_AGE`]. Address groups that stall
    /// many connections lose them to clients that hold few.
    fn evict_for(&mut self, key: IpAddr, now: Instant) -> bool {
        let own = self.per_ip.get(&key).copied().unwrap_or(0);
        let mut victim: Option<(u32, Arc<Pending>)> = None;
        for p in self.queue.iter().filter_map(Weak::upgrade) {
            if p.released.load(Ordering::Relaxed)
                || now.saturating_duration_since(p.since) < MIN_EVICT_AGE
                || (p.via == Via::Socket && self.trusted.contains(&p.key))
            {
                continue;
            }
            let held = self.per_ip.get(&p.key).copied().unwrap_or(0);
            if held > own && victim.as_ref().is_none_or(|(most, _)| held > *most) {
                victim = Some((held, p));
            }
        }
        let Some((_, p)) = victim else {
            return false;
        };
        self.release(&p);
        p.evict.notify_one();
        true
    }
}

fn decrement(map: &mut HashMap<IpAddr, u32>, key: IpAddr) {
    if let Some(c) = map.get_mut(&key) {
        *c = c.saturating_sub(1);
        if *c == 0 {
            map.remove(&key);
        }
    }
}

/// The pending connections an address group may hold while `pending` of `max_pending` are
/// taken: the full `per_ip` up to half the pool, then less and less down to one, so a few
/// address groups cannot fill the pool.
fn allowance(per_ip: u32, pending: usize, max_pending: usize) -> u32 {
    let half = max_pending / 2;
    if pending <= half || half == 0 {
        return per_ip;
    }
    let free = max_pending.saturating_sub(pending);
    let scaled = u64::from(per_ip)
        .saturating_mul(u64::try_from(free).unwrap_or(u64::MAX))
        .checked_div(u64::try_from(half).unwrap_or(1))
        .unwrap_or(0);
    u32::try_from(scaled)
        .unwrap_or(per_ip)
        .clamp(1, per_ip.max(1))
}

/// Counts open connections in total and pending (not yet playing) connections in total and
/// per IP, and throttles new connections per IP.
#[derive(Debug)]
pub struct ConnectionLimiter {
    limits: ConnectionLimits,
    state: Mutex<LimiterState>,
}

impl ConnectionLimiter {
    /// A limiter of `max_total` connections and `max_per_ip` pending connections per IP.
    pub fn new(max_total: usize, max_per_ip: u32) -> Arc<Self> {
        Self::with_limits(ConnectionLimits::new(max_total, max_per_ip))
    }

    /// A limiter with all limits.
    pub fn with_limits(limits: ConnectionLimits) -> Arc<Self> {
        Arc::new(Self {
            limits,
            state: Mutex::new(LimiterState {
                total: 0,
                pending: 0,
                per_ip: HashMap::new(),
                per_wide: HashMap::new(),
                queue: Vec::new(),
                recent: AddressMap::new(limits.throttle_window, THROTTLE_TRACKED),
                trusted: Vec::new(),
                configured: Vec::new(),
                waiting: std::collections::VecDeque::new(),
            }),
        })
    }

    /// Networks whose addresses are exempt from the per-address limits and the throttle
    /// (proxies, NAT gateways): every client behind them shares their address.
    pub fn set_trusted_networks(&self, networks: Vec<IpNet>) {
        if let Ok(mut g) = self.state.lock() {
            g.configured = networks;
        }
    }

    /// Admits a connection or refuses it.
    pub fn admit(self: &Arc<Self>, ip: IpAddr) -> Option<ConnectionGuard> {
        self.admit_via(ip, Via::Socket)
    }

    /// [`ConnectionLimiter::admit`] for an address known in another way than from the socket.
    pub fn admit_via(self: &Arc<Self>, ip: IpAddr, via: Via) -> Option<ConnectionGuard> {
        match self.decide(ip, via, false) {
            Admission::Admitted(guard) => Some(guard),
            Admission::Wait(_) | Admission::Refused => None,
        }
    }

    /// Admits a connection, refuses it, or lets it wait when only the pending pool is too
    /// full for its address group: under a burst of logins the connection then waits for
    /// room instead of being closed. Waiting connections are bounded in total and per
    /// address group and cost nothing but their unread socket.
    pub fn admit_or_wait(self: &Arc<Self>, ip: IpAddr, via: Via) -> Admission {
        self.decide(ip, via, true)
    }

    fn decide(self: &Arc<Self>, ip: IpAddr, via: Via, may_wait: bool) -> Admission {
        let limits = &self.limits;
        let key = ip_key(ip);
        let Ok(mut g) = self.state.lock() else {
            return Admission::Refused;
        };
        let s = &mut *g;
        let now = hybrid_platform::time::now();
        if s.total >= limits.max_total {
            return Admission::Refused;
        }
        let trusted = s.is_trusted(ip, via);
        let exempt = trusted || (via == Via::Socket && canonical(ip).is_loopback());
        if !s.throttle(limits, ip, exempt, now, false) {
            return Admission::Refused;
        }
        let room = s.has_room(limits, ip, trusted)
            && (s.pending < limits.max_pending || s.evict_for(key, now));
        if room {
            s.throttle(limits, ip, exempt, now, true);
            return Admission::Admitted(self.grant(s, (ip, via), trusted, now));
        }
        if !may_wait || !s.may_wait(limits, key, trusted) {
            return Admission::Refused;
        }
        s.throttle(limits, ip, exempt, now, true);
        let (grant, wait) = tokio::sync::oneshot::channel();
        s.waiting.push_back(Waiter { ip, via, grant });
        Admission::Wait(wait)
    }

    /// Counts a connection of `ip` as pending and gives it its guard.
    fn grant(
        self: &Arc<Self>,
        s: &mut LimiterState,
        (ip, via): (IpAddr, Via),
        trusted: bool,
        now: Instant,
    ) -> ConnectionGuard {
        let limits = &self.limits;
        let key = ip_key(ip);
        let wide = wide_key(ip).filter(|_| !trusted);
        let count = s.per_ip.get(&key).copied().unwrap_or(0);
        s.per_ip.insert(key, count.saturating_add(1));
        if let Some(w) = wide {
            let c = s.per_wide.entry(w).or_insert(0);
            *c = c.saturating_add(1);
        }
        s.pending = s.pending.saturating_add(1);
        s.total = s.total.saturating_add(1);
        let pending = Arc::new(Pending {
            key,
            wide,
            since: now,
            released: AtomicBool::new(false),
            via,
            evict: tokio::sync::Notify::new(),
        });
        if s.queue.len() >= limits.max_pending.saturating_mul(2).max(64) {
            s.queue.retain(|p| {
                p.upgrade()
                    .is_some_and(|p| !p.released.load(Ordering::Relaxed))
            });
        }
        s.queue.push(Arc::downgrade(&pending));
        ConnectionGuard {
            slot: Arc::new(Slot {
                limiter: Arc::clone(self),
            }),
            pending: Some(pending),
        }
    }

    /// Admits waiting connections, oldest first, while the pool has room for them. Guards
    /// whose waiter gave up are returned: dropping them takes the lock, so the caller drops
    /// them after unlocking.
    fn admit_waiting(self: &Arc<Self>, s: &mut LimiterState) -> Vec<ConnectionGuard> {
        let mut unclaimed = Vec::new();
        if s.waiting.is_empty() {
            return unclaimed;
        }
        let limits = &self.limits;
        let now = hybrid_platform::time::now();
        let mut i = 0;
        while i < s.waiting.len() && s.pending < limits.max_pending && s.total < limits.max_total {
            let Some(w) = s.waiting.get(i) else { break };
            if w.grant.is_closed() {
                s.waiting.remove(i);
                continue;
            }
            let (ip, via) = (w.ip, w.via);
            let trusted = s.is_trusted(ip, via);
            if !s.has_room(limits, ip, trusted) {
                i = i.saturating_add(1);
                continue;
            }
            let Some(w) = s.waiting.remove(i) else { break };
            let guard = self.grant(s, (ip, via), trusted, now);
            if let Err(guard) = w.grant.send(guard) {
                unclaimed.push(guard);
            }
        }
        unclaimed
    }

    /// `ip` proved to be a trusted proxy (it sent valid forwarding data): its address group is
    /// exempt from the per-IP pending limit and the throttle from now on, since every player
    /// behind it shares its address. Keeps the last few such addresses.
    pub fn trust(&self, ip: IpAddr) {
        let key = ip_key(ip);
        if let Ok(mut g) = self.state.lock()
            && !g.trusted.contains(&key)
        {
            if g.trusted.len() >= MAX_TRUSTED {
                g.trusted.remove(0);
            }
            g.trusted.push(key);
        }
    }
}

impl ConnectionLimiter {
    /// A slot for a player that a previous server process handed over: it counts against the
    /// total but no pending or per-address limit (it joined long ago).
    pub(crate) fn admit_joined(self: &Arc<Self>) -> ConnectionGuard {
        if let Ok(mut g) = self.state.lock() {
            g.total = g.total.saturating_add(1);
        }
        ConnectionGuard {
            slot: Arc::new(Slot {
                limiter: Arc::clone(self),
            }),
            pending: None,
        }
    }
}

/// The address group a client counts against in per-address limits: an IPv6 address by its
/// /64 prefix (one host usually holds a whole /64), an IPv4-mapped IPv6 address as IPv4.
pub fn ip_key(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(_) => ip,
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                IpAddr::V4(v4)
            } else {
                let [a, b, c, d, ..] = v6.segments();
                IpAddr::V6(Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0))
            }
        }
    }
}

/// Per-address state keyed by address group ([`ip_key`]) with bounded memory and O(1) work per
/// access: entries live in two generations that rotate every `window`, so an entry not
/// touched for two windows is gone. When the current generation is full, it rotates early:
/// the least recently used entries are dropped instead of the map growing.
#[derive(Debug)]
pub struct AddressMap<V> {
    window: Duration,
    capacity: usize,
    rotated: Option<Instant>,
    current: HashMap<IpAddr, V>,
    previous: HashMap<IpAddr, V>,
}

impl<V> AddressMap<V> {
    /// An empty map; `capacity` entries per generation at most.
    pub fn new(window: Duration, capacity: usize) -> Self {
        Self {
            window,
            capacity: capacity.max(1),
            rotated: None,
            current: HashMap::new(),
            previous: HashMap::new(),
        }
    }

    /// The window the entries live for (one to two of them).
    pub fn window(&self) -> Duration {
        self.window
    }

    /// The entry of `ip`'s address group, created with `init` if missing.
    pub fn entry(&mut self, ip: IpAddr, now: Instant, init: impl FnOnce() -> V) -> &mut V {
        self.rotate(now);
        let key = ip_key(ip);
        let promoted = if self.current.contains_key(&key) {
            None
        } else {
            let value = self.previous.remove(&key);
            if self.current.len() >= self.capacity {
                self.previous = std::mem::take(&mut self.current);
                self.rotated = Some(now);
            }
            value
        };
        self.current
            .entry(key)
            .or_insert_with(|| promoted.unwrap_or_else(init))
    }

    /// The entry of `ip`'s address group, if there is one.
    pub fn get(&mut self, ip: IpAddr, now: Instant) -> Option<&V> {
        self.rotate(now);
        let key = ip_key(ip);
        self.current.get(&key).or_else(|| self.previous.get(&key))
    }

    /// Entries held (both generations).
    pub fn len(&self) -> usize {
        self.current.len().saturating_add(self.previous.len())
    }

    /// Whether no entry is held.
    pub fn is_empty(&self) -> bool {
        self.current.is_empty() && self.previous.is_empty()
    }

    fn rotate(&mut self, now: Instant) {
        let Some(rotated) = self.rotated else {
            self.rotated = Some(now);
            return;
        };
        let elapsed = now.saturating_duration_since(rotated);
        if elapsed >= self.window.saturating_mul(2) {
            self.current = HashMap::new();
            self.previous = HashMap::new();
            self.rotated = Some(now);
        } else if elapsed >= self.window {
            self.previous = std::mem::take(&mut self.current);
            self.rotated = Some(now);
        }
    }
}

/// The total slot of an admitted connection: released when the connection's reader and
/// writer have both ended, so a socket still being written counts against the limit.
#[derive(Debug)]
pub struct Slot {
    limiter: Arc<ConnectionLimiter>,
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Ok(mut g) = self.limiter.state.lock() {
            g.total = g.total.saturating_sub(1);
        }
    }
}

/// Releases its slots when dropped.
#[derive(Debug)]
pub struct ConnectionGuard {
    slot: Arc<Slot>,
    /// While the connection counts as pending.
    pending: Option<Arc<Pending>>,
}

impl ConnectionGuard {
    /// The connection reached play: it no longer counts against the pending limits.
    pub fn joined(&mut self) {
        if let Some(p) = self.pending.take() {
            self.release_pending(&p);
        }
    }

    /// Completes when the limiter took the connection's pending place for a newcomer (a
    /// full pool, [`ConnectionLimiter::admit`]); never once the connection joined.
    pub async fn evicted(&self) {
        match &self.pending {
            Some(p) => p.evict.notified().await,
            None => std::future::pending().await,
        }
    }

    /// A share of the total slot for whatever outlives the guard (the socket's writer).
    pub fn slot(&self) -> Arc<Slot> {
        Arc::clone(&self.slot)
    }

    fn release_pending(&self, p: &Pending) {
        let limiter = &self.slot.limiter;
        let unclaimed = match limiter.state.lock() {
            Ok(mut g) => {
                g.release(p);
                limiter.admit_waiting(&mut g)
            }
            Err(_) => Vec::new(),
        };
        drop(unclaimed);
    }
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        if let Some(p) = self.pending.take() {
            self.release_pending(&p);
        }
    }
}

/// A token bucket of bytes: the decompressed size of what a client sends, so a few small
/// compressed packets cannot make the server inflate unbounded amounts of data.
#[derive(Debug)]
pub struct ByteBudget {
    rate: f64,
    burst: f64,
    tokens: f64,
    last: Instant,
}

impl ByteBudget {
    /// `per_second` bytes per second, bursts of eight seconds plus `largest` (one largest
    /// packet); `None` for 0 (no limit).
    pub fn new(per_second: u32, largest: usize) -> Option<Self> {
        if per_second == 0 {
            return None;
        }
        let rate = f64::from(per_second);
        let largest = f64::from(u32::try_from(largest).unwrap_or(u32::MAX));
        let burst = rate * 8.0 + largest;
        Some(Self {
            rate,
            burst,
            tokens: burst,
            last: hybrid_platform::time::now(),
        })
    }

    /// Takes `bytes`; false means the client sent more than allowed.
    pub fn take(&mut self, bytes: usize) -> bool {
        self.take_at(bytes, hybrid_platform::time::now())
    }

    fn take_at(&mut self, bytes: usize, now: Instant) -> bool {
        let dt = now.saturating_duration_since(self.last).as_secs_f64();
        self.last = now;
        self.tokens = (self.tokens + self.rate * dt).min(self.burst);
        self.tokens -= f64::from(u32::try_from(bytes).unwrap_or(u32::MAX));
        self.tokens >= 0.0
    }
}

impl ByteBudget {
    /// How long until the budget is no longer overdrawn.
    fn overdrawn_for(&self) -> Duration {
        Duration::try_from_secs_f64((-self.tokens).max(0.0) / self.rate).unwrap_or(Duration::ZERO)
    }
}

/// Takes `bytes` from `budget` (none: no limit); false when the client sent more than allowed.
/// A `patient` connection (an operator's, [`crate::ClientDetails::set_rate_exempt`]) waits
/// until the budget allows the bytes instead: the client is read slower, not kicked.
pub(crate) async fn admit_bytes(
    budget: &mut Option<ByteBudget>,
    bytes: usize,
    patient: bool,
) -> bool {
    let Some(b) = budget.as_mut() else {
        return true;
    };
    if b.take(bytes) {
        return true;
    }
    if patient {
        tokio::time::sleep(b.overdrawn_for()).await;
    }
    patient
}

/// The buckets an operator is exempt from (chat, commands, tab completion, plugin messages):
/// Vanilla throttles chat and commands only for players who are no operator.
const fn operator_exempt(bucket: Bucket) -> bool {
    matches!(bucket, Bucket::Chat | Bucket::Command | Bucket::Payload)
}

/// Counts a play packet against the rate limits before it is decoded, so one beyond them costs
/// nothing more; the exceeded bucket as the error. Packets of other states count once decoded.
pub(crate) fn admit(
    rate: &mut RateLimiter,
    details: &crate::ClientDetails,
    play: Option<&hybrid_protocol::InboundSender>,
    body: &[u8],
) -> std::result::Result<(), Bucket> {
    match play {
        Some(_) => within_rate(
            rate,
            details,
            hybrid_protocol::sets::ServerboundPlay::cost_of(body),
        ),
        None => Ok(()),
    }
}

/// Takes the cost of a packet; the exceeded bucket as the error.
pub(crate) fn within_rate(
    rate: &mut RateLimiter,
    details: &crate::ClientDetails,
    (bucket, cost): (Bucket, u16),
) -> std::result::Result<(), Bucket> {
    if (operator_exempt(bucket) && details.rate_exempt()) || rate.take(bucket, cost) {
        Ok(())
    } else {
        Err(bucket)
    }
}

/// Token buckets of one connection.
#[derive(Debug)]
pub struct RateLimiter {
    limits: [RateLimit; Bucket::COUNT],
    tokens: [f32; Bucket::COUNT],
    last: Instant,
}

impl RateLimiter {
    /// Full buckets.
    pub fn new(limits: [RateLimit; Bucket::COUNT]) -> Self {
        Self {
            limits,
            tokens: limits.map(|l| l.burst),
            last: hybrid_platform::time::now(),
        }
    }

    /// Takes `cost` tokens from `bucket`; false means the client exceeded the limit.
    pub fn take(&mut self, bucket: Bucket, cost: u16) -> bool {
        let now = hybrid_platform::time::now();
        let dt = now.saturating_duration_since(self.last).as_secs_f32();
        self.last = now;
        for (t, l) in self.tokens.iter_mut().zip(self.limits.iter()) {
            *t = (*t + l.rate * dt).min(l.burst);
        }
        match self.tokens.get_mut(bucket.index()) {
            Some(t) if *t >= f32::from(cost) => {
                *t -= f32::from(cost);
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Addresses of one IPv6 /64 share the per-IP limit.
    #[test]
    fn ipv6_counts_by_prefix() {
        let limiter = ConnectionLimiter::new(16, 2);
        let ip = |s: &str| s.parse::<IpAddr>().ok();
        let (Some(a), Some(b), Some(c), Some(other)) = (
            ip("2001:db8:1:2::1"),
            ip("2001:db8:1:2::2"),
            ip("2001:db8:1:2:ffff::3"),
            ip("2001:db8:1:3::1"),
        ) else {
            panic!("addresses parse");
        };
        let first = limiter.admit(a);
        let second = limiter.admit(b);
        assert!(first.is_some() && second.is_some());
        assert!(limiter.admit(c).is_none(), "same /64");
        assert!(limiter.admit(other).is_some(), "other /64");
    }

    /// Bytes beyond rate and burst are refused; the bucket refills over time.
    #[test]
    fn byte_budget_counts_bytes() {
        assert!(ByteBudget::new(0, 100).is_none(), "0 = off");
        let Some(mut b) = ByteBudget::new(1000, 2000) else {
            panic!("budget");
        };
        let start = b.last;
        // Burst: 8 s of rate plus one largest packet.
        assert!(b.take_at(10_000, start));
        assert!(!b.take_at(1, start));
        let later = start.checked_add(Duration::from_secs(2)).unwrap_or(start);
        assert!(b.take_at(1_000, later), "refilled");
    }

    fn ip(s: &str) -> IpAddr {
        s.parse()
            .unwrap_or(IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
    }

    /// Pending connections have a cap of their own below the total.
    #[test]
    fn pending_connections_have_their_own_cap() {
        let limiter = ConnectionLimiter::with_limits(ConnectionLimits {
            max_pending: 2,
            ..ConnectionLimits::new(16, 8)
        });
        let mut first = limiter.admit(ip("192.0.2.1"));
        let second = limiter.admit(ip("192.0.2.2"));
        assert!(first.is_some() && second.is_some());
        assert!(limiter.admit(ip("192.0.2.3")).is_none(), "pending cap");
        if let Some(g) = first.as_mut() {
            g.joined();
        }
        assert!(
            limiter.admit(ip("192.0.2.3")).is_some(),
            "a joined one frees it"
        );
    }

    /// A connection over the pending limits waits for room instead of being refused, and
    /// gets its guard once a pending connection joins.
    #[test]
    fn waits_for_room_in_the_pending_pool() {
        let limiter = ConnectionLimiter::with_limits(ConnectionLimits {
            max_pending: 2,
            ..ConnectionLimits::new(16, 8)
        });
        let mut first = limiter.admit(ip("192.0.2.1"));
        let second = limiter.admit(ip("192.0.2.2"));
        assert!(first.is_some() && second.is_some());
        let Admission::Wait(mut wait) = limiter.admit_or_wait(ip("192.0.2.3"), Via::Socket) else {
            panic!("a full pool lets the newcomer wait");
        };
        assert!(wait.try_recv().is_err(), "no room yet");
        if let Some(g) = first.as_mut() {
            g.joined();
        }
        let third = wait.try_recv();
        assert!(third.is_ok(), "a joined one makes room for it");
        assert!(
            limiter.admit(ip("192.0.2.4")).is_none(),
            "the waiter took the room"
        );
    }

    /// New connections per address group are throttled; loopback and trusted addresses are not.
    #[test]
    fn throttles_new_connections_per_address() {
        let limiter = ConnectionLimiter::with_limits(ConnectionLimits {
            max_new_per_ip: 2,
            ..ConnectionLimits::new(64, 64)
        });
        let a = ip("2001:db8::1");
        assert!(limiter.admit(a).is_some());
        assert!(limiter.admit(ip("2001:db8::2")).is_some());
        assert!(limiter.admit(a).is_none(), "third in the window, same /64");
        assert!(limiter.admit(ip("2001:db8:0:1::1")).is_some(), "other /64");
        for _ in 0..4 {
            assert!(limiter.admit(ip("127.0.0.1")).is_some(), "loopback");
        }
        limiter.trust(a);
        assert!(limiter.admit(a).is_some(), "trusted proxy");
    }

    /// A trusted proxy's players do not share one per-IP pending limit.
    #[test]
    fn trusted_addresses_skip_the_per_ip_limit() {
        let limiter = ConnectionLimiter::new(16, 1);
        let proxy = ip("198.51.100.7");
        let first = limiter.admit(proxy);
        assert!(first.is_some());
        assert!(limiter.admit(proxy).is_none());
        limiter.trust(proxy);
        let second = limiter.admit(proxy);
        assert!(second.is_some());
        drop((first, second));
        assert!(limiter.admit(proxy).is_some());
    }

    /// An address a tunnel relay named counts like any other, also when it is a loopback or a
    /// trusted one.
    #[test]
    fn tunnel_addresses_have_no_exemption() {
        let limiter = ConnectionLimiter::with_limits(ConnectionLimits {
            max_new_per_ip: 2,
            ..ConnectionLimits::new(64, 64)
        });
        let proxy = ip("198.51.100.7");
        limiter.trust(proxy);
        limiter.set_trusted_networks(IpNet::parse("10.0.0.0/8").into_iter().collect());
        for address in [
            proxy,
            ip("10.0.0.5"),
            ip("127.0.0.1"),
            ip("::ffff:127.0.0.1"),
        ] {
            let admitted = |via| {
                (0..4)
                    .filter(|_| {
                        matches!(limiter.admit_or_wait(address, via), Admission::Admitted(_))
                    })
                    .count()
            };
            assert_eq!(admitted(Via::Socket), 4, "{address}");
            // The two IPv4 loopback forms are one address group.
            assert!(admitted(Via::Tunnel) <= 2, "{address}");
        }
    }

    /// The total slot stays taken while a share of it (the writer) lives.
    #[test]
    fn slot_outlives_the_guard() {
        let limiter = ConnectionLimiter::new(1, 1);
        let guard = limiter.admit(ip("192.0.2.1"));
        let writer = guard.as_ref().map(ConnectionGuard::slot);
        drop(guard);
        assert!(
            limiter.admit(ip("192.0.2.2")).is_none(),
            "writer still holds it"
        );
        drop(writer);
        assert!(limiter.admit(ip("192.0.2.2")).is_some());
    }

    /// Entries expire after two windows, and a full generation drops the oldest entries.
    #[test]
    fn address_map_is_bounded() {
        let start = hybrid_platform::time::now();
        let mut map: AddressMap<u32> = AddressMap::new(Duration::from_secs(10), 2);
        *map.entry(ip("192.0.2.1"), start, u32::default) = 1;
        *map.entry(ip("192.0.2.2"), start, u32::default) = 2;
        assert_eq!(map.get(ip("192.0.2.1"), start), Some(&1));
        // Full: the third entry rotates the generation instead of growing.
        *map.entry(ip("192.0.2.3"), start, u32::default) = 3;
        assert!(map.len() <= 4);
        *map.entry(ip("192.0.2.4"), start, u32::default) = 4;
        *map.entry(ip("192.0.2.5"), start, u32::default) = 5;
        assert!(map.len() <= 4, "bounded: {}", map.len());
        assert_eq!(map.get(ip("192.0.2.5"), start), Some(&5));
        let later = start.checked_add(Duration::from_secs(21)).unwrap_or(start);
        assert_eq!(map.get(ip("192.0.2.5"), later), None, "expired");
        assert!(map.is_empty());
    }
}
