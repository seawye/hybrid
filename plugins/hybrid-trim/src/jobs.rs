//! The scans, trims and undos: one job per world on a thread of its own, the plans waiting for
//! `confirm`, the progress reports, the expiry of undo stores, resuming after a restart.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hybrid_plugin::abi::WorldHandle;
use hybrid_plugin::abi::trim::trim_format;
use hybrid_plugin::{Error, ErrorCode, Player, Text, Uuid};

use crate::plan::{Plan, RunState, Settings, state};
use crate::settings::TrimConfig;
use crate::store::Store;
use crate::text::{self, Line, t, value};
use crate::work::{self, Control, Pace};

/// How long a scan's plan waits for `confirm`.
pub(crate) const CONFIRM_WINDOW: Duration = Duration::from_mins(30);

/// The name of the backup made before the first trim of a world.
pub(crate) const BACKUP_LABEL: &str = "pre-trim";

/// Space a trim needs besides the undo store: one region file is copied while it is compacted.
pub(crate) const HEADROOM: u64 = 256 << 20;

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a job does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Looks at the chunks and makes a plan.
    Scan,
    /// Removes the planned chunks.
    Trim,
    /// Puts the chunks of a trim back.
    Undo,
}

/// Who started a job: progress and results go there (and always to the log).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Source {
    /// The console, a command block, an entity, or nobody (a resumed trim).
    Log,
    /// A player.
    Player(Uuid),
}

/// A scan, trim or undo of one world on its own thread.
#[derive(Debug)]
pub(crate) struct Job {
    pub(crate) world: WorldHandle,
    pub(crate) dimension: String,
    pub(crate) kind: Kind,
    pub(crate) control: Control,
    pub(crate) cancelled: AtomicBool,
    /// Chunks of the plan of a trim.
    pub(crate) chunks: u64,
    /// The trim waits for the backup before it.
    pub(crate) backup: AtomicBool,
    pub(crate) source: Source,
    thread: Mutex<Option<JoinHandle<()>>>,
}

/// A scan's plan waiting for `confirm`.
#[derive(Debug)]
pub(crate) struct Planned {
    pub(crate) world: WorldHandle,
    pub(crate) plan: Plan,
    pub(crate) settings: Settings,
    pub(crate) at: Instant,
}

/// The plugin's state, shared with the jobs' threads.
pub(crate) struct Shared {
    pub(crate) store: Arc<dyn Store>,
    pub(crate) config: TrimConfig,
    jobs: Mutex<Vec<Arc<Job>>>,
    /// The plans waiting for `confirm`, by dimension.
    plans: Mutex<HashMap<String, Planned>>,
    /// The server stops: jobs end after their region.
    stopping: AtomicBool,
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shared").finish_non_exhaustive()
    }
}

impl Shared {
    pub(crate) fn new(store: Arc<dyn Store>, config: TrimConfig) -> Shared {
        Shared {
            store,
            config,
            jobs: Mutex::default(),
            plans: Mutex::default(),
            stopping: AtomicBool::new(false),
        }
    }

    /// The running jobs.
    pub(crate) fn list(&self) -> Vec<Arc<Job>> {
        lock(&self.jobs).clone()
    }

    /// The job of a world.
    pub(crate) fn of(&self, dimension: &str) -> Option<Arc<Job>> {
        lock(&self.jobs)
            .iter()
            .find(|j| j.dimension == dimension)
            .cloned()
    }

    /// Dimensions with a plan waiting for `confirm`.
    pub(crate) fn planned(&self) -> Vec<String> {
        let mut plans = lock(&self.plans);
        plans.retain(|_, p| p.at.elapsed() < CONFIRM_WINDOW);
        let mut out: Vec<String> = plans.keys().cloned().collect();
        out.sort();
        out
    }

