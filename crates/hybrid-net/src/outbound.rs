//! The outbound side of a connection: an unbounded channel bounded by bytes (SEC-17) and the
//! writer task that frames, compresses, encrypts and writes with one syscall per batch.
//!
//! A connection starts out writing whatever is queued as soon as it can. Once its owner calls
//! [`Outbound::flush`] (a world at the end of each tick), the writer waits for the flushes
//! instead. Play pings can request an extra flush between ticks.

use crate::compression::{self, AutoLevel};
use crate::oversized::{self, Oversized};
use crate::sent_log::SentLog;
use crate::urgent::Urgent;

mod session;
mod tick_gate;
use hybrid_base::log_limit::LogLimit;
use hybrid_multiversion::ClientboundHalf;
use hybrid_protocol::compress::Codec;
use hybrid_protocol::frame::{
    FrameEncoder, encode_body, encode_frame, for_each_body, for_each_framed_body, for_each_id,
};
use hybrid_protocol::tap::{Around, BatchMark, PacketTap, Peer, Stage, Verdict};
use hybrid_protocol::{Direction, Packet, SharedPacket, State};
pub(crate) use session::Session;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
pub use tick_gate::TickGate;
use tokio::io::AsyncWriteExt;
use tokio::sync::{Notify, mpsc};

/// A message to a connection's writer.
#[derive(Debug)]
pub(crate) enum Out {
    /// An encoded packet body owned by this connection.
    Body(Vec<u8>),
    /// A shared packet.
    Shared(Arc<SharedPacket>),
    /// Frames built with [`encode_frame`] for a compression threshold, and what their
    /// encoder knows about their packet types (for the packet tap).
    Batch(Vec<u8>, Option<usize>, BatchMark),
    /// An encoded packet body the listeners of the packet tap do not see.
    Untapped(Vec<u8>),
    /// As [`Out::Untapped`], for the play state only: dropped once that has ended.
    Playing(Vec<u8>),
    /// Compression on from here (after `login_acknowledged`).
    Compression(i32),
    /// Encryption with this key and IV from here on (the 26.4 login).
    Encryption([u8; 16], [u8; 16]),
    /// Encryption with this secret as key and IV from here on (the login before 26.4, for
    /// clients of older versions).
    LegacyEncryption([u8; 16]),
    /// Translate every packet from here for a client of an older version.
    Adapter(Box<ClientboundHalf>),
    /// The protocol state of the packets from here (for the packet tap).
    State(State),
    /// The player this connection belongs to and its address, the forwarded one behind a
    /// proxy (for the packet tap).
    Player(u128, std::net::SocketAddr),
    /// Wakes the writer for [`Urgent`] bodies.
    Wake,
    /// Flush and close the connection.
    Close,
    /// Continue the encryption of a connection another process wrote to
    /// ([`hybrid_protocol::cipher::Cfb8::state`]).
    Resume(Box<[u8; 32]>),
    /// Write what is queued, then give the socket and the cipher state back instead of
    /// closing (a handover to a new server process).
    Detach(tokio::sync::oneshot::Sender<Detached>),
}

/// What goes through a connection's channel: a message of a play session (0: of the
/// connection itself), or the end of a session.
#[derive(Debug)]
enum Queued {
    Msg(u32, Out),
    End(u32),
}

/// A TCP writer's socket and cipher state after [`Out::Detach`].
#[derive(Debug)]
pub(crate) struct Detached {
    pub(crate) socket: hybrid_platform::net::tcp::OwnedWriteHalf,
    pub(crate) cipher: Option<[u8; 32]>,
}

impl Out {
    /// The bytes this message counts against the connection's outbound limit.
    fn queued(&self) -> usize {
        match self {
            Out::Body(body) | Out::Untapped(body) | Out::Playing(body) => charge(body.len()),
            Out::Shared(packet) => charge(packet.len()),
            Out::Batch(frames, ..) => frames.len(),
            _ => 0,
        }
    }
}

/// The heap bytes of one connection's receive and send buffers, kept up to date by its reader
/// and its writer (`/hybrid memory`).
#[derive(Debug, Default)]
pub(crate) struct Buffers {
    pub(crate) read: AtomicUsize,
    pub(crate) write: AtomicUsize,
}

impl Buffers {
    pub(crate) fn bytes(&self) -> usize {
        self.read
            .load(Ordering::Relaxed)
            .saturating_add(self.write.load(Ordering::Relaxed))
    }
}

/// Sends packets to one connection. Cheap to clone; usable from any thread.
#[derive(Debug, Clone)]
pub struct Outbound {
    tx: mpsc::UnboundedSender<Queued>,
    /// The play session this handle belongs to; `None` for the connection's own.
    session: Option<Arc<Session>>,
    queued: Arc<AtomicUsize>,
    max_bytes: usize,
    /// [`crate::NetConfig::degrade_oversized_packets`].
    degrade: bool,
    closed: Arc<AtomicBool>,
    /// The last compression threshold queued ([`NO_COMPRESSION`] = off).
    threshold: Arc<AtomicUsize>,
    buffers: Arc<Buffers>,
    /// The last packets the writer wrote.
    sent: Arc<SentLog>,
    /// The connection's number for the packet tap.
    connection: u64,
    /// Writes wait for [`Outbound::flush`].
    flushes: Arc<Flushes>,
    /// [`Outbound::is_congested`].
    congested: Arc<AtomicBool>,
    /// [`Outbound::close_cause`].
    cause: Arc<OnceLock<String>>,
    /// What plugins send while a received packet passes their listeners.
    urgent: Arc<Urgent>,
}

/// The writer's side of [`Outbound::flush`].
#[derive(Debug, Default)]
pub(crate) struct Flushes {
    /// Set by the first flush: from then on the writer waits for flushes.
    deferred: AtomicBool,
    notify: Notify,
    /// Holds the flushes while the server's tick runs ([`crate::NetConfig::tick_gate`]).
    gate: Option<Arc<TickGate>>,
    /// Waits for the gate's release.
    gated: AtomicBool,
}

impl Flushes {
    /// Wakes the writer for a flush: now, or when the gate opens.
    fn wake(self: &Arc<Self>) {
        match &self.gate {
            Some(gate) => gate.wake(self),
            None => self.notify.notify_one(),
        }
    }
}

