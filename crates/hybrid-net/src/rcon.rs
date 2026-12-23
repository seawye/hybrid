//! RCON: Vanilla's remote console (`RconThread`, `RconClient`) on the network runtime.
//!
//! Packets are little-endian `length, request id, type` followed by a NUL-terminated string
//! and one padding byte. Type 3 logs in with `rcon.password`, type 2 runs a command as the
//! RCON source; its output comes back in packets of up to 4096 characters. Like Vanilla, a
//! command before the login and a wrong password are answered with request id -1.
//!
//! SEC-24 on top of Vanilla: failed logins per address are limited, the number of open
//! connections is bounded in total and per address, an unauthenticated connection times out,
//! and the password is compared in constant time and never logged. Addresses count by
//! [`crate::ip_key`] (IPv6 by /64).

use crate::limits::{AddressMap, ConnectionGuard, ConnectionLimiter, ConnectionLimits};
use hybrid_platform::net::{TcpListener, TcpStream};
use hybrid_platform::time::{Duration, Instant};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, PoisonError};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// `SERVERDATA_AUTH`.
pub const AUTH: i32 = 3;
/// `SERVERDATA_EXECCOMMAND`.
pub const EXEC_COMMAND: i32 = 2;
/// `SERVERDATA_AUTH_RESPONSE`.
pub const AUTH_RESPONSE: i32 = 2;
/// `SERVERDATA_RESPONSE_VALUE`.
pub const RESPONSE_VALUE: i32 = 0;
/// Largest packet Vanilla reads (`PktUtils.MAX_PACKET_SIZE`), including the length field.
pub const MAX_PACKET: usize = 1460;
/// Characters per response packet (`RconClient.sendCmdResponse`).
const RESPONSE_CHUNK: usize = 4096;
/// Time an unauthenticated connection may stay open.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(10);
/// Window of the failed-login limit.
const FAILURE_WINDOW: Duration = Duration::from_secs(60);
/// Addresses tracked by the failed-login limit per generation; when full, the least recently
/// failed ones are forgotten first.
const MAX_TRACKED: usize = 4096;
/// Failed logins of all addresses together per window, as a multiple of the per-address
/// limit: many addresses guessing together are stopped as well.
const GLOBAL_FAILURES_FACTOR: u32 = 16;

/// Settings of the RCON listener.
#[derive(Clone)]
pub struct RconConfig {
    /// Address to listen on.
    pub bind: SocketAddr,
    /// `rcon.password` (not empty).
    pub password: String,
    /// Connections open at the same time that have not logged in yet; one address may hold a
    /// quarter of them (at least one). Those that have logged in count apart, as many again.
    pub max_connections: usize,
    /// Failed logins per address and minute.
    pub max_failed_logins: u32,
    /// `log-ips`: addresses in the log.
    pub log_ips: bool,
}

impl std::fmt::Debug for RconConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The password never reaches a log.
        f.debug_struct("RconConfig")
            .field("bind", &self.bind)
            .field("max_connections", &self.max_connections)
            .field("max_failed_logins", &self.max_failed_logins)
            .finish_non_exhaustive()
    }
}

/// Runs a command line of one connection as the RCON source and passes its output to the
/// reply, on the server's thread (`DedicatedServer.runCommand`).
pub type RconRunner = Box<dyn Fn(String, Box<dyn FnOnce(String) + Send>) + Send + Sync>;

/// Makes the runner of a connection from the address.
pub type RconConnect = Arc<dyn Fn(SocketAddr) -> RconRunner + Send + Sync>;

/// Addresses that logged in and are remembered at most ([`Failures::proven`]).
const MAX_PROVEN: usize = 64;

/// Failed logins per address, and of all addresses together, in the current window.
struct Failures {
    per_address: Mutex<AddressMap<(Instant, u32)>>,
    total: Mutex<(Instant, u32)>,
    /// Address groups that logged in, the latest last: like loopback, they can still log in
    /// while the failures of all others used up the common limit.
    proven: Mutex<Vec<IpAddr>>,
}

impl Default for Failures {
    fn default() -> Self {
        Self {
            per_address: Mutex::new(AddressMap::new(FAILURE_WINDOW, MAX_TRACKED)),
            total: Mutex::new((hybrid_platform::time::now(), 0)),
            proven: Mutex::default(),
        }
    }
}

impl Failures {
    fn global_max(max: u32) -> u32 {
        max.saturating_mul(GLOBAL_FAILURES_FACTOR).max(64)
    }

