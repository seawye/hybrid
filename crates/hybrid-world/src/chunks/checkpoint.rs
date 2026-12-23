//! Checkpoints, captures for readers, save rounds and memory release.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

impl Chunks {
    /// A consistent copy of a full chunk as it is now, for a checkpoint of a session recording
    /// (#392): shares the chunk (no copy on this thread) and leaves its save state alone;
    /// [`CheckpointChunk::into_chunk`] completes it on another thread. `None` if the chunk is
    /// not full or a job works on it.
    pub fn checkpoint(&self, pos: ChunkPos) -> Option<CheckpointChunk> {
        let holder = self.holders.get(&pos)?;
        let chunk = holder.chunk.as_ref()?;
        let (block_ticks, fluid_ticks) = if holder.unpromoted {
            (chunk.block_ticks.clone(), chunk.fluid_ticks.clone())
        } else {
            (
                self.block_ticks.pack(pos, self.game_time),
                self.fluid_ticks.pack(pos, self.game_time),
            )
        };
        Some(CheckpointChunk {
            chunk: Arc::clone(chunk),
            block_ticks,
            fluid_ticks,
            inhabited_time: chunk.inhabited_time.saturating_add(holder.inhabited),
            last_update: self.game_time,
        })
    }

    /// A chunk for a reader on another thread (plugins' map renderers): a full chunk is shared
    /// as [`Chunks::checkpoint`] shares it; any other is read from the store later (its last
    /// save).
    pub fn capture_for_reader(&self, pos: ChunkPos) -> ChunkCapture {
        match self.checkpoint(pos) {
            Some(live) => ChunkCapture::Live(live),
            None => ChunkCapture::Stored {
                store: Arc::clone(&self.slots.store),
                codec: Arc::clone(&self.slots.codec),
                dimension: self.settings.save.dimension,
                pos,
            },
        }
    }

    /// Starts a save round (autosave, `/save-all`): every chunk changed so far is captured by
    /// [`Chunks::autosave_step`] from the remaining time of the next ticks. A round that is
    /// still running takes the new changes over. `then` runs with the round's result.
    pub fn start_save_round(&mut self, then: Option<SavedCallback>) {
        let retry = self.save.start_round(self.changed.drain(..), then);
        self.retry_unloaded(retry);
    }

    /// [`Chunks::start_save_round`] ahead of a joint save point: the changed full chunks are
    /// captured first, ahead of chunks still being generated, which the point leaves to a
    /// later round anyway ([`Chunks::begin_group`]); the point then captures fewer.
    pub fn start_save_round_full_first(&mut self) {
        if self.changed.is_empty() {
            return;
        }
        let holders = &self.holders;
        let (full, rest): (Vec<ChunkPos>, Vec<ChunkPos>) = self
            .changed
            .drain(..)
            .partition(|pos| holders.contains_key(pos));
        let retry = self.save.start_round_first(full, rest);
        self.retry_unloaded(retry);
    }

    /// Submits again the unloaded chunks a round got back, unless they were loaded again.
    fn retry_unloaded(&mut self, mut retry: Vec<Snapshot>) {
        // A chunk loaded again took the kept snapshot and is saved from its holder.
        retry.retain(|s| {
            let pos = s.chunk.pos;
            !self.holders.contains_key(&pos)
                && self
                    .system
                    .as_ref()
                    .is_none_or(|system| system.status(pos).is_none())
        });
        self.save.submit(&retry, false);
    }

    /// The latest commit without confirmation, including a failed synchronous save.
    pub fn unconfirmed_commit(&self) -> Option<u64> {
        self.save.unconfirmed()
    }

    /// Whether dropping the world could interrupt a write or discard a retained retry.
    pub fn outstanding_writes(&self) -> bool {
        self.save.outstanding()
    }

    /// Whether a save is under way or unconfirmed. A chunk that cannot be stored is none
    /// ([`Chunks::left_out`]): the others are saved without it.
    pub fn saves_under_way(&self) -> bool {
        self.save.under_way()
    }