/// Most bytes one packet counts against the outbound limit: a single large packet (a big
/// inventory) is not a client that reads too slowly; many of them still are.
const MAX_CHARGE: usize = 2 << 20;

/// The bytes a packet of `len` bytes counts against the outbound limit.
fn charge(len: usize) -> usize {
    len.min(MAX_CHARGE)
}

/// [`Outbound::threshold`] value for compression off.
const NO_COMPRESSION: usize = usize::MAX;
/// Queued bytes that start a write without waiting for the flush (the chunks of a join).
const FLUSH_BYTES: usize = 128 * 1024;
/// The longest a deferred write waits for a flush (a player between worlds, a stalled tick).
const FLUSH_FALLBACK: Duration = Duration::from_millis(250);
/// Share of the outbound limit queued from which [`Outbound::is_congested`] holds chunks back,
/// so a burst of chunks on a slow writer waits instead of reaching the limit (#601).
const CONGESTED_SHARE: usize = 4;

impl Outbound {
    pub(crate) fn new(
        max_bytes: usize,
        connection: u64,
        gate: Option<Arc<TickGate>>,
        degrade: bool,
    ) -> (Self, OutReceiver, Arc<AtomicUsize>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let queued = Arc::new(AtomicUsize::new(0));
        let closed = Arc::new(AtomicBool::new(false));
        let flushes = Arc::new(Flushes {
            gate,
            ..Flushes::default()
        });
        let congested = Arc::new(AtomicBool::new(false));
        let cause = Arc::new(OnceLock::new());
        let urgent = Arc::new(Urgent::default());
        let buffers = Arc::new(Buffers::default());
        let rx = OutReceiver {
            rx,
            buffers: Arc::clone(&buffers),
            queued: Arc::clone(&queued),
            ended: 0,
            closed: Arc::clone(&closed),
            flushes: Arc::clone(&flushes),
            congested: Arc::clone(&congested),
            cause: Arc::clone(&cause),
            urgent: Arc::clone(&urgent),
        };
        (
            Self {
                tx,
                session: None,
                queued: Arc::clone(&queued),
                max_bytes,
                degrade,
                closed,
                threshold: Arc::new(AtomicUsize::new(NO_COMPRESSION)),
                buffers,
                sent: Arc::new(SentLog::new()),
                connection,
                flushes,
                congested,
                cause,
                urgent,
            },
            rx,
            queued,
        )
    }

    /// Whether nothing sent through this handle reaches the client any more: the connection
    /// is closed, or the handle's session ended.
    fn gone(&self) -> bool {
        self.closed.load(Ordering::Relaxed) || self.session.as_ref().is_some_and(|s| s.has_ended())
    }

    fn push(&self, msg: Out, bytes: usize) -> bool {
        if self.gone() {
            return false;
        }
        let bytes = match msg {
            Out::Batch(..) => bytes,
            _ => charge(bytes),
        };
        let (msg, bytes) = if self.degrade && bytes >= oversized::LARGE {
            match self.fit(msg, bytes) {
                Some(fitting) => fitting,
                None => return true,
            }
        } else {
            (msg, bytes)
        };
        let total = self
            .queued
            .fetch_add(bytes, Ordering::Relaxed)
            .saturating_add(bytes);
        if total > self.max_bytes {
            // The client does not read fast enough: drop it instead of buffering (SEC-17).
            let _ = self.cause.set(format!(
                "the client did not read fast enough ({total} bytes queued for it, the limit \
                 is {})",
                self.max_bytes
            ));
            self.close();
            return false;
        }
        let tag = self.session.as_ref().map_or(0, |s| s.id);
        let sent = self.tx.send(Queued::Msg(tag, msg)).is_ok();
        if total >= FLUSH_BYTES && self.flushes.deferred.load(Ordering::Relaxed) {
            self.flushes.wake();
        }
        sent
    }

    /// `msg` of `bytes` without the large item data of entities that would fill more than half
    /// of the outbound limit: many of them shown at once are no client that reads too slowly.
    /// `None`: nothing is left of it.
    fn fit(&self, msg: Out, bytes: usize) -> Option<(Out, usize)> {
        let queued = self.queued.load(Ordering::Relaxed);
        let room = (self.max_bytes / 2).saturating_sub(queued);
        if bytes <= room {
            return Some((msg, bytes));
        }
        let (msg, left_out) = match msg {
            Out::Body(body) if oversized::large_items(&body) => (None, 1),
            Out::Shared(packet) if oversized::large_items(packet.body()) => (None, 1),
            Out::Batch(frames, threshold, mark) => {
                match oversized::without_large(&frames, threshold, room) {
                    Some((kept, n)) => {
                        let bytes = kept.len();
                        let kept = Out::Batch(kept, threshold, mark);
                        ((bytes > 0).then_some((kept, bytes)), n)
                    }
                    None => (Some((Out::Batch(frames, threshold, mark), bytes)), 0),
                }
            }
            msg => (Some((msg, bytes)), 0),
        };
        if left_out > 0 {
            log::debug!("Left out the items of {left_out} entities: too large to send at once");
        }
        msg
    }

    /// Writes what is queued; from the first call on, the connection writes only on these
    /// calls (and when much is queued, or after [`FLUSH_FALLBACK`]). Its owner calls this once
    /// per tick, after the tick's packets.
    pub fn flush(&self) {
        self.flushes.deferred.store(true, Ordering::Relaxed);
        if self.queued.load(Ordering::Relaxed) > 0 {
            self.flushes.wake();
        }
    }

    /// Keep pongs in the ordinary FIFO. Notify retains one pending wake per writer,
    /// and the tick gate also merges wakes. A time-based cooldown can strand a
    /// second ping after the first batch has already drained.
    pub(crate) fn send_pong(&self, time: i64) {
        if self.send(&hybrid_protocol::packets::play::clientbound::PongResponse { time }) {
            self.flush();
        }
    }

    /// Queues a typed packet. Returns false if the connection is closed or overloaded.
    pub fn send<P: Packet>(&self, packet: &P) -> bool {
        let body = encode_body(packet);
        let n = body.len();
        self.push(Out::Body(body), n)
    }