    /// Pauses or continues the jobs of `dimension` (all: `None`); how many changed.
    pub(crate) fn set_paused(&self, dimension: Option<&str>, paused: bool) -> usize {
        let changed = self
            .list()
            .iter()
            .filter(|j| dimension.is_none_or(|d| d == j.dimension) && j.kind != Kind::Scan)
            .filter(|j| j.control.paused.swap(paused, Ordering::Relaxed) != paused)
            .count();
        self.update_awake();
        changed
    }

    /// Only a paused trim can sleep. Its pause is saved in run.json and restored on wake.
    /// A paused undo has no saved job and would lose its place and its resume button.
    fn update_awake(&self) {
        let jobs = lock(&self.jobs);
        let running = jobs
            .iter()
            .any(|j| j.kind != Kind::Trim || !j.control.paused.load(Ordering::Relaxed));
        // Under the lock: the last of two threads that change the jobs decides.
        self.store.keep_awake(running);
    }

    /// Cancels the jobs of `dimension` (all: `None`) after their region, and forgets its
    /// plans; how many.
    pub(crate) fn cancel(&self, dimension: Option<&str>) -> usize {
        let mut plans = lock(&self.plans);
        let before = plans.len();
        plans.retain(|d, _| dimension.is_some_and(|dimension| dimension != d));
        let dropped = before - plans.len();
        drop(plans);
        dropped
            + self
                .list()
                .iter()
                .filter(|j| dimension.is_none_or(|d| d == j.dimension))
                .filter(|j| !j.cancelled.swap(true, Ordering::Relaxed))
                .inspect(|j| j.control.stop.store(true, Ordering::Relaxed))
                .count()
    }

    fn remove(&self, job: &Arc<Job>) {
        lock(&self.jobs).retain(|j| !Arc::ptr_eq(j, job));
        self.update_awake();
    }

    pub(crate) fn stopping(&self) -> bool {
        self.stopping.load(Ordering::Relaxed)
    }

    /// The settings of a trim from the configuration, with an operator's own limit.
    pub(crate) fn settings(&self, seconds: Option<u32>) -> Settings {
        let int = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);
        Settings {
            max_inhabited_ticks: i64::from(seconds.unwrap_or(self.config.max_inhabited_seconds))
                * 20,
            protect_radius: int(self.config.protect_radius),
            spawn_radius: int(self.config.spawn_radius),
        }
    }
}

/// Waits while a job is paused or the ticks are slow.
pub(crate) struct Online<'a>(pub(crate) &'a Shared);

impl Pace for Online<'_> {
    fn proceed(&self, control: &Control) -> bool {
        loop {
            if control.stopped() || self.0.stopping() {
                return false;
            }
            if !control.paused.load(Ordering::Relaxed) && !self.0.store.busy() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// `overworld` of `minecraft:overworld`.
pub(crate) fn short(dimension: &str) -> &str {
    dimension.strip_prefix("minecraft:").unwrap_or(dimension)
}

/// Sends a line to the log and to the player who asked.
pub(crate) fn tell(source: Source, line: &Line) {
    hybrid_plugin::info!("{}", line.plain());
    if let Source::Player(uuid) = source {
        let _ = Player::new(uuid).send(Text::json(line.json()));
    }
}

fn busy() -> Line {
    text::error(t(
        "busy",
        "A trim, scan or undo of this world is running; wait for it or cancel it",
        vec![],
    ))
}

fn thread_failed() -> Line {
    text::error(t(
        "thread",
        "Could not start the work in the background",
        vec![],
    ))
}

/// Starts a named thread of the plugin.
fn thread(name: String, f: impl FnOnce() + Send + 'static) -> std::io::Result<JoinHandle<()>> {
    #[allow(
        clippy::disallowed_methods,
        reason = "the plugin's own threads: they run no code of others, and their frames are small"
    )]
    std::thread::Builder::new().name(name).spawn(f)
}

/// The host's message of an error.
pub(crate) fn why(e: &Error) -> String {
    e.message().map_or_else(|| e.to_string(), str::to_owned)
}

