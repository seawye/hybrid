//! Creating a world without waiting for the disk.
//!
//! The files of a new world exist, complete, as soon as they are written ([`write`]); the
//! background [`FileWriter`](crate::writer::FileWriter) makes them durable afterwards
//! ([`settle`]), ahead of the world's first chunk record, which goes through the same thread.
//! Until then a power failure can leave files without contents. The empty file [`MARKER`],
//! created before all others, tells the next start of it: [`recover`] then removes such a world
//! that never held a chunk, so that it is created again instead of failing to load.

use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};

use hybrid_platform::fs::{self, OpenOptions};

use crate::files;
use crate::saved_data::saved_data_path;

/// In the folder of a world whose files may not be on the disk yet.
const MARKER: &str = "hybrid-unfinished-world";

/// What a world cannot load without, in the order it is written.
fn required(folder: &Path) -> [PathBuf; 4] {
    [
        saved_data_path(folder, "minecraft:world_gen_settings"),
        crate::upgrade::id_table_path(folder, hybrid_data::version::DATA_VERSION),
        crate::format::marker_path(folder),
        folder.join("level.dat"),
    ]
}

/// What it gets again when it is missing.
fn optional(folder: &Path) -> [PathBuf; 3] {
    [
        folder.join("level.dat_old"),
        saved_data_path(folder, "paper:metadata"),
        saved_data_path(folder, "paper:level_overrides"),
    ]
}

thread_local! {
    /// The new world this thread writes files of.
    static WRITING: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Whether `path` is synced later, by [`settle`].
pub(crate) fn synced_later(path: &Path) -> bool {
    WRITING.with_borrow(|folder| {
        folder.as_ref().is_some_and(|folder| {
            required(folder).iter().any(|p| p == path) || optional(folder).iter().any(|p| p == path)
        })
    })
}

/// Marks the new world in `folder`, before its first file.
pub fn begin(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    fs::File::create(folder.join(MARKER)).map(drop)
}

/// Whether the files of the world in `folder` may not be on the disk yet.
pub fn unfinished(folder: &Path) -> bool {
    folder.join(MARKER).is_file()
}

/// Runs `f`, which writes files of the new world in `folder`, without waiting until they are
/// on the disk; [`settle`] must follow on the file writer. `f` runs no plugin code.
pub fn write<T>(folder: &Path, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<PathBuf>);
    impl Drop for Restore {
        fn drop(&mut self) {
            WRITING.set(self.0.take());
        }
    }
    let _restore = Restore(WRITING.replace(Some(folder.to_path_buf())));
    f()
}

/// Waits until the files of the new world in `folder` are on the disk; `last`: all of them are
/// written, the world is finished. `again` after an attempt that failed.
pub fn settle(folder: &Path, last: bool, again: bool) -> io::Result<()> {
    let there = |result: io::Result<()>| match result {
        // Not written yet, or the world was deleted meanwhile.
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    };
    let files = required(folder).into_iter().chain(optional(folder));
    for path in files.clone() {
        there(sync(&path, again))
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
    }
    if !last {
        return Ok(());
    }
    for path in files {
        there(files::sync_parent(&path))?;
    }
    there(files::sync_parent(folder))?;
    there(fs::remove_file(folder.join(MARKER)))?;
    there(files::sync_directory(folder))
}

/// Syncs the file `path`. The system forgets the changes a failed sync left, so `again` writes
/// the same bytes once more.
fn sync(path: &Path, again: bool) -> io::Result<()> {
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    if again {
        let mut bytes = vec![0; usize::try_from(file.metadata()?.len()).unwrap_or_default()];
        fs::read_exact_at(&file, &mut bytes, 0)?;
        fs::write_all_at(&file, &bytes, 0)?;
    }
    files::sync(&file)
}

/// Before the world in `folder` is read: removes the files a power failure left without
/// contents while the world was created, and the whole world if it cannot load without them.
/// Nothing is removed once it holds a chunk, entity or POI file.
pub fn recover(folder: &Path) -> io::Result<()> {
    if !unfinished(folder) {
        return Ok(());
    }
    for stream in ["region", "entities", "poi"] {
        match fs::read_dir(folder.join(stream)) {
            Ok(mut entries) => {
                if entries.next().is_some() {
                    return Ok(());
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    let required = required(folder);
    let mut lost = !required.first().is_some_and(|settings| settings.is_file());
    for path in &required {
        lost |= without_contents(path)?;
    }
    let mut removed = false;
    let mut remove = |path: &Path| match fs::remove_file(path) {
        Ok(()) => {
            removed = true;
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    };
    for path in optional(folder) {
        // Its UUID stays: plugins may know the world by it.
        let of_this_try = lost && !path.ends_with("metadata.dat");
        if of_this_try || without_contents(&path)? {
            remove(&path)?;
        }
    }
    if lost {
        // The settings last: without them the other files are no world.
        for path in required.iter().rev() {
            remove(path)?;
        }
    }
    if lost && removed {
        log::warn!(
            "The server stopped while it created the world in {}, before it held any chunk: it \
             is created again when it is asked for",
            folder.display()
        );
    }
    Ok(())
}

/// Whether the file `path` exists and never got its contents.
fn without_contents(path: &Path) -> io::Result<bool> {
    match files::read_limited(path, files::MAX_FILE) {
        Ok(bytes) => Ok(bytes.iter().all(|&b| b == 0)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every state a power failure can leave: each file complete, empty or missing.
    #[test]
    fn an_unfinished_world_is_complete_or_gone() {
        let dir = std::env::temp_dir().join(format!("hybrid-new-world-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let create = |folder: &Path| {
            begin(folder).unwrap();
            for path in required(folder).into_iter().chain(optional(folder)) {
                write(folder, || files::write_atomic(&path, b"contents", false)).unwrap();
            }
        };
        for torn in 0..7_usize {
            let folder = dir.join(torn.to_string());
            create(&folder);
            let files: Vec<PathBuf> = required(&folder)
                .into_iter()
                .chain(optional(&folder))
                .collect();
            recover(&folder).unwrap();
            assert!(files.iter().all(|p| p.is_file()), "nothing is torn");
            std::fs::write(&files[torn], b"").unwrap();
            recover(&folder).unwrap();
            assert!(!files[torn].exists());
            let left = files.iter().filter(|p| p.exists()).count();
            // Without a required file only the UUID stays, else all others.
            assert_eq!(left, if torn < 4 { 1 } else { 6 }, "torn: {torn}");
        }
        // With a chunk file nothing is removed.
        let folder = dir.join("used");
        create(&folder);
        std::fs::create_dir_all(folder.join("region")).unwrap();
        std::fs::write(folder.join("region/r.0.0.vwr"), b"x").unwrap();
        let level = folder.join("level.dat");
        std::fs::write(&level, b"").unwrap();
        recover(&folder).unwrap();
        assert!(level.is_file());
        // A finished world is never touched, and a deleted one is no error.
        settle(&folder, true, true).unwrap();
        assert!(!unfinished(&folder));
        std::fs::remove_dir_all(&dir).unwrap();
        settle(&folder, true, false).unwrap();
    }
}
