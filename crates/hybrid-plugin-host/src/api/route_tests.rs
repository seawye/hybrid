//! The host gate's way H: contexts without a world of their own (the global owner's callbacks
//! without worlds, a thread's context) reach a world through the server's [`Handover`], and a
//! call a step's view cannot make runs once more on the whole world.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use hybrid_abi::{self as abi, BlockPos, WorldHandle, status};
use hybrid_platform::time::Duration;

use hybrid_handover::{Slot, Wait, owner_wait_for, thread_token, waker};

use super::{
    SLOW_READ, Subject, WAITED_READ_LEVEL, on_owner, on_owner_or_queue, read_inventory_on_owner,
    read_on_owner,
};
use crate::api::write_behind::{self, QueuedWrite, WriteBehind, keep::CallArgs};
use crate::api::{self, Caller, Error, Owned, Result, World};
use crate::context::CallCtx;
use crate::lockcheck::CheckedMutex;
use crate::serial_lock::SerialLock;
use crate::{Handover, Plugin, PluginHost, ServerHost, WorldTask, crash, entry, timing};

const WORLD: WorldHandle = WorldHandle {
    index: 1,
    generation: 1,
};
/// Worlds of their own threads ([`Server::slots`]).
const OTHER: WorldHandle = WorldHandle {
    index: 3,
    generation: 1,
};
const THIRD: WorldHandle = WorldHandle {
    index: 4,
    generation: 1,
};

/// A world the handover lends: the view of a step (which cannot make writes that need the
/// world's ports) or the whole world.
struct Lent {
    whole: bool,
}

impl Owned for Lent {
    fn handle(&self) -> WorldHandle {
        WORLD
    }

    fn owns(&self, subject: &Subject) -> bool {
        matches!(*subject, Subject::World(w) | Subject::Block(w, _) if w.index == WORLD.index)
    }

    fn missing_write(&self) -> Error {
        if self.whole {
            Error::unsupported()
        } else {
            Error::wrong_owner()
        }
    }
}

/// The plugin API of a mock world: every function answers as the world does not implement it.
macro_rules! no_functions {
    ($t:ty) => {
        impl api::AdvancementsRead for $t {}
        impl api::AiRead for $t {}
        impl api::AiWrite for $t {}
        impl api::BlocksRead for $t {}
        impl api::BlocksWrite for $t {}
        impl api::BossBarsRead for $t {}
        impl api::BossBarsWrite for $t {}
        impl api::ChunksRead for $t {}
        impl api::ChunksWrite for $t {}
        impl api::CommandsWrite for $t {}
        impl api::EntitiesRead for $t {}
        impl api::EntitiesWrite for $t {}
        impl api::InventoriesRead for $t {}
        impl api::InventoriesWrite for $t {}
        impl api::MenuTargetsRead for $t {}
        impl api::MenuTargetsWrite for $t {}
        impl api::MenuStorageWrite for $t {}
        impl api::LootRead for $t {}
        impl api::PlayersRead for $t {}
        impl api::PlayersWrite for $t {}
        impl api::RaidsRead for $t {}
        impl api::RaidsWrite for $t {}
        impl api::FakePlayersWorld for $t {}
        impl api::RecipesRead for $t {}
        impl api::RecipesWrite for $t {}
        impl api::StructuresRead for $t {}
        impl api::StructuresWrite for $t {}
        impl api::WorldsRead for $t {}
        impl api::WorldsWrite for $t {}
    };
}

no_functions!(Lent);

/// The view of the step another world's owner is in while it waits for a plugin's lock: it
/// keeps that world's writes, and makes no write or read that needs the whole world.
struct Step<'a> {
    handle: WorldHandle,
    behind: &'a WriteBehind,
}

impl Owned for Step<'_> {
    fn handle(&self) -> WorldHandle {
        self.handle
    }

    fn owns(&self, subject: &Subject) -> bool {
        let index = self.handle.index;
        matches!(*subject, Subject::World(w) | Subject::Block(w, _) if w.index == index)
    }

    fn missing_write(&self) -> Error {
        Error::wrong_owner()
    }

    fn write_behind(&self) -> Option<&WriteBehind> {
        Some(self.behind)
    }
}

