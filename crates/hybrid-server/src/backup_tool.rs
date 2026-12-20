//! `hybrid backup list|restore|export`: the backups of a stopped server from the command
//! line.

use std::path::{Path, PathBuf};

use hybrid_config::Config;
use hybrid_storage::backup::{self as storage, BackupEntry, RestoreStats};

use crate::server::StartError;
use crate::server::backup::settings as backup_settings;

/// The backups of the server in `dir`, newest first.
pub fn backup_list(dir: &Path) -> Result<Vec<BackupEntry>, StartError> {
    let config = Config::load(dir)?;
    let settings = backup_settings(&config, dir);
    Ok(storage::list(
        &settings.directory,
        &config.properties.level_name,
    ))
}

fn find(dir: &Path, config: &Config, backup: &str) -> Result<BackupEntry, StartError> {
    let settings = backup_settings(config, dir);
    storage::resolve(&settings.directory, &config.properties.level_name, backup).ok_or_else(|| {
        StartError::Io(format!(
            "no backup {backup:?} in {} (see hybrid backup list)",
            settings.directory.display()
        ))
    })
}

/// Restores `backup` (`latest`, a time stamp, a name or a file name) of the server in `dir`:
/// into the folder `to`, or in place of the worlds, which are kept as a named backup first.
/// In place, the server must not run.
pub fn backup_restore(
    dir: &Path,
    backup: &str,
    to: Option<&Path>,
) -> Result<RestoreStats, StartError> {
    let config = Config::load(dir)?;
    let entry = find(dir, &config, backup)?;
    let error = |e: std::io::Error| StartError::Io(format!("{}: {e}", entry.path.display()));
    if let Some(to) = to {
        return storage::restore(&entry.path, to, false).map_err(error);
    }
    let level = &config.properties.level_name;
    let _lock = crate::server::lock_world(&dir.join(level))?;
    crate::server::recover_world(dir, &dir.join(level))?;
    let file = entry
        .path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    storage::schedule(dir, &file).map_err(error)?;
    storage::apply_pending(dir, level, &backup_settings(&config, dir))
        .map_err(error)
        .map(Option::unwrap_or_default)
}

/// Writes the incremental `backup` of the server in `dir` as the zip archive `to` (default:
/// `<backup folder>/exports/<backup>.zip`). Returns the archive and its bytes.
pub fn backup_export(
    dir: &Path,
    backup: &str,
    to: Option<PathBuf>,
) -> Result<(PathBuf, u64), StartError> {
    let config = Config::load(dir)?;
    let entry = find(dir, &config, backup)?;
    let out = to.unwrap_or_else(|| {
        let stem = entry
            .path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        backup_settings(&config, dir)
            .directory
            .join("exports")
            .join(format!("{stem}.zip"))
    });
    let level = config.server.backup.compression_level;
    storage::export(&entry.path, &out, level)
        .map(|len| (out, len))
        .map_err(|e| StartError::Io(format!("{}: {e}", entry.path.display())))
}
