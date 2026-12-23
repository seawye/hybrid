//! Backends started on demand (`[servers.<name>.on-demand]`): the first player who wants to
//! join a stopped server starts it, everybody who asks meanwhile waits for that one start, and
//! the connection goes on once the server answers a status ping. A server that has been empty
//! for `stop-after-idle` is stopped again.
//!
//! Per server: `Unknown` (nothing known yet) or `Stopped` → `Starting` → `Running` →
//! `Stopping` → `Stopped`. A start first pings the server, so one that already runs (started
//! by hand, or before a proxy restart) is taken as running without starting it again.
//!
//! Nothing here runs for servers without `on-demand`: no task, no lock on any packet path.

mod action;

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use tokio::sync::watch;

use crate::Shared;
use crate::backend::{self, Backend, Refusal};
use crate::config::{Action, OnDemand as Settings};

pub(crate) use action::System;

/// Pause between two status pings while a server starts or stops.
const POLL: Duration = Duration::from_millis(200);
/// Time a status ping may take.
const PING_TIMEOUT: Duration = Duration::from_secs(1);
/// How often idle servers are looked for.
const IDLE_TICK: Duration = Duration::from_secs(5);
/// Wait after the first failed start before the next; doubled with every further failure.
const BACKOFF_FIRST: Duration = Duration::from_secs(5);
/// Longest wait between two starts after failures.
const BACKOFF_MAX: Duration = Duration::from_secs(300);

/// Where a server on demand is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    /// Not looked at yet.
    Unknown,
    Stopped,
    Starting,
    Running,
    Stopping,
}

pub(crate) type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Called once when a process started by a `command` ends: `Err` with its exit status if it
/// failed.
pub(crate) type Exited = Box<dyn FnOnce(Result<(), String>) + Send>;

/// What starts, stops and pings servers (the system's in the proxy, fakes in tests).
pub(crate) trait Ops: Send + Sync {
    /// Runs `action` to start (`start` true) or stop server `name`.
    fn run(
        &self,
        name: &str,
        action: &Action,
        start: bool,
        exited: Exited,
    ) -> BoxFuture<Result<(), String>>;
    /// Writes `line` to the console of the process a `command` start launched for `name`.
    fn console(&self, name: &str, line: &str) -> Result<(), String>;
    /// Whether the server at `address` answers a status ping.
    fn alive(&self, address: &str) -> BoxFuture<bool>;
    /// Whether a process a `command` start launched for `name` still runs (`None`: not known,
    /// no such process).
    fn running(&self, _name: &str) -> Option<bool> {
        None
    }
    /// Ends the process a `command` start launched for `name` (the server itself when the
    /// command runs it with `exec` or as its only command): asks it to end, or kills it
    /// (`force`).
    fn kill(&self, _name: &str, _force: bool) {}
    /// Copies of the console inputs of the processes `command` starts launched, by server, for
    /// a new proxy process (`proxy upgrade`).
    #[cfg(unix)]
    fn inputs(&self) -> Vec<(String, std::os::fd::OwnedFd)> {
        Vec::new()
    }
}

/// One server on demand.
struct Server {
    state: watch::Sender<State>,
    /// It must not start (its world is being deleted). Changed and read under the state's
    /// lock only, so no start slips through.
    barred: AtomicBool,
    inner: Mutex<Inner>,
}

struct Inner {
    /// Last time a player was on it or asked for it.
    last_active: Instant,
    /// Why the last start failed.
    error: String,
    /// How the process of the last `command` start ended, once it has.
    exited: Option<Result<(), String>>,
    /// Failed starts in a row.
    failures: u32,
    /// No new start before this, after a failed one.
    retry_at: Option<Instant>,
}

impl Server {
    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn touch(&self, now: Instant) {
        self.inner().last_active = now;
    }

    /// How long a new start has to wait after failed ones.
    fn backoff(&self, now: Instant) -> Option<Duration> {
        let wait = self.inner().retry_at?.saturating_duration_since(now);
        (!wait.is_zero()).then_some(wait)
    }

    /// Notes a start that worked (`ok`) or failed: failures make the next start wait.
    fn started(&self, ok: bool, now: Instant) {
        let mut inner = self.inner();
        if ok {
            inner.failures = 0;
            inner.retry_at = None;
            return;
        }
        let exp = inner.failures.min(16);
        inner.failures = inner.failures.saturating_add(1);
        let wait = BACKOFF_FIRST.saturating_mul(1u32 << exp).min(BACKOFF_MAX);
        inner.retry_at = now.checked_add(wait);
    }

    /// Moves from one of `from` to `to`; whether it did.
    fn change(&self, from: &[State], to: State) -> bool {
        self.state.send_if_modified(|s| {
            let allowed =
                from.contains(s) && !(to == State::Starting && self.barred.load(Ordering::Relaxed));
            if allowed {
                *s = to;
            }
            allowed
        })
    }
}

