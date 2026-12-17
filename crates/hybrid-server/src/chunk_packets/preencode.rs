//! Chunk packets encoded ahead on the workers: after the chunk phase of a tick, the packets
//! of the chunks that just became ready and that a player waits for are encoded on the compute
//! pool while the tick goes on; the tick's chunk sending takes those still valid into the
//! cache before the players choose ([`Preencoder::finish`]), and encodes the rest itself as
//! before. Only where the work runs changes: every packet a player gets is byte for byte the
//! one the sending would have encoded itself.
//!
//! A job encodes a snapshot (the chunk's `Arc`, the live block entities' update tags and the
//! light stamp, taken on the world thread). Its packet is taken only if the chunk is still
//! that version ([`Arc::ptr_eq`]: any write to blocks, light, heightmaps or stored block
//! entities copies the chunk while the snapshot holds it), its light stamp and the live block
//! entities' tags are the same and no invalidation dropped it meanwhile. Results that come
//! too late are dropped on the worker; the sending never waits for one.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use hybrid_base::ChunkPos;
use hybrid_base::hash::{FxHashMap, FxHashSet};
use hybrid_chunk::ProtoChunk;
use hybrid_game::player::PlayerChunks;
use hybrid_protocol::SharedPacket;

use super::{BlockEntityTag, Encoder, add_stored_tags, encode_packet};
use crate::compute::Compute;

/// Most chunks one round encodes ahead.
const MAX_PER_ROUND: usize = 256;

/// Chunks per job of a round.
const PER_JOB: usize = 16;

/// Most bytes of encoded-ahead packets in the cache that no player asked for yet; beyond it,
/// nothing more is encoded ahead until they are asked for or dropped.
const MAX_UNASKED_BYTES: usize = 4 * 1024 * 1024;

/// The pool priority of the jobs: the first that a free worker takes. The work is not extra:
/// the tick's chunk sending would do it itself on the tick threads, and a packet is only worth
/// encoding ahead if it is done before that.
const PRIORITY: u32 = 0;

/// See the module documentation.
#[derive(Debug, Default)]
pub(super) struct Preencoder {
    /// The running round, until the next chunk sending.
    round: Option<Round>,
    /// Chunks the running round encodes; an invalidation removes them.
    pending: FxHashSet<ChunkPos>,
    /// Encoded-ahead packets in the cache no player asked for yet: their size and the sweep
    /// they came in.
    unasked: FxHashMap<ChunkPos, (usize, u32)>,
    /// The sum of the sizes in `unasked`.
    unasked_bytes: usize,
    /// Sweeps so far ([`Preencoder::sweep`]).
    sweeps: u32,
}

#[derive(Debug)]
struct Round {
    results: mpsc::Receiver<Done>,
    stop: Arc<AtomicBool>,
}

/// What a job takes from the world thread for one chunk.
struct Snapshot {
    pos: ChunkPos,
    chunk: Arc<ProtoChunk>,
    stamp: u64,
    live: Vec<BlockEntityTag>,
}

/// A job's packet with the snapshot it was encoded from.
struct Done {
    snapshot: Snapshot,
    packet: Arc<SharedPacket>,
}

