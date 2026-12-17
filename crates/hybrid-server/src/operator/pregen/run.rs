//! A world's part of a pregeneration, kept with its chunk requests: the chunks of the area are
//! looked up in their order ([`super::Order`]) in the world's chunk store
//! ([`StoreOp::Meta`], answered from the region index without reading the chunk), and only the chunks that are missing or not finished get a ticket. A record
//! whose status the store does not know (Anvil files keep none in their header) counts as
//! there: Vanilla saves only chunks it generated.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_chunk::slots::{
    ChunkStatus, ChunkStore, Completion, CompletionTarget, DimensionId, Priority, RecordKey,
    RecordMeta, StoreOp, StoreResult, Token,
};
use hybrid_world::chunks::{ChunkCapture, FULL_LEVEL, TicketId};

use hybrid_platform::time::{Duration, Instant};

use super::{Job, Order, finish};
use crate::global::Global;
use crate::world::ServerWorld;

/// Positions of the order one tick looks at, at most.
const SCAN_PER_TICK: usize = 4096;

/// Chunks being looked up or waiting for their ticket, at most.
const LOOKAHEAD: usize = 2048;

/// Share of the unload delay a ring of the spiral may take before the order goes on in tiles:
/// the chunks of the ring before must still be loaded when the next ring needs them.
const RING_SHARE: f64 = 0.8;

/// The ring of the spiral `next` is in while the run still measures whether the spiral goes on.
#[derive(Debug)]
struct Ring {
    /// Chunks from the center.
    k: u64,
    /// The position after its last chunk.
    end: u64,
    /// When `next` entered it.
    started: Instant,
}

impl Ring {
    /// The ring of spiral position `index`.
    fn at(index: u64) -> Ring {
        // Ring k has the positions (2k - 1)² .. (2k + 1)².
        let k = index.isqrt().div_ceil(2);
        Ring {
            k,
            end: (2 * k + 1) * (2 * k + 1),
            started: hybrid_platform::time::now(),
        }
    }
}

/// The world's chunk store and its inbox.
struct Lookups {
    store: Arc<dyn ChunkStore>,
    dimension: DimensionId,
    target: CompletionTarget,
    results: Receiver<Completion>,
}

/// A world's part of a pregeneration.
pub(crate) struct Run {
    job: Arc<Job>,
    /// The next position of the order.
    next: u64,
    order: Order,
    /// While the spiral part is open: the ring `next` is in.
    ring: Option<Ring>,
    store: Option<Lookups>,
    next_token: u64,
    /// The lookups in flight by batch: position and chunk of each op, ops unanswered.
    batches: FxHashMap<u64, (Vec<(u64, ChunkPos)>, usize)>,
    /// Lookups unanswered.
    looking: usize,
    /// Chunks to generate, waiting for a ticket: position, chunk.
    queue: VecDeque<(u64, ChunkPos)>,
    /// The chunks with a ticket: position, chunk, ticket.
    admitted: Vec<(u64, ChunkPos, TicketId)>,
}

impl std::fmt::Debug for Run {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Run")
            .field("job", &self.job)
            .field("next", &self.next)
            .field("looking", &self.looking)
            .field("queued", &self.queue.len())
            .field("admitted", &self.admitted.len())
            .finish_non_exhaustive()
    }
}

impl Run {
    pub(super) fn new(job: Arc<Job>, next: u64, order: Order, open: bool) -> Run {
        Run {
            job,
            next,
            order,
            ring: open.then(|| Ring::at(next)),
            store: None,
            next_token: 0,
            batches: FxHashMap::default(),
            looking: 0,
            queue: VecDeque::new(),
            admitted: Vec::new(),
        }
    }

    /// A chunk that exists already.
    fn skip(&self) {
        self.job.done.fetch_add(1, Ordering::Relaxed);
        self.job.skipped.fetch_add(1, Ordering::Relaxed);
    }

    /// Applies the answered lookups: chunks that exist are done, the others wait for a ticket.
    fn apply_lookups(&mut self) {
        let Some(store) = &self.store else {
            return;
        };
        let mut answers = Vec::new();
        while let Ok(completion) = store.results.try_recv() {
            if let Completion::Op {
                token,
                index,
                result,
            } = completion
            {
                answers.push((token.0, index, result));
            }
        }
        for (token, index, result) in answers {
            let Some((chunks, left)) = self.batches.get_mut(&token) else {
                continue;
            };
            let Some(&(i, pos)) = chunks.get(index) else {
                continue;
            };
            *left = left.saturating_sub(1);
            if *left == 0 {
                self.batches.remove(&token);
            }
            self.looking = self.looking.saturating_sub(1);
            let status = match &result {
                StoreResult::Meta(meta) | StoreResult::Record(meta, _) => Some(meta.status),
                _ => None,
            };
            if status
                .is_some_and(|s| s == ChunkStatus::Full as u8 || s == RecordMeta::STATUS_UNKNOWN)
            {
                self.skip();
            } else {
                self.queue.push_back((i, pos));
            }
        }
    }