    /// `ip` logged in with the password.
    fn succeeded(&self, ip: IpAddr) {
        let key = crate::ip_key(ip);
        let mut proven = self.proven.lock().unwrap_or_else(PoisonError::into_inner);
        proven.retain(|k| *k != key);
        if proven.len() >= MAX_PROVEN {
            proven.remove(0);
        }
        proven.push(key);
    }

    /// Whether the common limit does not apply to `ip`.
    fn exempt(&self, ip: IpAddr) -> bool {
        ip.to_canonical().is_loopback()
            || self
                .proven
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains(&crate::ip_key(ip))
    }

    fn blocked(&self, ip: IpAddr, max: u32) -> bool {
        if !self.exempt(ip) {
            let total = self.total.lock().unwrap_or_else(PoisonError::into_inner);
            if total.0.elapsed() < FAILURE_WINDOW && total.1 >= Self::global_max(max) {
                return true;
            }
        }
        let mut map = self
            .per_address
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        map.get(ip, hybrid_platform::time::now())
            .is_some_and(|(since, n)| since.elapsed() < FAILURE_WINDOW && *n >= max)
    }

    /// Counts a failed login; `true` when the address (or every address) is now blocked.
    fn fail(&self, ip: IpAddr, max: u32) -> bool {
        let now = hybrid_platform::time::now();
        let all = {
            let mut total = self.total.lock().unwrap_or_else(PoisonError::into_inner);
            if now.saturating_duration_since(total.0) >= FAILURE_WINDOW {
                *total = (now, 0);
            }
            total.1 = total.1.saturating_add(1);
            if total.1 == Self::global_max(max) {
                log::warn!(
                    "RCON: {} failed logins within a minute; until it ends only addresses that \
                     logged in before and this machine can log in",
                    total.1
                );
            }
            total.1 >= Self::global_max(max)
        };
        let mut map = self
            .per_address
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let entry = map.entry(ip, now, || (now, 0));
        if now.saturating_duration_since(entry.0) >= FAILURE_WINDOW {
            *entry = (now, 0);
        }
        entry.1 = entry.1.saturating_add(1);
        entry.1 >= max || (all && !self.exempt(ip))
    }
}

/// Binds the listener and starts accepting on the current tokio runtime.
pub(crate) async fn bind(config: RconConfig, connect: RconConnect) -> std::io::Result<SocketAddr> {
    let listener = hybrid_platform::net::listen(config.bind).await?;
    let local = listener.local_addr()?;
    log::info!("RCON running on {local}");
    let shared = Arc::new(Listener {
        connections: connections(config.max_connections),
        failures: Failures::default(),
        config,
        connect,
    });
    tokio::spawn(accept_loop(listener, shared));
    Ok(local)
}

/// The connection limits: the places of connections that have not logged in are their own, and
/// an address that holds many of them loses them to one that holds few.
fn connections(max: usize) -> Arc<ConnectionLimiter> {
    let max = max.max(1);
    let per_address = u32::try_from(max.checked_div(4).unwrap_or(1).max(1)).unwrap_or(u32::MAX);
    ConnectionLimiter::with_limits(ConnectionLimits {
        max_pending: max,
        ..ConnectionLimits::new(max.saturating_mul(2), per_address)
    })
}

struct Listener {
    config: RconConfig,
    connect: RconConnect,
    connections: Arc<ConnectionLimiter>,
    failures: Failures,
}

impl Listener {
    fn show(&self, addr: SocketAddr) -> crate::LoggedAddr<SocketAddr> {
        crate::logged_addr(addr, self.config.log_ips)
    }
}

async fn accept_loop(listener: TcpListener, shared: Arc<Listener>) {
    let mut retry = crate::accept_retry::AcceptRetry::default();
    loop {
        let (socket, addr) = match listener.accept().await {
            Ok(v) => v,
            Err(e) => {
                retry.failed("RCON", log::Level::Debug, &e).await;
                continue;
            }
        };
        retry.succeeded();
        if shared
            .failures
            .blocked(addr.ip(), shared.config.max_failed_logins)
        {
            continue;
        }
        let Some(mut permit) = shared.connections.admit(addr.ip()) else {
            continue;
        };
        let shared = Arc::clone(&shared);
        tokio::spawn(async move {
            let _ = socket.set_nodelay(true);
            let _ = client(socket, addr, &shared, &mut permit).await;
            log::info!("Thread RCON Client {} shutting down", shared.show(addr));
            drop(permit);
        });
    }
}

