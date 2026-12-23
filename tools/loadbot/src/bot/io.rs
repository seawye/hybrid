//! The connection's reading and writing: framing, compression and byte counters.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use hybrid_protocol::codec::Reader;
use hybrid_protocol::compress::Codec;
use hybrid_protocol::frame::{FrameDecoder, FrameEncoder};
use hybrid_protocol::{Packet, State, ids};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

use super::{BotResult, Conn};
use crate::Metrics;

/// Bytes read per `read` call.
const READ_CHUNK: usize = 16 * 1024;
/// Bytes read before the frames in them are handled: a bot that fell behind would otherwise
/// pull its whole socket backlog into its buffer and keep that memory.
const MAX_FILL: usize = 4 * READ_CHUNK;
/// Inflated bytes of a chunk packet: its position and heightmaps come first, the sections and
/// light after them are never read.
const CHUNK_PREFIX: usize = 4096;
/// Inflated bytes of a chunk packet read first: its id and position, enough to decide whether
/// its heightmaps are read too.
const CHUNK_PEEK: usize = 16;
/// Capacity of the inflate buffer kept after a large packet.
const KEEP_INFLATED: usize = 256 * 1024;

/// Inflates the compressed packets of the play state; chunk packets only as far as the bot
/// reads them, which saves most of the bots' CPU time at high player counts.
#[derive(Default)]
pub(super) struct Inflater {
    codec: Codec,
    stream: Option<flate2::Decompress>,
    head: Vec<u8>,
    full: Vec<u8>,
    /// The area whose chunks' heightmaps the bot reads (the ground it walks on, see
    /// [`GroundArea::wants`]): of the other chunks only the position is inflated.
    pub(super) ground: GroundArea,
}

/// Around which point and how far the bot reads the ground of the chunks.
#[derive(Default, Clone, Copy)]
pub(super) struct GroundArea {
    pub(super) home: (f64, f64),
    pub(super) reach: f64,
}

impl GroundArea {
    pub(super) const EVERYWHERE: Self = Self {
        home: (0.0, 0.0),
        reach: f64::INFINITY,
    };

    /// Whether the bot keeps the heightmaps of chunk `(cx, cz)`.
    pub(super) fn wants(self, (cx, cz): (i32, i32)) -> bool {
        (f64::from(cx) * 16.0 + 8.0 - self.home.0).abs() < self.reach
            && (f64::from(cz) * 16.0 + 8.0 - self.home.1).abs() < self.reach
    }
}

impl Inflater {
    /// The packet (`id` + body) of a compressed frame; a chunk packet may be cut after
    /// [`CHUNK_PREFIX`] bytes, or after its position outside the ground area.
    pub(super) fn packet(
        &mut self,
        zlib: &[u8],
        data_len: usize,
    ) -> hybrid_protocol::Result<&[u8]> {
        if data_len > CHUNK_PREFIX {
            let stream = self
                .stream
                .get_or_insert_with(|| flate2::Decompress::new(true));
            stream.reset(true);
            self.head.resize(CHUNK_PREFIX, 0);
            let peek = self.head.get_mut(..CHUNK_PEEK).unwrap_or_default();
            if stream
                .decompress(zlib, peek, flate2::FlushDecompress::None)
                .is_ok()
            {
                let mut n = usize::try_from(stream.total_out()).unwrap_or(0);
                let mut r = Reader::new(self.head.get(..n).unwrap_or_default());
                if r.varint().ok() == Some(ids::play::clientbound::LEVEL_CHUNK_WITH_LIGHT) {
                    if let (Ok(x), Ok(z)) = (r.i32(), r.i32())
                        && n == CHUNK_PEEK
                        && self.ground.wants((x, z))
                    {
                        let used = usize::try_from(stream.total_in()).unwrap_or(0);
                        let rest = self.head.get_mut(CHUNK_PEEK..).unwrap_or_default();
                        let more = zlib.get(used..).unwrap_or_default();
                        if stream
                            .decompress(more, rest, flate2::FlushDecompress::None)
                            .is_ok()
                        {
                            n = usize::try_from(stream.total_out()).unwrap_or(0);
                        }
                    }
                    return Ok(self.head.get(..n).unwrap_or_default());
                }
            }
        }
        if self.full.capacity() > KEEP_INFLATED {
            self.full = Vec::new();
        }
        self.codec.decompress(zlib, data_len, &mut self.full)?;
        Ok(&self.full)
    }
}

/// A set of play packet ids below 256 (the ids above are not in it).
pub(super) struct IdSet([u64; 4]);

impl IdSet {
    pub(super) const fn of(ids: &[i32]) -> Self {
        let mut bits = [0u64; 4];
        let mut i = 0;
        while i < ids.len() {
            let id = ids[i];
            if id >= 0 && id < 256 {
                bits[(id / 64) as usize] |= 1 << (id % 64);
            }
            i += 1;
        }
        Self(bits)
    }

    fn contains(&self, id: usize) -> bool {
        self.0
            .get(id / 64)
            .is_some_and(|word| word & (1 << (id % 64)) != 0)
    }
}

