//! Startup, the tick loop (a port of Vanilla's `MinecraftServer.runServer`), world threads,
//! global phases, autosave, config reload and shutdown.
use hybrid_platform::fs::{self, File};
use hybrid_platform::thread::mailbox::{Receiver, Sender};
use hybrid_platform::time::{Duration, Instant};
use std::collections::VecDeque;
use std::io::Write as _;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::{fmt, io};

use hybrid_chunk::slots::{
    ChunkGeneratorProvider, ChunkStoreProvider, DimensionId, LightEngineProvider,
};
use hybrid_config::{Config, HYBRID_FILE, Profile};
use hybrid_light::BfsLightEngineProvider;
use hybrid_storage::player_data::{
    PlayerDataStore, PlayerDataStoreProvider, PlayerDataWorld, PlayerFilesProvider,
};
use hybrid_storage::writer::FileWriter;
use hybrid_storage::{IoPool, RegionStoreProvider, StoreSettings, WorldFormat, WorldLayout};
use hybrid_world::chunks::SaveSettings;
use hybrid_world::entity::NetworkIds;
use hybrid_world::tracking::{ChunkTrackerProvider, EntityTrackerProvider};

use crate::compute::{Compute, ComputePool, Scheduler};
use crate::global::Global;
use crate::net::{NetState, VanillaPack};
use crate::player_list::{PlayerList, Uuid};
use crate::slot::{Origin, Slot, SlotError};
use crate::tick_rate::{NANOS_PER_SECOND, TickRateManager};
use crate::watchdog::{Heartbeat, ServerPhase, WatchState, Watchdog};
use crate::world::{ServerWorld, TickContext, WorldId, WorldTask};
use crate::{budget::Budget, clock::Clock};
use hybrid_net::VirtualOpener;

pub use hybrid_server_state::VANILLA_DIMENSIONS;

/// How far behind the server must be before "Can't keep up!" (plus 20 ticks).
const OVERLOADED_THRESHOLD: u64 = NANOS_PER_SECOND;
/// Ticks between the hand-backs of freed memory to the system ([`Budget::release_memory`]).
const MEMORY_RELEASE_TICKS: u64 = 600;
/// Compute pool priority of the hand-backs: before chunk jobs. On one core generation for
/// explorers never catches up, so a job behind chunk jobs never ran and freed memory stayed
/// resident for the whole time (#321); a hand-back takes a few milliseconds.
const MEMORY_RELEASE_PRIORITY: u32 = 0;
/// Minimum time between two "Can't keep up!" warnings (plus 100 ticks).
const OVERLOADED_WARNING_INTERVAL: u64 = 10 * NANOS_PER_SECOND;

/// Work that runs on the server thread in the global pre-phase, with `&mut` to everything.
pub type GlobalTask = Box<dyn FnOnce(&mut Server) + Send + 'static>;

enum ServerMsg {
    Console(String),
    Global(GlobalTask),
    Stop,
    /// A task for a world owned by the server thread (sequential mode).
    WorldTask(WorldId, WorldTask),
    /// A world thread finished its tick (parallel mode).
    WorldTicked(WorldId, Vec<(WorldId, WorldTask)>),
    /// A world thread panicked.
    WorldCrashed(WorldId),
    /// A login or a finished configuration waits in the network's arrivals: decided and
    /// placed between ticks, like Vanilla's `server.execute`.
    Arrivals,
    /// Plugin tasks wait to run between ticks (`task_flag::BETWEEN_TICKS`), like Vanilla's
    /// `server.execute`.
    PluginTasks,
}

enum Route {
    Server,
    World(Sender<WorldMsg>),
}

/// How tasks reach each world, by world index; `None` for unloaded worlds.
type Routes = Arc<std::sync::RwLock<Vec<Option<Arc<Route>>>>>;

/// Who owns the worlds, by world index; `None` for unloaded extra worlds.
enum Worlds {
    /// The server thread ticks all worlds one after another (exact Vanilla order).
    Sequential(Vec<Option<ServerWorld>>),
    /// Each world has its own thread; the server thread coordinates.
    Parallel(Vec<Option<WorldThread>>),
}

/// Puts a built world into the slot of its index: on its own thread in parallel mode, with a
/// chunk waker through the server thread in sequential mode.
#[allow(clippy::too_many_arguments, reason = "wires up separate parts")]
fn attach_world(
    worlds: &mut Worlds,
    routes: &Routes,
    mut world: ServerWorld,
    compute: &Compute,
    budget: &Arc<Budget>,
    global: &Arc<Global>,
    sender: &Sender<ServerMsg>,
    watch: &WatchState,
) -> Result<(), StartError> {
    let id = world.id();
    world.start_reports();
    watch.register_world(world.dimension(), Arc::clone(&world.phase));
    let route = match worlds {
        Worlds::Parallel(threads) => {
            let heartbeat = Arc::new(Heartbeat::new(format!("World {}", world.dimension())));
            watch.register(Arc::clone(&heartbeat));
            let thread =
                spawn_world_thread(world, compute, budget, global, sender.clone(), heartbeat)?;
            let tasks = thread.sender.clone();
            crate::plugins::wake_owner_with(global, id, move |t| {
                drop(tasks.send(WorldMsg::Task(t)));
            });
            let route = Route::World(thread.sender.clone());
            put(threads, id, thread);
            route
        }
        Worlds::Sequential(worlds) => {
            let wake = sender.clone();
            let dims = global.world.dimensions.clone();
            let generation = dims.generation(id);
            world.set_chunk_waker(Arc::new(move || {
                let _ = wake.send(ServerMsg::WorldTask(
                    id,
                    Box::new({
                        let dims = dims.clone();
                        move |w| {
                            if dims.generation(id) == generation {
                                w.pump_chunks();
                            }
                        }
                    }),
                ));
            }));
            let tasks = sender.clone();
            crate::plugins::wake_owner_with(global, id, move |t| {
                drop(tasks.send(ServerMsg::WorldTask(id, t)));
            });
            put(worlds, id, world);
            Route::Server
        }
    };
    put(
        &mut routes.write().unwrap_or_else(PoisonError::into_inner),
        id,
        Arc::new(route),
    );
    Ok(())
}

/// Sets the slot of a world, growing the list.
fn put<T>(slots: &mut Vec<Option<T>>, id: WorldId, value: T) {
    if slots.len() <= id.index() {
        slots.resize_with(id.index() + 1, || None);
    }
    slots[id.index()] = Some(value);
}

/// A handle to a running server, usable from any thread (console, network, signals).
#[derive(Clone)]
pub struct ServerHandle {
    sender: Sender<ServerMsg>,
    routes: Routes,
}

impl fmt::Debug for ServerHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerHandle").finish_non_exhaustive()
    }
}

impl ServerHandle {
    /// Asks the server to stop after the current tick.
    pub fn stop(&self) {
        let _ = self.sender.send(ServerMsg::Stop);
    }

