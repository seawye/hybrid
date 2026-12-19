//! Plugin tasks on owners. There is no main thread: a task only touches what its owner owns.
//!
//! - global: the server thread between ticks, without worlds (`GLOBAL`);
//! - exclusive: the same with every world lent, while no world ticks (`EXCLUSIVE`); logged when it is slow;
//! - a world: worlds, regions (the world of a block today) and entities (the world the entity
//!   is in, following players to other worlds);
//! - background threads.
//!
//! Each owner has its own queue ordered by due tick, so a tick takes only its due tasks (no
//! scan of the waiting ones) and owners never wait for each other's queue.

use crate::lockcheck::{CheckedMutex, CheckedRwLock};
use hybrid_platform::time::{Duration, Instant};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError};

use hybrid_abi::{self as abi, Status, status};

use crate::api::{Error, Subject};
use crate::context::CallCtx;
use crate::{GlobalWorlds, Inner, Plugin, SendPtr, Shared};

/// A stop-the-world task slower than this is logged as a warning.
const SLOW_EXCLUSIVE: Duration = Duration::from_millis(50);
/// Time budget for draining queued stop-the-world exclusive tasks in a single tick.
/// At least one due task always runs; remaining due tasks yield to the next tick so worlds
/// and chunk/network processing do not stall for seconds when many plugins fire startup tasks.
const EXCLUSIVE_TICK_BUDGET: Duration = Duration::from_millis(25);
/// After a plugin's slow stop-the-world task is logged, its further ones are counted for this
/// long and logged as one line (#763).
const SLOW_REPORT: Duration = Duration::from_secs(30);

thread_local! {
    /// Set while a background task runs on this thread.
    static IN_BACKGROUND: Cell<bool> = const { Cell::new(false) };
    /// How many tasks this thread put on a world's queue to run in the same tick: a plugin
    /// that changes what its event's site holds (a player's packets) writes through them.
    static SAME_TICK_WORLD_TASKS: Cell<u64> = const { Cell::new(0) };
}

/// How many world tasks due at once this thread scheduled so far ([`SAME_TICK_WORLD_TASKS`]).
pub(crate) fn same_tick_world_tasks() -> u64 {
    SAME_TICK_WORLD_TASKS.with(Cell::get)
}

/// The queue of an owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Queue {
    /// The global owner, without worlds (and delayed background tasks until they are due).
    Global,
    /// The exclusive owner: every world lent.
    Exclusive,
    /// A world (by index).
    World(u32),
}

#[derive(Debug)]
struct Task {
    id: u64,
    plugin: u32,
    period: u64,
    /// The entity an entity task follows.
    entity: Option<u128>,
    /// Runs on a background thread (waits on the global queue while delayed).
    background: bool,
    run: abi::scheduler::TaskFn,
    /// Runs instead of `run` when the entity of an entity task is gone.
    retired: Option<abi::scheduler::TaskFn>,
    drop: Option<abi::DropFn>,
    user: SendPtr,
}

/// A chunk request that ended in a world ([`crate::PluginHost::chunk_requests_done`]).
#[derive(Debug, Clone, Copy)]
pub struct ChunkRequestDone {
    /// The request's token ([`crate::ServerHost::request_chunk`]).
    pub token: u64,
}

/// A plugin's chunk request, queued to its world ([`crate::ServerHost::request_chunk`]).
#[derive(Debug, Clone, Copy)]
pub struct ChunkRequest<'a> {
    /// The world index.
    pub world: u32,
    /// The requesting plugin's id (its chunk ticket).
    pub plugin: &'a str,
    /// The chunk.
    pub x: i32,
    /// The chunk.
    pub z: i32,
    /// Generate the chunk when it does not exist yet.
    pub generate: bool,
    /// Reported back in [`ChunkRequestDone`] once the request ended.
    pub token: u64,
}

/// What a schedule call asks for, from a task spec.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Request {
    queue: Queue,
    generation: Option<u32>,
    entity: Option<u128>,
    background: bool,
    delay: u64,
    period: u64,
    run: abi::scheduler::TaskFn,
    retired: Option<abi::scheduler::TaskFn>,
    drop: Option<abi::DropFn>,
    user: *mut std::ffi::c_void,
}

