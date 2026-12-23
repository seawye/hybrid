//! Read tracking and synchronous loads.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// Who waits for a synchronous load ([`load_now`]): the chunks alone, or the level around them,
/// which lends itself to the chunk jobs' plugin code while it waits.
pub trait LoadWait {
    /// The chunks that load.
    fn chunks(&mut self) -> &mut Chunks;

    /// Runs `run`, a turn of the wait that may run chunk jobs on this thread and serve the
    /// threads that run them. `run` does not use the chunks: they are the waiter's meanwhile,
    /// without their system (another synchronous load would be refused).
    fn lend(&mut self, run: &mut dyn FnMut()) {
        run();
    }
}

impl LoadWait for Chunks {
    fn chunks(&mut self) -> &mut Chunks {
        self
    }
}

/// [`Chunks::load_now`] for `waiter`, which lends itself while it waits.
pub fn load_now(waiter: &mut impl LoadWait, pos: ChunkPos) -> bool {
    let chunks = waiter.chunks();
    if chunks.read_loaded(pos) {
        return false;
    }
    if chunks.loading {
        log::debug!(
            "Chunk {}, {} in {} is not loaded: its world waits for another chunk",
            pos.x,
            pos.z,
            chunks.info.dimension
        );
        return false;
    }
    let started = hybrid_platform::time::now();
    load_blocking(waiter, pos);
    let waited = started.elapsed();
    let chunks = waiter.chunks();
    chunks.sync_loads.count += 1;
    chunks.sync_loads.waited += waited;
    log::debug!(
        "Synchronous load of chunk {}, {} in {} blocked the tick for {:.1} ms",
        pos.x,
        pos.z,
        chunks.info.dimension,
        waited.as_secs_f64() * 1000.0
    );
    true
}

impl Chunks {
    /// Whether a chunk is accessible as a full chunk (ticket level up to full).
    #[inline]
    pub(super) fn is_full_at(&self, pos: ChunkPos) -> bool {
        self.holders
            .get(&pos)
            .is_some_and(|h| h.level <= FULL_LEVEL && !h.unpromoted)
    }

    /// A read of an accessible chunk on the world thread (`ServerChunkCache.getChunk`): it
    /// keeps the chunk's `unknown` ticket for the next purge. Free once every ticket was read.
    #[inline]
    pub(super) fn note_read(&self, pos: ChunkPos) {
        if !self.reads_are_pure() {
            self.mark_read(pos);
        }
    }

