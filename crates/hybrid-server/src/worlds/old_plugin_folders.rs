//! Plugin worlds of a namespaced key saved before they became dimensions of the default world.
//!
//! Until then a world a plugin created with a key of another namespace than `minecraft`
//! (`WorldCreator.ofKey(iris:name)`) was an extra world named like Bukkit's `nameFromKey`,
//! `<namespace>_<path>`: its own folder `<namespace>_<path>/` with the key
//! `minecraft:<namespace>_<path>`. Now it is the dimension `<namespace>:<path>` of the default
//! world, in `<level>/dimensions/<namespace>/<path>/` ([`super::plugin_key_dir`]).
//!
//! The folder alone tells neither an old plugin world from an extra world of that name nor where
//! the namespace ends; the key a plugin (or a data pack dimension) opens does. So opening a key
//! adopts its old folder, if that holds what Hybrid wrote for it: world settings with exactly
//! the dimension `minecraft:<namespace>_<path>`, and no other dimension folder than that one.
//!
//! The move never overwrites, and a crash at any point loses neither copy:
//! 1. `<level>/dimensions/<namespace>/.<path>.adopting/` is built in the new layout: the old
//!    folder's files hard-linked (copied, synced and compared where linking fails), the chunks of
//!    `dimensions/minecraft/<namespace>_<path>/` beside `level.dat` and `data/`, the world
//!    settings and the generator choice rewritten to the new key. The old folder stays as it is.
//! 2. The old folder is renamed to `<namespace>_<path>.adopted/`.
//! 3. The built folder is renamed to the dimension folder.
//! 4. `<namespace>_<path>.adopted/` is removed.
//!
//! The next open finishes a move that stopped: a built folder beside `.adopted/` is renamed
//! (3, 4), one beside the old folder is built again (1). A dimension folder that already holds
//! data is never replaced: both stay and a warning names them.

use hybrid_platform::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use hybrid_nbt::{Compound, Tag};
use hybrid_storage::files;

use crate::world_setup::WORLD_GEN_SETTINGS;

/// Moves the folder `<namespace>_<path>/` in `server_dir` that a plugin world of `key` was
/// saved in before it became a dimension of the default world `level_dir` into its dimension
/// folder, once. Nothing for other keys or when there is no such folder; an error when there
/// is one that cannot be moved now (in use, a file in both places, a failed write).
pub(crate) fn adopt_old_plugin_world(
    server_dir: &Path,
    level_dir: &Path,
    key: &str,
) -> Result<(), String> {
    let Some(places) = Places::of(server_dir, level_dir, key) else {
        return Ok(());
    };
    places.adopt().map_err(|e| {
        format!(
            "cannot move the world folder {} of {key} to {}: {e}",
            places.show(&places.old),
            places.show(&places.target)
        )
    })
}

/// The folders of one move.
struct Places {
    server_dir: PathBuf,
    /// `<namespace>_<path>`: the world's former name and folder.
    name: String,
    /// `<server>/<name>/`.
    old: PathBuf,
    /// `<server>/<name>.adopted/`: the old folder once the new one is complete.
    moved: PathBuf,
    /// `<level>/dimensions/<namespace>/.<path>.adopting/`: the new folder while it is built.
    building: PathBuf,
    /// `<level>/dimensions/<namespace>/<path>/`.
    target: PathBuf,
    /// `<namespace>:<path>`.
    key: String,
}

impl Places {
    fn of(server_dir: &Path, level_dir: &Path, key: &str) -> Option<Places> {
        let target = super::plugin_key_dir(level_dir, key)?;
        let (namespace, path) = key.split_once(':')?;
        // An old world's name was a folder name: a key path with `/` never had one.
        if path.contains('/') || !hybrid_storage::valid_dimension_key(key) {
            return None;
        }
        let name = format!("{namespace}_{path}");
        Some(Places {
            server_dir: server_dir.to_path_buf(),
            old: server_dir.join(&name),
            moved: server_dir.join(format!("{name}.adopted")),
            building: target.with_file_name(format!(".{path}.adopting")),
            target,
            name,
            key: key.to_owned(),
        })
    }

    /// `path` relative to the server folder, for the log.
    fn show(&self, path: &Path) -> String {
        path.strip_prefix(&self.server_dir)
            .unwrap_or(path)
            .display()
            .to_string()
    }