/// The servers on demand and their states.
pub(crate) struct OnDemand {
    ops: Arc<dyn Ops>,
    servers: Mutex<HashMap<Arc<str>, Arc<Server>>>,
    /// The idle check runs.
    watching: AtomicBool,
}

impl std::fmt::Debug for OnDemand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OnDemand").finish_non_exhaustive()
    }
}

impl OnDemand {
    pub(crate) fn new(ops: Arc<dyn Ops>) -> Self {
        Self {
            ops,
            servers: Mutex::new(HashMap::new()),
            watching: AtomicBool::new(false),
        }
    }

    fn server(&self, name: &str) -> Arc<Server> {
        let mut servers = self
            .servers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(s) = servers.get(name) {
            return Arc::clone(s);
        }
        let server = Arc::new(Server {
            state: watch::Sender::new(State::Unknown),
            barred: AtomicBool::new(false),
            inner: Mutex::new(Inner {
                last_active: Instant::now(),
                error: String::new(),
                exited: None,
                failures: 0,
                retry_at: None,
            }),
        });
        servers.insert(Arc::from(name), Arc::clone(&server));
        server
    }

    /// The state of server `name`.
    pub(crate) fn state(&self, name: &str) -> State {
        let servers = self
            .servers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        servers
            .get(name)
            .map_or(State::Unknown, |s| *s.state.borrow())
    }

    /// Whether server `name` may start: `false` holds until it is allowed again; a start that
    /// is under way goes on.
    pub(crate) fn allow_start(&self, name: &str, allowed: bool) {
        let server = self.server(name);
        server.state.send_if_modified(|_| {
            server.barred.store(!allowed, Ordering::Relaxed);
            false
        });
    }

    /// Whether server `name` is stopped and its process (if this proxy knows it) has ended,
    /// so its port and folder are free.
    pub(crate) fn stopped(&self, name: &str) -> bool {
        matches!(self.state(name), State::Stopped | State::Unknown)
            && self.ops.running(name) != Some(true)
    }

    /// A status ping showed whether a server not looked at yet runs.
    pub(crate) fn observe(&self, name: &str, alive: bool) {
        let to = if alive {
            State::Running
        } else {
            State::Stopped
        };
        self.server(name).change(&[State::Unknown], to);
    }

    /// Connecting to `name` failed although it was running: it is looked at again next time.
    pub(crate) fn lost(&self, name: &str) {
        self.server(name).change(&[State::Running], State::Unknown);
    }