    /// The chunks no save could store, with the reason: they are kept in memory, and the
    /// store still has their last good version.
    pub fn left_out(&self) -> &FxHashMap<ChunkPos, String> {
        self.save.left_out()
    }

    /// Whether a save round is running.
    pub fn save_round_running(&self) -> bool {
        self.save.round_pending().is_some()
    }

    /// Runs after the world tick, before the post-tick phase: captures chunks of the running
    /// save round for at most `budget` (the tick's remaining time, capped by the tick budget),
    /// but at least the minimum per tick; seals and commits the round once every chunk is
    /// captured and submitted. Saves of unloaded chunks are committed every commit interval.
    pub fn autosave_step(&mut self, budget: Duration) {
        self.with_system(|system, world| world.autosave_step_with(budget, system));
    }

    fn autosave_step_with(&mut self, budget: Duration, system: &mut system::ChunkSystem) {
        if self.save.round_pending().is_some()
            && self.slots.store.backlog() <= self.settings.save.max_backlog
        {
            let started = hybrid_platform::time::now();
            let budget = budget.min(self.settings.save.tick_budget);
            let min = self.settings.save.min_chunks_per_tick;
            let per_job = self.slots.codec.chunks_per_job().max(1);
            let mut batch = Vec::with_capacity(per_job);
            let (mut captured, mut visited) = (0usize, 0usize);
            while let Some(pos) = self.save.next_in_round() {
                visited += 1;
                if let Some(chunk) = self.capture(pos, system) {
                    batch.push(chunk);
                    captured += 1;
                    // Jobs are queued as they fill, so the budget covers queueing them too.
                    if batch.len() >= per_job {
                        self.save.submit(&std::mem::take(&mut batch), true);
                    }
                }
                if captured >= min && visited.is_multiple_of(8) && started.elapsed() >= budget {
                    break;
                }
            }
            self.save.submit(&batch, true);
        }
        self.save.seal(self.tick);
    }

    /// Frees what can be built again: the generator's tables ([`ChunkGenerator::release_memory`],
    /// not with `keep_generator`) and the spare room of the chunk tables. For a server without players; the next
    /// generation step builds the generator again ([`Chunks::prepare_generator`] does it
    /// ahead).
    pub fn release_memory(&mut self, keep_generator: bool) {
        if !keep_generator {
            self.slots.generator.release_memory();
        }
        self.slots.store.release_memory();
        self.slots.light.release_memory();
        self.levels.shrink_to_fit();
        self.generation.shrink_to_fit();
        self.block_ticks.shrink_to_fit();
        self.fluid_ticks.shrink_to_fit();
        self.holders.map_mut().shrink_to_fit();
        self.tickets.shrink_to_fit();
        self.generation_tickets.shrink_to_fit();
        if let Some(system) = &mut self.system {
            system.shrink_to_fit();
        }
        self.changed.shrink_to_fit();
        self.unload_candidates.shrink_to_fit();
        self.light_changes.shrink_to_fit();
        self.block_changes.shrink_to_fit();
        self.level_changes.shrink_to_fit();
    }

    /// Runs [`ChunkGenerator::prepare`] as a job a player waits for ([`Executor::spawn_awaited`]):
    /// it is queued when a player is about to need the generator (after the start, a login, a
    /// player back in an empty world), and the first generation steps wait for the build. On a
    /// worker below the normal OS priority a busy host held it, and every step with it, for
    /// seconds.
    pub fn prepare_generator(&self) {
        let generator = Arc::clone(&self.slots.generator);
        let key = super::jobs_key(&self.slots);
        self.slots.executor.spawn_awaited(
            0,
            Box::new(move || hybrid_handover::as_job(key, || generator.prepare())),
        );
    }

