//! NetherNet LAN discovery (`bedrock.lan-discovery`): consoles list servers only in "Friends →
//! LAN Games", which they fill by broadcasting a request to UDP port 7551. The server answers
//! with its name, version and player counts, and the client then sends its SDP offer and ICE
//! candidates through the same port; the answer goes back that way, and the session continues
//! on the frontend's UDP socket like one signaled over HTTP ([`nethernet::open`]).
//!
//! Every discovery packet is `HMAC-SHA256(payload) ‖ AES-256-ECB(payload, PKCS#7)` with the key
//! `SHA-256(0xdeadbeef as u64 LE)`. The payload is `length u16, id u16, sender u64, version u64`
//! (little-endian) and the body. Clients of discovery version 1 send their signals in reliable
//! packets, acknowledged and repeated until acknowledged.
//!
//! One task owns the socket and all state ([`Lan`]); with the setting off nothing of it exists.
//! The format follows the descriptions of nethernet-spec and go-nethernet (MIT, df-mc); no code
//! is taken from them.

use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};
use hmac::Mac;
use hybrid_platform::net::UdpSocket;
use hybrid_platform::time::{Duration, Instant};
use sha2::Digest;

use crate::nethernet::{self, Hub};
use crate::raknet::PerNetwork;
use crate::session::Shared;
use crate::version::Version;

const REQUEST: u16 = 0;
const RESPONSE: u16 = 1;
const MESSAGE: u16 = 2;
const RELIABLE: u16 = 3;
const ACKNOWLEDGEMENT: u16 = 4;
/// Discovery version the server speaks (reliable packets).
const DISCOVERY_VERSION: u64 = 1;
/// Version of the server data in responses.
const SERVER_DATA_VERSION: u8 = 7;
/// Connection type of the server data: NetherNet.
const CONNECTION_TYPE: i32 = 4;
/// A message's declared length counts at most this much data (its header is 32 bytes).
const MESSAGE_HEADER: usize = 32;
const MAX_DECLARED_DATA: usize = 1140;
const CHECKSUM: usize = 32;
const BLOCK: usize = 16;
/// Largest datagram taken (an offer with its candidates is a few KiB).
const MAX_DATAGRAM: usize = 16 << 10;
/// Packets per network (IPv4 /24, IPv6 /64) and second; every console of a home shares one.
const PACKETS_PER_NETWORK: u32 = 200;
/// Packets per second in total; further ones are dropped before they are decrypted.
const PACKETS_PER_SECOND: u32 = 2000;
/// Offers per network in [`OFFER_WINDOW`].
const OFFERS_PER_NETWORK: u32 = 20;
const OFFER_WINDOW: Duration = Duration::from_secs(10);
/// Waits before each repeat of an unacknowledged reliable packet (then it is given up).
const RESEND: [Duration; 7] = [
    Duration::from_millis(100),
    Duration::from_millis(200),
    Duration::from_millis(400),
    Duration::from_millis(500),
    Duration::from_millis(500),
    Duration::from_millis(500),
    Duration::from_millis(500),
];
/// Reliable packets repeated at the same time.
const MAX_RESENDS: usize = 256;
/// How long a received reliable packet is remembered to drop its repeats, and how many are.
const RECEIVED_TTL: Duration = Duration::from_secs(15);
const MAX_RECEIVED: usize = 1024;
/// How long one encoded response is reused.
const RESPONSE_TTL: Duration = Duration::from_secs(1);
/// Binding attempts (a restart's previous process may still hold the port) and their spacing.
const BIND_ATTEMPTS: u32 = 30;
const BIND_RETRY: Duration = Duration::from_secs(1);
/// `CONNECTERROR` codes.
const ERROR_CONNECT_REQUEST: u16 = 6;
const ERROR_IGNORED: u16 = 16;

/// Whether `ip` is a private address: RFC 1918, IPv4 link-local, IPv6 unique local and
/// link-local, and loopback. Only offers from these may join without an Xbox Live identity.
pub(crate) fn is_private(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local() || v4.is_loopback(),
        IpAddr::V6(v6) => v6.is_unique_local() || v6.is_unicast_link_local() || v6.is_loopback(),
    }
}

