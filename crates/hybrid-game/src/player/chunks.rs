//! The chunks a player sees and their sending: Vanilla's `ChunkTrackingView`,
//! `ChunkMap.updateChunkTracking` and `PlayerChunkSender` (batches paced by the client's
//! `chunk_batch_received` feedback).
//!
//! Per player the work is bounded: a view change touches only the chunks entering or leaving,
//! and one tick sends at most the client's desired batch size (at most 64 chunks).

use hybrid_base::java_long_set::{JavaLongSet, least_k};
use std::sync::Arc;

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashSet;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::{
    ChunkBatchFinished, ChunkBatchStart, ForgetLevelChunk, SetChunkCacheCenter,
};

use hybrid_world::chunks::ReadyChanges;

use super::ChunkView;
use super::sink::PacketSink;

/// `PlayerChunkSender.MIN_CHUNKS_PER_TICK`.
const MIN_CHUNKS_PER_TICK: f32 = 0.01;
/// `PlayerChunkSender.MAX_CHUNKS_PER_TICK`.
const MAX_CHUNKS_PER_TICK: f32 = 64.0;
/// `PlayerChunkSender.START_CHUNKS_PER_TICK`.
const START_CHUNKS_PER_TICK: f32 = 9.0;
/// `PlayerChunkSender.MAX_UNACKNOWLEDGED_BATCHES`.
const MAX_UNACKNOWLEDGED_BATCHES: i32 = 10;
/// Ticks after its last centre change a view still counts as moving (a flying player crosses
/// a chunk every few ticks, a walking one about every 70).
const MOVING_TICKS: u32 = 40;
/// How far ahead of a moving view's centre its chunks are ordered from, in chunks.
const MAX_LEAD: i32 = 4;
/// Fast view fill: the first batch takes every ready chunk within this Chebyshev distance
/// (`PrepareSpawnTask.PREPARE_CHUNK_RADIUS`: they are full when the player is placed).
const FIRST_BATCH_RADIUS: u32 = 3;
/// Fast view fill: a tick's chunks go out in at most this many batches (half of
/// [`MAX_UNACKNOWLEDGED_BATCHES`], so a client with a long round trip keeps room).
const MAX_SPLIT_BATCHES: usize = 5;
/// Fast view fill: the smallest split batch.
const MIN_SPLIT_BATCH: usize = 2;

/// The most sent and forgotten chunks [`PlayerChunks::take_reported`] keeps between two
/// player ticks.
const MAX_REPORTED: usize = 4096;
/// Capacity of an emptied set of pending chunks that is kept: the chunks of a step of the
/// view fit, those of a whole view (a join) are given back once sent.
const KEPT_SET: usize = 128;

/// Where chunk packets come from: the world runtime, or a placeholder generator until it
/// exists. Packets are encoded once per chunk and shared by all players that receive it.
pub trait ChunkSource {
    /// The `level_chunk_with_light` packet of a loaded, complete chunk; `None` while the chunk
    /// is not ready.
    fn chunk_packet(&self, pos: ChunkPos) -> Option<Arc<SharedPacket>>;

    /// [`ChunkSource::chunk_packet`] for the player behind `sink`: a source that treats a
    /// packet another player asks for differently tells the players apart by it.
    fn chunk_packet_for(&self, pos: ChunkPos, _sink: &dyn PacketSink) -> Option<Arc<SharedPacket>> {
        self.chunk_packet(pos)
    }

    /// Whether [`ChunkSource::chunk_packet`] would return a packet; sources override it when
    /// they can tell without encoding.
    fn is_ready(&self, pos: ChunkPos) -> bool {
        self.chunk_packet(pos).is_some()
    }

    /// Which light the packet [`ChunkSource::chunk_packet`] returned last for `pos` holds: the
    /// stamp of the chunk's light change not broadcast yet at its encoding, 0 for none. A
    /// player that got it needs no light update with that stamp.
    fn light_stamp(&self, _pos: ChunkPos) -> u64 {
        0
    }
}