    /// Queues an encoded body.
    pub fn send_body(&self, body: Vec<u8>) -> bool {
        let n = body.len();
        self.push(Out::Body(body), n)
    }

    /// Queues an encoded body that the listeners of the packet tap do not see (a packet a
    /// plugin sends past them). Sent while a received packet of this connection passes the
    /// listeners, it goes out ahead of the packets they have not seen yet ([`Urgent`]).
    pub fn send_untapped(&self, body: Vec<u8>) -> bool {
        let n = body.len();
        if !Urgent::current(self.connection) {
            return self.push(Out::Untapped(body), n);
        }
        if self.gone() {
            return false;
        }
        self.urgent.push(body);
        let sent = self.push(Out::Wake, n);
        if self.flushes.deferred.load(Ordering::Relaxed) {
            self.flushes.notify.notify_one();
        }
        sent
    }

    /// As [`Self::send_untapped`], for a body of the play state: it is dropped when that has
    /// ended before the body's turn, and always waits for that turn.
    pub(crate) fn send_playing(&self, body: Vec<u8>) -> bool {
        let n = body.len();
        self.push(Out::Playing(body), n)
    }

    /// Shows the listeners of `tap` a received packet of this connection with `f`, in the
    /// connection's turn ([`Urgent`]); without serverbound listeners just runs `f`.
    #[inline]
    pub(crate) fn inbound<R>(&self, tap: &PacketTap, f: impl FnOnce() -> R) -> R {
        if tap.active(Direction::Serverbound) {
            self.urgent.inbound(self.connection, f)
        } else {
            f()
        }
    }

    /// The connection's number for the packet tap.
    pub(crate) fn connection(&self) -> u64 {
        self.connection
    }

    /// The heap bytes of the connection's buffers, the reader's part of which it keeps.
    pub(crate) fn buffers(&self) -> &Buffers {
        &self.buffers
    }

    /// The bytes queued for the connection and not written yet.
    pub(crate) fn queued_bytes(&self) -> usize {
        self.queued.load(Ordering::Relaxed)
    }

    /// Queues many packets as one entry: frames built with [`encode_frame`] for `threshold`
    /// (best this connection's, [`Outbound::threshold`]). The packets of a batch pass the
    /// receiver stage of the packet tap only: whoever encodes them for many receivers runs
    /// the broadcast stage there ([`PacketTap::shared`]). `mark` lets the writer skip looking
    /// into the batch ([`PacketTap::batch_mark`]); [`BatchMark::UNKNOWN`] is always right.
    pub fn send_batch(&self, frames: Vec<u8>, threshold: Option<usize>, mark: BatchMark) -> bool {
        let n = frames.len();
        self.push(Out::Batch(frames, threshold, mark), n)
    }

    /// The compression threshold the connection's writer uses once everything queued so far
    /// is written.
    pub fn threshold(&self) -> Option<usize> {
        let t = self.threshold.load(Ordering::Relaxed);
        (t != NO_COMPRESSION).then_some(t)
    }

    /// Whether the connection should get no more bulk data (chunks) now: the writer waits for
    /// the socket (the link is slower than what was sent), or a large part of the outbound
    /// limit is queued (the writer is slower than the senders, e.g. on a busy CPU).
    pub fn is_congested(&self) -> bool {
        self.congested.load(Ordering::Relaxed)
            || self.queued.load(Ordering::Relaxed) >= self.max_bytes / CONGESTED_SHARE
    }

    /// Queues a shared packet.
    pub fn send_shared(&self, packet: &Arc<SharedPacket>) -> bool {
        self.push(Out::Shared(Arc::clone(packet)), packet.len())
    }

    pub(crate) fn control(&self, msg: Out) -> bool {
        if let Out::Compression(t) = msg {
            let t = usize::try_from(t).unwrap_or(NO_COMPRESSION);
            self.threshold.store(t, Ordering::Relaxed);
        }
        self.push(msg, 0)
    }

    /// Asks the writer to write what is queued, then give its socket and cipher state back
    /// ([`Out::Detach`]); `None` once the connection is closed.
    pub(crate) fn detach(&self) -> Option<tokio::sync::oneshot::Receiver<Detached>> {
        let (to, from) = tokio::sync::oneshot::channel();
        let queued = self.push(Out::Detach(to), 0);
        self.flushes.notify.notify_one();
        queued.then_some(from)
    }

    /// Flushes what is queued and closes the connection. Nothing through the handle of an
    /// ended play session: the connection lives on.
    pub fn close(&self) {
        if self.session.as_ref().is_some_and(|s| s.has_ended()) {
            return;
        }
        if !self.closed.swap(true, Ordering::Relaxed) {
            let _ = self.tx.send(Queued::Msg(0, Out::Close));
            self.flushes.notify.notify_one();
        }
    }

    /// The record of the last packets written, shared with the writer.
    pub(crate) fn sent_log(&self) -> Arc<SentLog> {
        Arc::clone(&self.sent)
    }

    /// Returns once the writer has ended (after [`Outbound::close`]: it wrote what was queued,
    /// or gave up).
    pub(crate) async fn written(&self) {
        self.tx.closed().await;
    }

    /// Whether the connection was closed (by [`Outbound::close`] or its writer ending), or
    /// the handle's play session ended.
    pub fn is_closed(&self) -> bool {
        self.gone()
    }

    /// Why the connection itself closed: the outbound limit was reached, or writing to the
    /// socket failed. `None` while open and after a plain [`Outbound::close`].
    pub(crate) fn close_cause(&self) -> Option<&str> {
        self.cause.get().map(String::as_str)
    }
}

/// The writer's end of an [`Outbound`]. Dropping it (the writer ended) closes the connection
/// for the senders, so [`Outbound::is_closed`] reads one flag instead of the channel state
/// the writer changes with every message.
#[derive(Debug)]
pub(crate) struct OutReceiver {
    rx: mpsc::UnboundedReceiver<Queued>,
    /// The writer's part of the connection's buffers.
    buffers: Arc<Buffers>,
    /// The bytes queued for the connection, for the messages of ended sessions.
    queued: Arc<AtomicUsize>,
    /// Play sessions up to this one have ended: their messages are dropped.
    ended: u32,
    closed: Arc<AtomicBool>,
    flushes: Arc<Flushes>,
    congested: Arc<AtomicBool>,
    cause: Arc<OnceLock<String>>,
    urgent: Arc<Urgent>,
}