    /// Queues a console command for the next global post-phase (after the worlds ticked).
    pub fn console(&self, line: String) {
        let _ = self.sender.send(ServerMsg::Console(line));
    }

    /// Queues work for the next global pre-phase.
    pub fn run_global(&self, task: impl FnOnce(&mut Server) + Send + 'static) {
        let _ = self.sender.send(ServerMsg::Global(Box::new(task)));
    }

    /// Runs work on a world between its ticks; `false` for an unknown world or a stopped server.
    pub fn run_in_world(
        &self,
        world: WorldId,
        task: impl FnOnce(&mut ServerWorld) + Send + 'static,
    ) -> bool {
        let route = self
            .routes
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(world.index())
            .cloned()
            .flatten();
        let Some(route) = route else { return false };
        // A queued task pins this generation until execution or cancellation.
        let pin = Arc::clone(&route);
        let task: WorldTask = Box::new(move |w| {
            let _pin = pin;
            task(w);
        });
        match &*route {
            Route::Server => self.sender.send(ServerMsg::WorldTask(world, task)).is_ok(),
            Route::World(sender) => sender.send(WorldMsg::Task(task)).is_ok(),
        }
    }
}

/// A running server. [`Server::run`] runs the tick loop on the calling thread until stopped.
pub struct Server {
    dir: PathBuf,
    config: Config,
    hardware: crate::hardware::Hardware,
    compute: Compute,
    budget: Arc<Budget>,
    global: Arc<Global>,
    /// The handle and the operator tools ([`crate::frame`]).
    frame: Arc<crate::frame::Frame>,
    worlds: Worlds,
    routes: Routes,
    sender: Sender<ServerMsg>,
    receiver: Receiver<ServerMsg>,
    /// Global tasks and console commands that came in, for the next global phase.
    global_queue: VecDeque<ServerMsg>,
    /// Console commands the pre-phase took, for the start of the post-phase.
    console_lines: VecDeque<String>,
    remote_menus: Vec<lent::RemoteMenu>,
    menu_clicks: Receiver<(u32, u128)>,
    tick_count: u64,
    next_tick: u64,
    empty_ticks: u64,
    /// Ticks until the memory an empty server released is handed back to the system; 0 = no
    /// hand-back is due.
    memory_settle_ticks: u32,
    /// The worlds' generators are not built (yet or again): the next login builds them ahead.
    generators_released: bool,
    /// `performance.sleep`.
    sleep: idle::Sleep,
    /// The empty tick (`empty_ticks`) of the last server-list ping that built ahead
    /// what a join needs while the server was empty.
    last_join_hint: Option<u64>,
    /// [`Server::warm_up`] ran after the start.
    warmed_up: bool,
    ticks_until_autosave: i64,
    pending_world_saves: hybrid_base::hash::FxHashMap<WorldId, u32>,
    waiting_saves: save::WaitingSaves,
    average_tick_nanos: f64,
    /// `lastTickNanos`: when the last full tick (tick and wait) ended.
    last_tick_nanos: u64,
    /// Load test tick log (`HYBRID_TICK_LOG`): one line with the duration in nanoseconds per
    /// tick. A stand-in for the metrics endpoint of architecture 3.8.
    tick_log: Option<io::BufWriter<File>>,
    running: bool,
    /// The worlds that crashed, all of them after a panic of the tick loop: what memory holds
    /// of them may be half a tick, so the stop does not save them ([`Server::shutdown_keeping`]),
    /// and the process ends with code 1.
    crashed: Vec<WorldId>,
    heartbeat: Arc<Heartbeat>,
    watch: Arc<WatchState>,
    watchdog: Option<Watchdog>,
    net: Option<NetState>,
    /// UUIDs of the test bots this server started (`debug.test-bots`).
    test_bots: Vec<u128>,
    /// Who asked for the running reload of the hosted plugins (`hybrid plugins reload`).
    plugin_reload: Option<plugin_reload::Pending>,
    /// Joins whose UUID was still online, with the tick they arrived in: they wait until the
    /// kicked older session has left (Vanilla's `WAITING_FOR_DUPE_DISCONNECT`).
    dupe_waiting: Vec<(hybrid_net::Joined, u64)>,
    /// Joins taken into the game since the tick started (`security.max-joins-per-tick`
    /// counts the tick and the time after it).
    joins_this_tick: u32,
    /// The login threads of the plugins' pre-login event, once one listens.
    pre_logins: Option<pre_login::PreLogins>,
    layout: WorldLayout,
    /// Player data files, written in the background.
    player_store: PlayerDataStore,
    /// Builds the worlds that load while the server runs.
    factory: crate::worlds::WorldFactory,
    /// The `session.lock` of each loaded extra world's folder.
    extra_locks: hybrid_base::hash::FxHashMap<WorldId, WorldLock>,
    /// The extra worlds being prepared on their own threads, by dimension key
    /// ([`Server::open_world_in_background`]).
    preparing: hybrid_base::hash::FxHashMap<String, WorldId>,
    /// The default world's generator settings (extra worlds may take a dimension's generator).
    world_gen: crate::world_setup::WorldGen,
    /// When the next automatic backup is due.
    next_backup: Instant,
    /// The thread of the running or last backup.
    backup: Option<JoinHandle<()>>,
    /// The disk IO threads of the storage service.
    io: IoPool,
    /// The embedder's status events ([`ServerBuilder::events`]).
    events: crate::events::Events,
    /// The players [`crate::ServerEvent::Players`] last told.
    players_seen: crate::events::PlayersSeen,
    /// The embedder's changes to every configuration it loads ([`ServerBuilder::configure`]).
    configure: Option<fn(&mut Config)>,
    _session_lock: WorldLock,
}

impl fmt::Debug for Server {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Server")
            .field("dir", &self.dir)
            .field("tick_count", &self.tick_count)
            .field("running", &self.running)
            .finish_non_exhaustive()
    }
}

impl Server {
    /// Opens in-memory connections for vouched-for profiles (architecture 14.1), from any
    /// thread while the server runs; they log in like a client from the handshake on.
    pub fn virtual_opener(&self) -> Option<VirtualOpener> {
        self.net.as_ref().map(|n| n.network.virtual_opener())
    }

    /// The network, while it runs.
    pub(crate) fn network(&self) -> Option<&hybrid_net::Network> {
        self.net.as_ref().map(|n| &n.network)
    }

    /// The UDP address of the Bedrock frontend, if it runs.
    pub fn bedrock_addr(&self) -> Option<std::net::SocketAddr> {
        self.net
            .as_ref()?
            .bedrock
            .as_ref()
            .map(|(f, _)| f.local_addr())
    }

    /// The address the network listens on.
    pub fn local_addr(&self) -> Option<std::net::SocketAddr> {
        self.net.as_ref().map(|n| n.network.local_addr())
    }