/// `ChunkTrackingView.Positioned`.
impl ChunkView {
    /// `ChunkTrackingView.isWithinDistance`.
    pub fn contains(&self, pos: ChunkPos, include_neighbors: bool) -> bool {
        let buffer = if include_neighbors { 2 } else { 1 };
        let dx = i64::from(
            pos.x
                .saturating_sub(self.center.x)
                .saturating_abs()
                .saturating_sub(buffer)
                .max(0),
        );
        let dz = i64::from(
            pos.z
                .saturating_sub(self.center.z)
                .saturating_abs()
                .saturating_sub(buffer)
                .max(0),
        );
        let r = i64::from(self.view_distance);
        dx.saturating_mul(dx).saturating_add(dz.saturating_mul(dz)) < r.saturating_mul(r)
    }

    fn min_x(&self) -> i32 {
        self.center
            .x
            .saturating_sub(self.view_distance)
            .saturating_sub(1)
    }

    fn max_x(&self) -> i32 {
        self.center
            .x
            .saturating_add(self.view_distance)
            .saturating_add(1)
    }

    fn min_z(&self) -> i32 {
        self.center
            .z
            .saturating_sub(self.view_distance)
            .saturating_sub(1)
    }

    fn max_z(&self) -> i32 {
        self.center
            .z
            .saturating_add(self.view_distance)
            .saturating_add(1)
    }

    fn square_intersects(&self, other: &ChunkView) -> bool {
        self.min_x() <= other.max_x()
            && self.max_x() >= other.min_x()
            && self.min_z() <= other.max_z()
            && self.max_z() >= other.min_z()
    }

    fn for_each(&self, mut f: impl FnMut(ChunkPos)) {
        for x in self.min_x()..=self.max_x() {
            for z in self.min_z()..=self.max_z() {
                let pos = ChunkPos::new(x, z);
                if self.contains(pos, true) {
                    f(pos);
                }
            }
        }
    }
}

/// `ChunkPos.distanceSquared` with wrapping like Java's int arithmetic.
fn distance_squared(a: ChunkPos, b: ChunkPos) -> i32 {
    let dx = a.x.wrapping_sub(b.x);
    let dz = a.z.wrapping_sub(b.z);
    dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz))
}

pub use crate::state::player::chunks::PlayerChunks;

impl PlayerChunks {
    /// A player without a view yet. In-memory connections get all pending chunks at once
    /// (Vanilla's `memoryConnection`).
    pub fn new(memory_connection: bool) -> PlayerChunks {
        PlayerChunks {
            view: None,
            pending: FxHashSet::default(),
            ordered: JavaLongSet::new(),
            refreshing: FxHashSet::default(),
            unchecked: FxHashSet::default(),
            check_all: false,
            memory_connection,
            all_at_once: memory_connection,
            desired_chunks_per_tick: START_CHUNKS_PER_TICK,
            batch_quota: 0.0,
            unacknowledged_batches: 0,
            max_unacknowledged_batches: 1,
            scratch: Vec::new(),
            sent_radius: None,
            motion: (0, 0),
            still_ticks: 0,
            fast_fill: false,
            min_rate: 0.0,
            floor: crate::state::player::chunk_floor::ChunkFloor::default(),
            max_moving_rate: 0.0,
            sent_light: Vec::new(),
            reported: Vec::new(),
            entity_overrides: hybrid_base::hash::FxHashMap::default(),
        }
    }

