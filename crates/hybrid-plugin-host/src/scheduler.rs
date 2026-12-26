//! Plugin tasks on owners. There is no main thread: a task only touches what its owner owns.
//!
//! - global: the server thread between ticks, without worlds (`GLOBAL`);
//! - exclusive: the same with every world lent, while no world ticks (`EXCLUSIVE`); logged at
//!   debug level when it is slow;
//! - either of those as soon as the server is between ticks (`task_flag::BETWEEN_TICKS`), on
//!   queues of their own that the server drains in its wait for the next tick;
//! - a world: worlds, regions (the world of a block today) and entities (the world the entity
//!   is in, following it to other worlds);
//! - background threads.
//!
//! Each owner has its own queue ordered by due tick, so a tick takes only its due tasks (no
//! scan of the waiting ones) and owners never wait for each other's queue.
//!
//! No index of all entities exists. An entity's task waits on the queue of the world the entity
//! is in as far as that is known at no cost: an online player's, else the one of the callback
//! that schedules it. A task without such a world, or whose entity is not there when it is due,
//! goes to the queue [`Queue::Entity`]: the server thread asks every loaded world once between
//! ticks (a look into its UUID map) for all of them together, and hands each to its world for
//! the tick that follows.

use crate::lockcheck::{CheckedMutex, CheckedRwLock};
use hybrid_platform::time::{Duration, Instant};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, PoisonError};

use hybrid_abi::{self as abi, Status, status};

use crate::api::{Error, Subject};
use crate::context::CallCtx;
use crate::{GlobalWorlds, Inner, Plugin, SendPtr, Shared};

/// A stop-the-world task slower than this is logged at debug level (Paper reports overload only as
/// "Can't keep up!").
const SLOW_EXCLUSIVE: Duration = Duration::from_millis(50);
/// Time budget for draining queued stop-the-world exclusive tasks in a single tick.
/// At least one due task always runs; remaining due tasks yield to the next tick so worlds
/// and chunk/network processing do not stall for seconds when many plugins fire startup tasks.
const EXCLUSIVE_TICK_BUDGET: Duration = Duration::from_millis(15);
/// Tighter time budget for between-tick exclusive tasks so they do not eat into the next tick.
/// Remaining due tasks yield to the next tick's exclusive queue instead of stranding between ticks.
const EXCLUSIVE_BETWEEN_BUDGET: Duration = Duration::from_millis(8);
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

/// Whether a background task runs on this thread.
pub(crate) fn in_background() -> bool {
    IN_BACKGROUND.get()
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
    /// The global owner as soon as the server is between ticks (`BETWEEN_TICKS`).
    GlobalBetween,
    /// The exclusive owner as soon as the server is between ticks (`BETWEEN_TICKS`).
    ExclusiveBetween,
    /// A world (by index).
    World(u32),
    /// Entity tasks whose world the server thread finds between ticks once they are due
    /// ([`Tasks::find_entities`]).
    Entity,
}