no_functions!(Step<'_>);

/// What the slots of the server's own worlds lend.
struct Views;

impl hybrid_handover::Lend for Views {
    type World<'a> = dyn World + 'a;
}

/// A server whose owners lend the view of a step first, then the whole world when asked for
/// it; it records each handover as (world index, whole asked).
#[derive(Default)]
struct Server {
    asked: CheckedMutex<Vec<(u32, bool)>>,
    /// How long each handover takes, in microseconds.
    micros: AtomicU64,
    /// Worlds of their own threads, by index; the others are lent by the mock owners.
    slots: Vec<(u32, Slot<Views>)>,
    /// The reads answered from what a world published.
    published: AtomicU64,
    /// The tokens of the chunk requests made ([`ServerHost::request_chunk`]).
    chunk_requests: CheckedMutex<Vec<u64>>,
    /// [`WORLD`] was unloaded: it has no current handle.
    unloaded: AtomicBool,
    /// [`OTHER`] has a current handle too.
    two_worlds: bool,
}

impl Handover for Server {
    fn with_world(
        &self,
        index: u32,
        whole: bool,
        f: &mut dyn FnMut(&mut dyn World, bool),
    ) -> std::result::Result<(), hybrid_handover::Refused> {
        self.asked.lock().expect("asked").push((index, whole));
        if let Some((_, slot)) = self.slots.iter().find(|(i, _)| *i == index) {
            return slot.call(whole, |world, lent_whole| f(world, lent_whole));
        }
        let micros = self.micros.load(Ordering::Relaxed);
        if micros > 0 {
            hybrid_platform::thread::sleep(Duration::from_micros(micros));
        }
        if index != WORLD.index {
            return Err(hybrid_handover::Refused::Closed);
        }
        f(&mut Lent { whole }, whole);
        Ok(())
    }

    fn entity_world(&self, _entity: u128) -> Option<u32> {
        None
    }

    fn worlds(&self, out: &mut dyn FnMut(u32)) {
        out(WORLD.index);
        for (index, _) in &self.slots {
            out(*index);
        }
    }

    fn hold(&self, world: &mut dyn World, f: &mut dyn FnMut()) {
        match self.slots.iter().find(|(i, _)| *i == world.handle().index) {
            Some((_, slot)) => slot.hold(world, false, f),
            None => f(),
        }
    }

    fn open(&self, world: &mut dyn World, f: &mut dyn FnMut()) {
        match self.slots.iter().find(|(i, _)| *i == world.handle().index) {
            Some((_, slot)) => slot.open(world, false, f),
            None => f(),
        }
    }

    fn published(&self, subject: &Subject, visitor: &mut dyn FnMut(&mut dyn World)) {
        if matches!(*subject, Subject::World(w) if w.index == OTHER.index) {
            self.published.fetch_add(1, Ordering::Relaxed);
            visitor(&mut Lent { whole: false });
        }
    }

    fn published_player(&self, subject: &Subject, visitor: &mut dyn FnMut(&mut dyn World)) {
        if is_player_in(subject, OTHER.index) {
            visitor(&mut Published { index: OTHER.index });
        }
    }
}

impl Server {
    /// The slot of `world`, one of [`Server::slots`].
    fn slot(&self, world: WorldHandle) -> &Slot<Views> {
        let found = self.slots.iter().find(|(i, _)| *i == world.index);
        &found.expect("a world of its own thread").1
    }
}

impl ServerHost for Server {
    fn spawn_background(&self, _job: Box<dyn FnOnce() + Send>) {}

    fn shutdown(&self, _reason: &str) {}

    fn run_on_world(&self, _world: u32, _task: WorldTask) -> bool {
        false
    }

    fn plugin_disabled(&self, _plugin: &str) {}

    fn is_operator(&self, _player: u128) -> bool {
        false
    }

    fn player_world(&self, _player: u128) -> Option<u32> {
        None
    }

    fn handover(&self) -> Option<&dyn Handover> {
        Some(self)
    }

    fn request_chunk(
        &self,
        request: crate::ChunkRequest<'_>,
    ) -> std::result::Result<(), abi::Status> {
        self.chunk_requests
            .lock()
            .expect("requests")
            .push(request.token);
        Ok(())
    }
}

impl api::WorldsGlobal for Server {
    fn list(&self, _: &Caller<'_>, out: &mut dyn FnMut(&WorldHandle)) -> Result<()> {
        out(&WORLD);
        Ok(())
    }
}

impl api::WorldHandles for Server {
    fn current_handle(&self, index: u32) -> Option<WorldHandle> {
        if index == OTHER.index && self.two_worlds {
            return Some(OTHER);
        }
        (index == WORLD.index && !self.unloaded.load(Ordering::Relaxed)).then_some(WORLD)
    }
}

impl api::AdvancementsGlobal for Server {}
impl api::BedrockGlobal for Server {}
impl api::BlocksGlobal for Server {}
impl api::BossBarsGlobal for Server {}
impl api::ChunksGlobal for Server {}
impl api::ClientGlobal for Server {}
impl api::CommandsGlobal for Server {}
impl api::DataGlobal for Server {}
impl api::HostingGlobal for Server {}
impl api::InventoriesGlobal for Server {}
impl api::MenuStorageGlobal for Server {}
impl api::ItemsGlobal for Server {}
impl api::MapsGlobal for Server {}
impl api::NetworkGlobal for Server {}
impl api::PlayersGlobal for Server {}
impl api::RecipesGlobal for Server {}
impl api::SchedulerGlobal for Server {}
impl api::ScoreboardGlobal for Server {}
impl api::ServerGlobal for Server {}
impl api::EntitiesGlobal for Server {}
impl api::StructuresGlobal for Server {}
impl api::TrimGlobal for Server {}

/// A host with one plugin (a child entry: nothing to load) and the test server.
fn host() -> (PluginHost, Arc<Plugin>, Arc<Server>) {
    host_with(Server::default())
}

/// [`host`] with `server`.
fn host_with(server: Server) -> (PluginHost, Arc<Plugin>, Arc<Server>) {
    host_locked(server, None)
}

/// [`host_with`] with a serialized plugin when `serialized` is its lock.
fn host_locked(
    server: Server,
    serialized: Option<SerialLock>,
) -> (PluginHost, Arc<Plugin>, Arc<Server>) {
    let host = PluginHost::empty();
    let plugin = plugin_in(&host, serialized);
    let server = Arc::new(server);
    host.set_server(Arc::clone(&server) as Arc<dyn ServerHost>);
    (host, plugin, server)
}

/// Adds a plugin (a child entry: nothing to load) to `host`, serialized when `serialized` is
/// its lock.
pub(crate) fn plugin_in(host: &PluginHost, serialized: Option<SerialLock>) -> Arc<Plugin> {
    plugin_named(host, "gate", serialized)
}

/// [`plugin_in`] with the id `id`, in the next free slot.
pub(crate) fn plugin_named(
    host: &PluginHost,
    id: &'static str,
    serialized: Option<SerialLock>,
) -> Arc<Plugin> {
    let inner = &host.inner;
    let local = u32::try_from(
        inner
            .plugins
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len(),
    )
    .unwrap_or(u32::MAX);
    let plugin = Arc::new(Plugin {
        manifest: crate::loader::Manifest {
            id: id.to_owned(),
            name: id.to_owned(),
            version: "0".to_owned(),
            api: (abi::ABI_MAJOR, abi::ABI_MINOR),
            library: String::new(),
            depends: Vec::new(),
            soft_depends: Vec::new(),
            threading: crate::loader::Threading::Concurrent,
            uses: Vec::new(),
            provides: Vec::new(),
            description: String::new(),
            authors: Vec::new(),
            website: String::new(),
            sleep_safe: false,
        },
        local,
        abi_id: (u32::from(inner.index) << 16) | local,
        data_dir: std::path::PathBuf::new(),
        sha256: String::new(),
        info: entry::Entry::child(0),
        tag: crash::Tag::new(id, "0"),
        serialized,
        enabled: AtomicBool::new(true),
        stopped: CheckedMutex::new("host.stopped", None),
        panics: CheckedMutex::new("host.panics", Vec::new()),
        config: CheckedMutex::new("host.config", None),
        refused: CheckedMutex::new("host.refused", std::collections::HashSet::new()),
        timing: timing::Timing::default(),
        parent: None,
        group: None,
        child_loading: AtomicBool::new(false),
        removed: AtomicBool::new(false),
        writes: AtomicU64::new(0),
        gate: super::Counts::default(),
        keeps_awake: AtomicBool::new(false),
        new_keys: std::sync::atomic::AtomicU32::new(0),
    });
    inner
        .plugins
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(Arc::clone(&plugin));
    plugin
}

/// A write that needs the world's ports: a step's view answers `WRONG_OWNER`.
fn port_write(world: &mut dyn World) -> Result<()> {
    Err(world.missing_write())
}

#[test]
fn contexts_without_a_world_are_served_by_the_handover() {
    let (_host, plugin, server) = host();
    let block = Subject::Block(WORLD, BlockPos { x: 1, y: 2, z: 3 });
    // A callback of the global owner without worlds, and a thread's context (background).
    for mut ctx in [CallCtx::new(None, &plugin), CallCtx::thread(&plugin)] {
        assert!(on_owner(&mut ctx, &block, |_| Ok(())).is_ok());
        assert!(read_on_owner(&mut ctx, &block, |_| Ok(())).is_ok());
    }
    assert_eq!(*server.asked.lock().expect("asked"), [(1, false); 4]);
}

/// The worlds a use of this thread has whole (a global phase), lent as peers.
struct Peers;

impl crate::PlayerWorlds for Peers {
    fn visit(
        &mut self,
        subject: &Subject,
        _write: bool,
        visitor: &mut dyn FnMut(&mut dyn World, bool),
    ) {
        let mut whole = Lent { whole: true };
        if whole.owns(subject) {
            visitor(&mut whole, true);
        }
    }
}

/// An event without a world inside a use that has the other worlds whole (a world's save or
/// unload, a task between ticks) reads and writes them there, without asking their owner.
#[test]
fn contexts_without_a_world_reach_the_worlds_their_use_lends() {
    let (_host, plugin, server) = host();
    let block = Subject::Block(WORLD, BlockPos { x: 1, y: 2, z: 3 });
    crate::with_player_worlds(&mut Peers, || {
        let mut ctx = CallCtx::new(None, &plugin);
        assert!(on_owner(&mut ctx, &block, |_| Ok(())).is_ok());
        assert!(read_on_owner(&mut ctx, &Subject::World(WORLD), |_| Ok(())).is_ok());
    });
    assert!(server.asked.lock().expect("asked").is_empty());
}

/// A call on a world the use lends fires events there: their plugin calls reach the context's
/// own world, which this thread holds meanwhile.
#[test]
fn a_call_on_a_lent_world_holds_the_own_one() {
    let mut server = Server::default();
    server.slots.push((OTHER.index, Slot::new("own")));
    let (_host, plugin, server) = host_with(server);
    let behind = WriteBehind::new(Arc::new(AtomicBool::new(false)));
    let mut step = Step {
        handle: OTHER,
        behind: &behind,
    };
    let slot = server.slot(OTHER);
    let _owned = slot.own();
    let block = Subject::Block(WORLD, BlockPos { x: 1, y: 2, z: 3 });
    crate::with_player_worlds(&mut Peers, || {
        let mut ctx = CallCtx::new(Some(&mut step), &plugin);
        let event = |_: &mut dyn World| Ok(slot.call(false, |w, _| w.handle().index));
        let written = on_owner(&mut ctx, &block, event).expect("the write");
        assert_eq!(written, Ok(OTHER.index));
        let mut read = None;
        let run = read_on_owner(&mut ctx, &block, |w| {
            read = Some(event(w)?);
            Ok(())
        });
        assert!(run.is_ok());
        assert_eq!(read, Some(Ok(OTHER.index)));
    });
    assert!(server.asked.lock().expect("asked").is_empty());
}

#[test]
fn a_call_a_step_cannot_make_runs_once_more_on_the_whole_world() {
    let (_host, plugin, server) = host();
    let world = Subject::World(WORLD);
    let mut ctx = CallCtx::thread(&plugin);
    // On the whole world the write gets its own answer, which is not retried.
    let answer = on_owner(&mut ctx, &world, port_write).map_err(|e| e.code);
    assert_eq!(answer, Err(status::UNSUPPORTED));
    assert_eq!(
        *server.asked.lock().expect("asked"),
        [(1, false), (1, true)]
    );
    // A world that is not loaded is not found, without a retry.
    server.asked.lock().expect("asked").clear();
    let other = Subject::World(WorldHandle {
        index: 2,
        generation: 1,
    });
    let answer = on_owner(&mut ctx, &other, port_write).map_err(|e| e.code);
    assert_eq!(answer, Err(status::NOT_FOUND));
    assert_eq!(*server.asked.lock().expect("asked"), [(2, false)]);
}

/// A call through a thread's context has its plugin as the caller, as a callback's has: the
/// persistent data of a player read by key on a plugin's own thread was refused without it.
#[test]
fn a_call_from_another_thread_knows_its_plugin() {
    let (_host, plugin, _server) = host();
    let key = || api::persistent::key("points").map_err(|e| e.code);
    let mut read = None;
    let raw = crate::context::thread_ctx(&plugin);
    let done = api::with_context(raw, |_| {
        read = Some(key());
        Ok(())
    });
    assert!(done.is_ok());
    assert_eq!(read, Some(Ok(format!("{}:points", plugin.id()))));
    assert_eq!(key(), Err(status::WRONG_PHASE), "only during the call");
}

/// A callback's read that waits long for another world's owner is counted (made as a critical
/// call it could stop the JVM's safepoints); a read through a thread's context is not.
#[test]
fn a_callback_read_that_waits_long_for_another_world_is_counted() {
    let (_host, plugin, server) = host();
    let block = Subject::Block(WORLD, BlockPos { x: 1, y: 2, z: 3 });
    let read = |mut ctx: CallCtx<'_, '_>| read_on_owner(&mut ctx, &block, |_| Ok(())).is_ok();
    // A read the busy test machine made slow is counted by right: only a fast one checks.
    let started = std::time::Instant::now();
    assert!(read(CallCtx::new(None, &plugin)));
    if started.elapsed() < SLOW_READ {
        assert_eq!(plugin.gate.waited_reads.load(Ordering::Relaxed), 0);
    }
    plugin.gate.waited_reads.store(0, Ordering::Relaxed);
    let slow = u64::try_from(SLOW_READ.as_micros() * 2).expect("micros");
    server.micros.store(slow, Ordering::Relaxed);
    assert!(read(CallCtx::thread(&plugin)));
    assert_eq!(plugin.gate.waited_reads.load(Ordering::Relaxed), 0);
    assert!(read(CallCtx::new(None, &plugin)));
    assert_eq!(plugin.gate.waited_reads.load(Ordering::Relaxed), 1);
}

/// A callback's read that waits for another world's owner is an ordinary handover (a few
/// milliseconds while a plugin starts): counted, but no console warning, which Paper does not
/// show either.
#[test]
fn a_callback_read_that_waits_is_no_console_warning() {
    assert_eq!(WAITED_READ_LEVEL, log::Level::Debug);
}

/// The worlds a global context holds: world [`WORLD`], whole, whose reads take
/// `2 * SLOW_READ`.
struct SlowWorlds;

impl crate::GlobalWorlds for SlowWorlds {
    fn lend(&mut self) {}

    fn with_world(
        &mut self,
        world: u32,
        f: &mut dyn FnMut(&mut dyn World) -> abi::Status,
    ) -> abi::Status {
        if world != WORLD.index {
            return status::NOT_FOUND;
        }
        std::thread::sleep(SLOW_READ * 2);
        f(&mut Lent { whole: true })
    }

    fn open_world(
        &mut self,
        _creator: &crate::WorldCreator<'_>,
        _create: bool,
    ) -> std::result::Result<u32, abi::Status> {
        Err(status::UNSUPPORTED)
    }

    fn entity_world(&mut self, _entity: u128) -> Option<u32> {
        None
    }
}

/// Peers that count how often a read asked them.
struct CountedPeers(u32);

impl crate::PlayerWorlds for CountedPeers {
    fn visit(
        &mut self,
        _subject: &Subject,
        _write: bool,
        _visitor: &mut dyn FnMut(&mut dyn World, bool),
    ) {
        self.0 += 1;
    }
}

/// A read of a context that holds every world (a global task) is lent its world at once: it
/// neither asks the peers nor is timed, however long the world takes, since nothing can make
/// it wait (both cost every plugin read from a task otherwise).
#[test]
fn a_lent_read_asks_no_peer_and_reads_no_clock() {
    let (_host, plugin, server) = host();
    let block = Subject::Block(WORLD, BlockPos { x: 1, y: 2, z: 3 });
    let mut peers = CountedPeers(0);
    crate::with_player_worlds(&mut peers, || {
        let mut worlds = SlowWorlds;
        let mut ctx = CallCtx::global(&mut worlds, &plugin);
        assert!(read_on_owner(&mut ctx, &block, |_| Ok(())).is_ok());
    });
    assert_eq!(peers.0, 0);
    assert_eq!(plugin.gate.waited_reads.load(Ordering::Relaxed), 0);
    assert!(server.asked.lock().expect("asked").is_empty());
}

/// A callback that holds the plugin's lock writes into and reads from a world whose owner
/// waits for that lock with the view of its step: the write waits in that world's queue (W),
/// answered at once; a read the view cannot make would need the whole world, which the owner
/// cannot lend before the lock is free, so it is refused and counted instead of hanging.
#[test]
fn a_world_waiting_for_the_lock_queues_writes_and_counts_what_it_cannot_serve() {
    let mut server = Server::default();
    server.slots.push((OTHER.index, Slot::new("other")));
    let (_host, plugin, server) = host_with(server);
    let behind = WriteBehind::new(Arc::new(AtomicBool::new(false)));
    let holder = thread_token();
    let free = AtomicBool::new(false);
    let checks = AtomicU64::new(0);
    let (wakers, waker_of_b) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let owner = scope.spawn(|| {
            let slot = &server.slots[0].1;
            let _owned = slot.own();
            let mut step = Step {
                handle: OTHER,
                behind: &behind,
            };
            let world: &mut dyn World = &mut step;
            slot.hold(world, false, || {
                wakers.send(waker()).expect("send");
                owner_wait_for(Wait::PluginLock, Some(holder), || {
                    checks.fetch_add(1, Ordering::AcqRel);
                    free.load(Ordering::Acquire).then_some(())
                });
            });
        });
        // A failed assertion below still ends the owner's wait, so the test fails instead of
        // hanging in the scope's join.
        let release = Free(&free, waker_of_b.recv().expect("waker"));
        let mut ctx = CallCtx::new(None, &plugin);
        let block = Subject::Block(OTHER, BlockPos { x: 1, y: 2, z: 3 });
        let queued = on_owner_or_queue(&mut ctx, &block, port_write, |_, _| {
            let write: QueuedWrite = Box::new(|_| Ok(()));
            Ok(((), (None, Vec::new(), write)))
        });
        assert!(queued.is_ok());
        assert!(behind.is_pending());
        // The owner leaves the lend of its view and is back in its wait for the lock: a request
        // it saw while still lending would be declined as a wait cycle instead.
        let seen = checks.load(Ordering::Acquire);
        hybrid_handover::end_leases();
        release.1.wake();
        while checks.load(Ordering::Acquire) == seen {
            std::thread::yield_now();
        }
        let read = read_on_owner(&mut ctx, &Subject::World(OTHER), |w| Err(w.missing_write()));
        assert_eq!(read.map_err(|e| e.code), Err(status::WRONG_OWNER));
        assert_eq!(plugin.gate.lock_holder.load(Ordering::Relaxed), 1);
        drop(release);
        owner.join().expect("owner");
    });
}

