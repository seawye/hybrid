//! The running session, shared by every world ([`Recorder`], `Global::session`).
//!
//! The server thread starts and ends sessions and counts their ticks between the world ticks
//! ([`Recorder::begin_server_tick`], [`Recorder::end_server_tick`]); each world copies its
//! dimension into the snapshot and captures its part of a checkpoint at the start of its tick
//! ([`Recorder::duties`]) and writes the joins, packets, dimension changes and leaves of its
//! players while it ticks. Players are kept by UUID, so one keeps its anonymous id when it
//! changes dimension.

use hybrid_data::names;
use std::io::{BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use hybrid_chunk::slots::WorldInfo;
use hybrid_game::entities::Entities;
use hybrid_storage::upgrade::Upgrades;
use hybrid_world::entity::EntityId;

use super::checkpoint::{CheckpointPart, Parts};
use super::copy::{copy_dir, copy_packs, copy_tree_all, is_own_format, to_anvil};
use super::{
    Activity, MAX_MARK_NOTE, MAX_MARKS, Mark, RESUME_GAP, RecordingState, SessionStart, Untracked,
    dig_json, dimension_folder, mark_complete, player_fields, utc_name,
};
use crate::world::WorldId;

pub(crate) mod players;

/// The session recording of the server (`debug.session-recording`).
pub(crate) struct Recorder {
    /// Whether recording is on; while it is off every call returns at once.
    on: AtomicBool,
    state: Mutex<State>,
}

impl std::fmt::Debug for Recorder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recorder")
            .field("on", &self.is_on())
            .finish_non_exhaustive()
    }
}

impl Default for Recorder {
    fn default() -> Self {
        Recorder {
            on: AtomicBool::new(false),
            state: Mutex::new(State::default()),
        }
    }
}

#[derive(Default)]
struct State {
    /// Folder of the sessions; `None` records nothing.
    dir: Option<PathBuf>,
    session: Option<Session>,
    /// Ticks between two checkpoints; 0 writes none.
    checkpoint_ticks: u64,
    /// Ticks after which a session ends and the next one starts; 0: no limit.
    max_ticks: u64,
    /// The server's settings that change the simulation ([`super::server_settings`]), JSON.
    server: String,
    /// The players that keep a session running, per world, at the end of its last tick.
    present: Vec<(WorldId, usize)>,
    /// The threads finishing ended sessions (joined at the stop).
    finishing: Vec<JoinHandle<()>>,
}

impl Drop for State {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A recorded player.
struct Recorded {
    uuid: u128,
    /// Its anonymous id (`p0`, ...).
    name: String,
    /// The world it is in; `None` while it travels between worlds.
    world: Option<WorldId>,
    entity: EntityId,
    network_id: i32,
    /// The dimension it was last recorded in.
    dimension: String,
    /// Whether it keeps the session running (test bots do not).
    counts: bool,
}

pub(super) struct Session {
    dir: PathBuf,
    out: BufWriter<hybrid_platform::fs::File>,
    /// The server tick of session tick 0.
    start: u64,
    /// The session tick of the server tick running or just ended.
    tick: u64,
    /// Whether the server tick of `tick` has ended (commands between ticks count for the next).
    between: bool,
    players: Vec<Recorded>,
    /// The anonymous ids of the recorded Bedrock players.
    bedrock: Vec<String>,
    joins: u32,
    /// `meta.json` without its closing brace, once the overworld's snapshot is taken.
    meta_head: Option<String>,
    marks: Vec<(u64, String)>,
    activity: Activity,
    /// The last recorded position of each anonymous player.
    positions: Vec<(String, [f64; 3])>,
    /// The last tick in which a player moved.
    moved_tick: Option<u64>,
    /// The plugins' intervention count at the last server tick.
    interventions: Option<u64>,
    /// The own commands' intervention count at the last server tick.
    own_interventions: Option<u64>,
    /// The last `untracked` entry written (no repeats within a tick).
    untracked: Option<String>,
    /// The first tick after an untracked change or respawn that has no checkpoint yet.
    resume: Option<u64>,
    /// The tick of the last checkpoint.
    checkpointed: Option<u64>,
    /// The tick of the last `untracked` entry.
    last_untracked: Option<u64>,
    /// The anonymous ids of the recorded players that were operators when they joined.
    operators: Vec<String>,
    /// The reloads applied when it started: another count ends it.
    packs_applied: u64,
    /// The worlds that still copy their dimension into the snapshot.
    snapshots: Vec<WorldId>,
    /// The checkpoint being captured and the worlds that still capture their part.
    capture: Option<(Arc<Parts>, Vec<WorldId>)>,
    /// The last checkpoint.
    checkpointing: Option<Arc<Parts>>,
    /// Snapshot conversions and checkpoint writers.
    threads: Vec<JoinHandle<()>>,
}

/// What a world does for the session at the start of its tick.
#[derive(Default)]
pub(crate) struct Duties {
    /// Copy its dimension into the snapshot folder (saved and flushed first).
    pub(crate) snapshot: Option<PathBuf>,
    /// Capture its part of a checkpoint.
    pub(crate) checkpoint: Option<CheckpointPart>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn is_overworld(global: &crate::global::Global, world: WorldId) -> bool {
    global.world.dimensions.name(world) == Some(names::dimension::OVERWORLD)
}

impl Recorder {
    /// Records sessions into `dir`, or nothing; a checkpoint every `checkpoint_minutes` (0:
    /// none), sessions of at most `max_minutes` (0: no limit).
    pub(crate) fn new(
        dir: Option<PathBuf>,
        checkpoint_minutes: u32,
        max_minutes: u32,
        config: &hybrid_config::Config,
    ) -> Recorder {
        Recorder {
            on: AtomicBool::new(dir.is_some()),
            state: Mutex::new(State {
                dir,
                checkpoint_ticks: u64::from(checkpoint_minutes) * 1200,
                max_ticks: u64::from(max_minutes) * 1200,
                server: super::server_settings(config),
                session: None,
                present: Vec::new(),
                finishing: Vec::new(),
            }),
        }
    }