fn failed(e: &Error) -> Line {
    text::error(t("failed", "The trim stopped: %s", vec![value(why(e))]))
}

/// Why a world cannot be trimmed: a plugin generator, which may not generate the same chunks
/// again.
fn refuse(shared: &Shared, world: WorldHandle, dimension: &str) -> Option<Line> {
    let generator = shared.store.generator(world).ok()?;
    (!generator.is_empty()).then(|| {
        text::error(t(
            "plugin_generator",
            "%s is generated by %s, which may not generate removed chunks the same way again; \
             it is not trimmed",
            vec![value(short(dimension)), value(generator)],
        ))
    })
}

/// A new job, on the list unless the world runs one already.
pub(crate) fn new_job(
    shared: &Shared,
    (world, dimension): (WorldHandle, &str),
    kind: Kind,
    chunks: u64,
    source: Source,
) -> Option<Arc<Job>> {
    let mut jobs = lock(&shared.jobs);
    if jobs.iter().any(|j| j.dimension == dimension) {
        return None;
    }
    let job = Arc::new(Job {
        world,
        dimension: dimension.to_owned(),
        kind,
        control: Control::default(),
        cancelled: AtomicBool::new(false),
        chunks,
        backup: AtomicBool::new(false),
        source,
        thread: Mutex::new(None),
    });
    jobs.push(Arc::clone(&job));
    Some(job)
}

/// Starts a job's thread; `false` if it could not start.
pub(crate) fn spawn(
    shared: &Arc<Shared>,
    job: &Arc<Job>,
    work: impl FnOnce(&Arc<Shared>, &Arc<Job>) + Send + 'static,
) -> bool {
    let (s, j) = (Arc::clone(shared), Arc::clone(job));
    let spawned = thread(format!("Trim {}", short(&job.dimension)), move || {
        work(&s, &j);
        s.remove(&j);
    });
    match spawned {
        Ok(handle) => {
            *lock(&job.thread) = Some(handle);
            shared.update_awake();
            true
        }
        Err(e) => {
            hybrid_plugin::error!("Cannot start the trim thread: {e}");
            shared.remove(job);
            false
        }
    }
}

/// `trim start`: scans the world in the background and shows the plan to `source`.
pub(crate) fn start_scan(
    shared: &Arc<Shared>,
    (world, dimension): (WorldHandle, &str),
    seconds: Option<u32>,
    source: Source,
) -> Line {
    if let Some(refused) = refuse(shared, world, dimension) {
        return refused;
    }
    let Some(job) = new_job(shared, (world, dimension), Kind::Scan, 0, source) else {
        return busy();
    };
    let settings = shared.settings(seconds);
    let started = spawn(shared, &job, move |shared, job| {
        let store = &*shared.store;
        let pace = Online(shared);
        let result = work::protections(store, job.world, &settings, &job.control, &pace).and_then(
            |p| match p {
                Some(p) => work::scan(
                    store,
                    (job.world, &job.dimension),
                    &settings,
                    &p,
                    &job.control,
                    &pace,
                ),
                None => Ok(None),
            },
        );
        match result {
            Ok(Some(plan)) => {
                for line in crate::commands::preview(&plan, &settings) {
                    tell(job.source, &line);
                }
                lock(&shared.plans).insert(
                    job.dimension.clone(),
                    Planned {
                        world: job.world,
                        plan,
                        settings,
                        at: Instant::now(),
                    },
                );
            }
            Ok(None) if shared.stopping() => {}
            Ok(None) => tell(
                job.source,
                &text::text(t("scan.cancelled", "The scan was cancelled", vec![])),
            ),
            Err(e) => tell(job.source, &failed(&e)),
        }
    });
    if !started {
        return thread_failed();
    }
    text::text(t(
        "scanning",
        "Looking at the chunks of %s; the result follows here. Nothing is changed",
        vec![value(short(dimension))],
    ))
}

