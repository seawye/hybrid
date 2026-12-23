//! Backups (`backup.*`, `/hybrid backup`): the world is saved, then backed up on a
//! background thread, which uploads it to `backup.remote` afterwards. A restore scheduled with
//! `/hybrid backup restore` is applied at the next start, before the worlds load.

use hybrid_platform::time::{Duration, Instant};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

use hybrid_config::{BackupFormat, Config};
use hybrid_storage::backup::remote::Remote;
use hybrid_storage::backup::{BackupSettings, Format};

use super::{Server, StartError};

/// Gets the archive of a backup or why it failed.
pub(crate) type BackupDone = Box<dyn FnOnce(Result<PathBuf, String>) + Send>;

/// The backup settings of `config` for the server folder `dir`.
pub(crate) fn settings(config: &Config, dir: &Path) -> BackupSettings {
    let rules = &config.server.backup;
    BackupSettings {
        directory: dir.join(&rules.directory),
        keep: rules.keep,
        compression_level: rules.compression_level,
        format: match rules.format {
            BackupFormat::Incremental => Format::Incremental,
            BackupFormat::Zip => Format::Zip,
        },
    }
}

/// The bucket of `backup.remote`, `None` while its endpoint is empty. Empty keys come from
/// `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY`.
pub(crate) fn remote(config: &Config) -> Option<Remote> {
    let rules = &config.server.backup_remote;
    if rules.endpoint.trim().is_empty() {
        return None;
    }
    let key = |value: &str, env: &str| {
        if value.is_empty() {
            hybrid_platform::env::var(env).unwrap_or_default()
        } else {
            value.to_owned()
        }
    };
    Some(Remote {
        endpoint: rules.endpoint.trim().trim_end_matches('/').to_owned(),
        bucket: rules.bucket.clone(),
        prefix: rules.prefix.clone(),
        region: rules.region.clone(),
        path_style: rules.path_style,
        access_key: key(&rules.access_key, "AWS_ACCESS_KEY_ID"),
        secret_key: key(&rules.secret_key, "AWS_SECRET_ACCESS_KEY"),
    })
}

/// Locks the world in `level_dir`, then applies a scheduled restore and the upgrade of an old
/// world.
pub(super) fn lock_and_restore(
    dir: &Path,
    level_dir: &Path,
    config: &Config,
) -> Result<super::WorldLock, StartError> {
    let lock = super::lock_world(level_dir)?;
    super::recover_world(dir, level_dir)?;
    apply_pending_restore(dir, config)?;
    super::recover_world(dir, level_dir)?;
    crate::worlds::upgrade_old_world(dir, &config.properties.level_name, config)?;
    if level_dir.join("session.lock").exists() {
        return Ok(lock);
    }
    // The upgraded copy took the place of the locked folder, which is the backup now.
    super::lock_world(level_dir)
}