impl Request {
    /// The request of a spec.
    pub(crate) fn new(inner: &Inner, spec: &abi::scheduler::TaskSpec) -> crate::api::Result<Self> {
        let owner = &spec.owner;
        let entity = (owner.kind == abi::owner::ENTITY).then(|| owner.entity.to_u128());
        let queue = match owner.kind {
            abi::owner::GLOBAL | abi::owner::BACKGROUND => Queue::Global,
            abi::owner::EXCLUSIVE => Queue::Exclusive,
            abi::owner::WORLD | abi::owner::REGION => world_queue(inner, owner.world.index)?,
            abi::owner::ENTITY => {
                let world = if owner.world.index == abi::WorldHandle::NONE.index {
                    entity
                        .and_then(|e| inner.server()?.player_world(e))
                        .ok_or_else(|| {
                            Error::not_found("the owner names no world (see scheduler.of_entity)")
                        })?
                } else {
                    owner.world.index
                };
                world_queue(inner, world)?
            }
            _ => return Err(Error::invalid("unknown owner kind")),
        };
        let generation = match queue {
            Queue::World(index) if owner.world.index == abi::WorldHandle::NONE.index => inner
                .server()
                .and_then(|s| s.current_handle(index))
                .map(|h| h.generation),
            Queue::World(_) => Some(owner.world.generation),
            _ => None,
        };
        Ok(Request {
            queue,
            generation,
            entity,
            background: owner.kind == abi::owner::BACKGROUND,
            delay: spec.delay_ticks,
            period: spec.period_ticks,
            run: spec.run,
            retired: spec.retired.filter(|_| entity.is_some()),
            drop: spec.drop,
            user: spec.user,
        })
    }
}

/// The queue of a world, refused when the server knows no such world.
fn world_queue(inner: &Inner, world: u32) -> Result<Queue, Status> {
    if let Some(server) = inner.server()
        && server.current_handle(world).is_none()
    {
        return Err(status::NOT_FOUND);
    }
    Ok(Queue::World(world))
}

/// The waiting tasks of one owner, by due tick and id.
#[derive(Debug, Default)]
struct Waiting {
    closing: bool,
    due: BTreeMap<(u64, u64), Task>,
    /// The due tick of each waiting task.
    at: HashMap<u64, u64>,
}

impl Waiting {
    fn push(&mut self, due: u64, task: Task) {
        self.at.insert(task.id, due);
        self.due.insert((due, task.id), task);
    }

    fn remove(&mut self, id: u64, plugin: u32) -> Option<Task> {
        let due = *self.at.get(&id)?;
        if self.due.get(&(due, id)).is_none_or(|t| t.plugin != plugin) {
            return None;
        }
        self.at.remove(&id);
        self.due.remove(&(due, id))
    }

    /// Takes the tasks due at `tick`, in due order.
    fn take_due(&mut self, tick: u64) -> Vec<Task> {
        let mut due = Vec::new();
        while let Some(entry) = self.due.first_entry() {
            if entry.key().0 > tick {
                break;
            }
            let task = entry.remove();
            self.at.remove(&task.id);
            due.push(task);
        }
        due
    }

    fn drain(&mut self, keep: impl Fn(&Task) -> bool) -> Vec<Task> {
        let ids: Vec<(u64, u64)> = self
            .due
            .iter()
            .filter(|(_, t)| !keep(t))
            .map(|(k, _)| *k)
            .collect();
        ids.into_iter()
            .filter_map(|key| {
                self.at.remove(&key.1);
                self.due.remove(&key)
            })
            .collect()
    }
}

#[derive(Debug, Default)]
pub(crate) struct Tasks {
    next_id: AtomicU64,
    queues: CheckedRwLock<HashMap<Queue, Arc<CheckedMutex<Waiting>>>>,
    /// Tasks cancelled while they ran (they are not put back), with a count for the fast path.
    cancelled: CheckedMutex<std::collections::HashSet<u64>>,
    cancelled_count: AtomicUsize,
    /// Tasks that run once their chunk request ended, by task id ([`Tasks::request_chunk`]).
    chunk_requests: CheckedMutex<HashMap<u64, Task>>,
    /// Slow stop-the-world tasks per plugin id since its last warning ([`SLOW_REPORT`]).
    slow: CheckedMutex<HashMap<String, SlowTasks>>,
}