    /// Whether recording is on.
    pub(crate) fn is_on(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    /// Turns recording off after a failure.
    fn turn_off(&self, state: &mut State, why: &str) {
        log::error!("Session recording is off: {why}");
        state.end("recording failed");
        state.dir = None;
        self.on.store(false, Ordering::Relaxed);
    }

    /// Before the worlds tick server tick `tick` (the `worlds` are loaded): ends a session
    /// whose data packs changed, starts one when a player is in a world, notes untracked
    /// plugin and own command changes and plans a due checkpoint.
    pub(crate) fn begin_server_tick(
        &self,
        tick: u64,
        worlds: &[WorldId],
        global: &crate::global::Global,
    ) {
        if !self.is_on() {
            return;
        }
        let mut state = self.state();
        let state = &mut *state;
        state.present.retain(|(w, _)| worlds.contains(w));
        let applied = global.systems.packs.applied();
        if state
            .session
            .as_ref()
            .is_some_and(|s| s.packs_applied != applied)
        {
            state.end("the data packs changed");
        }
        if state.session.is_none()
            && state.present.iter().any(|(_, n)| *n > 0)
            && let Some(root) = state.dir.clone()
        {
            match Session::create(&root, tick, worlds, applied) {
                Ok(session) => state.session = Some(session),
                Err(e) => return self.turn_off(state, &e),
            }
        }
        let (checkpoint_ticks, overworld) = (
            state.checkpoint_ticks,
            worlds.iter().copied().find(|w| is_overworld(global, *w)),
        );
        let Some(session) = &mut state.session else {
            return;
        };
        session.tick = tick - session.start;
        session.between = false;
        session.interventions(global);
        session.plan_checkpoint(checkpoint_ticks, overworld, global.departures.pending());
    }

    /// After every world ticked: players that left while travelling, the end of a session
    /// without players or at its length limit, and the regular writes.
    pub(crate) fn end_server_tick(&self, global: &crate::global::Global) {
        if !self.is_on() {
            return;
        }
        let mut state = self.state();
        let state = &mut *state;
        let Some(session) = &mut state.session else {
            return;
        };
        session.between = true;
        session.travellers_gone(global);
        if session.moved_tick == Some(session.tick) {
            session.activity.moving_ticks += 1;
        }
        let ticks = session.tick + 1;
        // Recorded players are online (travelling, or placed after their world's tick), the
        // others count where they are.
        let running =
            state.present.iter().any(|(_, n)| *n > 0) || session.players.iter().any(|p| p.counts);
        if !running {
            state.end("no players");
        } else if state.max_ticks != 0 && ticks >= state.max_ticks {
            // The next tick starts a new session with the players still online.
            state.end("the length limit was reached");
        } else if ticks.is_multiple_of(200) {
            let _ = session.out.flush();
            if ticks.is_multiple_of(1200) {
                session.write_meta(false);
            }
        }
    }

    /// What `world` does for the session at the start of its tick, before its packets.
    pub(crate) fn duties(&self, world: WorldId, dimension: &str) -> Duties {
        if !self.is_on() {
            return Duties::default();
        }
        let mut state = self.state();
        let Some(session) = &mut state.session else {
            return Duties::default();
        };
        let mut duties = Duties::default();
        if let Some(i) = session.snapshots.iter().position(|w| *w == world) {
            session.snapshots.swap_remove(i);
            duties.snapshot = Some(session.dir.join(dimension_folder(dimension)));
        }
        if let Some((parts, worlds)) = &mut session.capture
            && let Some(i) = worlds.iter().position(|w| *w == world)
        {
            worlds.swap_remove(i);
            let players = session
                .players
                .iter()
                .filter(|p| p.world == Some(world))
                .map(|p| p.entity)
                .collect();
            duties.checkpoint = Some(CheckpointPart {
                parts: Arc::clone(parts),
                folder: PathBuf::from(dimension_folder(dimension)),
                players,
            });
        }
        if session.capture.as_ref().is_some_and(|c| c.1.is_empty()) {
            session.capture = None;
        }
        duties
    }

    /// Copies the saved chunk files of the world `info` (of `dimension`) into `target`; the
    /// overworld also gives the session's metadata (`start`). A failure turns recording off.
    pub(crate) fn snapshot(
        &self,
        info: &WorldInfo,
        target: &Path,
        start: Option<&SessionStart>,
        journal: Option<&hybrid_storage::journal::Journal>,
    ) {
        let started = hybrid_platform::time::now();
        // Copied without the lock: the worlds copy their dimensions at the same time.
        let copied = snapshot_dimension(info, target, journal);
        let mut state = self.state();
        let state = &mut *state;
        let converting = match copied {
            Ok(c) => c,
            Err(e) => return self.turn_off(state, &e),
        };
        let server = state.server.clone();
        let Some(session) = &mut state.session else {
            return;
        };
        session.threads.extend(converting);
        if let Some(start) = start {
            session.started(start, &server);
        }
        log::info!(
            "Session recording: {} copied into {} in {:.1} s",
            info.dir.display(),
            target.display(),
            started.elapsed().as_secs_f64()
        );
    }

    /// Writes the checkpoint part of a world (taken on its thread, which took `capture` for
    /// it) in the background; the overworld also gives the session's state (`start`).
    pub(crate) fn checkpoint(
        &self,
        part: CheckpointPart,
        info: &WorldInfo,
        start: Option<&SessionStart>,
        chunks: Vec<hybrid_world::chunks::CheckpointChunk>,
        entities: &Entities,
        capture: std::time::Duration,
    ) {
        let mut state = self.state();
        let Some(session) = &mut state.session else {
            part.parts.skip();
            return;
        };
        let _ = session.out.flush();
        let players = session.checkpoint_players(&part.players, entities);
        if players.len() < part.players.len() {
            // A player left the world between the plan and the capture (a command sent it into
            // another dimension): the checkpoint follows once it arrived.
            part.parts.skip();
            session.checkpointed = None;
            session.resume = Some(session.resume.unwrap_or(session.tick + 1));
            return;
        }
        if let Some(start) = start {
            part.parts.set_head(start);
        }
        match part.write(info, chunks, players, capture) {
            Ok(thread) => session.threads.push(thread),
            Err(e) => log::warn!("Session checkpoint: {e}"),
        }
    }

    /// A command of the server (`kind`: `console`, `rcon`, `server`) that runs before the next
    /// tick: an `untracked` entry when it may change what a replay compares.
    pub(crate) fn server_command(&self, kind: &str, command: &str) {
        if !self.is_on() || !super::untracked_effect(command) {
            return;
        }
        if let Some(session) = &mut self.state().session {
            let tick = session.now();
            session.untracked(
                tick,
                Untracked::Command,
                &format!("{kind} {}", super::root(command)),
                None,
            );
        }
    }

    /// `/hybrid session`: whether recording is on and the running session.
    pub(crate) fn recording_state(&self) -> RecordingState {
        let state = self.state();
        RecordingState {
            on: state.dir.is_some(),
            session: state.session.as_ref().map(|s| {
                let name = s
                    .dir
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                (name, s.now(), s.marks.len())
            }),
        }
    }

    /// `/hybrid session mark [<note>]`: marks the running session for checking at its
    /// current tick. At most [`MAX_MARKS`] marks of [`MAX_MARK_NOTE`] characters, one per
    /// second; `meta.json` gets the first one at once, the others with its next regular write.
    pub(crate) fn mark(&self, note: &str) -> Mark {
        let mut state = self.state();
        let Some(session) = state.session.as_mut() else {
            return Mark::NoSession;
        };
        let tick = session.now();
        let recent = session.marks.last().is_some_and(|(t, _)| tick < t + 20);
        if session.marks.len() >= MAX_MARKS || recent {
            return Mark::Limited;
        }
        let first = session.marks.is_empty();
        session
            .marks
            .push((tick, note.chars().take(MAX_MARK_NOTE).collect()));
        if first {
            let _ = session.out.flush();
            session.write_meta(false);
        }
        log::info!("Session {} marked at tick {tick}", session.dir.display());
        Mark::Marked(tick)
    }

    /// At the server's stop, after the worlds stopped: ends the running session and waits
    /// until everything is written.
    pub(crate) fn stop(&self) {
        self.state().stop();
    }
}

impl State {
    /// Ends the running session.
    fn end(&mut self, why: &str) {
        let Some(mut session) = self.session.take() else {
            return;
        };
        let _ = session.out.flush();
        session.write_meta(true);
        if let Some((parts, worlds)) = session.capture.take() {
            for _ in worlds {
                parts.skip();
            }
        }
        log::info!(
            "Session recording ended after {} ticks ({why}): {}",
            session.tick + 1,
            session.dir.display()
        );
        // Marked complete once its snapshot conversions and checkpoints are written.
        let threads = std::mem::take(&mut session.threads);
        let dir = session.dir;
        let shown = dir.display().to_string();
        let spawned =
            hybrid_platform::thread::named("session-finish".to_owned()).spawn(move || {
                for thread in threads {
                    let _ = thread.join();
                }
                mark_complete(&dir);
            });
        match spawned {
            Ok(t) => self.finishing.push(t),
            Err(e) => log::warn!("Session {shown}: {e}"),
        }
        self.finishing.retain(|t| !t.is_finished());
    }

