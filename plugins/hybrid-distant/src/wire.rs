//! The Distant Horizons plugin messages (protocol 17, the mod's 3.4 releases) on the channel
//! [`CHANNEL`]: every message is the protocol version (`i16`), the message id (`u16`) and the
//! body, big-endian; strings are a `u16` byte length and UTF-8. The client closes its session on
//! any message that does not decode to its exact length, so writers here are exact.

/// The channel of every message, both ways.
pub const CHANNEL: &str = "distant_horizons:msg";
/// The protocol version this plugin speaks.
pub const PROTOCOL: i16 = 17;

/// Message ids.
pub mod id {
    /// Ends the mod's session on the connection (both ways).
    pub const CLOSE: u16 = 1;
    /// The level key of a dimension (to the client).
    pub const LEVEL_INIT: u16 = 2;
    /// Asks for the level key of a dimension (from the client).
    pub const REQUEST_LEVEL_INIT: u16 = 3;
    /// The session settings (both ways).
    pub const SESSION_CONFIG: u16 = 4;
    /// Gives up a request (from the client).
    pub const CANCEL: u16 = 5;
    /// A request failed (to the client).
    pub const EXCEPTION: u16 = 6;
    /// Asks for the terrain of a section (from the client).
    pub const REQUEST: u16 = 7;
    /// Answers a request (to the client).
    pub const RESPONSE: u16 = 8;
    /// Terrain that changed (to the client).
    pub const PARTIAL_UPDATE: u16 = 9;
    /// A slice of encoded terrain, sent before the message that uses it (to the client).
    pub const SPLIT: u16 = 10;
}

/// Kinds of [`id::EXCEPTION`].
pub mod exception {
    /// Too many requests: the client pauses and asks again.
    pub const RATE_LIMITED: i32 = 0;
    /// Too far away: the client asks again later.
    pub const OUT_OF_RANGE: i32 = 1;
    /// Refused: the client does not ask for this section again in this session.
    pub const REJECTED: i32 = 2;
    /// Only finer sections are served: the client asks for the four quarters.
    pub const REQUIRES_SPLITTING: i32 = 3;
}

/// The finest section detail level: one block per column, 64×64 blocks (4×4 chunks).
pub const BLOCK_DETAIL: u8 = 6;
/// Columns per section side.
pub const WIDTH: usize = 64;
/// The largest slice of encoded terrain per message (below the 1 MiB plugin message limit).
pub const SPLIT_SIZE: usize = 1_000_000;

/// A message from the client.
#[derive(Debug, PartialEq, Eq)]
pub enum Incoming {
    /// The client ended its session.
    Close,
    /// The client asks for the level key of the dimension it is in.
    RequestLevelInit { dimension: String },
    /// The client's session settings.
    SessionConfig(SessionConfig),
    /// The client gave up a request.
    Cancel { request: i32 },
    /// The client asks for a section's terrain; with `since` (milliseconds, server clock) only
    /// when it changed after that.
    Request {
        request: i32,
        level: String,
        section: Section,
        since: Option<i64>,
    },
}

/// Why a message from the client is not handled.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// Another protocol version (the client's).
    Version(i16),
    /// It does not decode, or is a message the server does not take.
    Malformed,
}

/// The session settings both sides send; the server's are the ones in force.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionConfig {
    /// The generation plan: 0 surface then chunks, 1 surface only, 2 chunks only, 3 off.
    pub plan: u8,
    /// How far sections are asked for, in chunks.
    pub max_request_distance: i32,
    /// The centre of the area sections are asked for in, chunk X.
    pub bounds_x: i32,
    /// Its chunk Z.
    pub bounds_z: i32,
    /// Its radius in chunks; 0 = no bound.
    pub bounds_radius: i32,
    /// Requests per second and in flight.
    pub request_rate: i32,
    /// Whether changed terrain is pushed.
    pub updates: bool,
    /// How far changed terrain is pushed, in chunks.
    pub update_distance: i32,
    /// Whether the client asks whether terrain it has changed.
    pub sync: bool,
    /// How far it asks that, in chunks.
    pub sync_distance: i32,
    /// Those requests per second and in flight.
    pub sync_rate: i32,
    /// Kilobytes per second to the client; 0 = no limit.
    pub bandwidth: i32,
}

