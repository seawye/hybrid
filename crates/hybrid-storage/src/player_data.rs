//! Player data: what the server keeps of each player between its sessions, in Vanilla's
//! layout (a named NBT compound per player, plus the statistics and advancements JSON).
//!
//! Two layers with one owner each:
//! - the **`player-data` slot** ([`PlayerDataStoreProvider`], [`PlayerRecordStore`]): where the
//!   records live. It only reads and writes whole records per UUID. Built in:
//!   [`PlayerFiles`], the files `<world>/players/data/<uuid>.dat` (26.x layout), gzip-compressed,
//!   so worlds stay interchangeable with Vanilla; a host or fork fills the slot with a database
//!   or a network-wide store (`ServerBuilder::player_data`, or a plugin's provider);
//! - the **service** [`PlayerDataStore`]: everything the server needs on top, the same for
//!   every store: the upgrade of old data, read-modify-write changes that keep the fields this
//!   server does not handle, the write queue (writes never run on a tick thread; a read waits
//!   for the queued writes of its player), the guards of joining players and the play times.
//!   A write the store refuses (a full disk) is kept and retried by the writer; until it is
//!   written, reads of that player get the kept version, so a later change or join never
//!   starts from the older one on disk.

use hybrid_data::names;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use hybrid_base::hash::{FxHashMap, FxHashSet};
use hybrid_nbt::{Compound, List, Tag};

use crate::writer::FileWriter;

mod files;

pub use files::{PlayerFiles, PlayerFilesProvider};

/// The persisted state of one player.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerData {
    /// `Pos`.
    pub pos: [f64; 3],
    /// `Rotation`: yaw, pitch.
    pub rotation: [f32; 2],
    /// `OnGround`.
    pub on_ground: bool,
    /// `Dimension`, e.g. `minecraft:overworld`.
    pub dimension: String,
    /// `playerGameType`.
    pub game_mode: i32,
    /// Fields of the file this server does not handle yet.
    pub other: Compound,
}

impl Default for PlayerData {
    fn default() -> Self {
        PlayerData {
            pos: [0.0; 3],
            rotation: [0.0; 2],
            on_ground: false,
            dimension: names::dimension::OVERWORLD.to_owned(),
            game_mode: 0,
            other: Compound::new(),
        }
    }
}

/// The JSON records Vanilla keeps per player next to its data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JsonFile {
    /// `players/stats/<uuid>.json` (`ServerStatsCounter`).
    Stats,
    /// `players/advancements/<uuid>.json` (`PlayerAdvancements`).
    Advancements,
}

/// The world whose players a store keeps: one per server (`level-name`; the extra worlds share
/// it, as Vanilla's players are the server's, not a dimension's).
#[derive(Clone, Copy, Debug)]
pub struct PlayerDataWorld<'a> {
    /// `level-name`.
    pub level_name: &'a str,
    /// The world's folder.
    pub level_dir: &'a Path,
}

/// The `player-data` slot: opens the store of the server's players, once at startup.
pub trait PlayerDataStoreProvider: Send + Sync {
    /// The store of the players of `world`. An error stops the start.
    fn open(&self, world: &PlayerDataWorld<'_>) -> io::Result<Arc<dyn PlayerRecordStore>>;
}

/// The records of the players of one server, whole records per UUID. Blocking and
/// thread-safe:
/// - writes come one after another, in the order the server made them, from its storage writer
///   thread, never from a tick; a saved menu return waits for its commit;
/// - reads come from any thread, also while a write runs: the joining player's read on the
///   server thread where Vanilla reads (`PlayerList.placeNewPlayer`), the reload of a player,
///   plugins asking for offline players, and the read of a change on the writer thread. The
///   service has waited for the queued writes of that player first, so a read sees every
///   write made before it. A store that answers slowly (a network) makes joins wait: it
///   answers from a cache or fast;
/// - `Ok(None)` is "the player has no such record"; every failure is an `Err`, never a
///   `None`: a join whose read fails is refused, and nothing is written over the record.
///   A record that exists but cannot be decoded is reported as [`DamagedRecord`] once the
///   store has kept a copy of it: such a player starts anew like in Vanilla, and its next save
///   replaces the record.
pub trait PlayerRecordStore: Send + Sync {
    /// A player's data compound as stored, in any data version (the service upgrades it).
    fn read_data(&self, uuid: u128) -> io::Result<Option<Compound>>;
    /// Replaces a player's data compound (in the current version).
    fn write_data(&self, uuid: u128, data: &Compound) -> io::Result<()>;
    /// A player's JSON record. Text that is no valid JSON is returned as it is: the game
    /// starts such statistics or advancements anew (the store keeps a copy first).
    fn read_json(&self, kind: JsonFile, uuid: u128) -> io::Result<Option<String>>;
    /// Replaces a player's JSON record.
    fn write_json(&self, kind: JsonFile, uuid: u128, text: &str) -> io::Result<()>;
    /// The players with a data record (for plugins listing offline players).
    fn known(&self) -> io::Result<Vec<u128>>;
    /// The server stops: called once after the last write is done. Default: nothing.
    fn close(&self) {}
}

/// The error of a record that exists but cannot be decoded, of which its store has kept a copy
/// (writing over it loses nothing). Found again in an [`io::Error`] by [`DamagedRecord::is`].
#[derive(Debug)]
pub struct DamagedRecord(pub String);

impl std::fmt::Display for DamagedRecord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DamagedRecord {}

impl DamagedRecord {
    /// The record's error.
    pub fn into_error(self) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, self)
    }

    /// Whether `error` is a [`DamagedRecord`].
    pub fn is(error: &io::Error) -> bool {
        matches!(error.get_ref(), Some(e) if e.is::<DamagedRecord>())
    }
}