/// Ends an owner's wait for the lock when dropped.
struct Free<'a>(&'a AtomicBool, hybrid_handover::Waker);

impl Drop for Free<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
        self.1.wake();
    }
}

/// A plugin's call from a generation job (a structure event) reads a world whose owner waits
/// for that job's chunk with the world in use: the owner declines it instead of both waiting
/// for each other, and the read is answered from what the world published (its spawn), without
/// a warning; a read that cannot be answered there is refused and reported.
#[test]
fn a_generator_read_of_a_world_waiting_for_its_chunk_is_answered_from_what_it_published() {
    let mut server = Server::default();
    server.slots.push((OTHER.index, Slot::new("other")));
    let (_host, plugin, server) = host_with(server);
    let loaded = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let (owned, owns) = std::sync::mpsc::channel();
        let (server, loaded) = (&server, &loaded);
        scope.spawn(move || {
            let _owned = server.slots[0].1.own();
            owned.send(()).expect("send");
            owner_wait_for(Wait::ChunkLoad, None, || {
                loaded.load(Ordering::Acquire).then_some(())
            });
        });
        owns.recv().expect("owned");
        let (read, block, player) = hybrid_handover::as_generator(|| {
            let mut ctx = CallCtx::thread(&plugin);
            let read = read_on_owner(&mut ctx, &Subject::World(OTHER), |_| Ok(()));
            let reported = plugin.gate.generator.load(Ordering::Relaxed);
            let block = Subject::Block(OTHER, BlockPos { x: 1, y: 2, z: 3 });
            let block = read_on_owner(&mut ctx, &block, |_| Ok(())).map_err(|e| e.code);
            let player = read_on_owner(&mut ctx, &player_in(OTHER.index), |_| Ok(()));
            (read.map(|()| reported), block, player)
        });
        loaded.store(true, Ordering::Release);
        assert_eq!(
            read.map_err(|e| e.code),
            Ok(0),
            "answered without a warning"
        );
        assert_eq!(block, Err(status::WRONG_OWNER));
        assert!(player.is_ok(), "as its world published it: {player:?}");
    });
    assert_eq!(plugin.gate.generator.load(Ordering::Relaxed), 1);
}

