//! The save pipeline: snapshots of changed chunks are encoded on the pool and submitted to
//! the store, in save rounds and commits. It owns every snapshot from its capture until the
//! store took its records, so a load of a chunk being saved takes that version
//! ([`SavePipeline::encoding`], read-your-writes). Capturing a snapshot is the owner's work
//! (the world for its full chunks, the chunk system for the others); the pipeline never sees
//! a chunk that is still in use.

use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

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

/// The priority of encode jobs that run before generation.
const FIRST: u32 = 0;

/// The newest encode job (its token) whose record of each kind a chunk's pending snapshots
/// submitted: a job that runs after a newer one skips the records that one already wrote.
#[derive(Default)]
struct Submitted {
    blocks: AtomicU64,
    entities: AtomicU64,
    poi: AtomicU64,
}

/// Orders the records of a joint save point ahead of later ones while the point completes in
/// the background (one per server, shared by its worlds). The global owner captures the point
/// between ticks and holds the fence; until the storage writer took every record of the jobs
/// already running and releases it, the worlds keep their new encode jobs back.
#[derive(Debug, Default)]
pub struct SaveFence {
    holding: AtomicBool,
    in_flight: AtomicUsize,
    /// The worlds with chunks left out of their saves, how many and why; told to the owner.
    left_out: Mutex<FxHashMap<String, (usize, String)>>,
    left_out_changed: AtomicBool,
}

impl SaveFence {
    /// The worlds whose chunks left out of the saves changed since the last call: how many
    /// they are now and the reason of one.
    pub fn take_left_out(&self) -> Vec<(String, usize, String)> {
        if !self.left_out_changed.swap(false, Ordering::AcqRel) {
            return Vec::new();
        }
        let mut left_out = self.left_out.lock().unwrap_or_else(PoisonError::into_inner);
        let told = left_out
            .iter()
            .map(|(world, (count, reason))| (world.clone(), *count, reason.clone()))
            .collect();
        left_out.retain(|_, (count, _)| *count > 0);
        told
    }

    /// Keeps new encode jobs back from now on.
    pub fn hold(&self) {
        self.holding.store(true, Ordering::Release);
    }

    /// Lets the worlds start their kept jobs again (after their records may go to the next point).
    pub fn release(&self) {
        self.holding.store(false, Ordering::Release);
    }

    /// Whether new encode jobs are kept back.
    pub fn holding(&self) -> bool {
        self.holding.load(Ordering::Acquire)
    }

    /// Whether every started encode job has submitted its records.
    pub fn drained(&self) -> bool {
        self.in_flight.load(Ordering::Acquire) == 0
    }
}

/// A started encode job, counted until it ends (also when it is dropped unrun).
struct InFlight(Arc<SaveFence>);

impl InFlight {
    fn new(fence: &Arc<SaveFence>) -> Self {
        fence.in_flight.fetch_add(1, Ordering::AcqRel);
        InFlight(Arc::clone(fence))
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        self.0.in_flight.fetch_sub(1, Ordering::AcqRel);
    }
}

/// A started encode job until a worker takes it. The pool may hold it twice, at its own
/// priority and at a save point's ([`SavePipeline::submit_group`]): it runs once.
type Waiting = Mutex<Option<(EncodeJob, InFlight)>>;