    fn adopt(&self) -> io::Result<()> {
        let key = &self.key;
        if has_entries(&self.target)? {
            // Moved before: what a move that stopped after its last rename left goes.
            if self.moved.is_dir() {
                fs::remove_dir_all(&self.moved)?;
            }
            if self.building.is_dir() {
                fs::remove_dir_all(&self.building)?;
            }
            if self.is_old_world(&self.old)? {
                log::warn!(
                    "The world {key} is in {} and, saved by an older Hybrid, in {}: {} is \
                     used, {} is left as it is; move what you need by hand and remove it",
                    self.show(&self.target),
                    self.show(&self.old),
                    self.show(&self.target),
                    self.show(&self.old)
                );
            }
            return Ok(());
        }
        if self.moved.is_dir() {
            if self.building.is_dir() {
                // Stopped between the renames: the built folder is complete.
                return self.finish();
            }
            if !self.old.exists() {
                // The built folder is gone: the old world goes back to be built again.
                fs::rename(&self.moved, &self.old)?;
            }
        }
        if !self.is_old_world(&self.old)? {
            return Ok(());
        }
        self.check_layout()?;
        // Not while another server has the old world open.
        let lock = crate::server::lock_world(&self.old)
            .map_err(|e| io::Error::other(format!("the world is in use ({e})")))?;
        files::refuse_links(&self.old)?;
        if self.building.exists() {
            fs::remove_dir_all(&self.building)?;
        }
        if let Err(e) = self.build() {
            // The built folder holds only links and copies; the old world is untouched.
            let _ = fs::remove_dir_all(&self.building);
            return Err(e);
        }
        // Released before the rename (an open file stops a folder rename on some systems).
        drop(lock);
        fs::rename(&self.old, &self.moved)?;
        sync_dir(&self.server_dir);
        self.finish()
    }

    /// Whether `dir` holds a world an older Hybrid saved under the old name: world settings
    /// with the one dimension `minecraft:<name>`.
    fn is_old_world(&self, dir: &Path) -> io::Result<bool> {
        if !dir.is_dir() {
            return Ok(false);
        }
        let settings = hybrid_storage::saved_data_path(dir, WORLD_GEN_SETTINGS);
        let Some(root) = files::read_gzip_nbt(&settings)? else {
            return Ok(false);
        };
        let dimensions = root
            .get("data")
            .and_then(Tag::as_compound)
            .and_then(|data| data.get("dimensions"))
            .and_then(Tag::as_compound);
        Ok(dimensions.is_some_and(|d| d.len() == 1 && d.get(&self.old_key()).is_some()))
    }

    fn old_key(&self) -> String {
        hybrid_data::registry::qualify(&self.name).into_owned()
    }

    /// Refuses an old folder with other dimension folders than its own: only part of it would
    /// be moved.
    fn check_layout(&self) -> io::Result<()> {
        let dimensions = self.old.join("dimensions");
        let only = |dir: &Path, name: &str| -> io::Result<()> {
            for entry in read_dir_or_none(dir)? {
                let entry = entry?;
                if entry.file_name() != name {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!(
                            "{} is no dimension of this world; move or remove it",
                            self.show(&entry.path())
                        ),
                    ));
                }
            }
            Ok(())
        };
        only(&dimensions, "minecraft")?;
        only(&dimensions.join("minecraft"), &self.name)
    }

    /// Step 1: the new folder in the new layout, synced.
    fn build(&self) -> io::Result<()> {
        fs::create_dir_all(&self.building)?;
        for entry in fs::read_dir(&self.old)? {
            let entry = entry?;
            let file = entry.file_name();
            if file != "session.lock" && file != "dimensions" {
                place(&entry.path(), &self.building.join(&file))?;
            }
        }
        let chunks = hybrid_storage::dimension_dir(&self.old, &self.old_key());
        for entry in read_dir_or_none(&chunks)? {
            let entry = entry?;
            place(&entry.path(), &self.building.join(entry.file_name()))?;
        }
        let key = &self.key;
        let settings = hybrid_storage::saved_data_path(&self.building, WORLD_GEN_SETTINGS);
        if !rekey(&settings, &["data", "dimensions"], &self.old_key(), key)? {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "its world settings changed while it was moved",
            ));
        }
        // The generator choice; a damaged file keeps its contents and the configured
        // generator is used, as it would be in the old folder.
        for file in ["level.dat", "level.dat_old"] {
            let _ = rekey(
                &self.building.join(file),
                &["Data", "hybrid", "generators"],
                &self.old_key(),
                key,
            );
        }
        sync_dir(&self.building);
        if let Some(parent) = self.building.parent() {
            sync_dir(parent);
        }
        Ok(())
    }

    /// Steps 3 and 4.
    fn finish(&self) -> io::Result<()> {
        let key = &self.key;
        // An empty dimension folder (nothing was saved in it) makes way; one with files never.
        if self.target.is_dir() {
            fs::remove_dir(&self.target)?;
        }
        fs::rename(&self.building, &self.target)?;
        if let Some(parent) = self.target.parent() {
            sync_dir(parent);
        }
        log::info!(
            "World {key}: moved {} → {}",
            self.show(&self.old),
            self.show(&self.target)
        );
        if let Err(e) = fs::remove_dir_all(&self.moved) {
            log::warn!(
                "World {key}: cannot remove the old copy {} (the next start tries again): {e}",
                self.show(&self.moved)
            );
        }
        Ok(())
    }
}

