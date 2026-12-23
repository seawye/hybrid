//! Asks a world's store how far its chunks are generated, for work that skips finished chunks
//! without loading them (pregeneration, plugin requests without generation).
//!
//! A store that keeps the status next to its records answers from that ([`StoreOp::Meta`]).
//! For one that does not ([`RecordMeta::STATUS_UNKNOWN`]: Anvil), the records are read, at most
//! [`MAX_RECORDS`] at a time, and jobs on the compute pool read their status
//! ([`ChunkCodec::stored_status`]). The world thread only hands on answers; each one wakes it
//! ([`Chunks::inbox_waker`]).

use std::collections::VecDeque;
use std::fmt;
use std::io;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_chunk::ChunkStatus;
use hybrid_chunk::slots::{
    ChunkCodec, ChunkStore, Completion, CompletionTarget, DimensionId, InboxWaker, Priority,
    RecordKey, RecordMeta, StoreOp, StoreResult, Token,
};
use hybrid_platform::thread::mailbox;

use super::order::{job_priority, urgency};
use super::{Chunks, Executor, FULL_LEVEL, guard};

/// Records read for their status and not judged yet, at most: about 2 MiB.
const MAX_RECORDS: usize = 256;

/// Records whose status one job reads (about 0.1 ms each).
const RECORDS_PER_JOB: usize = 8;

/// What the store holds of a chunk: the status up to which it is generated, `None` if it was
/// never saved, the error if its record cannot be read.
pub type StoredStatus = io::Result<Option<ChunkStatus>>;

/// A looked up chunk with the caller's number for it.
type Asked = (u64, ChunkPos);

/// A record read for its status.
type Unjudged = (Asked, RecordMeta, Arc<[u8]>);

/// The status lookups of one user in one world, owned by the world's thread.
pub struct StoredStatuses {
    store: Arc<dyn ChunkStore>,
    codec: Arc<dyn ChunkCodec>,
    executor: Arc<dyn Executor>,
    dimension: DimensionId,
    priority: Priority,
    target: CompletionTarget,
    results: Receiver<Completion>,
    /// The answers of the jobs: the workers run at the idle priority, so they must not hold a
    /// lock the world thread takes.
    judged_tx: mailbox::Sender<(u64, StoredStatus)>,
    judged: mailbox::Receiver<(u64, StoredStatus)>,
    waker: InboxWaker,
    next_token: u64,
    /// The batches at the store: their chunks and how many are unanswered.
    batches: FxHashMap<u64, (Vec<Asked>, usize)>,
    /// The store gave a chunk without its status: the next ones are read at once, since asking
    /// first reads the same sectors twice.
    reads: bool,
    /// Chunks whose records are to be read.
    to_read: VecDeque<Asked>,
    /// Records being read or judged.
    records: usize,
}

impl fmt::Debug for StoredStatuses {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoredStatuses")
            .field("batches", &self.batches.len())
            .field("to_read", &self.to_read.len())
            .field("records", &self.records)
            .finish_non_exhaustive()
    }
}

impl StoredStatuses {
    /// Lookups in the store of `chunks`, whose reads have `priority`.
    pub fn new(chunks: &Chunks, priority: Priority) -> StoredStatuses {
        let waker = chunks.inbox_waker();
        let (target, results) = CompletionTarget::with_waker(Arc::clone(&waker));
        let (judged_tx, judged) = mailbox::channel();
        StoredStatuses {
            store: Arc::clone(&chunks.slots.store),
            codec: Arc::clone(&chunks.slots.codec),
            executor: Arc::clone(&chunks.slots.executor),
            dimension: chunks.settings.save.dimension,
            priority,
            target,
            results,
            judged_tx,
            judged,
            waker,
            next_token: 0,
            batches: FxHashMap::default(),
            reads: false,
            to_read: VecDeque::new(),
            records: 0,
        }
    }

    /// Looks up chunks, each with a number of the caller's that comes back with its answer in
    /// [`StoredStatuses::poll`].
    pub fn look_up(&mut self, chunks: Vec<(u64, ChunkPos)>) {
        if self.reads {
            self.to_read.extend(chunks);
            self.read_records();
        } else {
            self.submit(chunks, StoreOp::Meta);
        }
    }

