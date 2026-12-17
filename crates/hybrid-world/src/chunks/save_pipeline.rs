//! The save pipeline: snapshots of changed chunks are encoded on the pool and submitted to
//! the store, in save rounds and commits. It owns every snapshot from its capture until the
//! store took its records, so a load of a chunk being saved takes that version
//! ([`SavePipeline::encoding`], read-your-writes). Capturing a snapshot is the owner's work
//! (the world for its full chunks, the chunk system for the others); the pipeline never sees
//! a chunk that is still in use.

use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_chunk::ProtoChunk;
use hybrid_chunk::slots::{
    ChunkCodec, ChunkStore, CompletionTarget, DimensionId, Priority, RecordKey, StoreOp, Token,
};

use super::{
    ChunkSlots, Dead, Done, DoneSender, MAX_LEVEL, NOT_URGENT, SaveSettings, SavedCallback,
    Snapshot, job_priority,
};

/// The newest encode job (its token) whose record of each kind a chunk's pending snapshots
/// submitted: a job that runs after a newer one skips the records that one already wrote.
#[derive(Default)]
struct Submitted {
    blocks: AtomicU64,
    entities: AtomicU64,
    poi: AtomicU64,
}

/// A save round: chunks changed before it started, captured from the ticks' remaining time.
#[derive(Default)]
struct SaveRound {
    pending: VecDeque<ChunkPos>,
    waiters: Vec<SavedCallback>,
}

/// Encoding, submitting and committing the saves of one world.
pub(super) struct SavePipeline {
    /// The dimension's name, for the log.
    name: String,
    settings: SaveSettings,
    slots: ChunkSlots,
    done_tx: DoneSender,
    inbox_tx: CompletionTarget,
    /// The source of store tokens, shared with the world's loads.
    tokens: Arc<AtomicU64>,
    /// Snapshots being encoded; a load of such a chunk takes this version. Once submitted,
    /// the store answers loads from the pending write.
    encoding: FxHashMap<ChunkPos, (Arc<ProtoChunk>, Arc<Submitted>)>,
    /// Held by encode jobs while they check [`Submitted`] and submit.
    submit_order: Arc<Mutex<()>>,
    /// Encode jobs whose records are not submitted yet.
    encode_jobs: usize,
    /// Heap bytes of the unloaded chunks in `encoding` (their only copy).
    unloaded_bytes: usize,
    /// Unloaded chunks whose records could not be encoded: saved again with the next round.
    unsaved_unloaded: Vec<Snapshot>,
    /// Encode jobs of the save round whose records are not submitted yet.
    round_jobs: usize,
    /// Chunks handed to storage with changed blocks since [`SavePipeline::track_saved`] ran.
    saved: Option<Vec<ChunkPos>>,
    /// The running save round.
    round: Option<SaveRound>,
    /// Number of the last commit started.
    commits: u64,
    pub(super) finished: u64,
    confirmed: u64,
    encode_failed: bool,
    failed_through: u64,
    /// Callbacks waiting for a commit, by commit number.
    commit_waiters: Vec<(u64, SavedCallback)>,
    /// A commit is running.
    committing: bool,
    /// Records were submitted since the last commit started.
    uncommitted: bool,
    /// Tick of the last commit.
    last_commit: u64,
}

impl SavePipeline {
    pub(super) fn new(
        name: String,
        settings: SaveSettings,
        slots: ChunkSlots,
        done_tx: DoneSender,
        inbox_tx: CompletionTarget,
        tokens: Arc<AtomicU64>,
    ) -> Self {
        SavePipeline {
            name,
            settings,
            slots,
            done_tx,
            inbox_tx,
            tokens,
            encoding: FxHashMap::default(),
            submit_order: Arc::default(),
            encode_jobs: 0,
            unloaded_bytes: 0,
            unsaved_unloaded: Vec::new(),
            round_jobs: 0,
            saved: None,
            round: None,
            commits: 0,
            finished: 0,
            confirmed: 0,
            encode_failed: false,
            failed_through: 0,
            commit_waiters: Vec::new(),
            committing: false,
            uncommitted: false,
            last_commit: 0,
        }
    }

    /// The version of a chunk being saved, which a load must take.
    pub(super) fn encoding(&self, pos: ChunkPos) -> Option<Arc<ProtoChunk>> {
        self.encoding.get(&pos).map(|(chunk, _)| Arc::clone(chunk))
    }

