//! Dimension folders that hide an extra world kept in its own folder.
//!
//! Plugins written for Paper 26 look for a world `<name>` where Paper keeps it, in the default
//! world's dimension folder `<level>/dimensions/minecraft/<name>/`, and take its own folder
//! `<name>/` only when that dimension folder does not exist (Multiverse-Core 5 checks the folder
//! before it loads a world and refuses one that does not look like a world). A world saved in
//! its own folder stays there, so a dimension folder of its key that holds no world (an empty
//! one, or leftovers without world settings, `level.dat` or chunks) hides it: such a folder is
//! removed when it holds no file, else moved aside to `<name>.moved-<seconds>/`, before the
//! plugins start. Nothing else is touched.

use std::io;
use std::path::Path;

use hybrid_platform::fs;

/// Uncovers every world in an own folder of `server_dir` (a folder with a `level.dat`) that a
/// dimension folder of its key in the default world `level_name` hides; `default_keys` are the
/// default world's dimensions, whose folders stay as they are.
pub(crate) fn uncover_own_folder_worlds(
    server_dir: &Path,
    level_name: &str,
    default_keys: &[&str],
) {
    let level_dir = server_dir.join(level_name);
    let Ok(entries) = fs::read_dir(server_dir) else {
        return;
    };
    for own in entries.filter_map(Result::ok).map(|e| e.path()) {
        if own == level_dir || !own.join("level.dat").is_file() {
            continue;
        }
        let Some(name) = own.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Ok(key) = super::dimension_key(name) else {
            continue;
        };
        if default_keys.contains(&key.as_str()) {
            continue;
        }
        let dir = hybrid_storage::dimension_dir(&level_dir, &key);
        if !dir.is_dir() || holds_world(&dir) {
            continue;
        }
        let shown = |p: &Path| {
            p.strip_prefix(server_dir)
                .unwrap_or(p)
                .display()
                .to_string()
        };
        match uncover(&dir) {
            Ok(None) => log::warn!(
                "Removed the empty folder {}: it hid the world {name} in {} from plugins",
                shown(&dir),
                shown(&own)
            ),
            Ok(Some(moved)) => log::warn!(
                "Moved {} to {}: it holds no world and hid the world {name} in {} from plugins",
                shown(&dir),
                shown(&moved),
                shown(&own)
            ),
            Err(e) => log::warn!(
                "{} hides the world {name} in {} from plugins and cannot be moved: {e}",
                shown(&dir),
                shown(&own)
            ),
        }
    }
}

/// Whether the dimension folder `dir` holds a world: world settings, a `level.dat` or chunk,
/// entity or POI files.
pub(super) fn holds_world(dir: &Path) -> bool {
    super::holds_world_settings(dir)
        || dir.join("level.dat").is_file()
        || dir.join("dimensions").is_dir()
        || super::has_regions(dir).unwrap_or(true)
}

/// Whether `dir` or a folder in it holds a file.
fn has_files(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries
        .filter_map(Result::ok)
        .any(|e| e.file_type().is_ok_and(|t| !t.is_dir()) || has_files(&e.path()))
}

/// Removes `dir` when it holds no file, else moves it aside; returns where it went.
fn uncover(dir: &Path) -> io::Result<Option<std::path::PathBuf>> {
    if !has_files(dir) {
        fs::remove_dir_all(dir)?;
        return Ok(None);
    }
    let secs = hybrid_platform::time::wall()
        .duration_since(hybrid_platform::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let moved = dir.with_file_name(format!("{name}.moved-{secs}"));
    if moved.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} exists", moved.display()),
        ));
    }
    fs::rename(dir, &moved)?;
    Ok(Some(moved))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hybrid-hidden-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("world/dimensions/minecraft/overworld/region")).unwrap();
        fs::write(dir.join("world/level.dat"), b"x").unwrap();
        dir
    }

    fn own_world(dir: &Path, name: &str) {
        fs::create_dir_all(dir.join(name).join("data/minecraft")).unwrap();
        fs::write(dir.join(name).join("level.dat"), b"x").unwrap();
    }

    /// An empty dimension folder of an own-folder world's key (Multiverse takes it, finds no
    /// world and does not load `hub/`) is removed; leftovers without a world are moved aside.
    #[test]
    fn folders_without_a_world_no_longer_hide_own_folder_worlds() {
        let dir = temp("uncover");
        let dims = dir.join("world/dimensions/minecraft");
        own_world(&dir, "hub");
        fs::create_dir_all(dims.join("hub/region")).unwrap();
        own_world(&dir, "Test");
        fs::create_dir_all(dims.join("test/data/minecraft")).unwrap();
        fs::write(dims.join("test/data/minecraft/raids.dat"), b"x").unwrap();
        // A world in the dimension folder and the default world's dimensions stay.
        own_world(&dir, "both");
        fs::create_dir_all(dims.join("both/region")).unwrap();
        fs::write(dims.join("both/region/r.0.0.mca"), b"x").unwrap();
        own_world(&dir, "overworld");
        // A dimension folder without a world in an own folder stays too.
        fs::create_dir_all(dims.join("lonely")).unwrap();

        uncover_own_folder_worlds(&dir, "world", &["minecraft:overworld"]);

        assert!(!dims.join("hub").exists(), "the empty folder is removed");
        assert!(!dims.join("test").exists(), "leftovers are moved aside");
        let moved: Vec<_> = fs::read_dir(&dims)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("test.moved-"))
            .collect();
        assert_eq!(moved.len(), 1);
        assert!(
            dims.join(&moved[0])
                .join("data/minecraft/raids.dat")
                .is_file()
        );
        assert!(dims.join("both/region/r.0.0.mca").is_file());
        assert!(dims.join("overworld/region").is_dir());
        assert!(dims.join("lonely").is_dir());
        assert!(dir.join("hub/level.dat").is_file() && dir.join("Test/level.dat").is_file());
        let _ = fs::remove_dir_all(&dir);
    }
}