    /// The pacing beyond Vanilla (`performance.chunks`). `fast-view-fill`: a first
    /// batch with the ready chunks around the centre, then a tick's chunks in several small
    /// batches while none is unacknowledged; only the framing changes, so the client's
    /// batch-size estimate settles sooner. `min-chunks-per-tick`:
    /// each tick the player gets at least that many chunks (as far as ready), even when its
    /// client asks for fewer: the Vanilla client takes the time its chunks spend on a slow link
    /// for its own work and asks for a fraction of what the link carries. The floor holds only
    /// while the client confirmed every earlier batch, and only as much of it as the connection
    /// carries without a queue
    /// ([`ChunkFloor`](crate::state::player::chunk_floor::ChunkFloor)); a congested
    /// connection gets nothing until it drained. `player-max-send-rate` (chunks per
    /// second): the most chunks a view that moves gets (Paper's per-player send rate).
    pub fn set_pacing(&mut self, rules: &hybrid_config::ChunkRules) {
        self.fast_fill = rules.fast_view_fill;
        self.min_rate = f32::from(rules.min_rate);
        self.max_moving_rate = rules
            .max_send_rate
            .get()
            .map_or(0.0, |r| f32::from(r) / 20.0);
    }

    /// Whether the player is an in-process client (test bots).
    pub fn is_memory_connection(&self) -> bool {
        self.memory_connection
    }

    /// Sends the chunks of an in-process client in batches within the quota, as over a
    /// network connection, and lets its view stand still (a parity client stands in for the
    /// Vanilla recorder's player, whose connection is not a memory connection and which joins
    /// where it stands: its first chunks are those nearest to it).
    pub fn send_in_batches(&mut self) {
        self.all_at_once = false;
        self.motion = (0, 0);
    }

    /// Where a moving view heads: its centre moved ahead in the direction of its last step
    /// (by up to a third of the view distance). `None` for a view that stands still or jumped.
    /// Chunks nearer to it are sent (and generated) first; Vanilla orders by the centre only,
    /// the chunks themselves are the same.
    pub fn focus(&self) -> Option<ChunkPos> {
        let view = self.view?;
        if self.motion == (0, 0) || self.still_ticks > MOVING_TICKS {
            return None;
        }
        let lead = (view.view_distance / 3).clamp(1, MAX_LEAD);
        Some(ChunkPos::new(
            view.center
                .x
                .saturating_add(self.motion.0.saturating_mul(lead)),
            view.center
                .z
                .saturating_add(self.motion.1.saturating_mul(lead)),
        ))
    }

    /// The current view.
    pub fn view(&self) -> Option<ChunkView> {
        self.view
    }

    /// `isPending`: the chunk is in view but not sent yet.
    pub fn is_pending(&self, pos: ChunkPos) -> bool {
        self.pending.contains(&pos)
    }

    /// Whether the client has no terrain at `pos`: the chunk is outside the view or was not
    /// sent yet. False before the first view (nothing known).
    pub fn lacks_terrain(&self, pos: ChunkPos) -> bool {
        self.view.is_some_and(|view| {
            !view.contains(pos, true)
                || (self.pending.contains(&pos) && !self.refreshing.contains(&pos))
        })
    }

    /// The chunks the client has (Paper's `Player.getSentChunks`): those in view that went out
    /// at least once.
    pub fn for_each_sent(&self, mut f: impl FnMut(ChunkPos)) {
        if let Some(view) = self.view {
            view.for_each(|pos| {
                if !self.pending.contains(&pos) || self.refreshing.contains(&pos) {
                    f(pos);
                }
            });
        }
    }

    /// A plugin's `World.refreshChunk`: a chunk in view goes out again with a later batch.
    /// Whether it is in view.
    pub fn resend(&mut self, pos: ChunkPos) -> bool {
        if !self.view.is_some_and(|v| v.contains(pos, true)) {
            return false;
        }
        self.sent_radius = None;
        if self.pending.insert(pos) {
            self.refreshing.insert(pos);
            self.unchecked.insert(pos);
        }
        true
    }

    /// The Chebyshev distance from `center` of the nearest pending chunk (`i32::MAX` when
    /// none): no chunk closer to `center` is pending.
    pub fn sent_radius(&mut self, center: ChunkPos) -> i32 {
        if let Some((at, radius)) = self.sent_radius
            && at == center
        {
            return radius;
        }
        let radius = self
            .pending
            .iter()
            .map(|p| p.x.abs_diff(center.x).max(p.z.abs_diff(center.z)))
            .min()
            .map_or(i32::MAX, |d| i32::try_from(d).unwrap_or(i32::MAX));
        self.sent_radius = Some((center, radius));
        radius
    }