    /// The latest commit that has not succeeded, if any.
    pub(super) fn unconfirmed(&self) -> Option<u64> {
        (self.confirmed < self.commits).then_some(self.commits)
    }

    pub(super) fn outstanding(&self) -> bool {
        self.round.is_some()
            || !self.is_idle()
            || self.unconfirmed().is_some()
            || self.uncommitted
            || self.encode_failed
            || !self.unsaved_unloaded.is_empty()
    }

    /// Whether no encode job is running.
    pub(super) fn is_idle(&self) -> bool {
        self.encode_jobs == 0
    }

    /// Heap bytes of the unloaded chunks waiting to be encoded.
    pub(super) fn unloaded_bytes(&self) -> usize {
        self.unloaded_bytes
    }

    /// Chunks of the running round still to capture; `None`: no round runs.
    pub(super) fn round_pending(&self) -> Option<usize> {
        self.round.as_ref().map(|r| r.pending.len())
    }

    /// See [`super::Chunks::track_saved`].
    pub(super) fn track_saved(&mut self, on: bool) -> Option<Vec<ChunkPos>> {
        match (&mut self.saved, on) {
            (Some(saved), true) => Some(std::mem::take(saved)),
            (None, true) => {
                self.saved = Some(Vec::new());
                None
            }
            (_, false) => {
                self.saved = None;
                None
            }
        }
    }

    /// Starts a save round over `changed` or adds them to the running one; `then` gets
    /// the commit result. Returns the unloaded chunks that could not be saved before, for the
    /// owner to submit again unless they were loaded again.
    pub(super) fn start_round(
        &mut self,
        changed: impl IntoIterator<Item = ChunkPos>,
        then: Option<SavedCallback>,
    ) -> Vec<Snapshot> {
        let round = self.round.get_or_insert_with(SaveRound::default);
        round.pending.extend(changed);
        round.waiters.extend(then);
        std::mem::take(&mut self.unsaved_unloaded)
    }

    /// The next chunk of the running round to capture.
    pub(super) fn next_in_round(&mut self) -> Option<ChunkPos> {
        self.round.as_mut()?.pending.pop_front()
    }

    /// Every chunk of the running round still to capture.
    pub(super) fn take_round(&mut self) -> Vec<ChunkPos> {
        self.round
            .as_mut()
            .map(|r| r.pending.drain(..).collect())
            .unwrap_or_default()
    }

    /// Runs `then` with the running save round's result, at once if none runs.
    pub(super) fn when_saved(&mut self, then: SavedCallback) {
        match &mut self.round {
            Some(round) => round.waiters.push(then),
            None if self.finished < self.commits => self.commit_waiters.push((self.commits, then)),
            None => then(self.confirmed == self.commits),
        }
    }

    /// Seals and commits the round once every chunk is captured and submitted; else commits
    /// the saves of unloaded chunks every commit interval.
    pub(super) fn seal(&mut self, tick: u64) {
        let sealed =
            self.round.as_ref().is_some_and(|r| r.pending.is_empty()) && self.round_jobs == 0;
        if sealed {
            self.finish_round(tick);
        } else if self.round.is_none()
            && self.uncommitted
            && !self.committing
            && tick.saturating_sub(self.last_commit) >= self.settings.commit_interval
        {
            self.commit(Vec::new(), tick);
        }
    }

    /// Ends the round and commits everything submitted so far; returns the commit's number.
    pub(super) fn finish_round(&mut self, tick: u64) -> u64 {
        let waiters = self.round.take().map(|r| r.waiters).unwrap_or_default();
        self.commit(waiters, tick);
        self.commits
    }

    /// Commits everything submitted so far; `waiters` run when it is done.
    fn commit(&mut self, waiters: Vec<SavedCallback>, tick: u64) {
        self.commits += 1;
        let round = self.commits;
        if std::mem::take(&mut self.encode_failed) || !self.unsaved_unloaded.is_empty() {
            self.failed_through = round;
        }
        self.committing = true;
        self.uncommitted = false;
        self.last_commit = tick;
        self.commit_waiters
            .extend(waiters.into_iter().map(|then| (round, then)));
        self.slots.store.commit(round, self.inbox_tx.clone());
    }

