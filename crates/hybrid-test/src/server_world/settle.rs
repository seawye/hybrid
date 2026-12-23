//! The settle of the scenario world's regions before the first tick, like the recorder's
//! (`ScenarioRecorder.settle`).

use hybrid_base::ChunkPos;
use hybrid_server::WorldId;
use hybrid_world::chunks::Visibility;

use super::{SETTLE_LIMIT, ServerWorld};
use crate::scenario::WorldSpec;

impl ServerWorld {
    /// Steps the server until the chunks of `areas` tick with their entities (at most
    /// `SETTLE_LIMIT` steps).
    pub(super) fn settle(
        &mut self,
        spec: &WorldSpec,
        areas: &[(WorldId, Vec<ChunkPos>)],
    ) -> Result<(), String> {
        let mut settled = false;
        // In a snapshot the recorder starts the chunks ticking once everything is loaded, by
        // x, then z (`ScenarioRecorder.settle`).
        let ordered = spec.snapshot.is_some();
        for (id, _) in areas {
            let level = self.server.world(*id).level_mut();
            level.set_defer_ticking(ordered);
        }
        // The recorder holds back the stored entities until its chunks start ticking: a chunk
        // waiting to tick holds back the status change that asks for them. What the start
        // of ticking drops (post-processed leaf litter) takes the ids before them.
        let mut ticking = !ordered;
        for _ in 0..SETTLE_LIMIT {
            if spec.snapshot.is_some() {
                // A snapshot loads without game ticks (`ScenarioRecorder.settle`): its scheduled
                // ticks keep their delays, and the data packs' functions first run in tick 1.
                for (id, _) in areas {
                    let level = self.server.world(*id).level_mut();
                    level.tick_chunk_runtime();
                    if ticking {
                        level.load_pending_entities();
                    }
                    level.post_process();
                }
                if !ticking && self.chunks_loaded(areas) {
                    // `ParityHooks.flushTicking`, then the entity loads, a level after another.
                    for (id, _) in areas {
                        let level = self.server.world(*id).level_mut();
                        level.start_ticking_in_order();
                        level.load_pending_entities();
                    }
                    ticking = true;
                }
            } else {
                self.server.step();
            }
            settled = areas.iter().all(|(id, chunks)| {
                let level = self.server.world_ref(*id).level();
                chunks.iter().all(|&pos| {
                    level.chunks.visibility(pos) == Visibility::Ticking
                        && level.is_block_ticking(pos)
                        && level.chunks.entities_loaded(pos)
                })
            });
            if settled {
                break;
            }
        }
        if ordered {
            for (id, _) in areas {
                let level = self.server.world(*id).level_mut();
                level.chunks.set_defer_ticking(false);
                level.start_ticking_in_order();
            }
        }
        if !settled {
            let mut why = String::new();
            for (id, chunks) in areas {
                let level = self.server.world_ref(*id).level();
                for &pos in chunks {
                    let state = (
                        level.chunks.visibility(pos),
                        level.is_block_ticking(pos),
                        level.chunks.entities_loaded(pos),
                    );
                    if state != (Visibility::Ticking, true, true) {
                        why = format!("world {} chunk {pos:?}: {state:?}", id.0);
                        break;
                    }
                }
            }
            return Err(format!("the scenario regions do not become ticking: {why}"));
        }
        Ok(())
    }

    /// Whether the chunks of `areas` are loaded and wait to tick (`ScenarioRecorder.chunksLoaded`
    /// without the entities).
    fn chunks_loaded(&self, areas: &[(WorldId, Vec<ChunkPos>)]) -> bool {
        areas.iter().all(|(id, chunks)| {
            let level = self.server.world_ref(*id).level();
            chunks.iter().all(|&pos| {
                level.chunks.visibility(pos) == Visibility::Ticking
                    && level.chunks.is_ticking_chunk(pos)
            })
        })
    }
}
