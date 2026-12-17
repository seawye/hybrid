//! Compaction of one region file ([`ChunkStore::compact`], trims): removed records
//! leave free space inside a file that neither format gives back to the disk. The file is
//! taken from the store like an IO thread takes it, its records are copied into a new file
//! next to it, which is synced, read back and compared, and only then renamed over the old
//! one. A crash leaves the old or the new file, both complete; ops that arrive meanwhile wait
//! and run on the new file.

use hybrid_platform::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};

use hybrid_base::ChunkPos;
use hybrid_chunk::store::{RecordMeta, Stream};

use super::{OpenFile, StoreInner, Work, lock};
use crate::format::WorldFormat;
use crate::region;

/// Records longer than this go to an external file in Anvil (`c.<x>.<z>.mcc`); regions with
/// one are not compacted, their external files stay as they are.
const MAX_INLINE: usize = 255 * 4096 - 5;

/// What a rewrite left: the file to keep open (`None`: there is none), its bytes before and
/// after.
type Rewritten = (Option<OpenFile>, u64, u64);

impl StoreInner {
    /// Compacts the file of `region` in `stream` ([`ChunkStore::compact`]).
    pub(super) fn compact(
        self: &Arc<Self>,
        stream: Stream,
        region: (i32, i32),
    ) -> io::Result<(u64, u64)> {
        let fk = (stream, region.0, region.1);
        if let Some(routes) = &self.routes {
            routes.check(region)?;
        }
        let shard = self.shard(fk);
        let held = {
            let mut state = lock(&shard.state);
            while state.files.get(&fk).is_some_and(|f| f.busy) {
                state = shard
                    .idle
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            let file = state.files.entry(fk).or_default();
            file.busy = true;
            file.region.take()
        };
        let was_open = held.is_some();
        let path = self.path(fk);
        let result = rewrite(
            self.format_for(fk),
            self.settings.sync,
            &path,
            region,
            held,
            self.routes.is_some(),
        );
        let mut state = lock(&shard.state);
        #[allow(
            clippy::expect_used,
            reason = "a busy file stays in the table until its worker clears `busy`"
        )]
        let file = state
            .files
            .get_mut(&fk)
            .expect("a busy file stays in the table");
        file.busy = false;
        let (region_file, outcome) = match result {
            Ok((region_file, before, after)) => {
                // Everything the old file held is durable in the new one.
                file.dirty = false;
                (region_file, Ok((before, after)))
            }
            Err((region_file, e)) => (region_file, Err(e)),
        };
        let base = ChunkPos::new(region.0 * 32, region.1 * 32);
        file.missing = region_file.is_none() && outcome.is_ok();
        file.present = region_file.as_ref().map(|r| Box::new(r.present(base)));
        match (was_open, region_file.is_some()) {
            (true, false) => {
                self.open.fetch_sub(1, Ordering::Relaxed);
            }
            (false, true) => {
                self.open.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        }
        file.region = region_file;
        let requeue = (file.has_work() && file.queued.is_none()).then(|| file.best_priority());
        if let Some(priority) = requeue {
            file.queued = Some(priority);
        }
        drop(state);
        shard.idle.notify_all();
        if let Some(priority) = requeue {
            self.pool.push(priority, Work::File(Arc::clone(self), fk));
        }
        outcome
    }
}

