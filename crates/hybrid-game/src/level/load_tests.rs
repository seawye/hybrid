//! Synchronous loads of a level with plugins: the level answers while it waits.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::slots::FlatGenerator;
use hybrid_world::chunks::Executor;

use super::Level;
use super::tests::level_on;
use crate::block::Behaviours;
use crate::hooks::{Event, EventKind, GameHooks, HookWorld};

const TARGET: ChunkPos = ChunkPos::new(21, 0);
const NESTED: ChunkPos = ChunkPos::new(60, 0);

/// Keeps the jobs until the waiting thread runs them, once `hold` is set.
#[derive(Default)]
struct OnHelp {
    hold: AtomicBool,
    waiting: AtomicBool,
    jobs: Mutex<Vec<Box<dyn FnOnce() + Send>>>,
}

impl Executor for OnHelp {
    fn spawn(&self, _: u32, job: Box<dyn FnOnce() + Send>) {
        if self.hold.load(Ordering::Relaxed) {
            self.jobs.lock().expect("jobs").push(job);
        } else {
            job();
        }
    }

    fn blocked(&self, blocked: bool) {
        self.waiting.store(blocked, Ordering::Relaxed);
    }

    fn help(&self) -> bool {
        let job = self.jobs.lock().expect("jobs").pop();
        job.map(|job| job()).is_some()
    }
}

#[derive(Default)]
struct Listener {
    turns: AtomicUsize,
    loads: AtomicUsize,
    turning: AtomicBool,
    panics: AtomicBool,
}

impl GameHooks for Listener {
    fn wants(&self, kind: EventKind) -> bool {
        kind == EventKind::ChunkLoad
    }

    fn event(&self, _: HookWorld<'_>, event: &mut Event) {
        assert!(!self.turning.load(Ordering::Relaxed), "an event in a turn");
        if event.pos == BlockPos::new(TARGET.x, 0, TARGET.z) {
            self.loads.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn while_loading(&self, level: &mut Level, run: &mut dyn FnMut()) {
        self.turning.store(true, Ordering::Relaxed);
        assert!(!level.block(BlockPos::new(0, -61, 0)).is_air());
        level.load_chunk(NESTED);
        assert!(!level.chunks.is_full(NESTED), "a load inside a load");
        run();
        self.turning.store(false, Ordering::Relaxed);
        self.turns.fetch_add(1, Ordering::Relaxed);
        assert!(!self.panics.load(Ordering::Relaxed), "asked to panic");
    }
}

fn level() -> (Level, Arc<OnHelp>, Arc<Listener>) {
    let executor = Arc::new(OnHelp::default());
    let mut level = level_on(
        Behaviours::vanilla(),
        |info| Arc::new(FlatGenerator::classic(info)),
        executor.clone(),
    );
    let listener = Arc::new(Listener::default());
    level.set_hooks(listener.clone());
    executor.hold.store(true, Ordering::Relaxed);
    (level, executor, listener)
}

/// While a load waits, the level is readable, a load inside it is refused, and the chunk's
/// `CHUNK_LOAD` comes once, after the wait.
#[test]
fn a_loading_level_answers_and_refuses_nested_loads() {
    let (mut level, executor, listener) = level();
    level.load_chunk(TARGET);
    assert!(level.chunks.is_full(TARGET));
    assert!(listener.turns.load(Ordering::Relaxed) > 0);
    assert_eq!(listener.loads.load(Ordering::Relaxed), 1);
    assert!(!executor.waiting.load(Ordering::Relaxed));
    level.load_chunk(NESTED);
    assert!(level.chunks.is_full(NESTED), "the next load works again");
}

/// A panic in a turn of the wait leaves the chunk system in place and the executor told.
#[test]
fn a_panic_while_loading_keeps_the_chunk_system() {
    let (mut level, executor, listener) = level();
    listener.panics.store(true, Ordering::Relaxed);
    let load = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| level.load_chunk(TARGET)));
    assert!(load.is_err());
    assert!(!executor.waiting.load(Ordering::Relaxed));
    listener.panics.store(false, Ordering::Relaxed);
    level.load_chunk(TARGET);
    assert!(level.chunks.is_full(TARGET));
}