/// Puts the file or folder `from` at `to`: folders are merged, a file is hard-linked (copied,
/// synced and compared where linking fails). A file that is already at `to` is an error.
fn place(from: &Path, to: &Path) -> io::Result<()> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            place(&entry.path(), &to.join(entry.file_name()))?;
        }
        sync_dir(to);
        return Ok(());
    }
    if to.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!(
                "{} is both in the world folder and in its dimension folder",
                to.file_name().unwrap_or_default().to_string_lossy()
            ),
        ));
    }
    if fs::hard_link(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to)?;
    File::open(to)?.sync_all()?;
    if !same_contents(from, to)? {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the copy of {} differs from it", from.display()),
        ));
    }
    Ok(())
}

/// Whether the files `a` and `b` have the same bytes.
fn same_contents(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut a, mut b) = (File::open(a)?, File::open(b)?);
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut x, mut y) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let n = a.read(&mut x)?;
        if n == 0 {
            return Ok(b.read(&mut y)? == 0);
        }
        let Some(want) = y.get_mut(..n) else {
            return Ok(false);
        };
        b.read_exact(want)?;
        if x.get(..n) != Some(&*want) {
            return Ok(false);
        }
    }
}

/// Renames the entry `from` of the compound at `at` in the NBT file `file` to `to`, writing the
/// file anew (atomically, so a hard link to the old file keeps its contents). Whether it had
/// the entry.
fn rekey(file: &Path, at: &[&str], from: &str, to: &str) -> io::Result<bool> {
    let Some(mut root) = files::read_gzip_nbt(file)? else {
        return Ok(false);
    };
    let mut compound: &mut Compound = &mut root;
    for name in at {
        match compound.get_mut(name) {
            Some(Tag::Compound(inner)) => compound = inner,
            _ => return Ok(false),
        }
    }
    let Some(entry) = compound.remove(from) else {
        return Ok(false);
    };
    compound.insert(to, entry);
    files::write_gzip_nbt(file, &root, false)?;
    Ok(true)
}

/// The entries of `dir`; none if it does not exist.
fn read_dir_or_none(dir: &Path) -> io::Result<impl Iterator<Item = io::Result<fs::DirEntry>>> {
    match fs::read_dir(dir) {
        Ok(entries) => Ok(Some(entries).into_iter().flatten()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None.into_iter().flatten()),
        Err(e) => Err(e),
    }
}

/// Whether `dir` is a folder with anything in it.
fn has_entries(dir: &Path) -> io::Result<bool> {
    match fs::read_dir(dir) {
        Ok(mut entries) => Ok(entries.next().is_some()),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(false)
        }
        Err(e) => Err(e),
    }
}

/// Makes the entries of the folder `dir` durable (where the system can sync a folder).
fn sync_dir(dir: &Path) {
    if let Ok(dir) = File::open(dir) {
        let _ = dir.sync_all();
    }
}

#[cfg(test)]
mod tests;