/// `trim confirm`: starts the trim of the plan `dimension` has (after the backup of a first
/// trim).
pub(crate) fn confirm(shared: &Arc<Shared>, dimension: &str, source: Source) -> Line {
    if shared.of(dimension).is_some() {
        return busy();
    }
    let planned = lock(&shared.plans)
        .remove(dimension)
        .filter(|p| p.at.elapsed() < CONFIRM_WINDOW);
    let Some(planned) = planned else {
        return text::error(t(
            "unconfirmed",
            "Nothing to confirm for this world: run /trim start first",
            vec![],
        ));
    };
    let world = planned.world;
    if let Some(refused) = refuse(shared, world, dimension) {
        return refused;
    }
    if planned.plan.chunks() == 0 {
        return text::text(t("preview.nothing", "Nothing to trim", vec![]));
    }
    let facts = match shared.store.facts(world) {
        Ok(facts) => facts,
        Err(e) => return failed(&e),
    };
    let needed = planned.plan.bytes().saturating_add(HEADROOM);
    if let Some(free) = facts.free_bytes
        && free < needed
    {
        return text::error(t(
            "disk",
            "Not enough free disk space for the undo store: %s needed, %s free",
            vec![value(text::bytes(needed)), value(text::bytes(free))],
        ));
    }
    let first = shared.store.runs(world).is_ok_and(|runs| runs.is_empty());
    let backup = first && shared.config.backup_first && facts.backups;
    let chunks = planned.plan.chunks();
    let format = if facts.format == trim_format::ANVIL {
        "anvil"
    } else {
        "hybrid"
    };
    let Some(job) = new_job(shared, (world, dimension), Kind::Trim, chunks, source) else {
        return busy();
    };
    job.backup.store(backup, Ordering::Relaxed);
    let start = Start::New(planned, format.to_owned());
    if !spawn(shared, &job, move |shared, job| {
        run_trim(shared, job, start);
    }) {
        return thread_failed();
    }
    if backup {
        return text::success(t(
            "backup",
            "Making the backup %s first; the trim of %s chunks starts once it is written",
            vec![value(BACKUP_LABEL), value(text::number(chunks))],
        ));
    }
    started(&job)
}

fn started(job: &Job) -> Line {
    text::success(t(
        "started",
        "Trimming %s chunks of %s",
        vec![
            value(text::number(job.chunks)),
            value(short(&job.dimension)),
        ],
    ))
    .hover(Line::text(
        "Progress every 30 seconds; /trim status shows it at any time",
    ))
}

/// What a trim thread starts from.
enum Start {
    /// A confirmed plan, with the world's format.
    New(Planned, String),
    /// An unfinished trim.
    Resume(String),
}

/// The backup before a first trim; `false` when the trim must not start.
fn backup_first(shared: &Shared, job: &Job) -> bool {
    if !job.backup.load(Ordering::Relaxed) {
        return true;
    }
    let result = shared.store.backup(BACKUP_LABEL);
    job.backup.store(false, Ordering::Relaxed);
    match result {
        Ok(()) => !job.cancelled.load(Ordering::Relaxed),
        // Backups are not set up: the trim goes on without.
        Err(e) if e.code() == ErrorCode::Unsupported => !job.cancelled.load(Ordering::Relaxed),
        Err(_) if shared.stopping() => false,
        Err(e) => {
            tell(
                job.source,
                &text::error(t(
                    "backup_failed",
                    "The backup before the trim failed (%s); nothing was trimmed",
                    vec![value(why(&e))],
                )),
            );
            false
        }
    }
}