/// A world that waits for a chunk lends generator code a view of its step: blocks are read and
/// written there (the write waits for the next apply point), and a player whose packet loads
/// the chunk, so it is out of the world, is read as its world published it last.
#[test]
fn a_generator_reaches_a_world_that_lends_itself_while_it_loads() {
    let mut server = Server::default();
    server.slots.push((OTHER.index, Slot::new("other")));
    let (_host, plugin, server) = host_with(server);
    let behind = WriteBehind::new(Arc::new(AtomicBool::new(false)));
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let (server, done, behind) = (&server, &done, &behind);
        scope.spawn(move || {
            let slot = server.slot(OTHER);
            let _owned = slot.own();
            let mut step = Step {
                handle: OTHER,
                behind,
            };
            let mut load = hybrid_handover::PollingWait::new(Wait::ChunkLoad);
            while !done.load(Ordering::Acquire) {
                slot.hold_for_generators(&mut step, false, || load.serve());
                std::thread::yield_now();
            }
        });
        hybrid_handover::as_generator(|| {
            let mut ctx = CallCtx::thread(&plugin);
            let block = Subject::Block(OTHER, BlockPos { x: 1, y: 2, z: 3 });
            let read = read_on_owner(&mut ctx, &block, |_| Ok(()));
            assert!(read.is_ok(), "{read:?}");
            let write = on_owner_or_queue(&mut ctx, &block, port_write, queue_nothing);
            assert!(write.is_ok(), "{write:?}");
            let player = read_on_owner(&mut ctx, &player_in(OTHER.index), |_| Ok(()));
            assert!(player.is_ok(), "{player:?}");
        });
        hybrid_handover::end_leases();
        done.store(true, Ordering::Release);
    });
    assert!(behind.is_pending());
    assert_eq!(plugin.gate.generator.load(Ordering::Relaxed), 0);
}