/// The discovery encryption and checksum.
pub(crate) struct Codec {
    aes: aes::Aes256,
    mac: hmac::Hmac<sha2::Sha256>,
}

impl Codec {
    pub(crate) fn new() -> Option<Self> {
        let key: [u8; 32] = sha2::Sha256::digest(0xdead_beef_u64.to_le_bytes()).into();
        Some(Self {
            aes: aes::Aes256::new(GenericArray::from_slice(&key)),
            mac: <hmac::Hmac<sha2::Sha256> as hmac::KeyInit>::new_from_slice(&key).ok()?,
        })
    }

    /// The payload of `datagram` in `out`; `false` for a malformed or forged one.
    pub(crate) fn open(&self, datagram: &[u8], out: &mut Vec<u8>) -> bool {
        let (Some(checksum), Some(body)) = (datagram.get(..CHECKSUM), datagram.get(CHECKSUM..))
        else {
            return false;
        };
        if body.is_empty() || !body.len().is_multiple_of(BLOCK) {
            return false;
        }
        out.clear();
        out.extend_from_slice(body);
        for block in out.as_chunks_mut::<BLOCK>().0 {
            self.aes.decrypt_block(GenericArray::from_mut_slice(block));
        }
        let pad = usize::from(out.last().copied().unwrap_or(0));
        let Some(keep) = out.len().checked_sub(pad) else {
            return false;
        };
        let padding_ok = (1..=BLOCK).contains(&pad)
            && out
                .get(keep..)
                .is_some_and(|p| p.iter().all(|&b| usize::from(b) == pad));
        if !padding_ok {
            return false;
        }
        out.truncate(keep);
        let mut mac = self.mac.clone();
        mac.update(out);
        mac.verify_slice(checksum).is_ok()
    }

    /// The datagram of `payload` in `out`.
    pub(crate) fn seal(&self, payload: &[u8], out: &mut Vec<u8>) {
        out.clear();
        let mut mac = self.mac.clone();
        mac.update(payload);
        out.extend_from_slice(&mac.finalize().into_bytes());
        out.extend_from_slice(payload);
        let pad = BLOCK.saturating_sub(payload.len() % BLOCK);
        out.resize(
            out.len().saturating_add(pad),
            u8::try_from(pad).unwrap_or(0),
        );
        if let Some(body) = out.get_mut(CHECKSUM..) {
            for block in body.as_chunks_mut::<BLOCK>().0 {
                self.aes.encrypt_block(GenericArray::from_mut_slice(block));
            }
        }
    }
}

/// The header of a payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Header {
    pub id: u16,
    pub sender: u64,
    pub version: u64,
}

/// A decoded packet (the body borrows the payload).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Packet<'a> {
    Request,
    Message {
        recipient: u64,
        data: &'a [u8],
    },
    Reliable {
        recipient: u64,
        nonce: u64,
        sequence: u64,
        sender: u64,
        data: &'a [u8],
    },
    Acknowledgement {
        recipient: u64,
        nonce: u64,
        sequence: u64,
    },
    /// Responses of other servers and unknown packets.
    Other,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        b.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(
        b.get(at..at.checked_add(8)?)?.try_into().ok()?,
    ))
}

/// The header and body of a payload; the declared length may count the length field or not.
fn split(payload: &[u8]) -> Option<(Header, &[u8])> {
    let declared = usize::from(u16_at(payload, 0)?);
    if payload.len() < declared {
        return None;
    }
    let header = Header {
        id: u16_at(payload, 2)?,
        sender: u64_at(payload, 4)?,
        version: u64_at(payload, 12)?,
    };
    Some((header, payload.get(20..)?))
}

/// A message body: the recipient and the data (all of the rest: the declared length is capped).
fn message(body: &[u8]) -> Option<(u64, &[u8])> {
    Some((u64_at(body, 0)?, body.get(12..)?))
}