/// A trim on its thread: the backup of a first trim, the run (new or resumed), the
/// protections, the regions.
fn run_trim(shared: &Arc<Shared>, job: &Arc<Job>, start: Start) {
    let store = &*shared.store;
    let run = match start {
        Start::New(planned, format) => {
            if !backup_first(shared, job) {
                return;
            }
            let created = store.run_create(job.world).and_then(|run| {
                let s = RunState {
                    plan: planned.plan,
                    settings: planned.settings,
                    format,
                    state: state::RUNNING.to_owned(),
                    next: 0,
                    removed: 0,
                    freed: 0,
                };
                work::save(store, job.world, &run, &s).map(|()| run)
            });
            match created {
                Ok(run) => run,
                Err(e) => {
                    tell(job.source, &failed(&e));
                    return;
                }
            }
        }
        Start::Resume(run) => run,
    };
    let pace = Online(shared);
    let result = work::load(store, job.world, &run).and_then(|mut s| {
        let Some(p) = work::protections(store, job.world, &s.settings, &job.control, &pace)? else {
            // Stopped while it looked at the places of players.
            if job.cancelled.load(Ordering::Relaxed) {
                state::CANCELLED.clone_into(&mut s.state);
                work::save(store, job.world, &run, &s)?;
            } else if job.control.paused.load(Ordering::Relaxed) {
                state::PAUSED.clone_into(&mut s.state);
                work::save(store, job.world, &run, &s)?;
            }
            return Ok(None);
        };
        work::trim(
            store,
            (job.world, &run),
            &p,
            (&job.control, &job.cancelled),
            &pace,
        )
        .map(Some)
    });
    let line = match result {
        Ok(Some(s)) if s.state == state::DONE => text::success(t(
            "finished",
            "Trim of %s finished: %s chunks removed, %s freed; /trim undo puts them back",
            vec![
                value(short(&job.dimension)),
                value(text::number(s.removed)),
                value(text::bytes(s.freed)),
            ],
        )),
        Ok(Some(s)) if s.state == state::CANCELLED => text::warning(t(
            "cancelled",
            "Trim of %s cancelled after %s chunks; /trim undo puts them back",
            vec![value(short(&job.dimension)), value(text::number(s.removed))],
        )),
        Ok(_) if shared.stopping() => return,
        Ok(_) => text::warning(t(
            "interrupted",
            "Trim of %s interrupted; it goes on with the next start",
            vec![value(short(&job.dimension))],
        )),
        Err(e) => failed(&e),
    };
    tell(job.source, &line);
}

/// `trim undo`: puts back the chunks of the newest trim of the world that was not undone.
pub(crate) fn undo(
    shared: &Arc<Shared>,
    (world, dimension): (WorldHandle, &str),
    source: Source,
) -> Line {
    if shared.of(dimension).is_some() {
        return busy();
    }
    let store = &*shared.store;
    let runs = store.runs(world).unwrap_or_default();
    let run = runs
        .into_iter()
        .rev()
        .find(|run| work::load(store, world, &run.id).is_ok_and(|s| s.state != state::UNDONE));
    let Some(run) = run else {
        return text::error(t("undo.none", "No trim of this world to undo", vec![]));
    };
    let Some(job) = new_job(shared, (world, dimension), Kind::Undo, 0, source) else {
        return busy();
    };
    let id = run.id.clone();
    let ok = spawn(shared, &job, move |shared, job| {
        let pace = Online(shared);
        let line = match work::undo(&*shared.store, (job.world, &id), &job.control, &pace) {
            Ok(_) if shared.stopping() => return,
            Ok(done) if done.stopped => text::warning(t(
                "undo.stopped",
                "Undo stopped after %s chunks; /trim undo goes on",
                vec![value(text::number(done.restored))],
            )),
            Ok(done) => {
                let mut line = text::success(t(
                    "undo.finished",
                    "Put back %s chunks of %s",
                    vec![
                        value(text::number(done.restored)),
                        value(short(&job.dimension)),
                    ],
                ));
                if done.present > 0 || done.damaged > 0 {
                    line = line.hover(Line::text(format!(
                        "{} chunks were generated again meanwhile, are loaded or have players \
                         near and stay as they are; {} undo files are damaged",
                        done.present, done.damaged
                    )));
                }
                line
            }
            Err(e) => failed(&e),
        };
        tell(job.source, &line);
    });
    if !ok {
        return thread_failed();
    }
    text::text(t(
        "undo.started",
        "Putting back the chunks of trim %s of %s",
        vec![value(run.id), value(short(dimension))],
    ))
}