    /// Hands the answers since the last call to `answer`; every chunk gets exactly one.
    pub fn poll(&mut self, mut answer: impl FnMut(u64, StoredStatus)) {
        let mut unjudged: Vec<Unjudged> = Vec::new();
        while let Ok(completion) = self.results.try_recv() {
            let Completion::Op {
                token,
                index,
                result,
            } = completion
            else {
                continue;
            };
            let Some((chunks, left)) = self.batches.get_mut(&token.0) else {
                continue;
            };
            let Some(&asked) = chunks.get(index) else {
                continue;
            };
            *left = left.saturating_sub(1);
            if *left == 0 {
                self.batches.remove(&token.0);
            }
            let status = match result {
                StoreResult::Meta(meta) => {
                    let Some(status) = known(meta) else {
                        self.reads = true;
                        self.to_read.push_back(asked);
                        continue;
                    };
                    Ok(Some(status))
                }
                StoreResult::Record(meta, bytes) => {
                    let Some(status) = known(meta) else {
                        unjudged.push((asked, meta, bytes));
                        continue;
                    };
                    Ok(Some(status))
                }
                StoreResult::Missing => Ok(None),
                StoreResult::Failed(e) => Err(e),
                StoreResult::Cancelled | StoreResult::Done => {
                    Err(io::Error::other("unexpected store result for a lookup"))
                }
            };
            if reads_records(token) {
                self.records = self.records.saturating_sub(1);
            }
            answer(asked.0, status);
        }
        while let Ok((number, status)) = self.judged.try_recv() {
            self.records = self.records.saturating_sub(1);
            answer(number, status);
        }
        self.judge(unjudged);
        self.read_records();
    }

    /// Reads the next records while fewer than [`MAX_RECORDS`] are in memory.
    fn read_records(&mut self) {
        let n = MAX_RECORDS
            .saturating_sub(self.records)
            .min(self.to_read.len());
        if n == 0 {
            return;
        }
        self.records += n;
        let next = self.to_read.drain(..n).collect();
        self.submit(next, StoreOp::Get);
    }

    fn submit(&mut self, chunks: Vec<Asked>, op: fn(RecordKey) -> StoreOp) {
        if chunks.is_empty() {
            return;
        }
        let ops: Vec<StoreOp> = chunks
            .iter()
            .map(|&(_, pos)| op(RecordKey::chunk(self.dimension, pos)))
            .collect();
        let reads = u64::from(matches!(ops.first(), Some(StoreOp::Get(_))));
        let token = self.next_token << 1 | reads;
        self.next_token = self.next_token.wrapping_add(1);
        self.batches.insert(token, (chunks, ops.len()));
        self.store
            .submit(Token(token), ops, self.priority, self.target.clone());
    }

    /// Reads the status of records on the compute pool, in the order of the loads of full
    /// chunks: behind all generation they would wait for as long as chunks are generated.
    fn judge(&self, records: Vec<Unjudged>) {
        let priority = job_priority(
            urgency(FULL_LEVEL, ChunkStatus::Empty.reach(), false),
            FULL_LEVEL,
            0,
        );
        let mut records = records.into_iter().peekable();
        while records.peek().is_some() {
            let job: Vec<Unjudged> = records.by_ref().take(RECORDS_PER_JOB).collect();
            let codec = Arc::clone(&self.codec);
            let tx = self.judged_tx.clone();
            let waker = Arc::clone(&self.waker);
            self.executor.spawn(
                priority,
                Box::new(move || {
                    for ((number, pos), meta, bytes) in job {
                        let status = guard::decode(pos, || {
                            codec.stored_status(pos, &meta, &bytes).map(Some)
                        });
                        // Nobody waits for the answers of dropped lookups.
                        if tx.send((number, status)).is_err() {
                            return;
                        }
                    }
                    waker();
                }),
            );
        }
    }
}

/// Whether a batch reads records ([`StoreOp::Get`]): those have odd tokens.
fn reads_records(token: Token) -> bool {
    token.0 % 2 == 1
}

/// The status next to a record; `None` if the store does not know it.
fn known(meta: RecordMeta) -> Option<ChunkStatus> {
    ChunkStatus::ALL.get(usize::from(meta.status)).copied()
}