/// Rewrites the file at `path` with the records `held` (or the file on disk) holds. On an
/// error the old file stays and is handed back open.
#[allow(
    clippy::result_large_err,
    reason = "the open file goes back to the store; one call per region"
)]
fn rewrite(
    format: WorldFormat,
    sync: bool,
    path: &Path,
    region: (i32, i32),
    held: Option<OpenFile>,
    keep_empty: bool,
) -> Result<Rewritten, (Option<OpenFile>, io::Error)> {
    let old = match held {
        Some(old) => old,
        None => match OpenFile::open(format, path, false) {
            Ok(Some(old)) => old,
            Ok(None) => return Ok((None, 0, 0)),
            Err(e) => return Err((None, e)),
        },
    };
    let before = fs::metadata(path).map_or(0, |m| m.len());
    let records = match read_all(&old, region) {
        Ok(Some(records)) => records,
        // An oversized record: the file stays as it is.
        Ok(None) => return Ok((Some(old), before, before)),
        Err(e) => return Err((Some(old), e)),
    };
    let tmp = crate::files::with_suffix(path, ".compact.tmp");
    if tmp.try_exists().unwrap_or(true) {
        return Err((
            Some(old),
            io::Error::other(format!("{} already exists", tmp.display())),
        ));
    }
    if records.is_empty() && !keep_empty {
        drop(old);
        return match fs::remove_file(path).and_then(|()| crate::files::sync_parent(path)) {
            Ok(()) => Ok((None, before, 0)),
            Err(e) => Err((OpenFile::open(format, path, false).ok().flatten(), e)),
        };
    }
    if let Err(e) = write_copy(format, &tmp, &records) {
        let _ = fs::remove_file(&tmp);
        return Err((Some(old), e));
    }
    // The new file is complete and durable: it replaces the old one.
    drop(old);
    if let Err(e) = fs::rename(&tmp, path).and_then(|()| crate::files::sync_parent(path)) {
        let _ = fs::remove_file(&tmp);
        return Err((OpenFile::open(format, path, false).ok().flatten(), e));
    }
    let reopened = match OpenFile::open(format, path, false) {
        Ok(Some(mut file)) => {
            if sync && let OpenFile::Anvil(region) = &mut file {
                region.order_writes();
            }
            Some(file)
        }
        Ok(None) => None,
        Err(e) => return Err((None, e)),
    };
    let after = fs::metadata(path).map_or(0, |m| m.len());
    Ok((reopened, before, after))
}

/// A record of a region file: its chunk, metadata and bytes.
type Stored = (ChunkPos, RecordMeta, Vec<u8>);

/// Every record of a file; `None` if one is too long to be kept inline.
fn read_all(file: &OpenFile, region: (i32, i32)) -> io::Result<Option<Vec<Stored>>> {
    let base = ChunkPos::new(region.0 * 32, region.1 * 32);
    let bits = file.present(base);
    let wanted: Vec<usize> = (0..1024)
        .filter(|slot| {
            bits.get(slot / 64)
                .is_some_and(|w| w & (1 << (slot % 64)) != 0)
        })
        .collect();
    let mut read = Vec::with_capacity(wanted.len());
    if let OpenFile::Own(file) = file
        && file.batch_len(wanted.iter().copied()) < wanted.len()
    {
        return Ok(None);
    }
    file.read_many(region, &wanted, &[], &mut read);
    let mut out = Vec::with_capacity(read.len());
    for r in read {
        let pos = slot_pos(base, r.slot);
        let Some(bytes) = r.record? else {
            continue;
        };
        if bytes.len() > MAX_INLINE {
            return Ok(None);
        }
        out.push((pos, r.meta, bytes));
    }
    if out.len() != wanted.len() {
        return Err(io::Error::other(format!(
            "{}: {} of {} records could be read",
            file.name(),
            out.len(),
            wanted.len()
        )));
    }
    Ok(Some(out))
}

fn slot_pos(base: ChunkPos, slot: usize) -> ChunkPos {
    let x = i32::try_from(slot & 31).unwrap_or(0);
    let z = i32::try_from(slot / 32).unwrap_or(0);
    ChunkPos::new(base.x + x, base.z + z)
}

/// Writes `records` into a new file at `tmp`, syncs it and checks that it reads back the same.
fn write_copy(format: WorldFormat, tmp: &Path, records: &[Stored]) -> io::Result<()> {
    let mut file = OpenFile::open(format, tmp, true)?
        .ok_or_else(|| io::Error::other(format!("{} was not created", tmp.display())))?;
    for (pos, meta, bytes) in records {
        file.write(*pos, *meta, bytes)?;
    }
    file.commit(true)?;
    drop(file);
    let check = OpenFile::open(format, tmp, false)?
        .ok_or_else(|| io::Error::other(format!("{} is gone", tmp.display())))?;
    for (pos, meta, bytes) in records {
        let mut read = Vec::with_capacity(1);
        check.read_many(pos.region(), &[region::slot(*pos)], &[], &mut read);
        let same = read
            .pop()
            .filter(|r| format == WorldFormat::Anvil || r.meta == *meta)
            .and_then(|r| r.record.ok().flatten())
            .is_some_and(|got| got == *bytes);
        if !same {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("chunk {pos:?} reads back differently from the compacted copy"),
            ));
        }
    }
    Ok(())
}