/// One request: id, type and string.
#[derive(Debug, PartialEq, Eq)]
pub struct Request {
    pub id: i32,
    pub kind: i32,
    pub body: String,
}

/// Decodes the part after the length field (`RconClient.run`): `None` if it is too short.
pub fn decode(packet: &[u8]) -> Option<Request> {
    let (head, rest) = packet.split_first_chunk::<8>()?;
    if rest.len() < 2 {
        return None;
    }
    let id = i32::from_le_bytes(*head.first_chunk::<4>()?);
    let kind = i32::from_le_bytes(*head.last_chunk::<4>()?);
    // `PktUtils.stringFromByteArray`: up to the first NUL, never including the last byte.
    let text = rest.get(..rest.len().saturating_sub(1)).unwrap_or_default();
    let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    let body = String::from_utf8_lossy(text.get(..end).unwrap_or_default()).into_owned();
    Some(Request { id, kind, body })
}

/// Encodes one packet (`RconClient.send`).
pub fn encode(out: &mut Vec<u8>, id: i32, kind: i32, body: &str) {
    let len = i32::try_from(body.len().saturating_add(10)).unwrap_or(i32::MAX);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&id.to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(body.as_bytes());
    out.extend_from_slice(&[0, 0]);
}

/// Encodes a command response in packets of up to 4096 UTF-16 units, at least one
/// (`RconClient.sendCmdResponse`).
pub fn encode_response(out: &mut Vec<u8>, id: i32, response: &str) {
    let mut rest = response;
    loop {
        let mut units = 0usize;
        let mut cut = rest.len();
        for (i, c) in rest.char_indices() {
            units = units.saturating_add(c.len_utf16());
            if units > RESPONSE_CHUNK {
                cut = i;
                break;
            }
        }
        let (chunk, tail) = rest.split_at(cut);
        encode(out, id, RESPONSE_VALUE, chunk);
        rest = tail;
        if rest.is_empty() {
            return;
        }
    }
}

/// Constant-time comparison (no early exit on the first difference).
fn same_secret(a: &[u8], b: &[u8]) -> bool {
    let mut diff = u8::from(a.len() != b.len());
    for (i, x) in a.iter().enumerate() {
        diff |= x ^ b.get(i).copied().unwrap_or(!x);
    }
    diff == 0
}