    /// `updateChunkTracking` / `applyChunkTrackingView`: moves the view to `center` with
    /// `distance`. Sends the new centre, queues entering chunks and forgets leaving ones.
    pub fn update_view(&mut self, center: ChunkPos, distance: i32, sink: &dyn PacketSink) {
        let next = ChunkView {
            center,
            view_distance: distance,
        };
        let previous = self.view;
        if previous == Some(next) {
            return;
        }
        self.sent_radius = None;
        if previous.is_none_or(|p| p.center != center) {
            sink.send(&SetChunkCacheCenter {
                x: center.x,
                z: center.z,
            });
            let step = previous.map(|p| {
                (
                    center.x.saturating_sub(p.center.x),
                    center.z.saturating_sub(p.center.z),
                )
            });
            self.motion = match step {
                // A step to a neighbouring chunk (or two, when fast): the view moves.
                Some((dx, dz)) if dx.abs() <= 2 && dz.abs() <= 2 => (dx.signum(), dz.signum()),
                _ => (0, 0),
            };
            self.still_ticks = 0;
        }
        match previous {
            Some(last) if last.square_intersects(&next) => {
                for x in last.min_x().min(next.min_x())..=last.max_x().max(next.max_x()) {
                    for z in last.min_z().min(next.min_z())..=last.max_z().max(next.max_z()) {
                        let pos = ChunkPos::new(x, z);
                        let saw = last.contains(pos, true);
                        let sees = next.contains(pos, true);
                        if saw != sees {
                            if sees {
                                self.add_pending(pos);
                            } else {
                                self.drop_chunk(pos, sink);
                            }
                        }
                    }
                }
            }
            Some(last) => {
                last.for_each(|pos| self.drop_chunk(pos, sink));
                next.for_each(|pos| self.add_pending(pos));
            }
            None => next.for_each(|pos| self.add_pending(pos)),
        }
        self.view = Some(next);
    }

    /// Forgets the view and all pending chunks without packets: the client dropped its level
    /// (respawn) or the player died (a dead player tracks no chunks); the next
    /// [`update_view`](Self::update_view) queues every chunk again.
    pub fn reset(&mut self) {
        self.view = None;
        self.motion = (0, 0);
        self.pending.clear();
        self.ordered = JavaLongSet::new();
        self.refreshing.clear();
        self.unchecked.clear();
        self.check_all = false;
        self.sent_radius = None;
        self.sent_light.clear();
    }

    /// A chunk entered the view: it waits to be sent, its readiness is checked with the next
    /// batch.
    fn add_pending(&mut self, pos: ChunkPos) {
        if self.pending.insert(pos) {
            self.unchecked.insert(pos);
        }
    }

    /// The chunks of the world that may have become ready since the last call
    /// ([`Chunks::take_ready_changes`]): those this player waits for are checked with its
    /// next batch. Every change of the world goes to every player once, before it chooses a
    /// batch; a player that chooses none keeps them for the next.
    ///
    /// [`Chunks::take_ready_changes`]: hybrid_world::chunks::Chunks::take_ready_changes
    pub fn note_ready(&mut self, changes: &ReadyChanges) {
        if changes.all() {
            self.check_all = true;
            return;
        }
        let Some(view) = self.view else {
            return;
        };
        if self.pending.is_empty() {
            return;
        }
        let (min_x, max_x) = (view.min_x(), view.max_x());
        let (min_z, max_z) = (view.min_z(), view.max_z());
        let chunks = changes.chunks();
        // Sorted by x: only the part within the view's columns.
        let from = chunks.partition_point(|p| p.x < min_x);
        for &pos in chunks.get(from..).unwrap_or_default() {
            if pos.x > max_x {
                break;
            }
            if pos.z >= min_z
                && pos.z <= max_z
                && self.pending.contains(&pos)
                && !self.ordered.contains(pos.as_long())
            {
                self.unchecked.insert(pos);
            }
        }
    }

