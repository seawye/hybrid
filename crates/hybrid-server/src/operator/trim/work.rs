//! What a trim call needs from the world thread: the world's store and facts, and a guard
//! that asks the world thread which chunks are free.

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use hybrid_base::ChunkPos;
use hybrid_storage::trim::run::Change;
use hybrid_storage::trim::{Guard, Target};
use hybrid_world::chunks::ChunkCapture;

use crate::frame::Frame;
use crate::global::Global;
use crate::world::{ServerWorld, WorldId};

/// What the world thread tells a trim besides its store.
pub(super) struct Facts {
    /// The world's view distance in chunks.
    pub(super) view_distance: i32,
    /// The chunks of the players in it now.
    pub(super) players: Vec<ChunkPos>,
}

/// Chunks of a player in `w`.
fn player_chunks(w: &ServerWorld) -> Vec<ChunkPos> {
    let entities = &w.level().entities;
    entities
        .all_players()
        .filter_map(|(id, _)| {
            let pos = entities.store.get(id)?.pos();
            Some(ChunkPos::new(
                hybrid_base::math::floor(pos.x) >> 4,
                hybrid_base::math::floor(pos.z) >> 4,
            ))
        })
        .collect()
}

/// The world's store, codec and facts, from the world thread; `None` if the world is gone.
pub(super) fn target(frame: &Frame, world: WorldId) -> Option<(Target, Facts)> {
    let watch = frame.operator.trim.watch(world)?;
    let name = frame
        .global
        .world
        .dimensions
        .name_or_overworld(world)
        .to_owned();
    let (tx, rx) = mpsc::channel();
    let queued = frame.run_in_world(world, move |w| {
        // A chunk far outside the world is never in memory: its capture names the store.
        let far = ChunkPos::new(i32::MAX / 2, i32::MAX / 2);
        if let ChunkCapture::Stored {
            store,
            codec,
            dimension,
            ..
        } = w.chunks().capture_for_reader(far)
        {
            let facts = Facts {
                view_distance: w.chunks().settings().view_distance,
                players: player_chunks(w),
            };
            let target = Target {
                store,
                watch,
                codec,
                dimension,
                name,
                dir: w.data.dir().to_owned(),
            };
            let _ = tx.send((target, facts));
        }
    });
    if !queued {
        return None;
    }
    rx.recv_timeout(Duration::from_secs(60)).ok()
}

/// Asks the world thread which chunks may change: not in memory, no player within the view
/// distance and two chunks.
pub(super) struct Online {
    pub(super) frame: Arc<Frame>,
    pub(super) world: WorldId,
}

/// Whether the last ticks left room: their average below 70 % of the tick time.
pub(super) fn ticks_have_room(global: &Global) -> bool {
    let budget_ms = 1000.0 / f64::from(global.ticking.tick_rate().tick_rate()).max(0.1);
    global
        .ticking
        .tick_times
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .window(20)
        .is_none_or(|w| w.mean < budget_ms * 0.7)
}

impl Guard for Online {
    fn on_owner(&self, candidates: Vec<ChunkPos>, change: Change) -> Option<Vec<ChunkPos>> {
        let (tx, rx) = mpsc::channel();
        let handle = self.frame.handle.get()?.clone();
        let journaled = self.frame.global.world.level.writer().journal().is_some();
        let queued = self.frame.run_in_world(self.world, move |w| {
            let margin = w.chunks().settings().view_distance + 2;
            let players = player_chunks(w);
            let free: Vec<ChunkPos> = candidates
                .into_iter()
                .filter(|&pos| {
                    w.chunks().holder_level(pos).is_none()
                        && players
                            .iter()
                            .all(|p| (p.x - pos.x).abs() > margin || (p.z - pos.z).abs() > margin)
                })
                .collect();
            let changed = change(free);
            if journaled && !changed.is_empty() {
                // Compact or retire undo records only after the on-disk targets
                // have caught up. Only the background trim caller waits.
                handle.run_global(move |server| {
                    server.publish_worlds(Some(Box::new(move |saved| {
                        if saved {
                            let _ = tx.send(changed);
                        }
                    })));
                });
            } else {
                let _ = tx.send(changed);
            }
        });
        if !queued {
            return None;
        }
        let jobs = &self.frame.operator.trim;
        loop {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(changed) => return Some(changed),
                Err(mpsc::RecvTimeoutError::Disconnected) => return None,
                // The server stops: the world may not run tasks any more. What the task
                // removes later is in the undo store already.
                Err(mpsc::RecvTimeoutError::Timeout) if jobs.stopping() => return None,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

/// Whether the region folder of a dimension holds Anvil files: the format of its undo store.
pub(super) fn format_of(dir: &Path) -> &'static str {
    if crate::operator::pregen::is_anvil(&dir.join("region")) {
        "anvil"
    } else {
        "hybrid"
    }
}

/// Bytes free on the disk of `path`; `None` where the system does not tell.
pub(crate) fn free_space(path: &Path) -> Option<u64> {
    hybrid_platform::fs::free_space(path)
}