/// A callback that wrote into a world (through a handover) reads it again while the owner
/// waits for this plugin's lock: what the world publishes is updated by the writes themselves
/// (its spawn), so it still answers the read, without a warning.
#[test]
fn a_read_after_a_write_into_a_world_waiting_for_the_lock_is_answered_from_what_it_published() {
    let mut server = Server::default();
    server.slots.push((OTHER.index, Slot::new("other")));
    let (_host, plugin, server) = host_with(server);
    let holder = thread_token();
    let free = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let (owned, owns) = std::sync::mpsc::channel();
        let (server, free) = (&server, &free);
        scope.spawn(move || {
            let _owned = server.slots[0].1.own();
            owned.send(()).expect("send");
            owner_wait_for(Wait::PluginLock, Some(holder), || {
                free.load(Ordering::Acquire).then_some(())
            });
        });
        owns.recv().expect("owned");
        let mut ctx = CallCtx::new(None, &plugin);
        ctx.hand_into(OTHER.index);
        let read = read_on_owner(&mut ctx, &Subject::World(OTHER), |_| Ok(()));
        free.store(true, Ordering::Release);
        assert!(read.is_ok(), "{read:?}");
    });
    assert_eq!(server.published.load(Ordering::Relaxed), 1);
    assert_eq!(plugin.gate.lock_holder.load(Ordering::Relaxed), 0);
}

/// A write that waits in a world's queue and changes nothing when it applies.
#[allow(
    clippy::unnecessary_wraps,
    reason = "the shape of the function that queues a write"
)]
fn queue_nothing(_: &CallArgs, _: &dyn World) -> Result<((), write_behind::Queued)> {
    let write: QueuedWrite = Box::new(|_| Ok(()));
    Ok(((), (None, Vec::new(), write)))
}

/// Two worlds of their own threads fire events in turn at a serialized plugin whose handlers
/// write into and read from the other world (the listener probe of the behaviour comparison):
/// whichever world holds the plugin's lock, the other one waits for it holding the view of its
/// step and serves it, so every write waits in that world's queue, every read is answered, no
/// call is refused and nothing hangs.
#[test]
fn two_worlds_firing_in_turn_at_a_serialized_plugin_reach_each_other() {
    const ROUNDS: usize = if cfg!(miri) { 4 } else { 64 };
    let mut server = Server::default();
    for world in [OTHER, THIRD] {
        server.slots.push((world.index, Slot::new("world")));
    }
    let (_host, plugin, server) = host_with(server);
    let lock = SerialLock::default();
    let done = [AtomicBool::new(false), AtomicBool::new(false)];
    let behinds = [OTHER, THIRD].map(|_| WriteBehind::new(Arc::new(AtomicBool::new(false))));
    std::thread::scope(|scope| {
        for (me, (own, other)) in [(OTHER, THIRD), (THIRD, OTHER)].into_iter().enumerate() {
            let (server, plugin, lock, done, behind) =
                (&server, &plugin, &lock, &done, &behinds[me]);
            scope.spawn(move || {
                let slot = server.slot(own);
                let _owned = slot.own();
                let block = Subject::Block(other, BlockPos { x: 1, y: 2, z: 3 });
                for _ in 0..ROUNDS {
                    let mut step = Step {
                        handle: own,
                        behind,
                    };
                    let mut ctx = CallCtx::new(Some(&mut step), plugin);
                    #[allow(clippy::mut_mut, reason = "the lock holds the context it gets")]
                    let guard = lock.lock(&mut &mut ctx);
                    assert!(guard.is_some());
                    let write = on_owner_or_queue(&mut ctx, &block, port_write, queue_nothing);
                    assert!(write.is_ok());
                    let read = read_on_owner(&mut ctx, &Subject::World(other), |_| Ok(()));
                    assert!(read.is_ok());
                    drop(guard);
                }
                done[me].store(true, Ordering::Release);
                // The world ticks on: its safe points serve the other one until it is done.
                let mut step = Step {
                    handle: own,
                    behind,
                };
                while !done[1 - me].load(Ordering::Acquire) {
                    slot.serve(&mut step, false);
                    std::thread::yield_now();
                }
            });
        }
    });
    assert!(behinds.iter().all(WriteBehind::is_pending));
    assert_eq!(plugin.gate.lock_holder.load(Ordering::Relaxed), 0);
}

/// The generation in the handle of a [`Turn`] world lent whole, and of a [`Published`] player:
/// how the calls of the turn, ring and chain tests tell what answered them.
const WHOLE: u32 = 2;
const PUBLISHED: u32 = 3;

/// The player that world `index` holds in the turn, ring and chain tests.
fn player_in(index: u32) -> Subject {
    Subject::Entity(abi::Uuid::from_u128(0x5000 + u128::from(index)))
}

/// Whether `subject` is the player that world `index` holds.
fn is_player_in(subject: &Subject, index: u32) -> bool {
    matches!(*subject, Subject::Entity(uuid) if uuid.to_u128() == 0x5000 + u128::from(index))
}

/// A world of its own thread in the turn, ring and chain tests, as the view of its step or
/// whole: it holds its blocks and one player ([`player_in`]) and has the players of the other
/// worlds as they ended their last tick ([`Published`]).
struct Turn<'a> {
    handle: WorldHandle,
    whole: bool,
    behind: &'a WriteBehind,
}

impl<'a> Turn<'a> {
    fn step(handle: WorldHandle, behind: &'a WriteBehind) -> Self {
        Turn {
            handle,
            whole: false,
            behind,
        }
    }
}

impl Owned for Turn<'_> {
    fn handle(&self) -> WorldHandle {
        WorldHandle {
            index: self.handle.index,
            generation: if self.whole {
                WHOLE
            } else {
                self.handle.generation
            },
        }
    }

    fn owns(&self, subject: &Subject) -> bool {
        let index = self.handle.index;
        match *subject {
            Subject::World(w) | Subject::Block(w, _) => w.index == index,
            Subject::Entity(_) => is_player_in(subject, index),
            Subject::Any => false,
        }
    }

    fn missing_write(&self) -> Error {
        if self.whole {
            Error::unsupported()
        } else {
            Error::wrong_owner()
        }
    }

    fn write_behind(&self) -> Option<&WriteBehind> {
        (!self.whole).then_some(self.behind)
    }

    fn last_tick(&self, subject: &Subject, visitor: &mut dyn FnMut(&mut dyn World)) {
        for index in [OTHER.index, THIRD.index, FOURTH.index] {
            if index != self.handle.index && is_player_in(subject, index) {
                visitor(&mut Published { index });
            }
        }
    }
}