impl OutReceiver {
    /// The message to write of `queued`, if any: none for the end of a session and for the
    /// messages of ended sessions.
    fn admit(&mut self, queued: Queued) -> Option<Out> {
        match queued {
            Queued::End(id) => {
                self.ended = self.ended.max(id);
                None
            }
            Queued::Msg(tag, msg) if tag != 0 && tag <= self.ended => {
                self.queued.fetch_sub(msg.queued(), Ordering::Relaxed);
                None
            }
            Queued::Msg(_, msg) => Some(msg),
        }
    }

    pub(crate) async fn recv(&mut self) -> Option<Out> {
        loop {
            let queued = self.rx.recv().await?;
            if let Some(msg) = self.admit(queued) {
                return Some(msg);
            }
        }
    }

    /// The next message to write: at once until the first [`Outbound::flush`], then after
    /// a flush (or [`FLUSH_FALLBACK`]). `None`: every sender is gone. With `idle`, returns
    /// [`Next::Idle`] once nothing came for [`IDLE_RELEASE`] (the writer then releases its
    /// buffers).
    async fn next_write(&mut self, idle: bool) -> Next {
        let mut waited = Duration::ZERO;
        loop {
            if !self.flushes.deferred.load(Ordering::Relaxed) {
                return self.recv().await.map_or(Next::Gone, Next::Msg);
            }
            let _ = tokio::time::timeout(FLUSH_FALLBACK, self.flushes.notify.notified()).await;
            match self.try_recv() {
                Ok(msg) => return Next::Msg(msg),
                Err(mpsc::error::TryRecvError::Empty) => {}
                Err(mpsc::error::TryRecvError::Disconnected) => return Next::Gone,
            }
            waited = waited.saturating_add(FLUSH_FALLBACK);
            if idle && waited >= IDLE_RELEASE {
                return Next::Idle;
            }
        }
    }

    /// Whether nothing is queued.
    fn is_empty(&self) -> bool {
        self.rx.is_empty()
    }

    pub(crate) fn try_recv(&mut self) -> Result<Out, mpsc::error::TryRecvError> {
        loop {
            let queued = self.rx.try_recv()?;
            if let Some(msg) = self.admit(queued) {
                return Ok(msg);
            }
        }
    }

    /// Records why the writer ends ([`Outbound::close_cause`]); the first cause stays.
    fn fail(&self, why: String) {
        let _ = self.cause.set(why);
    }
}

impl Drop for OutReceiver {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Relaxed);
    }
}

/// Capacity of a writer's framing scratch buffers kept after a write; larger ones are released.
const IDLE_BUFFER_MAX: usize = 64 * 1024;
/// Capacity of a writer's send buffer kept after a write; a larger one is released. A batch
/// taken over as the send buffer ([`FrameEncoder::batch_owned`], one per tick and viewer) goes
/// at once instead of waiting for the next batch: the next batch brings its own buffer.
const KEPT_BUFFER: usize = 8 * 1024;
/// A writer that wrote nothing for this long releases its buffers entirely.
const IDLE_RELEASE: Duration = Duration::from_secs(1);

/// What [`OutReceiver::next_write`] got.
enum Next {
    Msg(Out),
    /// Every sender is gone.
    Gone,
    /// Nothing to write for [`IDLE_RELEASE`].
    Idle,
}

/// A writer's side of the packet tap: listeners see a connection's packets in the order they
/// are written, before any translation for other client versions.
struct OutTap {
    tap: Arc<PacketTap>,
    peer: Peer,
    state: State,
}

impl OutTap {
    fn new(tap: Arc<PacketTap>, peer: Peer) -> Self {
        Self {
            tap,
            peer,
            state: State::Handshake,
        }
    }

    /// Runs the listeners on a message unless no clientbound packet type has one (one load
    /// and branch). Returns what is left to write.
    #[inline]
    fn filter(&mut self, msg: Out, codec: &mut Codec) -> Option<Out> {
        match msg {
            Out::State(state) => {
                self.state = state;
                None
            }
            Out::Playing(body) => (self.state == State::Play).then_some(Out::Untapped(body)),
            Out::Player(player, address) => {
                self.peer.player = player;
                self.peer.address = Some(address);
                None
            }
            msg if self.tap.active(Direction::Clientbound) => self.apply(msg, codec),
            msg => Some(msg),
        }
    }

    #[cold]
    fn apply(&self, msg: Out, codec: &mut Codec) -> Option<Out> {
        let mut around = Around::default();
        match msg {
            Out::Body(body) => {
                let verdict =
                    self.tap
                        .clientbound_around(self.peer, self.state, &body, true, &mut around);
                let kept = match verdict {
                    Verdict::Pass => Some(body),
                    Verdict::Drop => None,
                    Verdict::Replace(body) => Some(body),
                };
                if around.is_empty() {
                    return kept.map(Out::Body);
                }
                framed(&around, kept.as_deref(), codec)
            }
            Out::Shared(packet) => {
                let packet = match self.tap.shared(self.state, &packet) {
                    Verdict::Pass => packet,
                    Verdict::Drop => return None,
                    Verdict::Replace(replaced) => replaced,
                };
                let verdict = self.tap.clientbound_around(
                    self.peer,
                    self.state,
                    packet.body(),
                    false,
                    &mut around,
                );
                if !around.is_empty() {
                    return match verdict {
                        Verdict::Pass => framed(&around, Some(packet.body()), codec),
                        Verdict::Drop => framed(&around, None, codec),
                        Verdict::Replace(body) => framed(&around, Some(&body), codec),
                    };
                }
                match verdict {
                    // Still the buffer every receiver shares.
                    Verdict::Pass => Some(Out::Shared(packet)),
                    Verdict::Drop => None,
                    Verdict::Replace(body) => Some(Out::Body(body)),
                }
            }
            Out::Batch(frames, threshold, mark) => self.batch(frames, threshold, mark, codec),
            other => Some(other),
        }
    }

