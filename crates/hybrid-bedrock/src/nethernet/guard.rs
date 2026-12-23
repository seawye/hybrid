//! Counts what the SCTP layer holds for one client: its streams (also those no channel event
//! shows) and the pieces of unfinished messages. The packets are looked at where they leave and
//! enter DTLS; a client beyond a limit gets an error there, which ends its connection.

use hybrid_platform::time::Instant;
use std::sync::{Arc, LazyLock};

use str0m::crypto::dtls::{
    DtlsCert, DtlsImplError, DtlsInstance, DtlsOutput, DtlsProvider, DtlsVersion, ProtocolVersion,
};
use str0m::crypto::{CryptoError, CryptoProvider, from_feature_flags};

/// Streams of a connection for its whole life (a client uses two).
const MAX_STREAMS: usize = 8;
/// Associations a client may start (it repeats the first packet on a slow link).
const MAX_STARTS: u8 = 32;
/// Datagram bytes and message pieces since the last moment nothing was waiting for the rest of
/// its message.
const MAX_HELD_BYTES: usize = 8 << 20;
const MAX_HELD_PIECES: usize = 16 << 10;

const COMMON_HEADER: usize = 12;
const DATA: u8 = 0;
const INIT: u8 = 1;
const INIT_ACK: u8 = 2;
const SACK: u8 = 3;

/// The default crypto with [`Guard`] behind its DTLS.
pub(super) fn provider() -> Arc<CryptoProvider> {
    static GUARDED: LazyLock<Arc<CryptoProvider>> = LazyLock::new(|| {
        Arc::new(CryptoProvider {
            dtls_provider: &GuardedDtls,
            ..plain().clone()
        })
    });
    Arc::clone(&GUARDED)
}

fn plain() -> &'static CryptoProvider {
    static PLAIN: LazyLock<CryptoProvider> = LazyLock::new(from_feature_flags);
    &PLAIN
}

#[derive(Debug)]
struct GuardedDtls;

impl DtlsProvider for GuardedDtls {
    fn generate_certificate(&self) -> Option<DtlsCert> {
        plain().dtls_provider.generate_certificate()
    }

    fn new_dtls(
        &self,
        cert: &DtlsCert,
        now: Instant,
        version: DtlsVersion,
        mtu: Option<usize>,
    ) -> Result<Box<dyn DtlsInstance>, CryptoError> {
        let inner = plain().dtls_provider.new_dtls(cert, now, version, mtu)?;
        Ok(Box::new(Guarded {
            inner,
            now,
            guard: Guard::default(),
        }))
    }
}

/// A DTLS connection whose content passes a [`Guard`].
#[derive(Debug)]
struct Guarded {
    inner: Box<dyn DtlsInstance>,
    now: Instant,
    guard: Guard,
}

impl Guarded {
    fn check(&self) -> Result<(), DtlsImplError> {
        if self.guard.exceeded {
            return Err(DtlsImplError::ReceiveQueueFull);
        }
        Ok(())
    }
}

impl DtlsInstance for Guarded {
    fn set_active(&mut self, active: bool) {
        self.inner.set_active(active);
    }

    fn handle_packet(&mut self, packet: &[u8]) -> Result<(), DtlsImplError> {
        self.check()?;
        self.guard.unread = 0;
        self.inner.handle_packet(packet)
    }

    fn poll_output<'a>(&mut self, buf: &'a mut [u8]) -> DtlsOutput<'a> {
        let out = self.inner.poll_output(buf);
        if let DtlsOutput::ApplicationData(packet) = &out {
            self.guard.received(packet);
            if self.guard.exceeded {
                // Withheld; the timeout due at once reports the error.
                return DtlsOutput::Timeout(self.now);
            }
        }
        out
    }

    fn handle_timeout(&mut self, now: Instant) -> Result<(), DtlsImplError> {
        self.now = now;
        self.check()?;
        self.inner.handle_timeout(now)
    }

    fn send_application_data(&mut self, data: &[u8]) -> Result<usize, DtlsImplError> {
        self.guard.sent(data);
        self.inner.send_application_data(data)
    }

    fn is_active(&self) -> bool {
        self.inner.is_active()
    }

    fn protocol_version(&self) -> Option<ProtocolVersion> {
        self.inner.protocol_version()
    }

    fn is_closing(&self) -> bool {
        self.inner.is_closing()
    }

    fn is_closed(&self) -> bool {
        self.inner.is_closed()
    }

    fn close(&mut self) -> Result<(), DtlsImplError> {
        self.inner.close()
    }
}