/// Decodes a payload.
pub(crate) fn parse(payload: &[u8]) -> Option<(Header, Packet<'_>)> {
    let (header, body) = split(payload)?;
    let packet = match header.id {
        REQUEST => Packet::Request,
        MESSAGE => {
            let (recipient, data) = message(body)?;
            Packet::Message { recipient, data }
        }
        RELIABLE => {
            let (inner, inner_body) = split(body.get(24..)?)?;
            if inner.id != MESSAGE {
                return None;
            }
            let (recipient, data) = message(inner_body)?;
            if recipient != u64_at(body, 0)? {
                return None;
            }
            Packet::Reliable {
                recipient,
                nonce: u64_at(body, 8)?,
                sequence: u64_at(body, 16)?,
                sender: inner.sender,
                data,
            }
        }
        ACKNOWLEDGEMENT => Packet::Acknowledgement {
            recipient: u64_at(body, 0)?,
            nonce: u64_at(body, 8)?,
            sequence: u64_at(body, 16)?,
        },
        _ => Packet::Other,
    };
    Some((header, packet))
}

/// Appends a payload: the header, then what `body` writes. `declared`: the length to declare,
/// or `None` for the whole payload.
fn payload(
    out: &mut Vec<u8>,
    id: u16,
    sender: u64,
    declared: Option<usize>,
    body: impl FnOnce(&mut Vec<u8>),
) {
    let start = out.len();
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&id.to_le_bytes());
    out.extend_from_slice(&sender.to_le_bytes());
    out.extend_from_slice(&DISCOVERY_VERSION.to_le_bytes());
    body(out);
    let length = declared.unwrap_or(out.len().saturating_sub(start));
    let length = u16::try_from(length).unwrap_or(u16::MAX).to_le_bytes();
    if let Some(field) = out.get_mut(start..start.saturating_add(2)) {
        field.copy_from_slice(&length);
    }
}

/// Appends a message payload (`text` to `recipient`).
fn message_payload(out: &mut Vec<u8>, sender: u64, recipient: u64, text: &str) {
    let declared = text.len().min(MAX_DECLARED_DATA);
    payload(
        out,
        MESSAGE,
        sender,
        Some(MESSAGE_HEADER.saturating_add(declared)),
        |out| {
            out.extend_from_slice(&recipient.to_le_bytes());
            out.extend_from_slice(&u32::try_from(declared).unwrap_or(0).to_le_bytes());
            out.extend_from_slice(text.as_bytes());
        },
    );
}

/// What a response advertises.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ServerData {
    pub name: String,
    pub level: String,
    pub players: u32,
    pub max_players: u32,
}

fn varuint(out: &mut Vec<u8>, mut v: u32) {
    while v >= 0x80 {
        out.push(u8::try_from(v & 0x7f).unwrap_or(0) | 0x80);
        v >>= 7;
    }
    out.push(u8::try_from(v).unwrap_or(0));
}

fn varint(out: &mut Vec<u8>, v: i32) {
    varuint(out, (v << 1).cast_unsigned() ^ (v >> 31).cast_unsigned());
}

fn string(out: &mut Vec<u8>, s: &str) {
    varuint(out, u32::try_from(s.len()).unwrap_or(0));
    out.extend_from_slice(s.as_bytes());
}

impl ServerData {
    /// The binary server data (version 7).
    pub(crate) fn encode(&self, out: &mut Vec<u8>) {
        let latest = Version::latest();
        let count = |n: u32| i32::try_from(n).unwrap_or(i32::MAX);
        out.push(SERVER_DATA_VERSION);
        string(out, &self.name);
        varint(out, latest.protocol);
        string(out, latest.name());
        string(out, &self.level);
        varint(out, count(self.players));
        varint(out, count(self.max_players));
        varint(out, 0); // game type: survival
        out.push(0); // editor world
        out.push(0); // hardcore
        out.push(1); // accepts Xbox Live logins
        out.push(1); // accepts self-signed logins (private addresses only, see `is_private`)
        string(out, ""); // nonce
        varint(out, CONNECTION_TYPE);
    }
}

/// A signal of the NetherNet negotiation (`TYPE CONNECTION-ID DATA`).
pub(crate) fn signal(data: &[u8]) -> Option<(&str, u64, &str)> {
    let text = std::str::from_utf8(data).ok()?;
    let mut parts = text.splitn(3, ' ');
    let kind = parts.next()?;
    let id = parts.next()?.parse().ok()?;
    Some((kind, id, parts.next()?))
}