async fn client(
    mut socket: TcpStream,
    addr: SocketAddr,
    shared: &Listener,
    permit: &mut ConnectionGuard,
) -> std::io::Result<()> {
    let runner = (shared.connect)(addr);
    let mut authed = false;
    let mut buf = [0u8; MAX_PACKET];
    let started = hybrid_platform::time::now();
    loop {
        let read = async {
            let mut len = [0u8; 4];
            socket.read_exact(&mut len).await?;
            let len = usize::try_from(i32::from_le_bytes(len)).unwrap_or(0);
            // Vanilla needs at least 10 bytes and reads at most `MAX_PACKET` in total.
            if !(10..=MAX_PACKET.saturating_sub(4)).contains(&len) {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
            let body = buf.get_mut(..len).ok_or(std::io::ErrorKind::InvalidData)?;
            socket.read_exact(body).await?;
            Ok::<_, std::io::Error>(len)
        };
        let len = if authed {
            read.await?
        } else {
            tokio::select! {
                len = before_login(started, read) => len?,
                () = permit.evicted() => return Ok(()),
            }
        };
        let request = buf
            .get(..len)
            .and_then(decode)
            .ok_or(std::io::ErrorKind::InvalidData)?;
        let mut out = Vec::new();
        match request.kind {
            EXEC_COMMAND if authed => {
                let command = request.body;
                let (tx, rx) = tokio::sync::oneshot::channel();
                runner(
                    command.clone(),
                    Box::new(move |output| {
                        let _ = tx.send(output);
                    }),
                );
                let response = rx.await.unwrap_or_else(|_| {
                    format!("Error executing: {command} (the server is stopping)")
                });
                encode_response(&mut out, request.id, &response);
            }
            EXEC_COMMAND => encode(&mut out, -1, AUTH_RESPONSE, ""),
            AUTH => {
                let password = shared.config.password.as_bytes();
                if !request.body.is_empty() && same_secret(request.body.as_bytes(), password) {
                    authed = true;
                    permit.joined();
                    shared.failures.succeeded(addr.ip());
                    encode(&mut out, request.id, AUTH_RESPONSE, "");
                } else {
                    authed = false;
                    encode(&mut out, -1, AUTH_RESPONSE, "");
                    log::warn!("RCON: failed login from {}", shared.show(addr));
                    if shared
                        .failures
                        .fail(addr.ip(), shared.config.max_failed_logins)
                    {
                        before_login(started, socket.write_all(&out)).await?;
                        return Ok(());
                    }
                }
            }
            kind => encode_response(&mut out, request.id, &format!("Unknown request {kind:x}")),
        }
        if authed {
            socket.write_all(&out).await?;
        } else {
            // A client that never reads cannot hold its slot in an untimed write.
            before_login(started, socket.write_all(&out)).await?;
        }
    }
}

/// Runs one step of an unauthenticated connection within [`LOGIN_TIMEOUT`] of its start.
async fn before_login<T>(
    started: Instant,
    step: impl std::future::Future<Output = std::io::Result<T>>,
) -> std::io::Result<T> {
    let left = LOGIN_TIMEOUT.saturating_sub(started.elapsed());
    tokio::time::timeout(left, step)
        .await
        .map_err(|_| std::io::Error::from(std::io::ErrorKind::TimedOut))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_like_vanilla() {
        let mut packet = Vec::new();
        encode(&mut packet, 7, AUTH, "secret");
        let body = packet.get(4..).unwrap_or_default();
        assert_eq!(
            decode(body),
            Some(Request {
                id: 7,
                kind: AUTH,
                body: "secret".into()
            })
        );
        // Too short for id, type and padding.
        assert_eq!(decode(&[0; 9]), None);
    }

    #[test]
    fn splits_long_responses() {
        let mut out = Vec::new();
        encode_response(&mut out, 1, &"a".repeat(5000));
        // 4096 + 904 characters in two packets.
        assert_eq!(out.len(), 4 + 10 + 4096 + 4 + 10 + 904);
        let mut empty = Vec::new();
        encode_response(&mut empty, 1, "");
        assert_eq!(empty.len(), 14);
    }

    /// One address cannot take every connection slot, and failures are counted per /64.
    #[test]
    fn limits_per_address() {
        let limiter = ConnectionLimiter::new(16, 4);
        let ip: IpAddr = "2001:db8::1".parse().unwrap_or(IpAddr::from([0, 0, 0, 0]));
        let held: Vec<_> = (0..4).filter_map(|_| limiter.admit(ip)).collect();
        assert_eq!(held.len(), 4);
        assert!(limiter.admit(ip).is_none());
        let failures = Failures::default();
        let other: IpAddr = "2001:db8::2".parse().unwrap_or(IpAddr::from([0, 0, 0, 0]));
        assert!(!failures.fail(ip, 2));
        assert!(failures.fail(other, 2), "same /64");
        assert!(failures.blocked(ip, 2));
    }

    /// Failed logins from many addresses use up the common limit for unknown addresses only:
    /// this machine and addresses that logged in before keep their own limit.
    #[test]
    fn the_common_limit_spares_proven_addresses() {
        let failures = Failures::default();
        let ip = |n: u8| IpAddr::from([192, 0, 2, n]);
        let (proven, unknown) = (ip(200), ip(201));
        let loopback = IpAddr::from([127, 0, 0, 1]);
        failures.succeeded(proven);
        for n in 0..16 {
            for _ in 0..5 {
                failures.fail(ip(n), 5);
            }
        }
        assert!(failures.blocked(unknown, 5));
        assert!(!failures.blocked(proven, 5) && !failures.blocked(loopback, 5));
        assert!(!failures.fail(proven, 2));
        assert!(failures.fail(proven, 2), "its own limit stays");
        assert!(failures.blocked(proven, 2));
    }

    /// Silent connections of many addresses do not keep a newcomer out, and those that logged
    /// in do not take the places of others.
    #[test]
    fn silent_connections_give_way() {
        let limiter = connections(16);
        let ip = |n: u8| IpAddr::from([192, 0, 2, n]);
        let held: Vec<_> = (0..32).filter_map(|n| limiter.admit(ip(n / 4))).collect();
        assert_eq!(held.len(), 16);
        std::thread::sleep(Duration::from_millis(2100));
        let mut admin = limiter.admit(ip(200)).expect("a silent one gives way");
        admin.joined();
        assert!(limiter.admit(ip(201)).is_some());
    }

    #[test]
    fn compares_secrets() {
        assert!(same_secret(b"abc", b"abc"));
        assert!(!same_secret(b"abc", b"abd"));
        assert!(!same_secret(b"abc", b"abcd"));
        assert!(!same_secret(b"", b"a"));
    }
}