#[derive(Debug)]
struct Task {
    id: u64,
    plugin: u32,
    period: u64,
    /// The entity an entity task follows.
    entity: Option<u128>,
    /// The world an entity task was due in without its entity ([`Tasks::find_entities`]).
    left: Option<abi::WorldHandle>,
    /// No world has the entity: `retired` runs in the world it left.
    gone: bool,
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
    pub(crate) fn new(
        inner: &Inner,
        spec: &abi::scheduler::TaskSpec,
        flags: u32,
    ) -> crate::api::Result<Self> {
        let owner = &spec.owner;
        let entity = (owner.kind == abi::owner::ENTITY).then(|| owner.entity.to_u128());
        if flags & !abi::scheduler::task_flag::BETWEEN_TICKS != 0 {
            return Err(Error::invalid("unknown task flags"));
        }
        if flags & abi::scheduler::task_flag::BETWEEN_TICKS != 0 {
            if spec.delay_ticks != 0 || spec.period_ticks != 0 {
                return Err(Error::invalid(
                    "a task between ticks runs once at once (no delay, no period)",
                ));
            }
            let queue = match owner.kind {
                abi::owner::GLOBAL => Queue::GlobalBetween,
                abi::owner::EXCLUSIVE => Queue::ExclusiveBetween,
                _ => {
                    return Err(Error::invalid(
                        "a task between ticks runs on the global or exclusive owner",
                    ));
                }
            };
            return Ok(Request {
                queue,
                generation: None,
                entity: None,
                background: false,
                delay: 0,
                period: 0,
                run: spec.run,
                retired: None,
                drop: spec.drop,
                user: spec.user,
            });
        }
        let queue = match owner.kind {
            abi::owner::GLOBAL | abi::owner::BACKGROUND => Queue::Global,
            abi::owner::EXCLUSIVE => Queue::Exclusive,
            abi::owner::WORLD | abi::owner::REGION => world_queue(inner, owner.world.index)?,
            abi::owner::ENTITY => {
                if owner.world.index == abi::WorldHandle::NONE.index {
                    entity_queue(inner, owner.entity.to_u128())
                } else {
                    world_queue(inner, owner.world.index)?
                }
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

/// The queue of an entity's task that names no world: its world as far as it is known without
/// asking the worlds.
fn entity_queue(inner: &Inner, entity: u128) -> Queue {
    let Some(server) = inner.server() else {
        return Queue::Entity;
    };
    server
        .player_world(entity)
        .or_else(|| {
            crate::context::callback_world()
                .filter(|w| {
                    server
                        .current_handle(w.index)
                        .is_some_and(|h| h.generation == w.generation)
                })
                .map(|w| w.index)
        })
        .map_or(Queue::Entity, Queue::World)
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

    /// Whether a task is due at `tick`.
    fn is_due(&self, tick: u64) -> bool {
        self.due
            .first_key_value()
            .is_some_and(|((due, _), _)| *due <= tick)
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
    /// Ticks the server was paused, on top of the game's tick ([`Tasks::now`]).
    paused_ticks: AtomicU64,
    /// Fixed owner queues kept inline to avoid RwLock + HashMap + Arc::clone on every tick.
    global: CheckedMutex<Waiting>,
    exclusive: CheckedMutex<Waiting>,
    global_between: CheckedMutex<Waiting>,
    exclusive_between: CheckedMutex<Waiting>,
    entity: CheckedMutex<Waiting>,
    /// Per-world queues, indexed by world index.
    world_queues: CheckedRwLock<HashMap<u32, Arc<CheckedMutex<Waiting>>>>,
    /// Tasks cancelled while they ran (they are not put back), with a count for the fast path.
    cancelled: CheckedMutex<std::collections::HashSet<u64>>,
    cancelled_count: AtomicUsize,
    /// Tasks that run once their chunk request ended, by task id ([`Tasks::request_chunk`]).
    chunk_requests: CheckedMutex<HashMap<u64, Task>>,
    /// The chunk requests threads wait for, by token ([`Tasks::await_chunk`]): set and woken
    /// once the request ended.
    chunk_waits: CheckedMutex<HashMap<u64, (Arc<AtomicBool>, hybrid_handover::Waker)>>,
    /// Slow stop-the-world tasks per plugin id since its last log line ([`SLOW_REPORT`]).
    slow: CheckedMutex<HashMap<String, SlowTasks>>,
    /// Tasks wait on the queues between ticks and the server was woken for them.
    between_pending: AtomicBool,
    /// Wakes the server thread for the tasks between ticks ([`Tasks::run_between`]).
    between_waker: OnceLock<BetweenWaker>,
}

/// Wakes the server thread for the tasks between ticks.
pub(crate) struct BetweenWaker(pub(crate) Box<dyn Fn() + Send + Sync>);

impl std::fmt::Debug for BetweenWaker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BetweenWaker")
    }
}

/// A plugin's slow stop-the-world tasks since its last log line.
#[derive(Debug)]
struct SlowTasks {
    since: Instant,
    count: u32,
    longest: Duration,
    total: Duration,
    lock_wait: Duration,
    body: Duration,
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
    /// Wakes the server thread for [`Self::run_between_ticks`] (`task_flag::BETWEEN_TICKS`).
    pub fn set_between_ticks_waker(&self, wake: Box<dyn Fn() + Send + Sync>) {
        self.inner.tasks.set_between_waker(wake);
    }

    /// Whether tasks wait to run between ticks ([`Self::run_between_ticks`]).
    #[inline]
    pub fn between_ticks_pending(&self) -> bool {
        self.inner.tasks.between_pending()
    }

    /// Runs the between-tick tasks: in the wait for the next tick and before a tick's globals.
    pub fn run_between_ticks(&self, worlds: &mut dyn GlobalWorlds) {
        self.inner.tasks.run_between(&self.inner, worlds);
    }

    /// Reserve an empty world queue for unloading without holding a lock across plugin calls.
    pub fn close_world_queue(&self, index: u32) -> Result<impl Drop + use<>, Status> {
        let queue = self.inner.tasks.world_queue(index);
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
    fn fixed_queues(&self) -> [&CheckedMutex<Waiting>; 5] {
        [
            &self.global,
            &self.exclusive,
            &self.global_between,
            &self.exclusive_between,
            &self.entity,
        ]
    }

    /// The queue of a world, created on first use.
    fn world_queue(&self, index: u32) -> Arc<CheckedMutex<Waiting>> {
        if let Some(q) = self
            .world_queues
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&index)
        {
            return Arc::clone(q);
        }
        Arc::clone(
            self.world_queues
                .write()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(index)
                .or_default(),
        )
    }

    /// The queue of a world if it has one.
    fn existing_world(&self, index: u32) -> Option<Arc<CheckedMutex<Waiting>>> {
        self.world_queues
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&index)
            .cloned()
    }

    fn all_world_queues(&self) -> Vec<Arc<CheckedMutex<Waiting>>> {
        self.world_queues
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .cloned()
            .collect()
    }

    #[inline]
    fn with_queue<R>(&self, queue: Queue, f: impl FnOnce(&mut Waiting) -> R) -> R {
        match queue {
            Queue::Global => f(&mut self.global.lock().unwrap_or_else(PoisonError::into_inner)),
            Queue::Exclusive => {
                f(&mut self.exclusive.lock().unwrap_or_else(PoisonError::into_inner))
            }
            Queue::GlobalBetween => f(&mut self
                .global_between
                .lock()
                .unwrap_or_else(PoisonError::into_inner)),
            Queue::ExclusiveBetween => f(&mut self
                .exclusive_between
                .lock()
                .unwrap_or_else(PoisonError::into_inner)),
            Queue::Entity => f(&mut self.entity.lock().unwrap_or_else(PoisonError::into_inner)),
            Queue::World(index) => {
                let q = self.world_queue(index);
                let mut waiting = q.lock().unwrap_or_else(PoisonError::into_inner);
                f(&mut waiting)
            }
        }
    }

    #[inline]
    fn with_existing<R>(&self, queue: Queue, f: impl FnOnce(&mut Waiting) -> R) -> Option<R> {
        match queue {
            Queue::Global => Some(f(
                &mut self.global.lock().unwrap_or_else(PoisonError::into_inner),
            )),
            Queue::Exclusive => Some(f(
                &mut self.exclusive.lock().unwrap_or_else(PoisonError::into_inner),
            )),
            Queue::GlobalBetween => Some(f(&mut self
                .global_between
                .lock()
                .unwrap_or_else(PoisonError::into_inner))),
            Queue::ExclusiveBetween => Some(f(&mut self
                .exclusive_between
                .lock()
                .unwrap_or_else(PoisonError::into_inner))),
            Queue::Entity => Some(f(
                &mut self.entity.lock().unwrap_or_else(PoisonError::into_inner),
            )),
            Queue::World(index) => self.existing_world(index).map(|q| {
                let mut waiting = q.lock().unwrap_or_else(PoisonError::into_inner);
                f(&mut waiting)
            }),
        }
    }

    fn push(&self, queue: Queue, due: u64, task: Task) {
        self.with_queue(queue, |waiting| waiting.push(due, task));
    }

    fn push_batch(&self, queue: Queue, due: u64, tasks: impl IntoIterator<Item = Task>) {
        self.with_queue(queue, |waiting| {
            for task in tasks {
                waiting.push(due, task);
            }
        });
    }

    /// What the due ticks of a queue count: the game's ticks, for the global and exclusive
    /// owner also the ticks the server was paused.
    fn now(&self, inner: &Inner, queue: Queue) -> u64 {
        let tick = inner.tick.load(Ordering::Acquire);
        match queue {
            Queue::World(_) | Queue::Entity => tick,
            _ => tick.saturating_add(self.paused_ticks.load(Ordering::Acquire)),
        }
    }

    /// Counts a tick of a paused server ([`Self::now`]).
    pub(crate) fn count_paused_tick(&self) {
        self.paused_ticks.fetch_add(1, Ordering::AcqRel);
    }

    /// Schedules a task; its id. On an error the caller keeps its user data.
    pub(crate) fn schedule(
        &self,
        inner: &Inner,
        plugin: &Plugin,
        request: &Request,
    ) -> Result<u64, Status> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let now = self.now(inner, request.queue);
        let task = Task {
            id,
            plugin: plugin.local,
            period: request.period,
            entity: request.entity,
            left: None,
            gone: false,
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
        if matches!(
            request.queue,
            Queue::GlobalBetween | Queue::ExclusiveBetween
        ) {
            self.push_between(request.queue, task);
            return Ok(id);
        }
        self.with_queue(request.queue, |waiting| {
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
        })
    }

    /// Queues a task between ticks and wakes the server once for all that wait.
    fn push_between(&self, queue: Queue, task: Task) {
        // Due at once; queued before the flag is set, so the run the wake causes sees it.
        self.push(queue, 0, task);
        if !self.between_pending.swap(true, Ordering::AcqRel)
            && let Some(wake) = self.between_waker.get()
        {
            (wake.0)();
        }
    }

    /// Sets how the server thread is woken for the tasks between ticks (once).
    pub(crate) fn set_between_waker(&self, wake: Box<dyn Fn() + Send + Sync>) {
        let _ = self.between_waker.set(BetweenWaker(wake));
    }

    /// Whether tasks wait to run between ticks.
    pub(crate) fn between_pending(&self) -> bool {
        self.between_pending.load(Ordering::Acquire)
    }

    /// Runs the tasks waiting to run between ticks: the global ones, then the exclusive ones
    /// with every world lent (only when there are any). Tasks they schedule wake the server
    /// again.
    pub(crate) fn run_between(&self, inner: &Inner, worlds: &mut dyn GlobalWorlds) {
        if !self.between_pending.swap(false, Ordering::AcqRel) {
            return;
        }
        let tick = inner.tick.load(Ordering::Acquire);
        for task in self.take_due(Queue::GlobalBetween, u64::MAX) {
            let ran = run_with(inner, &task, task.run, None);
            self.finish(inner, task, Queue::GlobalBetween, tick, ran);
        }
        let due = self.take_due(Queue::ExclusiveBetween, u64::MAX);
        self.run_exclusive(inner, due, Queue::ExclusiveBetween, tick, worlds);
    }

    pub(crate) fn cancel(&self, inner: &Inner, plugin: u32, id: u64) -> Status {
        let removed = self
            .fixed_queues()
            .into_iter()
            .find_map(|q| {
                q.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(id, plugin)
            })
            .or_else(|| {
                self.all_world_queues().into_iter().find_map(|q| {
                    q.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .remove(id, plugin)
                })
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
        self.with_existing(queue, |waiting| waiting.take_due(tick))
            .unwrap_or_default()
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

    /// Hands a waiting task over to another owner's queue, unless it was cancelled meanwhile.
    fn forward(&self, inner: &Inner, queue: Queue, due: u64, task: Task) {
        if self.was_cancelled(task.id) {
            drop_task(inner, &task);
        } else {
            self.push(queue, due, task);
        }
    }

    /// Finds the worlds of the due entity tasks that wait for theirs, while no world ticks:
    /// each goes to the world that holds its entity and runs in the tick that follows. One
    /// whose entity is on its way into a world is asked for again next tick; one no world
    /// holds ends (`retired`), in the world its entity left if that is still loaded.
    fn find_entities(&self, inner: &Inner, tick: u64, worlds: &mut dyn GlobalWorlds) {
        let waiting = self
            .entity
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_due(tick);
        if !waiting {
            return;
        }
        // Lent before the tasks leave their queue: a cancel made meanwhile finds them there.
        worlds.lend();
        for mut task in self.take_due(Queue::Entity, tick) {
            let Some(entity) = task.entity else {
                drop_task(inner, &task);
                continue;
            };
            if let Some(world) = worlds.entity_world(entity) {
                self.forward(inner, Queue::World(world), tick, task);
            } else if worlds.travelling(entity) {
                self.forward(inner, Queue::Entity, tick.saturating_add(1), task);
            } else if let Some(left) = task.left.filter(|left| {
                inner
                    .server()
                    .and_then(|s| s.current_handle(left.index))
                    .is_some_and(|h| h.generation == left.generation)
            }) {
                task.gone = true;
                self.forward(inner, Queue::World(left.index), tick, task);
            } else {
                self.retire(inner, &task, None);
            }
        }
    }

    /// Ends an entity task whose entity is gone.
    fn retire(&self, inner: &Inner, task: &Task, world: Option<&mut dyn crate::api::World>) {
        if !self.was_cancelled(task.id)
            && let Some(retired) = task.retired
        {
            run_with(inner, task, retired, world);
        }
        drop_task(inner, task);
    }

    /// Runs the due global tasks (without worlds), then the due exclusive ones, with every
    /// world lent before the first of those runs; then finds the worlds of the entity tasks
    /// that wait for theirs.
    pub(crate) fn run_global(&self, inner: &Inner, tick: u64, worlds: &mut dyn GlobalWorlds) {
        let turn = self.now(inner, Queue::Global);
        for task in self.take_due(Queue::Global, turn) {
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
            self.finish(inner, task, Queue::Global, turn, ran);
        }
        self.report_slow(false);
        let due = self.take_due(Queue::Exclusive, turn);
        self.run_exclusive(inner, due, Queue::Exclusive, turn, worlds);
        self.find_entities(inner, tick, worlds);
    }

    /// Runs exclusive tasks, with every world lent before the first of them runs.
    fn run_exclusive(
        &self,
        inner: &Inner,
        due: Vec<Task>,
        queue: Queue,
        tick: u64,
        worlds: &mut dyn GlobalWorlds,
    ) {
        if due.is_empty() {
            return;
        }
        let budget = if queue == Queue::ExclusiveBetween {
            EXCLUSIVE_BETWEEN_BUDGET
        } else {
            EXCLUSIVE_TICK_BUDGET
        };
        let mut lent = false;
        let exclusive_start = hybrid_platform::time::now();
        let mut ran_any = false;
        let mut due = due.into_iter();
        while let Some(task) = due.next() {
            if ran_any && exclusive_start.elapsed() >= budget {
                // Deferred between-tick exclusive tasks move to `Queue::Exclusive` at the
                // current turn so they run at the start of the next tick (instead of stranding
                // in `ExclusiveBetween` where `between_pending` was already cleared).
                let (target_queue, defer_due) = if queue == Queue::ExclusiveBetween {
                    (Queue::Exclusive, self.now(inner, Queue::Exclusive))
                } else {
                    (queue, tick.saturating_add(1))
                };
                self.push_batch(target_queue, defer_due, std::iter::once(task).chain(due));
                break;
            }
            if !lent {
                worlds.lend();
                lent = true;
            }
            let ran = match inner.plugin(task.plugin) {
                Some(plugin) => {
                    let start = hybrid_platform::time::now();
                    let mut ctx = CallCtx::global(worlds, &plugin);
                    let (ran, lock_wait, body) =
                        call_task_timed(&plugin, &task, task.run, &mut ctx);
                    self.log_exclusive(&plugin, start.elapsed(), lock_wait, body);
                    ran
                }
                None => status::NOT_FOUND,
            };
            ran_any = true;
            self.finish(inner, task, queue, tick, ran);
        }
    }

    /// Logs a slow stop-the-world task: a plugin's first at once, its further ones within
    /// [`SLOW_REPORT`] as one line when that ends, so a plugin that stalls the server often
    /// does not flood the console.
    fn log_exclusive(&self, plugin: &Plugin, took: Duration, lock_wait: Duration, body: Duration) {
        if took < SLOW_EXCLUSIVE {
            log::trace!(
                "Plugin {} stopped every world for {} µs (an exclusive task: entry wait {} µs, \
                 task {} µs)",
                plugin.id(),
                took.as_micros(),
                lock_wait.as_micros(),
                body.as_micros()
            );
            return;
        }
        let mut slow = self.slow.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(seen) = slow.get_mut(plugin.id()) {
            seen.count += 1;
            seen.longest = seen.longest.max(took);
            seen.total += took;
            seen.lock_wait += lock_wait;
            seen.body += body;
            return;
        }
        log::debug!(
            "Plugin {} stopped every world for {} ms (an exclusive task: entry wait {} ms, \
             task {} ms); further ones within {} s are counted",
            plugin.id(),
            took.as_millis(),
            lock_wait.as_millis(),
            body.as_millis(),
            SLOW_REPORT.as_secs()
        );
        slow.insert(
            plugin.id().to_owned(),
            SlowTasks {
                since: hybrid_platform::time::now(),
                count: 0,
                longest: Duration::ZERO,
                total: Duration::ZERO,
                lock_wait: Duration::ZERO,
                body: Duration::ZERO,
            },
        );
    }

    /// Logs (debug) the counted slow stop-the-world tasks of every plugin whose [`SLOW_REPORT`] ended
    /// (`all`: also the running ones, when the server stops).
    pub(crate) fn report_slow(&self, all: bool) {
        let mut slow = self.slow.lock().unwrap_or_else(PoisonError::into_inner);
        if slow.is_empty() {
            return;
        }
        slow.retain(|plugin, seen| {
            let ended = all || seen.since.elapsed() >= SLOW_REPORT;
            if ended && seen.count > 0 {
                log::debug!(
                    "Plugin {plugin} stopped every world {} more times in {} s (exclusive \
                     tasks): {} ms in total (entry wait {} ms, task {} ms), the longest {} ms",
                    seen.count,
                    seen.since.elapsed().as_secs(),
                    seen.total.as_millis(),
                    seen.lock_wait.as_millis(),
                    seen.body.as_millis(),
                    seen.longest.as_millis()
                );
            }
            !ended
        });
    }

    pub(crate) fn run_world(&self, inner: &Inner, world: &mut dyn crate::api::World, tick: u64) {
        let handle = world.handle();
        let id = handle.index;
        for mut task in self.take_due(Queue::World(id), tick) {
            if let Some(entity) = task.entity
                && !world.owns(&Subject::Entity(abi::Uuid::from_u128(entity)))
            {
                // The entity is not in this world: a player's task goes on in the player's
                // world, any other is looked for in the other worlds before it ends.
                if task.gone {
                    self.retire(inner, &task, Some(&mut *world));
                    continue;
                }
                let moved = inner.server().and_then(|s| s.player_world(entity));
                let queue = moved
                    .filter(|&w| w != id)
                    .map_or(Queue::Entity, Queue::World);
                task.left = Some(handle);
                self.forward(inner, queue, tick, task);
                continue;
            }
            task.gone = false;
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
        let queue = self.world_queue(world.index);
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
            left: None,
            gone: false,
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

    /// Loads chunk `x`/`z` of `world` for `plugin` (generating it when it never was) and waits
    /// until it is full, from a thread that holds no world and runs no callback, as Paper's
    /// off-main `getChunk` waits for its chunk system while the main thread ticks on. The chunk
    /// is loaded by the world's parallel chunk pipeline, so the world keeps ticking meanwhile
    /// instead of being lent to this thread for the whole load. Returns early when the world
    /// unloads, the plugin is disabled or the request is refused; the caller's own load then
    /// finds the chunk or makes it.
    pub(crate) fn await_chunk(
        &self,
        inner: &Inner,
        plugin: &Plugin,
        world: abi::WorldHandle,
        (x, z): (i32, i32),
    ) {
        let Some(server) = inner.server() else {
            return;
        };
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let done = Arc::new(AtomicBool::new(false));
        self.chunk_waits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, (Arc::clone(&done), hybrid_handover::waker()));
        let request = ChunkRequest {
            world: world.index,
            plugin: plugin.id(),
            x,
            z,
            generate: true,
            token: id,
        };
        if server.request_chunk(request).is_ok() {
            hybrid_handover::owner_wait(hybrid_handover::Wait::ChunkRequest, || {
                let gone = server
                    .current_handle(world.index)
                    .is_none_or(|h| h.generation != world.generation);
                (done.load(Ordering::Acquire) || gone || !plugin.enabled.load(Ordering::Relaxed))
                    .then_some(())
            });
        }
        self.chunk_waits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id);
    }

    /// Runs the tasks of the chunk requests that ended in `world`.
    pub(crate) fn chunk_requests_done(
        &self,
        inner: &Inner,
        world: &mut dyn crate::api::World,
        done: &[ChunkRequestDone],
    ) {
        for d in done {
            let waiting = self
                .chunk_waits
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&d.token);
            if let Some((ended, waker)) = waiting {
                ended.store(true, Ordering::Release);
                waker.wake();
                continue;
            }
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
        removed.extend(self.fixed_queues().into_iter().flat_map(|q| {
            q.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .drain(|t| t.plugin != plugin)
        }));
        removed.extend(self.all_world_queues().into_iter().flat_map(|q| {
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
        removed.extend(self.fixed_queues().into_iter().flat_map(|q| {
            q.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .drain(|_| false)
        }));
        removed.extend(self.all_world_queues().into_iter().flat_map(|q| {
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
    call_task_timed(plugin, task, f, ctx).0
}

/// Calls a task, retaining Hybrid's separate entry-wait and callback timings.
fn call_task_timed(
    plugin: &Plugin,
    task: &Task,
    f: abi::scheduler::TaskFn,
    ctx: &mut CallCtx<'_, '_>,
) -> (Status, Duration, Duration) {
    let start = hybrid_platform::time::now();
    let mut entered = Duration::ZERO;
    let mut body = Duration::ZERO;
    let ran = plugin.call_in(ctx, "a scheduled task", |ctx| {
        entered = start.elapsed();
        let before = hybrid_platform::time::now();
        let result = crate::context::open_call(ctx, |raw| {
            // SAFETY: the plugin's task and user data live until its drop function runs.
            unsafe { f(task.user.0, raw) }
        });
        body = before.elapsed();
        result
    });
    (ran, entered, body)
}

/// A host reference for a background job.
struct HostRef(Arc<Inner>);

/// Runs a background task; a periodic one waits on the global queue for its next run.
fn run_background(inner: &Inner, task: Task) {
    IN_BACKGROUND.set(true);
    let ran = run_with(inner, &task, task.run, None);
    IN_BACKGROUND.set(false);
    let turn = inner.tasks.now(inner, Queue::Global);
    inner.tasks.finish(inner, task, Queue::Global, turn, ran);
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
    } else if IN_BACKGROUND.get() || ctx.thread {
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

#[cfg(test)]
mod tests {
    use super::*;

    extern "C" fn no_task(_: *mut std::ffi::c_void, _: abi::Ctx) -> Status {
        status::OK
    }

    fn spec(kind: u32, delay: u64, period: u64) -> abi::scheduler::TaskSpec {
        abi::scheduler::TaskSpec {
            size: abi::size_of::<abi::scheduler::TaskSpec>(),
            owner: abi::Owner {
                kind,
                world: abi::WorldHandle::NONE,
                pos: abi::BlockPos { x: 0, y: 0, z: 0 },
                entity: abi::Uuid::from_u128(0),
            },
            delay_ticks: delay,
            period_ticks: period,
            run: no_task,
            drop: None,
            user: std::ptr::null_mut(),
            retired: None,
            flags: abi::scheduler::task_flag::BETWEEN_TICKS,
        }
    }

    fn task(id: u64) -> Task {
        Task {
            id,
            plugin: u32::MAX,
            period: 0,
            entity: None,
            left: None,
            gone: false,
            background: false,
            run: no_task,
            retired: None,
            drop: None,
            user: Shared(std::ptr::null_mut()),
        }
    }

    #[derive(Default)]
    struct Lends(u32);

    impl GlobalWorlds for Lends {
        fn lend(&mut self) {
            self.0 += 1;
        }

        fn with_world(
            &mut self,
            _world: u32,
            _f: &mut dyn FnMut(&mut dyn crate::api::World) -> Status,
        ) -> Status {
            status::NOT_FOUND
        }

        fn open_world(
            &mut self,
            _creator: &crate::WorldCreator<'_>,
            _create: bool,
        ) -> Result<u32, Status> {
            Err(status::UNSUPPORTED)
        }

        fn entity_world(&mut self, _entity: u128) -> Option<u32> {
            None
        }
    }

    /// `BETWEEN_TICKS` is only for a task that runs once at once on the global or exclusive
    /// owner, and unknown flags are refused.
    #[test]
    fn tasks_between_ticks_are_checked() {
        let host = crate::PluginHost::empty();
        let inner = &host.inner;
        let between = abi::scheduler::task_flag::BETWEEN_TICKS;
        let queue =
            |s: &abi::scheduler::TaskSpec, flags| Request::new(inner, s, flags).map(|r| r.queue);
        assert_eq!(
            queue(&spec(abi::owner::GLOBAL, 0, 0), between).ok(),
            Some(Queue::GlobalBetween)
        );
        assert_eq!(
            queue(&spec(abi::owner::EXCLUSIVE, 0, 0), between).ok(),
            Some(Queue::ExclusiveBetween)
        );
        assert_eq!(
            queue(&spec(abi::owner::EXCLUSIVE, 0, 0), 0).ok(),
            Some(Queue::Exclusive)
        );
        assert!(queue(&spec(abi::owner::EXCLUSIVE, 1, 0), between).is_err());
        assert!(queue(&spec(abi::owner::GLOBAL, 0, 1), between).is_err());
        assert!(queue(&spec(abi::owner::WORLD, 0, 0), between).is_err());
        assert!(queue(&spec(abi::owner::BACKGROUND, 0, 0), between).is_err());
        assert!(queue(&spec(abi::owner::GLOBAL, 0, 0), 2).is_err());
    }

    /// Tasks between ticks wake the server once for all of them, and a run takes them all,
    /// lending the worlds only when exclusive ones wait.
    #[test]
    fn tasks_between_ticks_wake_once_and_run_together() {
        let host = crate::PluginHost::empty();
        let inner = &host.inner;
        let wakes = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&wakes);
        inner.tasks.set_between_waker(Box::new(move || {
            counted.fetch_add(1, Ordering::Relaxed);
        }));
        let mut worlds = Lends::default();
        inner.tasks.run_between(inner, &mut worlds);
        assert_eq!(worlds.0, 0, "nothing waits: no world is lent");

        inner.tasks.push_between(Queue::ExclusiveBetween, task(1));
        inner.tasks.push_between(Queue::ExclusiveBetween, task(2));
        inner.tasks.push_between(Queue::GlobalBetween, task(3));
        assert_eq!(
            wakes.load(Ordering::Relaxed),
            1,
            "one wake for every waiting task"
        );
        assert!(inner.tasks.between_pending());
        inner.tasks.run_between(inner, &mut worlds);
        assert_eq!(
            worlds.0, 1,
            "the worlds are lent once for the exclusive tasks"
        );
        assert!(!inner.tasks.between_pending());
        for queue in [Queue::GlobalBetween, Queue::ExclusiveBetween] {
            assert!(
                inner.tasks.take_due(queue, u64::MAX).is_empty(),
                "every task ran"
            );
        }

        inner.tasks.push_between(Queue::GlobalBetween, task(4));
        assert_eq!(
            wakes.load(Ordering::Relaxed),
            2,
            "the next task wakes the server again"
        );
        inner.tasks.run_between(inner, &mut worlds);
        assert_eq!(worlds.0, 1, "global tasks alone lend no world");
    }
}
