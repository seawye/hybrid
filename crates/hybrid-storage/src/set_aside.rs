//! What does not fit into a record ([`MAX_RECORD`](crate::compression::MAX_RECORD)) or cannot
//! be written with it is set aside: it goes to a file of its own, as gzip-compressed NBT, and the
//! rest of the record is saved. So one container never keeps its chunk, and one item never its
//! player, from being saved.
//!
//! In its place the record keeps a [`mark`] with the hash of the content. Reading the record
//! puts the content of exactly that hash back, so it is as much a part of the record as if it
//! was stored in it: it is in the world once, whichever version of the record a crash leaves.
//! A file without a mark in a record is never read, and a mark never reaches the live world.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use hybrid_base::hash::FxHashMap;
use hybrid_nbt::read::{Budget, Cursor};
use hybrid_nbt::write::stored_len;
use hybrid_nbt::{Compound, List, Tag, TagType};
use hybrid_platform::time::{Duration, Instant};

use crate::compression::MAX_RECORD;
use crate::files;

/// Largest sum of values written into one record: room for everything around them.
pub(crate) const MAX_VALUES: usize = MAX_RECORD - (64 << 20);

/// How often the same file is told again while it changes.
const TELL_EVERY: Duration = Duration::from_mins(10);

/// The key of a [`mark`] in a stored record, and the id of an entity that only holds one.
pub(crate) const MARK: &str = "hybrid:set_aside";

/// What a record holds under [`MARK`] in place of the content with `hash`: the hash and the
/// data version the content was written with.
pub(crate) fn mark(hash: u64) -> Compound {
    Compound::new()
        .with("Hash", hash.cast_signed())
        .with("DataVersion", hybrid_data::version::DATA_VERSION)
}

/// The mark in the stored value `nbt` (a compound in network form): its hash and data version.
/// Marked values are small, so no other one is read.
pub(crate) fn mark_in(nbt: &[u8]) -> Option<(u64, i64)> {
    if nbt.len() > 1024 || !nbt.windows(MARK.len()).any(|w| w == MARK.as_bytes()) {
        return None;
    }
    let mut input = nbt;
    match hybrid_nbt::read::read_network(&mut input, &mut Budget::record(nbt.len())) {
        Ok(Some(Tag::Compound(value))) => parse_mark(value.get(MARK)?),
        _ => None,
    }
}

/// The hash and data version of a [`mark`].
pub(crate) fn parse_mark(mark: &Tag) -> Option<(u64, i64)> {
    let mark = mark.as_compound()?;
    let hash = mark.get("Hash")?.as_i64()?.cast_unsigned();
    Some((hash, crate::datafix::data_version(mark)))
}

/// The folder of the values set aside.
#[derive(Debug)]
pub(crate) struct SetAside {
    dir: PathBuf,
    /// The folder was there or something was written: a record may hold a mark.
    used: AtomicBool,
    /// The content last written to each file, and when that was told.
    written: Mutex<FxHashMap<String, (u64, Instant)>>,
}

impl SetAside {
    pub(crate) fn new(dir: PathBuf) -> Self {
        SetAside {
            used: dir.is_dir().into(),
            dir,
            written: Mutex::default(),
        }
    }

    /// Whether a record may hold a mark.
    pub(crate) fn used(&self) -> bool {
        self.used.load(Ordering::Acquire)
    }

    /// The content with `hash` that [`SetAside::write`] wrote for `name`, from its file or the
    /// previous version of it (the record on the disk may be the one before the last write);
    /// `None` if neither holds it. An error if the disk or the memory does not allow to read it
    /// now.
    pub(crate) fn read(&self, name: &str, hash: u64) -> io::Result<Option<Vec<u8>>> {
        let path = self.dir.join(format!("{name}.nbt"));
        for path in [files::with_suffix(&path, "_old"), path] {
            let bytes = match files::read_limited(&path, u64::MAX) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            let mut nbt = match crate::compression::gunzip_any(&bytes) {
                Ok(nbt) => nbt,
                Err(e) if e.kind() == io::ErrorKind::OutOfMemory => return Err(e),
                Err(_) => continue,
            };
            // The file form has a root name.
            if nbt.len() < 3 {
                continue;
            }
            nbt.drain(1..3);
            if twox_hash::XxHash3_64::oneshot(&nbt) == hash {
                return Ok(Some(nbt));
            }
        }
        log::error!(
            "The content of {name} is missing: it was set aside, but {} does not hold it",
            path_text(&self.dir, name)
        );
        Ok(None)
    }