    /// [`Self::note_read`] while a ticket was not read yet. Out of line: block reads are hot
    /// and almost never get here. Any thread may call it; the result does not depend on the
    /// order.
    #[cold]
    #[inline(never)]
    pub(super) fn mark_read(&self, pos: ChunkPos) {
        if let Some((_, read)) = self.unknown.get(&pos)
            && !read.load(Ordering::Relaxed)
            && !read.swap(true, Ordering::Relaxed)
        {
            self.unread.fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// Whether reads through `&self` have no side effects right now: every `unknown` ticket of
    /// a synchronous load was read since the last purge (or none exists), so another read
    /// changes nothing. Code that skips reads it knows the answer of (memos, palette checks)
    /// only does so then. Reads that merely run on other threads or in another order need no
    /// check: they keep the tickets exactly like the serial reads ([`Chunks::unknown`]).
    #[inline]
    pub fn reads_are_pure(&self) -> bool {
        // The plain check first: block reads without tickets stay as cheap as before (#427).
        self.unknown.is_empty() || self.unread.load(Ordering::Relaxed) == 0
    }

    /// What [`Chunks::block`] at every one of `positions` does besides reading: it keeps the
    /// `unknown` tickets of their chunks (nothing while reads are pure). With `accessible_only`
    /// only the positions in accessible chunks count, like reads behind an `isLoaded` check. A
    /// caller that knows what the blocks are (from section palettes) skips the reads and keeps
    /// their effects (#422).
    pub fn note_reads(&self, positions: impl IntoIterator<Item = BlockPos>, accessible_only: bool) {
        let pure = self.reads_are_pure();
        let mut last = None;
        for pos in positions {
            let chunk = pos.chunk();
            if last == Some(chunk) {
                continue;
            }
            last = Some(chunk);
            if pure {
                self.holders.stamp_chunk(chunk, accessible_only);
                continue;
            }
            if accessible_only && !self.is_accessible(chunk) {
                continue;
            }
            if let Some(holder) = self.holders.get(&chunk)
                && holder.level <= FULL_LEVEL
            {
                self.holders.stamp(holder);
                self.mark_read(chunk);
            }
        }
    }

    /// [`Chunks::note_reads`] of every position in the box from `min` to `max` (inclusive):
    /// one check per chunk instead of one per position.
    pub fn note_box_reads(&self, min: BlockPos, max: BlockPos, accessible_only: bool) {
        if min.x > max.x || min.y > max.y || min.z > max.z {
            return;
        }
        let pure = self.reads_are_pure();
        for cx in min.x >> 4..=max.x >> 4 {
            for cz in min.z >> 4..=max.z >> 4 {
                let chunk = ChunkPos::new(cx, cz);
                if pure {
                    self.holders.stamp_chunk(chunk, accessible_only);
                    continue;
                }
                if accessible_only && !self.is_accessible(chunk) {
                    continue;
                }
                if let Some(holder) = self.holders.get(&chunk)
                    && holder.level <= FULL_LEVEL
                {
                    self.holders.stamp(holder);
                    self.mark_read(chunk);
                }
            }
        }
    }

    /// Whether a chunk is accessible as a full chunk, without touching a ticket.
    pub fn is_full(&self, pos: ChunkPos) -> bool {
        self.is_full_at(pos)
    }

    /// Whether this chunk or a dependency it needs to become full is currently
    /// refused on load. A previous refusal of an unloaded holder does not count.
    #[inline]
    pub fn blocked_by_refusal(&self, pos: ChunkPos) -> bool {
        self.system
            .as_ref()
            .is_some_and(|s| s.blocked_by_refusal(pos))
    }

    /// `ServerChunkCache.getChunkNow(x, z) != null`: whether the chunk is accessible. It
    /// touches no ticket; that it puts the chunk into Vanilla's chunk cache is not modelled
    /// ([`Chunks::unknown`]).
    pub fn chunk_now(&self, pos: ChunkPos) -> bool {
        self.is_full_at(pos)
    }

    /// `ServerChunkCache.getChunk(x, z, FULL, true)` on the world thread, as `getBlockState`
    /// and `setBlock` call it: a chunk that is not accessible gets an `unknown` ticket at
    /// level 33 (timeout 1 tick, [`Chunks::purge_stale_tickets`]) and is loaded or generated
    /// while the world thread waits (`managedBlock`). Returns whether it had to wait; the
    /// chunks that became live are in [`Chunks::take_promoted`].
    ///
    /// Every load that has to wait blocks the tick; it is counted in
    /// [`Chunks::sync_loads`] (see `docs/architecture/world-access.md` for where it is
    /// allowed).
    #[inline]
    pub fn load_now(&mut self, pos: ChunkPos) -> bool {
        !self.read_loaded(pos) && load_now(self, pos)
    }

    /// The part of [`Chunks::load_now`] that does not wait: reads `pos` when it is accessible.
    #[inline]
    pub fn read_loaded(&self, pos: ChunkPos) -> bool {
        if let Some(holder) = self.holders.get(&pos)
            && holder.level <= FULL_LEVEL
        {
            self.holders.stamp(holder);
            self.note_read(pos);
            return true;
        }
        false
    }

    /// Loads a batch of chunks in bounded parallel waves (`max_in_flight` per wave) so the
    /// asynchronous chunk runtime can read/generate them concurrently instead of blocking the
    /// world thread one chunk at a time. Deduplicates coordinates in O(n) and finishes each wave
    /// even if an individual chunk is refused (partial failure) without stalling until timeout.
    /// Returns how many chunks became accessible as full chunks.
    pub fn load_batch_now(&mut self, positions: &[ChunkPos], max_in_flight: usize) -> usize {
        let mut seen = FxHashSet::default();
        let mut missing = Vec::new();
        for &pos in positions {
            if !seen.insert(pos) {
                continue;
            }
            if let Some(holder) = self.holders.get(&pos)
                && holder.level <= FULL_LEVEL
            {
                self.holders.stamp(holder);
                self.note_read(pos);
            } else {
                missing.push(pos);
            }
        }
        if missing.is_empty() {
            return 0;
        }
        let wave_size = max_in_flight.max(1);
        let mut loaded_total = 0usize;
        for wave in missing.chunks(wave_size) {
            let started = hybrid_platform::time::now();
            for &pos in wave {
                if self.unknown.contains_key(&pos) {
                    self.mark_read(pos);
                } else {
                    let id = self.insert_ticket(pos, FULL_LEVEL, TicketShape::Square);
                    self.unknown.insert(pos, (id, AtomicBool::new(true)));
                }
            }
            // Running has taken the system out of `self`; only its live dependency
            // graph can tell us whether the rest of this wave is refused.
            let finished = self.run_blocking(true, |c, system| {
                wave.iter()
                    .all(|&p| c.is_full_at(p) || system.blocked_by_refusal(p))
            });
            let loaded = wave.iter().filter(|&&p| self.is_full_at(p)).count();
            loaded_total += loaded;
            if !finished || loaded < wave.len() {
                log::error!(
                    "Loaded {loaded}/{} chunk(s) in synchronous batch in {} (finished={finished})",
                    wave.len(),
                    self.info.dimension
                );
            }
            let waited = started.elapsed();
            self.sync_loads.count += loaded as u64;
            self.sync_loads.waited += waited;
            log::debug!(
                "Synchronous batch load of {loaded}/{} chunk(s) in {} (first {:?}) blocked the tick for {:.1} ms",
                wave.len(),
                self.info.dimension,
                wave.first(),
                waited.as_secs_f64() * 1000.0
            );
        }
        loaded_total
    }

    /// The synchronous loads that blocked the tick since the world started.
    pub fn sync_loads(&self) -> SyncLoads {
        self.sync_loads
    }

    /// The light updates after block changes since the world started.
    pub fn relights(&self) -> Relights {
        self.system
            .as_ref()
            .map_or_else(Relights::default, |s| s.relights())
    }

    /// The chunk work done for nothing since the world started.
    pub fn waste(&self) -> ChunkWaste {
        let mut waste = self.waste;
        if let Some(system) = self.system.as_ref() {
            waste.add(system.waste());
        }
        waste
    }

    /// Whether this world is prepared on its own thread while the others tick (a world created
    /// at runtime searching its spawn): its waits for loads no longer tell the executor that a
    /// tick waits, so on scarce CPUs its jobs keep running between ticks only.
    pub fn set_off_tick(&mut self, off_tick: bool) {
        self.off_tick = off_tick;
    }

    /// Whether synchronous loads from now on count as in the coming or current tick before its
    /// entity manager ran ([`VisibilityChange::in_tick`]): set at the end of the world tick
    /// ([`Chunks::end_tick`]; the server's tasks between ticks belong to the next tick, whose
    /// end the entity deserialization waits for), cleared when the entity manager ran. Loads
    /// after the entity manager in the same tick are added by the next tick's.
    pub fn set_sync_loads_in_tick(&mut self, in_tick: bool) {
        self.sync_loads_in_tick = in_tick;
    }

    /// [`run_blocking`] of the chunks alone.
    pub(super) fn run_blocking(
        &mut self,
        get_chunk: bool,
        done: impl Fn(&Self, &system::ChunkSystem) -> bool,
    ) -> bool {
        run_blocking(self, get_chunk, done)
    }
}

#[cold]
fn load_blocking(waiter: &mut impl LoadWait, pos: ChunkPos) {
    let chunks = waiter.chunks();
    // A new ticket counts as read (its ticks left start at 1).
    if chunks.unknown.contains_key(&pos) {
        chunks.mark_read(pos);
    } else {
        let id = chunks.insert_ticket(pos, FULL_LEVEL, TicketShape::Square);
        chunks.unknown.insert(pos, (id, AtomicBool::new(true)));
    }
    let finished = run_blocking(waiter, true, |c, system| {
        c.is_full_at(pos) || system.blocked_by_refusal(pos)
    });
    if !finished || !waiter.chunks().is_full_at(pos) {
        log::error!(
            "Couldn't load chunk {}, {} in {} synchronously",
            pos.x,
            pos.z,
            waiter.chunks().info.dimension
        );
    }
}

/// Runs the chunk runtime on this thread until `done` (false if nothing can make progress
/// any more), then applies the visibility changes. `get_chunk`: Vanilla's synchronous
/// `getChunk` on the server thread, whose changes count as in the tick while
/// [`Chunks::set_sync_loads_in_tick`] says so ([`VisibilityChange::in_tick`]).
#[cold]
fn run_blocking<W: LoadWait>(
    waiter: &mut W,
    get_chunk: bool,
    done: impl Fn(&Chunks, &system::ChunkSystem) -> bool,
) -> bool {
    let done = Running::start(waiter).is_some_and(|mut running| running.block_on(done));
    let chunks = waiter.chunks();
    chunks.check_visibility(get_chunk && chunks.sync_loads_in_tick && !chunks.off_tick);
    done
}

/// A synchronous load while it runs: the chunk system is out of its chunks and the executor
/// knows that this thread waits. Both end with it, also by a panic.
struct Running<'a, W: LoadWait> {
    waiter: &'a mut W,
    system: Option<Box<system::ChunkSystem>>,
    /// The executor that was told ([`Executor::blocked`]); none for a world prepared beside the
    /// ticks ([`Chunks::set_off_tick`]).
    told: Option<Arc<dyn Executor>>,
}

impl<'a, W: LoadWait> Running<'a, W> {
    /// `None` only if the system runs already.
    fn start(waiter: &'a mut W) -> Option<Self> {
        let chunks = waiter.chunks();
        let system = chunks.system.take()?;
        chunks.loading = true;
        let told = (!chunks.off_tick).then(|| Arc::clone(&chunks.slots.executor));
        if let Some(executor) = &told {
            executor.blocked(true);
        }
        Some(Running {
            waiter,
            system: Some(system),
            told,
        })
    }