    /// A batch stays as it is unless it holds a packet type with a listener per receiver;
    /// then it is framed anew with the listeners' changes. (The broadcast stage ran where
    /// the batch was encoded.) A batch whose encoder found no such type is not looked into.
    fn batch(
        &self,
        frames: Vec<u8>,
        threshold: Option<usize>,
        mark: BatchMark,
        codec: &mut Codec,
    ) -> Option<Out> {
        if !self.tap.listens(Stage::Receiver) || self.tap.skips(mark) {
            return Some(Out::Batch(frames, threshold, mark));
        }
        let mut wanted = false;
        let walked = for_each_id(&frames, threshold, |id| {
            // A compressed frame hides its id: look inside.
            wanted = id.is_none_or(|id| self.tap.wants_at(Stage::Receiver, self.state, id));
            !wanted
        });
        if walked.is_err() || !wanted {
            return Some(Out::Batch(frames, threshold, mark));
        }
        // A compressed frame hid its id, not necessarily a change. Keep the original
        // buffer until the first edit; even after that, copy passing frames verbatim.
        let mut edited = None;
        let mut offset = 0usize;
        let rebuilt = for_each_framed_body(&frames, threshold, |raw, body| {
            let mut around = Around::default();
            let verdict =
                self.tap
                    .clientbound_around(self.peer, self.state, body, false, &mut around);
            if edited.is_none() && matches!(verdict, Verdict::Pass) && around.is_empty() {
                offset = offset.saturating_add(raw.len());
                return Ok(true);
            }
            let out = edited.get_or_insert_with(|| {
                let mut prefix = Vec::with_capacity(frames.len());
                prefix.extend_from_slice(frames.get(..offset).unwrap_or_default());
                prefix
            });
            for before in &around.before {
                append_listener_frame(before, threshold, codec, out);
            }
            match verdict {
                Verdict::Pass => out.extend_from_slice(raw),
                Verdict::Drop => {}
                Verdict::Replace(body) => append_listener_frame(&body, threshold, codec, out),
            }
            for after in &around.after {
                append_listener_frame(after, threshold, codec, out);
            }
            Ok(true)
        });
        match (rebuilt, edited) {
            (Ok(()), Some(out)) if out.is_empty() => None,
            (Ok(()), Some(out)) => Some(Out::Batch(out, threshold, BatchMark::UNKNOWN)),
            _ => Some(Out::Batch(frames, threshold, mark)),
        }
    }
}

/// Runs the listeners on `msg` in the connection's turn and takes the [`Urgent`] bodies sent
/// before: they go out first, ahead of `msg` and what the listeners sent around it.
fn ordered(
    tap: &mut OutTap,
    urgent: &Urgent,
    msg: Out,
    codec: &mut Codec,
) -> (std::collections::VecDeque<Vec<u8>>, Option<Out>) {
    let _turn = tap
        .tap
        .active(Direction::Clientbound)
        .then(|| urgent.turn());
    let msg = tap.filter(msg, codec);
    (urgent.take(), msg)
}

/// A listener's unencodable packet is omitted individually. Never undo other
/// listeners' cancellations or replacements by replaying the original batch.
fn append_listener_frame(
    body: &[u8],
    threshold: Option<usize>,
    codec: &mut Codec,
    out: &mut Vec<u8>,
) {
    let start = out.len();
    if encode_frame(body, threshold, codec, out).is_err() {
        out.truncate(start);
    }
}

/// A packet (`None`: cancelled) with the packets listeners sent around it, as one batch of
/// uncompressed frames that passes no listener again.
fn framed(around: &Around, body: Option<&[u8]>, codec: &mut Codec) -> Option<Out> {
    let mut out = Vec::new();
    let bodies = around
        .before
        .iter()
        .map(Vec::as_slice)
        .chain(body)
        .chain(around.after.iter().map(Vec::as_slice));
    for body in bodies {
        append_listener_frame(body, None, codec, &mut out);
    }
    (!out.is_empty()).then_some(Out::Batch(out, None, BatchMark::UNKNOWN))
}

/// The wire side of a TCP writer: framing, compression, encryption and the translation for
/// clients of an older version.
struct Wire {
    encoder: FrameEncoder,
    codec: Codec,
    /// `network.compression-level = "auto"`, `None` with a fixed level.
    auto: Option<AutoLevel>,
    buf: Vec<u8>,
    adapter: Option<Box<ClientboundHalf>>,
    /// The connection is in the play state.
    play: bool,
    /// [`crate::NetConfig::degrade_oversized_packets`].
    degrade: bool,
    /// The warnings about packets this client was not sent.
    warnings: LogLimit,
}

/// Writes `body`, or handles it as [`oversized`] when it cannot be framed. Returns false when
/// the connection is to close.
fn write_body(
    encoder: &mut FrameEncoder,
    buf: &mut Vec<u8>,
    body: &[u8],
    play: bool,
    degrade: bool,
    warnings: &mut LogLimit,
) -> bool {
    if encoder.body(body, buf).is_ok() {
        return true;
    }
    match oversized::decide(body, play, degrade, warnings) {
        Oversized::Skip => true,
        Oversized::Close => false,
        Oversized::Split(parts) => {
            for part in &parts {
                if encoder.body(part, buf).is_err() {
                    warnings.warn(
                        "Left out slots: too large to send",
                        format_args!("Left out a slot of {} bytes: too large to send", part.len()),
                    );
                }
            }
            true
        }
    }
}

/// Whether the connection stays open after a translated packet of `body` could not be framed.
fn translated_oversized(body: &[u8], play: bool, degrade: bool, warnings: &mut LogLimit) -> bool {
    !matches!(
        oversized::decide(body, play, degrade, warnings),
        Oversized::Close
    )
}

/// Logs a packet the multi-version layer could not translate for the client (it is dropped).
fn untranslatable(version: hybrid_multiversion::Version, body: &[u8], e: &hybrid_protocol::Error) {
    let id = hybrid_protocol::codec::Reader::new(body)
        .varint()
        .unwrap_or(-1);
    log::debug!(
        "multiversion: dropped untranslatable packet {id:#04x} for {}: {e}",
        version.id
    );
}

