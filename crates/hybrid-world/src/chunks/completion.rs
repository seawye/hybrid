//! Applying finished jobs and store results: the world's (saves, cold packing) here, the
//! chunk system's through it.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

impl Chunks {
    /// Applies the finished jobs and store results that arrived, the system's through it.
    pub(super) fn drain_done(&mut self, system: &mut system::ChunkSystem) -> bool {
        let mut any = false;
        while let Ok(done) = self
            .done_rx
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .try_recv()
        {
            any = true;
            self.apply_done(done, system);
        }
        while let Ok(completion) = self
            .inbox
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .try_recv()
        {
            any = true;
            self.apply_completion(completion, system);
        }
        any
    }

    /// Installs a result of the store: a load's goes to the system.
    pub(super) fn apply_completion(
        &mut self,
        completion: Completion,
        system: &mut system::ChunkSystem,
    ) {
        match completion {
            Completion::Op {
                token,
                index,
                result,
            } => {
                if system.owns(token) {
                    system.apply_load_result(token, index, result, self);
                } else if let StoreResult::Failed(e) = result {
                    // A save: the store keeps the record and retries it; the storage
                    // health logs the failure once for all of them.
                    log::debug!("Couldn't save a chunk in {}: {e}", self.info.dimension);
                }
            }
            Completion::Commit { round, result } => self.save.committed(round, result),
        }
    }

    /// Applies a finished job: the system's through it.
    pub(super) fn apply_done(&mut self, done: Done, system: &mut system::ChunkSystem) {
        match done {
            Done::System(done) => system.apply_done(done, self),
            Done::Encoded {
                round,
                chunks,
                errors,
                failed,
            } => {
                self.save.encoded(round, chunks, errors, &mut self.dead);
                self.keep_failed(failed, system);
            }
            Done::Packed { chunk, packing } => self.apply_packed(chunk, packing),
        }
    }

    // --- Cold chunks (#298) --------------------------------------------------------------

    /// Whether a chunk is cold: full and accessible, but neither its holder nor its simulation
    /// level lets it tick (the border rings, everything outside the simulation distance). In
    /// the circle shape ([`PlayerArea::Circle`]) also a full chunk that is no longer
    /// accessible but stays loaded (the lit ring around the view, and the chunks the
    /// generation of a chunk nearby keeps): where a moving circle meets the chunks entering
    /// it, the chunks leaving it stay that way until those are generated.
    pub(super) fn is_cold(&self, pos: ChunkPos, holder: &Holder) -> bool {
        if holder.level > FULL_LEVEL {
            return holder.level <= MAX_LEVEL
                && matches!(self.settings.player_area, PlayerArea::Circle { .. });
        }
        holder.level > BLOCK_TICKING_LEVEL || self.simulation.level(pos) > BLOCK_TICKING_LEVEL
    }

    /// The chunks whose simulation level stopped letting them tick since the last tick.
    pub(super) fn note_cooled(&mut self) {
        if self.settings.cold_chunks.is_none() {
            return;
        }
        let mut cooled = Vec::new();
        self.simulation.take_cooled(&mut cooled);
        for pos in cooled {
            self.note_cold(pos);
        }
    }

    /// A chunk may have become cold, or was unpacked: it is packed once it stayed cold for
    /// `cold-after` ticks.
    pub(super) fn note_cold(&mut self, pos: ChunkPos) {
        if self.settings.cold_chunks.is_none() {
            return;
        }
        let Some(holder) = self.holders.get(&pos) else {
            return;
        };
        if holder.chunk.is_cold() || !self.is_cold(pos, holder) {
            return;
        }
        let tick = self.tick;
        if let Some(holder) = self.holders.map_mut().get_mut(&pos) {
            holder.warm_since = tick;
        }
        self.cold_queue
            .push_back((tick + self.settings.cold_after, pos));
    }

    /// Makes the chunks read since they were packed live again, and starts the jobs that pack
    /// the chunks cold for long enough.
    pub(super) fn run_cold(&mut self) {
        let mut thawed = Vec::new();
        self.thaw_log.take(&mut thawed);
        for pos in thawed {
            if let Some(holder) = self.holders.map_mut().get_mut(&pos) {
                holder.chunk.settle();
            }
            self.note_cold(pos);
        }
        let Some(codec) = self.settings.cold_chunks else {
            self.cold_queue.clear();
            return;
        };
        while let Some(&(due, pos)) = self.cold_queue.front() {
            if due > self.tick {
                break;
            }
            self.cold_queue.pop_front();
            let Some(holder) = self.holders.get(&pos) else {
                continue;
            };
            if holder.packing
                || holder.warm_since + self.settings.cold_after > self.tick
                || !self.is_cold(pos, holder)
            {
                continue;
            }
            let Some(chunk) = holder.chunk.live().filter(|_| !holder.chunk.is_cold()) else {
                continue;
            };
            if Arc::strong_count(chunk) > 1 {
                // A job or a save holds it: try again in a second.
                self.cold_queue.push_back((self.tick + 20, pos));
                continue;
            }
            let chunk = Arc::clone(chunk);
            if let Some(holder) = self.holders.map_mut().get_mut(&pos) {
                holder.packing = true;
            }
            let tx = self.done_tx.clone();
            self.slots.executor.spawn(
                job_priority(MAX_LEVEL + 1, MAX_LEVEL + 1, 0),
                Box::new(move || {
                    let packing = chunk.chunk.pack_cold(codec);
                    tx.send(Done::Packed { chunk, packing });
                }),
            );
        }
    }

    /// Packs a chunk with what its job made, if it is still cold and unchanged.
    pub(super) fn apply_packed(&mut self, chunk: Arc<ProtoChunk>, packing: Option<ColdPacking>) {
        let pos = chunk.pos;
        let Some(holder) = self.holders.get(&pos) else {
            return;
        };
        let cold = self.is_cold(pos, holder);
        let log = self.thaw_log.clone();
        let Some(holder) = self.holders.map_mut().get_mut(&pos) else {
            return;
        };
        holder.packing = false;
        let Some(packing) = packing.filter(|_| cold) else {
            return;
        };
        if !holder.chunk.freeze(chunk, packing, &log) {
            // Changed or shared meanwhile: it is packed again later.
            self.cold_queue
                .push_back((self.tick + self.settings.cold_after, pos));
        }
    }
}