    /// A handle for other threads.
    pub fn handle(&self) -> ServerHandle {
        ServerHandle {
            sender: self.sender.clone(),
            routes: Arc::clone(&self.routes),
        }
    }

    /// The loaded configuration.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The shared state as the `Arc` work for other threads clones.
    pub(crate) fn global_arc(&self) -> &Arc<Global> {
        &self.global
    }

    /// Server-wide state.
    pub fn global(&self) -> &Global {
        &self.global
    }

    /// The server's handle and operator tools ([`crate::frame`]).
    pub fn frame(&self) -> &Arc<crate::frame::Frame> {
        &self.frame
    }

    /// The compute pool.
    pub fn compute(&self) -> &Compute {
        &self.compute
    }

    /// The tick rate state (`/tick`).
    pub fn tick_rate(&self) -> std::sync::MutexGuard<'_, TickRateManager> {
        self.global.ticking.tick_rate()
    }

    /// Ticks run since start.
    pub fn tick_count(&self) -> u64 {
        self.tick_count
    }

    /// The smoothed time of a server tick in milliseconds (MSPT).
    pub fn average_tick_millis(&self) -> f64 {
        self.average_tick_nanos / 1e6
    }

    /// Stops the server after the current tick.
    pub fn stop(&mut self) {
        self.running = false;
    }

    /// Runs the tick loop until the server is stopped, then shuts down. Returns the process's
    /// exit code: 0, or `restart.exit-code` after `/hybrid restart`, 1 after a crash or if
    /// not everything could be saved.
    pub fn run(self) -> u8 {
        match self.run_or_sleep() {
            Ended::Exit(code) | Ended::KeepPlayers(code, _) => code,
            Ended::Sleep(_) => 0,
        }
    }

    /// [`Server::run`] that ends with [`Ended::Sleep`] when the server went to sleep
    /// ([`ServerBuilder::sleep`]): it stopped like `/stop`, but the listener stays open; and
    /// with [`Ended::KeepPlayers`] after a restart with `restart.keep-players`.
    pub fn run_or_sleep(mut self) -> Ended {
        self.sleep.prepare(&self.config, &self.global);
        let clock = self.global.ticking.clock;
        self.next_tick = clock.now();
        self.last_tick_nanos = self.next_tick;
        self.take_startup_messages();
        crate::operator::resume(&mut self);
        // A panic of the server thread (sequential worlds included) ends the ticks. Unlike
        // Vanilla's, the stop then saves no world: the unwind may have dropped what a phase had
        // taken out of one, its entities for example.
        let ticked = panic::catch_unwind(AssertUnwindSafe(|| self.tick_loop()));
        let crashed = match ticked {
            Ok(()) => !self.crashed.is_empty(),
            Err(payload) => {
                let description = "Exception in server tick loop";
                crash::report(
                    &self.dir,
                    &self.global.edge.version,
                    description,
                    payload.as_ref(),
                );
                self.crashed = self.loaded_worlds();
                true
            }
        };
        let code = if crashed {
            1
        } else {
            self.frame.operator.restart.exit_code()
        };
        let handover = self.sleep.handover.take().filter(|_| !crashed);
        let (package, saved) = self.shutdown_keeping(!crashed && handover.is_none());
        // A restart keeps its own code: the service manager starts the server again on it.
        let code = if saved { code } else { code.max(1) };
        match (handover, package) {
            (Some(handover), _) => Ended::Sleep(handover),
            (None, Some(package)) => Ended::KeepPlayers(code, package),
            (None, None) => Ended::Exit(code),
        }
    }

    /// The ticks of [`Server::run`] until the server stops.
    fn tick_loop(&mut self) {
        let clock = self.global.ticking.clock;
        let mut last_overload_warning = self.next_tick;
        while self.running {
            let now = clock.now();
            let (sprint_tick, finished, nanos_per_tick) = {
                let mut rate = self.global.ticking.tick_rate();
                let sprint = rate.is_sprinting() && rate.check_should_sprint_this_tick(now);
                (sprint, rate.take_finished_sprint(), rate.nanos_per_tick())
            };
            if let Some(report) = finished {
                crate::commands::sprint_finished(&self.global.parts(), &*self.frame, &report);
            }
            let this_tick = if sprint_tick {
                self.next_tick = now;
                last_overload_warning = now;
                0
            } else {
                let this_tick = nanos_per_tick;
                let behind = now.saturating_sub(self.next_tick);
                if behind > OVERLOADED_THRESHOLD + 20 * this_tick
                    && self.next_tick.saturating_sub(last_overload_warning)
                        >= OVERLOADED_WARNING_INTERVAL + 100 * this_tick
                {
                    let missed = behind / this_tick;
                    log::warn!(
                        "Can't keep up! Is the server overloaded? Running {}ms or {missed} ticks behind",
                        behind / 1_000_000
                    );
                    self.next_tick += missed * this_tick;
                    last_overload_warning = self.next_tick;
                }
                this_tick
            };
            let sprinting = this_tick == 0;
            self.next_tick += this_tick;
            let tick_started = clock.now();
            self.tick_server();
            let wait_started = clock.now();
            let idle = self.wait_until_next_tick(this_tick, sprinting);
            let waited = clock.now().saturating_sub(wait_started);
            if sprinting {
                self.global.ticking.tick_rate().end_tick_work(clock.now());
            }
            self.log_full_tick_time([
                wait_started.saturating_sub(tick_started),
                waited.saturating_sub(idle),
                idle,
            ]);
        }
    }

    /// One tick; on scarce cores the connections' writers start once it is done
    /// (`NetConfig::tick_gate`).
    fn tick_server(&mut self) {
        let gate = self
            .net
            .as_ref()
            .and_then(|net| net.network.tick_gate())
            .cloned();
        if let Some(gate) = &gate {
            gate.hold();
        }
        self.tick_game();
        if let Some(gate) = gate {
            gate.release();
        }
    }

    /// Vanilla's `tickServer`: pause check, global pre-phase, world phase, global post-phase.
    fn tick_game(&mut self) {
        let clock = self.global.ticking.clock;
        let started = clock.now();
        self.budget.enter_tick();
        self.heartbeat.enter(&clock);
        self.heartbeat.phase(ServerPhase::Start);
        self.watch.progress.store(started, Ordering::Relaxed);

        self.count_empty_tick();
        crate::operator::pregen::idle(self);
        self.release_memory_when_empty();
        if !self.warmed_up && self.tick_count + 1 >= START_RELEASE_TICKS {
            // After the start's release: what the first joins need comes back at once.
            self.warmed_up = true;
            self.warm_up();
        }
        self.budget.release_thread_memory();
        let pause_seconds =
            u64::try_from(self.config.properties.pause_when_empty_seconds).unwrap_or(0);
        if pause_seconds > 0 && self.global.ticking.tick_rate().pause_allowed() {
            let threshold = pause_seconds * 20;
            if self.empty_ticks >= threshold {
                if self.empty_ticks == threshold {
                    log::info!("Server empty for {pause_seconds} seconds, pausing");
                    // Vanilla's `autoSave`: the held ticks take the save round, so the server
                    // thread does not wait for the disk.
                    self.ticks_until_autosave = self.autosave_interval();
                    self.save_everything(false, false, None);
                }
                self.global
                    .plugin
                    .paused
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                self.sleep_when_paused(threshold);
                // The console stays responsive while paused, like Vanilla.
                return self.held_tick(started, true);
            }
        }
        if self
            .global
            .plugin
            .paused
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            self.global
                .plugin
                .paused
                .store(false, std::sync::atomic::Ordering::Relaxed);
        }
        if self.plugin_reload.is_some() {
            return self.held_tick(started, false);
        }

        self.count_tick();
        self.global.diagnostics.session.begin_server_tick(
            self.tick_count,
            &self.loaded_worlds(),
            &self.global,
        );
        self.global.ticking.tick_rate().tick();
        if self.global.plugin.plugins.wants_ticks() {
            self.global
                .plugin
                .plugins
                .tick_event(false, self.tick_count, 0, 0);
        }
        // `/hybrid profile`: the laps are taken only while a profile runs.
        let profiling = self.global.diagnostics.stats.profiler.is_active();
        self.heartbeat.phase(ServerPhase::Commands);
        self.global_pre_phase();
        let outboxes = self.input_and_plugin_tasks(true);
        if self.plugin_reload.is_some() {
            return self.leave_held_tick(started);
        }
        self.heartbeat.phase(ServerPhase::Joins);
        self.tick_clocks();
        // Joins left over from the last tick's limit (others are taken between ticks, see
        // `ServerMsg::Arrivals`). Until its login a player gets no broadcast (`NetSink`'s
        // gate); the login carries the time.
        self.joins_this_tick = 0;
        self.accept_joins();
        let before_worlds = profiling.then(|| clock.now());
        self.heartbeat.phase(ServerPhase::Worlds);
        self.tick_worlds(outboxes);
        self.global
            .diagnostics
            .session
            .end_server_tick(&self.global);
        let after_worlds = profiling.then(|| clock.now());
        self.heartbeat.phase(ServerPhase::Post);
        self.global_post_phase();

        let elapsed_nanos = clock.now().saturating_sub(started);
        if self.global.plugin.plugins.wants_ticks() {
            let interval = self.global.ticking.tick_rate().nanos_per_tick();
            let remaining = i64::try_from(interval).unwrap_or(i64::MAX)
                - i64::try_from(elapsed_nanos).unwrap_or(i64::MAX);
            self.global
                .plugin
                .plugins
                .tick_event(true, self.tick_count, elapsed_nanos, remaining);
        }
        if let (Some(before), Some(after)) = (before_worlds, after_worlds) {
            let nanos = Duration::from_nanos;
            self.profile_tick(crate::profiler::ServerLaps {
                before: nanos(before.saturating_sub(started)),
                worlds: nanos(after.saturating_sub(before)),
                after: nanos(started.saturating_add(elapsed_nanos).saturating_sub(after)),
                total: nanos(elapsed_nanos),
            });
        }
        self.global
            .ticking
            .tick_times
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .record_tick(self.tick_count, started, elapsed_nanos);
        #[allow(
            clippy::cast_precision_loss,
            reason = "tick durations stay far below 2^52 nanoseconds"
        )]
        let elapsed = elapsed_nanos as f64;
        self.average_tick_nanos = self.average_tick_nanos * 0.8 + elapsed * 0.2;
        if let Some(log) = &mut self.tick_log {
            let written = writeln!(log, "{}", clock.now().saturating_sub(started));
            if written.is_err() || log.flush().is_err() {
                log::warn!("Cannot write the tick log, disabling it");
                self.tick_log = None;
            }
        }
        self.heartbeat.leave();
        self.budget.leave_tick(elapsed_nanos);
        if self.tick_count.is_multiple_of(MEMORY_RELEASE_TICKS) {
            let budget = Arc::clone(&self.budget);
            let templates = Arc::clone(&self.global.world.templates);
            self.compute
                .spawn_background(MEMORY_RELEASE_PRIORITY, move || {
                    templates.trim_unused();
                    budget.release_memory();
                });
        }
        self.watch.progress.store(clock.now(), Ordering::Relaxed);
    }

    /// Hands freed memory back to the system on a background thread, after work that peaks
    /// well above what it keeps (the start, `/reload`).
    pub(crate) fn release_memory_soon(&self) {
        let budget = Arc::clone(&self.budget);
        self.compute
            .spawn_background(MEMORY_RELEASE_PRIORITY, move || budget.release_memory());
    }

    /// G1: global tasks, with `&mut` to everything (no world is ticking). Console commands
    /// wait for G2 ([`Self::run_console_lines`]).
    fn global_pre_phase(&mut self) {
        // Plugin tasks between ticks that found no wait (an overloaded server) run first.
        self.run_plugin_tasks_between_ticks();
        if !self.remote_menus.is_empty() {
            lent::LentWorlds::new(self).tick_menus();
        }
        while let Some(msg) = self.global_queue.pop_front() {
            match msg {
                ServerMsg::Console(line) => self.console_lines.push_back(line),
                ServerMsg::Global(task) => task(self),
                other => self.dispatch(other),
            }
        }
        self.travel_step();
        lent::LentWorlds::new(self).menu_clicks();
    }

    /// After G1, at the same place in every tick whether or not it has the joint input phase:
    /// that phase when the tick has it (`input`: not in held ticks), then the plugins' global
    /// tasks, before the clocks advance. As Paper's scheduler runs after the packets that came
    /// between ticks and before `tickChildren` advances the time, a task a packet's handler
    /// scheduled for the next tick runs in this one and sees the time the packet saw. A plugin
    /// reload G1 started skips the input (no player acts while the plugins are off) but still
    /// runs the tasks before the tick is held, as held ticks run them. Returns the cross-world
    /// work the input queued, for the world phase.
    fn input_and_plugin_tasks(&mut self, input: bool) -> Vec<Vec<(WorldId, WorldTask)>> {
        let global = Arc::clone(&self.global);
        let tick = self.tick_count;
        let mut outboxes = self.new_outboxes();
        let joint = if input && self.plugin_reload.is_none() {
            crate::world::decide_shared_input(&global)
        } else {
            crate::world::clear_shared_input(&global);
            0
        };
        {
            let mut worlds = lent::LentWorlds::new(self);
            if joint > 0 {
                worlds.input(&mut outboxes, joint);
            }
            if global
                .plugin
                .paused
                .load(std::sync::atomic::Ordering::Relaxed)
            {
                global.plugin.plugins.run_paused_tasks(tick, &mut worlds);
            } else {
                global.plugin.plugins.run_global_tasks(tick, &mut worlds);
            }
        }
        crate::plugins::permission_grants::expire(&*self.frame, tick);
        self.plugin_reload_tick();
        outboxes
    }

    /// One empty outbox of cross-world work per world slot.
    fn new_outboxes(&self) -> Vec<Vec<(WorldId, WorldTask)>> {
        let slots = match &self.worlds {
            Worlds::Sequential(worlds) => worlds.len(),
            Worlds::Parallel(threads) => threads.len(),
        };
        std::iter::repeat_with(Vec::new).take(slots).collect()
    }

    /// Commands plugins registered after the start (Bukkit plugins in `onEnable`), collected
    /// over the tick: a new tree with them appended, sent to every player again.
    fn add_late_plugin_commands(&self) {
        crate::plugins::plugin_run::add_late_plugin_commands(&*self.frame);
    }

    /// `tickChildren`'s clocks and the game time sync every second (by default).
    fn tick_clocks(&mut self) {
        let world = &self.global.world;
        let level = &world.level;
        if self.global.ticking.tick_rate().runs_normally() {
            let main = level.values();
            main.clocks().tick(main.advance_time());
            // The worlds with clocks of their own.
            for own in world
                .dimensions
                .worlds()
                .filter_map(|w| world.dimensions.own_values(w))
                .filter(|own| !own.same_clocks(main))
            {
                own.clocks().tick(own.advance_time());
            }
        }
        let interval = u64::from(self.config.server.survival.time_sync_interval.max(1));
        let sync = if self.tick_count.is_multiple_of(interval) {
            level.game_time()
        } else {
            i64::MIN
        };
        level
            .time_sync
            .store(sync, std::sync::atomic::Ordering::Relaxed);
    }

    /// Prefetches advancements and the spawn world's generator after startup and on a
    /// status request. Only an admitted login starts preparing its destination chunks.
    fn warm_up(&mut self) {
        crate::progress::prefetch_advancements(&self.global, &self.compute);
        self.run_in_world(WorldId(0), Box::new(ServerWorld::prepare_generator));
    }

    /// Decides the waiting logins, then takes joined connections into the game, at most
    /// `security.max-joins-per-tick`.
    fn accept_joins(&mut self) {
        if self
            .net
            .as_ref()
            .is_some_and(|net| net.network.take_join_hint())
        {
            self.last_join_hint = Some(self.empty_ticks);
            self.warm_up();
        }
        if self.holds_joins() {
            return;
        }
        self.take_logins();
        for (joined, since) in std::mem::take(&mut self.dupe_waiting) {
            self.accept_waiting(joined, since);
        }
        let max = self.config.server.security.max_joins_per_tick;
        while self.joins_this_tick < max {
            let Some(joined) = self.net.as_ref().and_then(NetState::next_join) else {
                break;
            };
            self.joins_this_tick += 1;
            if self
                .global
                .roster
                .players
                .contains(Uuid(joined.profile.id.0))
            {
                // `disconnectAllPlayersWithProfile`: the older session goes, the new one waits.
                if let Some((sink, _)) = self
                    .global
                    .roster
                    .players
                    .connection(Uuid(joined.profile.id.0))
                {
                    sink.kick(hybrid_protocol::text::Component::translatable(
                        "multiplayer.disconnect.duplicate_login",
                        vec![],
                    ));
                }
                self.accept_waiting(joined, self.tick_count);
            } else {
                self.accept(joined);
            }
        }
    }

    /// A join waiting for its older session to leave: accepted once it has left, refused with
    /// `slow_login` after Vanilla's login limit of 600 ticks.
    fn accept_waiting(&mut self, joined: hybrid_net::Joined, since: u64) {
        if !self
            .global
            .roster
            .players
            .contains(Uuid(joined.profile.id.0))
        {
            self.accept(joined);
        } else if self.tick_count.saturating_sub(since) >= 600 {
            let properties = &self.config.properties;
            let (_, sink) = crate::net::arrival(joined, None, properties.gamemode, properties);
            sink.kick(hybrid_protocol::text::Component::translatable(
                "multiplayer.disconnect.slow_login",
                vec![],
            ));
        } else {
            self.dupe_waiting.push((joined, since));
        }
    }

    /// `PlayerList.placeNewPlayer`, global part: checks, player data, the player list; the
    /// world part runs on the player's world.
    fn accept(&mut self, joined: hybrid_net::Joined) {
        let uuid = joined.profile.id.0;
        // Until the player is online, plugins cannot change its saved data.
        let _joining = self.player_store.joining(uuid);
        // `ServerPlayer.getIpAddress`.
        let (address, ip) = (joined.address, joined.address.ip().to_string());
        // A store that cannot answer now refuses the join: playing without the saved data
        // would replace it at the next save.
        let records = match self.player_store.load_join(uuid) {
            Ok(records) => records,
            Err(e) => {
                log::error!("Failed to load player data of {}: {e}", joined.profile.name);
                let properties = &self.config.properties;
                let (_, sink) = crate::net::arrival(joined, None, properties.gamemode, properties);
                sink.kick(hybrid_protocol::text::Component::text(
                    "Your player data cannot be read right now. Please try again later.",
                ));
                return;
            }
        };
        let saved = records.data;
        let properties = &self.config.properties;
        // `getDefaultGameType`: `level.dat`'s game type, which `/defaultgamemode` changes.
        let default_mode =
            crate::players::game_mode_by_id(self.global.world.level.default_game_type())
                .unwrap_or(properties.gamemode);
        let overridden = joined.login_overridden;
        let (mut arrival, sink) = crate::net::arrival(joined, saved, default_mode, properties);
        crate::commands::sync_rate_exempt(&self.global.parts(), uuid, arrival.details.as_deref());
        // `handleConfigurationFinished` checks `canPlayerLogin` again (a ban or a full server
        // since the login); a plugin's earlier override stands.
        let memory = arrival.memory_connection;
        let refusal = if overridden {
            self.required_refusal(uuid, memory && self.test_bots.contains(&uuid))
        } else {
            self.can_player_login(uuid, &ip, memory).1
        };
        // Both may have logged in at the same time.
        let refusal = refusal.or_else(|| self.name_refusal(uuid, &arrival.profile.name));
        if let Some(reason) = refusal {
            sink.kick(reason);
            return;
        }
        // `PlayerList.getPlayerStats` and `getPlayerAdvancements`.
        arrival.stats = records.stats;
        arrival.advancements = records.advancements;
        let name = arrival.profile.name.clone();
        if let Some((dimension, pos, rot)) = crate::plugins::spawn_location(
            &*self.frame,
            arrival.uuid,
            &name,
            arrival.saved.as_mut(),
        ) {
            arrival.spawn_at = Some(crate::players::SpawnAt {
                dimension,
                pos,
                rot,
            });
        }
        self.place_new_player(arrival, address);
    }

    /// `PrepareSpawnTask.start`: the chunks around where an admitted player will appear start
    /// loading while the client configures, not only once it joins. A player still online
    /// (a duplicate login) is skipped: its data is saved when the old session leaves.
    fn prepare_spawn(
        &mut self,
        uuid: u128,
        connection: std::sync::Weak<hybrid_net::ClientDetails>,
    ) {
        if self.global.roster.players.contains(Uuid(uuid)) {
            return;
        }
        let saved = self.player_store.load(uuid).ok().flatten();
        // The same world and position as `place_new_player` and `ServerWorld::join_player`.
        let world = saved
            .as_ref()
            .and_then(|s| self.global.world.dimensions.world(&s.dimension))
            .unwrap_or(WorldId(0));
        let pos = saved.map(|s| s.pos);
        self.run_in_world(
            world,
            Box::new(move |w: &mut ServerWorld| w.prepare_spawn(uuid, pos, connection)),
        );
    }

    /// `PlayerList.canPlayerLogin`: why the player may not log in (a [`login_reason`] and the
    /// message), checked in Vanilla's order.
    ///
    /// [`login_reason`]: hybrid_abi::events::login_reason
    fn can_player_login(
        &self,
        uuid: u128,
        ip: &str,
        memory: bool,
    ) -> (u32, Option<hybrid_protocol::text::Component>) {
        use hybrid_abi::events::login_reason;
        use hybrid_protocol::text::Component;
        let players = &self.global.roster.players;
        let access = &self.global.roster.access;
        // The server's own test bots come over virtual connections it opened itself.
        let test_bot = memory && self.test_bots.contains(&uuid);
        if let Some(reason) = crate::commands::ban_reason(access, uuid, None) {
            (login_reason::BANNED, Some(reason))
        } else if !test_bot && !access.is_whitelisted(uuid) {
            (
                login_reason::NOT_WHITELISTED,
                Some(Component::translatable(
                    "multiplayer.disconnect.not_whitelisted",
                    vec![],
                )),
            )
        } else if let Some(reason) = crate::commands::ban_reason(access, uuid, Some(ip)) {
            (login_reason::BANNED, Some(reason))
        } else if let Some(reason) = self.required_refusal(uuid, test_bot) {
            (login_reason::MAINTENANCE, Some(reason))
        } else if players.count() >= players.max_players() && !access.bypasses_player_limit(uuid) {
            (
                login_reason::FULL,
                Some(Component::translatable(
                    "multiplayer.disconnect.server_full",
                    vec![],
                )),
            )
        } else {
            (login_reason::ALLOWED, None)
        }
    }

    /// The end of [`Server::accept`]: the player list entry, then the world part on the
    /// player's world.
    fn place_new_player(&mut self, arrival: crate::players::Arrival, from: std::net::SocketAddr) {
        let world = (arrival.dimension())
            .and_then(|d| self.global.world.dimensions.world(d))
            .unwrap_or(WorldId(0));
        if !crate::players::list_arrival(&self.global.roster.players, &arrival, world, from) {
            return;
        }
        let global = Arc::clone(&self.global);
        self.run_in_world(
            world,
            Box::new(move |w: &mut ServerWorld| {
                w.join_player(&global, &Arc::clone(w.frame()), arrival);
            }),
        );
    }

    /// The world phase and the cross-world hand-offs of G2, applied in world order. `outboxes`:
    /// what the joint input phase queued ([`Server::input_and_plugin_tasks`]).
    fn tick_worlds(&mut self, mut outboxes: Vec<Vec<(WorldId, WorldTask)>>) {
        let tick = self.tick_count;
        let packet_time = self.global.world.level.game_time();
        let runs_normally = self.global.ticking.tick_rate().runs_normally();
        let deadline = self.next_tick;
        // Worlds the plugins' tasks opened since get their slots.
        let slots = self.new_outboxes().len();
        if outboxes.len() < slots {
            outboxes.resize_with(slots, Vec::new);
        }
        match &mut self.worlds {
            Worlds::Sequential(worlds) => {
                let _owned = crate::plugins::own_worlds(&self.global, worlds.iter().flatten());
                for (index, outbox) in outboxes.iter_mut().enumerate() {
                    let (before, rest) = worlds.split_at_mut(index);
                    let Some((world, after)) = rest.split_first_mut() else {
                        break;
                    };
                    let Some(world) = world else {
                        continue;
                    };
                    // The other worlds wait for their turn: the tick and this thread's plugin
                    // calls reach them, one use at a time.
                    let others = crate::world::idle::IdleWorlds::new(before, after);
                    let mut ctx = TickContext::new(
                        world.id(),
                        tick,
                        packet_time,
                        runs_normally,
                        deadline,
                        &self.compute,
                        &self.global,
                        &self.frame,
                        outbox,
                    )
                    .with_others(&others);
                    crate::world::idle::with_registered(&others, || world.tick(&mut ctx));
                }
            }
            Worlds::Parallel(threads) => {
                for thread in threads.iter().flatten() {
                    let _ = thread.sender.send(WorldMsg::Tick {
                        tick,
                        packet_time,
                        runs_normally,
                        deadline,
                    });
                }
                let mut remaining = threads.iter().flatten().count();
                while remaining > 0 {
                    let Ok(msg) = self.receiver.recv() else {
                        break;
                    };
                    match msg {
                        ServerMsg::WorldTicked(id, outbox) => {
                            if let Some(slot) = outboxes.get_mut(id.index()) {
                                if slot.is_empty() {
                                    *slot = outbox;
                                } else {
                                    slot.extend(outbox);
                                }
                            }
                            remaining -= 1;
                        }
                        ServerMsg::WorldCrashed(id) => {
                            self.world_crashed(id);
                            remaining -= 1;
                        }
                        other => self.global_queue.push_back(other),
                    }
                }
            }
        }
        let outboxes = outboxes.into_iter().flatten();
        outboxes.for_each(|(target, op)| self.run_in_world(target, op));
        self.travel_step();
    }

    /// G2: console commands, player list and autosave.
    fn global_post_phase(&mut self) {
        self.run_console_lines();
        let online = self.global.roster.players.count();
        self.tick_updates();
        crate::client_views::tick(&*self.frame);
        let properties = &self.config.properties;
        if let Some(net) = self.net.as_mut() {
            net.set_online(online);
            net.set_max_players(self.global.roster.players.max_players());
            if let Some(motd) = self.global.edge.motd.take_new() {
                let data =
                    crate::admin::server_data(motd.clone(), self.global.edge.server_icon.clone());
                *self
                    .global
                    .edge
                    .server_data
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = data;
                net.set_motd(motd);
            }
            // `rebuildServerStatus` every 5 seconds; the Query names every second.
            let (sample_due, query_due) = (
                self.tick_count.is_multiple_of(100),
                self.tick_count.is_multiple_of(20),
            );
            if sample_due || (query_due && properties.enable_query) {
                let players = self.global.roster.players.snapshot();
                if sample_due {
                    let listed: Vec<(String, u128, bool)> = players
                        .iter()
                        .map(|p| (p.name.clone(), p.uuid.0, p.allows_listing))
                        .collect();
                    net.update_sample(&listed, properties.hide_online_players);
                }
                if properties.enable_query {
                    net.query.set(players.into_iter().map(|p| p.name).collect());
                    let mut plugins = self.global.plugin.plugins.list();
                    plugins.retain(|_| self.config.server.admin.query_plugins);
                    net.query
                        .set_plugins(&crate::commands::plugins_cmd::query_plugins(
                            &self.global.edge.version,
                            &plugins,
                        ));
                }
            }
        }
        if self.events.on() && self.tick_count.is_multiple_of(20) {
            self.tell_status();
        }
        if self.tick_count.is_multiple_of(20)
            && let Some(tunnel) = self.tunnel()
        {
            crate::tunnel::hand_off(tunnel, &self.global.roster.players);
        }
        // Player list maintenance (latency updates, idle kicks) comes with players.
        self.commit_transfers(true);
        self.ticks_until_autosave -= 1;
        if self.ticks_until_autosave <= 0 {
            self.autosave();
        }
        if self.config.server.backup.interval.get().is_some()
            && hybrid_platform::time::now() >= self.next_backup
        {
            self.next_backup = self.backup_due_after();
            self.start_backup(None);
        }
        crate::operator::tick(self, self.tick_count);
    }

    /// Starts a due update check (`updates`); paused servers check too.
    pub(super) fn tick_updates(&mut self) {
        if let Some(updates) = self.net.as_mut().and_then(|n| n.updates.as_mut()) {
            updates.tick();
        }
    }

    /// Runs messages between ticks until the next tick is due (Vanilla's `waitUntilNextTick`:
    /// when the tick ran late, queued work may still use up to one tick length).
    /// Returns the nanoseconds spent idle (waiting for messages).
    fn wait_until_next_tick(&mut self, this_tick: u64, sprinting: bool) -> u64 {
        // Woken during the world phase, whose wake message waits for the next global phase.
        self.run_plugin_tasks_between_ticks();
        let clock = self.global.ticking.clock;
        let mut idle = 0u64;
        if sprinting {
            while let Ok(msg) = self.receiver.try_recv() {
                self.dispatch(msg);
            }
            return idle;
        }
        let task_deadline = (clock.now() + this_tick).max(self.next_tick);
        let mut may_have_delayed = true;
        while self.running {
            let now = clock.now();
            let limit = if may_have_delayed {
                task_deadline
            } else {
                self.next_tick
            };
            if now >= limit {
                break;
            }
            match self.receiver.try_recv() {
                Ok(msg) => self.dispatch(msg),
                Err(TryRecvError::Disconnected) => break,
                Err(TryRecvError::Empty) => {
                    may_have_delayed = false;
                    if now >= self.next_tick {
                        break;
                    }
                    let received = self
                        .receiver
                        .recv_timeout(Duration::from_nanos(self.next_tick - now));
                    idle = idle.saturating_add(clock.now().saturating_sub(now));
                    match received {
                        Ok(msg) => self.dispatch(msg),
                        Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
                    }
                }
            }
        }
        idle
    }

    /// `logFullTickTime` of the dedicated server's `RemoteSampleLogger`: the
    /// `TpsDebugDimensions` sample (full tick; `tick` = `tickServer`, scheduled tasks and idle
    /// time of the wait) goes to the operators that subscribed to
    /// `dedicated_server_tick_time` (the F3 tick time chart).
    fn log_full_tick_time(&mut self, [tick, tasks, idle]: [u64; 3]) {
        use hybrid_protocol::packets::play::clientbound::{
            DebugSample, DebugSampleType, debug_subscription,
        };
        let now = self.global.ticking.clock.now();
        let full = now.saturating_sub(self.last_tick_nanos);
        self.last_tick_nanos = now;
        let receivers = self
            .global
            .roster
            .players
            .debug_subscribers(debug_subscription::DEDICATED_SERVER_TICK_TIME);
        if receivers.is_empty() {
            return;
        }
        let nanos = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
        let packet = hybrid_protocol::SharedPacket::of(&DebugSample {
            sample: vec![nanos(full), nanos(tick), nanos(tasks), nanos(idle)],
            kind: DebugSampleType::TickTime,
        });
        for (uuid, sink) in receivers {
            // `ServerDebugSubscribers.hasRequiredPermissions`: operators only.
            if self.global.roster.access.op_level(uuid.0).is_some() {
                sink.send_shared(&packet);
            }
        }
    }

    /// Handles a message outside the world phase.
    fn dispatch(&mut self, msg: ServerMsg) {
        match msg {
            ServerMsg::Stop => self.running = false,
            ServerMsg::Console(_) | ServerMsg::Global(_) => self.global_queue.push_back(msg),
            ServerMsg::WorldTask(id, task) => self.run_in_world(id, task),
            ServerMsg::WorldCrashed(id) => self.world_crashed(id),
            ServerMsg::WorldTicked(id, _) => {
                log::warn!("Unexpected tick completion of world {}", id.0);
            }
            ServerMsg::Arrivals => self.accept_joins(),
            ServerMsg::PluginTasks => self.run_plugin_tasks_between_ticks(),
        }
    }

    /// Runs the plugin tasks waiting to run between ticks, with every world lent to the
    /// exclusive ones; nothing when none wait.
    fn run_plugin_tasks_between_ticks(&mut self) {
        if !self.global.plugin.plugins.between_ticks_pending() {
            return;
        }
        let global = Arc::clone(&self.global);
        let mut worlds = lent::LentWorlds::new(self);
        global.plugin.plugins.run_between_ticks(&mut worlds);
    }

    /// Runs a task on a world: directly in sequential mode, between its ticks on its thread in
    /// parallel mode.
    fn run_in_world(&mut self, id: WorldId, task: WorldTask) {
        match &mut self.worlds {
            Worlds::Sequential(worlds) => {
                if crate::world::idle::run_on(&self.global, worlds, id.index(), task).is_none() {
                    log::warn!("Task for unknown world {} dropped", id.0);
                }
            }
            Worlds::Parallel(threads) => match threads.get(id.index()).and_then(Option::as_ref) {
                Some(thread) => {
                    if thread.sender.send(WorldMsg::Task(task)).is_err() {
                        log::warn!("Task for stopped world {} dropped", id.0);
                    }
                }
                None => log::warn!("Task for unknown world {} dropped", id.0),
            },
        }
    }

    /// Reloads `hybrid.toml` and swaps the rules at this tick boundary (`/hybrid reload
    /// config`); `server.properties` is read at startup only, like Vanilla. Returns the keys
    /// that take effect now and those that need a restart, or the error that kept the old
    /// values.
    pub(crate) fn reload_config_report(&mut self) -> Result<ReloadReport, String> {
        let mut new = match Config::load(&self.dir) {
            Ok(config) => config,
            Err(e) => {
                log::error!("Reloading {HYBRID_FILE} failed, keeping the old values: {e}");
                return Err(e.to_string());
            }
        };
        new.properties = self.config.properties.clone();
        crate::embedded_config(&mut new);
        self.hardware.adapt(&mut new);
        crate::hardware::fixed_savings(&mut new, self.config.server.hardware.fixed_savings);
        if let Some(configure) = self.configure {
            configure(&mut new);
        }
        let mut report = ReloadReport::default();
        changed_rules(&self.config.server, &new.server, None, &mut report);
        for dimension in self.global.world.dimensions.names() {
            changed_rules(
                &self.config.world_rules(dimension),
                &new.world_rules(dimension),
                Some(dimension),
                &mut report,
            );
        }
        for key in &report.restart {
            log::warn!("{key} changed; the new value takes effect after a restart");
        }
        self.watch.configure(
            new.server.watchdog.early_warning_after.get(),
            new.server.watchdog.warning_interval,
        );
        let dimensions = self.global.world.dimensions.clone();
        for (world, dimension, _) in dimensions.iter() {
            let rules = Arc::new(new.world_rules(dimension));
            let max_chained = new.properties.max_chained_neighbor_updates;
            self.run_in_world(world, Box::new(move |w| w.set_rules(rules, max_chained)));
        }
        self.config = new;
        self.apply_tunnel();
        log::info!("Reloaded {HYBRID_FILE}");
        Ok(report)
    }

    /// The CPU and memory limits the server runs under.
    pub(crate) fn limits(&self) -> &crate::budget::Limits {
        self.budget.limits()
    }

    /// What the allocator holds, as far as it tells.
    pub(crate) fn allocator_memory(&self) -> crate::budget::AllocatorMemory {
        self.budget.allocator_memory()
    }

    /// Runs `each` on every loaded world between its ticks (on its thread), then `then` with
    /// the results in world order once every world ran it. Worlds that unload first never
    /// answer; `then` does not run then.
    pub(crate) fn gather_worlds<T: Send + 'static>(
        &mut self,
        each: impl Fn(&mut ServerWorld) -> T + Send + Sync + 'static,
        then: impl FnOnce(Vec<T>) + Send + 'static,
    ) {
        type Pending<T, F> = (Vec<Option<T>>, usize, Option<F>);
        let worlds = self.loaded_worlds();
        if worlds.is_empty() {
            then(Vec::new());
            return;
        }
        let each = Arc::new(each);
        let state: Arc<Mutex<Pending<T, _>>> = Arc::new(Mutex::new((
            std::iter::repeat_with(|| None).take(worlds.len()).collect(),
            worlds.len(),
            Some(then),
        )));
        for (index, id) in worlds.into_iter().enumerate() {
            let each = Arc::clone(&each);
            let state = Arc::clone(&state);
            self.run_in_world(
                id,
                Box::new(move |w: &mut ServerWorld| {
                    let result = each(w);
                    let mut s = state.lock().unwrap_or_else(PoisonError::into_inner);
                    if let Some(slot) = s.0.get_mut(index) {
                        *slot = Some(result);
                    }
                    s.1 = s.1.saturating_sub(1);
                    if s.1 == 0
                        && let Some(then) = s.2.take()
                    {
                        let results = std::mem::take(&mut s.0).into_iter().flatten().collect();
                        drop(s);
                        then(results);
                    }
                }),
            );
        }
    }

    /// A server tick of a running profile ended: its laps go to the profile; a finished
    /// profile collects the worlds' parts and reports.
    fn profile_tick(&mut self, laps: crate::profiler::ServerLaps) {
        let Some(mut finished) = self.global.diagnostics.stats.profiler.server_tick(laps) else {
            return;
        };
        finished.plugins = self.global.plugin.plugins.stop_timings();
        let global = Arc::clone(&self.global);
        let dir = self.dir.join("profiles");
        self.gather_worlds(super::world::ServerWorld::take_profile, move |worlds| {
            let worlds: Vec<_> = worlds.into_iter().flatten().collect();
            match finished.kind {
                crate::profiler::Kind::Profile => {
                    crate::commands::profile_finished(&global, &dir, &finished, &worlds);
                }
                crate::profiler::Kind::Lag => {
                    crate::commands::lag_finished(&global, &finished, &worlds);
                }
            }
            global.diagnostics.stats.profiler.collected();
        });
    }

    /// The ids of the loaded worlds.
    fn loaded_worlds(&self) -> Vec<WorldId> {
        match &self.worlds {
            Worlds::Sequential(worlds) => worlds.iter().flatten().map(ServerWorld::id).collect(),
            Worlds::Parallel(threads) => threads
                .iter()
                .enumerate()
                .filter(|(_, t)| t.is_some())
                .filter_map(|(i, _)| u16::try_from(i).ok().map(WorldId))
                .collect(),
        }
    }
}