/// A plugin's slow stop-the-world tasks since its last warning.
#[derive(Debug)]
struct SlowTasks {
    since: Instant,
    count: u32,
    longest: Duration,
    total: Duration,
}

/// Frees a task's user data through the plugin.
fn drop_task(inner: &Inner, task: &Task) {
    let (Some(drop), Some(plugin)) = (task.drop, inner.plugin(task.plugin)) else {
        return;
    };
    plugin.call_drop("dropping a task", || {
        // SAFETY: the plugin's drop function for its own user data, called once.
        unsafe { drop(task.user.0) };
        status::OK
    });
}

/// Prevent new tasks while the server decides whether to remove a world.
struct Closing(Arc<CheckedMutex<Waiting>>);

impl Drop for Closing {
    fn drop(&mut self) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .closing = false;
    }
}

impl crate::PluginHost {
    /// Reserve an empty world queue for unloading without holding a lock across plugin calls.
    pub fn close_world_queue(&self, index: u32) -> Result<impl Drop + use<>, Status> {
        let queue = self.inner.tasks.queue(Queue::World(index));
        let mut waiting = queue.lock().unwrap_or_else(PoisonError::into_inner);
        if waiting.closing || !waiting.due.is_empty() {
            return Err(status::DENIED);
        }
        waiting.closing = true;
        drop(waiting);
        Ok(Closing(queue))
    }
}