impl Wire {
    /// Frames what the adapter held back for the end of a batch ([`ClientboundHalf::flush`]).
    /// Returns false when the connection is to close.
    fn flush_adapter(&mut self) -> bool {
        let Some(a) = self.adapter.as_mut() else {
            return true;
        };
        a.flush();
        let mut open = true;
        while let Some(t) = a.pending() {
            open &= self.encoder.body(t, &mut self.buf).is_ok() || self.degrade;
        }
        open
    }

    /// Heap bytes of the send buffer and the framer's scratch buffers.
    fn heap_bytes(&self) -> usize {
        self.buf
            .capacity()
            .saturating_add(self.encoder.heap_bytes())
    }

    /// A batch that needs translation or a new threshold follows the same
    /// per-packet size policy as a single send, including skippable play packets.
    fn write_packet(&mut self, body: &[u8]) -> bool {
        let Self {
            encoder,
            buf,
            adapter,
            play,
            degrade,
            warnings,
            ..
        } = self;
        let (play, degrade) = (*play, *degrade);
        match adapter.as_mut() {
            Some(a) => {
                let mut open = match a.translate(body) {
                    Ok(Some(t)) => {
                        encoder.body(t, buf).is_ok()
                            || translated_oversized(body, play, degrade, warnings)
                    }
                    Ok(None) => true,
                    Err(e) => {
                        untranslatable(a.version(), body, &e);
                        true
                    }
                };
                while let Some(t) = a.pending() {
                    open &= encoder.body(t, buf).is_ok() || degrade;
                }
                open
            }
            None => write_body(encoder, buf, body, play, degrade, warnings),
        }
    }

    /// Appends a message to the write buffer. Returns false when the connection is to close.
    fn write(&mut self, msg: Out) -> bool {
        // A batch into an empty buffer is taken over; anything else gets the usual room.
        if self.buf.capacity() == 0 && !matches!(msg, Out::Batch(..)) {
            self.buf.reserve(KEPT_BUFFER);
        }
        let Self {
            encoder,
            codec,
            auto,
            buf,
            adapter,
            play,
            degrade,
            warnings,
        } = self;
        let (play, degrade) = (*play, *degrade);
        warnings.flush();
        match msg {
            Out::Body(body) | Out::Untapped(body) => self.write_packet(&body),
            Out::Shared(p) => {
                if let Some(a) = adapter.as_mut() {
                    let mut open = match a.translate_shared(&p) {
                        Some(t) => {
                            encoder.body(t, buf).is_ok()
                                || translated_oversized(p.body(), play, degrade, warnings)
                        }
                        None => true,
                    };
                    while let Some(t) = a.pending() {
                        open &= encoder.body(t, buf).is_ok() || degrade;
                    }
                    open
                } else {
                    let threshold = encoder.threshold();
                    // A recompressed copy is small already.
                    let large = p.len() >= compression::MIN_BYTES && !p.is_recompressed();
                    let auto = auto.as_mut().filter(|_| large);
                    // An unencodable body yields an empty frame that is skipped below.
                    let cached = match auto {
                        // A smaller copy built for a slow connection serves every one.
                        _ if p.small_frame_built(threshold).is_some() => {
                            p.small_frame_built(threshold)
                        }
                        Some(auto) => {
                            if let Some(level) = auto.level() {
                                p.small_frame(threshold, |body| {
                                    timed_frame(
                                        body,
                                        threshold,
                                        &mut Codec::new(level),
                                        auto,
                                        level,
                                    )
                                })
                            } else {
                                let base = auto.base();
                                p.frame(threshold, |body| {
                                    timed_frame(body, threshold, codec, auto, base)
                                })
                            }
                        }
                        None => p.frame(threshold, |body| {
                            let mut f = Vec::new();
                            let _ = encode_frame(body, threshold, codec, &mut f);
                            f
                        }),
                    };
                    match cached {
                        Some(frame) if !frame.is_empty() => {
                            encoder.frame(frame, buf);
                            true
                        }
                        _ => write_body(encoder, buf, p.body(), play, degrade, warnings),
                    }
                }
            }
            Out::Batch(frames, threshold, _) => {
                if adapter.is_none() && encoder.threshold() == threshold {
                    return encoder.batch_owned(frames, threshold, buf).is_ok();
                }
                let mut open = true;
                for_each_body(&frames, threshold, |body| {
                    open = self.write_packet(body);
                    Ok(open)
                })
                .is_ok()
                    && open
            }
            Out::Compression(t) => {
                encoder.set_compression(t);
                true
            }
            Out::Encryption(key, iv) => {
                encoder.enable_encryption_iv(&key, &iv);
                true
            }
            Out::LegacyEncryption(secret) => {
                encoder.enable_encryption(&secret);
                true
            }
            Out::Resume(state) => {
                encoder.resume_encryption(&state);
                true
            }
            Out::Adapter(a) => {
                *adapter = Some(a);
                true
            }
            Out::State(_) | Out::Player(..) | Out::Playing(_) | Out::Wake => true,
            Out::Close | Out::Detach(_) => false,
        }
    }
}

/// A large shared packet's frame at `level`, its compression measured for `auto`.
fn timed_frame(
    body: &[u8],
    threshold: Option<usize>,
    codec: &mut Codec,
    auto: &mut AutoLevel,
    level: i32,
) -> Vec<u8> {
    let started = hybrid_platform::time::now();
    let mut f = Vec::new();
    let _ = encode_frame(body, threshold, codec, &mut f);
    auto.compressed(level, body.len(), f.len(), started.elapsed());
    f
}

/// What a TCP writer holds on to while it runs.
pub(crate) struct Hold {
    /// The connection's slot of the connection limit, released when the socket is closed.
    #[allow(dead_code, reason = "held for its drop, which frees the slot")]
    pub(crate) slot: Arc<crate::limits::Slot>,
    /// [`crate::NetConfig::write_timeout`].
    pub(crate) write_timeout: Duration,
    /// [`crate::NetConfig::degrade_oversized_packets`].
    pub(crate) degrade: bool,
}

/// How long the read side of a player's connection the server ended stays open, and how many
/// bytes it drops meanwhile, so the client reads the queued packets up to the end instead of
/// a reset ([`drain`]).
const DRAIN_TIME: Duration = Duration::from_secs(10);
const DRAIN_BYTES: usize = 1 << 20;