impl Preencoder {
    /// Starts a round for the chunks that may have become ready since the last chunk sending
    /// (`ready`, unsorted, with duplicates), are ready, not cached and pending for a player.
    pub(super) fn start<'p>(
        &mut self,
        ready: &[ChunkPos],
        players: impl Iterator<Item = &'p PlayerChunks>,
        encoder: Encoder<'_>,
        cache: &FxHashMap<ChunkPos, Arc<SharedPacket>>,
        compute: &Compute,
    ) {
        if self.round.is_some() || ready.is_empty() || self.unasked_bytes >= MAX_UNASKED_BYTES {
            return;
        }
        let mut sorted = ready.to_vec();
        sorted.sort_unstable_by_key(|p| (p.x, p.z));
        sorted.dedup();
        let mut wanted = Vec::new();
        let mut seen = FxHashSet::default();
        for player in players {
            player.for_each_pending_in(&sorted, |pos| {
                if seen.insert(pos) {
                    wanted.push(pos);
                }
            });
            if wanted.len() >= 2 * MAX_PER_ROUND {
                break;
            }
        }
        wanted.retain(|pos| !cache.contains_key(pos) && encoder.is_ready(*pos));
        wanted.truncate(MAX_PER_ROUND);
        if wanted.is_empty() {
            return;
        }
        let mut snapshots = Vec::with_capacity(wanted.len());
        for pos in wanted {
            let Some(chunk) = encoder.chunks.chunk(pos) else {
                continue;
            };
            self.pending.insert(pos);
            snapshots.push(Snapshot {
                pos,
                chunk: Arc::clone(chunk),
                stamp: encoder.chunks.light_stamp(pos),
                live: encoder.live_tags(pos),
            });
        }
        let (tx, results) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let trim = encoder.trim_block_entities;
        while !snapshots.is_empty() {
            let rest = snapshots.split_off(snapshots.len().saturating_sub(PER_JOB));
            let (tx, stop) = (tx.clone(), Arc::clone(&stop));
            compute.spawn_background(PRIORITY, move || run(rest, trim, &stop, &tx));
        }
        self.round = Some(Round { results, stop });
    }

    /// Ends the running round: takes the packets done so far that are still valid into
    /// `cache` (with their light stamp into `stamps`); the others are dropped.
    pub(super) fn finish(
        &mut self,
        encoder: Encoder<'_>,
        cache: &mut FxHashMap<ChunkPos, Arc<SharedPacket>>,
        stamps: &mut FxHashMap<ChunkPos, u64>,
        compute: &Compute,
    ) {
        let Some(round) = self.round.take() else {
            return;
        };
        round.stop.store(true, Ordering::Relaxed);
        let mut stale = Vec::new();
        while let Ok(done) = round.results.try_recv() {
            let snapshot = &done.snapshot;
            let pos = snapshot.pos;
            if self.pending.remove(&pos)
                && !cache.contains_key(&pos)
                && is_current(encoder, snapshot)
            {
                if snapshot.stamp != 0 {
                    stamps.insert(pos, snapshot.stamp);
                }
                let bytes = done.packet.heap_bytes();
                self.unasked_bytes += bytes;
                self.unasked.insert(pos, (bytes, self.sweeps));
                cache.insert(pos, done.packet);
            } else if Arc::strong_count(&snapshot.chunk) == 1 {
                // The world let this version go: it is freed on a worker.
                stale.push(done);
            }
        }
        self.pending.clear();
        if !stale.is_empty() {
            compute.spawn_background(PRIORITY, move || drop(stale));
        }
    }

    /// A player asks for the cached packet of `pos`: whether it is an encoded-ahead one asked
    /// for the first time (its request counts as the one that encoded it).
    pub(super) fn asked(&mut self, pos: ChunkPos) -> bool {
        if self.unasked.is_empty() {
            return false;
        }
        match self.unasked.remove(&pos) {
            Some((bytes, _)) => {
                self.unasked_bytes -= bytes;
                true
            }
            None => false,
        }
    }

    /// The packet of `pos` left the cache or must not enter it: its chunk changed.
    pub(super) fn drop_chunk(&mut self, pos: ChunkPos) {
        if !self.pending.is_empty() {
            self.pending.remove(&pos);
        }
        if let Some((bytes, _)) = self.unasked.remove(&pos) {
            self.unasked_bytes -= bytes;
        }
    }

    /// Forgets the packets no longer in `cache`.
    pub(super) fn retain_cached(&mut self, cache: &FxHashMap<ChunkPos, Arc<SharedPacket>>) {
        if !self.unasked.is_empty() {
            let bytes = &mut self.unasked_bytes;
            self.unasked.retain(|pos, (b, _)| {
                let keep = cache.contains_key(pos);
                if !keep {
                    *bytes -= *b;
                }
                keep
            });
        }
    }

    /// The cache's periodic sweep: encoded-ahead packets no player asked for since the last
    /// sweep leave `cache`.
    pub(super) fn sweep(&mut self, cache: &mut FxHashMap<ChunkPos, Arc<SharedPacket>>) {
        let current = self.sweeps;
        let bytes = &mut self.unasked_bytes;
        self.unasked.retain(|pos, (b, sweep)| {
            if *sweep == current {
                return true;
            }
            cache.remove(pos);
            *bytes -= *b;
            false
        });
        self.sweeps = self.sweeps.wrapping_add(1);
    }

    /// Tests: waits until the running round's jobs are done; their packets, as they will be
    /// offered to [`Preencoder::finish`].
    #[cfg(test)]
    pub(super) fn wait(&mut self) -> Vec<(ChunkPos, Arc<SharedPacket>)> {
        let mut packets = Vec::new();
        if let Some(round) = &mut self.round {
            let (tx, results) = mpsc::channel();
            while let Ok(done) = round.results.recv() {
                packets.push((done.snapshot.pos, Arc::clone(&done.packet)));
                let _ = tx.send(done);
            }
            round.results = results;
        }
        packets
    }

    /// Stops the running round and forgets everything.
    pub(super) fn clear(&mut self) {
        if let Some(round) = self.round.take() {
            round.stop.store(true, Ordering::Relaxed);
        }
        self.pending = FxHashSet::default();
        self.unasked = FxHashMap::default();
        self.unasked_bytes = 0;
    }
}

/// Whether the packet encoded from `snapshot` is the one the world's chunk gives now.
fn is_current(encoder: Encoder<'_>, snapshot: &Snapshot) -> bool {
    let pos = snapshot.pos;
    encoder
        .chunks
        .chunk(pos)
        .is_some_and(|chunk| Arc::ptr_eq(chunk, &snapshot.chunk))
        && encoder.chunks.light_stamp(pos) == snapshot.stamp
        && ((snapshot.live.is_empty() && encoder.block_entities.in_chunk(pos).next().is_none())
            || encoder.live_tags(pos) == snapshot.live)
}

/// A job: encodes `snapshots` until the round stops.
fn run(snapshots: Vec<Snapshot>, trim: bool, stop: &AtomicBool, tx: &mpsc::Sender<Done>) {
    for snapshot in snapshots {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let mut tags = snapshot.live.clone();
        add_stored_tags(&mut tags, &snapshot.chunk);
        let chunk = &snapshot.chunk.chunk;
        let packet = encode_packet(snapshot.pos, chunk, chunk.sections(), &mut tags, trim);
        if tx.send(Done { snapshot, packet }).is_err() {
            return;
        }
    }
}