no_functions!(Turn<'_>);

/// A player of another world as its world ended its last tick ([`Turn::last_tick`]).
struct Published {
    index: u32,
}

impl Owned for Published {
    fn handle(&self) -> WorldHandle {
        WorldHandle {
            index: self.index,
            generation: PUBLISHED,
        }
    }

    fn owns(&self, subject: &Subject) -> bool {
        is_player_in(subject, self.index)
    }

    fn missing_write(&self) -> Error {
        Error::wrong_owner()
    }
}

no_functions!(Published);

/// The view of the world a player travels to before it lands there: its entities do not have
/// the player, the landing lends only its inventory (a portal's teleport event).
struct Landing;

impl Owned for Landing {
    fn handle(&self) -> WorldHandle {
        WORLD
    }

    fn owns(&self, subject: &Subject) -> bool {
        is_player_in(subject, OTHER.index)
    }

    fn owns_inventory_only(&self, subject: &Subject) -> bool {
        is_player_in(subject, OTHER.index)
    }

    fn last_tick(&self, subject: &Subject, visitor: &mut dyn FnMut(&mut dyn World)) {
        if is_player_in(subject, OTHER.index) {
            visitor(&mut Travelling);
        }
    }
}

no_functions!(Landing);

/// A player between worlds as the world it left published it last.
struct Travelling;

impl Owned for Travelling {
    fn handle(&self) -> WorldHandle {
        WorldHandle {
            index: OTHER.index,
            generation: PUBLISHED,
        }
    }

    fn owns(&self, subject: &Subject) -> bool {
        is_player_in(subject, OTHER.index)
    }

    fn between_worlds(&self) -> bool {
        true
    }
}

no_functions!(Travelling);

/// A player between worlds (in a portal's `PlayerTeleportEvent`, and the `InventoryCloseEvent`
/// of its arrival): its inventory reads answer from the landing that lends it, its other reads
/// from what its world published last, never `NOT_FOUND` from a view without it; also after
/// the callback wrote into the world it left, which no longer has it.
#[test]
fn a_player_between_worlds_reads_its_inventory_from_the_landing_and_the_rest_from_its_last_tick() {
    let (_host, plugin, server) = host();
    let mut landing = Landing;
    let mut ctx = CallCtx::new(Some(&mut landing), &plugin);
    ctx.hand_into(OTHER.index);
    let player = player_in(OTHER.index);
    let location = read_on_owner(&mut ctx, &player, |w| {
        assert_eq!(w.handle().generation, PUBLISHED, "from its last tick");
        Ok(())
    });
    assert!(location.is_ok(), "{location:?}");
    let inventory = read_inventory_on_owner(&mut ctx, &player, |w| {
        assert_eq!(w.handle().index, WORLD.index, "from the landing");
        assert_ne!(w.handle().generation, PUBLISHED, "from the landing");
        Ok(())
    });
    assert!(inventory.is_ok(), "{inventory:?}");
    assert!(server.asked.lock().expect("asked").is_empty());
}

/// A permission check on the thread of a player's own world while that thread uses the world
/// in a way it cannot lend (it sends the player's command tree): its reads of the player are
/// answered from what the world published last, without a warning; what that cannot answer
/// is refused and reported as before.
#[test]
fn a_read_of_the_own_world_it_cannot_lend_is_answered_from_what_it_published() {
    let mut server = Server::default();
    server.slots.push((OTHER.index, Slot::new("other")));
    let (_host, plugin, server) = host_with(server);
    let _owned = server.slot(OTHER).own();
    let mut ctx = CallCtx::thread(&plugin);
    let read = read_on_owner(&mut ctx, &player_in(OTHER.index), |w| {
        assert_eq!(w.handle().generation, PUBLISHED, "from its last tick");
        Ok(())
    });
    assert!(read.is_ok(), "{read:?}");
    assert_eq!(plugin.gate.reentrant.load(Ordering::Relaxed), 0);
    let block = Subject::Block(OTHER, BlockPos { x: 1, y: 2, z: 3 });
    let read = read_on_owner(&mut ctx, &block, |_| Ok(())).map_err(|e| e.code);
    assert_eq!(read, Err(status::WRONG_OWNER));
    assert_eq!(plugin.gate.reentrant.load(Ordering::Relaxed), 1);
}

/// The third world of its own thread, for the ring.
const FOURTH: WorldHandle = WorldHandle {
    index: 5,
    generation: 1,
};

/// A write that needs the world's ports: made on the whole world, queued from a step's view.
fn ports(world: &mut dyn World) -> Result<()> {
    if world.handle().generation == WHOLE {
        Ok(())
    } else {
        Err(world.missing_write())
    }
}

/// A read a step's view does not have (a value its view of the world does not reach): the
/// whole world and a player's last tick answer it.
fn not_on_a_step(world: &mut dyn World) -> Result<()> {
    if world.handle().generation == 1 {
        Err(Error::unsupported())
    } else {
        Ok(())
    }
}

/// One callback of a world in the turn, ring and chain tests: it reads the player of `prev`
/// (from its last tick), writes into `next`, then reads a block and the player of `next`
/// (whose owner it wrote to, so the read goes there and needs more than a step's view). Every
/// call is answered.
fn callback(ctx: &mut CallCtx<'_, '_>, next: WorldHandle, prev: WorldHandle) {
    let read = read_on_owner(ctx, &player_in(prev.index), |w| {
        assert_eq!(w.handle().generation, PUBLISHED, "from its last tick");
        Ok(())
    });
    assert!(read.is_ok(), "player read in {prev:?}: {read:?}");
    let block = Subject::Block(next, BlockPos { x: 1, y: 2, z: 3 });
    let write = on_owner_or_queue(ctx, &block, ports, queue_nothing);
    assert!(write.is_ok(), "write into {next:?}: {write:?}");
    let read = read_on_owner(ctx, &Subject::World(next), |_| Ok(()));
    assert!(read.is_ok(), "world read of {next:?}: {read:?}");
    let read = read_on_owner(ctx, &player_in(next.index), not_on_a_step);
    assert!(read.is_ok(), "player read in {next:?}: {read:?}");
}

/// Marks a world of [`worlds_in_turn`] done when its thread ends, also by a failed assertion,
/// so the other worlds stop serving it.
struct Done<'a>(&'a AtomicBool);

impl Drop for Done<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// What a world of [`worlds_in_turn`] runs: its slot, its queue, the next world and the
/// previous one.
type Turns<'a> = dyn Fn(&Slot<Views>, &WriteBehind, WorldHandle, WorldHandle) + Sync + 'a;

/// Worlds of their own threads, each running `rounds` of its callbacks with `run` (its world's
/// slot, its own world, the next and the previous one), then ticking on: its safe points lend
/// the view of a step and the whole world until every other world is done.
fn worlds_in_turn(server: &Server, worlds: &[WorldHandle], run: &Turns<'_>) {
    let done: Vec<AtomicBool> = worlds.iter().map(|_| AtomicBool::new(false)).collect();
    let behinds: Vec<WriteBehind> = worlds
        .iter()
        .map(|_| WriteBehind::new(Arc::new(AtomicBool::new(false))))
        .collect();
    let n = worlds.len();
    std::thread::scope(|scope| {
        for me in 0..n {
            let (done, behind) = (&done, &behinds[me]);
            let (own, next, prev) = (worlds[me], worlds[(me + 1) % n], worlds[(me + n - 1) % n]);
            scope.spawn(move || {
                let slot = server.slot(own);
                let _owned = slot.own();
                {
                    let _done = Done(&done[me]);
                    run(slot, behind, next, prev);
                }
                while !done.iter().all(|d| d.load(Ordering::Acquire)) {
                    slot.serve(&mut Turn::step(own, behind), false);
                    let mut whole = Turn {
                        whole: true,
                        ..Turn::step(own, behind)
                    };
                    slot.serve(&mut whole, true);
                    std::thread::yield_now();
                }
            });
        }
    });
}