    /// Ends the generator's background work before the last save
    /// ([`ChunkGenerator::stop`]): the save does not wait for it.
    pub fn stop_generator(&self) {
        self.slots.generator.stop();
    }

    /// Runs `then` with the running save round's result, at once if none runs.
    pub fn when_saved(&mut self, then: SavedCallback) {
        self.save.when_saved(then);
    }

    /// Blocks until in-flight chunk jobs and runnable light updates have been applied.
    /// Call once before taking a series of checkpoints. This does not flush storage.
    pub fn finish_updates(&mut self) {
        loop {
            self.wait_until(|_, system| system.in_flight == 0 && system.relighting.is_empty());
            if self.relight.is_empty() {
                break;
            }
            let started = self.with_system(|system, world| {
                system.start_relights(world);
                !system.relighting.is_empty()
            });
            if started != Some(true) {
                break;
            }
        }
    }

    /// Capture the last changes of a joint save while the owners hold the same tick.
    /// Wait for encoding (including earlier unloads) to submit, never for the disk.
    pub fn capture_group(&mut self) {
        let pending = self.save.take_round();
        let mut captured = Vec::with_capacity(pending.len());
        self.with_system(|system, world| {
            for pos in pending {
                captured.extend(world.capture(pos, system));
            }
        });
        self.save.submit(&captured, true);
        self.wait_until(|chunks, _| chunks.save.is_idle());
        // Busy generation jobs requeue proto chunks. They have no live inventory.
        self.save.finish_round(self.tick);
    }

    /// Shares the server's [`SaveFence`] with this world's saves (before the first save).
    pub fn share_save_fence(&mut self, fence: Arc<SaveFence>) {
        self.save.share_fence(fence);
    }

    /// [`Chunks::capture_group`] without waiting for the encoding, on a tick: the chunks are
    /// captured and their jobs queued before generation. Chunks still being generated hold
    /// nothing players left (their blocks, entities and POI come from generation alone):
    /// they stay changed and [`Chunks::finish_group`] leaves them to a save round after the
    /// cut, so the tick does not pack their dense blocks. The caller then holds the
    /// [`SaveFence`] until the writer took the records and calls [`Chunks::finish_group`].
    /// `fork` runs the check for chunks still being generated on several threads.
    pub fn begin_group(&mut self, fork: &Fork<'_>) {
        self.wait_for_fence();
        let pending = self.save.take_round();
        let generating = match &self.system {
            Some(system) => generation_only(&system.protos, &pending, fork),
            None => vec![false; pending.len()],
        };
        let mut captured = Vec::with_capacity(pending.len());
        self.with_system(|system, world| {
            for (pos, generating) in pending.into_iter().zip(generating) {
                if generating {
                    world.changed.push(pos);
                } else {
                    captured.extend(world.capture(pos, system));
                }
            }
        });
        self.save.submit_group(&captured);
    }

    /// Commits the round of [`Chunks::begin_group`] once the fence is held, then starts a
    /// save round over the chunks it left changed.
    pub fn finish_group(&mut self) {
        self.save.finish_round(self.tick);
        if !self.changed.is_empty() {
            self.start_save_round(None);
        }
    }

    /// Waits until a held [`SaveFence`] is released and starts the jobs it kept back.
    pub fn wait_for_fence(&mut self) {
        if self.save.fenced() {
            self.wait_until(|chunks, _| !chunks.save.fenced());
        }
        self.save.release_held();
    }

    /// Saves every changed chunk. With `flush` everything is captured now, written and
    /// committed before this returns (shutdown, `save-all flush`); otherwise a save round
    /// starts and runs from the remaining time of the next ticks.
    pub fn save_all(&mut self, flush: bool) {
        self.start_save_round(None);
        if !flush {
            return;
        }
        self.finish_updates();
        // Relights applied while waiting changed chunks too.
        self.start_save_round(None);
        let pending = self.save.take_round();
        let mut captured = Vec::with_capacity(pending.len());
        self.with_system(|system, world| {
            for pos in pending {
                captured.extend(world.capture(pos, system));
            }
        });
        self.save.submit(&captured, true);
        // Every encode job submits its records first, so the commit covers them.
        self.wait_until(|chunks, _| chunks.save.is_idle());
        let round = self.save.finish_round(self.tick);
        self.wait_until(|chunks, _| chunks.save.finished >= round);
    }

