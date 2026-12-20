//! Copies of a session's world and data packs into its recording folder.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hybrid_chunk::slots::WorldInfo;
use hybrid_storage::Compression;
use hybrid_storage::format::ConvertSettings;
use hybrid_storage::upgrade::Upgrades;

/// Whether the chunk files in `world_dir` are in the own format (a new world has none before
/// its first chunks are saved, and is copied as it is).
pub(super) fn is_own_format(world_dir: &Path) -> bool {
    ["region", "entities", "poi"].iter().any(|folder| {
        hybrid_platform::fs::read_dir(world_dir.join(folder))
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .any(|e| e.path().extension().is_some_and(|x| x == "vwr"))
    })
}

/// Converts the own-format snapshot in `own` to Anvil and renames it to `target`; on a failure
/// the snapshot is removed (the recording cannot be replayed then).
pub(super) fn to_anvil(info: &WorldInfo, own: &Path, target: &Path, upgrades: &Arc<Upgrades>) {
    let started = hybrid_platform::time::now();
    let settings = ConvertSettings {
        // Next to the running server: half of the cores at most.
        threads: hybrid_platform::thread::cores().map_or(1, |n| n.get() / 2),
        anvil_compression: Compression::Deflate,
        level: 3,
        backup: None,
        light: None,
    };
    match hybrid_storage::format::copy_to_anvil(info, own, upgrades, &settings)
        .and_then(|stats| hybrid_platform::fs::rename(own, target).map(|()| stats))
    {
        Ok(stats) => log::info!(
            "Session snapshot converted to Anvil: {} chunks and {} entity and POI records in \
             {:.1} s",
            stats.chunks,
            stats.records,
            started.elapsed().as_secs_f64()
        ),
        Err(e) => {
            log::error!(
                "Session snapshot {} could not be converted to Anvil, the session cannot be \
                 replayed: {e}",
                own.display()
            );
            let _ = hybrid_platform::fs::remove_dir_all(own);
        }
    }
}

pub(super) fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    hybrid_platform::fs::create_dir_all(to)?;
    let entries = match hybrid_platform::fs::read_dir(from) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            hybrid_platform::fs::copy(entry.path(), to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

/// Copies `from` recursively to `to`, omitting links and temporary files that may be
/// renamed during the copy. A missing `from` copies nothing.
pub(super) fn copy_tree_all(from: &Path, to: &Path) -> std::io::Result<()> {
    let entries = match hybrid_platform::fs::read_dir(from) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    hybrid_platform::fs::create_dir_all(to)?;
    for entry in entries {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            copy_tree_all(&path, &to.join(entry.file_name()))?;
        } else if kind.is_file() && path.extension().is_none_or(|ext| ext != "tmp") {
            hybrid_platform::fs::copy(path, to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

/// Copies the packs of the world's folder among `packs` into `to` (`<nnn>-<file name>`, in
/// load order) and returns the `datapacks` entry of `meta.json` (a pack that cannot be copied
/// has its `error` there).
pub(super) fn copy_packs(packs: &[(String, Option<PathBuf>)], to: &Path) -> serde_json::Value {
    use sha2::Digest as _;
    let mut out = Vec::new();
    for (n, (id, file)) in packs.iter().enumerate() {
        let Some(file) = file else {
            out.push(serde_json::json!({"id": id}));
            continue;
        };
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let copy = format!("{n:03}-{name}");
        let mut hash = sha2::Sha256::new();
        let copied = hybrid_platform::fs::create_dir_all(to)
            .and_then(|()| copy_tree(file, &to.join(&copy), Path::new(""), &mut hash));
        out.push(match copied {
            Ok(()) => serde_json::json!({
                "id": id,
                "copy": copy,
                "sha256": hash.finalize().iter().fold(String::new(), |mut out, b| {
                    let _ = write!(out, "{b:02x}");
                    out
                }),
            }),
            // Removed or changed on disk since it was loaded: the replay cannot have it.
            Err(e) => {
                log::warn!("Session data pack {id}: {e}");
                serde_json::json!({"id": id, "error": e.to_string()})
            }
        });
    }
    serde_json::Value::Array(out)
}

/// Copies the file or folder `from` to `to` (links are left out), hashing the relative path
/// and content of each file in name order.
fn copy_tree(from: &Path, to: &Path, rel: &Path, hash: &mut sha2::Sha256) -> std::io::Result<()> {
    use sha2::Digest as _;
    let kind = hybrid_platform::fs::symlink_metadata(from)?.file_type();
    if kind.is_file() {
        hash.update(rel.to_string_lossy().as_bytes());
        hash.update([0]);
        let mut src = hybrid_platform::fs::File::open(from)?;
        let mut dst = hybrid_platform::fs::File::create(to)?;
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = std::io::Read::read(&mut src, &mut buf)?;
            let Some(chunk) = buf.get(..n).filter(|c| !c.is_empty()) else {
                break;
            };
            hash.update(chunk);
            dst.write_all(chunk)?;
        }
        return Ok(());
    }
    if !kind.is_dir() {
        return Ok(());
    }
    hybrid_platform::fs::create_dir_all(to)?;
    let mut entries: Vec<_> = hybrid_platform::fs::read_dir(from)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(hybrid_platform::fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name();
        copy_tree(&entry.path(), &to.join(&name), &rel.join(&name), hash)?;
    }
    Ok(())
}