    /// Looks up the next chunks of the order; chunks full in memory are done at once.
    fn look_up(&mut self, world: &ServerWorld) {
        let mut ops = Vec::new();
        let mut chunks = Vec::new();
        let mut scanned = 0;
        while self.looking + ops.len() + self.queue.len() < LOOKAHEAD
            && self.next < self.order.len()
            && scanned < SCAN_PER_TICK
        {
            self.next_ring(world.chunks().settings().unload_delay);
            let index = self.next;
            self.next += 1;
            scanned += 1;
            let Some(pos) = self.order.chunk(index) else {
                continue;
            };
            if world.chunks().is_full(pos) {
                self.skip();
                continue;
            }
            if self.store.is_none()
                && let ChunkCapture::Stored {
                    store, dimension, ..
                } = world.chunks().capture_for_reader(pos)
            {
                let (target, results) = CompletionTarget::channel();
                self.store = Some(Lookups {
                    store,
                    dimension,
                    target,
                    results,
                });
            }
            match &self.store {
                Some(store) => {
                    ops.push(StoreOp::Meta(RecordKey::chunk(store.dimension, pos)));
                    chunks.push((index, pos));
                }
                None => self.queue.push_back((index, pos)),
            }
        }
        let Some(store) = &self.store else {
            return;
        };
        if ops.is_empty() {
            return;
        }
        let token = self.next_token;
        self.next_token = self.next_token.wrapping_add(1);
        self.looking += ops.len();
        self.batches.insert(token, (chunks, ops.len()));
        store
            .store
            .submit(Token(token), ops, Priority::ReadAhead, store.target.clone());
    }

    /// At the end of a ring of the open spiral: the spiral goes on while the next ring takes,
    /// at the pace of the last one, less than [`RING_SHARE`] of the unload delay (ticks), else
    /// the order goes on in tiles around it.
    fn next_ring(&mut self, unload_delay: u64) {
        let Some(ring) = &mut self.ring else {
            return;
        };
        if self.next < ring.end {
            return;
        }
        let k = ring.k;
        #[allow(
            clippy::cast_precision_loss,
            reason = "ring numbers stay far below 2^52"
        )]
        let next_ring = ring
            .started
            .elapsed()
            .mul_f64((k + 1) as f64 / k.max(1) as f64);
        let limit = Duration::from_millis(unload_delay.saturating_mul(50)).mul_f64(RING_SHARE);
        if next_ring < limit {
            *ring = Ring::at(self.next);
            return;
        }
        let spiral = i32::try_from(k).unwrap_or(i32::MAX);
        self.order = Order::new(self.order.area, spiral);
        self.job.spiral.store(self.order.spiral, Ordering::Relaxed);
        self.ring = None;
        log::debug!(
            "Pregeneration of {}: spiral to {spiral} chunks, then tiles",
            self.job.dimension
        );
    }

    /// Gives the waiting chunks their tickets while fewer than `max_in_flight` have one.
    fn give_tickets(&mut self, world: &mut ServerWorld) {
        while self.admitted.len() < self.job.max_in_flight
            && let Some((index, pos)) = self.queue.pop_front()
        {
            if world.chunks().is_full(pos) {
                // Generated meanwhile, as a player's chunk.
                self.job.done.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            let ticket = world.chunks_mut().add_pregen_ticket(pos, FULL_LEVEL);
            self.admitted.push((index, pos, ticket));
        }
    }

    /// Every chunk of the order before this position is done.
    fn resume_at(&self) -> u64 {
        let admitted = self.admitted.iter().map(|&(i, ..)| i);
        let queued = self.queue.iter().map(|&(i, _)| i);
        let looking = self
            .batches
            .values()
            .filter_map(|(chunks, _)| chunks.first().map(|&(i, _)| i));
        admitted
            .chain(queued)
            .chain(looking)
            .min()
            .unwrap_or(self.next)
            .min(self.next)
    }

    fn finished(&self) -> bool {
        self.next >= self.order.len()
            && self.looking == 0
            && self.queue.is_empty()
            && self.admitted.is_empty()
    }
}

/// Whether the last ticks left room: their average below 80 % of the tick time.
fn ticks_have_room(global: &Global) -> bool {
    let budget_ms = 1000.0 / f64::from(global.ticking.tick_rate().tick_rate()).max(0.1);
    global
        .ticking
        .tick_times
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .window(20)
        .is_none_or(|w| w.mean < budget_ms * 0.8)
}

/// Before the world's chunk runtime ticks: ends a cancelled pregeneration, else applies the
/// answered lookups, gives the next chunks their tickets and looks up the ones after them.
pub(crate) fn admit(world: &mut ServerWorld, global: &Global) {
    let Some(mut run) = world.pregen.take() else {
        return;
    };
    let job = Arc::clone(&run.job);
    // A pregeneration keeps an empty server from pausing.
    global
        .plugin
        .plugin_chunk_work
        .store(true, Ordering::Relaxed);
    if job.cancelled.load(Ordering::Relaxed) {
        for (_, _, ticket) in run.admitted.drain(..) {
            world.chunks_mut().remove_ticket(ticket);
        }
        finish(world.frame(), job, false);
        return;
    }
    job.measure_disk(|| world.data.dir().join("region"));
    run.apply_lookups();
    if !job.paused.load(Ordering::Relaxed) && ticks_have_room(global) {
        run.give_tickets(world);
        run.look_up(world);
    } else if let Some(ring) = &mut run.ring {
        // A pause says nothing about the pace: the ring is measured again from here.
        *ring = Ring::at(run.next);
    }
    world.pregen = Some(run);
}

/// After the world's chunk runtime ticked: the chunks that became full lose their ticket; the
/// pregeneration ends when every chunk is done.
pub(crate) fn collect(world: &mut ServerWorld) {
    let Some(mut run) = world.pregen.take() else {
        return;
    };
    let job = Arc::clone(&run.job);
    let mut released = Vec::new();
    run.admitted.retain(|&(_, pos, ticket)| {
        let full = world.chunks().is_full(pos);
        if full {
            released.push(ticket);
        }
        !full
    });
    for ticket in released {
        world.chunks_mut().remove_ticket(ticket);
        job.done.fetch_add(1, Ordering::Relaxed);
    }
    job.resume_at.store(run.resume_at(), Ordering::Relaxed);
    if run.finished() {
        finish(world.frame(), job, true);
        return;
    }
    world.pregen = Some(run);
}
