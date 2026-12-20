//! The world's side of the chunk system ([`LivePort`]): what the system reads of the full
//! chunks, and the results it hands to them.

use std::sync::Arc;

use hybrid_base::hash::FxHashMap;
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::light::ChunkLight;
use hybrid_chunk::{ChunkStatus, ProtoChunk};

use super::cold::Slot;
use super::light_change::note_light;
use super::system::{Adopted, LivePort};
use super::{Chunks, Holder, LightChange, finished};

impl LivePort for Chunks {
    fn pregen(&self) -> Option<&super::TicketLevels> {
        (self.player_centers.is_empty() && !self.pregen.is_empty()).then_some(&self.pregen)
    }

    fn tick(&self) -> u64 {
        self.tick
    }

    fn unload_at(&self) -> u64 {
        Chunks::unload_at(self)
    }

    fn level(&self, pos: ChunkPos) -> u8 {
        self.levels.level(pos).min(self.generation.level(pos))
    }

    fn player_centers(&self) -> &[ChunkPos] {
        &self.player_centers
    }

    fn add_generation_ticket(&mut self, pos: ChunkPos) {
        Chunks::add_generation_ticket(self, pos);
    }

    fn set_generation_ticket(&mut self, pos: ChunkPos, level: Option<u8>) {
        Chunks::set_generation_ticket(self, pos, level);
    }

    fn full(&self, pos: ChunkPos) -> Option<(u8, bool)> {
        self.holders.get(&pos).map(|h| (h.level, h.unpromoted))
    }

    fn snapshot(&self, pos: ChunkPos) -> Option<Arc<ProtoChunk>> {
        self.holders.get(&pos)?.chunk.as_ref().cloned()
    }

    fn adopt(&mut self, pos: ChunkPos, adopted: Adopted) {
        let Adopted {
            chunk,
            level,
            unload_at,
            saved,
        } = adopted;
        debug_assert_eq!(chunk.status, ChunkStatus::Full);
        let holder = Holder {
            chunk: Slot::Live(chunk),
            level,
            dirty: saved.dirty,
            entities_dirty: saved.entities_dirty,
            entities_stored: saved.entities_stored,
            poi_dirty: saved.poi_dirty,
            entities_upgraded: saved.entities_upgraded,
            unload_at,
            accessible: self.visibility.contains_key(&pos),
            ..Holder::default()
        };
        let old = self.holders.insert(pos, holder);
        self.ticking_epoch += 1;
        debug_assert!(old.is_none(), "chunk {pos:?} adopted twice");
        if unload_at.is_some() {
            self.unload_candidates.insert(pos);
        }
        self.ready.became_full(pos);
        self.promote(pos);
        if level > super::FULL_LEVEL {
            // Not accessible: no visibility change notes it.
            self.note_cold(pos);
        }
    }

    fn promote(&mut self, pos: ChunkPos) {
        Chunks::promote(self, pos);
    }

    fn merge_light(&mut self, from: &ProtoChunk) {
        let pos = from.pos;
        let Some(holder) = self.holders.map_mut().get_mut(&pos) else {
            return;
        };
        let Some(current) = holder.chunk.as_mut() else {
            return;
        };
        // The layers share their arrays: a cheap copy to tell what the merge changed.
        let old = current.chunk.light().clone();
        let light = Arc::make_mut(current).chunk.light_mut();
        light.merge_max(from.chunk.light());
        // Layers the blocks of the chunk lit next to it added (a copy from before the
        // neighbour's own light step keeps the layers it started with).
        if from.light_on {
            light.adopt_layers(from.chunk.light(), false);
        }
        // A chunk sent before its neighbours were lit (`fast-view-fill`) gets the sections
        // whose levels the merge changed, not all of them: mostly the neighbour's light
        // changes nothing there.
        let change = LightChange::within(&old, light);
        let noted = !change.is_empty() || !old.same_layers(light);
        holder.touch(pos, &mut self.changed);
        if noted {
            note_light(&mut self.light_changes, &mut self.light_stamp, pos, &change);
        }
    }

    fn patch(&mut self, (pos, blocks): finished::Patch) {
        let Some(holder) = self.holders.map_mut().get_mut(&pos) else {
            return;
        };
        let Some(chunk) = holder.chunk.as_mut() else {
            return;
        };
        let mut relight = Vec::new();
        if finished::apply_patch(
            &mut Arc::make_mut(chunk).chunk,
            blocks,
            &*self.slots.light,
            &mut relight,
        ) {
            holder.touch(pos, &mut self.changed);
        }
        if !relight.is_empty() {
            self.relight.entry(pos).or_default().extend(relight);
        }
    }

    fn set_light(&mut self, pos: ChunkPos, light: ChunkLight, change: Option<&LightChange>) {
        let Some(holder) = self.holders.map_mut().get_mut(&pos) else {
            return;
        };
        let Some(current) = holder.chunk.as_mut() else {
            return;
        };
        match change {
            Some(change) if change.is_empty() => {
                // Only the sky light sources' state or the kept layers changed: no light
                // update to send; new layers go out with the chunk's next packet and save.
                let layers = !current.chunk.light().same_layers(&light);
                if *current.chunk.light() != light {
                    *Arc::make_mut(current).chunk.light_mut() = light;
                }
                if layers {
                    holder.touch(pos, &mut self.changed);
                    note_light(&mut self.light_changes, &mut self.light_stamp, pos, change);
                }
            }
            Some(change) => {
                *Arc::make_mut(current).chunk.light_mut() = light;
                holder.touch(pos, &mut self.changed);
                note_light(&mut self.light_changes, &mut self.light_stamp, pos, change);
            }
            None => {
                *Arc::make_mut(current).chunk.light_mut() = light;
                holder.touch(pos, &mut self.changed);
            }
        }
    }

    fn note_light(&mut self, pos: ChunkPos, change: &LightChange) {
        note_light(&mut self.light_changes, &mut self.light_stamp, pos, change);
    }

    fn note_changed(&mut self, pos: ChunkPos) {
        self.changed.push(pos);
    }

    fn generated(&mut self, pos: ChunkPos) {
        self.generated.push(pos);
    }

    fn generated_full(&mut self, pos: ChunkPos) {
        self.generated_full.push(pos);
    }

    fn encoding(&self, pos: ChunkPos) -> Option<Arc<ProtoChunk>> {
        self.save.encoding(pos)
    }

    fn relight_queue(&mut self) -> &mut FxHashMap<ChunkPos, Vec<BlockPos>> {
        &mut self.relight
    }

    fn drop_retrogen_noise(&mut self, pos: ChunkPos) {
        if let Some(chunk) = self
            .holders
            .map_mut()
            .get_mut(&pos)
            .and_then(|h| h.chunk.as_mut())
        {
            Arc::make_mut(chunk).retrogen_noise_biomes = None;
        }
    }

    fn forget_sky_sources(&mut self, pos: ChunkPos) {
        if let Some(chunk) = self
            .holders
            .map_mut()
            .get_mut(&pos)
            .and_then(|h| h.chunk.as_mut())
            .filter(|chunk| chunk.chunk.sky_sources().get().is_some())
            .and_then(Arc::get_mut)
        {
            chunk.chunk.forget_sky_sources();
        }
    }
}