    /// Consume the completion after a synchronous save before unloading this owner.
    pub fn wait_for_commit(&mut self) {
        if let Some(round) = self.save.unconfirmed() {
            self.wait_until(|chunks, _| chunks.save.finished >= round);
        }
    }

    /// Finishes the saves under way before this world goes without a save: every chunk handed to
    /// the encoders is written and committed. The chunks its save round did not reach yet are
    /// captured too with `round`, else their changes are dropped.
    pub fn settle_saves(&mut self, round: bool) {
        self.wait_for_fence();
        if !self.save.outstanding() {
            return;
        }
        let pending = self.save.take_round();
        if round {
            let mut captured = Vec::with_capacity(pending.len());
            self.with_system(|system, world| {
                for pos in pending {
                    captured.extend(world.capture(pos, system));
                }
            });
            self.save.submit(&captured, true);
        }
        self.wait_until(|chunks, _| chunks.save.is_idle());
        self.save.finish_round(self.tick);
        self.wait_for_commit();
    }

    /// Applies results until `done` holds, blocking the caller.
    pub(super) fn wait_until(&mut self, mut done: impl FnMut(&Self, &system::ChunkSystem) -> bool) {
        self.slots.executor.blocked(true);
        self.with_system(|system, world| {
            let mut waiting = None;
            loop {
                world.drain_done(system);
                // Jobs kept back by a joint save point start once its records are taken.
                world.save.release_held();
                if done(world, system) {
                    break;
                }
                // Like a synchronous load: a queued job runs here rather than waiting for a
                // worker of lower priority that may not get a core.
                if world.slots.executor.help() {
                    continue;
                }
                // An owner's wait: it declines the generators it waits for (H).
                waiting
                    .get_or_insert_with(|| {
                        hybrid_handover::PollingWait::for_jobs(
                            hybrid_handover::Wait::ChunkLoad,
                            super::jobs_key(&world.slots),
                        )
                    })
                    .serve();
                match world
                    .done_rx
                    .get_mut()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(Duration::from_millis(1))
                {
                    Ok(job) => world.apply_done(job, system),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        });
        self.slots.executor.blocked(false);
    }

    // --- Chunk and block access ----------------------------------------------------------
}

/// Runs `job(0)`, …, `job(n - 1)`, possibly on several threads, and returns when all are done.
pub type Fork<'a> = dyn Fn(usize, &(dyn Fn(usize) + Sync)) + Sync + 'a;

/// Chunks per job of [`generation_only`].
const GENERATION_PART: usize = 2048;

/// Whether each of `pending` is a chunk still being generated with nothing else unsaved
/// ([`system::ProtoHolder::unsaved_generation`]), worked out on `fork`'s threads.
fn generation_only(
    protos: &FxHashMap<ChunkPos, system::ProtoHolder>,
    pending: &[ChunkPos],
    fork: &Fork<'_>,
) -> Vec<bool> {
    let parts: Vec<std::sync::Mutex<Vec<bool>>> = pending
        .chunks(GENERATION_PART)
        .map(|_| std::sync::Mutex::default())
        .collect();
    fork(parts.len(), &|i| {
        let part = pending
            .chunks(GENERATION_PART)
            .nth(i)
            .unwrap_or_default()
            .iter()
            .map(|pos| {
                protos
                    .get(pos)
                    .is_some_and(system::ProtoHolder::unsaved_generation)
            })
            .collect();
        *parts[i]
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = part;
    });
    parts
        .into_iter()
        .flat_map(|part| {
            part.into_inner()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        })
        .collect()
}