    /// A commit is done: runs its waiters.
    pub(super) fn committed(&mut self, round: u64, result: io::Result<()>) {
        self.finished = self.finished.max(round);
        self.committing = self.finished < self.commits;
        let saved = result.is_ok() && round > self.failed_through;
        if let Err(e) = result {
            log::error!("Couldn't commit saved chunks of {}: {e}", self.name);
            self.uncommitted |= self.confirmed < round;
        } else if saved {
            self.confirmed = self.confirmed.max(round);
        }
        let mut index = 0;
        while index < self.commit_waiters.len() {
            if self.commit_waiters[index].0 == round {
                let (_, then) = self.commit_waiters.swap_remove(index);
                then(saved);
            } else {
                index += 1;
            }
        }
    }

    /// An encode job is done: its records are submitted, its snapshots go to `dead`. The
    /// owner keeps what failed ([`SavePipeline::keep_unloaded`] for unloaded chunks).
    pub(super) fn encoded(
        &mut self,
        round: bool,
        chunks: Vec<Snapshot>,
        errors: Vec<(ChunkPos, io::Error)>,
        dead: &mut Dead,
    ) {
        self.encode_jobs -= 1;
        self.round_jobs -= usize::from(round);
        self.uncommitted = true;
        self.encode_failed |= !errors.is_empty();
        for (pos, e) in errors {
            log::error!(
                "Couldn't save chunk {}, {} in {}, it is kept in memory and saved again later: {e}",
                pos.x,
                pos.z,
                self.name
            );
        }
        for Snapshot { chunk, .. } in chunks {
            if !round {
                self.unloaded_bytes = self.unloaded_bytes.saturating_sub(chunk.chunk.heap_bytes());
            }
            if self
                .encoding
                .get(&chunk.pos)
                .is_some_and(|(encoding, _)| Arc::ptr_eq(encoding, &chunk))
            {
                self.encoding.remove(&chunk.pos);
            }
            dead.chunk(chunk);
        }
    }

    /// Keeps the snapshot of an unloaded chunk that could not be encoded: the version loads
    /// take, saved again with the next round.
    pub(super) fn keep_unloaded(&mut self, snapshot: Snapshot) {
        self.encoding
            .entry(snapshot.chunk.pos)
            .or_insert_with(|| (Arc::clone(&snapshot.chunk), Arc::default()));
        self.unsaved_unloaded.push(snapshot);
    }

    /// Encodes snapshots on the pool in jobs of about 1 ms; each job submits its records.
    /// `round`: captured by a save round, else the last version of unloaded chunks.
    pub(super) fn submit(&mut self, chunks: &[Snapshot], round: bool) {
        if chunks.is_empty() {
            return;
        }
        // Snapshots of one chunk may be encoded in any order: they share what was submitted.
        let mut submitted = Vec::with_capacity(chunks.len());
        if let Some(saved) = &mut self.saved {
            saved.extend(chunks.iter().filter(|s| s.blocks).map(|s| s.chunk.pos));
        }
        for snapshot in chunks {
            let shared = self
                .encoding
                .get(&snapshot.chunk.pos)
                .map_or_else(Arc::default, |(_, s)| Arc::clone(s));
            self.encoding.insert(
                snapshot.chunk.pos,
                (Arc::clone(&snapshot.chunk), Arc::clone(&shared)),
            );
            submitted.push(shared);
            if !round {
                self.unloaded_bytes += snapshot.chunk.chunk.heap_bytes();
            }
        }
        // Saving is due anyway; above the limit it goes first, so memory stays bounded.
        let urgent = !round && self.unloaded_bytes > self.settings.max_unsaved_unloaded;
        let per_job = self.slots.codec.chunks_per_job().max(1);
        let priority = if urgent {
            job_priority(0, 0, 0)
        } else {
            job_priority(MAX_LEVEL + 1 + NOT_URGENT, MAX_LEVEL + 1, 0)
        };
        let mut start = 0;
        while start < chunks.len() {
            let mut end = start;
            let mut bytes = 0;
            while end < chunks.len() && end - start < per_job {
                let chunk = &chunks[end].chunk;
                let size = chunk.chunk.heap_bytes()
                    + chunk.extra.as_ref().map_or(0, |b| b.len())
                    + chunk.entities.iter().map(|b| b.len()).sum::<usize>()
                    + chunk
                        .block_entities
                        .iter()
                        .map(|e| e.nbt.len())
                        .sum::<usize>()
                    + chunk.poi.as_ref().map_or(0, |b| b.len());
                if end > start && bytes + size > 4 * 1024 * 1024 {
                    break;
                }
                bytes += size;
                end += 1;
            }
            let batch = &chunks[start..end];
            let submitted = &submitted[start..end];
            start = end;
            let job = EncodeJob {
                batch: batch.to_vec(),
                submitted: submitted.to_vec(),
                round,
                order: Arc::clone(&self.submit_order),
                codec: Arc::clone(&self.slots.codec),
                store: Arc::clone(&self.slots.store),
                dimension: self.settings.dimension,
                tx: self.done_tx.clone(),
                inbox: self.inbox_tx.clone(),
                token: Token(self.tokens.fetch_add(1, Ordering::Relaxed) + 1),
            };
            self.encode_jobs += 1;
            self.round_jobs += usize::from(round);
            self.slots
                .executor
                .spawn(priority, Box::new(move || job.run()));
        }
    }
}