    fn stop(&mut self) {
        self.end("the server stops");
        for thread in self.finishing.drain(..) {
            let _ = thread.join();
        }
    }
}

/// Copies the chunk, entity and POI files and the saved data (`data/`: the dragon fight, the
/// border, the chunk tickets...) of the saved world `info` into `target`; a world in
/// the own format goes into `<target>-own` first and is converted to Anvil into `target` by
/// the returned thread.
fn snapshot_dimension(
    info: &WorldInfo,
    target: &Path,
    journal: Option<&hybrid_storage::journal::Journal>,
) -> Result<Option<JoinHandle<()>>, String> {
    let world_dir = &info.dir;
    // The tick waits for the copy only; a world in the own format is converted afterwards.
    let mut name = target.as_os_str().to_owned();
    name.push("-own");
    let copy = PathBuf::from(name);
    let files = || {
        for folder in ["region", "entities", "poi"] {
            copy_dir(&world_dir.join(folder), &copy.join(folder))?;
        }
        copy_tree_all(&world_dir.join("data"), &copy.join("data"))
    };
    match journal {
        Some(j) => j.snapshot_dimension(world_dir, &copy, files),
        None => files(),
    }
    .map_err(|e| format!("copying the world into {}: {e}", copy.display()))?;
    if !is_own_format(&copy) {
        hybrid_platform::fs::rename(&copy, target).map_err(|e| e.to_string())?;
        return Ok(None);
    }
    let upgrades = match world_dir
        .ancestors()
        .find(|d| hybrid_storage::format::marker_path(d).is_file())
    {
        Some(level) => Upgrades::load(level).map_err(|e| e.to_string())?,
        None => Upgrades::none(),
    };
    let (info, target) = (info.clone(), target.to_path_buf());
    hybrid_platform::thread::named("session-snapshot".to_owned())
        .spawn(move || to_anvil(&info, &copy, &target, &upgrades))
        .map(Some)
        .map_err(|e| e.to_string())
}

impl Session {
    /// A new session in a folder of `root` from server tick `start`, whose `worlds` copy their
    /// dimensions at the start of that tick.
    fn create(
        root: &Path,
        start: u64,
        worlds: &[WorldId],
        packs_applied: u64,
    ) -> Result<Session, String> {
        let dir = root.join(utc_name(hybrid_platform::time::wall()));
        hybrid_platform::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let file = hybrid_platform::fs::File::create(dir.join("packets.jsonl"))
            .map_err(|e| e.to_string())?;
        log::info!("Session recording started in {}", dir.display());
        Ok(Session {
            dir,
            out: BufWriter::new(file),
            start,
            tick: 0,
            between: false,
            players: Vec::new(),
            bedrock: Vec::new(),
            joins: 0,
            meta_head: None,
            marks: Vec::new(),
            activity: Activity::default(),
            positions: Vec::new(),
            moved_tick: None,
            interventions: None,
            own_interventions: None,
            untracked: None,
            resume: None,
            checkpointed: None,
            last_untracked: None,
            operators: Vec::new(),
            packs_applied,
            snapshots: worlds.to_vec(),
            capture: None,
            checkpointing: None,
            threads: Vec::new(),
        })
    }