    /// Makes sure server `name` runs: starts it if needed (one start for everybody who asks)
    /// and waits until it answers. `Ok(true)` if it was already running.
    pub(crate) async fn ensure(
        self: &Arc<Self>,
        name: &str,
        address: &str,
        settings: &Arc<Settings>,
    ) -> Result<bool, String> {
        let server = self.server(name);
        server.touch(Instant::now());
        let mut rx = server.state.subscribe();
        let limit = settings
            .start_timeout
            .saturating_add(settings.stop_timeout)
            .saturating_add(Duration::from_secs(5));
        let deadline = tokio::time::Instant::now()
            .checked_add(limit)
            .unwrap_or_else(tokio::time::Instant::now);
        let mut waited = false;
        let mut saw_start = false;
        loop {
            let state = *rx.borrow_and_update();
            match state {
                State::Running => return Ok(!waited),
                State::Stopped if saw_start => return Err(server.inner().error.clone()),
                State::Unknown | State::Stopped => {
                    if let Some(wait) = server.backoff(Instant::now()) {
                        let error = server.inner().error.clone();
                        return Err(format!(
                            "{error}; the next try is possible in {} s",
                            wait.as_millis().div_ceil(1000).max(1)
                        ));
                    }
                    if server.change(&[State::Unknown, State::Stopped], State::Starting) {
                        tokio::spawn(Arc::clone(self).start(
                            Arc::clone(&server),
                            Arc::from(name),
                            Arc::from(address),
                            Arc::clone(settings),
                        ));
                    } else if server.barred.load(Ordering::Relaxed) {
                        return Err("it is being deleted".to_owned());
                    }
                }
                State::Starting => saw_start = true,
                State::Stopping => {}
            }
            waited = true;
            match tokio::time::timeout_at(deadline, rx.changed()).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) | Err(_) => return Err("it did not start in time".to_owned()),
            }
        }
    }

    async fn start(
        self: Arc<Self>,
        server: Arc<Server>,
        name: Arc<str>,
        address: Arc<str>,
        settings: Arc<Settings>,
    ) {
        match self
            .start_and_wait(&server, &name, &address, &settings)
            .await
        {
            Ok(()) => {
                server.started(true, Instant::now());
                server.touch(Instant::now());
                server.change(&[State::Starting], State::Running);
            }
            Err(e) => {
                log::warn!("Could not start {name}: {e}");
                server.started(false, Instant::now());
                server.inner().error = e;
                server.change(&[State::Starting], State::Stopped);
                // A process that comes up late would hold the port of a server taken as
                // stopped: it is ended, and killed if it does not end in time.
                if self.ops.running(&name) == Some(true) {
                    self.ops.kill(&name, false);
                    tokio::time::sleep(settings.stop_timeout).await;
                    if self.ops.running(&name) == Some(true) {
                        log::warn!("Killing {name}: it did not end after its failed start");
                        self.ops.kill(&name, true);
                    }
                }
            }
        }
    }

    async fn start_and_wait(
        &self,
        server: &Arc<Server>,
        name: &str,
        address: &str,
        settings: &Settings,
    ) -> Result<(), String> {
        if self.ops.alive(address).await {
            return Ok(());
        }
        // The process of its last run may still be saving: a second one would share its
        // folder and port.
        let ended_by = Instant::now().checked_add(settings.stop_timeout);
        while self.ops.running(name) == Some(true) {
            if ended_by.is_none_or(|d| Instant::now() >= d) {
                log::warn!("Starting {name} although its previous process still runs");
                break;
            }
            tokio::time::sleep(POLL).await;
        }
        let started = Instant::now();
        log::info!("Starting {name} on demand");
        server.inner().exited = None;
        let weak = Arc::downgrade(server);
        let exited: Exited = Box::new(move |result| exited_process(&weak, result));
        self.ops.run(name, &settings.start, true, exited).await?;
        let deadline = started.checked_add(settings.start_timeout);
        loop {
            if self.ops.alive(address).await {
                log::info!("{name} answers after {} ms", started.elapsed().as_millis());
                return Ok(());
            }
            if let Some(Err(e)) = &server.inner().exited {
                return Err(format!("its start command ended: {e}"));
            }
            if deadline.is_none_or(|d| Instant::now() >= d) {
                return Err(format!(
                    "it did not answer within {} s",
                    settings.start_timeout.as_secs()
                ));
            }
            tokio::time::sleep(POLL).await;
        }
    }

    /// Stops the servers that have been empty for their `stop-after-idle`; `players` counts the
    /// players on a server.
    pub(crate) fn tick(
        self: &Arc<Self>,
        now: Instant,
        lookup: impl Fn(&str) -> Option<(Arc<Settings>, String)>,
        players: impl Fn(&str) -> usize,
    ) {
        let servers: Vec<(Arc<str>, Arc<Server>)> = self
            .servers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .map(|(n, s)| (Arc::clone(n), Arc::clone(s)))
            .collect();
        for (name, server) in servers {
            let Some((settings, address)) = lookup(&name) else {
                continue;
            };
            if settings.stop.is_none()
                || settings.stop_after_idle.is_zero()
                || *server.state.borrow() != State::Running
            {
                continue;
            }
            {
                let mut inner = server.inner();
                if players(&name) > 0 {
                    inner.last_active = now;
                    continue;
                }
                if now.saturating_duration_since(inner.last_active) < settings.stop_after_idle {
                    continue;
                }
            }
            if server.change(&[State::Running], State::Stopping) {
                tokio::spawn(Arc::clone(self).stop(
                    server,
                    name,
                    Arc::from(address.as_str()),
                    settings,
                ));
            }
        }
    }

    async fn stop(
        self: Arc<Self>,
        server: Arc<Server>,
        name: Arc<str>,
        address: Arc<str>,
        settings: Arc<Settings>,
    ) {
        let Some(action) = &settings.stop else {
            server.change(&[State::Stopping], State::Running);
            return;
        };
        log::info!(
            "Stopping {name}: no players for {} s",
            settings.stop_after_idle.as_secs()
        );
        let started = Instant::now();
        let stopped = match self.ops.run(&name, action, false, Box::new(|_| {})).await {
            Ok(()) => loop {
                tokio::time::sleep(POLL).await;
                if !self.ops.alive(&address).await {
                    break true;
                }
                if started.elapsed() >= settings.stop_timeout {
                    log::warn!(
                        "{name} still answers {} s after its stop",
                        settings.stop_timeout.as_secs()
                    );
                    break false;
                }
            },
            Err(e) => {
                log::warn!("Could not stop {name}: {e}");
                false
            }
        };
        if stopped {
            log::info!("Stopped {name}");
            server.change(&[State::Stopping], State::Stopped);
        } else {
            server.touch(Instant::now());
            server.change(&[State::Stopping], State::Running);
        }
    }
}