/// Result of committing a saved deposit under the player's exclusive world access.
#[derive(Debug, PartialEq, Eq)]
pub enum MenuReturn {
    /// Publish the new inventory.
    Committed,
    /// The player already received this deposit.
    AlreadyCommitted,
    /// The full stack did not fit.
    NoRoom,
}

/// What a joining player reads ([`PlayerDataStore::load_join`]).
#[derive(Clone, Debug, Default)]
pub struct JoinRecords {
    /// Its data; `None` for a new player (or one whose damaged data was set aside).
    pub data: Option<PlayerData>,
    /// Its statistics JSON.
    pub stats: Option<String>,
    /// Its advancements JSON.
    pub advancements: Option<String>,
}

/// The player data service of one server: the records of the `player-data` slot with the
/// server's rules on top (see the module). With a [`FileWriter`], changes are written in the
/// background; a read of a player with queued writes waits for them.
#[derive(Clone)]
pub struct PlayerDataStore {
    records: Arc<dyn PlayerRecordStore>,
    writer: Option<FileWriter>,
    /// Queued writes per player.
    pending: Arc<Mutex<FxHashMap<u128, u32>>>,
    /// Players whose join has read or is about to read their data ([`joining`](Self::joining)):
    /// [`merge_offline`](Self::merge_offline) refuses them.
    joining: Arc<Mutex<FxHashSet<u128>>>,
    /// The play times and names of the online players ([`joined`](Self::joined)), written
    /// with each change of their files.
    online: Arc<Mutex<FxHashMap<u128, (PlayTimes, String)>>>,
    /// Whose keys the play times are written in.
    keys: PlayTimeKeys,
    /// Players whose join could not read their records ([`load_join`](Self::load_join)):
    /// nothing is written for them until a join reads them or they leave, so what the store
    /// still holds is never replaced by the state of a player that started without it.
    unreadable: Arc<Mutex<FxHashSet<u128>>>,
    /// Records whose write failed, until the writer's retry writes them: reads take them.
    unsaved: Unsaved,
    /// Players with a save of their live state that waits for their file to be readable: no
    /// load may take the older file before it is merged.
    unmerged: Arc<Mutex<FxHashSet<u128>>>,
    /// The online session's last player save before recovery-only writes, including absence.
    reload: Arc<Mutex<ReloadPoints>>,
}

type ReloadPoints = FxHashMap<u128, Option<Arc<PlayerData>>>;

/// A record by player: its data (`None`) or a JSON record.
type RecordId = (u128, Option<JsonFile>);

/// A record whose write failed.
#[derive(Clone, Debug)]
enum UnsavedRecord {
    Data(Arc<Compound>),
    Json(Arc<str>),
}

/// The records whose write failed, kept for reads; changed on the writer thread only.
type Unsaved = Arc<Mutex<FxHashMap<RecordId, UnsavedRecord>>>;

/// The key of a save that waits for the player's file to be readable.
struct UnreadData(u128);

impl std::fmt::Display for UnreadData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (file not readable)", uuid_string(self.0))
    }
}

fn unsaved_get(unsaved: &Unsaved, id: RecordId) -> Option<UnsavedRecord> {
    unsaved
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&id)
        .cloned()
}

/// Writes `record` to `records`; with a writer (on its thread) a failed write is kept and
/// retried, and reads get it meanwhile.
fn save_record(
    writer: Option<&FileWriter>,
    records: Arc<dyn PlayerRecordStore>,
    unsaved: &Unsaved,
    id: RecordId,
    record: UnsavedRecord,
) -> io::Result<()> {
    let Some(writer) = writer else {
        return write_record(records.as_ref(), id, &record);
    };
    let kept = Arc::clone(unsaved);
    let kept_record = record.clone();
    let key = match id.1 {
        None => format!("player data {}", uuid_string(id.0)),
        Some(kind) => format!("player {kind:?} {}", uuid_string(id.0)),
    };
    let write = move || {
        write_record(records.as_ref(), id, &kept_record)?;
        // Written: this was the newest version (a newer one replaces this write).
        kept.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id);
        Ok(())
    };
    // The data belongs to the open group of the worlds, the JSON records to no group.
    let result = if id.1.is_none() {
        writer.stage_or_keep(key, write)
    } else {
        writer.write_or_keep(key, write)
    };
    if result.is_err() {
        unsaved
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, record);
    }
    result
}

fn write_record(
    records: &dyn PlayerRecordStore,
    id: RecordId,
    record: &UnsavedRecord,
) -> io::Result<()> {
    match (id.1, record) {
        (None, UnsavedRecord::Data(data)) => records.write_data(id.0, data),
        (Some(kind), UnsavedRecord::Json(text)) => records.write_json(kind, id.0, text),
        _ => Err(io::Error::other("a player record of the wrong kind")),
    }
}

impl std::fmt::Debug for PlayerDataStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerDataStore")
            .field("background", &self.writer.is_some())
            .field("keys", &self.keys)
            .finish_non_exhaustive()
    }
}

/// Marks a player as joining until dropped ([`PlayerDataStore::joining`]).
#[derive(Debug)]
pub struct Joining {
    set: Arc<Mutex<FxHashSet<u128>>>,
    uuid: u128,
}

impl Drop for Joining {
    fn drop(&mut self) {
        self.set
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.uuid);
    }
}

impl PlayerDataStore {
    /// The service over `records`; writes run on the calling thread.
    pub fn new(records: Arc<dyn PlayerRecordStore>) -> PlayerDataStore {
        PlayerDataStore {
            records,
            writer: None,
            pending: Arc::default(),
            joining: Arc::default(),
            online: Arc::default(),
            keys: PlayTimeKeys::default(),
            unreadable: Arc::default(),
            unsaved: Arc::default(),
            unmerged: Arc::default(),
            reload: Arc::default(),
        }
    }