    /// The overworld's snapshot is taken: the data packs are copied and `meta.json` written.
    fn started(&mut self, start: &SessionStart, server: &str) {
        let packs = copy_packs(&start.packs, &self.dir.join("level").join("datapacks"));
        self.meta_head = Some(format!(
            "{{\"format\":{},\"minecraft\":\"{}\",\"protocol\":{},\"data_version\":{},\
             \"hybrid\":\"{}\",\"seed\":{},\"day_time\":{},\"game_time\":{},\
             \"weather\":\"{}\",\"difficulty\":\"{}\",\
             \"server\":{server},\"settings\":{},\"datapacks\":{packs}",
            super::FORMAT,
            hybrid_data::version::VERSION_ID,
            hybrid_data::version::PROTOCOL_VERSION,
            hybrid_data::version::DATA_VERSION,
            env!("CARGO_PKG_VERSION"),
            start.seed,
            start.day_time,
            start.game_time,
            start.weather,
            start.difficulty,
            start.settings
        ));
        self.write_meta(false);
    }

    /// The tick a command between ticks counts for: the next one.
    fn now(&self) -> u64 {
        self.tick + u64::from(self.between)
    }

    /// Notes the plugins' and own commands' changes since the last server tick.
    fn interventions(&mut self, global: &crate::global::Global) {
        let plugins = global.plugin.plugins.interventions();
        if self
            .interventions
            .replace(plugins)
            .is_some_and(|last| last != plugins)
        {
            self.untracked(self.tick, Untracked::Plugin, "plugin", None);
        }
        let own = global.diagnostics.own_interventions.load(Ordering::Relaxed);
        if self
            .own_interventions
            .replace(own)
            .is_some_and(|last| last != own)
        {
            self.untracked(self.tick, Untracked::Own, "own command", None);
        }
    }