    /// Calls `f` with the chunks of `sorted` (by x, then z, as [`ReadyChanges::chunks`]) this
    /// player waits for; reads only.
    pub fn for_each_pending_in(&self, sorted: &[ChunkPos], mut f: impl FnMut(ChunkPos)) {
        let Some(view) = self.view else {
            return;
        };
        if self.pending.is_empty() {
            return;
        }
        let (min_z, max_z) = (view.min_z(), view.max_z());
        let from = sorted.partition_point(|p| p.x < view.min_x());
        for &pos in sorted.get(from..).unwrap_or_default() {
            if pos.x > view.max_x() {
                break;
            }
            if pos.z >= min_z && pos.z <= max_z && self.pending.contains(&pos) {
                f(pos);
            }
        }
    }

    /// `dropChunk`.
    fn drop_chunk(&mut self, pos: ChunkPos, sink: &dyn PacketSink) {
        self.sent_radius = None;
        if !self.unchecked.is_empty() {
            self.unchecked.remove(&pos);
        }
        // A chunk waiting to go out again is still on the client.
        let refreshing = !self.refreshing.is_empty() && self.refreshing.remove(&pos);
        self.ordered.remove(pos.as_long());
        if !self.pending.remove(&pos) || refreshing {
            sink.send(&ForgetLevelChunk { pos: pos.as_long() });
            self.report(pos, false);
        }
    }

    fn report(&mut self, pos: ChunkPos, sent: bool) {
        if self.reported.len() < MAX_REPORTED {
            self.reported.push((pos, sent));
        }
    }

    /// The chunks sent (true) and forgotten (false) since the last call, in that order
    /// (Paper's `PlayerChunkLoadEvent` and `PlayerChunkUnloadEvent`).
    pub fn take_reported(&mut self) -> Vec<(ChunkPos, bool)> {
        std::mem::take(&mut self.reported)
    }

    /// `sendNextChunks`: one batch per tick, sized by the client's feedback. The batch takes
    /// the pending chunks that are ready, nearest to the [`focus`](Self::focus) (the centre
    /// while standing) first; Vanilla takes the nearest pending ones and sends those that are
    /// ready, so a batch stays small while the nearest still generate. With
    /// [`set_pacing`](Self::set_pacing) the first batch and the framing differ.
    pub fn send_next_chunks(&mut self, source: &dyn ChunkSource, sink: &dyn PacketSink) {
        self.choose_next_chunks(source, sink);
        self.send_chosen_chunks(source, sink);
    }

    /// The first half of [`Self::send_next_chunks`]: chooses this tick's batch
    /// ([`Self::chosen_chunks`], nearest first) with only [`ChunkSource::is_ready`]; it goes
    /// out with [`Self::send_chosen_chunks`]. The two halves let a world encode the chunk
    /// packets its players chose once, between them.
    pub fn choose_next_chunks(&mut self, source: &dyn ChunkSource, sink: &dyn PacketSink) {
        self.scratch.clear();
        self.still_ticks = self.still_ticks.saturating_add(1);
        // A congested connection gets its chunks once it drained, the nearest then.
        if self.unacknowledged_batches >= self.max_unacknowledged_batches || sink.is_congested() {
            return;
        }
        // The floor adds a batch only once the client confirmed every earlier one, so at most
        // one of its batches is on the way and queues ahead of other packets.
        let floor = if self.unacknowledged_batches == 0 {
            self.floor.rate(self.min_rate)
        } else {
            0.0
        };
        let mut rate = self.desired_chunks_per_tick.max(floor);
        if self.max_moving_rate > 0.0 && self.focus().is_some() {
            rate = rate.min(self.max_moving_rate);
        }
        let max_batch_size = rate.max(1.0);
        self.batch_quota = (self.batch_quota + rate).min(max_batch_size);
        self.choose_batch(source);
    }

