//! A redo group for the built-in player and region stores. The file writer owns the
//! open log. A marker in its queue, after all worlds supplied a consistent cut, seals it.
//! Until the rename only the live server reads staged versions. There is at most one
//! published log: its replay must finish before the next rename.
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use crate::{
    RegionStore, WorldFormat, blocking, files, player_data::uuid_string, service::OpenFile,
};
use hybrid_base::{ChunkPos, hash::FxHashMap};
use hybrid_chunk::store::{DimensionId, RecordKey, RecordMeta, StoreOp, StoreResult, Stream};
use hybrid_platform::fs::{self, File};
mod record;
use self::record::{Blob, Key, Log, invalid};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn path(level: &Path) -> PathBuf {
    level.join("hybrid/transfer.redo")
}
fn player(level: &Path, uuid: u128) -> PathBuf {
    level
        .join("players/data")
        .join(format!("{}.dat", uuid_string(uuid)))
}

fn checked(base: &Path, relative: &Path) -> io::Result<()> {
    let mut p = base.to_owned();
    for part in relative.components() {
        p.push(part);
        match fs::symlink_metadata(&p) {
            Ok(m) if m.is_symlink() => return Err(invalid()),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => break,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn write_player(level: &Path, uuid: u128, b: &Blob) -> io::Result<()> {
    let path = player(level, uuid);
    let bytes = b.read()?;
    match files::read_limited(&path, files::MAX_FILE) {
        Ok(old) if old == bytes => {}
        Ok(_) => files::write_atomic(&path, &bytes, true)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => files::write_atomic(&path, &bytes, false)?,
        Err(e) => return Err(e),
    }
    files::sync_parent(&path)
}

fn retire(p: &Path) -> io::Result<()> {
    fs::remove_file(p)?;
    files::sync_parent(p)
}

fn region_path(stream: Stream, format: WorldFormat, pos: ChunkPos) -> PathBuf {
    let (x, z) = pos.region();
    Path::new(match stream {
        Stream::Chunk => "region",
        Stream::Entities => "entities",
        Stream::Poi => "poi",
    })
    .join(format!("r.{x}.{z}.{}", format.extension()))
}

/// Finish a published group under the session lock, before layout migration, restore,
/// conversion, export or the first game read. Interrupted replay starts over from the
/// same immutable target records. Never fall back to a partial set of files.
pub fn recover(base: &Path, level: &Path) -> io::Result<()> {
    let p = path(level);
    checked(level, Path::new("hybrid/transfer.redo"))?;
    if p.try_exists()? {
        let group = Log::load(File::open(&p)?)?;
        let _locks = lock_dimensions(base, level, &group)?;
        log::info!(
            "Finishing a world recovery journal ({} records)",
            group.entries.len()
        );
        replay(base, level, &group.entries)?;
        retire(&p)?;
    }
    for ext in ["tmp", "local.tmp"] {
        let tmp = p.with_extension(ext);
        if tmp.try_exists()? {
            fs::remove_file(tmp)?;
        }
    }
    Ok(())
}

// Extra worlds may live in their own save folders. Acquire their existing
// session locks before touching any target, including nested world folders.
fn lock_dimensions(base: &Path, level: &Path, group: &Log) -> io::Result<Vec<File>> {
    let mut dirs = std::collections::BTreeSet::new();
    for key in group.entries.keys() {
        if let Key::Region(dir, ..) = key {
            dirs.insert(dir);
        }
    }
    let mut locks = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for dir in dirs {
        checked(base, dir)?;
        let mut world = false;
        for parent in dir.ancestors().filter(|p| !p.as_os_str().is_empty()) {
            let full = base.join(parent);
            if full == level {
                world = true;
                break;
            }
            if parent.ends_with("dimensions")
                && parent.parent().is_some_and(|p| !p.as_os_str().is_empty())
            {
                world = true;
            }
            let rel = parent.join("session.lock");
            checked(base, &rel)?;
            let path = base.join(rel);
            if path.try_exists()? {
                world = true;
                if seen.insert(path.clone()) {
                    let file = File::options().write(true).open(&path)?;
                    fs::try_lock(&file).map_err(|_| {
                        io::Error::other(format!("world locked: {}", path.display()))
                    })?;
                    locks.push(file);
                }
            }
        }
        if !world {
            return Err(invalid());
        }
    }
    Ok(locks)
}

fn replay(base: &Path, level: &Path, entries: &FxHashMap<Key, Blob>) -> io::Result<()> {
    let mut jobs = std::collections::BTreeMap::new();
    for (key, b) in entries {
        match key {
            Key::Player(uuid) => {
                checked(level, Path::new("players/data"))?;
                files::decode_gzip_nbt(&player(level, *uuid), &b.read()?)?;
            }
            Key::Region(dir, format, stream, pos) => {
                let rel = dir.join(region_path(*stream, *format, *pos));
                checked(base, &rel)?;
                if *format == WorldFormat::Anvil {
                    checked(
                        base,
                        &rel.with_file_name(format!("c.{}.{}.mcc", pos.x, pos.z)),
                    )?;
                }
                let target = base.join(rel);
                let (fmt, entries) = jobs.entry(target).or_insert_with(|| (*format, Vec::new()));
                if *fmt != *format {
                    return Err(invalid());
                }
                entries.push((*pos, b));
            }
        }
    }
    for (file, (fmt, entries)) in jobs {
        let create = entries.iter().any(|(_, b)| b.len != 0);
        if create {
            fs::create_dir_all(file.parent().ok_or_else(invalid)?)?;
        }
        let Some(mut region) = OpenFile::open(fmt, &file, create)? else {
            continue;
        };
        if let OpenFile::Anvil(r) = &mut region {
            r.order_writes();
        }
        for (pos, b) in entries {
            if b.len == 0 {
                region.delete(pos)?;
            } else {
                region.write(pos, b.meta, &b.read()?)?;
            }
        }
        region.commit(true)?;
        files::sync_parent(&file)?;
    }
    for (k, b) in entries {
        if let Key::Player(uuid) = k {
            write_player(level, *uuid, b)?;
        }
    }
    Ok(())
}

#[derive(Default)]
struct Group {
    log: Option<Log>,
    owners: FxHashMap<u128, String>,
    stores: FxHashMap<Arc<Path>, Arc<Stage>>,
}

/// The writer's world journal. Reads consult each dimension's own index, never a
/// server-wide lock. A failed publication keeps its log and retries before a later cut.
impl std::fmt::Debug for Journal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Journal")
            .field("level", &self.level)
            .finish_non_exhaustive()
    }
}

pub struct Journal {
    base: PathBuf,
    level: PathBuf,
    open: Mutex<Group>,
    sealed: Mutex<Option<Group>>,
    players: Mutex<FxHashMap<u128, Blob>>,
    requested: AtomicBool,
    explicit: AtomicBool,
    staged: AtomicBool,
    publishing: Mutex<()>,
    failed: AtomicBool,
    travel: AtomicUsize,
    dependencies: Mutex<dependencies::Links>,
}

impl Journal {
    /// One journal per locked level, shared by all its dimensions.
    pub fn new(base: &Path, level: &Path) -> Self {
        Self {
            base: base.to_owned(),
            level: level.to_owned(),
            open: Mutex::default(),
            sealed: Mutex::default(),
            players: Mutex::default(),
            staged: false.into(),
            requested: false.into(),
            explicit: false.into(),
            publishing: Mutex::default(),
            failed: false.into(),
            travel: 0.into(),
            dependencies: Mutex::default(),
        }
    }

    /// Ask the global owner for a cut between ticks.
    pub fn request(&self) {
        self.requested.store(true, Ordering::Release);
    }
    /// Coalesce logout, unload and explicit retry requests.
    pub fn take_request(&self) -> bool {
        self.requested.swap(false, Ordering::AcqRel)
    }

    /// An accepted plugin save needs a joint cut even with automatic saving disabled.
    pub fn request_explicit(&self) {
        self.explicit.store(true, Ordering::Release);
    }

    /// Take the outstanding explicit request. Requeue it if publication fails.
    pub fn take_explicit(&self) -> bool {
        self.explicit.swap(false, Ordering::AcqRel)
    }

    /// Unloaded chunks are due at the normal storage commit interval.
    pub fn pending(&self) -> bool {
        self.staged.load(Ordering::Acquire)
    }

    /// Never publish a partial final save after losing an owner or encoder.
    pub fn abort(&self) {
        if !self.failed.swap(true, Ordering::AcqRel) {
            log::error!("Missing player or chunk state, blocking partial recovery groups");
        }
    }

    /// A world with an uncommitted index must keep its session lock.
    pub fn holds_dimension(&self, dimension: &str) -> bool {
        let holds = |group: &Group| {
            group
                .stores
                .values()
                .any(|stage| stage.dimension == dimension)
                || group.owners.values().any(|owner| owner == dimension)
        };
        let Ok(sealed) = self.sealed.try_lock() else {
            return true;
        };
        let Ok(open) = self.open.try_lock() else {
            return true;
        };
        sealed.as_ref().is_some_and(holds) || holds(&open)
    }

    /// Read only the published files throughout a backup.
    pub fn backup<T>(&self, f: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
        let _guard = lock(&self.publishing);
        if path(&self.level).try_exists()? {
            return Err(io::Error::other("world recovery still pending"));
        }
        f()
    }

    /// Copy the installed dimension under the same barrier as a backup, then
    /// apply its staged target records to the private recording copy only.
    pub fn snapshot_dimension(
        &self,
        source: &Path,
        target: &Path,
        copy: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        self.backup(|| {
            copy()?;
            let mut records = FxHashMap::default();
            if let Some(log) = &lock(&self.open).log {
                for (key, b) in &log.entries {
                    if let Key::Region(dir, format, stream, pos) = key
                        && self.base.join(dir) == source
                    {
                        records.insert(
                            Key::Region(Path::new("").into(), *format, *stream, *pos),
                            b.clone(),
                        );
                    }
                }
            }
            replay(target, target, &records)
        })
    }

    fn put(
        &self,
        key: Key,
        meta: RecordMeta,
        bytes: &[u8],
        stage: Option<&Arc<Stage>>,
    ) -> io::Result<Blob> {
        self.staged.store(true, Ordering::Release);
        let mut group = lock(&self.open);
        if let (Key::Region(dir, ..), Some(stage)) = (&key, stage) {
            group
                .stores
                .entry(dir.clone())
                .or_insert_with(|| stage.clone());
        }
        if group.log.is_none() {
            group.log = Some(Log::create(&path(&self.level).with_extension("tmp"))?);
        }
        group
            .log
            .as_mut()
            .ok_or_else(invalid)?
            .put(key, meta, bytes)
    }

    pub(crate) fn immediate(
        &self,
        uuid: u128,
        live: &hybrid_nbt::Compound,
        data: &hybrid_nbt::Compound,
    ) -> io::Result<()> {
        use crate::player_data::{PlayerFiles, PlayerRecordStore};
        let _guard = lock(&self.publishing);
        let files = PlayerFiles::new(&self.level);
        let previous = files.read_data(uuid)?.unwrap_or_default();
        let value =
            |tag: &&hybrid_nbt::Tag| !matches!(tag, hybrid_nbt::Tag::List(l) if l.0.is_empty());
        let same = [
            "Inventory",
            "equipment",
            "EnderItems",
            "RootVehicle",
            "hybrid:menu_items",
        ]
        .iter()
        .all(|key| previous.get(key).filter(value) == live.get(key).filter(value));
        if self.failed.load(Ordering::Acquire) {
            return Err(invalid());
        }
        if !same || lock(&self.players).contains_key(&uuid) || path(&self.level).try_exists()? {
            self.request();
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "retry after a joint world save",
            ));
        }
        files.write_data(uuid, data)
    }

    pub(crate) fn stage_player(&self, uuid: u128, dimension: &str, bytes: &[u8]) -> io::Result<()> {
        let b = self.put(Key::Player(uuid), RecordMeta::default(), bytes, None)?;
        lock(&self.open).owners.insert(uuid, dimension.to_owned());
        lock(&self.players).insert(uuid, b);
        Ok(())
    }

    pub(crate) fn read_player(&self, uuid: u128) -> io::Result<Option<Vec<u8>>> {
        let b = lock(&self.players).get(&uuid).cloned();
        b.map(|b| b.read()).transpose()
    }

    pub(crate) fn known(&self) -> Vec<u128> {
        lock(&self.players).keys().copied().collect()
    }

    pub(crate) fn sync(&self) -> io::Result<()> {
        if let Some(log) = &lock(&self.open).log {
            log.file.sync_data()?;
        }
        Ok(())
    }

    /// Called only by the file writer, after the last submission of a complete cut.
    pub(crate) fn publish(&self) -> io::Result<()> {
        let _guard = lock(&self.publishing);
        let mut sealed = lock(&self.sealed);
        let p = path(&self.level);
        if let Some(group) = sealed.as_ref() {
            self.install(&p, group)?;
            *sealed = None;
        }
        let mut open = lock(&self.open);
        if self.failed.load(Ordering::Acquire) || p.try_exists()? {
            return Err(invalid());
        }
        let Some(log) = &open.log else { return Ok(()) };
        log.seal()?;
        fs::rename(p.with_extension("tmp"), &p)?;
        *sealed = Some(std::mem::take(&mut *open));
        drop(open);
        self.install(&p, sealed.as_ref().ok_or_else(invalid)?)?;
        *sealed = None;
        self.staged.store(false, Ordering::Release);
        Ok(())
    }

    fn install(&self, p: &Path, group: &Group) -> io::Result<()> {
        files::sync_parent(p)?;
        let log = group.log.as_ref().ok_or_else(invalid)?;
        let mut regions = std::collections::BTreeMap::new();
        for (key, b) in &log.entries {
            if let Key::Region(dir, _, stream, pos) = key {
                regions
                    .entry((dir, *stream, pos.region()))
                    .or_insert_with(Vec::new)
                    .push((*pos, b));
            }
        }
        for ((dir, stream, _), entries) in regions {
            let stage = group.stores.get(dir).ok_or_else(invalid)?;
            let mut batch = Vec::new();
            let mut size = 0;
            for (pos, b) in entries {
                let key = RecordKey {
                    dimension: DimensionId(0),
                    stream,
                    pos,
                };
                size += b.len as usize;
                batch.push(if b.len == 0 {
                    StoreOp::Delete(key)
                } else {
                    StoreOp::Put {
                        key,
                        meta: b.meta,
                        bytes: b.read()?.into(),
                    }
                });
                if batch.len() >= 32 || size >= 4 << 20 {
                    stage.apply(std::mem::take(&mut batch))?;
                    size = 0;
                }
            }
            if !batch.is_empty() {
                stage.apply(batch)?;
            }
        }
        for (dir, stage) in &group.stores {
            blocking::commit(&stage.store)?;
            let dir = self.base.join(dir);
            for name in ["region", "entities", "poi"] {
                let folder = dir.join(name);
                if folder.try_exists()? {
                    files::sync_directory(&folder)?;
                }
            }
        }
        for (key, b) in &log.entries {
            if let Key::Player(uuid) = key {
                write_player(&self.level, *uuid, b)?;
            }
        }
        if p.try_exists()? {
            retire(p)?;
        }
        for (key, installed) in &log.entries {
            match key {
                Key::Player(id) => {
                    let mut players = lock(&self.players);
                    if players.get(id).is_some_and(|b| b.matches(installed)) {
                        players.remove(id);
                    }
                }
                Key::Region(dir, _, stream, pos) => {
                    if let Some(stage) = group.stores.get(dir) {
                        stage.forget((*stream, *pos), installed);
                    }
                }
            }
        }
        Ok(())
    }
}

mod dependencies;
pub use dependencies::Transit;
mod stage;
pub(crate) use stage::{Stage, Staging};