    /// Plans a checkpoint before this tick's packets when one is due: regularly every
    /// `every` ticks, and as soon as possible after a respawn or untracked change (at most one per
    /// [`RESUME_GAP`] ticks). Not while a player waits to change worlds (`travelling`) or
    /// travels between them (no world has it), nor while the last one is being written. The
    /// `overworld` captures the session's state.
    fn plan_checkpoint(&mut self, every: u64, overworld: Option<WorldId>, travelling: bool) {
        if let Some((parts, worlds)) = self.capture.take() {
            // A world that did not tick since: the checkpoint is left out.
            log::warn!("Session checkpoint left out: not every world captured its part");
            for _ in worlds {
                parts.skip();
            }
        }
        let regular = every != 0 && self.tick != 0 && self.tick.is_multiple_of(every);
        let resume = self.resume.is_some_and(|t| self.tick >= t)
            && self
                .checkpointed
                .is_none_or(|last| self.tick >= last + RESUME_GAP);
        if !(regular || resume)
            || self.players.is_empty()
            || travelling
            || self.players.iter().any(|p| p.world.is_none())
        {
            return;
        }
        if self.checkpointing.as_ref().is_some_and(|p| !p.is_done()) {
            if regular {
                log::warn!(
                    "Session checkpoint at tick {} left out: the last one is still being written",
                    self.tick
                );
            }
            return;
        }
        let mut worlds: Vec<WorldId> = self.players.iter().filter_map(|p| p.world).collect();
        worlds.extend(overworld);
        worlds.sort_unstable_by_key(|w| w.0);
        worlds.dedup();
        let parts = Arc::new(Parts::new(
            self.dir.join("checkpoints"),
            self.tick,
            worlds.len(),
        ));
        // A change noted for this tick (a command before it) may come after the checkpoint.
        self.resume = self
            .last_untracked
            .filter(|&t| t >= self.tick)
            .map(|t| t + 1);
        self.checkpointed = Some(self.tick);
        self.checkpointing = Some(Arc::clone(&parts));
        self.capture = Some((parts, worlds));
    }