/// Reads and drops what a client still sends after the server ended its connection, until the
/// client closes it (after the disconnect packet and the end of the stream) or the drain gives
/// up. Closing a socket with unread data sends a reset, and a client that gets it may lose the
/// packets it has not handled yet, the disconnect reason among them ("connection reset", #601).
pub(crate) async fn drain(mut read: hybrid_platform::net::tcp::OwnedReadHalf) {
    let mut buf = [0u8; 4096];
    let mut left = DRAIN_BYTES;
    let _ = tokio::time::timeout(DRAIN_TIME, async {
        while left > 0 {
            match tokio::io::AsyncReadExt::read(&mut read, &mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => left = left.saturating_sub(n),
            }
        }
    })
    .await;
}

/// Once the connection is closed, its writer gets this long to write what is still queued
/// (the disconnect packet last); then it drops the socket. A client that reads at a trickle
/// cannot keep a closed connection's writer, socket and slot.
const CLOSE_GRACE: Duration = Duration::from_secs(5);
/// Bytes a client has to take per write timeout while the writer waits on it: reading a byte
/// now and then does not keep a connection open.
const MIN_WINDOW_BYTES: usize = 16 * 1024;

/// When a writer has to be done once its connection is closed ([`CLOSE_GRACE`]).
struct Closing {
    closed: Arc<AtomicBool>,
    deadline: Option<hybrid_platform::time::Instant>,
}

impl Closing {
    /// The time left before the writer gives up: `None` while the connection is open.
    fn left(&mut self) -> Option<Duration> {
        if self.deadline.is_none() && self.closed.load(Ordering::Relaxed) {
            self.deadline = hybrid_platform::time::now().checked_add(CLOSE_GRACE);
        }
        self.deadline
            .map(|d| d.saturating_duration_since(hybrid_platform::time::now()))
    }
}

/// Writes all of `data`, giving up once the socket takes no byte for `timeout`, less than
/// [`MIN_WINDOW_BYTES`] in a `timeout`, or the connection was closed [`CLOSE_GRACE`] ago: a
/// client that stops reading cannot keep its socket and queue open.
async fn write_bounded<W: tokio::io::AsyncWrite + Unpin>(
    socket: &mut W,
    mut data: &[u8],
    timeout: Duration,
    closing: &mut Closing,
) -> std::io::Result<()> {
    let mut window = hybrid_platform::time::now();
    let mut window_bytes = 0usize;
    while !data.is_empty() {
        let wait = match closing.left() {
            Some(left) if left.is_zero() => return Err(std::io::ErrorKind::TimedOut.into()),
            Some(left) => left.min(timeout),
            None => timeout,
        };
        let n = tokio::time::timeout(wait, socket.write(data))
            .await
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::TimedOut))??;
        if n == 0 {
            return Err(std::io::ErrorKind::WriteZero.into());
        }
        data = data.get(n..).unwrap_or_default();
        window_bytes = window_bytes.saturating_add(n);
        if window.elapsed() >= timeout {
            if window_bytes < MIN_WINDOW_BYTES {
                return Err(std::io::ErrorKind::TimedOut.into());
            }
            window = hybrid_platform::time::now();
            window_bytes = 0;
        }
    }
    Ok(())
}

/// Writes to a TCP socket.
#[allow(
    clippy::too_many_arguments,
    reason = "the parts of one connection's writer"
)]
pub(crate) async fn tcp_writer(
    mut socket: hybrid_platform::net::tcp::OwnedWriteHalf,
    mut rx: OutReceiver,
    queued: Arc<AtomicUsize>,
    levels: compression::Levels,
    sent: Arc<SentLog>,
    tap: Arc<PacketTap>,
    peer: Peer,
    hold: Hold,
) {
    let mut wire = Wire {
        encoder: FrameEncoder::new(),
        codec: Codec::new(levels.base),
        auto: levels.auto.then(|| AutoLevel::new(levels.base)),
        buf: Vec::with_capacity(KEPT_BUFFER),
        adapter: None,
        play: false,
        degrade: hold.degrade,
        warnings: LogLimit::default(),
    };
    let congested = Arc::clone(&rx.congested);
    let mut closing = Closing {
        closed: Arc::clone(&rx.closed),
        deadline: None,
    };
    let mut tap = OutTap::new(tap, peer);
    let mut open = true;
    // A full buffer was written with messages left in the queue.
    let mut more = false;
    let mut detach = None;
    // The buffers hold memory from a write since the last release.
    let mut holds = true;
    while open {
        let first = if more {
            rx.try_recv().ok()
        } else {
            match rx.next_write(holds).await {
                Next::Msg(msg) => Some(msg),
                Next::Gone => None,
                Next::Idle => {
                    wire.buf = Vec::new();
                    wire.encoder.trim(0);
                    rx.buffers.write.store(wire.heap_bytes(), Ordering::Relaxed);
                    holds = false;
                    continue;
                }
            }
        };
        holds = true;
        let Some(first) = first else {
            if more {
                more = false;
                continue;
            }
            break;
        };
        let ms = sent.now_ms();
        let mut next = Some(first);
        more = false;
        while let Some(msg) = next.take() {
            let consumed = msg.queued();
            let (early, msg) = ordered(&mut tap, &rx.urgent, msg, &mut wire.codec);
            let consumed = early
                .iter()
                .map(|body| charge(body.len()))
                .fold(consumed, usize::saturating_add);
            for msg in early.into_iter().map(Out::Untapped).chain(msg) {
                record(&sent, ms, &msg);
                if let Out::Detach(to) = msg {
                    detach = Some(to);
                    open = false;
                    break;
                }
                let closing = matches!(msg, Out::Close);
                // The packet tap takes the state messages and keeps the state.
                wire.play = tap.state == State::Play;
                open = wire.write(msg);
                if !open {
                    if !closing {
                        rx.fail("a packet could not be framed (too large)".to_owned());
                    }
                    break;
                }
            }
            queued.fetch_sub(consumed, Ordering::Relaxed);
            if !open {
                break;
            }
            if wire.buf.len() < 256 * 1024 {
                next = rx.try_recv().ok();
            } else {
                more = true;
            }
        }
        // Packets the multi-version layer holds for the end of a batch (one tick).
        if !wire.flush_adapter() {
            break;
        }
        if !wire.buf.is_empty() {
            let done = match socket.try_write(&wire.buf) {
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => 0,
                Err(e) => {
                    rx.fail(format!("writing to the socket failed: {e}"));
                    break;
                }
            };
            if done < wire.buf.len() {
                // The link is slower than what was sent: the senders hold back meanwhile.
                congested.store(true, Ordering::Relaxed);
                let started = hybrid_platform::time::now();
                let written = write_bounded(
                    &mut socket,
                    wire.buf.get(done..).unwrap_or_default(),
                    hold.write_timeout,
                    &mut closing,
                )
                .await;
                congested.store(false, Ordering::Relaxed);
                if let Err(e) = written {
                    rx.fail(if e.kind() == std::io::ErrorKind::TimedOut {
                        format!(
                            "the client took too little data for {} s (write timeout)",
                            hold.write_timeout.as_secs()
                        )
                    } else {
                        format!("writing to the socket failed: {e}")
                    });
                    break;
                }
                if let Some(auto) = &mut wire.auto {
                    auto.waited(wire.buf.len().saturating_sub(done), started.elapsed());
                }
            }
            wire.buf.clear();
        }
        // Bursts (the chunks of a join) and taken-over batches grow the buffers; give that
        // memory back.
        if wire.buf.capacity() > KEPT_BUFFER {
            wire.buf = Vec::new();
        }
        wire.encoder.trim(IDLE_BUFFER_MAX);
        rx.buffers.write.store(wire.heap_bytes(), Ordering::Relaxed);
    }
    // A failed write leaves the stream in an unknown state: it ends instead.
    if let Some(to) = detach.filter(|_| rx.cause.get().is_none()) {
        let cipher = wire.encoder.cipher_state();
        let _ = to.send(Detached { socket, cipher });
        return;
    }
    let shutdown = closing
        .left()
        .map_or(hold.write_timeout, |left| left.min(hold.write_timeout));
    let _ = tokio::time::timeout(shutdown, socket.shutdown()).await;
    // The socket closes here; then the connection's slot is free.
    drop(socket);
    drop(hold);
}