    /// The service over the built-in files of the world in `level_dir`.
    pub fn files(level_dir: &Path) -> PlayerDataStore {
        PlayerDataStore::new(Arc::new(PlayerFiles::new(level_dir)))
    }

    /// Writes the play times in `keys` from now on.
    #[must_use]
    pub fn with_play_time_keys(mut self, keys: PlayTimeKeys) -> PlayerDataStore {
        self.keys = keys;
        self
    }

    /// Writes through `writer` from now on.
    #[must_use]
    pub fn with_writer(mut self, writer: FileWriter) -> PlayerDataStore {
        self.writer = Some(writer);
        self
    }

    /// Waits for the queued writes of `uuid`, so a read sees them.
    fn wait_for_writes(&self, uuid: u128) {
        let queued = self
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains_key(&uuid);
        if queued && let Some(writer) = &self.writer {
            writer.flush();
        }
    }

    /// Loads a player's data, upgraded to the current version. `Ok(None)` if the player has
    /// none; a damaged record is an error.
    pub fn load(&self, uuid: u128) -> io::Result<Option<PlayerData>> {
        self.wait_for_writes(uuid);
        self.merge_waiting(uuid)?;
        read_previous(self.records.as_ref(), &self.unsaved, uuid)
    }

    /// Tries a save again that waits for the player's file; an error while it cannot be done.
    fn merge_waiting(&self, uuid: u128) -> io::Result<()> {
        let waiting = || {
            self.unmerged
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains(&uuid)
        };
        if let Some(writer) = &self.writer
            && waiting()
        {
            writer.retry_kept();
            writer.flush();
            if waiting() {
                return Err(io::Error::other(
                    "the last save of this player waits for its file, which cannot be read",
                ));
            }
        }
        Ok(())
    }