    /// The JSON objects of the recorded `players` for a checkpoint's `state.json`.
    fn checkpoint_players(&self, players: &[EntityId], entities: &Entities) -> Vec<String> {
        let mut out = Vec::new();
        for (id, player) in entities.all_players() {
            let (Some(entity), Some(recorded)) = (
                entities.store.get(id),
                self.players
                    .iter()
                    .find(|p| p.entity == id && players.contains(&id)),
            ) else {
                continue;
            };
            let name = &recorded.name;
            out.push(format!(
                "{{\"name\":\"{name}\",\"op\":{},{},\"dig\":{}}}",
                self.operators.contains(name),
                player_fields(
                    entity.pos(),
                    entity.rot(),
                    player,
                    self.bedrock.contains(name),
                    &recorded.dimension
                ),
                dig_json(player.connection.play.dig_state())
            ));
        }
        out
    }

    /// Writes `meta.json` with the ticks, marks and activity so far (replaced atomically).
    fn write_meta(&self, ended: bool) {
        use std::fmt::Write as _;
        let Some(head) = &self.meta_head else {
            return;
        };
        let a = &self.activity;
        let mut meta = format!(
            "{head},\"ticks\":{},\"ended\":{ended},\"marked\":{},\"marks\":[",
            self.now(),
            !self.marks.is_empty()
        );
        for (i, (tick, note)) in self.marks.iter().enumerate() {
            let _ = write!(
                meta,
                "{}{{\"tick\":{tick},\"note\":{}}}",
                if i == 0 { "" } else { "," },
                serde_json::Value::String(note.clone())
            );
        }
        let _ = writeln!(
            meta,
            "],\"activity\":{{\"score\":{},\"digging\":{},\"block_uses\":{},\"item_uses\":{},\
             \"entities\":{},\"inventory\":{},\"commands\":{},\"moving_ticks\":{}}},\
             \"bedrock_players\":{}}}",
            a.score(),
            a.digging,
            a.block_uses,
            a.item_uses,
            a.entities,
            a.inventory,
            a.commands,
            a.moving_ticks,
            serde_json::Value::from(self.bedrock.clone())
        );
        let tmp = self.dir.join("meta.json.tmp");
        if let Err(e) = hybrid_platform::fs::write(&tmp, meta)
            .and_then(|()| hybrid_platform::fs::rename(&tmp, self.dir.join("meta.json")))
        {
            log::warn!("Cannot write {}/meta.json: {e}", self.dir.display());
        }
    }

    /// Writes an `untracked` entry for `tick`, unless the last one was the same.
    fn untracked(&mut self, tick: u64, kind: Untracked, what: &str, player: Option<&str>) {
        use std::fmt::Write as _;
        let mut line = format!(
            "{{\"tick\":{tick},\"untracked\":{},\"kind\":\"{}\"",
            serde_json::Value::String(what.to_owned()),
            kind.name()
        );
        if let Some(p) = player {
            let _ = write!(line, ",\"player\":\"{p}\"");
        }
        line.push('}');
        self.resume.get_or_insert(tick + 1);
        self.last_untracked = Some(tick);
        if self.untracked.as_deref() != Some(line.as_str()) {
            self.write(&line);
            self.untracked = Some(line);
        }
    }

    fn write(&mut self, line: &str) {
        let _ = self
            .out
            .write_all(line.as_bytes())
            .and_then(|()| self.out.write_all(b"\n"));
    }
}