/// The counts of one connection.
#[derive(Debug, Default)]
struct Guard {
    streams: Vec<u16>,
    starts: u8,
    held_bytes: usize,
    held_pieces: usize,
    /// Message bytes of the datagram handled last: the receive window the server announces may
    /// still count them, although they are read right after.
    unread: usize,
    /// The largest receive window announced: that of an empty buffer.
    window: u32,
    exceeded: bool,
}

impl Guard {
    /// Looks at an SCTP packet of the client.
    fn received(&mut self, packet: &[u8]) {
        let mut pieces = 0usize;
        for (kind, chunk) in chunks(packet) {
            match kind {
                DATA => {
                    pieces = pieces.saturating_add(1);
                    self.unread = self.unread.saturating_add(chunk.len().saturating_sub(16));
                    if let Some(id) = chunk.get(8..10).and_then(|b| b.try_into().ok()) {
                        let id = u16::from_be_bytes(id);
                        if !self.streams.contains(&id) {
                            self.exceeded |= self.streams.len() >= MAX_STREAMS;
                            self.streams.push(id);
                        }
                    }
                }
                INIT => {
                    self.starts = self.starts.saturating_add(1);
                    self.exceeded |= self.starts > MAX_STARTS;
                }
                _ => {}
            }
            if self.exceeded {
                return;
            }
        }
        if pieces > 0 {
            self.held_pieces = self.held_pieces.saturating_add(pieces);
            self.held_bytes = self.held_bytes.saturating_add(packet.len());
            self.exceeded = self.held_pieces > MAX_HELD_PIECES || self.held_bytes > MAX_HELD_BYTES;
        }
    }

    /// Looks at an SCTP packet of the server: with its whole receive window free again, nothing
    /// of the client is held.
    fn sent(&mut self, packet: &[u8]) {
        for (kind, chunk) in chunks(packet) {
            if !matches!(kind, INIT | INIT_ACK | SACK) {
                continue;
            }
            let Some(window) = chunk.get(8..12).and_then(|b| b.try_into().ok()) else {
                continue;
            };
            let window = u32::from_be_bytes(window);
            self.window = self.window.max(window);
            let held = usize::try_from(self.window.saturating_sub(window)).unwrap_or(usize::MAX);
            if held <= self.unread {
                self.held_bytes = 0;
                self.held_pieces = 0;
            }
        }
    }
}

/// The chunks of an SCTP packet: type and whole chunk with its header.
fn chunks(packet: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    let mut rest = packet.get(COMMON_HEADER..).unwrap_or_default();
    std::iter::from_fn(move || {
        let &[kind, _, a, b, ..] = rest else {
            return None;
        };
        let len = usize::from(u16::from_be_bytes([a, b]));
        let chunk = rest.get(..len).filter(|_| len >= 4)?;
        rest = rest.get(len.next_multiple_of(4)..).unwrap_or_default();
        Some((kind, chunk))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A packet with one DATA chunk per stream id, `len` message bytes in each.
    fn data(streams: impl IntoIterator<Item = u16>, len: u16) -> Vec<u8> {
        let mut p = vec![0; COMMON_HEADER];
        for id in streams {
            p.extend([DATA, 2]);
            p.extend(len.saturating_add(16).to_be_bytes());
            p.extend([0; 4]);
            p.extend(id.to_be_bytes());
            p.extend([0; 6]);
            p.extend(vec![1; usize::from(len.next_multiple_of(4))]);
        }
        p
    }

    fn window(kind: u8, bytes: u32) -> Vec<u8> {
        let mut p = vec![0; COMMON_HEADER];
        p.extend([kind, 0, 0, 16]);
        p.extend([0; 4]);
        p.extend(bytes.to_be_bytes());
        p.extend([0; 4]);
        p
    }

    /// First pieces of messages open streams that no channel event ever shows.
    #[test]
    fn streams_are_counted_without_channels() {
        let mut g = Guard::default();
        for _ in 0..100 {
            g.received(&data(0..2, 100));
        }
        assert!(!g.exceeded);
        g.received(&data(0..60, 1));
        assert!(g.exceeded);
        assert!(g.streams.len() <= MAX_STREAMS + 1);
    }

    /// Unfinished messages count until the receive window is free again.
    #[test]
    fn unfinished_messages_are_bounded() {
        let mut g = Guard::default();
        g.sent(&window(INIT_ACK, 1 << 20));
        for _ in 0..50_000 {
            g.unread = 0;
            g.received(&data([0], 1100));
            g.sent(&window(SACK, (1 << 20) - 1100));
        }
        assert!(!g.exceeded, "finished messages count nothing");
        let mut packets = 0;
        while !g.exceeded && packets < 50_000 {
            packets += 1;
            g.unread = 0;
            g.received(&data([0], 1));
            g.sent(&window(SACK, (1 << 20) - 1 - packets));
        }
        assert!(g.exceeded, "one byte pieces of a message without end");
    }
}