    /// The loop of [`run_blocking`].
    fn block_on(&mut self, done: impl Fn(&Chunks, &system::ChunkSystem) -> bool) -> bool {
        let Running {
            waiter,
            system: Some(system),
            told,
        } = self
        else {
            return false;
        };
        // What waits for the next tick is wanted now.
        system.release_waiting(waiter.chunks());
        let mut last_progress = hybrid_platform::time::now();
        let mut waiting = None;
        loop {
            let chunks = waiter.chunks();
            let mut progress = chunks.drain_done(system);
            chunks.apply_level_changes(system);
            if done(chunks, system) {
                return true;
            }
            progress |= system.dispatch(chunks);
            // A blocked check may add a generation ticket: its level changes come first.
            if progress || !chunks.level_changes.is_empty() {
                last_progress = hybrid_platform::time::now();
                continue;
            }
            if !system.may_progress() {
                return false;
            }
            // An owner's wait: it declines the generators it waits for what it cannot lend
            // them (H).
            let waiting = waiting.get_or_insert_with(|| {
                hybrid_handover::PollingWait::for_jobs(
                    hybrid_handover::Wait::ChunkLoad,
                    super::jobs_key(&chunks.slots),
                )
            });
            // The tick waits anyway: it runs a queued job itself rather than waiting for a
            // worker (lower priority, maybe without a core on a busy machine).
            let mut helped = false;
            waiter.lend(&mut || {
                helped = told.as_ref().is_some_and(|executor| executor.help());
                if !helped {
                    waiting.serve();
                }
            });
            if helped {
                last_progress = hybrid_platform::time::now();
                continue;
            }
            let chunks = waiter.chunks();
            // A job that never reports back (lost, or held by a thread that waits for this
            // one) must not hang the thread until the watchdog ends the server.
            if last_progress.elapsed() > chunks.stall_limit {
                log::error!(
                    "A synchronous chunk load in {} made no progress for {} s ({} chunk jobs \
                     in flight, none of them finished or queued to run here); it gives up",
                    chunks.info.dimension,
                    chunks.stall_limit.as_secs(),
                    system.in_flight
                );
                return false;
            }
            match chunks
                .done_rx
                .get_mut()
                .unwrap_or_else(PoisonError::into_inner)
                .recv_timeout(Duration::from_millis(1))
            {
                Ok(job) => {
                    chunks.apply_done(job, system);
                    last_progress = hybrid_platform::time::now();
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return false,
            }
        }
    }
}

impl<W: LoadWait> Drop for Running<'_, W> {
    fn drop(&mut self) {
        if let Some(executor) = &self.told {
            executor.blocked(false);
        }
        let chunks = self.waiter.chunks();
        chunks.system = self.system.take();
        chunks.loading = false;
    }
}