    /// Writes `nbt` (a compound in network form) to `<name>.nbt`, keeping the previous one as
    /// `_old`; nothing if the file holds it already. `what` tells the owner what it is. Returns
    /// the hash for its [`mark`].
    pub(crate) fn write(&self, name: &str, what: &str, nbt: &[u8]) -> io::Result<u64> {
        let hash = twox_hash::XxHash3_64::oneshot(nbt);
        let mut written = self.written.lock().unwrap_or_else(PoisonError::into_inner);
        let last = written.get(name).copied();
        let path = self.dir.join(format!("{name}.nbt"));
        if last.is_some_and(|(content, _)| content == hash) && path.exists() {
            return Ok(hash);
        }
        let (kind, payload) = nbt
            .split_first()
            .ok_or_else(|| io::Error::from(io::ErrorKind::UnexpectedEof))?;
        // Not `Compression::compress`: a single value may be larger than a record.
        let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        // The file form has a root name.
        out.write_all(&[*kind, 0, 0])?;
        out.write_all(payload)?;
        files::write_atomic(&path, &out.finish()?, path.exists())?;
        // Durable before the record that refers to it.
        files::sync_parent(&path)?;
        self.used.store(true, Ordering::Release);
        let now = hybrid_platform::time::now();
        let mut told = last.map_or(now, |(_, told)| told);
        if last.is_none() || now.saturating_duration_since(told) >= TELL_EVERY {
            told = now;
            log::error!(
                "{what} does not fit into its record: its content ({} MiB) is saved in {} and \
                 comes back when it is loaded again. Keep this file with the world, and split the \
                 content up",
                nbt.len() >> 20,
                path.display()
            );
        }
        written.insert(name.to_owned(), (hash, told));
        Ok(hash)
    }
}

fn path_text(dir: &Path, name: &str) -> String {
    dir.join(format!("{name}.nbt")).display().to_string()
}

/// The largest of `sizes` to leave out so that the rest is at most `limit` together.
pub(crate) fn largest_over(sizes: &[usize], limit: usize) -> Vec<usize> {
    let mut total = sizes.iter().fold(0_usize, |a, b| a.saturating_add(*b));
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(sizes.get(i).copied().unwrap_or(0)));
    let mut out = Vec::new();
    for i in order {
        if total <= limit {
            break;
        }
        total = total.saturating_sub(sizes.get(i).copied().unwrap_or(0));
        out.push(i);
    }
    out
}

/// The UUID of an entity in network form, as a file name.
pub(crate) fn entity_name(nbt: &[u8]) -> Option<String> {
    entity_uuid(nbt).map(crate::player_data::uuid_string)
}

/// The UUID of an entity in network form.
pub(crate) fn entity_uuid(nbt: &[u8]) -> Option<u128> {
    let mut budget = Budget::record(nbt.len());
    let mut cursor = Cursor::new(nbt.get(1..)?, &mut budget);
    cursor.enter_compound().ok()?;
    while let Some((ty, name)) = cursor.entry().ok()? {
        let value = cursor.skip(ty).ok()?;
        if name == b"UUID" && ty == TagType::IntArray {
            let bytes: [u8; 16] = value.get(4..20)?.try_into().ok()?;
            return Some(u128::from_be_bytes(bytes));
        }
    }
    None
}