    /// `Player.loadData` reads the last player save. Rejoins read the recovery record instead.
    pub fn load_for_reload(&self, uuid: u128) -> io::Result<Option<PlayerData>> {
        self.wait_for_writes(uuid);
        let saved = self
            .reload
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&uuid)
            .cloned();
        match saved {
            Some(data) => Ok(data.as_deref().cloned()),
            None => self.load(uuid),
        }
    }

    /// A save of the online player that waits for the next joint world save: until a save
    /// writes it, a reload reads the data that save takes now (`change` on the data so far),
    /// as `saveData` then `loadData` read it back. Nothing is written here.
    pub fn stage_reload(&self, uuid: u128, change: impl FnOnce(&mut PlayerData)) -> io::Result<()> {
        let mut data = self.load_for_reload(uuid)?.unwrap_or_default();
        change(&mut data);
        self.reload
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(uuid, Some(Arc::new(data)));
        Ok(())
    }

    /// A synchronous player save completed through a local journal publication.
    pub fn player_saved(&self, uuid: u128) {
        self.reload
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&uuid);
    }

    /// Reads what a joining player needs (`PlayerList.placeNewPlayer`, `getPlayerStats`,
    /// `getPlayerAdvancements`). Damaged data ([`DamagedRecord`], a copy kept) reads as none,
    /// so the player starts anew like in Vanilla. Any other failure is an error: the join must
    /// be refused, and nothing is written for the player until a later join reads it.
    pub fn load_join(&self, uuid: u128) -> io::Result<JoinRecords> {
        let read = || -> io::Result<JoinRecords> {
            let data = match self.load(uuid) {
                Ok(data) => data,
                Err(e) if DamagedRecord::is(&e) => {
                    log::error!(
                        "The data of player {} is damaged (a copy is kept); it starts anew: {e}",
                        uuid_string(uuid)
                    );
                    None
                }
                Err(e) => return Err(e),
            };
            Ok(JoinRecords {
                data,
                stats: self.read_json(JsonFile::Stats, uuid)?,
                advancements: self.read_json(JsonFile::Advancements, uuid)?,
            })
        };
        let records = read();
        let mut unreadable = self
            .unreadable
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if records.is_ok() {
            unreadable.remove(&uuid);
        } else if !self.lock_online().contains_key(&uuid) {
            // An online player's saves go on: its live state is complete.
            unreadable.insert(uuid);
        }
        records
    }

    /// Whether writes of `uuid` are held back ([`load_join`](Self::load_join)); logs it.
    fn writes_refused(&self, uuid: u128, what: &str) -> bool {
        let refused = self
            .unreadable
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&uuid);
        if refused {
            log::error!(
                "The {what} of player {} is not saved: its records could not be read at its join",
                uuid_string(uuid)
            );
        }
        refused
    }

    /// Check the join read guard before starting a multi-player save.
    pub fn writable(&self, uuid: u128) -> bool {
        !self.writes_refused(uuid, "records")
    }

    /// Queues `job` as a write of `uuid`, or runs it now without a writer.
    fn queue(&self, uuid: u128, job: impl FnOnce() + Send + 'static) {
        let Some(writer) = &self.writer else {
            job();
            return;
        };
        *self
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(uuid)
            .or_default() += 1;
        let pending = Arc::clone(&self.pending);
        writer.submit(move || {
            job();
            let mut pending = pending.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(n) = pending.get_mut(&uuid) {
                *n -= 1;
                if *n == 0 {
                    pending.remove(&uuid);
                }
            }
        });
    }

    /// Changes a player's data: reads it (keeping the fields this server does not handle),
    /// applies `change` and writes it, in the background when the service has a writer.
    pub fn update(&self, uuid: u128, change: impl FnOnce(&mut PlayerData) + Send + 'static) {
        self.queue_data(uuid, change, false);
    }

    /// Pair the live inventory and vehicle with the world's recovery point without
    /// advancing the online player's reload point.
    pub fn checkpoint(&self, uuid: u128, change: impl FnOnce(&mut PlayerData) + Send + 'static) {
        self.queue_data(uuid, change, true);
    }

    fn queue_data(
        &self,
        uuid: u128,
        change: impl FnOnce(&mut PlayerData) + Send + 'static,
        recovery: bool,
    ) {
        if self.writes_refused(uuid, "data") {
            return;
        }
        let online = self.lock_online().get(&uuid).cloned();
        let live = online.is_some();
        let keys = self.keys;
        let change = move |data: &mut PlayerData| {
            change(data);
            if let Some((times, name)) = online {
                data.write_play_times(keys, &times, &name, now_millis());
            }
        };
        let records = Arc::clone(&self.records);
        let (writer, unsaved) = (self.writer.clone(), Arc::clone(&self.unsaved));
        let reload = Arc::clone(&self.reload);
        let unmerged = Arc::clone(&self.unmerged);
        let mut change = Some(change);
        let retry = writer.clone();
        let mut save = move || -> io::Result<()> {
            let saved = match read_previous(records.as_ref(), &unsaved, uuid) {
                Ok(saved) => saved,
                Err(e) if DamagedRecord::is(&e) => None,
                Err(e) => return Err(e),
            };
            let Some(change) = change.take() else {
                return Ok(());
            };
            {
                let mut points = reload.lock().unwrap_or_else(PoisonError::into_inner);
                if recovery {
                    points
                        .entry(uuid)
                        .or_insert_with(|| saved.clone().map(Arc::new));
                } else {
                    points.remove(&uuid);
                }
            }
            let mut data = saved.unwrap_or_default();
            change(&mut data);
            let data = UnsavedRecord::Data(Arc::new(data.to_nbt()));
            let records = Arc::clone(&records);
            if let Err(e) = save_record(writer.as_ref(), records, &unsaved, (uuid, None), data) {
                log::error!(
                    "Failed to save the data of player {}: {e}",
                    uuid_string(uuid)
                );
            }
            Ok(())
        };
        self.queue(uuid, move || {
            let read = match &retry {
                // The live state is complete: it waits for the file it is merged with. A newer
                // save replaces it.
                Some(writer) if live => {
                    let set = Arc::clone(&unmerged);
                    let result = writer.write_or_keep(
                        format!("player data {}", UnreadData(uuid)),
                        move || {
                            save()?;
                            set.lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .remove(&uuid);
                            Ok(())
                        },
                    );
                    if result.is_err() {
                        unmerged
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .insert(uuid);
                    }
                    result
                }
                _ => save(),
            };
            if let Err(e) = read {
                log::error!(
                    "The data of player {} cannot be read, the change is not saved{}: {e}",
                    uuid_string(uuid),
                    if live { " yet" } else { "" }
                );
            }
        });
    }

    /// Commit a staged player snapshot and the receipt of its saved deposit together.
    /// The caller serializes returns per player until cleanup, so only the last ID is needed.
    /// Even with no room (no snapshot), a replay must still acknowledge that ID.
    pub fn commit_menu_return(
        &self,
        uuid: u128,
        receipt: u128,
        change: Option<impl FnOnce(&mut PlayerData) + Send + 'static>,
    ) -> io::Result<MenuReturn> {
        self.commit_snapshot(uuid, Some(receipt), change, None)
    }

    /// Write a live snapshot in order with background saves, reporting the actual write result.
    pub fn update_now(
        &self,
        uuid: u128,
        change: impl FnOnce(&mut PlayerData) + Send + 'static,
    ) -> io::Result<()> {
        self.commit_snapshot(uuid, None, Some(change), None)
            .map(|_| ())
    }

    /// Return a deposit only if the pre-deposit inventory has no open dependency.
    pub fn return_to_live(
        &self,
        uuid: u128,
        receipt: u128,
        change: Option<impl FnOnce(&mut PlayerData) + Send + 'static>,
        live: Compound,
    ) -> io::Result<MenuReturn> {
        self.commit_snapshot(uuid, Some(receipt), change, Some(live))
    }

    fn commit_snapshot(
        &self,
        uuid: u128,
        receipt: Option<u128>,
        change: Option<impl FnOnce(&mut PlayerData) + Send + 'static>,
        live: Option<Compound>,
    ) -> io::Result<MenuReturn> {
        const KEY: &str = "hybrid:menu_return";
        let journal = self.writer.as_ref().and_then(|w| w.journal().cloned());
        if self.writes_refused(uuid, "data") {
            return Err(io::Error::other("player data unavailable"));
        }
        let records = Arc::clone(&self.records);
        let unsaved = Arc::clone(&self.unsaved);
        let online = self.lock_online().get(&uuid).cloned();
        let keys = self.keys;
        let reload = Arc::clone(&self.reload);
        let commit = move || {
            // On the writer, after earlier saves. A retained retry could overwrite the
            // receipt. Nor may this write itself be retried after the caller rolls back.
            if unsaved_get(&unsaved, (uuid, None)).is_some() {
                return Err(io::Error::other("player has an unsaved record"));
            }
            let mut data = records
                .read_data(uuid)?
                .map(PlayerData::from_nbt)
                .unwrap_or_default();
            if let Some(receipt) = receipt
                && let Some(tag) = data.other.get(KEY)
            {
                let last = tag
                    .as_uuid()
                    .ok_or_else(|| io::Error::other("invalid menu receipt"))?;
                if last == receipt {
                    return Ok(MenuReturn::AlreadyCommitted);
                }
            }
            let Some(change) = change else {
                return Ok(MenuReturn::NoRoom);
            };
            change(&mut data);
            if let Some((times, name)) = online {
                data.write_play_times(keys, &times, &name, now_millis());
            }
            if let Some(receipt) = receipt {
                data.other.insert(KEY, Tag::uuid(receipt));
            }
            let saved = data.to_nbt();
            if let Some(j) = journal {
                j.immediate(uuid, live.as_ref().unwrap_or(&saved), &saved)?;
            } else {
                records.write_data(uuid, &saved)?;
            }
            reload
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&uuid);
            Ok(MenuReturn::Committed)
        };
        let (send, receive) = std::sync::mpsc::channel();
        self.queue(uuid, move || {
            let _ = send.send(commit());
        });
        receive.recv().map_err(io::Error::other)?
    }

    fn lock_online(&self) -> std::sync::MutexGuard<'_, FxHashMap<u128, (PlayTimes, String)>> {
        self.online.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A player joins with its saved data: from now until [`left`](Self::left) every change
    /// of its file writes its play times (in the store's [`PlayTimeKeys`]) with it.
    pub fn joined(&self, uuid: u128, saved: Option<&PlayerData>, name: &str) {
        let times = PlayTimes::at_join(saved, now_millis());
        self.lock_online().insert(uuid, (times, name.to_owned()));
    }

    /// A player left (after its last save was queued).
    pub fn left(&self, uuid: u128) {
        if let Some(j) = self.writer.as_ref().and_then(|w| w.journal()) {
            j.request();
        }
        self.lock_online().remove(&uuid);
        self.player_saved(uuid);
        self.unreadable
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&uuid);
    }

    /// When a player played: an online one's times of its join (seen now), else what its
    /// file says; `Ok(None)` for a player that never played.
    pub fn play_times(&self, uuid: u128) -> io::Result<Option<PlayTimes>> {
        if let Some((times, _)) = self.lock_online().get(&uuid) {
            return Ok(Some(PlayTimes {
                last_seen: now_millis(),
                ..*times
            }));
        }
        Ok(self.load(uuid)?.as_ref().map(PlayTimes::saved))
    }

    /// The players with saved data.
    pub fn known(&self) -> io::Result<Vec<u128>> {
        self.records.known()
    }

    /// A player's data as its file holds it, in the current format (upgraded like
    /// [`load`](Self::load)); `Ok(None)` if the player has none.
    pub fn load_nbt(&self, uuid: u128) -> io::Result<Option<Compound>> {
        Ok(self.load(uuid)?.map(|data| data.to_nbt()))
    }

    /// Marks a player as joining while the guard lives: from before its data is read until it
    /// is online, so [`merge_offline`](Self::merge_offline) cannot write data the join no
    /// longer reads.
    pub fn joining(&self, uuid: u128) -> Joining {
        self.joining
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(uuid);
        Joining {
            set: Arc::clone(&self.joining),
            uuid,
        }
    }

    /// Changes the data of an offline player (an editor of offline inventories): the
    /// top-level keys of `root` (in the current format) replace those of the file, the
    /// others stay. Queued like [`update`](Self::update). Refused (`false`) while the player
    /// joins or `online()` says it is online: then its live state is the truth.
    pub fn merge_offline(
        &self,
        uuid: u128,
        mut root: Compound,
        online: impl FnOnce() -> bool,
    ) -> bool {
        let joining = self.joining.lock().unwrap_or_else(PoisonError::into_inner);
        if joining.contains(&uuid) || online() {
            return false;
        }
        // What is written is in the current format whatever the caller says.
        root.remove("DataVersion");
        root.remove("hybrid:menu_return");
        self.update(uuid, move |data| {
            let mut merged = data.to_nbt();
            for (key, tag) in root.iter() {
                merged.insert(key, tag.clone());
            }
            *data = PlayerData::from_nbt(merged);
        });
        if let Some(j) = self.writer.as_ref().and_then(|w| w.journal()) {
            j.request();
        }
        drop(joining);
        true
    }

    /// Reads a player's JSON record, after its queued writes; `Ok(None)` if it has none.
    pub fn load_json(&self, kind: JsonFile, uuid: u128) -> io::Result<Option<String>> {
        self.wait_for_writes(uuid);
        self.read_json(kind, uuid)
    }

    /// A JSON record: the kept one whose write failed, else the store's.
    fn read_json(&self, kind: JsonFile, uuid: u128) -> io::Result<Option<String>> {
        if let Some(UnsavedRecord::Json(text)) = unsaved_get(&self.unsaved, (uuid, Some(kind))) {
            return Ok(Some(text.to_string()));
        }
        self.records.read_json(kind, uuid)
    }

    /// Writes a player's JSON record, in the background when the service has a writer.
    pub fn save_json(&self, kind: JsonFile, uuid: u128, text: String) {
        if self.writes_refused(uuid, "statistics or advancements") {
            return;
        }
        let records = Arc::clone(&self.records);
        let (writer, unsaved) = (self.writer.clone(), Arc::clone(&self.unsaved));
        self.queue(uuid, move || {
            let record = UnsavedRecord::Json(Arc::from(text));
            let id = (uuid, Some(kind));
            if let Err(e) = save_record(writer.as_ref(), records, &unsaved, id, record) {
                log::error!(
                    "Couldn't save {kind:?} of player {}: {e}",
                    uuid_string(uuid)
                );
            }
        });
    }

    /// Confirm the first attempt in writer order. As with background saves,
    /// a failed JSON snapshot stays readable and is retried until superseded.
    pub fn save_json_now(&self, kind: JsonFile, uuid: u128, text: String) -> io::Result<()> {
        if !self.writable(uuid) {
            return Err(io::Error::other("player records unavailable"));
        }
        let records = Arc::clone(&self.records);
        let (writer, unsaved) = (self.writer.clone(), Arc::clone(&self.unsaved));
        let (send, receive) = std::sync::mpsc::channel();
        self.queue(uuid, move || {
            let record = UnsavedRecord::Json(Arc::from(text));
            let result = save_record(
                writer.as_ref(),
                records,
                &unsaved,
                (uuid, Some(kind)),
                record,
            );
            let _ = send.send(result);
        });
        receive.recv().map_err(io::Error::other)?
    }

    /// The server stops: waits for the queued writes, then closes the store. Called once, after
    /// the players and worlds are saved.
    pub fn close(&self) {
        if let Some(writer) = &self.writer {
            writer.flush();
        }
        self.records.close();
    }
}

