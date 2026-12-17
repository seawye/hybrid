//! The built-in `player-data` store: Vanilla's files in the world folder,
//! `players/data/<uuid>.dat` (gzip-compressed named NBT, the previous version kept as
//! `<uuid>.dat_old`), `players/stats/<uuid>.json` and `players/advancements/<uuid>.json`.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hybrid_nbt::Compound;

use super::{
    DamagedRecord, JsonFile, PlayerDataStoreProvider, PlayerDataWorld, PlayerRecordStore,
    uuid_string,
};
use crate::files;

/// Fills the `player-data` slot with [`PlayerFiles`].
#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerFilesProvider;

impl PlayerDataStoreProvider for PlayerFilesProvider {
    fn open(&self, world: &PlayerDataWorld<'_>) -> io::Result<Arc<dyn PlayerRecordStore>> {
        Ok(Arc::new(PlayerFiles::new(world.level_dir)))
    }
}

/// The player files of one world.
#[derive(Clone, Debug)]
pub struct PlayerFiles {
    /// `<world>/players`.
    dir: PathBuf,
}

impl PlayerFiles {
    /// The files in `<level_dir>/players`.
    pub fn new(level_dir: &Path) -> PlayerFiles {
        PlayerFiles {
            dir: level_dir.join("players"),
        }
    }

    fn data_dir(&self) -> PathBuf {
        self.dir.join("data")
    }

    fn path(&self, uuid: u128) -> PathBuf {
        self.data_dir().join(format!("{}.dat", uuid_string(uuid)))
    }

    fn json_path(&self, kind: JsonFile, uuid: u128) -> PathBuf {
        let dir = match kind {
            JsonFile::Stats => "stats",
            JsonFile::Advancements => "advancements",
        };
        self.dir
            .join(dir)
            .join(format!("{}.json", uuid_string(uuid)))
    }
}

/// Reads one player file: `Ok(None)` if it does not exist; a file that cannot be decoded is a
/// [`DamagedRecord`] once a copy of it is kept, else a plain error.
fn read_file(path: &Path) -> io::Result<Option<Compound>> {
    let bytes = match files::read_limited(path, files::MAX_FILE) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    match files::decode_gzip_nbt(path, &bytes) {
        Ok(root) => Ok(Some(root)),
        Err(e) if files::keep_damaged(path, &bytes) => {
            Err(DamagedRecord(e.to_string()).into_error())
        }
        Err(e) => Err(e),
    }
}

impl PlayerRecordStore for PlayerFiles {
    /// `<uuid>.dat`, or `<uuid>.dat_old` when that is missing or damaged, like Vanilla. A file
    /// that could not be read for another reason (the disk) is an error even when the other
    /// one is fine, so the next save never links an unread file over a good one.
    fn read_data(&self, uuid: u128) -> io::Result<Option<Compound>> {
        let path = self.path(uuid);
        let current = match read_file(&path) {
            Ok(Some(root)) => return Ok(Some(root)),
            Ok(None) => None,
            Err(e) if DamagedRecord::is(&e) => Some(e),
            Err(e) => return Err(e),
        };
        let old = files::with_suffix(&path, "_old");
        match (read_file(&old), current) {
            (Ok(Some(root)), current) => {
                log::warn!(
                    "{} is {}, using {}",
                    path.display(),
                    if current.is_some() {
                        "damaged"
                    } else {
                        "missing"
                    },
                    old.display()
                );
                Ok(Some(root))
            }
            (Ok(None), None) => Ok(None),
            (Ok(None), Some(damaged)) => Err(damaged),
            (Err(e), None) => Err(e),
            (Err(e), Some(damaged)) => Err(if DamagedRecord::is(&e) { damaged } else { e }),
        }
    }

    /// Like Vanilla: atomically, the previous file kept as `<uuid>.dat_old`.
    fn write_data(&self, uuid: u128, data: &Compound) -> io::Result<()> {
        files::write_gzip_nbt(&self.path(uuid), data, true)
    }

    fn read_json(&self, kind: JsonFile, uuid: u128) -> io::Result<Option<String>> {
        let path = self.json_path(kind, uuid);
        let bytes = match files::read_limited(&path, files::MAX_FILE) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        // The game starts a damaged file anew and saves over it: keep a copy first.
        if serde_json::from_slice::<serde_json::Value>(&bytes).is_err()
            && !files::keep_damaged(&path, &bytes)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{} is damaged and no copy could be kept", path.display()),
            ));
        }
        Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
    }

    fn write_json(&self, kind: JsonFile, uuid: u128, text: &str) -> io::Result<()> {
        files::write_atomic(&self.json_path(kind, uuid), text.as_bytes(), false)
    }

    /// The players with a data file (`<uuid>.dat`, or only `<uuid>.dat_old`), from the folder
    /// listing alone; none when the folder does not exist yet.
    fn known(&self) -> io::Result<Vec<u128>> {
        let entries = match hybrid_platform::fs::read_dir(self.data_dir()) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut out = Vec::new();
        for entry in entries {
            let name = entry?.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let Some(stem) = name
                .strip_suffix(".dat")
                .or_else(|| name.strip_suffix(".dat_old"))
            else {
                continue;
            };
            if stem.len() == 36
                && let Ok(uuid) = u128::from_str_radix(&stem.replace('-', ""), 16)
                && uuid_string(uuid) == stem
            {
                out.push(uuid);
            }
        }
        out.sort_unstable();
        out.dedup();
        Ok(out)
    }
}
