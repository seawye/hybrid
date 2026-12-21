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
use hybrid_world::chunks::{AdmissionKind, ChunkCapture, FULL_LEVEL, TicketId};

use hybrid_platform::time::{Duration, Instant};

use super::{Job, Order, THROTTLE_CPU, THROTTLE_NONE, THROTTLE_PAUSED, THROTTLE_RAM, finish};
use crate::global::Global;
use crate::world::ServerWorld;

/// Positions of the order one tick looks at, at most.
const SCAN_PER_TICK: usize = 4096;

/// Chunks being looked up or waiting for their ticket, at most.
const LOOKAHEAD: usize = 2048;

/// Share of the unload delay a ring of the spiral may take before the order goes on in tiles:
/// the chunks of the ring before must still be loaded when the next ring needs them.
const RING_SHARE: f64 = 0.8;

/// How much longer than the order needs to come back to a chunk's neighbours a chunk it
/// released stays loaded ([`Chunks::set_pregen_hold`]).
///
/// [`Chunks::set_pregen_hold`]: hybrid_world::chunks::Chunks::set_pregen_hold
const HOLD_MARGIN: f64 = 2.0;

/// The pace of the run: chunks done per second, measured over a second at least.
#[derive(Debug)]
struct Pace {
    /// Chunks done when the measurement started.
    from: u64,
    since: Instant,
}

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
    /// The chunks with a ticket: their position and ticket.
    admitted: FxHashMap<ChunkPos, (u64, TicketId)>,
    /// Whether the last tick let the run give tickets ([`admit`]); between ticks it follows.
    room: bool,
    pace: Pace,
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
        let done = job.done.load(Ordering::Relaxed);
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
            admitted: FxHashMap::default(),
            room: false,
            pace: Pace {
                from: done,
                since: hybrid_platform::time::now(),
            },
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
                // The answers wake the world, so its tickets follow between ticks.
                let (target, results) = CompletionTarget::with_waker(world.chunks().inbox_waker());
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

    /// Once a second: how long the chunks the run releases stay loaded, [`HOLD_MARGIN`] times
    /// the time the order needs at its pace to come back to their neighbours: the next ring of
    /// the spiral, else the next tile. Without progress (paused, no room) the unload delay.
    fn hold(&mut self, world: &mut ServerWorld) {
        let elapsed = self.pace.since.elapsed();
        if elapsed < Duration::from_secs(1) {
            return;
        }
        // Chunks done, not `next`: that runs ahead by the lookahead first and stops at the end
        // of the order while the chunks before it are still being generated.
        let done = self.job.done.load(Ordering::Relaxed);
        let chunks = done.saturating_sub(self.pace.from);
        self.pace = Pace {
            from: done,
            since: hybrid_platform::time::now(),
        };
        let back = self
            .ring
            .as_ref()
            .map_or(super::TILE_LEN, |ring| 8 * (ring.k + 1));
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "positions stay far below 2^52, the cast saturates"
        )]
        let ticks = (chunks > 0).then(|| {
            let seconds = elapsed.as_secs_f64() * back as f64 / chunks as f64;
            (seconds * HOLD_MARGIN * 20.0).ceil() as u64
        });
        world.chunks_mut().set_pregen_hold(ticks);
    }

    /// Gives the waiting chunks their tickets while fewer than `max_in_flight` have one;
    /// whether it gave any.
    fn give_tickets(&mut self, world: &mut ServerWorld) -> bool {
        let mut gave = false;
        while self.admitted.len() < self.job.max_in_flight
            && let Some((index, pos)) = self.queue.pop_front()
        {
            if world.chunks().is_full(pos) {
                // Generated meanwhile, as a player's chunk.
                self.job.done.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            if !world
                .chunks_mut()
                .admission_mut()
                .try_acquire(pos, AdmissionKind::Pregen)
            {
                self.queue.push_front((index, pos));
                break;
            }
            let ticket = world.chunks_mut().add_pregen_ticket(pos, FULL_LEVEL);
            self.admitted.insert(pos, (index, ticket));
            gave = true;
        }
        gave
    }

    /// Whether `pos` is a chunk of the run with a ticket.
    pub(crate) fn wants(&self, pos: ChunkPos) -> bool {
        self.admitted.contains_key(&pos)
    }

    /// Takes the tickets of those of `chunks` that are full now.
    fn release(&mut self, world: &mut ServerWorld, chunks: &[ChunkPos]) -> bool {
        let mut released = false;
        for &pos in chunks {
            if world.chunks().is_full(pos)
                && let Some((_, ticket)) = self.admitted.remove(&pos)
            {
                world.chunks_mut().remove_ticket(ticket);
                world
                    .chunks_mut()
                    .admission_mut()
                    .release(pos, AdmissionKind::Pregen);
                self.job.done.fetch_add(1, Ordering::Relaxed);
                released = true;
            }
        }
        released
    }

    /// Gives up the chunks with a ticket that cannot become full: they or a chunk they need
    /// were refused on load (an unreadable or inconsistent record, logged with the chunk). They
    /// are left as they are on disk and count as done, so the run goes on instead of waiting
    /// for them forever.
    fn give_up_refused(&mut self, world: &mut ServerWorld) {
        let refused: Vec<ChunkPos> = self
            .admitted
            .keys()
            .copied()
            .filter(|&pos| !world.chunks().is_full(pos) && world.chunks().blocked_by_refusal(pos))
            .collect();
        let Some(&first) = refused.first() else {
            return;
        };
        for &pos in &refused {
            if let Some((_, ticket)) = self.admitted.remove(&pos) {
                world.chunks_mut().remove_ticket(ticket);
                world
                    .chunks_mut()
                    .admission_mut()
                    .release(pos, AdmissionKind::Pregen);
            }
        }
        let count = refused.len() as u64;
        self.job.done.fetch_add(count, Ordering::Relaxed);
        self.job.failed.fetch_add(count, Ordering::Relaxed);
        log::warn!(
            "Pregeneration of {}: {count} chunks (first {}, {}) skipped, they or a chunk they \
             need could not be loaded (see the error above); they stay as they are",
            self.job.dimension,
            first.x,
            first.z
        );
    }

    /// Every chunk of the order before this position is done.
    fn resume_at(&self) -> u64 {
        let admitted = self.admitted.values().map(|&(i, _)| i);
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

/// Minimum free RAM (MiB) required before pregeneration admits new chunks.
/// Controlled by `HYBRID_PREGEN_MIN_FREE_MIB` (default 256; 0 disables RAM throttling).
fn min_free_mib() -> u64 {
    hybrid_platform::env::var("HYBRID_PREGEN_MIN_FREE_MIB")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(256)
}

fn memory_has_room() -> bool {
    let floor_mib = min_free_mib();
    if floor_mib == 0 {
        return true;
    }
    let floor_bytes = floor_mib.saturating_mul(1024 * 1024);
    let free = if let (Some((limit, _)), Some(held)) = (
        hybrid_platform::limits::memory_limit(),
        hybrid_platform::limits::limited_memory(),
    ) {
        Some(limit.saturating_sub(held.own))
    } else {
        hybrid_platform::limits::available_memory()
    };
    free.is_none_or(|bytes| bytes >= floor_bytes)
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
        for (pos, (_, ticket)) in run.admitted.drain() {
            world.chunks_mut().remove_ticket(ticket);
            world
                .chunks_mut()
                .admission_mut()
                .release(pos, AdmissionKind::Pregen);
        }
        job.in_flight.store(0, Ordering::Relaxed);
        job.queued.store(0, Ordering::Relaxed);
        world.chunks_mut().set_pregen_hold(None);
        finish(world.frame(), job, false);
        return;
    }
    job.measure_disk(|| world.data.dir().join("region"));
    run.apply_lookups();
    let mem_ok = memory_has_room();
    world.chunks_mut().admission_mut().set_memory_pressured(!mem_ok);
    let throttle = if job.paused.load(Ordering::Relaxed) {
        THROTTLE_PAUSED
    } else if !ticks_have_room(global) {
        THROTTLE_CPU
    } else if !mem_ok {
        THROTTLE_RAM
    } else {
        THROTTLE_NONE
    };
    job.throttle.store(throttle, Ordering::Relaxed);
    run.room = throttle == THROTTLE_NONE;
    run.hold(world);
    if run.room {
        run.give_tickets(world);
        run.look_up(world);
    } else if let Some(ring) = &mut run.ring {
        // A pause says nothing about the pace: the ring is measured again from here.
        *ring = Ring::at(run.next);
    }
    job.in_flight.store(run.admitted.len(), Ordering::Relaxed);
    job.queued.store(run.queue.len(), Ordering::Relaxed);
    world.pregen = Some(run);
}

/// After the world's chunk runtime ticked: the chunks that became full lose their ticket; the
/// pregeneration ends when every chunk is done.
pub(crate) fn collect(world: &mut ServerWorld) {
    let Some(mut run) = world.pregen.take() else {
        return;
    };
    let job = Arc::clone(&run.job);
    let full: Vec<ChunkPos> = run
        .admitted
        .keys()
        .copied()
        .filter(|&pos| world.chunks().is_full(pos))
        .collect();
    run.release(world, &full);
    run.give_up_refused(world);
    end_or_keep(world, run, &job);
}

/// Between ticks, after the world's chunk runtime applied finished jobs: the chunks of
/// `promoted` that went live lose their ticket, the answered lookups are applied and, while
/// the last tick left room, the next chunks get their tickets at once instead of with the next
/// tick, so the workers do not wait for it. Whether tickets changed (the caller applies them).
pub(crate) fn between_ticks(world: &mut ServerWorld, promoted: &[ChunkPos]) -> bool {
    let Some(mut run) = world.pregen.take() else {
        return false;
    };
    let job = Arc::clone(&run.job);
    if job.cancelled.load(Ordering::Relaxed) {
        // The next tick ends it.
        world.pregen = Some(run);
        return false;
    }
    let mut changed = run.release(world, promoted);
    run.apply_lookups();
    if run.room && !job.paused.load(Ordering::Relaxed) {
        changed |= run.give_tickets(world);
        run.look_up(world);
    }
    job.in_flight.store(run.admitted.len(), Ordering::Relaxed);
    job.queued.store(run.queue.len(), Ordering::Relaxed);
    end_or_keep(world, run, &job);
    changed
}

/// Ends the pregeneration when every chunk is done, else keeps the run.
fn end_or_keep(world: &mut ServerWorld, run: Box<Run>, job: &Arc<Job>) {
    job.resume_at.store(run.resume_at(), Ordering::Relaxed);
    if run.finished() {
        world.chunks_mut().set_pregen_hold(None);
        finish(world.frame(), Arc::clone(job), true);
        return;
    }
    world.pregen = Some(run);
}