/// A retained write supersedes the version in the store.
fn read_previous(
    records: &dyn PlayerRecordStore,
    unsaved: &Unsaved,
    uuid: u128,
) -> io::Result<Option<PlayerData>> {
    if let Some(UnsavedRecord::Data(data)) = unsaved_get(unsaved, (uuid, None)) {
        return Ok(Some(PlayerData::from_nbt((*data).clone())));
    }
    Ok(records.read_data(uuid)?.map(PlayerData::from_nbt))
}

/// UUID in Java's `UUID.toString()` form.
pub fn uuid_string(v: u128) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        v >> 96,
        (v >> 80) & 0xffff,
        (v >> 64) & 0xffff,
        (v >> 48) & 0xffff,
        v & 0xffff_ffff_ffff
    )
}

fn number(tag: Option<&Tag>) -> Option<f64> {
    match tag? {
        Tag::Double(v) => Some(*v),
        Tag::Float(v) => Some(f64::from(*v)),
        _ => None,
    }
}

impl PlayerData {
    fn from_nbt(mut root: Compound) -> PlayerData {
        if crate::datafix::is_old(crate::datafix::data_version(&root)) {
            crate::datafix::upgrade_player(&mut root);
        }
        let list = |root: &mut Compound, name: &str| match root.remove(name) {
            Some(Tag::List(List(items))) => items,
            _ => Vec::new(),
        };
        let pos_list = list(&mut root, "Pos");
        let mut pos = [0.0; 3];
        // `Entity.load` clamps the position to the world's limits.
        for ((slot, tag), limit) in
            pos.iter_mut()
                .zip(&pos_list)
                .zip([3.000_051_2E7, 2.0E7, 3.000_051_2E7])
        {
            *slot = number(Some(tag))
                .filter(|v| v.is_finite())
                .unwrap_or(0.0)
                .clamp(-limit, limit);
        }
        let rot_list = list(&mut root, "Rotation");
        let mut rotation = [0.0f32; 2];
        for (slot, tag) in rotation.iter_mut().zip(&rot_list) {
            *slot = match tag {
                Tag::Float(v) if v.is_finite() => *v,
                _ => 0.0,
            };
        }
        let on_ground = root
            .remove("OnGround")
            .and_then(|t| t.as_bool())
            .unwrap_or(false);
        let dimension = root
            .remove("Dimension")
            .and_then(|t| t.as_str().map(str::to_owned))
            .unwrap_or_else(|| names::dimension::OVERWORLD.to_owned());
        let game_mode = root
            .remove("playerGameType")
            .and_then(|t| t.as_i64())
            .and_then(|v| i32::try_from(v).ok())
            .unwrap_or(-1);
        PlayerData {
            pos,
            rotation,
            on_ground,
            dimension,
            game_mode,
            other: root,
        }
    }

