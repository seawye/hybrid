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

use crate::health::{Backoff, StorageHealth};
use crate::{
    RegionStore, WorldFormat, blocking, files, player_data::uuid_string, service::OpenFile,
};
use hybrid_base::{ChunkPos, hash::FxHashMap};
use hybrid_chunk::store::{DimensionId, RecordKey, RecordMeta, StoreOp, StoreResult, Stream};
use hybrid_platform::fs::{self, File};
use hybrid_platform::time::{Duration, Instant};
mod owner;
mod record;
use self::record::{Blob, Key, Log, invalid};

/// How long groups may find no point in time before the owner is told.
const NOT_READY: Duration = Duration::from_secs(60);
/// The name failing groups are reported to the health with.
pub(crate) const GROUPS: &str = "worlds and players";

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
    let others: Vec<&Path> = dirs
        .iter()
        .map(|dir| &***dir)
        .filter(|dir| owner::outside(base, level, dir))
        .collect();
    owner::check(base, level, &path(level), &others)?;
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
        let at = |e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", file.display()));
        let Some(mut region) = OpenFile::open(fmt, &file, create).map_err(at)? else {
            continue;
        };
        if let OpenFile::Anvil(r) = &mut region {
            r.order_writes();
        }
        for (pos, b) in entries {
            if b.len == 0 {
                region.delete(pos).map_err(at)?;
            } else {
                region.write(pos, b.meta, &b.read()?).map_err(at)?;
            }
        }
        region.commit(true).map_err(at)?;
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
    /// The published log also holds versions that are installed already.
    stale: bool,
}