/// What a config reload changed (`/hybrid reload config`).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct ReloadReport {
    /// Keys that take effect now (`world/key` for a world's rules).
    pub(crate) applied: Vec<String>,
    /// Keys that take effect after a restart.
    pub(crate) restart: Vec<String>,
}

#[path = "server/backup.rs"]
pub(crate) mod backup;
mod builder;
mod console;
#[path = "server/idle.rs"]
mod idle;
mod save;
mod shutdown;
mod status;
#[cfg(feature = "test-support")]
use builder::GeneratorWrap;
pub use builder::ServerBuilder;
use world_thread::WorldMsg;
mod harness;
mod world_lifecycle;
pub use idle::Ended;
use idle::START_RELEASE_TICKS;

#[path = "server/lent.rs"]
mod lent;

#[path = "server/settings.rs"]
mod settings;
pub(crate) use settings::structure_searches;
use settings::{changed_rules, chat_settings, command_limits};

#[path = "server/startup.rs"]
mod startup;
pub(crate) use startup::{WorldLock, lock_world};

pub(crate) fn recover_world(
    dir: &std::path::Path,
    level: &std::path::Path,
) -> Result<(), StartError> {
    hybrid_storage::journal::recover(dir, level).map_err(|e| StartError::io(level, &e))
}
use startup::{open_tick_log, prepare_levels};

#[path = "server/plugin_reload.rs"]
mod plugin_reload;
#[path = "server/pre_login.rs"]
mod pre_login;
/// `plugins.required`: who may join while a required plugin is not running.
mod required;

#[path = "server/crash.rs"]
mod crash;
#[path = "server/start_error.rs"]
mod start_error;
#[path = "server/world_prep.rs"]
mod world_prep;
#[path = "server/world_thread.rs"]
mod world_thread;
pub use start_error::StartError;
use world_prep::{NewSpawn, WorldPrep};
use world_thread::{WorldThread, spawn_world_thread};

#[cfg(test)]
#[path = "server/extra_worlds_tests.rs"]
mod extra_worlds_tests;

#[cfg(test)]
#[path = "server/hybrid_cmd_tests.rs"]
mod hybrid_cmd_tests;