/// One encode job: a batch of snapshots turned into records and submitted.
struct EncodeJob {
    batch: Vec<Snapshot>,
    submitted: Vec<Arc<Submitted>>,
    round: bool,
    order: Arc<Mutex<()>>,
    codec: Arc<dyn ChunkCodec>,
    store: Arc<dyn ChunkStore>,
    dimension: DimensionId,
    tx: DoneSender,
    inbox: CompletionTarget,
    token: Token,
}

impl EncodeJob {
    fn run(self) {
        let EncodeJob {
            batch,
            submitted,
            round,
            order,
            codec,
            store,
            dimension,
            tx,
            inbox,
            token,
        } = self;
        let seq = token.0;
        let newer = |written: &AtomicU64| written.load(Ordering::Relaxed) > seq;
        let mut ops = Vec::with_capacity(batch.len());
        let mut errors = Vec::new();
        let mut failed = Vec::new();
        for (snapshot, written) in batch.iter().zip(&submitted) {
            let chunk = &snapshot.chunk;
            let mut retry = Snapshot {
                chunk: Arc::clone(chunk),
                blocks: false,
                entities: false,
                poi: false,
            };
            if snapshot.blocks && !newer(&written.blocks) {
                match codec.encode(chunk) {
                    Ok((meta, bytes)) => ops.push((
                        &written.blocks,
                        StoreOp::Put {
                            key: RecordKey::chunk(dimension, chunk.pos),
                            meta,
                            bytes,
                        },
                    )),
                    Err(e) => {
                        retry.blocks = true;
                        errors.push((chunk.pos, e));
                    }
                }
            }
            if snapshot.entities && !newer(&written.entities) {
                let key = RecordKey::entities(dimension, chunk.pos);
                if chunk.entities.is_empty() {
                    // `EntityStorage.storeEntities`: no entities, no record.
                    ops.push((&written.entities, StoreOp::Delete(key)));
                } else {
                    match codec.encode_entities(chunk) {
                        Ok((meta, bytes)) => {
                            ops.push((&written.entities, StoreOp::Put { key, meta, bytes }));
                        }
                        Err(e) => {
                            retry.entities = true;
                            errors.push((chunk.pos, e));
                        }
                    }
                }
            }
            if snapshot.poi && !newer(&written.poi) {
                let key = RecordKey::poi(dimension, chunk.pos);
                if chunk.poi.is_none() {
                    ops.push((&written.poi, StoreOp::Delete(key)));
                } else {
                    match codec.encode_poi(chunk) {
                        Ok((meta, bytes)) => {
                            ops.push((&written.poi, StoreOp::Put { key, meta, bytes }));
                        }
                        Err(e) => {
                            retry.poi = true;
                            errors.push((chunk.pos, e));
                        }
                    }
                }
            }
            if retry.blocks || retry.entities || retry.poi {
                failed.push(retry);
            }
        }
        if !ops.is_empty() {
            // A newer snapshot's job may have run first (it went first above the limit, or
            // ran on another worker): its records stay.
            let _order = order.lock().unwrap_or_else(PoisonError::into_inner);
            let ops: Vec<StoreOp> = ops
                .into_iter()
                .filter(|(written, _)| !newer(written))
                .map(|(written, op)| {
                    written.store(seq, Ordering::Relaxed);
                    op
                })
                .collect();
            if !ops.is_empty() {
                store.submit(token, ops, Priority::Background, inbox);
            }
        }
        tx.send(Done::Encoded {
            round,
            chunks: batch,
            errors,
            failed,
        });
    }
}