impl Tasks {
    /// The queue of an owner, created on first use.
    fn queue(&self, queue: Queue) -> Arc<CheckedMutex<Waiting>> {
        if let Some(q) = self
            .queues
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&queue)
        {
            return Arc::clone(q);
        }
        Arc::clone(
            self.queues
                .write()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(queue)
                .or_default(),
        )
    }

    /// The queue of an owner if it has one.
    fn existing(&self, queue: Queue) -> Option<Arc<CheckedMutex<Waiting>>> {
        self.queues
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&queue)
            .cloned()
    }

    fn all(&self) -> Vec<Arc<CheckedMutex<Waiting>>> {
        self.queues
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .cloned()
            .collect()
    }

    fn push(&self, queue: Queue, due: u64, task: Task) {
        self.queue(queue)
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(due, task);
    }

    /// Schedules a task; its id. On an error the caller keeps its user data.
    pub(crate) fn schedule(
        &self,
        inner: &Inner,
        plugin: &Plugin,
        request: &Request,
    ) -> Result<u64, Status> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let now = inner.tick.load(Ordering::Acquire);
        let task = Task {
            id,
            plugin: plugin.local,
            period: request.period,
            entity: request.entity,
            background: request.background,
            run: request.run,
            retired: request.retired,
            drop: request.drop,
            user: Shared(request.user),
        };
        if request.background && request.delay == 0 {
            let server = inner.server().ok_or(status::WRONG_PHASE)?;
            let host = HostRef(inner.self_arc().ok_or(status::WRONG_PHASE)?);
            server.spawn_background(Box::new(move || run_background(&host.0, task)));
            return Ok(id);
        }
        let queue = self.queue(request.queue);
        let mut waiting = queue.lock().unwrap_or_else(PoisonError::into_inner);
        if waiting.closing {
            return Err(status::DENIED);
        }
        if let Queue::World(index) = request.queue
            && let Some(server) = inner.server()
            && server.current_handle(index).map(|h| h.generation) != request.generation
        {
            return Err(status::NOT_FOUND);
        }
        if request.delay == 0 && matches!(request.queue, Queue::World(_)) {
            SAME_TICK_WORLD_TASKS.with(|c| c.set(c.get().wrapping_add(1)));
        }
        waiting.push(now.saturating_add(request.delay), task);
        Ok(id)
    }

    pub(crate) fn cancel(&self, inner: &Inner, plugin: u32, id: u64) -> Status {
        let removed = self.all().into_iter().find_map(|q| {
            q.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(id, plugin)
        });
        if let Some(task) = removed {
            drop_task(inner, &task);
        } else {
            // Running now (or unknown): it is not put back.
            self.cancelled
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id);
            self.cancelled_count.fetch_add(1, Ordering::Release);
        }
        status::OK
    }

    fn take_due(&self, queue: Queue, tick: u64) -> Vec<Task> {
        self.existing(queue).map_or_else(Vec::new, |q| {
            q.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take_due(tick)
        })
    }

    /// Whether a task was cancelled while it ran (forgets it).
    fn was_cancelled(&self, id: u64) -> bool {
        if self.cancelled_count.load(Ordering::Acquire) == 0 {
            return false;
        }
        let removed = self
            .cancelled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id);
        if removed {
            self.cancelled_count.fetch_sub(1, Ordering::Release);
        }
        removed
    }

    /// Puts a periodic task back, or frees it.
    fn finish(&self, inner: &Inner, task: Task, queue: Queue, tick: u64, ran: Status) {
        let cancelled = self.was_cancelled(task.id);
        let alive = inner
            .plugin(task.plugin)
            .is_some_and(|p| p.enabled.load(Ordering::Acquire));
        if task.period == 0 || cancelled || !alive || ran == status::PANICKED {
            drop_task(inner, &task);
            return;
        }
        self.push(queue, tick.saturating_add(task.period), task);
    }

    /// Runs the due global tasks (without worlds), then the due exclusive ones, with every
    /// world lent before the first of those runs.
    pub(crate) fn run_global(&self, inner: &Inner, tick: u64, worlds: &mut dyn GlobalWorlds) {
        for task in self.take_due(Queue::Global, tick) {
            if task.background {
                // A delayed background task: now off to a background thread.
                if let (Some(server), Some(host)) = (inner.server(), inner.self_arc()) {
                    let host = HostRef(host);
                    server.spawn_background(Box::new(move || run_background(&host.0, task)));
                } else {
                    drop_task(inner, &task);
                }
                continue;
            }
            let ran = run_with(inner, &task, task.run, None);
            self.finish(inner, task, Queue::Global, tick, ran);
        }
        self.report_slow(false);
        let mut lent = false;
        let sequential = worlds.is_sequential();
        let exclusive_start = hybrid_platform::time::now();
        let mut ran_any = false;
        let mut due = self.take_due(Queue::Exclusive, tick).into_iter();
        while let Some(task) = due.next() {
            if ran_any && exclusive_start.elapsed() >= EXCLUSIVE_TICK_BUDGET {
                let next_tick = tick.saturating_add(1);
                self.push(Queue::Exclusive, next_tick, task);
                for rest in due {
                    self.push(Queue::Exclusive, next_tick, rest);
                }
                break;
            }
            let ran = match inner.plugin(task.plugin) {
                Some(plugin) => {
                    if !lent {
                        worlds.lend();
                        lent = true;
                    }
                    let start = hybrid_platform::time::now();
                    let mut ctx = CallCtx::global(worlds, &plugin);
                    let ran = call_task(&plugin, &task, task.run, &mut ctx);
                    self.log_exclusive(&plugin, start.elapsed(), sequential);
                    ran
                }
                None => status::NOT_FOUND,
            };
            ran_any = true;
            self.finish(inner, task, Queue::Exclusive, tick, ran);
        }
    }

    /// Logs a slow stop-the-world task: a plugin's first at once, its further ones within
    /// [`SLOW_REPORT`] as one line when that ends, so a plugin that stalls the server often
    /// does not flood the console. Suppressed when `sequential` is true because all worlds
    /// share the main thread and no separate world threads are paused.
    fn log_exclusive(&self, plugin: &Plugin, took: Duration, sequential: bool) {
        if sequential {
            if took >= SLOW_EXCLUSIVE {
                log::trace!(
                    "Plugin {} ran an exclusive task for {} ms (sequential worlds)",
                    plugin.id(),
                    took.as_millis()
                );
            }
            return;
        }
        if took < SLOW_EXCLUSIVE {
            log::trace!(
                "Plugin {} stopped every world for {} µs (an exclusive task)",
                plugin.id(),
                took.as_micros()
            );
            return;
        }
        let mut slow = self.slow.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(seen) = slow.get_mut(plugin.id()) {
            seen.count += 1;
            seen.longest = seen.longest.max(took);
            seen.total += took;
            return;
        }
        log::warn!(
            "Plugin {} stopped every world for {} ms (an exclusive task); further ones within \
             {} s are counted",
            plugin.id(),
            took.as_millis(),
            SLOW_REPORT.as_secs()
        );
        slow.insert(
            plugin.id().to_owned(),
            SlowTasks {
                since: hybrid_platform::time::now(),
                count: 0,
                longest: Duration::ZERO,
                total: Duration::ZERO,
            },
        );
    }

    /// Logs the counted slow stop-the-world tasks of every plugin whose [`SLOW_REPORT`] ended
    /// (`all`: also the running ones, when the server stops).
    pub(crate) fn report_slow(&self, all: bool) {
        let mut slow = self.slow.lock().unwrap_or_else(PoisonError::into_inner);
        if slow.is_empty() {
            return;
        }
        slow.retain(|plugin, seen| {
            let ended = all || seen.since.elapsed() >= SLOW_REPORT;
            if ended && seen.count > 0 {
                log::warn!(
                    "Plugin {plugin} stopped every world {} more times in {} s (exclusive \
                     tasks): {} ms in total, the longest {} ms",
                    seen.count,
                    seen.since.elapsed().as_secs(),
                    seen.total.as_millis(),
                    seen.longest.as_millis()
                );
            }
            !ended
        });
    }

    pub(crate) fn run_world(&self, inner: &Inner, world: &mut dyn crate::api::World, tick: u64) {
        let id = world.handle().index;
        for task in self.take_due(Queue::World(id), tick) {
            if let Some(entity) = task.entity
                && !world.owns(&Subject::Entity(abi::Uuid::from_u128(entity)))
            {
                // The entity left this world: a player continues on its new world, anything
                // else ends.
                let moved = inner.server().and_then(|s| s.player_world(entity));
                match moved {
                    Some(w) if w != id => {
                        let due = tick;
                        self.push(Queue::World(w), due, task);
                    }
                    _ => {
                        if let Some(retired) = task.retired {
                            run_with(inner, &task, retired, Some(&mut *world));
                        }
                        drop_task(inner, &task);
                    }
                }
                continue;
            }
            let ran = run_with(inner, &task, task.run, Some(&mut *world));
            self.finish(inner, task, Queue::World(id), tick, ran);
        }
    }

    /// Requests a chunk of `world` for `plugin`: the server loads (with `generate` also
    /// generates) it in its parallel chunk pipeline and `spec.run` runs on the world's owner
    /// once the request ended, while the chunk is still loaded (it is not when it never existed
    /// without `generate` or could not be read). Any thread may call it.
    pub(crate) fn request_chunk(
        &self,
        inner: &Inner,
        plugin: &Plugin,
        world: abi::WorldHandle,
        (x, z): (i32, i32),
        generate: bool,
        spec: &abi::chunks::ChunkRequestSpec,
    ) -> Result<u64, Status> {
        let server = inner.server().ok_or(status::WRONG_PHASE)?;
        let queue = self.queue(Queue::World(world.index));
        let waiting = queue.lock().unwrap_or_else(PoisonError::into_inner);
        if waiting.closing {
            return Err(status::DENIED);
        }
        if server
            .current_handle(world.index)
            .is_none_or(|h| h.generation != world.generation)
        {
            return Err(status::NOT_FOUND);
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let task = Task {
            id,
            plugin: plugin.local,
            period: 0,
            entity: None,
            background: false,
            run: spec.run,
            retired: None,
            drop: spec.drop,
            user: Shared(spec.user),
        };
        self.chunk_requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, task);
        let request = ChunkRequest {
            world: world.index,
            plugin: plugin.id(),
            x,
            z,
            generate,
            token: id,
        };
        if let Err(e) = server.request_chunk(request) {
            // Refused: the caller keeps its user data.
            self.chunk_requests
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&id);
            return Err(e);
        }
        Ok(id)
    }

    /// Runs the tasks of the chunk requests that ended in `world`.
    pub(crate) fn chunk_requests_done(
        &self,
        inner: &Inner,
        world: &mut dyn crate::api::World,
        done: &[ChunkRequestDone],
    ) {
        for d in done {
            let task = self
                .chunk_requests
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&d.token);
            if let Some(task) = task {
                run_with(inner, &task, task.run, Some(&mut *world));
                drop_task(inner, &task);
            }
        }
    }

    /// Drops every task of a plugin (disabled or reloaded).
    pub(crate) fn drop_plugin(&self, inner: &Inner, plugin: u32) {
        let mut removed: Vec<Task> = self
            .chunk_requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extract_if(|_, t| t.plugin == plugin)
            .map(|(_, t)| t)
            .collect();
        removed.extend(self.all().into_iter().flat_map(|q| {
            q.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .drain(|t| t.plugin != plugin)
        }));
        for task in &removed {
            drop_task(inner, task);
        }
    }

    /// Drops every task (shutdown).
    pub(crate) fn clear(&self, inner: &Inner) {
        let mut removed: Vec<Task> = self
            .chunk_requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain()
            .map(|(_, t)| t)
            .collect();
        removed.extend(self.all().into_iter().flat_map(|q| {
            q.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .drain(|_| false)
        }));
        for task in &removed {
            drop_task(inner, task);
        }
    }
}