/// `trim purge`: deletes the undo stores of the worlds (`worlds`: dimension and handle).
pub(crate) fn purge(
    shared: &Arc<Shared>,
    worlds: Vec<(WorldHandle, String)>,
    source: Source,
) -> Line {
    if worlds.iter().any(|(_, d)| shared.of(d).is_some()) {
        return busy();
    }
    let store = Arc::clone(&shared.store);
    let task = move || {
        let (mut runs, mut bytes) = (0, 0);
        for (world, dimension) in &worlds {
            for run in store.runs(*world).unwrap_or_default() {
                match store.run_remove(*world, &run.id) {
                    Ok(()) => {
                        runs += 1;
                        bytes += run.bytes;
                    }
                    Err(e) => {
                        hybrid_plugin::warn!(
                            "Cannot delete trim {} of {dimension}: {e}",
                            run.id
                        );
                    }
                }
            }
        }
        tell(
            source,
            &text::success(t(
                "purged",
                "Deleted the undo stores of %s trims (%s); they cannot be undone any more",
                vec![value(runs.to_string()), value(text::bytes(bytes))],
            )),
        );
    };
    if thread("Trim purge".into(), task).is_err() {
        return thread_failed();
    }
    text::text(t("purging", "Deleting undo stores", vec![]))
}

/// The loaded worlds with their dimensions.
pub(crate) fn worlds() -> Vec<(WorldHandle, String)> {
    let mut out = Vec::new();
    for world in hybrid_plugin::World::all().unwrap_or_default() {
        if let Ok(dimension) = crate::store::Server.dimension(world.0)
            && !dimension.is_empty()
        {
            out.push((world.0, dimension));
        }
    }
    out
}

/// Deletes the undo stores older than `keep-days` of finished trims, on a thread.
pub(crate) fn expire(shared: &Arc<Shared>) {
    let keep_days = shared.config.keep_days;
    if keep_days == 0 {
        return;
    }
    let cutoff = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
        .saturating_sub(u64::from(keep_days) * 86_400);
    let shared = Arc::clone(shared);
    let task = move || {
        let store = &*shared.store;
        for (world, dimension) in worlds() {
            for run in store.runs(world).unwrap_or_default() {
                if !expired(store, world, &run, cutoff) {
                    continue;
                }
                match store.run_remove(world, &run.id) {
                    Ok(()) => hybrid_plugin::info!(
                        "Deleted the expired trim undo store {} of {dimension}",
                        run.id
                    ),
                    Err(e) => {
                        hybrid_plugin::warn!(
                            "Cannot delete trim {} of {dimension}: {e}",
                            run.id
                        );
                    }
                }
            }
        }
    };
    let _ = thread("Trim expiry".into(), task);
}

/// Whether a trim's undo store expired: finished (or unreadable) and made before `cutoff`.
pub(crate) fn expired(
    store: &dyn Store,
    world: WorldHandle,
    run: &crate::store::StoredRun,
    cutoff: u64,
) -> bool {
    let finished = work::load(store, world, &run.id).map_or(true, |s| s.finished());
    finished && run.created < cutoff
}