/// A reliable packet waiting for its acknowledgement.
struct Resend {
    key: (u64, u64, u64),
    to: SocketAddr,
    datagram: Vec<u8>,
    repeats: usize,
    due: Instant,
}

/// The discovery socket and all its state (owned by its task).
struct Lan {
    socket: UdpSocket,
    codec: Codec,
    /// The server's network id (the sender id of its packets).
    id: u64,
    nonce: u64,
    sequence: u64,
    shared: Arc<Shared>,
    hub: Arc<Hub>,
    game: Arc<UdpSocket>,
    packets: PerNetwork,
    offers: PerNetwork,
    /// Start of the current second and the packets taken in it.
    total: (Instant, u32),
    /// Received reliable packets by (sender, nonce, sequence); keyed by client-chosen values,
    /// so with the default keyed hasher.
    received: HashMap<(u64, u64, u64), Instant>,
    resends: VecDeque<Resend>,
    /// The encoded response and when it was made.
    response: Option<(Vec<u8>, Instant)>,
    payload: Vec<u8>,
    scratch: Vec<u8>,
    out: Vec<u8>,
}

/// Answers LAN discovery on `bind` until the frontend stops.
pub(crate) async fn run(
    bind: SocketAddr,
    shared: Arc<Shared>,
    hub: Arc<Hub>,
    game: Arc<UdpSocket>,
) {
    let mut attempt = 0u32;
    let socket = loop {
        match hybrid_platform::net::bind_udp(bind).await {
            Ok(s) => break s,
            Err(e) if attempt.saturating_add(1) >= BIND_ATTEMPTS => {
                log::warn!(
                    "Bedrock LAN discovery cannot listen on UDP {bind}: {e}; the server is not shown in \"Friends → LAN Games\""
                );
                return;
            }
            Err(_) => {
                attempt = attempt.saturating_add(1);
                tokio::time::sleep(BIND_RETRY).await;
            }
        }
    };
    let Some(codec) = Codec::new() else {
        return;
    };
    log::info!("Bedrock LAN discovery on UDP {bind}");
    let now = hybrid_platform::time::now();
    let mut lan = Lan {
        socket,
        codec,
        id: u64::from_ne_bytes(hybrid_net::rand_bytes()),
        nonce: u64::from_ne_bytes(hybrid_net::rand_bytes()),
        sequence: 0,
        shared,
        hub,
        game,
        packets: PerNetwork::new(Duration::from_secs(1), PACKETS_PER_NETWORK, now),
        offers: PerNetwork::new(OFFER_WINDOW, OFFERS_PER_NETWORK, now),
        total: (now, 0),
        received: HashMap::new(),
        resends: VecDeque::new(),
        response: None,
        payload: Vec::with_capacity(MAX_DATAGRAM),
        scratch: Vec::new(),
        out: Vec::new(),
    };
    let mut buf = vec![0u8; MAX_DATAGRAM.saturating_add(1)];
    loop {
        let due = lan.resends.iter().map(|r| r.due).min();
        let received = match due {
            Some(due) => {
                let wait = due.saturating_duration_since(hybrid_platform::time::now());
                tokio::time::timeout(wait, lan.socket.recv_from(&mut buf))
                    .await
                    .ok()
            }
            None => Some(lan.socket.recv_from(&mut buf).await),
        };
        match received {
            Some(Ok((n, from))) if n <= MAX_DATAGRAM => {
                if let Some(datagram) = buf.get(..n) {
                    lan.handle(datagram, from, hybrid_platform::time::now())
                        .await;
                }
            }
            // A failed send to a peer may show up as a receive error.
            Some(Err(_)) => tokio::time::sleep(Duration::from_millis(10)).await,
            Some(Ok(_)) | None => {}
        }
        lan.resend(hybrid_platform::time::now()).await;
    }
}

impl Lan {
    /// Whether the limits take one more packet from `ip`.
    fn admit(&mut self, ip: IpAddr, now: Instant) -> bool {
        if now.saturating_duration_since(self.total.0) >= Duration::from_secs(1) {
            self.total = (now, 0);
        }
        if self.total.1 >= PACKETS_PER_SECOND {
            return false;
        }
        self.total.1 = self.total.1.saturating_add(1);
        self.packets.allow(ip, now)
    }

