//! Chunks that became full going live (`ChunkHolder` → `LevelChunk`): their stored ticks join
//! the world's queues once they tick, their post-processing waits for the neighbours.

use std::sync::Arc;

use hybrid_base::ChunkPos;

use super::{Chunks, FULL_LEVEL};

impl Chunks {
    /// Makes a chunk that just became full live: its stored ticks move into the world's tick
    /// queues (and the chunk is saved again for them) and its post-processing marks wait for
    /// its neighbours.
    pub(super) fn promote(&mut self, pos: ChunkPos) {
        if let Some(holder) = self.holders.map_mut().get_mut(&pos) {
            holder.unpromoted = holder.level > FULL_LEVEL;
            if holder.unpromoted {
                return;
            }
        }
        let Some(chunk) = self
            .holders
            .map_mut()
            .get_mut(&pos)
            .and_then(|h| h.chunk.as_mut())
        else {
            return;
        };
        let chunk = Arc::make_mut(chunk);
        self.visibility_check.push(pos);
        let blocks = std::mem::take(&mut chunk.block_ticks);
        let fluids = std::mem::take(&mut chunk.fluid_ticks);
        if !chunk.post_processing.is_empty() {
            self.post_process.push((pos, 0));
        }
        self.promoted.push(pos);
        self.waste.made_full += 1;
        self.ticking_changed = true;
        // Stored ticks hold delays relative to the save and stay pending until the chunk ticks;
        // the next save writes them anew, even if nothing else changes (the new `LevelChunk` is
        // unsaved).
        let ticks = !blocks.is_empty() || !fluids.is_empty();
        self.block_ticks.add_container(pos, blocks);
        self.fluid_ticks.add_container(pos, fluids);
        if ticks {
            self.unpack_ticks.push(pos);
            self.mark_dirty(pos);
        }
    }

    /// `ChunkMap.prepareTickingChunk` → `startTickingChunk`: the stored ticks of chunks that
    /// started ticking join the world's queues at the current game time, in the order the
    /// chunks became full.
    pub(super) fn start_ticking(&mut self) {
        if self.defer_ticking
            || !std::mem::take(&mut self.ticking_changed)
            || self.unpack_ticks.is_empty()
        {
            return;
        }
        let mut waiting = std::mem::take(&mut self.unpack_ticks);
        waiting.retain(|&pos| {
            if !self.block_ticks.has_pending(pos) && !self.fluid_ticks.has_pending(pos) {
                return false;
            }
            if !self.is_ticking_chunk(pos) {
                return true;
            }
            self.block_ticks.unpack(pos, self.game_time);
            self.fluid_ticks.unpack(pos, self.game_time);
            false
        });
        self.unpack_ticks = waiting;
    }

    /// Vanilla's `runDistanceManagerUpdates` between ticks: the chunks take the levels of the
    /// tickets moved since the last [`Chunks::tick`], and those that start ticking with them
    /// have their stored ticks join the queues at the current game time, before the next tick
    /// runs them (#774). Loading and generation wait for the next [`Chunks::tick`].
    pub fn apply_tickets_between_ticks(&mut self) {
        self.with_system(|system, world| world.apply_level_changes(system));
        self.start_ticking();
        self.check_visibility(false);
    }

    /// Whether a chunk that became live since the start of the last [`Chunks::tick`] was
    /// generated then rather than loaded (plugins' `ChunkLoadEvent.isNewChunk`).
    pub fn generated_now(&self, pos: ChunkPos) -> bool {
        self.generated_full.contains(&pos)
    }

    /// Chunks that became live since the last call (the game loads their block entities).
    pub fn take_promoted(&mut self, out: &mut Vec<ChunkPos>) {
        out.append(&mut self.promoted);
    }

    /// The chunks that may have become ready to be sent ([`Chunks::is_ready_to_send`], or
    /// full with `fast-view-fill`) since the last call: every chunk that was not ready at the
    /// last call and is now is among them (or `all` is set). The players' chunk sending
    /// checks only these and the chunks that entered a view.
    pub fn take_ready_changes(&mut self, out: &mut super::ReadyChanges) {
        self.ready.take(out);
    }

    /// The chunks [`Self::take_ready_changes`] would give now, unsorted and with duplicates;
    /// `None` when any chunk may have become ready. Leaves them for the take.
    pub fn peek_ready_changes(&self) -> Option<&[ChunkPos]> {
        self.ready.peek()
    }

    /// Test harnesses (the scenario recorder's settle of a snapshot): while set, chunks that
    /// reach block ticking neither unpack their stored ticks nor post-process their
    /// generation; [`Self::ticking_starts`] lists them for doing both one chunk after another
    /// in a fixed order. Vanilla does both in one main thread task per chunk
    /// (`ChunkMap.prepareTickingChunk`), in an order that follows its loading threads.
    pub fn set_defer_ticking(&mut self, defer: bool) {
        self.defer_ticking = defer;
        self.ticking_changed = true;
    }

    /// The chunks that tick and wait for their post-processing or the unpacking of their
    /// stored ticks, by x, then z ([`Self::set_defer_ticking`]).
    pub fn ticking_starts(&self) -> Vec<ChunkPos> {
        let mut out: Vec<ChunkPos> = self
            .post_process
            .iter()
            .map(|&(pos, _)| pos)
            .chain(self.unpack_ticks.iter().copied())
            .filter(|&pos| self.is_ticking_chunk(pos))
            .collect();
        out.sort_unstable_by_key(|pos| (pos.x, pos.z));
        out.dedup();
        out
    }

    /// `LevelChunk.unpackTicks` of one of [`Self::ticking_starts`]: its stored ticks join the
    /// queues at the current game time.
    pub fn start_ticking_chunk(&mut self, pos: ChunkPos) {
        let Some(index) = self.unpack_ticks.iter().position(|&p| p == pos) else {
            return;
        };
        self.unpack_ticks.remove(index);
        self.block_ticks.unpack(pos, self.game_time);
        self.fluid_ticks.unpack(pos, self.game_time);
    }
}