/// Generation plans of [`SessionConfig::plan`].
pub mod plan {
    /// Only whole chunks.
    pub const CHUNKS_ONLY: u8 = 2;
    /// Nothing is asked for.
    pub const DISABLED: u8 = 3;
}

impl SessionConfig {
    /// The settings in force for a client: the server's, limited by the client's own (`self`
    /// is the server's).
    #[must_use]
    pub fn combine(&self, client: &SessionConfig) -> SessionConfig {
        let bandwidth = match (self.bandwidth, client.bandwidth) {
            (0, c) => c,
            (s, 0) => s,
            (s, c) => s.min(c),
        };
        SessionConfig {
            plan: if client.plan == plan::DISABLED || self.plan == plan::DISABLED {
                plan::DISABLED
            } else {
                self.plan
            },
            max_request_distance: self.max_request_distance.min(client.max_request_distance),
            bounds_x: self.bounds_x,
            bounds_z: self.bounds_z,
            bounds_radius: self.bounds_radius,
            request_rate: self.request_rate.min(client.request_rate).max(1),
            updates: self.updates && client.updates,
            update_distance: self.update_distance.min(client.update_distance),
            sync: self.sync && client.sync,
            sync_distance: self.sync_distance.min(client.sync_distance),
            sync_rate: self.sync_rate.min(client.sync_rate).max(1),
            bandwidth,
        }
    }

    fn read(r: &mut Reader<'_>) -> Option<SessionConfig> {
        Some(SessionConfig {
            plan: r.u8()?,
            max_request_distance: r.i32()?,
            bounds_x: r.i32()?,
            bounds_z: r.i32()?,
            bounds_radius: r.i32()?,
            request_rate: r.i32()?,
            updates: r.bool()?,
            update_distance: r.i32()?,
            sync: r.bool()?,
            sync_distance: r.i32()?,
            sync_rate: r.i32()?,
            bandwidth: r.i32()?,
        })
    }

    fn write(&self, w: &mut Writer) {
        w.u8(self.plan);
        w.i32(self.max_request_distance);
        w.i32(self.bounds_x);
        w.i32(self.bounds_z);
        w.i32(self.bounds_radius);
        w.i32(self.request_rate);
        w.bool(self.updates);
        w.i32(self.update_distance);
        w.bool(self.sync);
        w.i32(self.sync_distance);
        w.i32(self.sync_rate);
        w.i32(self.bandwidth);
    }
}

/// A section position: detail level and section X/Z at that level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Section {
    /// The detail level ([`BLOCK_DETAIL`] is the finest).
    pub detail: u8,
    /// Section X.
    pub x: i32,
    /// Section Z.
    pub z: i32,
}

impl Section {
    /// The block-detail section holding a chunk.
    pub fn of_chunk(cx: i32, cz: i32) -> Section {
        Section {
            detail: BLOCK_DETAIL,
            x: cx >> 2,
            z: cz >> 2,
        }
    }

    /// Packs it: detail in bits 0 to 7, X in 8 to 35, Z in 36 to 63.
    pub fn pack(self) -> i64 {
        let x = i64::from(self.x) & 0xFFF_FFFF;
        let z = i64::from(self.z) & 0xFFF_FFFF;
        i64::from(self.detail) | (x << 8) | (z << 36)
    }

    /// Unpacks [`Section::pack`].
    pub fn unpack(packed: i64) -> Section {
        let sign28 = |v: i64| i32::try_from(((v & 0xFFF_FFFF) << 36) >> 36).unwrap_or(0);
        Section {
            detail: u8::try_from(packed & 0x7F).unwrap_or(0),
            x: sign28(packed >> 8),
            z: sign28(packed >> 36),
        }
    }

    /// Its width in blocks.
    fn width(self) -> i64 {
        1i64 << self.detail.min(40)
    }

    /// The distance in blocks from a position to the section's edge (0 inside), as the
    /// client measures it.
    pub fn distance(self, x: f64, z: f64) -> i64 {
        let width = self.width();
        let half = width / 2;
        let center_x = i64::from(self.x) * width + half;
        let center_z = i64::from(self.z) * width + half;
        let dx = (center_x - floor(x)).abs();
        let dz = (center_z - floor(z)).abs();
        (dx.max(dz) - half).max(0)
    }
}

