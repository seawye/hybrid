//! Per-dimension read-through index. Only writes still in the mailbox or retained for
//! retry hold record bytes in memory. Encoding workers never do file I/O.
use super::{
    Arc, AtomicUsize, Blob, ChunkPos, FxHashMap, Journal, Key, Mutex, Ordering, Path, RecordMeta,
    RegionStore, StoreOp, StoreResult, Stream, WorldFormat, blocking, invalid, io, lock, record,
};
use crate::writer::FileWriter;
use hybrid_chunk::store::{CompletionTarget, Token};
use hybrid_platform::thread::Inbox;
use std::sync::MutexGuard;

type Slot = (Stream, ChunkPos);
type Value = Option<(RecordMeta, Arc<[u8]>)>;

enum Version {
    Queued(Arc<Value>),
    Written(Blob),
}

pub(crate) struct Stage {
    pub(super) store: RegionStore,
    dir: Arc<Path>,
    pub(super) dimension: String,
    index: Mutex<FxHashMap<Slot, Version>>,
    /// New versions, oldest last. The encoders queue them at the idle priority, so they never
    /// take `index`: a tick reading through it would wait for one preempted there.
    queued: Inbox<(Slot, Arc<Value>)>,
    bytes: AtomicUsize,
}

#[derive(Clone)]
pub(crate) struct Staging {
    stage: Arc<Stage>,
    writer: FileWriter,
    journal: Arc<Journal>,
}

impl Staging {
    pub fn new(
        store: RegionStore,
        writer: &FileWriter,
        dir: &Path,
        dimension: &str,
    ) -> io::Result<Option<Self>> {
        let Some(journal) = writer.journal() else {
            return Ok(None);
        };
        let rel = dir.strip_prefix(&journal.base).map_err(io::Error::other)?;
        record::check_dir(rel)?;
        super::checked(&journal.base, rel)?;
        let stage = Arc::new(Stage {
            store,
            dir: rel.into(),
            dimension: dimension.to_owned(),
            index: Mutex::default(),
            queued: Inbox::default(),
            bytes: 0.into(),
        });
        Ok(Some(Self {
            stage,
            writer: writer.clone(),
            journal: journal.clone(),
        }))
    }

    pub fn backlog(&self) -> usize {
        self.stage.bytes.load(Ordering::Relaxed)
    }

    pub fn submit(
        &self,
        op: &StoreOp,
        format: WorldFormat,
        token: Token,
        index: usize,
        to: &CompletionTarget,
    ) -> bool {
        let key = op.key();
        let slot = (key.stream, key.pos);
        let value = match op {
            StoreOp::Put { meta, bytes, .. } => Some((*meta, bytes.clone())),
            StoreOp::Delete(_) => None,
            StoreOp::Get(_) | StoreOp::Meta(_) => {
                let mut displaced = Vec::new();
                let map = self.stage.index(&mut displaced);
                let meta_only = matches!(op, StoreOp::Meta(_));
                let result = match map.get(&slot) {
                    None => return false,
                    Some(Version::Queued(v)) => match &**v {
                        None => StoreResult::Missing,
                        Some((meta, _)) if meta_only => StoreResult::Meta(*meta),
                        Some((meta, b)) => StoreResult::Record(*meta, b.clone()),
                    },
                    Some(Version::Written(b)) if b.len == 0 => StoreResult::Missing,
                    Some(Version::Written(b)) if meta_only => StoreResult::Meta(b.meta),
                    Some(Version::Written(b)) => {
                        let (b, to) = (b.clone(), to.clone());
                        drop(map);
                        self.writer.submit_record(move || {
                            to.post(
                                token,
                                index,
                                match b.read() {
                                    Ok(bytes) => StoreResult::Record(b.meta, bytes.into()),
                                    Err(e) => StoreResult::Failed(e),
                                },
                            );
                        });
                        return true;
                    }
                };
                drop(map);
                to.post(token, index, result);
                return true;
            }
        };
        let value = Arc::new(value);
        let size = value.as_ref().as_ref().map_or(0, |(_, b)| b.len());
        let stage = self.stage.clone();
        let writer = self.writer.clone();
        let journal = self.journal.clone();
        let to = to.clone();
        stage.bytes.fetch_add(size, Ordering::Relaxed);
        stage.queued.push((slot, value.clone()));
        self.writer.submit_record(move || {
            let tag = format!(
                "journal:{}:{:?}:{}:{}",
                stage.dir.display(),
                slot.0,
                slot.1.x,
                slot.1.z
            );
            let owner = stage.clone();
            let result = writer.stage_or_keep(tag, move || {
                let (meta, bytes) = value
                    .as_ref()
                    .as_ref()
                    .map_or((RecordMeta::default(), &[][..]), |(m, b)| (*m, &b[..]));
                let key = Key::Region(owner.dir.clone(), format, slot.0, slot.1);
                let blob = journal.put(key, meta, bytes, Some(&owner))?;
                let mut displaced = Vec::new();
                let mut pending = owner.index(&mut displaced);
                if matches!(pending.get(&slot),Some(Version::Queued(p)) if Arc::ptr_eq(p,&value)) {
                    displaced.extend(pending.insert(slot, Version::Written(blob)));
                }
                drop(pending);
                Ok(())
            });
            stage.bytes.fetch_sub(size, Ordering::Relaxed);
            to.post(
                token,
                index,
                result.map_or_else(StoreResult::Failed, |()| StoreResult::Done),
            );
        });
        true
    }

