//! The operator tools of `/hybrid`: restarts with a countdown, backups on request, chunk
//! pregeneration and bug report dumps. While nobody uses them they cost one flag test per tick
//! (a pending restart).

pub(crate) mod dump;
pub(crate) mod events;
pub(crate) mod generator_notices;
pub(crate) mod pregen;
pub(crate) mod restart;
pub(crate) mod retired;
pub(crate) mod schedule;
pub(crate) mod trim;

use hybrid_platform::time::{Duration, SystemTime};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The operator tools' state, shared by the server and the worlds.
#[derive(Debug)]
pub(crate) struct OperatorState {
    /// The server folder.
    dir: PathBuf,
    /// The restart countdown.
    pub(crate) restart: restart::Restarts,
    /// The backups made on request and their results.
    pub(crate) backups: Backups,
    /// The running chunk pregenerations.
    pub(crate) pregen: pregen::Jobs,
    /// The scheduled tasks (`[schedule]`, #716).
    pub(crate) schedule: schedule::Scheduler,
    /// What the players were told about failed plugin world generators.
    pub(crate) generator_notices: generator_notices::Notices,
    /// The world storage of trims (`hybrid.trim`).
    pub(crate) trim: trim::Trims,
    /// What removed tools (maintenance mode, forks of worlds) left in the server folder.
    pub(crate) retired: retired::Retired,
}

impl OperatorState {
    /// The state of the server folder `dir`, whose configured extra worlds are `extra_worlds`.
    pub(crate) fn load(dir: &Path, extra_worlds: &[&str]) -> OperatorState {
        OperatorState {
            dir: dir.to_owned(),
            restart: restart::Restarts::default(),
            backups: Backups::default(),
            pregen: pregen::Jobs::default(),
            schedule: schedule::Scheduler::default(),
            generator_notices: generator_notices::Notices::default(),
            trim: trim::Trims::default(),
            retired: retired::Retired::load(dir, extra_worlds),
        }
    }

    /// The server folder.
    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }
}

/// The result of a finished backup.
#[derive(Clone, Debug)]
pub(crate) struct BackupResult {
    /// When it finished.
    pub(crate) at: SystemTime,
    /// The archive, or why it failed.
    pub(crate) archive: Result<PathBuf, String>,
    /// How long it took.
    pub(crate) took: Duration,
}

/// An upload of the backups: when it ended and what it did, or why it failed.
pub(crate) type UploadResult = (SystemTime, Result<String, String>);

/// Told the result of a backup.
pub(crate) type BackupWaiter = Box<dyn FnOnce(&BackupResult) + Send>;

/// The running backup and the last result.
#[derive(Default)]
pub(crate) struct Backups {
    state: Mutex<BackupState>,
    /// Set when the server stops: a running upload ends after its current request.
    pub(crate) stop: AtomicBool,
}

#[derive(Default)]
struct BackupState {
    running_since: Option<SystemTime>,
    last: Option<BackupResult>,
    waiters: Vec<BackupWaiter>,
    /// When the running upload to `backup.remote` started.
    uploading_since: Option<SystemTime>,
    /// The last upload.
    last_upload: Option<UploadResult>,
    /// The backup folder and the level name, for the suggestions of backup names.
    location: Option<(PathBuf, String)>,
}

impl std::fmt::Debug for Backups {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Backups").finish_non_exhaustive()
    }
}

impl Backups {
    /// When the running backup started, and the last result.
    pub(crate) fn status(&self) -> (Option<SystemTime>, Option<BackupResult>) {
        let state = lock(&self.state);
        (state.running_since, state.last.clone())
    }

    /// Adds a waiter for the running or next backup's result.
    pub(crate) fn wait(&self, waiter: BackupWaiter) {
        lock(&self.state).waiters.push(waiter);
    }

    /// The running upload's start and the last upload.
    pub(crate) fn upload_status(&self) -> (Option<SystemTime>, Option<UploadResult>) {
        let state = lock(&self.state);
        (state.uploading_since, state.last_upload.clone())
    }

    /// An upload started (`Ok(None)`) or ended.
    pub(crate) fn upload(&self, result: Option<Result<String, String>>) {
        let mut state = lock(&self.state);
        match result {
            None => state.uploading_since = Some(hybrid_platform::time::wall()),
            Some(result) => {
                state.uploading_since = None;
                state.last_upload = Some((hybrid_platform::time::wall(), result));
            }
        }
    }

    /// The backup folder and level name.
    pub(crate) fn location(&self) -> Option<(PathBuf, String)> {
        lock(&self.state).location.clone()
    }

    /// Sets the backup folder and level name.
    pub(crate) fn set_location(&self, dir: PathBuf, name: String) {
        lock(&self.state).location = Some((dir, name));
    }

    /// Ends a running upload after its current request (the server stops).
    pub(crate) fn stop_upload(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// A backup started.
    pub(crate) fn started(&self) {
        lock(&self.state).running_since = Some(hybrid_platform::time::wall());
    }

    /// A backup ended (or could not start): its waiters hear the result.
    pub(crate) fn finished(&self, result: &BackupResult) {
        let waiters = {
            let mut state = lock(&self.state);
            state.running_since = None;
            state.last = Some(result.clone());
            std::mem::take(&mut state.waiters)
        };
        for waiter in waiters {
            waiter(result);
        }
    }
}

/// A backup ended: its result for the waiters, then `SERVER_BACKUP_FINISH` on the global
/// owner.
pub(crate) fn backup_finished(
    frame: &std::sync::Arc<crate::frame::Frame>,
    archive: Result<PathBuf, String>,
    took: Duration,
) {
    let path = archive.as_ref().ok().map(|p| p.display().to_string());
    frame.operator.backups.finished(&BackupResult {
        at: hybrid_platform::time::wall(),
        archive,
        took,
    });
    if let Some(handle) = frame.handle.get() {
        handle.run_global(move |server| {
            events::backup_finish(server.global(), path.as_deref());
        });
    }
}

/// At the start: goes on with the pregenerations of the last run; the trims' folders.
pub(crate) fn resume(server: &mut crate::server::Server) {
    pregen::resume(server);
    trim::start(server);
}

/// Runs once per tick on the server: the restart countdown, the scheduled tasks, the block
/// log's settings, the progress reports of running pregenerations, the notices of failed plugin
/// world generators, and every five minutes the pregenerations' progress to their file.
pub(crate) fn tick(server: &mut crate::server::Server, tick: u64) {
    restart::tick(server, tick);
    schedule::tick(server);
    generator_notices::tick(server.global(), server.frame(), tick);
    pregen::report(server.global(), server.frame(), tick);
    if tick.is_multiple_of(6000) {
        let operator = &server.frame().operator;
        if !operator.pregen.list().is_empty() {
            operator.pregen.save(operator.dir());
        }
    }
}