/// Logs a stop-the-world task: a warning when it held the worlds long.
/// Runs one of a task's functions (`run` or `retired`).
fn run_with(
    inner: &Inner,
    task: &Task,
    f: abi::scheduler::TaskFn,
    world: Option<&mut dyn crate::api::World>,
) -> Status {
    let Some(plugin) = inner.plugin(task.plugin) else {
        return status::NOT_FOUND;
    };
    let mut ctx = CallCtx::new(world, &plugin);
    call_task(&plugin, task, f, &mut ctx)
}

/// Calls one of a task's functions with a context.
fn call_task(
    plugin: &Plugin,
    task: &Task,
    f: abi::scheduler::TaskFn,
    ctx: &mut CallCtx<'_, '_>,
) -> Status {
    plugin.call("a scheduled task", || {
        // SAFETY: the plugin's task and user data live until its drop function runs.
        unsafe { f(task.user.0, ctx.as_raw()) }
    })
}

/// A host reference for a background job.
struct HostRef(Arc<Inner>);

/// Runs a background task; a periodic one waits on the global queue for its next run.
fn run_background(inner: &Inner, task: Task) {
    IN_BACKGROUND.set(true);
    let ran = run_with(inner, &task, task.run, None);
    IN_BACKGROUND.set(false);
    let tick = inner.tick.load(Ordering::Acquire);
    inner.tasks.finish(inner, task, Queue::Global, tick, ran);
}

/// The owner of a callback's context ([`abi::scheduler::Scheduler::current`]).
pub(crate) fn current(ctx: &mut CallCtx<'_, '_>) -> abi::Owner {
    let none = abi::Owner {
        kind: abi::owner::GLOBAL,
        world: abi::WorldHandle::NONE,
        pos: abi::BlockPos { x: 0, y: 0, z: 0 },
        entity: abi::Uuid::from_u128(0),
    };
    if let Some(world) = ctx.world.as_deref_mut() {
        return abi::Owner {
            kind: abi::owner::WORLD,
            world: world.handle(),
            ..none
        };
    }
    let kind = if ctx.worlds.is_some() {
        abi::owner::EXCLUSIVE
    } else if IN_BACKGROUND.get() {
        abi::owner::BACKGROUND
    } else {
        abi::owner::GLOBAL
    };
    abi::Owner { kind, ..none }
}

impl Inner {
    /// A strong reference to this host (for background jobs).
    pub(crate) fn self_arc(&self) -> Option<Arc<Inner>> {
        crate::HOSTS
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(usize::from(self.index))?
            .upgrade()
    }
}