impl Group {
    /// Takes over the records of the published group `left` that this one has no newer version
    /// of: its log replaces that group's.
    fn take_over(&mut self, left: &Group) -> io::Result<()> {
        let (Some(log), Some(from)) = (&mut self.log, &left.log) else {
            return Ok(());
        };
        for (key, b) in &from.entries {
            if log.entries.contains_key(key) {
                continue;
            }
            log.put(key.clone(), b.meta, &b.read()?)?;
            match key {
                Key::Player(id) => {
                    if let Some(owner) = left.owners.get(id) {
                        self.owners.insert(*id, owner.clone());
                    }
                }
                Key::Region(dir, ..) => {
                    if let Some(stage) = left.stores.get(dir) {
                        self.stores
                            .entry(dir.clone())
                            .or_insert_with(|| stage.clone());
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether a record of `dimension`, or of a player in it, is in this group.
    fn holds(&self, dimension: &str) -> bool {
        self.log.as_ref().is_some_and(|log| {
            log.entries.keys().any(|key| match key {
                Key::Player(id) => self.owners.get(id).is_some_and(|o| o == dimension),
                Key::Region(dir, ..) => self
                    .stores
                    .get(dir)
                    .is_some_and(|s| s.dimension == dimension),
            })
        })
    }

    fn holds_player(&self, uuid: u128) -> bool {
        self.log
            .as_ref()
            .is_some_and(|log| log.entries.contains_key(&Key::Player(uuid)))
    }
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
    /// The world is marked as this server's ([`owner::bind`]).
    bound: AtomicBool,
    travel: AtomicUsize,
    dependencies: Mutex<dependencies::Links>,
    health: StorageHealth,
    pause: Mutex<Pause>,
}

/// When the next group may be tried after groups that could not be saved.
#[derive(Default)]
struct Pause {
    backoff: Backoff,
    until: Option<Instant>,
    /// Since when no group could be saved.
    since: Option<Instant>,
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
            bound: false.into(),
            travel: 0.into(),
            dependencies: Mutex::default(),
            health: StorageHealth::default(),
            pause: Mutex::default(),
        }
    }

    /// Reports what cannot be written to `health`.
    #[must_use]
    pub(crate) fn with_health(mut self, health: StorageHealth) -> Self {
        self.health = health;
        self
    }

    /// A group was saved completely, or not: then the next one waits for a growing time, so
    /// a save that keeps failing does not serialize every world again and again.
    pub(crate) fn tried(&self, saved: bool) {
        let mut pause = lock(&self.pause);
        if saved {
            *pause = Pause::default();
            self.health.report(GROUPS, 0, None);
        } else {
            let until = pause.backoff.next(&self.health);
            pause.until = Some(until);
        }
    }

    /// No point in time existed for a group: something is on its way between worlds, or a chunk
    /// with an entity has not loaded yet. The next try waits longer the longer it goes on, and
    /// then the owner is told.
    pub fn not_ready(&self) {
        let now = hybrid_platform::time::now();
        let mut pause = lock(&self.pause);
        let lasted = now.saturating_duration_since(*pause.since.get_or_insert(now));
        pause.until = Some(now + lasted.min(Duration::from_secs(15)));
        drop(pause);
        if lasted >= NOT_READY {
            let e = io::Error::other("a player or entity is still on its way between worlds");
            self.health.report(GROUPS, 1, Some(&e));
        }
    }

    /// Whether no group could be saved for so long that the next one must not wait for a
    /// chunk to load any more.
    pub fn overdue(&self) -> bool {
        lock(&self.pause).since.is_some_and(|since| {
            hybrid_platform::time::now().saturating_duration_since(since) >= NOT_READY
        })
    }

    fn paused(&self) -> bool {
        lock(&self.pause)
            .until
            .is_some_and(|until| hybrid_platform::time::now() < until)
    }

    /// Ask the global owner for a cut between ticks.
    pub fn request(&self) {
        self.requested.store(true, Ordering::Release);
    }
    /// Coalesce logout, unload and explicit retry requests.
    pub fn take_request(&self) -> bool {
        !self.paused() && self.requested.swap(false, Ordering::AcqRel)
    }

    /// An accepted plugin save needs a joint cut even with automatic saving disabled.
    pub fn request_explicit(&self) {
        self.explicit.store(true, Ordering::Release);
    }

    /// Take the outstanding explicit request. Requeue it if publication fails.
    pub fn take_explicit(&self) -> bool {
        !self.paused() && self.explicit.swap(false, Ordering::AcqRel)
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

    /// Whether a group holds records of `dimension`. On the file writer only: it installs the
    /// groups, so nobody else waits for a lock it holds meanwhile.
    pub(crate) fn holds_dimension(&self, dimension: &str) -> bool {
        lock(&self.sealed)
            .as_ref()
            .is_some_and(|group| group.holds(dimension))
            || lock(&self.open).holds(dimension)
    }

    /// Read only the published files throughout a backup.
    pub fn backup<T>(&self, f: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
        let _guard = lock(&self.publishing);
        if path(&self.level).try_exists()? {
            return Err(io::Error::other(
                "some records wait in hybrid/transfer.redo until their files can be written",
            ));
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
        if let Key::Region(dir, ..) = &key
            && !self.bound.load(Ordering::Relaxed)
            && owner::outside(&self.base, &self.level, dir)
            && !self.bound.swap(true, Ordering::Relaxed)
            && let Err(e) = owner::bind(&self.base, &self.level)
        {
            log::warn!(
                "Cannot mark {} as a world of this server: {e}",
                self.level.display()
            );
        }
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
        self.compact(&mut group);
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
        // A log holds a version that a later start would write over this one.
        let logged = lock(&self.sealed).as_ref().map_or_else(
            || path(&self.level).try_exists(),
            |group| Ok(group.stale || group.holds_player(uuid)),
        )?;
        if !same || logged || lock(&self.open).holds_player(uuid) {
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

    /// Called only by the file writer, after the last submission of a complete cut. A record
    /// whose file cannot be written now stays in the published log and is served from it; the
    /// next group takes it over, so it never keeps later groups from being published.
    pub(crate) fn publish(&self) -> io::Result<Published> {
        let _guard = lock(&self.publishing);
        let mut sealed = lock(&self.sealed);
        let p = path(&self.level);
        self.publishable(&p, sealed.as_ref())?;
        let mut open = lock(&self.open);
        if open.log.is_some() {
            if let Some(left) = sealed.as_ref() {
                open.take_over(left)?;
            }
            open.log.as_ref().ok_or_else(invalid)?.seal()?;
            fs::rename(p.with_extension("tmp"), &p)?;
            *sealed = Some(std::mem::take(&mut *open));
            self.staged.store(false, Ordering::Release);
        }
        drop(open);
        self.install(&p, &mut sealed)
    }

    /// No group is published after a lost owner or over a log this journal does not know.
    fn publishable(&self, p: &Path, sealed: Option<&Group>) -> io::Result<()> {
        if self.failed.load(Ordering::Acquire) || (sealed.is_none() && p.try_exists()?) {
            return Err(invalid());
        }
        Ok(())
    }

    /// Writes the published group into its files. What a file does not take now stays in the
    /// group, whose log is then rewritten to hold only that.
    fn install(&self, p: &Path, sealed: &mut Option<Group>) -> io::Result<Published> {
        let Some(group) = sealed else {
            return Ok(Published::Installed);
        };
        files::sync_parent(p)?;
        let mut failed = Failures::default();
        self.install_regions(group, &mut failed)?;
        let log = group.log.as_mut().ok_or_else(invalid)?;
        for (key, b) in &log.entries {
            if let Key::Player(uuid) = key
                && let Err(e) = write_player(&self.level, *uuid, b)
            {
                let name = player(&self.level, *uuid);
                failed.add(io::Error::new(e.kind(), format!("{}: {e}", name.display())));
                failed.keys.insert(key.clone());
            }
        }
        let stores = &group.stores;
        let mut installed = 0_usize;
        if failed.keys.is_empty() && p.try_exists()? {
            retire(p)?;
        }
        log.entries.retain(|key, b| {
            if failed.keys.contains(key) {
                return true;
            }
            installed += 1;
            match key {
                Key::Player(id) => {
                    let mut players = lock(&self.players);
                    if players.get(id).is_some_and(|kept| kept.same(b)) {
                        players.remove(id);
                    }
                }
                Key::Region(dir, _, stream, pos) => {
                    if let Some(stage) = stores.get(dir) {
                        stage.forget((*stream, *pos), b);
                    }
                }
            }
            false
        });
        let Some(error) = failed.error else {
            *sealed = None;
            self.health.report(SOURCE, 0, None);
            return Ok(Published::Installed);
        };
        // Reported before the stores forget the failed writes: the trouble goes on.
        self.health.report(SOURCE, log.entries.len(), Some(&error));
        for stage in stores.values() {
            stage.store.forget_failed();
        }
        // Without it, the log would bring back installed versions over newer files at a start.
        if installed > 0 || group.stale {
            group.stale = true;
            let smaller = p.with_extension("local.tmp");
            let copy = Log::copy(&smaller, &log.entries)?;
            copy.seal()?;
            fs::rename(&smaller, p)?;
            files::sync_parent(p)?;
            self.rehome(&copy, stores);
            *log = copy;
            group.stale = false;
        }
        // The next commit interval tries again.
        self.staged.store(true, Ordering::Release);
        Ok(Published::Waiting(error))
    }

    /// The region records of a group, one file after the other.
    fn install_regions(&self, group: &Group, failed: &mut Failures) -> io::Result<()> {
        let log = group.log.as_ref().ok_or_else(invalid)?;
        let mut regions = std::collections::BTreeMap::new();
        for (key, b) in &log.entries {
            if let Key::Region(dir, _, stream, pos) = key {
                regions
                    .entry((dir, *stream, pos.region()))
                    .or_insert_with(Vec::new)
                    .push((key, *pos, b));
            }
        }
        for ((dir, stream, _), entries) in &regions {
            let stage = group.stores.get(*dir).ok_or_else(invalid)?;
            if let Err(e) = install_file(stage, *stream, entries) {
                failed.add(e);
                failed.keys.extend(entries.iter().map(|e| e.0.clone()));
            }
        }
        for (dir, stage) in &group.stores {
            let (mut unsynced, mut error) = stage.store.commit_files();
            let folders = self.base.join(dir);
            for (stream, name) in [
                (Stream::Chunk, "region"),
                (Stream::Entities, "entities"),
                (Stream::Poi, "poi"),
            ] {
                let folder = folders.join(name);
                if folder.try_exists().unwrap_or(false)
                    && let Err(e) = files::sync_directory(&folder)
                {
                    let named = format!("{}: {e}", folder.display());
                    error.get_or_insert_with(|| io::Error::new(e.kind(), named));
                    unsynced.extend(
                        regions
                            .keys()
                            .filter(|(d, s, _)| *d == dir && *s == stream)
                            .map(|(_, s, region)| (*s, region.0, region.1)),
                    );
                }
            }
            for (stream, x, z) in unsynced {
                if let Some(entries) = regions.get(&(dir, stream, (x, z))) {
                    failed.keys.extend(entries.iter().map(|e| e.0.clone()));
                    if let Some(e) = &error {
                        failed.add(io::Error::new(e.kind(), e.to_string()));
                    }
                }
            }
        }
        Ok(())
    }

    /// The records of `log` are read from it from now on.
    fn rehome(&self, log: &Log, stores: &FxHashMap<Arc<Path>, Arc<Stage>>) {
        for (key, b) in &log.entries {
            match key {
                Key::Player(id) => {
                    let mut players = lock(&self.players);
                    if let Some(kept) = players.get_mut(id)
                        && kept.same(b)
                    {
                        *kept = b.clone();
                    }
                }
                Key::Region(dir, _, stream, pos) => {
                    if let Some(stage) = stores.get(dir) {
                        stage.rehome((*stream, *pos), b);
                    }
                }
            }
        }
    }

    /// Rewrites a long open log without its replaced versions.
    fn compact(&self, group: &mut Group) {
        let Some(log) = &mut group.log else {
            return;
        };
        if !log.wasteful() {
            return;
        }
        let open = path(&self.level).with_extension("tmp");
        let smaller = open.with_extension("local.tmp");
        let copied = Log::copy(&smaller, &log.entries)
            .and_then(|copy| fs::rename(&smaller, &open).map(|()| copy));
        match copied {
            Ok(copy) => {
                self.rehome(&copy, &group.stores);
                *log = copy;
            }
            Err(e) => log::debug!("Cannot shorten {}: {e}", open.display()),
        }
    }
}

/// The records of one region file.
fn install_file(
    stage: &Stage,
    stream: Stream,
    entries: &[(&Key, ChunkPos, &Blob)],
) -> io::Result<()> {
    let mut batch = Vec::new();
    let mut size = 0;
    for (_, pos, b) in entries {
        let key = RecordKey {
            dimension: DimensionId(0),
            stream,
            pos: *pos,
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
    Ok(())
}

/// The records of a group whose files could not be written, with the first error.
#[derive(Default)]
struct Failures {
    keys: std::collections::HashSet<Key>,
    error: Option<io::Error>,
}

impl Failures {
    fn add(&mut self, e: io::Error) {
        self.error.get_or_insert(e);
    }
}

/// What became of a group.
#[derive(Debug)]
pub(crate) enum Published {
    /// Every record is in its file.
    Installed,
    /// Every record is durable; some wait in the published log for their file.
    Waiting(io::Error),
}

/// The name the journal reports to the health with.
const SOURCE: &str = "records waiting in hybrid/transfer.redo";

mod dependencies;
pub use dependencies::Transit;
mod stage;
pub(crate) use stage::{Stage, Staging};