/// Applies the restore scheduled in the server folder `dir` (`/hybrid backup restore`,
/// `hybrid backup restore`) while the worlds are locked and not loaded yet.
pub(crate) fn apply_pending_restore(dir: &Path, config: &Config) -> Result<(), StartError> {
    let Some(backup) = hybrid_storage::backup::pending(dir) else {
        let unfinished = dir
            .join(&config.properties.level_name)
            .join(hybrid_storage::backup::UNFINISHED_RESTORE);
        if unfinished.exists() {
            return Err(StartError::Io(format!(
                "{} is there: a restore into this folder was interrupted, so the world in it is \
                 incomplete. Restore a backup again (hybrid backup restore), for example the \
                 one named before-restore",
                unfinished.display()
            )));
        }
        return Ok(());
    };
    log::info!("Restoring the backup {backup}");
    let name = &config.properties.level_name;
    match hybrid_storage::backup::apply_pending(dir, name, &settings(config, dir)) {
        Ok(Some(stats)) => {
            log::info!(
                "Restored {backup}: {} files into {}",
                stats.files,
                stats
                    .folders
                    .iter()
                    .map(|f| f.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            Ok(())
        }
        Ok(None) => Ok(()),
        Err(e) => Err(StartError::Io(format!(
            "restoring the backup {backup}: {e}"
        ))),
    }
}

/// Uploads the backup folder `dir` to `remote` and records the result.
fn upload(
    frame: &std::sync::Arc<crate::frame::Frame>,
    dir: &Path,
    remote: &Remote,
    stop: &AtomicBool,
) {
    let backups = &frame.operator.backups;
    backups.upload(None);
    let started = hybrid_platform::time::now();
    let result = hybrid_storage::backup::remote::sync(dir, remote, stop)
        .map(|stats| {
            let text = format!(
                "{} files ({}) up, {} deleted",
                stats.uploaded,
                crate::diagnostics::bytes(stats.bytes),
                stats.deleted
            );
            log::info!(
                "Backup upload to {}/{}: {text} ({:.1}s)",
                remote.endpoint,
                remote.bucket,
                started.elapsed().as_secs_f64()
            );
            text
        })
        .map_err(|e| {
            log::error!(
                "Backup upload to {}/{} failed: {e}",
                remote.endpoint,
                remote.bucket
            );
            e.to_string()
        });
    backups.upload(Some(result));
}

impl Server {
    /// Schedules the first automatic backup and tells the suggestions the backup folder.
    pub(super) fn init_backups(&mut self) {
        let backups = settings(&self.config, &self.dir).directory;
        let level = self.config.properties.level_name.clone();
        // One interval after the newest automatic backup, so that restarts more often than
        // the interval do not postpone backups forever.
        let minutes = self.config.server.backup.interval.get();
        let interval = Duration::from_secs(u64::from(minutes.unwrap_or(0)) * 60);
        let since_newest = minutes
            .and_then(|_| {
                hybrid_storage::backup::list(&backups, &level)
                    .into_iter()
                    .find(|b| b.label.is_none())
            })
            .and_then(|b| b.modified)
            .and_then(|t| t.elapsed().ok());
        self.next_backup = hybrid_platform::time::now()
            + since_newest.map_or(interval, |age| interval.saturating_sub(age));
        self.frame.operator.backups.set_location(backups, level);
    }

    /// When the backup after one starting now is due.
    pub(super) fn backup_due_after(&self) -> Instant {
        let minutes = self.config.server.backup.interval.get().unwrap_or(0);
        hybrid_platform::time::now() + Duration::from_secs(u64::from(minutes) * 60)
    }

    /// Ticks until the next autosave round.
    pub(crate) fn ticks_until_autosave(&self) -> i64 {
        self.ticks_until_autosave
    }

    /// When the next automatic backup is due (`backup.interval`); `None` without.
    pub(crate) fn next_backup_in(&self) -> Option<Duration> {
        self.config.server.backup.interval.get().map(|_| {
            self.next_backup
                .saturating_duration_since(hybrid_platform::time::now())
        })
    }

    /// Whether a backup or its upload runs.
    pub(crate) fn backup_running(&self) -> bool {
        self.backup.as_ref().is_some_and(|b| !b.is_finished())
    }

    /// Saves everything and archives the world on a background thread once the saves are
    /// written (`backup.*`), after `SERVER_BACKUP_START`; whether it started. A `label` names the
    /// archive and keeps it out of the `backup.keep` rotation.
    pub(crate) fn start_backup(&mut self, label: Option<String>) -> bool {
        self.start_backup_then(label, None)
    }

    /// [`Self::start_backup`]; `then` gets the archive once it is written, or why the backup
    /// failed or did not start.
    pub(crate) fn start_backup_then(
        &mut self,
        label: Option<String>,
        then: Option<BackupDone>,
    ) -> bool {
        let refuse = |then: Option<BackupDone>, why: &str| {
            if let Some(then) = then {
                then(Err(why.to_owned()));
            }
            false
        };
        if self.backup_running() {
            log::warn!("Skipping a backup: the previous one is still running");
            return refuse(then, "the previous backup is still running");
        }
        if !crate::operator::events::backup_start(&self.global) {
            log::info!("A plugin cancelled the backup");
            return refuse(then, "a plugin cancelled the backup");
        }
        self.frame.operator.backups.started();
        let settings = settings(&self.config, &self.dir);
        let remote = remote(&self.config);
        let base = self.dir.clone();
        let level_name = self.config.properties.level_name.clone();
        self.frame
            .operator
            .backups
            .set_location(settings.directory.clone(), level_name.clone());
        let mut sources: Vec<PathBuf> = Vec::new();
        let level_dir = self.dir.join(&level_name);
        let dims = &self.global.world.dimensions;
        for world in dims.worlds() {
            let key = dims.name_or_overworld(world);
            let dir = match dims.folder(world) {
                Some(folder) => match dims.dir(world) {
                    Some(dir) if dir.starts_with(&level_dir) => dir.to_owned(),
                    _ => crate::worlds::plugin_key_dir(&level_dir, key)
                        .unwrap_or_else(|| self.dir.join(folder)),
                },
                None => self.layout.world_dir(&self.dir, &level_name, key),
            };
            // A world in a dimension folder lies inside the default world's folder.
            if !sources.iter().any(|s| dir.starts_with(s)) {
                sources.push(dir);
            }
        }
        // Worlds unloaded since the start keep their own folders; nothing writes into them.
        for world in dims.unloaded() {
            let own = dims.dir(world).is_some_and(|d| !d.starts_with(&level_dir));
            if let Some(folder) = dims.folder(world).filter(|_| own)
                && let dir = self.dir.join(folder)
                && dir.join("level.dat").is_file()
                && !sources.iter().any(|s| dir.starts_with(s))
            {
                sources.push(dir);
            }
        }
        let (saved, wait) = mpsc::channel();
        self.save_everything(
            false,
            false,
            Some(Box::new(move |ok| {
                let _ = saved.send(ok);
            })),
        );
        let writer = self.global.world.level.writer().clone();
        let frame = Arc::clone(&self.frame);
        let thread = hybrid_platform::thread::named("Backup".to_owned()).spawn(move || {
            let saved = wait.recv().unwrap_or(false);
            let started = hybrid_platform::time::now();
            let archive = if saved {
                log::info!("Backing up level '{level_name}'");
                let create = || {
                    hybrid_storage::backup::create_backup(
                        &level_name,
                        label.as_deref(),
                        &base,
                        &sources,
                        &settings,
                    )
                };
                if let Some(j) = writer.journal() {
                    j.backup(create)
                } else {
                    log::warn!(
                        "A plugin stores the chunks or the players: this backup may hold a world \
                         and its players from slightly different moments. For an exact one, back \
                         up the stopped server"
                    );
                    create()
                }
                .map_err(|e| e.to_string())
            } else {
                Err("World save failed".to_owned())
            };
            match &archive {
                Ok(path) => log::info!(
                    "Backup saved to {} ({:.1}s)",
                    path.display(),
                    started.elapsed().as_secs_f64()
                ),
                Err(e) => log::error!("Backup of level '{level_name}' failed: {e}"),
            }
            let written = archive.is_ok();
            if let Some(then) = then {
                then(archive.clone());
            }
            crate::operator::backup_finished(&frame, archive, started.elapsed());
            if let Some(remote) = remote.filter(|_| written) {
                upload(
                    &frame,
                    &settings.directory,
                    &remote,
                    &frame.operator.backups.stop,
                );
            }
        });
        match thread {
            Ok(thread) => self.backup = Some(thread),
            Err(e) => {
                log::error!("Cannot start the backup thread: {e}");
                crate::operator::backup_finished(&self.frame, Err(e.to_string()), Duration::ZERO);
                return false;
            }
        }
        true
    }
}
