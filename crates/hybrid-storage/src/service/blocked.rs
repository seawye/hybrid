//! Shared by the dimension's file owner and decoder. Once a stream is
//! unreadable, even raw operations (including trim) must respect the lock.

use hybrid_base::{
    ChunkPos,
    hash::{FxHashMap, FxHashSet},
};
use std::{
    io,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Default, Debug)]
pub(crate) struct Blocked {
    any: AtomicBool,
    chunks: Mutex<FxHashMap<ChunkPos, String>>,
    regions: Mutex<FxHashMap<(i32, i32), String>>,
    /// Chunks with changes that were not written over their unreadable records.
    unsaved: Mutex<FxHashSet<ChunkPos>>,
}

impl Blocked {
    pub(crate) fn chunk(&self, pos: ChunkPos, error: &io::Error) {
        super::lock(&self.chunks)
            .entry(pos)
            .or_insert_with(|| error.to_string());
        self.any.store(true, Ordering::Release);
    }

    pub(super) fn region(&self, region: (i32, i32), error: &io::Error) {
        super::lock(&self.regions)
            .entry(region)
            .or_insert_with(|| error.to_string());
        self.any.store(true, Ordering::Release);
    }

    /// A change of the chunk is not stored, so that its unreadable record or file stays as it
    /// is. Returns how many chunks that concerns, if this one is new.
    pub(super) fn refuse(&self, pos: ChunkPos) -> Option<usize> {
        let mut unsaved = super::lock(&self.unsaved);
        unsaved.insert(pos).then_some(unsaved.len())
    }

    pub(super) fn check(&self, pos: ChunkPos) -> io::Result<()> {
        if self.any.load(Ordering::Acquire) {
            if let Some(reason) = super::lock(&self.regions).get(&pos.region()) {
                return Err(io::Error::new(io::ErrorKind::InvalidData, reason.clone()));
            }
            if let Some(reason) = super::lock(&self.chunks).get(&pos) {
                return Err(io::Error::new(io::ErrorKind::InvalidData, reason.clone()));
            }
        }
        Ok(())
    }
}

pub(crate) fn retry<T>(mut read: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..2 {
        match read() {
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::Interrupted
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::WouldBlock
                ) => {}
            result => return result,
        }
    }
    read()
}

pub(super) fn permanent(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::InvalidData | io::ErrorKind::Unsupported | io::ErrorKind::UnexpectedEof
    )
}

use super::{OpenFile, StoreInner, WriteJob};
impl StoreInner {
    pub(super) fn write_batch(
        &self,
        region: &mut Option<OpenFile>,
        open_error: Option<&io::Error>,
        writes: Vec<WriteJob>,
        pos_of: impl Fn(usize) -> ChunkPos,
        error: impl Fn(&io::Error) -> io::Error,
    ) -> Vec<(usize, u64, io::Result<()>)> {
        let mut written: Vec<(usize, u64, io::Result<()>)> = Vec::with_capacity(writes.len());
        for (slot, seq, record) in writes {
            if let Err(e) = self.check(pos_of(slot)) {
                written.push((slot, seq, Err(e)));
                continue;
            }
            let result = match (&mut *region, &record, open_error) {
                (_, _, Some(e)) => Err(error(e)),
                (Some(region), Some((meta, record)), None) => {
                    region.write(pos_of(slot), *meta, record)
                }
                (Some(region), None, None) => region.delete(pos_of(slot)),
                (None, _, None) => Ok(()),
            };
            written.push((slot, seq, result));
        }
        written
    }
}
