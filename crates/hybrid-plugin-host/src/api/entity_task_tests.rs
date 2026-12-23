//! Tasks on the owner of an entity that is no player: they run in the world the entity is in when
//! they are due, wherever they were scheduled and wherever it went, and end when it is gone.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;

use hybrid_abi::scheduler::TaskSpec;

use super::*;
use crate::GlobalWorlds;
use crate::scheduler::Request;

/// What a task did: what ran and the world it ran in.
type Did = (&'static str, Option<u32>);

thread_local! {
    static DID: RefCell<Vec<Did>> = const { RefCell::new(Vec::new()) };
}

fn did() -> Vec<Did> {
    DID.take()
}

fn note(what: &'static str) {
    let world = crate::context::callback_world().map(|w| w.index);
    DID.with_borrow_mut(|did| did.push((what, world)));
}

extern "C" fn run(_: *mut c_void, _: abi::Ctx) -> abi::Status {
    note("run");
    status::OK
}

extern "C" fn retired(_: *mut c_void, _: abi::Ctx) -> abi::Status {
    note("retired");
    status::OK
}

extern "C" fn dropped(_: *mut c_void) {
    note("drop");
}

/// Where the entities are: the index of a world, or `None` on the way to one.
type Places = Rc<RefCell<HashMap<u128, Option<u32>>>>;

struct At(WorldHandle, Places);

impl Owned for At {
    fn handle(&self) -> WorldHandle {
        self.0
    }

    fn owns(&self, subject: &Subject) -> bool {
        matches!(*subject, Subject::Entity(uuid)
            if self.1.borrow().get(&uuid.to_u128()) == Some(&Some(self.0.index)))
    }
}

no_functions!(At);

struct Worlds {
    places: Places,
    lends: u32,
}

impl GlobalWorlds for Worlds {
    fn lend(&mut self) {
        self.lends += 1;
    }

    fn with_world(
        &mut self,
        _world: u32,
        _f: &mut dyn FnMut(&mut dyn World) -> abi::Status,
    ) -> abi::Status {
        status::NOT_FOUND
    }

    fn open_world(
        &mut self,
        _creator: &crate::WorldCreator<'_>,
        _create: bool,
    ) -> std::result::Result<u32, abi::Status> {
        Err(status::UNSUPPORTED)
    }

    fn entity_world(&mut self, entity: u128) -> Option<u32> {
        *self.places.borrow().get(&entity)?
    }

    fn travelling(&mut self, entity: u128) -> bool {
        self.places.borrow().get(&entity) == Some(&None)
    }
}

struct Game {
    host: PluginHost,
    plugin: Arc<Plugin>,
    worlds: Worlds,
    tick: u64,
}

impl Game {
    fn new() -> Game {
        let (host, plugin, _) = host_with(Server {
            two_worlds: true,
            ..Server::default()
        });
        let places = Places::default();
        Game {
            host,
            plugin,
            worlds: Worlds { places, lends: 0 },
            tick: 0,
        }
    }

    fn put(&self, entity: u128, at: Option<WorldHandle>) {
        self.worlds
            .places
            .borrow_mut()
            .insert(entity, at.map(|w| w.index));
    }

    /// Schedules a task on the owner of `entity`, outside every callback.
    fn schedule(&self, entity: u128, delay_ticks: u64, period_ticks: u64) -> u64 {
        self.schedule_on(abi::owner::ENTITY, entity, delay_ticks, period_ticks)
    }

    fn schedule_on(&self, kind: u32, entity: u128, delay_ticks: u64, period_ticks: u64) -> u64 {
        let spec = TaskSpec {
            size: abi::size_of::<TaskSpec>(),
            owner: abi::Owner {
                kind,
                world: WorldHandle::NONE,
                pos: BlockPos { x: 0, y: 0, z: 0 },
                entity: abi::Uuid::from_u128(entity),
            },
            delay_ticks,
            period_ticks,
            run,
            drop: Some(dropped),
            user: std::ptr::null_mut(),
            retired: Some(retired),
            flags: 0,
        };
        let inner = &self.host.inner;
        let request = Request::new(inner, &spec, 0).expect("a task of any entity");
        let id = inner.tasks.schedule(inner, &self.plugin, &request);
        id.expect("scheduled")
    }

    /// [`Game::schedule`] from a callback of `world`.
    fn schedule_in(&self, world: WorldHandle, entity: u128, delay: u64, period: u64) -> u64 {
        let mut at = At(world, Rc::clone(&self.worlds.places));
        let mut ctx = CallCtx::new(Some(&mut at), &self.plugin);
        ctx.as_raw();
        self.schedule(entity, delay, period)
    }

    /// A server tick: the global phase, then the worlds; what the tasks did in it.
    fn step(&mut self) -> Vec<Did> {
        self.tick += 1;
        self.host.run_global_tasks(self.tick, &mut self.worlds);
        for world in [WORLD, OTHER] {
            let mut at = At(world, Rc::clone(&self.worlds.places));
            self.host.run_world_tasks(&mut at, self.tick);
        }
        did()
    }
}

#[test]
fn global_delays_go_on_while_the_server_is_paused() {
    let mut game = Game::new();
    game.step();
    game.schedule_on(abi::owner::GLOBAL, 0, 3, 2);
    game.schedule_on(abi::owner::EXCLUSIVE, 0, 3, 0);
    let mut runs = Vec::new();
    for _ in 0..6 {
        game.host.run_paused_tasks(game.tick, &mut game.worlds);
        runs.push(did().iter().filter(|d| d.0 == "run").count());
    }
    assert_eq!(runs, [0, 0, 2, 0, 1, 0]);
    // The game goes on: the period is kept.
    assert_eq!(game.step().len(), 1);
    assert_eq!(game.step().len(), 0);
}

const MOB: u128 = 7;
const HERE: Option<u32> = Some(WORLD.index);
const THERE: Option<u32> = Some(OTHER.index);

#[test]
fn an_entity_task_runs_in_the_world_its_entity_is_in() {
    let mut game = Game::new();
    game.put(MOB, Some(OTHER));
    // From a thread without a world: found between ticks, all waiting tasks together.
    game.schedule(MOB, 0, 0);
    game.schedule(MOB, 0, 0);
    let twice = [
        ("run", THERE),
        ("drop", None),
        ("run", THERE),
        ("drop", None),
    ];
    assert_eq!(game.step(), twice);
    assert_eq!(game.worlds.lends, 1);
    // From a callback of its world: no world is lent.
    game.schedule_in(OTHER, MOB, 0, 0);
    assert_eq!(game.step(), [("run", THERE), ("drop", None)]);
    assert_eq!(game.worlds.lends, 1);
    // From a callback of another world.
    game.schedule_in(WORLD, MOB, 0, 0);
    assert_eq!(game.step(), []);
    assert_eq!(game.step(), [("run", THERE), ("drop", None)]);
}

#[test]
fn an_entity_task_follows_its_entity_to_another_world() {
    let mut game = Game::new();
    game.put(MOB, Some(WORLD));
    let task = game.schedule_in(WORLD, MOB, 0, 1);
    assert_eq!(game.step(), [("run", HERE)]);
    // On its way (its destination's chunks load): the task waits.
    game.put(MOB, None);
    for _ in 0..3 {
        assert_eq!(game.step(), []);
    }
    game.put(MOB, Some(OTHER));
    assert_eq!(game.step(), [("run", THERE)]);
    let lends = game.worlds.lends;
    assert_eq!(game.step(), [("run", THERE)]);
    assert_eq!(game.worlds.lends, lends, "it stays with its new world");
    // A cancelled task ends, also while its entity is on its way.
    game.put(MOB, None);
    assert_eq!(game.step(), []);
    let inner = &game.host.inner;
    inner.tasks.cancel(inner, game.plugin.local, task);
    game.put(MOB, Some(WORLD));
    assert_eq!(game.step(), [("drop", None)]);
    assert_eq!(game.step(), []);
}

#[test]
fn an_entity_task_ends_once_when_its_entity_is_gone() {
    let mut game = Game::new();
    game.put(MOB, Some(WORLD));
    // `retired` runs in the world the entity left, for a periodic task too.
    for period in [0, 1] {
        game.schedule_in(WORLD, MOB, 0, period);
        game.worlds.places.borrow_mut().clear();
        assert_eq!(game.step(), []);
        assert_eq!(game.step(), [("retired", HERE), ("drop", None)]);
        assert_eq!(game.step(), []);
        game.put(MOB, Some(WORLD));
    }
    // Its world was never known: on the global owner.
    game.schedule(9, 0, 0);
    assert_eq!(game.step(), [("retired", None), ("drop", None)]);
    assert_eq!(game.step(), []);
}
