//! The thread of a world in parallel mode: ticks on command, runs the world's tasks in between,
//! and keeps a world whose tick panicked until the server stops.

use hybrid_platform::thread::mailbox::{self, Receiver, Sender};
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::thread::JoinHandle;

use super::{Server, ServerMsg, StartError, crash, lent};
use crate::budget::Budget;
use crate::compute::Compute;
use crate::global::Global;
use crate::watchdog::Heartbeat;
use crate::world::{ServerWorld, TickContext, WorldId, WorldTask};

/// What the server sends a world thread.
pub(super) enum WorldMsg {
    Tick {
        tick: u64,
        /// The game time when the tick began ([`TickContext::packet_time`]).
        packet_time: i64,
        runs_normally: bool,
        /// When the tick should end (clock nanoseconds).
        deadline: u64,
    },
    Task(WorldTask),
    /// Lends the world to the server thread for global plugin callbacks and waits until it is
    /// given back ([`lent`]).
    Lend(std::sync::mpsc::Sender<lent::LentWorld>),
    /// Saves the world and ends the thread; without `save` nothing of it is saved.
    Stop {
        save: bool,
    },
}

pub(super) struct WorldThread {
    pub(super) sender: Sender<WorldMsg>,
    /// Ends with an error when the world crashed: it is not saved then.
    pub(super) handle: JoinHandle<()>,
}

pub(super) fn spawn_world_thread(
    mut world: ServerWorld,
    compute: &Compute,
    budget: &Arc<Budget>,
    global: &Arc<Global>,
    server: Sender<ServerMsg>,
    heartbeat: Arc<Heartbeat>,
) -> Result<WorldThread, StartError> {
    let (sender, receiver) = mailbox::channel::<WorldMsg>();
    let wake = sender.clone();
    world.set_chunk_waker(Arc::new(move || {
        let _ = wake.send(WorldMsg::Task(Box::new(ServerWorld::pump_chunks)));
    }));
    // A paused world gets no ticks: a no-op task lets its thread hand back memory.
    let idle = sender.clone();
    budget.add_idle_waker(Box::new(move || {
        let _ = idle.send(WorldMsg::Task(Box::new(|_| {})));
    }));
    let name = format!("World {}", world.dimension());
    let crash_context = format!("Ticking world {}", world.dimension());
    let id = world.id();
    let frame = Arc::clone(world.frame());
    // Boxed and in an `Option`, so a lend can move it to the server thread and back cheaply.
    let mut world = Some(Box::new(world));
    let thread_compute = compute.clone();
    let global = Arc::clone(global);
    let budget = Arc::clone(budget);
    let body = move || {
        let result = panic::catch_unwind(AssertUnwindSafe(|| {
            world_loop(
                &mut world,
                &receiver,
                &server,
                &thread_compute,
                &budget,
                &global,
                &frame,
                &heartbeat,
            );
        }));
        if let Err(payload) = result {
            heartbeat.leave();
            crash::report(
                frame.operator.dir(),
                &global.edge.version,
                &crash_context,
                payload.as_ref(),
            );
            let _ = server.send(ServerMsg::WorldCrashed(id));
            if let Some(world) = world.as_deref_mut() {
                crashed_loop(world, &receiver, &server, &global);
            }
        }
    };
    let handle = compute
        .scheduler()
        .spawn_thread(name, Box::new(body))
        .map_err(|e| StartError::Io(format!("cannot start a world thread: {e}")))?;
    Ok(WorldThread { sender, handle })
}

/// The loop of a world thread: ticks on command and runs the world's tasks in between. Ends
/// when the world does not come back from a lend (the server unloaded it).
#[allow(
    clippy::too_many_arguments,
    reason = "shared state and frame are separate parameters"
)]
fn world_loop(
    slot: &mut Option<Box<ServerWorld>>,
    receiver: &Receiver<WorldMsg>,
    server: &Sender<ServerMsg>,
    compute: &Compute,
    budget: &Budget,
    global: &Global,
    frame: &std::sync::Arc<crate::frame::Frame>,
    heartbeat: &Heartbeat,
) {
    // The thread owns its world outside of holds: its own calls on it are refused instead of
    // waiting for itself, and its synchronous chunk loads decline the generators they wait for.
    let _owned = crate::plugins::own_worlds(global, slot.as_deref().into_iter());
    for msg in receiver {
        heartbeat.enter(&global.ticking.clock);
        let Some(world) = slot.as_deref_mut() else {
            return;
        };
        // The level works with the server's current game data (a reload replaces it).
        world.level_mut().set_game_data(Some(global.world.game()));
        match msg {
            WorldMsg::Tick {
                tick,
                packet_time,
                runs_normally,
                deadline,
            } => {
                let mut outbox = Vec::new();
                let mut ctx = TickContext::new(
                    world.id(),
                    tick,
                    packet_time,
                    runs_normally,
                    deadline,
                    compute,
                    global,
                    frame,
                    &mut outbox,
                );
                world.tick(&mut ctx);
                let _ = server.send(ServerMsg::WorldTicked(world.id(), outbox));
            }
            WorldMsg::Task(task) => task(world),
            WorldMsg::Lend(reply) => {
                if let Some(lent) = slot.take() {
                    *slot = lent::lend(lent, reply, || heartbeat.leave());
                    if slot.is_none() {
                        return;
                    }
                }
            }
            WorldMsg::Stop { save } => {
                if save {
                    world.stop(global, frame);
                } else {
                    world.abandon(global);
                }
                heartbeat.leave();
                return;
            }
        }
        heartbeat.leave();
        budget.release_thread_memory();
    }
}

/// After a panic the world neither ticks nor runs tasks any more, and it is not saved: what a
/// phase had taken out of it (its entities, its players) went with the unwind, so it keeps its
/// last save. The server stops, and the thread ends with an error, so the shutdown can say the
/// world was not saved.
fn crashed_loop(
    world: &mut ServerWorld,
    receiver: &Receiver<WorldMsg>,
    server: &Sender<ServerMsg>,
    global: &Global,
) {
    for msg in receiver {
        match msg {
            // The server may have sent the tick before it saw the crash: it waits for an answer.
            WorldMsg::Tick { .. } => {
                let _ = server.send(ServerMsg::WorldTicked(world.id(), Vec::new()));
            }
            // A dropped reply tells the server the world is not lent.
            WorldMsg::Task(_) | WorldMsg::Lend(_) => {}
            WorldMsg::Stop { .. } => {
                world.abandon(global);
                panic::resume_unwind(Box::new("a crashed world is not saved"));
            }
        }
    }
}

impl Server {
    /// Stops the server after a world's thread told of its crash.
    pub(super) fn world_crashed(&mut self, id: WorldId) {
        log::error!(
            "The thread of world {} crashed; stopping the server",
            self.global.world.dimensions.name(id).unwrap_or("?")
        );
        self.running = false;
        self.crashed.push(id);
    }
}