    /// The chunks [`Self::choose_next_chunks`] chose, until they are sent.
    pub fn chosen_chunks(&self) -> &[ChunkPos] {
        &self.scratch
    }

    /// [`Self::send_next_chunks`] between ticks, for chunks that went live then: a batch of
    /// the pending chunks that are ready within the quota left from the last tick (it grows
    /// only per tick), so the rate stays the same. It leaves room for the next tick's batch
    /// under the client's limit of unacknowledged batches.
    pub fn send_ready_chunks(&mut self, source: &dyn ChunkSource, sink: &dyn PacketSink) {
        self.scratch.clear();
        if self.unacknowledged_batches.saturating_add(1) >= self.max_unacknowledged_batches
            || sink.is_congested()
        {
            return;
        }
        self.choose_batch(source);
        self.send_chosen_chunks(source, sink);
    }

    /// Chooses one batch of the pending chunks that are ready, nearest first, within the
    /// quota ([`Self::chosen_chunks`]).
    fn choose_batch(&mut self, source: &dyn ChunkSource) {
        if self.batch_quota < 1.0 || self.pending.is_empty() {
            return;
        }
        let Some(view) = self.view else {
            return;
        };
        let center = self.focus().unwrap_or(view.center);
        // The quota is at most 64 here.
        let mut max = usize::try_from(hybrid_base::math::floor_f(self.batch_quota)).unwrap_or(0);
        self.order_ready(source);
        let chosen = &mut self.scratch;
        chosen.extend(self.ordered.iter().map(ChunkPos::from_long));
        // Before the client's first answer: everything ready around the spawn at once.
        let first = self.max_unacknowledged_batches == 1;
        if self.fast_fill && first {
            let near = chosen
                .iter()
                .filter(|p| {
                    p.x.abs_diff(center.x).max(p.z.abs_diff(center.z)) <= FIRST_BATCH_RADIUS
                })
                .count();
            max = max.max(near);
        }
        let key = |pos: &ChunkPos| distance_squared(center, *pos);
        if !self.all_at_once && chosen.len() > max {
            // `Comparators.least`: the `max` nearest, ties as the selection leaves them.
            let least = least_k(chosen.iter().copied(), max, key);
            chosen.clear();
            chosen.extend(least);
        } else {
            chosen.sort_by_key(key);
        }
    }

    /// Brings [`Self::ordered`] up to date: the chunks no longer pending leave it, the pending
    /// ones that became ready join it in view order (x, then z), as they would join Vanilla's
    /// `pendingChunks`.
    fn order_ready(&mut self, source: &dyn ChunkSource) {
        let gone: Vec<i64> = self
            .ordered
            .iter()
            .filter(|&k| !self.pending.contains(&ChunkPos::from_long(k)))
            .collect();
        for k in gone {
            self.ordered.remove(k);
        }
        // Only chunks that became pending or may have become ready since the last check can
        // join: the others were not ready then and are not now.
        let candidates: Vec<ChunkPos> = if std::mem::take(&mut self.check_all) {
            self.unchecked.clear();
            self.pending.iter().copied().collect()
        } else {
            self.unchecked.drain().collect()
        };
        let mut ready: Vec<ChunkPos> = candidates
            .into_iter()
            .filter(|&pos| {
                self.pending.contains(&pos)
                    && !self.ordered.contains(pos.as_long())
                    && source.is_ready(pos)
            })
            .collect();
        ready.sort_unstable_by_key(|p| (p.x, p.z));
        for pos in ready {
            self.ordered.add(pos.as_long());
        }
    }