    fn to_nbt(&self) -> Compound {
        let mut root = self.other.clone();
        // `NbtUtils.addCurrentDataVersion`: what the server writes is in the current format.
        root.insert("DataVersion", hybrid_data::version::DATA_VERSION);
        root.insert(
            "Pos",
            List(self.pos.iter().map(|&v| Tag::Double(v)).collect()),
        );
        root.insert(
            "Rotation",
            List(self.rotation.iter().map(|&v| Tag::Float(v)).collect()),
        );
        root.insert("OnGround", self.on_ground);
        // Paper looks for the player in the world of this UUID before it reads `Dimension`: after
        // a change of worlds here it would put the player at these coordinates of the old one.
        for key in PAPER_WORLD {
            root.remove(key);
        }
        root.insert("Dimension", self.dimension.as_str());
        root.insert("playerGameType", self.game_mode);
        root
    }
}

/// When a player played, in milliseconds since the Unix epoch (0: unknown). Vanilla keeps none
/// of it; Bukkit servers keep it in the player's file as `bukkit.firstPlayed`, `lastPlayed`
/// and Paper's `Paper.LastLogin`, `LastSeen`; this server writes the keys [`PlayTimeKeys`]
/// says and reads all of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayTimes {
    /// The server had data of the player before its current (or last) join.
    pub played_before: bool,
    /// The first join.
    pub first_played: i64,
    /// The last save of the player's data before the current join (offline: the last one).
    pub last_played: i64,
    /// The current (or last) join.
    pub last_login: i64,
    /// The last time the player was seen online (offline: when it left).
    pub last_seen: i64,
}

/// Whose keys of a player's file hold its play times (`storage.extra-data`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlayTimeKeys {
    /// Hybrid's own compound `hybrid`: the file holds nothing Vanilla does not write
    /// besides it.
    Own,
    /// Spigot's compound `bukkit`.
    Spigot,
    /// Spigot's `bukkit` and Paper's `Paper`.
    #[default]
    Paper,
}