/// Takes the largest values (elements of its lists, entries of its compounds, else whole
/// entries) out of `data` until it fits `limit`; returns them under their names.
pub(crate) fn split(data: &mut Compound, limit: usize) -> Option<Compound> {
    let mut parts: Vec<(String, Part, usize)> = Vec::new();
    for (name, value) in data.iter() {
        match value {
            Tag::List(List(items)) => parts.extend(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| (name.to_string(), Part::Item(i), stored_len(item))),
            ),
            Tag::Compound(entries) => parts.extend(entries.iter().map(|(entry, item)| {
                (
                    name.to_string(),
                    Part::Entry(entry.to_string()),
                    stored_len(item),
                )
            })),
            value => parts.push((name.to_string(), Part::Whole, stored_len(value))),
        }
    }
    let sizes: Vec<usize> = parts.iter().map(|p| p.2).collect();
    let mut taken = largest_over(&sizes, limit);
    if taken.is_empty() {
        return None;
    }
    // Later elements of a list first, so the earlier ones keep their place.
    taken.sort_unstable();
    let mut out = Compound::new();
    for index in taken.into_iter().rev() {
        let Some((name, part, _)) = parts.get(index) else {
            continue;
        };
        let value = match part {
            Part::Whole => {
                if let Some(value) = data.remove(name) {
                    out.insert(name.as_str(), value);
                }
                continue;
            }
            Part::Item(i) => match data.get_mut(name) {
                Some(Tag::List(List(items))) if *i < items.len() => items.remove(*i),
                _ => continue,
            },
            Part::Entry(entry) => match data.get_mut(name) {
                Some(Tag::Compound(entries)) => match entries.remove(entry) {
                    Some(value) => Tag::Compound(Compound::new().with(entry.as_str(), value)),
                    None => continue,
                },
                _ => continue,
            },
        };
        match out.get_mut(name) {
            Some(Tag::List(List(items))) => items.push(value),
            _ => out.insert(name.as_str(), List(vec![value])),
        }
    }
    Some(out)
}

/// Puts what [`split`] took out of `data` back.
pub(crate) fn merge(data: &mut Compound, aside: &Compound) {
    for (name, value) in aside.iter() {
        match (data.get_mut(name), value) {
            (Some(Tag::List(List(items))), Tag::List(List(taken))) => {
                items.extend(taken.iter().rev().cloned());
            }
            (Some(Tag::Compound(entries)), Tag::List(List(taken))) => {
                for (entry, value) in taken
                    .iter()
                    .filter_map(Tag::as_compound)
                    .flat_map(Compound::iter)
                {
                    entries.insert(entry, value.clone());
                }
            }
            (_, value) => data.insert(name, value.clone()),
        }
    }
}

enum Part {
    Whole,
    Item(usize),
    Entry(String),
}

/// `path` as the folder of what is set aside next to it.
pub(crate) fn folder(path: &Path) -> PathBuf {
    path.join("set-aside")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_largest_values_leave_until_the_rest_fits() {
        assert_eq!(largest_over(&[1, 9, 5], 20), Vec::<usize>::new());
        assert_eq!(largest_over(&[1, 9, 5], 14), [1]);
        assert_eq!(largest_over(&[1, 9, 5], 3), [1, 2]);

        let bytes = |n: usize| Tag::ByteArray(vec![0; n]);
        let mut data = Compound::new()
            .with("Inventory", List(vec![bytes(10), bytes(20), bytes(900)]))
            .with("equipment", Compound::new().with("head", bytes(800)))
            .with("Health", 20);
        let whole = data.clone();
        let out = split(&mut data, 500).unwrap();
        assert_eq!(
            data.get("Inventory"),
            Some(&Tag::List(List(vec![bytes(10), bytes(20)])))
        );
        assert_eq!(data.get("Health"), Some(&Tag::Int(20)));
        assert_eq!(
            out.get("Inventory"),
            Some(&Tag::List(List(vec![bytes(900)])))
        );
        assert_eq!(
            out.get("equipment"),
            Some(&Tag::List(List(vec![Tag::Compound(
                Compound::new().with("head", bytes(800))
            )])))
        );
        assert!(split(&mut data, 500).is_none());
        merge(&mut data, &out);
        assert_eq!(data, whole);
    }
}