    /// Sends the batch [`Self::choose_next_chunks`] chose: the second half of
    /// [`Self::send_next_chunks`].
    pub fn send_chosen_chunks(&mut self, source: &dyn ChunkSource, sink: &dyn PacketSink) {
        let mut chosen = std::mem::take(&mut self.scratch);
        let mut packets = Vec::with_capacity(chosen.len());
        for &pos in &chosen {
            if let Some(packet) = source.chunk_packet_for(pos, sink) {
                self.pending.remove(&pos);
                if !self.unchecked.is_empty() {
                    self.unchecked.remove(&pos);
                }
                self.ordered.remove(pos.as_long());
                if !self.refreshing.is_empty() {
                    self.refreshing.remove(&pos);
                }
                self.sent_radius = None;
                packets.push(packet);
                if self.reported.len() < MAX_REPORTED {
                    self.reported.push((pos, true));
                }
                let stamp = source.light_stamp(pos);
                if stamp != 0 {
                    self.sent_light.push((pos, stamp));
                }
            }
        }
        chosen.clear();
        self.scratch = chosen;
        self.release_sent_sets();
        if packets.is_empty() {
            return;
        }
        // Small batches only while the client has answered every earlier one.
        let first = self.max_unacknowledged_batches == 1;
        let batches = if self.fast_fill && !first && self.unacknowledged_batches == 0 {
            (packets.len() / MIN_SPLIT_BATCH).clamp(1, MAX_SPLIT_BATCHES)
        } else {
            1
        };
        let size = packets.len().div_ceil(batches);
        let now = hybrid_platform::time::now();
        for batch in packets.chunks(size) {
            self.unacknowledged_batches = self.unacknowledged_batches.saturating_add(1);
            self.floor.sent(now);
            sink.send(&ChunkBatchStart);
            for packet in batch {
                sink.send_shared(packet);
            }
            let count = i32::try_from(batch.len()).unwrap_or(i32::MAX);
            sink.send(&ChunkBatchFinished { batch_size: count });
        }
        let count = u16::try_from(packets.len()).unwrap_or(u16::MAX);
        self.batch_quota -= f32::from(count);
    }

    /// Once every pending chunk went out, gives back the sets a large burst (the view of a
    /// join) grew; the few chunks of a step keep theirs. Only their order of iteration could
    /// differ, and every reader sorts what it takes from them.
    fn release_sent_sets(&mut self) {
        // Emptied by every readiness check: a join's view need not wait for the last chunk.
        if self.unchecked.is_empty() && self.unchecked.capacity() > KEPT_SET {
            self.unchecked = FxHashSet::default();
        }
        if !self.pending.is_empty() {
            return;
        }
        // `unchecked` and `refreshing` only hold pending chunks.
        for set in [&mut self.pending, &mut self.unchecked, &mut self.refreshing] {
            if set.is_empty() && set.capacity() > KEPT_SET {
                *set = FxHashSet::default();
            }
        }
    }

    /// Whether the chunk packet sent since the last light broadcast holds the light of the
    /// light change with `stamp` already: its light update would repeat what the client has.
    pub fn has_light(&self, pos: ChunkPos, stamp: u64) -> bool {
        self.sent_light.iter().any(|&(p, s)| p == pos && s == stamp)
    }

    /// After a light broadcast: the chunks sent until then need no record.
    pub fn clear_sent_light(&mut self) {
        self.sent_light.clear();
    }

    /// `onChunkBatchReceivedByClient`.
    pub fn batch_received(&mut self, desired_chunks_per_tick: f32) {
        self.floor
            .confirmed(hybrid_platform::time::now(), self.min_rate);
        self.unacknowledged_batches = self.unacknowledged_batches.saturating_sub(1).max(0);
        self.desired_chunks_per_tick = if desired_chunks_per_tick.is_nan() {
            MIN_CHUNKS_PER_TICK
        } else {
            desired_chunks_per_tick.clamp(MIN_CHUNKS_PER_TICK, MAX_CHUNKS_PER_TICK)
        };
        if self.unacknowledged_batches == 0 {
            self.batch_quota = 1.0;
        }
        self.max_unacknowledged_batches = MAX_UNACKNOWLEDGED_BATCHES;
    }
}

#[cfg(test)]
#[path = "chunks_tests.rs"]
mod tests;