impl OnDemand {
    /// Copies of the console inputs of the servers this proxy started (`proxy upgrade`).
    #[cfg(unix)]
    pub(crate) fn inputs(&self) -> Vec<(String, std::os::fd::OwnedFd)> {
        self.ops.inputs()
    }

    /// Writes `line` to the console of server `name` (a process a `command` start launched).
    pub(crate) fn console(&self, name: &str, line: &str) -> Result<(), String> {
        self.ops.console(name, line)
    }

    /// Stops every running server of `names` (on shutdown) and waits until they stopped, at
    /// most their `stop-timeout`.
    pub(crate) async fn stop_all(
        self: &Arc<Self>,
        names: Vec<String>,
        lookup: impl Fn(&str) -> Option<(Arc<Settings>, String)>,
    ) {
        let mut tasks = Vec::new();
        for name in names {
            let Some((settings, address)) = lookup(&name) else {
                continue;
            };
            let server = self.server(&name);
            if settings.stop.is_some() && server.change(&[State::Running], State::Stopping) {
                tasks.push(tokio::spawn(Arc::clone(self).stop(
                    server,
                    Arc::from(name.as_str()),
                    Arc::from(address.as_str()),
                    settings,
                )));
            }
        }
        for task in tasks {
            let _ = task.await;
        }
    }
}

/// The process of a `command` start ended: a running server is taken as stopped.
fn exited_process(server: &Weak<Server>, result: Result<(), String>) {
    let Some(server) = server.upgrade() else {
        return;
    };
    server.inner().exited = Some(result);
    server.change(&[State::Running], State::Stopped);
}

/// Connects a player to server `name` on demand: starts it first if needed. A server taken as
/// running that cannot be reached is looked at (and started) once more.
pub(crate) async fn connect(
    shared: Arc<Shared>,
    name: Arc<str>,
    address: String,
    player: Arc<backend::Player>,
    timeout: Duration,
    settings: Arc<Settings>,
) -> Result<Backend, Refusal> {
    watch_idle(&shared);
    let on_demand = &shared.on_demand;
    let refusal = |e: String| Refusal::from(format!("the server could not be started: {e}"));
    let was_running = on_demand
        .ensure(&name, &address, &settings)
        .await
        .map_err(refusal)?;
    let result = backend::connect(
        Arc::clone(&name),
        address.clone(),
        Arc::clone(&player),
        timeout,
    )
    .await;
    match result {
        Err(Refusal::Failed(_)) if was_running => {
            on_demand.lost(&name);
            on_demand
                .ensure(&name, &address, &settings)
                .await
                .map_err(refusal)?;
            backend::connect(name, address, player, timeout).await
        }
        result => result,
    }
}

/// Starts the idle check once, the first time a server on demand is used.
pub(crate) fn watch_idle(shared: &Arc<Shared>) {
    if shared.on_demand.watching.swap(true, Ordering::Relaxed) {
        return;
    }
    let weak = Arc::downgrade(shared);
    tokio::spawn(async move {
        // Servers that already run (from before a proxy restart) are stopped when idle, too.
        if let Some(shared) = weak.upgrade() {
            let config = shared.config();
            let mut known: Vec<(String, String)> = config
                .on_demand
                .keys()
                .filter_map(|n| Some((n.clone(), config.servers.get(n)?.clone())))
                .collect();
            if let Some(worlds) = &shared.worlds {
                known.extend(worlds.with_ports());
            }
            for (name, address) in known {
                let alive = ping(&address).await;
                shared.on_demand.observe(&name, alive);
            }
        }
        let mut tick = tokio::time::interval(IDLE_TICK);
        loop {
            tick.tick().await;
            let Some(shared) = weak.upgrade() else {
                return;
            };
            if shared.handover.draining() {
                // The new proxy process looks after the servers now.
                continue;
            }
            let mut counts: HashMap<Arc<str>, usize> = HashMap::new();
            if let Ok(players) = shared.players.lock() {
                for server in players.values().filter_map(|p| p.server.as_ref()) {
                    let n = counts.entry(Arc::clone(server)).or_insert(0);
                    *n = n.saturating_add(1);
                }
            }
            // Players still on the previous proxy process (`proxy upgrade`).
            shared.handover.add_remote(&mut counts);
            let now = Instant::now();
            if let Some(worlds) = &shared.worlds {
                worlds.tick(&shared.on_demand, &counts, now);
                worlds.enforce(&shared);
            }
            shared.on_demand.tick(
                now,
                |name| shared.on_demand_target(name),
                |name| counts.get(name).copied().unwrap_or(0),
            );
        }
    });
}

/// Pings `address` (the status ping of the server list).
pub(crate) async fn ping(address: &str) -> bool {
    backend::status(address, PING_TIMEOUT).await.is_some()
}

#[cfg(test)]
mod tests;
