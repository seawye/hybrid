//! Who wrote a world's journal. A journal comes with its world folder, but may hold records of
//! worlds next to it (extra worlds and dimensions in folders of their own). Those are only
//! touched by a journal this server folder wrote: both hold the same random id then. The
//! records inside the world's own folder need no such proof.

use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};

use crate::files;

/// The id of the server folder `base`.
fn server_id(base: &Path) -> PathBuf {
    base.join(".hybrid-server-id")
}

/// The id of the server whose journals the world `level` holds.
fn level_id(level: &Path) -> PathBuf {
    level.join("hybrid/server-id")
}

fn read(path: &Path) -> Option<String> {
    let bytes = files::read_limited(path, 256).ok()?;
    let text = String::from_utf8(bytes).ok()?.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// The id of the server folder `base`, a new one if it has none.
fn ensure(base: &Path) -> io::Result<String> {
    let path = server_id(base);
    if let Some(id) = read(&path) {
        return Ok(id);
    }
    let random = || RandomState::new().hash_one(0_u8);
    let id = format!("{:016x}{:016x}", random(), random());
    files::write_atomic(&path, id.as_bytes(), false)?;
    Ok(id)
}

/// Marks the journals of `level` as written by the server in `base`.
pub(super) fn bind(base: &Path, level: &Path) -> io::Result<()> {
    let id = ensure(base)?;
    let path = level_id(level);
    if read(&path).as_ref() != Some(&id) {
        files::write_atomic(&path, id.as_bytes(), false)?;
        files::sync_parent(&path)?;
        files::sync_parent(&server_id(base))?;
    }
    Ok(())
}

/// Whether `path` (relative to `base`) lies outside the world folder `level`.
pub(super) fn outside(base: &Path, level: &Path, path: &Path) -> bool {
    !base.join(path).starts_with(level)
}

/// Refuses the `journal` of `level`, which changes `others` outside of it, unless the server
/// in `base` wrote it.
pub(super) fn check(base: &Path, level: &Path, journal: &Path, others: &[&Path]) -> io::Result<()> {
    let Some(first) = others.first() else {
        return Ok(());
    };
    let (own, theirs) = (server_id(base), level_id(level));
    if read(&own).is_some_and(|id| read(&theirs) == Some(id)) {
        return Ok(());
    }
    ensure(base)?;
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!(
            "{} would change another world ({}), and this server did not write it. If the world \
             comes from somewhere else, delete that file. If it belongs to this server (it was \
             last run with an older version or moved here), copy {} to {} and start again",
            journal.display(),
            base.join(first).display(),
            own.display(),
            theirs.display()
        ),
    ))
}