    pub fn commit(&self, round: u64, to: CompletionTarget) {
        let journal = self.journal.clone();
        self.writer
            .submit(move || to.post_commit(round, journal.sync()));
    }
}

impl Stage {
    /// The index with every queued version. Replaced versions go to `displaced`, which the
    /// caller drops after the lock: the last handle of a retired log closes the file.
    fn index(&self, displaced: &mut Vec<Version>) -> MutexGuard<'_, FxHashMap<Slot, Version>> {
        let mut map = lock(&self.index);
        let mut fresh = Vec::new();
        self.queued.drain(|v| fresh.push(v));
        for (slot, value) in fresh.into_iter().rev() {
            displaced.extend(map.insert(slot, Version::Queued(value)));
        }
        map
    }

    pub(super) fn forget(&self, key: Slot, installed: &Blob) {
        let mut displaced = Vec::new();
        let mut map = self.index(&mut displaced);
        if matches!(map.get(&key),Some(Version::Written(b)) if b.same(installed)) {
            displaced.extend(map.remove(&key));
        }
        drop(map);
    }

    /// Reads this version from its copy `blob` from now on, so the log it was in can go.
    pub(super) fn rehome(&self, key: Slot, blob: &Blob) {
        let mut displaced = Vec::new();
        let mut map = self.index(&mut displaced);
        if let Some(version) = map.get_mut(&key)
            && matches!(version, Version::Written(b) if b.same(blob))
        {
            displaced.push(std::mem::replace(version, Version::Written(blob.clone())));
        }
        drop(map);
    }

    pub(super) fn apply(&self, ops: Vec<StoreOp>) -> io::Result<()> {
        for result in blocking::run(&self.store, ops) {
            match result {
                StoreResult::Done => {}
                StoreResult::Failed(e) => return Err(e),
                _ => return Err(invalid()),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{IoPool, StoreSettings};
    use hybrid_chunk::store::{Completion, DimensionId, RecordKey};
    use std::time::Duration;

    /// Encoders queue records at the idle priority: one must never wait for the index lock
    /// a tick holds while it reads, or the tick waits for it once it is preempted there.
    #[test]
    fn records_never_wait_for_the_index_lock() {
        let base = std::env::temp_dir().join(format!("hybrid-stage-{}", std::process::id()));
        let level = base.join("world");
        let dir = level.join("dimensions/minecraft/overworld");
        hybrid_platform::fs::create_dir_all(&dir).unwrap();
        let pool = IoPool::new(1).unwrap();
        let mut writer = FileWriter::start().unwrap();
        writer.enable_journal(&base, &level);
        let store = RegionStore::new(
            dir.clone(),
            WorldFormat::Anvil,
            StoreSettings::default(),
            pool.clone(),
        );
        let staging = Staging::new(store, &writer, &dir, "minecraft:overworld")
            .unwrap()
            .unwrap();
        let key = RecordKey::chunk(DimensionId(0), ChunkPos::new(3, 4));
        let bytes: Arc<[u8]> = Arc::from(&[0u8, 7, 7, 7][..]);
        let put = StoreOp::Put {
            key,
            meta: RecordMeta::default(),
            bytes: bytes.clone(),
        };
        let (to, inbox) = CompletionTarget::channel();
        let held = lock(&staging.stage.index);
        let (queued, wait) = std::sync::mpsc::channel();
        let encoder = staging.clone();
        let target = to.clone();
        hybrid_platform::thread::named("stage test".to_owned())
            .spawn(move || {
                encoder.submit(&put, WorldFormat::Anvil, Token(0), 0, &target);
                queued.send(()).unwrap();
            })
            .unwrap();
        assert!(wait.recv_timeout(Duration::from_secs(10)).is_ok());
        drop(held);
        assert!(matches!(
            inbox.recv(),
            Ok(Completion::Op {
                result: StoreResult::Done,
                ..
            })
        ));
        assert!(staging.submit(&StoreOp::Get(key), WorldFormat::Anvil, Token(1), 0, &to));
        assert!(matches!(
            inbox.recv(),
            Ok(Completion::Op { result: StoreResult::Record(_, b), .. }) if b == bytes
        ));
        drop(staging);
        pool.shutdown();
        hybrid_platform::fs::remove_dir_all(&base).unwrap();
    }
}