/// `x` rounded down to a whole block.
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "positions are inside the world's ±30 million blocks"
)]
fn floor(x: f64) -> i64 {
    x.floor() as i64
}

/// Decodes a message from the client.
pub fn decode(data: &[u8]) -> Result<Incoming, Refused> {
    let mut r = Reader(data);
    let version = r.i16().ok_or(Refused::Malformed)?;
    if version != PROTOCOL {
        return Err(Refused::Version(version));
    }
    let message = match r.u16().ok_or(Refused::Malformed)? {
        id::CLOSE => r.string().map(|_| Incoming::Close),
        id::REQUEST_LEVEL_INIT => r
            .string()
            .map(|dimension| Incoming::RequestLevelInit { dimension }),
        id::SESSION_CONFIG => SessionConfig::read(&mut r).map(Incoming::SessionConfig),
        id::CANCEL => r.i32().map(|request| Incoming::Cancel { request }),
        id::REQUEST => (|| {
            let request = r.i32()?;
            let level = r.string()?;
            let section = Section::unpack(r.i64()?);
            let since = if r.bool()? { Some(r.i64()?) } else { None };
            Some(Incoming::Request {
                request,
                level,
                section,
                since,
            })
        })(),
        _ => None,
    };
    match message {
        Some(m) if r.0.is_empty() => Ok(m),
        _ => Err(Refused::Malformed),
    }
}

/// [`id::CLOSE`] with a reason.
pub fn close(reason: &str) -> Vec<u8> {
    let mut w = Writer::message(id::CLOSE);
    w.string(reason);
    w.0
}

/// [`id::LEVEL_INIT`]: the level key of a dimension and the server's clock.
pub fn level_init(dimension: &str, level: &str, now_millis: i64) -> Vec<u8> {
    let mut w = Writer::message(id::LEVEL_INIT);
    w.string(dimension);
    w.string("");
    w.string(level);
    w.i64(now_millis);
    w.0
}

/// [`id::SESSION_CONFIG`].
pub fn session_config(config: &SessionConfig) -> Vec<u8> {
    let mut w = Writer::message(id::SESSION_CONFIG);
    config.write(&mut w);
    w.0
}

/// [`id::EXCEPTION`] answering a request.
pub fn exception(request: i32, kind: i32, message: &str) -> Vec<u8> {
    let mut w = Writer::message(id::EXCEPTION);
    w.i32(request);
    w.i32(kind);
    w.string(message);
    w.0
}

/// [`id::RESPONSE`]: the terrain streamed as `buffer` before, or `None` when the client's is
/// up to date.
pub fn response(request: i32, buffer: Option<i32>) -> Vec<u8> {
    let mut w = Writer::message(id::RESPONSE);
    w.i32(request);
    w.bool(buffer.is_some());
    if let Some(buffer) = buffer {
        w.i32(buffer);
        // No beacon beams.
        w.i32(0);
    }
    w.0
}

/// [`id::PARTIAL_UPDATE`]: changed terrain of a level, streamed as `buffer` before.
pub fn partial_update(level: &str, buffer: i32) -> Vec<u8> {
    let mut w = Writer::message(id::PARTIAL_UPDATE);
    w.string(level);
    w.i32(buffer);
    w.i32(0);
    w.0
}

/// [`id::SPLIT`] messages carrying `data` as `buffer`, in order.
pub fn splits(buffer: i32, data: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut chunks = data.chunks(SPLIT_SIZE).peekable();
    if chunks.peek().is_none() {
        out.push(split(buffer, &[], true));
    }
    for (i, chunk) in chunks.enumerate() {
        out.push(split(buffer, chunk, i == 0));
    }
    out
}

fn split(buffer: i32, data: &[u8], first: bool) -> Vec<u8> {
    let mut w = Writer::message(id::SPLIT);
    w.i32(buffer);
    w.i32(i32::try_from(data.len()).unwrap_or(i32::MAX));
    w.0.extend_from_slice(data);
    w.bool(first);
    w.0
}