fn run_waiting(waiting: &Waiting) {
    let job = waiting
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some((job, counted)) = job {
        job.run();
        drop(counted);
    }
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
    /// The newest snapshot of each chunk with encode jobs whose records are not submitted
    /// yet, and how many: a load of such a chunk takes this version. The entry stays until
    /// the last of them submitted, also when a newer one went first: an older job may still
    /// hold a record of a kind the newer one does not write (its blocks while the newer one
    /// writes only entities), and a load from the store in between would find the chunk's
    /// records torn. Once submitted, the store answers loads from the pending writes.
    encoding: FxHashMap<ChunkPos, (Arc<ProtoChunk>, Arc<Submitted>, usize)>,
    /// Held by encode jobs while they check [`Submitted`] and submit.
    submit_order: Arc<Mutex<()>>,
    /// Encode jobs whose records are not submitted yet.
    encode_jobs: usize,
    /// Those started behind all generation, for the next save point to bring forward.
    behind: Vec<Weak<Waiting>>,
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
    /// Chunks whose newest state no record could be made of, with the reason. Their stored
    /// records stay the last good ones; every save leaves them out and tries them again.
    left_out: FxHashMap<ChunkPos, String>,
    /// Callbacks waiting for a commit, by commit number.
    commit_waiters: Vec<(u64, SavedCallback)>,
    /// A commit is running.
    committing: bool,
    /// Records were submitted since the last commit started.
    uncommitted: bool,
    /// Tick of the last commit.
    last_commit: u64,
    /// See [`SaveFence`].
    fence: Arc<SaveFence>,
    /// Encode jobs kept back by the fence, in the order they were queued.
    held: Vec<(u32, EncodeJob)>,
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
            behind: Vec::new(),
            unloaded_bytes: 0,
            unsaved_unloaded: Vec::new(),
            round_jobs: 0,
            saved: None,
            round: None,
            commits: 0,
            finished: 0,
            confirmed: 0,
            left_out: FxHashMap::default(),
            commit_waiters: Vec::new(),
            committing: false,
            uncommitted: false,
            last_commit: 0,
            fence: Arc::default(),
            held: Vec::new(),
        }
    }

    /// Shares the server's [`SaveFence`] (before the first save).
    pub(super) fn share_fence(&mut self, fence: Arc<SaveFence>) {
        self.release_held();
        self.fence = fence;
    }

    /// Whether the fence keeps this world's new encode jobs back.
    pub(super) fn fenced(&self) -> bool {
        self.fence.holding()
    }

    /// Starts the jobs the fence kept back once it is released.
    pub(super) fn release_held(&mut self) {
        if self.held.is_empty() || self.fence.holding() {
            return;
        }
        for (priority, job) in std::mem::take(&mut self.held) {
            self.start(priority, job);
        }
    }

    fn start(&mut self, priority: u32, job: EncodeJob) {
        let waiting = Arc::new(Mutex::new(Some((job, InFlight::new(&self.fence)))));
        if priority != FIRST {
            if self.behind.len() > 2 * self.encode_jobs + 64 {
                self.behind.retain(|job| job.strong_count() > 0);
            }
            self.behind.push(Arc::downgrade(&waiting));
        }
        self.slots
            .executor
            .spawn(priority, Box::new(move || run_waiting(&waiting)));
    }

    /// Puts the started encode jobs no worker took yet ahead of generation.
    fn bring_forward(&mut self) {
        for waiting in std::mem::take(&mut self.behind) {
            if let Some(waiting) = waiting.upgrade() {
                self.slots
                    .executor
                    .spawn(FIRST, Box::new(move || run_waiting(&waiting)));
            }
        }
    }

    /// The version of a chunk being saved, which a load must take.
    pub(super) fn encoding(&self, pos: ChunkPos) -> Option<Arc<ProtoChunk>> {
        self.encoding.get(&pos).map(|(chunk, ..)| Arc::clone(chunk))
    }

    /// The latest commit that has not succeeded, if any.
    pub(super) fn unconfirmed(&self) -> Option<u64> {
        (self.confirmed < self.commits).then_some(self.commits)
    }

    pub(super) fn outstanding(&self) -> bool {
        self.under_way() || !self.left_out.is_empty() || !self.unsaved_unloaded.is_empty()
    }

    /// Whether a save is under way or was not confirmed: unlike a chunk that is left out, it
    /// ends by itself.
    pub(super) fn under_way(&self) -> bool {
        self.round.is_some() || !self.is_idle() || self.unconfirmed().is_some() || self.uncommitted
    }

    /// The chunks no save could store, with the reason.
    pub(super) fn left_out(&self) -> &FxHashMap<ChunkPos, String> {
        &self.left_out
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

    /// [`SavePipeline::start_round`] whose `first` chunks are captured ahead of those the
    /// running round still holds.
    pub(super) fn start_round_first(
        &mut self,
        first: Vec<ChunkPos>,
        rest: impl IntoIterator<Item = ChunkPos>,
    ) -> Vec<Snapshot> {
        let round = self.round.get_or_insert_with(SaveRound::default);
        for pos in first.into_iter().rev() {
            round.pending.push_front(pos);
        }
        round.pending.extend(rest);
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
        self.release_held();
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
        let stored = result.is_ok();
        // A save that had to leave a chunk out is told as not complete.
        let saved = stored && self.left_out.is_empty();
        if let Err(e) = result {
            log::error!("Couldn't commit saved chunks of {}: {e}", self.name);
            self.uncommitted |= self.confirmed < round;
        } else {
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
        let failed: Vec<ChunkPos> = errors.iter().map(|(pos, _)| *pos).collect();
        let before = self.left_out.len();
        for (pos, e) in errors {
            let reason = e.to_string();
            // Tried again with every save: told once.
            if self.left_out.get(&pos) != Some(&reason) {
                log::error!(
                    "Couldn't save chunk {}, {} in {}, it is kept in memory and saved again \
                     later; everything else is saved: {reason}",
                    pos.x,
                    pos.z,
                    self.name
                );
                self.left_out.insert(pos, reason);
            }
        }
        if !self.left_out.is_empty() {
            for Snapshot { chunk, .. } in &chunks {
                if !failed.contains(&chunk.pos) {
                    self.left_out.remove(&chunk.pos);
                }
            }
        }
        if self.left_out.len() != before {
            let (pos, reason) = self.left_out.iter().next().unzip();
            let reason = pos.map_or_else(String::new, |pos| {
                format!(
                    "chunk {}, {}: {}",
                    pos.x,
                    pos.z,
                    reason.map_or("", String::as_str)
                )
            });
            self.fence
                .left_out
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(self.name.clone(), (self.left_out.len(), reason));
            self.fence.left_out_changed.store(true, Ordering::Release);
        }
        for Snapshot { chunk, .. } in chunks {
            if !round {
                self.unloaded_bytes = self.unloaded_bytes.saturating_sub(chunk.chunk.heap_bytes());
            }
            if let Some((_, _, jobs)) = self.encoding.get_mut(&chunk.pos) {
                *jobs = jobs.saturating_sub(1);
                if *jobs == 0 {
                    self.encoding.remove(&chunk.pos);
                }
            }
            dead.chunk(chunk);
        }
    }

    /// Keeps the snapshot of an unloaded chunk that could not be encoded: the version loads
    /// take, saved again with the next round.
    pub(super) fn keep_unloaded(&mut self, snapshot: Snapshot) {
        self.encoding
            .entry(snapshot.chunk.pos)
            .or_insert_with(|| (Arc::clone(&snapshot.chunk), Arc::default(), 0));
        self.unsaved_unloaded.push(snapshot);
    }

    /// Encodes snapshots on the pool in jobs of about 1 ms; each job submits its records.
    /// `round`: captured by a save round, else the last version of unloaded chunks.
    pub(super) fn submit(&mut self, chunks: &[Snapshot], round: bool) {
        self.encode(chunks, round, false, true);
    }

    /// [`SavePipeline::submit`] of unloaded chunks; `first`: their encode jobs run before
    /// generation at once, not only above [`SaveSettings::max_unsaved_unloaded`].
    pub(super) fn submit_unloaded(&mut self, chunks: &[Snapshot], first: bool) {
        self.encode(chunks, false, first, true);
    }

    /// [`SavePipeline::submit`] of a joint save point's last changes: before generation, in
    /// jobs of a fixed number of chunks (sizing them would read every chunk on the tick).
    /// The point is published only once every earlier encode job submitted its records too
    /// ([`SaveFence::drained`]), so they come forward with it: behind generation they waited
    /// as long as players kept exploring, and no point was published meanwhile.
    pub(super) fn submit_group(&mut self, chunks: &[Snapshot]) {
        self.bring_forward();
        self.encode(chunks, true, true, false);
    }

    fn encode(&mut self, chunks: &[Snapshot], round: bool, first: bool, sized: bool) {
        if chunks.is_empty() {
            return;
        }
        // Snapshots of one chunk may be encoded in any order: they share what was submitted.
        let mut submitted = Vec::with_capacity(chunks.len());
        if let Some(saved) = &mut self.saved {
            saved.extend(chunks.iter().filter(|s| s.blocks).map(|s| s.chunk.pos));
        }
        for snapshot in chunks {
            let (newest, shared, jobs) = self
                .encoding
                .entry(snapshot.chunk.pos)
                .or_insert_with(|| (Arc::clone(&snapshot.chunk), Arc::default(), 0));
            *newest = Arc::clone(&snapshot.chunk);
            *jobs += 1;
            submitted.push(Arc::clone(shared));
            if !round {
                self.unloaded_bytes += snapshot.chunk.chunk.heap_bytes();
            }
        }
        // Saving is due anyway; above the limit it goes first, so memory stays bounded.
        let urgent = first || (!round && self.unloaded_bytes > self.settings.max_unsaved_unloaded);
        let per_job = self.slots.codec.chunks_per_job().max(1);
        let priority = if urgent {
            FIRST
        } else {
            job_priority(MAX_LEVEL + 1 + NOT_URGENT, MAX_LEVEL + 1, 0)
        };
        self.release_held();
        let mut start = 0;
        while start < chunks.len() {
            let mut end = start;
            let mut bytes = 0;
            while end < chunks.len() && end - start < per_job {
                if !sized {
                    end += 1;
                    continue;
                }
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
            if self.fence.holding() {
                self.held.push((priority, job));
            } else {
                self.start(priority, job);
            }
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

/// Runs an encoder; a panic in it is an error of its chunk, and the job goes on.
fn attempt<T>(encode: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(encode))
        .unwrap_or_else(|_| Err(io::Error::other("the chunk cannot be encoded")))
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
                match attempt(|| codec.encode(&packed(chunk))) {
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
                    match attempt(|| codec.encode_entities(chunk)) {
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
                    match attempt(|| codec.encode_poi(chunk)) {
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

/// Storage sees packed blocks only: a dense chunk captured from a live one is packed here, on
/// the pool, into a copy (the live chunk stays as it is).
pub(super) fn packed(chunk: &Arc<ProtoChunk>) -> std::borrow::Cow<'_, Arc<ProtoChunk>> {
    if !chunk.chunk.is_dense() {
        return std::borrow::Cow::Borrowed(chunk);
    }
    let mut copy = ProtoChunk::clone(chunk);
    copy.chunk.pack_blocks();
    std::borrow::Cow::Owned(Arc::new(copy))
}
