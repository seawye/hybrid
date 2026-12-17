//! A network connection as the game's packet sink.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

use hybrid_game::player::PacketSink;
use hybrid_net::{Injector, Latency, Outbound};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::frame::for_each_body;
use hybrid_protocol::packets::play::clientbound::Disconnect;
use hybrid_protocol::tap::{BatchMark, packet_id};

/// A network connection as the game's packet sink.
pub(crate) struct NetSink {
    out: Outbound,
    latency: Latency,
    injector: Injector,
    /// The play `login` packet is queued. The player is in the player list before its world
    /// sends `login` (the world may run on another thread), so broadcasts and plugins can reach
    /// the connection first: those packets are dropped, like Vanilla, which lists a player only
    /// after `login`. The client would fail on them without a level (#199).
    playing: AtomicBool,
}

impl NetSink {
    pub(crate) fn new(out: Outbound, latency: Latency, injector: Injector) -> NetSink {
        NetSink {
            out,
            latency,
            injector,
            playing: AtomicBool::new(false),
        }
    }

    /// Whether a packet may go out now.
    fn passes(&self, body: &[u8]) -> bool {
        passes_gate(self.playing.load(AtomicOrdering::Acquire), body) && self_check(body)
    }
}

/// Debug builds: whether a packet with item stacks decodes with the server's own decoders,
/// which follow Vanilla's codecs. One that does not is logged and dropped: the client would
/// end the connection on it ("Failed to decode packet"). Release builds send everything.
fn self_check(body: &[u8]) -> bool {
    if !cfg!(debug_assertions) {
        return true;
    }
    match hybrid_protocol::sets::check_item_packet(body) {
        Ok(()) => true,
        Err(e) => {
            let name = packet_id(body)
                .and_then(|id| usize::try_from(id).ok())
                .and_then(|id| hybrid_protocol::ids::play::clientbound::NAMES.get(id))
                .copied()
                .unwrap_or("?");
            let hex = body.iter().take(512).fold(String::new(), |mut s, b| {
                use std::fmt::Write as _;
                let _ = write!(s, "{b:02x}");
                s
            });
            log::error!("Dropped clientbound {name} that does not decode ({e}): {hex}");
            false
        }
    }
}

/// Whether a packet body may go to a client: all once `login` is queued, before it only
/// `disconnect`.
pub(crate) fn passes_gate(playing: bool, body: &[u8]) -> bool {
    playing || packet_id(body) == Some(<Disconnect as hybrid_protocol::Packet>::ID)
}

impl PacketSink for NetSink {
    fn send_body(&self, body: Vec<u8>) -> bool {
        if !self.passes(&body) {
            return !self.out.is_closed();
        }
        self.out.send_body(body)
    }

    fn send_shared(&self, packet: &Arc<SharedPacket>) -> bool {
        if !self.playing.load(AtomicOrdering::Acquire)
            || (cfg!(debug_assertions) && !self_check(packet.body()))
        {
            return !self.out.is_closed();
        }
        self.out.send_shared(packet)
    }

    fn send_batch(&self, frames: Vec<u8>, threshold: Option<usize>, mark: BatchMark) -> bool {
        if !self.playing.load(AtomicOrdering::Acquire) {
            return !self.out.is_closed();
        }
        if cfg!(debug_assertions) {
            let mut valid = true;
            let _ = for_each_body(&frames, threshold, |body| {
                valid = self_check(body);
                Ok(valid)
            });
            if !valid {
                // Without the failing packets, one by one.
                let mut open = true;
                let _ = for_each_body(&frames, threshold, |body| {
                    if self.passes(body) {
                        open = self.out.send_body(body.to_vec());
                    }
                    Ok(open)
                });
                return open;
            }
        }
        self.out.send_batch(frames, threshold, mark)
    }

    fn is_congested(&self) -> bool {
        self.out.is_congested()
    }

    fn send_untapped(&self, body: Vec<u8>) -> bool {
        if !self.passes(&body) {
            return !self.out.is_closed();
        }
        self.out.send_untapped(body)
    }

    fn send_login(&self, body: Vec<u8>) -> bool {
        // Queued before the flag flips: whoever sees `playing` queues behind `login`.
        let open = self.out.send_body(body);
        self.playing.store(true, AtomicOrdering::Release);
        open
    }

    fn inject(&self, body: Vec<u8>, skip_listeners: bool) -> bool {
        self.injector.inject(body, skip_listeners)
    }

    fn frame_threshold(&self) -> Option<usize> {
        self.out.threshold()
    }

    fn request_reconfigure(&self, holder: u32) -> bool {
        // Only a player whose world sent `login`: before, it is not in play yet.
        self.playing.load(AtomicOrdering::Acquire) && self.out.request_reconfigure(holder)
    }

    fn reconfigure_requested(&self) -> bool {
        self.out.reconfigure_requested()
    }

    fn start_configuration(&self) {
        self.out.start_configuration();
    }

    fn flush(&self) {
        self.out.flush();
    }

    fn close(&self) {
        self.out.close();
    }

    fn is_closed(&self) -> bool {
        self.out.is_closed()
    }

    fn latency_ms(&self) -> u32 {
        self.latency.millis()
    }
}