/// At the start: goes on with the unfinished trims (one per world).
pub(crate) fn resume(shared: &Arc<Shared>) {
    let store = &*shared.store;
    for (world, dimension) in worlds() {
        for run in store.runs(world).unwrap_or_default() {
            let Ok(s) = work::load(store, world, &run.id) else {
                continue;
            };
            if !matches!(s.state.as_str(), state::RUNNING | state::PAUSED) {
                continue;
            }
            if refuse(shared, world, &dimension).is_some() {
                continue;
            }
            let Some(job) = new_job(
                shared,
                (world, &dimension),
                Kind::Trim,
                s.plan.chunks(),
                Source::Log,
            ) else {
                break;
            };
            job.control
                .paused
                .store(s.state == state::PAUSED, Ordering::Relaxed);
            hybrid_plugin::info!(
                "Going on with the trim of {dimension} from the last run ({} of {} regions done)",
                s.next,
                s.plan.regions.len()
            );
            let start = Start::Resume(run.id);
            spawn(shared, &job, move |shared, job| {
                run_trim(shared, job, start);
            });
            break;
        }
    }
}

/// When the plugin stops: every job ends after its region; waits up to a minute for them.
pub(crate) fn stop(shared: &Shared) {
    shared.stopping.store(true, Ordering::Relaxed);
    let jobs = shared.list();
    for job in &jobs {
        job.control.stop.store(true, Ordering::Relaxed);
    }
    let until = Instant::now() + Duration::from_secs(60);
    for job in jobs {
        let handle = lock(&job.thread).take();
        let Some(handle) = handle else {
            continue;
        };
        while !handle.is_finished() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        if handle.is_finished() {
            let _ = handle.join();
        } else {
            hybrid_plugin::warn!("The trim of {} did not end in time", job.dimension);
        }
    }
}

/// Every 30 seconds: the progress of running trims to the log and to who started them.
pub(crate) fn report(shared: &Shared) {
    for job in shared.list() {
        if job.kind == Kind::Scan || job.control.paused.load(Ordering::Relaxed) {
            continue;
        }
        tell(job.source, &progress_line(&job));
    }
}

/// `Trimming overworld: 40.0% (12/30 regions, 1,234 of 5,000 chunks removed, 20 MiB freed)`.
pub(crate) fn progress_line(job: &Job) -> Line {
    let c = &job.control;
    let done = c.regions_done.load(Ordering::Relaxed);
    let total = c.regions_total.load(Ordering::Relaxed).max(1);
    let permille = done.min(total).saturating_mul(1000) / total;
    let what = match job.kind {
        Kind::Scan => "Scanning",
        Kind::Trim if job.backup.load(Ordering::Relaxed) => {
            "Waiting for the backup before trimming"
        }
        Kind::Trim => "Trimming",
        Kind::Undo => "Undoing the trim of",
    };
    let details = match job.kind {
        Kind::Scan => format!(
            " ({done}/{total} regions, {} chunks looked at)",
            text::number(c.chunks_seen.load(Ordering::Relaxed))
        ),
        Kind::Trim => format!(
            " ({done}/{total} regions, {} of {} chunks removed, {} freed)",
            text::number(c.removed.load(Ordering::Relaxed)),
            text::number(job.chunks),
            text::bytes(c.freed.load(Ordering::Relaxed)),
        ),
        Kind::Undo => format!(
            " ({done}/{total} files, {} chunks put back)",
            text::number(c.removed.load(Ordering::Relaxed))
        ),
    };
    let mut line = Line::colored(format!("{what} "), text::TEXT)
        .append(text::name(short(&job.dimension)))
        .append(Line::colored(": ", text::TEXT))
        .append(value(format!("{}.{}%", permille / 10, permille % 10)))
        .append(Line::colored(details, text::TEXT));
    if c.paused.load(Ordering::Relaxed) {
        line = line.append(Line::colored(" paused", text::WARNING));
    }
    line
}

/// The trims of the undo stores, newest first, for `status`: dimension, id, state, undo
/// store size.
pub(crate) fn stored(shared: &Shared) -> Vec<(String, String, RunState, u64)> {
    let store = &*shared.store;
    let mut out = Vec::new();
    for (world, dimension) in worlds() {
        for run in store.runs(world).unwrap_or_default() {
            if let Ok(s) = work::load(store, world, &run.id) {
                out.push((dimension.clone(), run.id, s, run.bytes));
            }
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}