/// The length of the complete uncompressed frames at the start of `buf` whose packet id is not
/// in `read`, and their number. Stops at the first other frame: incomplete, compressed, with a
/// length prefix or id longer than two bytes, or one that is read; [`FrameDecoder::next_raw`]
/// takes that one with all its checks. `compressed`: the frames carry a data length (0 for an
/// uncompressed packet).
fn unread_frames(buf: &[u8], compressed: bool, read: &IdSet) -> (usize, u64) {
    let varint2 = |b: &[u8]| -> Option<(usize, usize)> {
        match *b {
            [b0, ..] if b0 < 0x80 => Some((usize::from(b0), 1)),
            [b0, b1, ..] if b1 < 0x80 => Some((usize::from(b0 & 0x7F) | usize::from(b1) << 7, 2)),
            _ => None,
        }
    };
    let (mut at, mut frames) = (0usize, 0u64);
    while let Some((len, header)) = buf.get(at..).and_then(varint2) {
        let start = at + header;
        let Some(body) = buf.get(start..start + len).filter(|b| !b.is_empty()) else {
            break;
        };
        let packet = match (compressed, body) {
            (false, _) => body,
            (true, [0, packet @ ..]) => packet,
            (true, _) => break,
        };
        match varint2(packet) {
            Some((id, _)) if !read.contains(id) && id < 256 => {}
            _ => break,
        }
        at = start + len;
        frames += 1;
    }
    (at, frames)
}

impl Conn {
    /// Skips the buffered frames of packets the bot does not read ([`unread_frames`]) without
    /// splitting and checking each like [`FrameDecoder::next_raw`]: at thousands of players
    /// nearly all packets are other players' moves, and that framing was most of the bots' CPU
    /// time. Returns the number of frames skipped.
    pub(super) fn skip_unread(&mut self, read: &IdSet) -> u64 {
        let compressed = self.encoder.threshold().is_some();
        let (bytes, frames) = unread_frames(self.decoder.pending(), compressed, read);
        self.decoder.consume(bytes);
        frames
    }

    pub(super) fn new(stream: TcpStream, metrics: Arc<Metrics>) -> Self {
        let mut decoder = FrameDecoder::new();
        decoder.set_limits(State::Play.limits());
        Self {
            stream,
            decoder,
            encoder: FrameEncoder::new(),
            out: Vec::new(),
            inflater: Inflater::default(),
            metrics,
            view: crate::views::ClientView::default(),
            later: Vec::new(),
        }
    }

    pub(crate) fn queue<P: Packet>(&mut self, packet: &P) -> BotResult<()> {
        self.encoder
            .packet(packet, &mut self.out)
            .map_err(|e| format!("encode {}: {e}", P::NAME))?;
        self.metrics.packets_out.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    pub(crate) fn queue_body(&mut self, body: &[u8]) -> BotResult<()> {
        self.encoder
            .body(body, &mut self.out)
            .map_err(|e| format!("encode: {e}"))?;
        self.metrics.packets_out.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    pub(super) async fn flush(&mut self) -> BotResult<()> {
        if self.out.is_empty() {
            return Ok(());
        }
        self.stream
            .write_all(&self.out)
            .await
            .map_err(|e| format!("write: {e}"))?;
        self.metrics
            .bytes_out
            .fetch_add(self.out.len() as u64, Ordering::Relaxed);
        self.out.clear();
        Ok(())
    }

    /// Reads what the socket has without waiting, at most [`MAX_FILL`] bytes: the socket stays
    /// readable for the next call.
    pub(super) fn fill(&mut self) -> BotResult<()> {
        for _ in 0..MAX_FILL / READ_CHUNK {
            let spare = self.decoder.spare(READ_CHUNK);
            match self.stream.try_read(spare) {
                Ok(0) => {
                    self.decoder.commit(READ_CHUNK, 0);
                    return Err("connection closed".into());
                }
                Ok(n) => {
                    self.decoder.commit(READ_CHUNK, n);
                    self.metrics.bytes_in.fetch_add(n as u64, Ordering::Relaxed);
                    if n < READ_CHUNK {
                        return Ok(());
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    self.decoder.commit(READ_CHUNK, 0);
                    return Ok(());
                }
                Err(e) => {
                    self.decoder.commit(READ_CHUNK, 0);
                    return Err(format!("read: {e}"));
                }
            }
        }
        Ok(())
    }

    /// The next frame, waiting for the socket if needed (login and configuration only).
    pub(super) async fn next_frame(&mut self) -> BotResult<Vec<u8>> {
        loop {
            if let Some(frame) = self
                .decoder
                .next_frame()
                .map_err(|e| format!("frame: {e}"))?
            {
                self.metrics.packets_in.fetch_add(1, Ordering::Relaxed);
                return Ok(frame.to_vec());
            }
            self.stream
                .readable()
                .await
                .map_err(|e| format!("read: {e}"))?;
            self.fill()?;
        }
    }
}