/// A server with the worlds `worlds` on threads of their own.
fn server_of(worlds: &[WorldHandle]) -> (PluginHost, Arc<Plugin>, Arc<Server>) {
    let mut server = Server::default();
    for world in worlds {
        server.slots.push((world.index, Slot::new("world")));
    }
    host_with(server)
}

/// The listener probe of the behaviour comparison with reads the other world's view does not
/// have: worlds fire events in turn at a serialized plugin whose handlers write into the next
/// world and read from it what only its whole world or a player's last tick answers. The
/// other world waits for the plugin's lock with the view of its step, which cannot lend the
/// whole world: the read falls back to the player's last tick, so no read fails and nothing
/// hangs.
#[test]
fn worlds_in_turn_at_a_serialized_plugin_answer_reads_their_views_lack() {
    const ROUNDS: usize = if cfg!(miri) { 4 } else { 64 };
    for worlds in [&[OTHER, THIRD][..], &[OTHER, THIRD, FOURTH]] {
        let (_host, plugin, server) = server_of(worlds);
        let lock = SerialLock::default();
        worlds_in_turn(&server, worlds, &|slot, behind, next, prev| {
            let own = slot_world(&server, slot);
            for _ in 0..ROUNDS {
                let mut step = Turn::step(own, behind);
                let mut ctx = CallCtx::new(Some(&mut step), &plugin);
                #[allow(clippy::mut_mut, reason = "the lock holds the context it gets")]
                let guard = lock.lock(&mut &mut ctx);
                assert!(guard.is_some());
                callback(&mut ctx, next, prev);
                drop(guard);
            }
        });
    }
}

/// The handle of the world whose slot `slot` is.
fn slot_world(server: &Server, slot: &Slot<Views>) -> WorldHandle {
    let (index, _) = server
        .slots
        .iter()
        .find(|(_, s)| std::ptr::eq(s, slot))
        .expect("a slot of the server");
    WorldHandle {
        index: *index,
        generation: 1,
    }
}

/// A ring of worlds whose callbacks of a concurrent plugin each wait for the next world while
/// the previous one waits for theirs (A → B → C → A): every waiting world lends the view of its
/// step to the one that waits for it, so the ring answers every call and nothing hangs.
#[test]
fn a_ring_of_worlds_waiting_for_each_other_answers_every_call() {
    const ROUNDS: usize = if cfg!(miri) { 4 } else { 64 };
    let worlds = [OTHER, THIRD, FOURTH];
    let (_host, plugin, server) = server_of(&worlds);
    worlds_in_turn(&server, &worlds, &|slot, behind, next, prev| {
        let own = slot_world(&server, slot);
        for _ in 0..ROUNDS {
            let mut step = Turn::step(own, behind);
            let mut ctx = CallCtx::new(Some(&mut step), &plugin);
            callback(&mut ctx, next, prev);
        }
    });
    assert_eq!(plugin.gate.lock_holder.load(Ordering::Relaxed), 0);
}

/// A chain of waits: a thread of the plugin holds its serialized lock and reads players it
/// finds only by asking the worlds, while every world waits for that lock with the view of its
/// step. The entity's world is found and the read made through those views, in the same
/// handover; nothing is refused.
#[test]
fn a_lock_holder_finds_entities_through_the_views_of_worlds_waiting_for_it() {
    let worlds = [OTHER, THIRD, FOURTH];
    let (_host, plugin, server) = server_of(&worlds);
    let lock = SerialLock::default();
    let behinds = worlds.map(|_| WriteBehind::new(Arc::new(AtomicBool::new(false))));
    let mut thread = CallCtx::thread(&plugin);
    #[allow(clippy::mut_mut, reason = "the lock holds the context it gets")]
    let guard = lock.lock(&mut &mut thread);
    assert!(guard.is_some());
    let waiting = AtomicU64::new(0);
    std::thread::scope(|scope| {
        for (world, behind) in worlds.iter().zip(&behinds) {
            let (server, plugin, lock, waiting) = (&server, &plugin, &lock, &waiting);
            scope.spawn(move || {
                let _owned = server.slot(*world).own();
                let mut step = Turn::step(*world, behind);
                let mut ctx = CallCtx::new(Some(&mut step), plugin);
                waiting.fetch_add(1, Ordering::Release);
                #[allow(clippy::mut_mut, reason = "the lock holds the context it gets")]
                let guard = lock.lock(&mut &mut ctx);
                assert!(guard.is_some());
            });
        }
        while waiting.load(Ordering::Acquire) < 3 {
            std::thread::yield_now();
        }
        for world in worlds.iter().rev() {
            let mut ctx = CallCtx::thread(&plugin);
            let read = read_on_owner(&mut ctx, &player_in(world.index), |w| {
                assert_eq!(w.handle().index, world.index);
                Ok(())
            });
            assert!(read.is_ok(), "player read in {world:?}: {read:?}");
        }
        drop(guard);
    });
    assert_eq!(plugin.gate.lock_holder.load(Ordering::Relaxed), 0);
}

/// A read only the whole world answers.
fn whole_only(world: &mut dyn World) -> Result<()> {
    if world.handle().generation == WHOLE {
        Ok(())
    } else {
        Err(Error::unsupported())
    }
}

/// A handler of a serialized plugin holds its lock and reads what only the whole world of
/// another world answers, while that world's owner waits for the lock with no view it can
/// lend: the waiting owner hands its handler to the lock's holder, which runs it nested in
/// its own handler (as Paper nests events in a call); then the owner lends its whole world.
/// Nothing is declined.
#[test]
fn a_world_waiting_for_the_plugin_lock_hands_its_handler_to_the_holder() {
    let mut server = Server::default();
    server.slots.push((OTHER.index, Slot::new("other")));
    let (_host, plugin, server) = host_locked(server, Some(SerialLock::default()));
    let behind = WriteBehind::new(Arc::new(AtomicBool::new(false)));
    let (holding, ran_on, done) = (
        AtomicBool::new(false),
        AtomicU64::new(0),
        AtomicBool::new(false),
    );
    std::thread::scope(|scope| {
        let (server, plugin, behind) = (&server, &plugin, &behind);
        let (holding, ran_on, done) = (&holding, &ran_on, &done);
        scope.spawn(move || {
            let slot = server.slot(OTHER);
            let owned = slot.own();
            while !holding.load(Ordering::Acquire) {
                std::thread::yield_now();
            }
            let mut step = Turn::step(OTHER, behind);
            let mut ctx = CallCtx::new(Some(&mut step), plugin);
            let result = plugin.call_in(&mut ctx, "a handler", |_| {
                ran_on.store(thread_token().get(), Ordering::Release);
                status::OK
            });
            assert_eq!(result, status::OK);
            drop(owned);
            while !done.load(Ordering::Acquire) {
                let mut whole = Turn {
                    whole: true,
                    ..Turn::step(OTHER, behind)
                };
                slot.serve(&mut whole, true);
                std::thread::yield_now();
            }
        });
        let mut ctx = CallCtx::thread(plugin);
        let result = plugin.call_in(&mut ctx, "a handler", |ctx| {
            holding.store(true, Ordering::Release);
            let read = read_on_owner(ctx, &Subject::World(OTHER), whole_only);
            assert!(read.is_ok(), "{read:?}");
            status::OK
        });
        hybrid_handover::end_leases();
        done.store(true, Ordering::Release);
        assert_eq!(result, status::OK);
    });
    assert_eq!(ran_on.load(Ordering::Acquire), thread_token().get());
    assert_eq!(plugin.gate.lock_holder.load(Ordering::Relaxed), 0);
}