/// Reads big-endian values; `None` past the end.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|[b]| b)
    }

    fn bool(&mut self) -> Option<bool> {
        self.u8().map(|b| b != 0)
    }

    fn i16(&mut self) -> Option<i16> {
        self.take().map(i16::from_be_bytes)
    }

    fn u16(&mut self) -> Option<u16> {
        self.take().map(u16::from_be_bytes)
    }

    fn i32(&mut self) -> Option<i32> {
        self.take().map(i32::from_be_bytes)
    }

    fn i64(&mut self) -> Option<i64> {
        self.take().map(i64::from_be_bytes)
    }

    fn string(&mut self) -> Option<String> {
        let len = usize::from(self.u16()?);
        if self.0.len() < len {
            return None;
        }
        let (text, rest) = self.0.split_at(len);
        self.0 = rest;
        String::from_utf8(text.to_vec()).ok()
    }
}

/// Writes big-endian values.
#[derive(Debug, Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    /// A message: the protocol version and the id.
    fn message(id: u16) -> Writer {
        let mut w = Writer(Vec::with_capacity(64));
        w.0.extend_from_slice(&PROTOCOL.to_be_bytes());
        w.0.extend_from_slice(&id.to_be_bytes());
        w
    }

    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }

    pub fn bool(&mut self, v: bool) {
        self.0.push(u8::from(v));
    }

    pub fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }

    pub fn i64(&mut self, v: i64) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }

    /// A `u16` byte length and the bytes, cut to 65535 bytes at a character boundary.
    pub fn string(&mut self, v: &str) {
        let mut end = v.len().min(usize::from(u16::MAX));
        while !v.is_char_boundary(end) {
            end -= 1;
        }
        let text = v.get(..end).unwrap_or("");
        self.0
            .extend_from_slice(&u16::try_from(text.len()).unwrap_or(0).to_be_bytes());
        self.0.extend_from_slice(text.as_bytes());
    }

    /// An unsigned LEB128 varint of a 32-bit value.
    pub fn varint(&mut self, v: u32) {
        let mut v = v;
        while v >= 0x80 {
            self.0.push(u8::try_from(v & 0x7F).unwrap_or(0) | 0x80);
            v >>= 7;
        }
        self.0.push(u8::try_from(v).unwrap_or(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_pack_like_the_client() {
        for s in [
            Section {
                detail: 6,
                x: 0,
                z: 0,
            },
            Section {
                detail: 6,
                x: -1,
                z: 5,
            },
            Section {
                detail: 14,
                x: -134_217_728,
                z: 134_217_727,
            },
        ] {
            assert_eq!(Section::unpack(s.pack()), s);
        }
        assert_eq!(
            Section {
                detail: 6,
                x: 1,
                z: -1
            }
            .pack(),
            6 | 1 << 8 | 0xFFF_FFFF << 36
        );
        assert_eq!(
            Section::of_chunk(-1, 4),
            Section {
                detail: 6,
                x: -1,
                z: 1
            }
        );
    }

    #[test]
    fn a_session_config_decodes_exactly() {
        let mut data = vec![0, 17, 0, 4, 0];
        for v in [4096, 0, 0, 0, 20] {
            data.extend_from_slice(&i32::to_be_bytes(v));
        }
        data.push(1);
        data.extend_from_slice(&256i32.to_be_bytes());
        data.push(1);
        for v in [4096, 50, 500] {
            data.extend_from_slice(&i32::to_be_bytes(v));
        }
        let Ok(Incoming::SessionConfig(config)) = decode(&data) else {
            panic!("no session config");
        };
        assert_eq!(config.request_rate, 20);
        assert_eq!(config.bandwidth, 500);
        assert_eq!(session_config(&config), data);
        data.push(0);
        assert_eq!(decode(&data), Err(Refused::Malformed));
        assert_eq!(decode(&[0, 16, 0, 4]), Err(Refused::Version(16)));
    }

    #[test]
    fn bandwidth_zero_means_no_limit() {
        let server = SessionConfig {
            bandwidth: 0,
            ..SessionConfig::default()
        };
        let client = SessionConfig {
            bandwidth: 300,
            ..SessionConfig::default()
        };
        assert_eq!(server.combine(&client).bandwidth, 300);
        assert_eq!(client.combine(&server).bandwidth, 300);
    }
}