/// Forwards to a virtual connection: plain packet bodies, no framing, compression or cipher.
pub(crate) async fn virtual_writer(
    mut tx: crate::BodySender,
    mut rx: OutReceiver,
    queued: Arc<AtomicUsize>,
    sent: Arc<SentLog>,
    tap: Arc<PacketTap>,
    peer: Peer,
) {
    let mut adapter: Option<Box<ClientboundHalf>> = None;
    let mut tap = OutTap::new(tap, peer);
    let mut codec = Codec::default();
    'messages: while let Some(msg) = rx.recv().await {
        queued.fetch_sub(msg.queued(), Ordering::Relaxed);
        let (early, msg) = ordered(&mut tap, &rx.urgent, msg, &mut codec);
        let early = early.into_iter().map(|body| {
            queued.fetch_sub(charge(body.len()), Ordering::Relaxed);
            Out::Untapped(body)
        });
        for msg in early.chain(msg) {
            record(&sent, sent.now_ms(), &msg);
            let mut more = Vec::new();
            let body = match msg {
                Out::Batch(frames, threshold, _) => {
                    let mut bodies = Vec::new();
                    if for_each_body(&frames, threshold, |body| {
                        match adapter.as_mut() {
                            Some(a) => {
                                match a.translate(body) {
                                    Ok(Some(t)) => bodies.push(t.to_vec()),
                                    Ok(None) => {}
                                    Err(e) => untranslatable(a.version(), body, &e),
                                }
                                while let Some(t) = a.pending() {
                                    bodies.push(t.to_vec());
                                }
                            }
                            None => bodies.push(body.to_vec()),
                        }
                        Ok(true)
                    })
                    .is_err()
                    {
                        break 'messages;
                    }
                    for body in bodies {
                        if tx.send(body).await.is_err() {
                            return;
                        }
                    }
                    continue;
                }
                Out::Body(b) | Out::Untapped(b) => match adapter.as_mut() {
                    Some(a) => {
                        let version = a.version();
                        let t = a
                            .translate(&b)
                            .unwrap_or_else(|e| {
                                untranslatable(version, &b, &e);
                                None
                            })
                            .map(<[u8]>::to_vec);
                        while let Some(t) = a.pending() {
                            more.push(t.to_vec());
                        }
                        t
                    }
                    None => Some(b),
                },
                Out::Shared(p) => match adapter.as_mut() {
                    Some(a) => {
                        let t = a.translate_shared(&p).map(<[u8]>::to_vec);
                        while let Some(t) = a.pending() {
                            more.push(t.to_vec());
                        }
                        t
                    }
                    None => Some(p.body().to_vec()),
                },
                Out::Adapter(a) => {
                    adapter = Some(a);
                    continue;
                }
                Out::Compression(_)
                | Out::Encryption(..)
                | Out::LegacyEncryption(_)
                | Out::Resume(_)
                | Out::State(_)
                | Out::Player(..)
                | Out::Playing(_)
                | Out::Wake => continue,
                Out::Close | Out::Detach(_) => break 'messages,
            };
            if let Some(body) = body
                && tx.send(body).await.is_err()
            {
                break 'messages;
            }
            for body in more {
                if tx.send(body).await.is_err() {
                    return;
                }
            }
        }
        // Nothing more queued: the end of a batch, for what the adapter holds back.
        if rx.is_empty()
            && let Some(a) = adapter.as_mut()
        {
            a.flush();
            let mut held = Vec::new();
            while let Some(t) = a.pending() {
                held.push(t.to_vec());
            }
            for body in held {
                if tx.send(body).await.is_err() {
                    return;
                }
            }
        }
    }
}

/// Notes a packet message in the connection's [`SentLog`] (before any version translation,
/// so the names are this version's).
fn record(sent: &SentLog, ms: u64, msg: &Out) {
    match msg {
        Out::Body(body) | Out::Untapped(body) => sent.body(ms, body),
        Out::Shared(p) => sent.shared(ms, p.id(), p.len()),
        Out::Batch(frames, threshold, _) => sent.frames(ms, frames, threshold.is_some()),
        _ => {}
    }
}

#[cfg(test)]
mod tests;