    async fn handle(&mut self, datagram: &[u8], from: SocketAddr, now: Instant) {
        if !self.admit(from.ip(), now) {
            return;
        }
        let mut payload = std::mem::take(&mut self.payload);
        if self.codec.open(datagram, &mut payload)
            && let Some((header, packet)) = parse(&payload)
            && header.sender != self.id
        {
            self.packet(header, packet, from, now).await;
        }
        self.payload = payload;
    }

    async fn packet(&mut self, header: Header, packet: Packet<'_>, from: SocketAddr, now: Instant) {
        match packet {
            Packet::Request => self.respond(from, now).await,
            Packet::Message { recipient, data } if recipient == self.id => {
                self.signal(data, header.sender, from, header.version != 0, now)
                    .await;
            }
            Packet::Reliable {
                recipient,
                nonce,
                sequence,
                sender,
                data,
            } if recipient == self.id
                && header.version != 0
                && sequence != 0
                && sender == header.sender =>
            {
                self.scratch.clear();
                payload(&mut self.scratch, ACKNOWLEDGEMENT, self.id, None, |out| {
                    out.extend_from_slice(&sender.to_le_bytes());
                    out.extend_from_slice(&nonce.to_le_bytes());
                    out.extend_from_slice(&sequence.to_le_bytes());
                });
                self.send(from).await;
                if self.first((sender, nonce, sequence), now) {
                    self.signal(data, sender, from, true, now).await;
                }
            }
            Packet::Acknowledgement {
                recipient,
                nonce,
                sequence,
            } if recipient == self.id => {
                let key = (header.sender, nonce, sequence);
                self.resends.retain(|r| r.key != key);
            }
            _ => {}
        }
    }

    /// Seals `self.scratch` and sends it to `to`.
    async fn send(&mut self, to: SocketAddr) {
        self.codec.seal(&self.scratch, &mut self.out);
        let _ = self.socket.send_to(&self.out, to).await;
    }

    /// Whether the reliable packet `key` arrives for the first time.
    fn first(&mut self, key: (u64, u64, u64), now: Instant) -> bool {
        if self.received.contains_key(&key) {
            return false;
        }
        if self.received.len() >= MAX_RECEIVED {
            self.received
                .retain(|_, at| now.saturating_duration_since(*at) < RECEIVED_TTL);
            if self.received.len() >= MAX_RECEIVED
                && let Some(oldest) = self
                    .received
                    .iter()
                    .min_by_key(|(_, at)| **at)
                    .map(|(k, _)| *k)
            {
                self.received.remove(&oldest);
            }
        }
        self.received.insert(key, now);
        true
    }

    async fn respond(&mut self, to: SocketAddr, now: Instant) {
        let fresh = self
            .response
            .as_ref()
            .is_some_and(|(_, at)| now.saturating_duration_since(*at) < RESPONSE_TTL);
        if !fresh {
            let (motd, players, max_players) = self.shared.status.values();
            let data = ServerData {
                name: motd
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(64)
                    .collect(),
                level: self.shared.config.world_name.chars().take(64).collect(),
                players,
                max_players,
            };
            let mut binary = Vec::new();
            data.encode(&mut binary);
            let hex = binary.iter().fold(String::new(), |mut s, b| {
                let _ = write!(s, "{b:02x}");
                s
            });
            self.scratch.clear();
            payload(&mut self.scratch, RESPONSE, self.id, None, |out| {
                out.extend_from_slice(&u32::try_from(hex.len()).unwrap_or(0).to_le_bytes());
                out.extend_from_slice(hex.as_bytes());
            });
            let mut datagram = Vec::new();
            self.codec.seal(&self.scratch, &mut datagram);
            self.response = Some((datagram, now));
        }
        if let Some((datagram, _)) = &self.response {
            let _ = self.socket.send_to(datagram, to).await;
        }
    }