/// A plugin's own thread loads a chunk that was never generated: it waits for the chunk request
/// without the world, which ticks on and is never lent meanwhile, until the world reports the
/// chunk loaded.
#[test]
fn a_plugin_thread_waits_for_its_chunk_while_the_world_ticks_on() {
    let (host, plugin, server) = host();
    let ticks = AtomicU64::new(0);
    let loaded = AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut asked_at = None;
            while !loaded.load(Ordering::Acquire) {
                let tick = ticks.fetch_add(1, Ordering::Relaxed);
                let token = server
                    .chunk_requests
                    .lock()
                    .expect("requests")
                    .first()
                    .copied();
                if let Some(token) = token {
                    // The chunk generates over a few ticks, then the world reports it.
                    if tick >= *asked_at.get_or_insert(tick) + 5 {
                        loaded.store(true, Ordering::Release);
                        let done = [crate::ChunkRequestDone { token }];
                        host.chunk_requests_done(&mut Lent { whole: true }, &done);
                    }
                }
                hybrid_platform::thread::sleep(Duration::from_millis(1));
            }
        });
        let before = ticks.load(Ordering::Relaxed);
        crate::api::chunks::await_off_owner(crate::context::thread_ctx(&plugin), WORLD, 5, 7);
        assert!(
            loaded.load(Ordering::Acquire),
            "the wait ended before the chunk loaded"
        );
        assert!(
            ticks.load(Ordering::Relaxed) >= before + 5,
            "the world stood"
        );
    });
    assert_eq!(server.chunk_requests.lock().expect("requests").len(), 1);
    assert!(
        server.asked.lock().expect("asked").is_empty(),
        "the world was lent"
    );
}

/// The world unloads while a plugin's thread waits for its chunk: the wait ends, and the
/// request's late end finds no waiter.
#[test]
fn a_chunk_wait_ends_when_its_world_unloads() {
    let (host, plugin, server) = host();
    std::thread::scope(|s| {
        s.spawn(|| {
            while server.chunk_requests.lock().expect("requests").is_empty() {
                hybrid_platform::thread::sleep(Duration::from_millis(1));
            }
            server.unloaded.store(true, Ordering::Relaxed);
        });
        crate::api::chunks::await_off_owner(crate::context::thread_ctx(&plugin), WORLD, 5, 7);
    });
    let token = server.chunk_requests.lock().expect("requests")[0];
    host.chunk_requests_done(
        &mut Lent { whole: true },
        &[crate::ChunkRequestDone { token }],
    );
    assert!(server.asked.lock().expect("asked").is_empty());
}

/// A read a world answers from what it publishes (a biome search on its generator) is made
/// there without asking the owner; one it does not answer there goes to the owner.
#[test]
fn a_read_answered_by_what_the_world_publishes_asks_no_owner() {
    let (_host, plugin, server) = host();
    let world = Subject::World(OTHER);
    let mut ctx = CallCtx::thread(&plugin);
    assert!(super::read_published_first(&mut ctx, &world, |_| Ok(())).is_ok());
    assert_eq!(server.published.load(Ordering::Relaxed), 1);
    assert!(server.asked.lock().expect("asked").is_empty());
    let _ = super::read_published_first(&mut ctx, &world, |w| Err(w.missing_write()));
    assert_eq!(*server.asked.lock().expect("asked"), [(OTHER.index, false)]);
}

/// Runs `callback` as a command of world [`OTHER`] (its own thread's) whose plugin code waits
/// for its own thread to end, as a Java plugin's `awaitTermination` does: the thread reads a
/// player of that world. `nested`: the command runs inside a host call (no safe point). Whether
/// the thread's read ended within `limit`.
fn command_waiting_for_its_thread(nested: bool, limit: std::time::Duration) -> bool {
    let mut server = Server::default();
    server.slots.push((OTHER.index, Slot::new("other")));
    let (_host, plugin, server) = host_with(server);
    let behind = WriteBehind::new(Arc::new(AtomicBool::new(false)));
    let mut world = Turn {
        handle: OTHER,
        whole: true,
        behind: &behind,
    };
    let done = Arc::new(AtomicBool::new(false));
    let reader = {
        let (plugin, done) = (Arc::clone(&plugin), Arc::clone(&done));
        move || {
            let mut ctx = CallCtx::thread(&plugin);
            let read = read_on_owner(&mut ctx, &player_in(OTHER.index), |_| Ok(()));
            done.store(true, Ordering::Release);
            read
        }
    };
    std::thread::scope(|scope| {
        let mut thread = None;
        let mut ended = false;
        {
            let _inside = nested.then(|| crate::context::Calling::new(plugin.abi_id, 0));
            let mut ctx = CallCtx::new(Some(&mut world), &plugin);
            crate::context::open_call(&mut ctx, |_| {
                thread = Some(scope.spawn(reader));
                let start = std::time::Instant::now();
                while !done.load(Ordering::Acquire) && start.elapsed() < limit {
                    std::thread::yield_now();
                }
                ended = done.load(Ordering::Acquire);
                status::OK
            });
        }
        // Then the world's owner reaches its next safe point.
        while !done.load(Ordering::Acquire) {
            server.slot(OTHER).serve(&mut world, true);
            std::thread::yield_now();
        }
        let read = thread.map(|t| t.join().expect("reader"));
        assert!(matches!(read, Some(Ok(()))), "{read:?}");
        ended
    })
}

/// A command whose plugin code waits for its own thread, which reads a player of the
/// command's world (TAB's `/tab reload` shutting down its threads): the thread takes the open
/// world and ends, so the command goes on, as on Paper.
#[test]
fn a_command_waiting_for_its_plugin_thread_lends_its_world_to_it() {
    assert!(command_waiting_for_its_thread(
        false,
        std::time::Duration::from_secs(20)
    ));
}

/// A callback inside a host call (an event the call fires) is no safe point of its world:
/// nobody takes the world while its plugin code runs; the owner serves the read after it.
#[test]
fn a_callback_inside_a_host_call_does_not_open_its_world() {
    assert!(!command_waiting_for_its_thread(
        true,
        std::time::Duration::from_millis(200)
    ));
}

/// A refused call's warning waits for the host function it was made in and is logged with
/// its name when that ends (the log guard's key names the call).
#[test]
fn a_refusal_is_reported_when_its_host_function_ends() {
    use crate::api::generate::{LAST_ERROR, report_refusal, run};
    report_refusal("plugin p: a call was refused".to_owned());
    assert!(LAST_ERROR.with_borrow(|last| last.2.is_some()));
    let code = run("worlds.chunk_state", || {
        Err(crate::api::Error::code(status::WRONG_OWNER))
    });
    assert_eq!(code, status::WRONG_OWNER);
    assert!(LAST_ERROR.with_borrow(|last| last.2.is_none()));
}

#[path = "entity_task_tests.rs"]
mod entity_tasks;
