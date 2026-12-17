//! Guard of the batched `BLOCK_PHYSICS` events of a multi-neighbour update
//! ([`crate::hooks::GameHooks::physics_batch`]): with a batch-taking plugin, one block change
//! fires the same events in the same order, with the same cancel effects, and leaves the same
//! world as with single events.

#![allow(clippy::unwrap_used, reason = "a test: a failed step fails it")]

use hybrid_data::block::property::LIT;
use std::sync::{Arc, Mutex};

use hybrid_base::BlockPos;
use hybrid_data::block::{BlockId, BlockState, ids};

use super::neighbors::UPDATE_ORDER;
use super::tests::flat_level;
use super::update;
use crate::hooks::{Event, GameHooks, HookWorld, PhysicsEntry};

/// Physics events as seen: position, state, source block.
type Seen = Vec<(BlockPos, BlockState, BlockState)>;

/// A case: its name, the neighbour blocks by [`UPDATE_ORDER`] index, the cancelled neighbours.
type Case<'a> = (&'a str, &'a [(usize, BlockId)], &'a [usize]);

/// Records every physics event (position, state, source block) and cancels those at
/// `cancel`; takes batches when `batch`.
struct Recorder {
    batch: bool,
    cancel: Vec<BlockPos>,
    seen: Mutex<Seen>,
    batches: Mutex<Vec<usize>>,
}

impl GameHooks for Recorder {
    fn wants(&self, kind: crate::hooks::EventKind) -> bool {
        kind == crate::hooks::EventKind::BlockPhysics
    }

    fn event(&self, _world: HookWorld<'_>, event: &mut Event) {
        let (Some(state), Some(source)) = (event.state, event.key_state) else {
            panic!("a physics event without states: {event:?}");
        };
        self.seen.lock().unwrap().push((event.pos, state, source));
        event.cancelled = self.cancel.contains(&event.pos);
    }

    fn physics_batch(
        &self,
        world: HookWorld<'_>,
        source: BlockState,
        entries: &mut [PhysicsEntry],
    ) -> bool {
        if !self.batch {
            return false;
        }
        let level = world.level.unwrap();
        self.batches.lock().unwrap().push(entries.len());
        for e in entries.iter_mut() {
            // The world a handler reads is the one its single event would see.
            assert_eq!(level.block(e.pos), e.state, "{e:?}");
            self.seen.lock().unwrap().push((e.pos, e.state, source));
            e.cancelled = self.cancel.contains(&e.pos);
        }
        true
    }
}

const CENTER: BlockPos = BlockPos::new(8, -58, 8);

/// The events, the batch sizes and the world around [`CENTER`] after a redstone block is
/// placed there with the neighbours `layout` (by [`UPDATE_ORDER`] index) and the events at
/// the neighbours `cancel` cancelled.
fn run(
    layout: &[(usize, BlockId)],
    cancel: &[usize],
    batch: bool,
) -> (Seen, Vec<usize>, Vec<BlockState>) {
    let mut level = flat_level();
    let at = |i: usize| CENTER.relative(UPDATE_ORDER[i]);
    for &(i, block) in layout {
        level.set_block(at(i), block.default_state(), update::ALL);
    }
    let hooks = Arc::new(Recorder {
        batch,
        cancel: cancel.iter().map(|&i| at(i)).collect(),
        seen: Mutex::new(Vec::new()),
        batches: Mutex::new(Vec::new()),
    });
    level.set_hooks(hooks.clone());
    level.set_block(CENTER, ids::REDSTONE_BLOCK.default_state(), update::ALL);
    let world = std::iter::once(CENTER)
        .chain((0..UPDATE_ORDER.len()).map(at))
        .map(|p| level.block(p))
        .collect();
    let seen = hooks.seen.lock().unwrap().clone();
    let batches = hooks.batches.lock().unwrap().clone();
    (seen, batches, world)
}

#[test]
fn batched_physics_events_match_the_single_events() {
    let (lamp, stone) = (ids::REDSTONE_LAMP, ids::STONE);
    // Neighbours: 0 west, 1 east, 2 down, 3 up, 4 north, 5 south.
    let cases: &[Case<'_>] = &[
        ("none live", &[(1, stone), (3, stone)], &[]),
        ("live first", &[(0, lamp), (1, stone)], &[]),
        ("live in the middle", &[(2, lamp), (4, stone)], &[]),
        ("live last", &[(5, lamp), (0, stone)], &[]),
        ("several live", &[(0, lamp), (3, lamp), (5, lamp)], &[]),
        ("cancelled", &[(1, lamp), (3, lamp), (4, stone)], &[3, 4]),
        (
            "all cancelled",
            &[(2, lamp), (5, lamp)],
            &[0, 1, 2, 3, 4, 5],
        ),
    ];
    for &(name, layout, cancel) in cases {
        let (single, none, world) = run(layout, cancel, false);
        let (batched, batches, batched_world) = run(layout, cancel, true);
        assert!(none.is_empty(), "{name}");
        assert!(!batches.is_empty(), "{name}: no batch");
        assert!(batches.iter().all(|&n| n >= 2), "{name}: {batches:?}");
        assert_eq!(batched, single, "{name}: events");
        assert_eq!(batched_world, world, "{name}: world");
        for &(i, block) in layout {
            if block == lamp {
                let lit = world[i + 1].flag(LIT);
                assert_eq!(lit, !cancel.contains(&i), "{name}: lamp {i}");
            }
        }
    }
}