    /// Handles a signal of `peer`; answers go back to `to`, in reliable packets if `reliable`.
    async fn signal(
        &mut self,
        data: &[u8],
        peer: u64,
        to: SocketAddr,
        reliable: bool,
        now: Instant,
    ) {
        let Some(("CONNECTREQUEST", connection, sdp)) = signal(data) else {
            // The client's candidates are not needed: the server is ICE-lite and answers the
            // client's checks wherever they come from.
            return;
        };
        if !self.offers.allow(to.ip(), now) {
            self.send_signal(
                peer,
                to,
                reliable,
                &format!("CONNECTERROR {connection} {ERROR_IGNORED}"),
            )
            .await;
            return;
        }
        let opened = self
            .candidate(to)
            .ok_or_else(|| (503, "no local address reaches the client".to_owned()))
            .and_then(|candidate| {
                let signal = nethernet::Signal::Discovery {
                    private: is_private(to.ip()),
                };
                let (shared, hub) = (&self.shared, &self.hub);
                let answer = nethernet::open(sdp, to, candidate, signal, shared, hub, &self.game)?;
                Ok((answer, candidate))
            });
        match opened {
            Ok((answer, candidate)) => {
                self.send_signal(
                    peer,
                    to,
                    reliable,
                    &format!("CONNECTRESPONSE {connection} {answer}"),
                )
                .await;
                let ufrag = answer
                    .lines()
                    .find_map(|l| l.strip_prefix("a=ice-ufrag:"))
                    .unwrap_or_default()
                    .trim();
                let text = format!(
                    "CANDIDATEADD {connection} candidate:0 1 udp 2130706431 {} {} typ host generation 0 ufrag {ufrag} network-id 0 network-cost 0",
                    candidate.ip(),
                    candidate.port()
                );
                self.send_signal(peer, to, reliable, &text).await;
            }
            Err((_, why)) => {
                log::info!(
                    "Bedrock NetherNet LAN offer from {} refused: {why}",
                    hybrid_net::logged_addr(to, self.shared.config.log_ips)
                );
                self.send_signal(
                    peer,
                    to,
                    reliable,
                    &format!("CONNECTERROR {connection} {ERROR_CONNECT_REQUEST}"),
                )
                .await;
            }
        }
    }

    /// The server's candidate for a client at `client`: the game socket's address, or when that
    /// is unspecified, the local address the system routes to the client from.
    fn candidate(&self, client: SocketAddr) -> Option<SocketAddr> {
        let game = self.game.local_addr().ok()?;
        if !game.ip().is_unspecified() {
            return Some(game);
        }
        let client = SocketAddr::new(client.ip().to_canonical(), client.port());
        let any = match client {
            SocketAddr::V4(_) => SocketAddr::from(([0, 0, 0, 0], 0)),
            SocketAddr::V6(_) => SocketAddr::from(([0u16; 8], 0)),
        };
        // Connecting a UDP socket sends nothing; it only picks the route.
        let probe = hybrid_platform::net::blocking::bind_udp(any).ok()?;
        probe.connect(client).ok()?;
        let ip = probe.local_addr().ok()?.ip();
        (!ip.is_unspecified()).then_some(SocketAddr::new(ip, game.port()))
    }

    async fn send_signal(&mut self, peer: u64, to: SocketAddr, reliable: bool, text: &str) {
        self.scratch.clear();
        if !reliable {
            message_payload(&mut self.scratch, self.id, peer, text);
            self.send(to).await;
            return;
        }
        self.sequence = self.sequence.wrapping_add(1).max(1);
        let (id, nonce, sequence) = (self.id, self.nonce, self.sequence);
        payload(&mut self.scratch, RELIABLE, id, None, |out| {
            out.extend_from_slice(&peer.to_le_bytes());
            out.extend_from_slice(&nonce.to_le_bytes());
            out.extend_from_slice(&sequence.to_le_bytes());
            message_payload(out, id, peer, text);
        });
        self.send(to).await;
        if self.resends.len() >= MAX_RESENDS {
            self.resends.pop_front();
        }
        self.resends.push_back(Resend {
            key: (peer, nonce, sequence),
            to,
            datagram: self.out.clone(),
            repeats: 0,
            due: hybrid_platform::time::now()
                .checked_add(RESEND[0])
                .unwrap_or_else(hybrid_platform::time::now),
        });
    }