/// The UUID of the player's world in Bukkit's keys, and the world's name in those of older
/// versions.
const PAPER_WORLD: [&str; 3] = ["WorldUUIDMost", "WorldUUIDLeast", "world"];
/// Bukkit's compound in a player's file.
const BUKKIT: &str = "bukkit";
/// Paper's compound in a player's file.
const PAPER: &str = "Paper";
/// Hybrid's own compound in a player's file.
const OWN: &str = "hybrid";

fn long_in(root: &Compound, compound: &str, key: &str) -> i64 {
    root.get(compound)
        .and_then(Tag::as_compound)
        .and_then(|c| c.get(key))
        .and_then(Tag::as_i64)
        .unwrap_or(0)
}

/// The time now in milliseconds since the Unix epoch (`System.currentTimeMillis`).
pub fn now_millis() -> i64 {
    hybrid_platform::time::wall()
        .duration_since(hybrid_platform::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

impl PlayTimes {
    /// What a player's saved data says (an offline player), from all keys that may hold it
    /// (a world played with other [`PlayTimeKeys`] before): the earliest first join, the latest
    /// of the others; `last_seen` is at least `last_played` as Paper's.
    pub fn saved(data: &PlayerData) -> PlayTimes {
        let other = &data.other;
        let first = |a: i64, b: i64| match (a, b) {
            (0, x) | (x, 0) => x,
            (a, b) => a.min(b),
        };
        let last_played =
            long_in(other, BUKKIT, "lastPlayed").max(long_in(other, OWN, "last_played"));
        PlayTimes {
            played_before: true,
            first_played: first(
                long_in(other, BUKKIT, "firstPlayed"),
                long_in(other, OWN, "first_played"),
            ),
            last_played,
            last_login: long_in(other, PAPER, "LastLogin").max(long_in(other, OWN, "last_login")),
            last_seen: long_in(other, PAPER, "LastSeen")
                .max(long_in(other, OWN, "last_seen"))
                .max(last_played),
        }
    }

    /// The times of a player joining `now` with its saved data: a new player (or one whose
    /// file has no first join) plays first now.
    pub fn at_join(saved: Option<&PlayerData>, now: i64) -> PlayTimes {
        let mut times = saved.map(PlayTimes::saved).unwrap_or_default();
        if times.first_played == 0 {
            times.first_played = now;
        }
        times.last_login = now;
        times.last_seen = now;
        times
    }
}

impl PlayerData {
    /// Writes the play times of an online player saved `now` into `keys`: Spigot's and
    /// Paper's as they do (`CraftPlayer.setExtraData`), keeping the other keys of their
    /// compounds. Compounds of the other [`PlayTimeKeys`] stay as they are.
    fn write_play_times(&mut self, keys: PlayTimeKeys, times: &PlayTimes, name: &str, now: i64) {
        let mut update = |key: &str, fill: &dyn Fn(&mut Compound)| {
            let mut compound = match self.other.remove(key) {
                Some(Tag::Compound(c)) => c,
                _ => Compound::new(),
            };
            fill(&mut compound);
            self.other.insert(key, Tag::Compound(compound));
        };
        if keys == PlayTimeKeys::Own {
            update(OWN, &|own| {
                own.insert("first_played", times.first_played);
                own.insert("last_played", now);
                own.insert("last_login", times.last_login);
                own.insert("last_seen", now);
                own.insert("last_known_name", name);
            });
            return;
        }
        update(BUKKIT, &|bukkit| {
            bukkit.insert("firstPlayed", times.first_played);
            bukkit.insert("lastPlayed", now);
            bukkit.insert("lastKnownName", name);
        });
        if keys == PlayTimeKeys::Paper {
            update(PAPER, &|paper| {
                paper.insert("LastLogin", times.last_login);
                paper.insert("LastSeen", now);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A save deferred to the next joint world save is what `loadData` reads back until a save
    /// writes the file; the file itself is not touched.
    #[test]
    fn a_staged_save_is_the_reload_point() {
        let dir =
            hybrid_platform::env::temp_dir().join(format!("stage-reload-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = PlayerDataStore::files(&dir);
        let mut old = PlayerData::default();
        old.other.insert("Score", Tag::Int(1));
        store.records.write_data(7, &old.to_nbt()).unwrap();
        store
            .stage_reload(7, |data| {
                data.other.insert("Score", Tag::Int(2));
            })
            .unwrap();
        let reload = store.load_for_reload(7).unwrap().unwrap();
        assert_eq!(reload.other.get("Score"), Some(&Tag::Int(2)));
        let file = store.load(7).unwrap().unwrap();
        assert_eq!(file.other.get("Score"), Some(&Tag::Int(1)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Paper reads the world's UUID before `Dimension`: one of the world the player has left
    /// would put it there again.
    #[test]
    fn a_save_drops_papers_world_of_the_player() {
        let mut root = Compound::new();
        root.insert("Dimension", "minecraft:the_nether");
        root.insert("WorldUUIDMost", 1_i64);
        root.insert("WorldUUIDLeast", 2_i64);
        root.insert("Paper.SpawnReason", "DEFAULT");
        let mut data = PlayerData::from_nbt(root);
        data.dimension = names::dimension::OVERWORLD.to_owned();
        let saved = data.to_nbt();
        assert!(PAPER_WORLD.iter().all(|key| saved.get(key).is_none()));
        assert!(saved.get("Paper.SpawnReason").is_some());
    }

    #[test]
    fn play_times_in_bukkit_keys() {
        let mut data = PlayerData::default();
        let mut bukkit = Compound::new();
        bukkit.insert("newExp", 5);
        bukkit.insert("firstPlayed", 100_i64);
        data.other.insert("bukkit", Tag::Compound(bukkit));
        let times = PlayTimes::at_join(Some(&data), 500);
        assert!(times.played_before);
        assert_eq!((times.first_played, times.last_login), (100, 500));
        data.write_play_times(PlayTimeKeys::Paper, &times, "Steve", 900);
        let data = PlayerData::from_nbt(data.to_nbt());
        let saved = PlayTimes::saved(&data);
        assert_eq!(
            (
                saved.first_played,
                saved.last_played,
                saved.last_login,
                saved.last_seen
            ),
            (100, 900, 500, 900)
        );
        let bukkit = data.other.get("bukkit").and_then(Tag::as_compound).unwrap();
        assert_eq!(bukkit.get("newExp").and_then(Tag::as_i64), Some(5));
        assert_eq!(
            bukkit.get("lastKnownName").and_then(Tag::as_str),
            Some("Steve")
        );
        let new = PlayTimes::at_join(None, 700);
        assert!(!new.played_before);
        assert_eq!(new.first_played, 700);
    }

    /// Own keys leave a Vanilla file without Bukkit's and Paper's compounds; times kept in
    /// Paper's keys before are still read and the earliest first join wins.
    #[test]
    fn play_times_in_own_keys() {
        let mut data = PlayerData::default();
        let mut bukkit = Compound::new();
        bukkit.insert("firstPlayed", 100_i64);
        bukkit.insert("lastPlayed", 300_i64);
        data.other.insert("bukkit", Tag::Compound(bukkit));
        let times = PlayTimes::at_join(Some(&data), 500);
        data.write_play_times(PlayTimeKeys::Own, &times, "Steve", 900);
        let data = PlayerData::from_nbt(data.to_nbt());
        let saved = PlayTimes::saved(&data);
        assert_eq!(
            (
                saved.first_played,
                saved.last_played,
                saved.last_login,
                saved.last_seen
            ),
            (100, 900, 500, 900)
        );
        assert!(data.other.get("Paper").is_none());
        let bukkit = data.other.get("bukkit").and_then(Tag::as_compound).unwrap();
        assert_eq!(bukkit.get("lastPlayed").and_then(Tag::as_i64), Some(300));
        let mut fresh = PlayerData::default();
        fresh.write_play_times(
            PlayTimeKeys::Own,
            &PlayTimes::at_join(None, 700),
            "Alex",
            800,
        );
        assert_eq!(
            fresh.other.iter().map(|(k, _)| k).collect::<Vec<_>>(),
            vec!["hybrid"],
            "nothing but the own compound"
        );
        let mut spigot = PlayerData::default();
        spigot.write_play_times(
            PlayTimeKeys::Spigot,
            &PlayTimes::at_join(None, 700),
            "Alex",
            800,
        );
        assert_eq!(
            spigot.other.iter().map(|(k, _)| k).collect::<Vec<_>>(),
            vec!["bukkit"]
        );
    }

    #[test]
    fn saved_menu_return_survives_rejoin_and_cleanup_retry() {
        let dir = std::env::temp_dir().join(format!("hybrid-menu-{}", std::process::id()));
        let store = PlayerDataStore::files(&dir).with_writer(FileWriter::start().unwrap());
        store.update(7, |data| {
            data.other.insert("custom", 17_i32);
        });
        let add = |data: &mut PlayerData| {
            let mut slot = Compound::new();
            slot.insert("id", "minecraft:emerald");
            slot.insert("count", 5_i32);
            data.other
                .insert("Inventory", List(vec![Tag::Compound(slot)]));
        };
        assert_eq!(
            store
                .commit_menu_return(7, 42, None::<fn(&mut PlayerData)>)
                .unwrap(),
            MenuReturn::NoRoom
        );
        assert_eq!(
            store.commit_menu_return(7, 42, Some(add)).unwrap(),
            MenuReturn::Committed
        );
        let restart = PlayerDataStore::files(&dir);
        let saved = restart.load_join(7).unwrap().data.unwrap();
        assert_eq!(saved.other.get("custom"), Some(&Tag::Int(17)));
        assert!(saved.other.get("Inventory").is_some());
        restart.update(7, |data| {
            data.other.remove("Inventory");
        });
        store
            .update_now(7, |data| {
                data.other.insert("custom", 18_i32);
            })
            .unwrap();
        let committed = restart.load(7).unwrap().unwrap();
        assert_eq!(committed.other.get("custom"), Some(&Tag::Int(18)));
        assert_eq!(
            restart.commit_menu_return(7, 42, Some(add)).unwrap(),
            MenuReturn::AlreadyCommitted
        );
        assert!(
            restart
                .load(7)
                .unwrap()
                .unwrap()
                .other
                .get("Inventory")
                .is_none()
        );
        hybrid_platform::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn json_files_next_to_the_data() {
        let dir = std::env::temp_dir().join(format!("hybrid-players-{}", std::process::id()));
        let store = PlayerDataStore::files(&dir).with_writer(FileWriter::start().unwrap());
        assert_eq!(store.load_json(JsonFile::Stats, 7).unwrap(), None);
        store.save_json(JsonFile::Stats, 7, "{}".to_owned());
        assert_eq!(
            store.load_json(JsonFile::Stats, 7).unwrap().as_deref(),
            Some("{}")
        );
        store.save_json(JsonFile::Advancements, 7, "[]".to_owned());
        assert_eq!(
            store
                .load_json(JsonFile::Advancements, 7)
                .unwrap()
                .as_deref(),
            Some("[]")
        );
        let file = dir
            .join("players/advancements")
            .join(format!("{}.json", uuid_string(7)));
        assert!(file.is_file());
        hybrid_platform::fs::remove_dir_all(&dir).ok();
    }
}