    /// Repeats the reliable packets that are due; drops those repeated often enough.
    async fn resend(&mut self, now: Instant) {
        let mut i = 0;
        while let Some(r) = self.resends.get_mut(i) {
            if r.due > now {
                i = i.saturating_add(1);
                continue;
            }
            let _ = self.socket.send_to(&r.datagram, r.to).await;
            r.repeats = r.repeats.saturating_add(1);
            match RESEND.get(r.repeats) {
                Some(wait) => {
                    r.due = now.checked_add(*wait).unwrap_or(now);
                    i = i.saturating_add(1);
                }
                None => {
                    self.resends.remove(i);
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, reason = "tests build input by hand")]
mod tests {
    use super::*;

    #[test]
    fn private_addresses() {
        for ip in [
            "192.168.2.17",
            "10.0.0.1",
            "172.16.5.4",
            "169.254.1.1",
            "127.0.0.1",
            "fd00::1",
            "fe80::1",
            "::ffff:192.168.0.2",
        ] {
            assert!(is_private(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "8.8.8.8",
            "100.64.0.1",
            "172.32.0.1",
            "2001:db8::1",
            "::ffff:1.2.3.4",
        ] {
            assert!(!is_private(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn seal_and_open() {
        let codec = Codec::new().unwrap();
        for len in [0usize, 1, 15, 16, 17, 100] {
            let payload: Vec<u8> = (0..len).map(|i| u8::try_from(i % 251).unwrap()).collect();
            let mut sealed = Vec::new();
            codec.seal(&payload, &mut sealed);
            assert_eq!((sealed.len() - CHECKSUM) % BLOCK, 0);
            let mut opened = Vec::new();
            assert!(codec.open(&sealed, &mut opened));
            assert_eq!(opened, payload);
            sealed[CHECKSUM + 1] ^= 1;
            assert!(!codec.open(&sealed, &mut opened));
        }
        let mut opened = Vec::new();
        assert!(!codec.open(&[0; 31], &mut opened));
        assert!(!codec.open(&[0; 40], &mut opened));
    }

    /// A request as a client encodes it, with both length conventions (with and without the
    /// length field).
    #[test]
    fn request_lengths() {
        let codec = Codec::new().unwrap();
        for declared in [20u16, 18] {
            let mut p = declared.to_le_bytes().to_vec();
            p.extend_from_slice(&REQUEST.to_le_bytes());
            p.extend_from_slice(&0x1020_3040_5060_7080u64.to_le_bytes());
            p.extend_from_slice(&[0; 8]);
            let mut sealed = Vec::new();
            codec.seal(&p, &mut sealed);
            let mut opened = Vec::new();
            assert!(codec.open(&sealed, &mut opened));
            let (header, packet) = parse(&opened).unwrap();
            assert_eq!(header.sender, 0x1020_3040_5060_7080);
            assert_eq!(packet, Packet::Request);
        }
        let mut short = 30u16.to_le_bytes().to_vec();
        short.extend_from_slice(&[0; 18]);
        assert!(parse(&short).is_none());
    }

    #[test]
    fn messages_round_trip_with_a_capped_declared_length() {
        let text = format!("CONNECTREQUEST 7 {}", "a".repeat(2000));
        let mut p = Vec::new();
        message_payload(&mut p, 1, 2, &text);
        assert_eq!(
            usize::from(u16_at(&p, 0).unwrap()),
            MESSAGE_HEADER + MAX_DECLARED_DATA
        );
        let (header, packet) = parse(&p).unwrap();
        assert_eq!(header.id, MESSAGE);
        assert_eq!(
            packet,
            Packet::Message {
                recipient: 2,
                data: text.as_bytes()
            }
        );
        assert_eq!(signal(text.as_bytes()).unwrap().1, 7);
    }

    #[test]
    fn server_data_layout() {
        let mut out = Vec::new();
        ServerData {
            name: "A".into(),
            level: "W".into(),
            players: 3,
            max_players: 20,
        }
        .encode(&mut out);
        let latest = Version::latest();
        let mut expected = vec![7, 1, b'A'];
        varint(&mut expected, latest.protocol);
        string(&mut expected, latest.name());
        expected.extend_from_slice(&[1, b'W', 6, 40, 0, 0, 0, 1, 1, 0, 8]);
        assert_eq!(out, expected);
        let mut v = Vec::new();
        varint(&mut v, -1);
        assert_eq!(v, [1]);
    }
}
