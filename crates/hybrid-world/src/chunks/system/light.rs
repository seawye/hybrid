//! Light updates after block changes, and the light neighbours keep because of a chunk that
//! loads or unloads: they read and write the chunks below full here and the full chunks
//! through the world.

use std::sync::Arc;

use hybrid_base::hash::{FxHashMap, FxHashSet};
use hybrid_base::{BlockPos, ChunkPos, jcast};
use hybrid_chunk::light::{ChunkLight, LightNibbles};
use hybrid_chunk::slots::Neighbours;
use hybrid_chunk::{ChunkStatus, ProtoChunk};

use super::{ChunkSystem, LivePort, SystemDone};
use crate::chunks::LightChange;

/// Which chunk of a 3 × 3 area a position is.
fn area_index(center: ChunkPos, at: ChunkPos) -> usize {
    jcast::index((at.z - center.z + 1) * 3 + (at.x - center.x + 1))
}

/// The fewest changed chunks a light update takes while most of the updates before it were
/// thrown away. Changed chunks lie close together where chunks are generated, so a large update
/// is one group whose light is thrown away when any chunk it writes gets busy or lit meanwhile,
/// which grows likelier the longer it runs: without the smaller updates, a fast generation
/// threw nearly every update away again for seconds while the queue grew, and the chunks around
/// the queued ones could not unload.
const MIN_RELIGHTS: usize = 32;

/// The 3 × 3 area around `center`, x fastest.
fn around(center: ChunkPos) -> impl Iterator<Item = ChunkPos> {
    (0..9).map(move |i: i32| ChunkPos::new(center.x + i % 3 - 1, center.z + i / 3 - 1))
}

impl ChunkSystem {
    /// The chunk at `pos` if it is lit (`InitializeLight` or later): below full here, full in
    /// the world.
    fn lit_chunk(&self, pos: ChunkPos, port: &impl LivePort) -> Option<Arc<ProtoChunk>> {
        match self.protos.get(&pos) {
            Some(holder) => holder
                .chunk
                .as_ref()
                .filter(|c| c.status >= ChunkStatus::InitializeLight)
                .cloned(),
            None => port.snapshot(pos),
        }
    }

    /// Whether the chunk at `pos` is lit and no job works on it.
    fn lit_and_free(&self, pos: ChunkPos, port: &impl LivePort) -> bool {
        match self.protos.get(&pos) {
            Some(holder) => {
                !holder.busy
                    && holder
                        .chunk
                        .as_ref()
                        .is_some_and(|c| c.status >= ChunkStatus::InitializeLight)
            }
            None => port.full(pos).is_some(),
        }
    }

    /// Marks the chunks of the 3 × 3 area around `center` whose blocks a light step or light
    /// update reads ([`super::ProtoHolder::light_read`]).
    pub(super) fn mark_light_read(&mut self, center: ChunkPos) {
        for pos in around(center) {
            if let Some(holder) = self.protos.get_mut(&pos) {
                holder.light_read = true;
            }
        }
    }

    /// Whether the light step of the chunk at `pos` ran: lit below full here, or full.
    fn light_done(&self, pos: ChunkPos, port: &impl LivePort) -> bool {
        match self.protos.get(&pos) {
            Some(holder) => holder.chunk.as_ref().is_some_and(|c| c.light_on),
            None => port.full(pos).is_some(),
        }
    }

    /// Gives back the sky light sources the chunks around `center`, whose light step was just
    /// applied, keep for the light steps around them ([`hybrid_chunk::Chunk::sky_sources`]):
    /// those whose neighbours are all lit need them no more.
    pub(super) fn forget_kept_sources(&mut self, center: ChunkPos, port: &mut impl LivePort) {
        for pos in around(center) {
            let keeps = match self.protos.get(&pos) {
                Some(holder) => holder
                    .chunk
                    .as_ref()
                    .is_some_and(|c| c.chunk.sky_sources().get().is_some()),
                None => true,
            };
            if !keeps || !around(pos).all(|at| self.light_done(at, port)) {
                continue;
            }
            match self.protos.get_mut(&pos) {
                Some(holder) => {
                    if let Some(chunk) = holder.chunk.as_mut().and_then(Arc::get_mut) {
                        chunk.chunk.forget_sky_sources();
                    }
                }
                None => port.forget_sky_sources(pos),
            }
        }
    }

    /// Starts the light update for the blocks changed since the last one, as one job: at most
    /// `max_relights` chunks (fewer while updates are thrown away, see [`MIN_RELIGHTS`]), the
    /// rest follows when it is applied. A chunk waits while a job writes one of the chunks its
    /// light can reach.
    pub(in crate::chunks) fn start_relights(&mut self, port: &mut impl LivePort) {
        if !self.relighting.is_empty() || port.relight_queue().is_empty() {
            return;
        }
        let max = self.settings.max_relights.min(self.relight_cap).max(1);
        let mut changes = Vec::new();
        let mut read: Vec<Arc<ProtoChunk>> = Vec::new();
        let mut in_read = FxHashSet::default();
        let pending: Vec<ChunkPos> = port.relight_queue().keys().copied().collect();
        for center in pending {
            if changes.len() >= max {
                break;
            }
            let lit = match self.protos.get(&center) {
                Some(holder) => holder
                    .status()
                    .is_some_and(|status| status >= ChunkStatus::InitializeLight),
                None => port.full(center).is_some(),
            };
            if !lit {
                // Unloaded: its light was saved as it was.
                port.relight_queue().remove(&center);
                self.wake(center, port);
                continue;
            }
            // A job writes the chunks around it or reads their blocks for its light: wait.
            // Light steps further away only add light their own blocks give (`Lit`).
            let busy = around(center).any(|pos| {
                self.protos
                    .get(&pos)
                    .is_some_and(|h| h.chunk.is_some() && h.busy)
            });
            if busy {
                continue;
            }
            for pos in around(center) {
                let chunk = match self.protos.get(&pos) {
                    Some(holder) => holder.chunk.clone(),
                    None => port.snapshot(pos),
                };
                if let Some(chunk) = chunk
                    && in_read.insert(pos)
                {
                    read.push(chunk);
                }
            }
            if let Some(blocks) = port.relight_queue().remove(&center) {
                changes.push((center, blocks));
                self.mark_light_read(center);
            }
        }
        if changes.is_empty() {
            return;
        }
        self.relighting
            .extend(changes.iter().map(|(center, _)| *center));
        let light = Arc::clone(&self.slots.light);
        let tx = self.done_tx.clone();
        self.slots.executor.spawn(
            0,
            Box::new(move || {
                let start = hybrid_platform::time::now();
                let mut read = read;
                let blocks: Vec<BlockPos> = changes
                    .iter()
                    .flat_map(|(_, blocks)| blocks.iter().copied())
                    .collect();
                let light = light.relight(&blocks, &Neighbours::new(&mut read));
                tx.send(SystemDone::Relit {
                    changes,
                    read,
                    light,
                    took: start.elapsed(),
                });
            }),
        );
    }

    /// Applies a light update, except where the light of a chunk it writes changed since the
    /// update read it (initial light of a neighbour arrived) or a job writes it now: the changes
    /// whose light reaches such a chunk are queued again. `read` is sorted by position (the
    /// job's [`Neighbours`]).
    ///
    /// The light of a changed block reaches at most the chunks next to its own, so changed
    /// chunks whose 3 × 3 areas share no chunk are independent: each group of overlapping areas
    /// computes the same light in a job of its own as together with the others, and is applied
    /// or queued again on its own.
    pub(super) fn apply_relit(
        &mut self,
        changes: Vec<(ChunkPos, Vec<BlockPos>)>,
        read: Vec<Arc<ProtoChunk>>,
        mut light: Vec<(ChunkPos, ChunkLight)>,
        port: &mut impl LivePort,
    ) {
        let mut groups = RelightGroups::new(changes.iter().map(|(center, _)| *center));
        let mut conflict = vec![false; changes.len()];
        // A written chunk outside every area (not expected): nothing can be applied alone.
        let mut stray = false;
        for (pos, _) in &light {
            let before = read
                .binary_search_by_key(pos, |chunk| chunk.pos)
                .ok()
                .map(|index| &read[index]);
            let (exists, now) = if let Some(holder) = self.protos.get(pos) {
                (true, holder.chunk.clone().filter(|_| !holder.busy))
            } else {
                let now = port.snapshot(*pos);
                (now.is_some(), now)
            };
            let unchanged = match (now, before) {
                (Some(now), Some(before)) => {
                    Arc::ptr_eq(&now, before) || now.chunk.light() == before.chunk.light()
                }
                // Unloaded meanwhile: nothing to write.
                (None, _) => !exists,
                (Some(_), None) => false,
            };
            if !unchanged {
                match groups.of(*pos) {
                    Some(group) => conflict[group] = true,
                    None => stray = true,
                }
            }
        }
        // The snapshots share the chunks with the holders: gone before the light is written,
        // `Arc::make_mut` below copies no chunk that only the holder holds.
        drop(read);
        let discarded = |groups: &mut RelightGroups, center: ChunkPos| {
            stray || groups.of(center).is_some_and(|group| conflict[group])
        };
        let computed = changes.len();
        self.relights.computed += computed as u64;
        let mut thrown = 0;
        for (center, blocks) in changes {
            if discarded(&mut groups, center) {
                thrown += 1;
                port.relight_queue()
                    .entry(center)
                    .or_default()
                    .extend(blocks);
            }
        }
        self.relights.discarded += thrown as u64;
        self.relight_cap = if thrown * 2 > computed {
            (computed / 2).max(MIN_RELIGHTS)
        } else if thrown == 0 {
            self.relight_cap.saturating_mul(2)
        } else {
            self.relight_cap
        };
        light.retain(|(pos, _)| !discarded(&mut groups, *pos));
        // The sections next to changed borders in the chunks around (`aroundAndAtBlockPos`).
        let mut around: FxHashMap<ChunkPos, LightChange> = FxHashMap::default();
        for (pos, mut light) in light {
            let current = match self.protos.get(&pos) {
                Some(holder) => holder.chunk.clone(),
                None => port.snapshot(pos),
            };
            let Some(current) = current else {
                continue;
            };
            if !current.light_on {
                // Sky layers an unlit chunk does not have yet start as copies of the light
                // above, whatever its blocks there: its light step computes them, with the
                // sources of the lit chunks around.
                for (layer, now) in light.sky_mut().iter_mut().zip(current.chunk.light().sky()) {
                    if *now == LightNibbles::Absent {
                        *layer = LightNibbles::Absent;
                    }
                }
            }
            let mut change = LightChange::between(current.chunk.light(), &light);
            let mut own = LightChange::default();
            change.affected(current.chunk.light(), &light, |dx, dz, sky, index| {
                let target = if dx == 0 && dz == 0 {
                    &mut own
                } else {
                    around
                        .entry(ChunkPos::new(pos.x + dx, pos.z + dz))
                        .or_default()
                };
                if sky {
                    target.sky.set(index);
                } else {
                    target.block.set(index);
                }
            });
            change.add(&own);
            drop(current);
            let Some(holder) = self.protos.get_mut(&pos) else {
                port.set_light(pos, light, Some(&change));
                continue;
            };
            let Some(current) = holder.chunk.as_mut() else {
                continue;
            };
            if change.is_empty() {
                // Only the sky light sources' state or the kept layers changed: no light
                // update to send; new layers go out with the chunk's next save.
                let layers = !current.chunk.light().same_layers(&light);
                if *current.chunk.light() != light {
                    *Arc::make_mut(current).chunk.light_mut() = light;
                }
                if layers {
                    holder.touch(pos, port);
                }
                continue;
            }
            *Arc::make_mut(current).chunk.light_mut() = light;
            holder.touch(pos, port);
        }
        for (pos, change) in around {
            if !self.protos.contains_key(&pos) && port.full(pos).is_some() {
                port.note_light(pos, &change);
            }
        }
    }

    /// Light the neighbours of an unloaded chunk only kept because of it is gone, as in
    /// Vanilla's light engine ([`hybrid_chunk::light::forget_unkept_light`]). Like Vanilla,
    /// clients are not told; they see it when the chunk is sent again.
    pub(in crate::chunks) fn forget_unkept_light(
        &mut self,
        unloaded: &Arc<ProtoChunk>,
        port: &mut impl LivePort,
    ) {
        if unloaded.status < ChunkStatus::InitializeLight {
            return;
        }
        let pos = unloaded.pos;
        for center in around(pos) {
            if center == pos || !self.lit_and_free(center, port) {
                continue;
            }
            let area: [Option<Arc<ProtoChunk>>; 9] = std::array::from_fn(|i| {
                let at = ChunkPos::new(
                    center.x + jcast::len(i) % 3 - 1,
                    center.z + jcast::len(i) / 3 - 1,
                );
                if at == pos {
                    Some(Arc::clone(unloaded))
                } else {
                    self.lit_chunk(at, port)
                }
            });
            let chunks: [Option<&hybrid_chunk::Chunk>; 9] =
                std::array::from_fn(|i| area[i].as_ref().map(|c| &c.chunk));
            let Some(mut light) = area[4].as_ref().map(|c| c.chunk.light().clone()) else {
                continue;
            };
            if !hybrid_chunk::light::forget_unkept_light(
                &mut light,
                &chunks,
                area_index(center, pos),
            ) {
                continue;
            }
            drop(area);
            if self.protos.contains_key(&center) {
                self.put_light(center, light, port);
            } else {
                port.set_light(center, light, None);
            }
        }
    }

    /// The light the neighbours of a loaded chunk keep again because of it, as in Vanilla's
    /// light engine ([`hybrid_chunk::light::restore_kept_light`]): like Vanilla, clients get
    /// the created sections.
    pub(super) fn restore_kept_light(&mut self, pos: ChunkPos, port: &mut impl LivePort) {
        for center in around(pos) {
            if center == pos || !self.lit_and_free(center, port) {
                continue;
            }
            let area: [Option<Arc<ProtoChunk>>; 9] = std::array::from_fn(|i| {
                self.lit_chunk(
                    ChunkPos::new(
                        center.x + jcast::len(i) % 3 - 1,
                        center.z + jcast::len(i) / 3 - 1,
                    ),
                    port,
                )
            });
            let chunks: [Option<&hybrid_chunk::Chunk>; 9] =
                std::array::from_fn(|i| area[i].as_ref().map(|c| &c.chunk));
            let Some(mut light) = area[4].as_ref().map(|c| c.chunk.light().clone()) else {
                continue;
            };
            let restored = hybrid_chunk::light::restore_kept_light(
                &mut light,
                &chunks,
                area_index(center, pos),
            );
            drop(area);
            if restored.is_empty() {
                continue;
            }
            if self.protos.contains_key(&center) {
                self.put_light(center, light, port);
            } else {
                let change = LightChange {
                    sky: restored,
                    block: restored,
                    stamp: 0,
                };
                port.set_light(center, light, Some(&change));
            }
        }
    }
}

/// The changed chunks of a light update grouped by overlapping 3 × 3 areas: two changed chunks
/// at most 2 apart share a chunk their light can reach, and are in one group.
struct RelightGroups {
    /// Union-find over the changed chunks, by index.
    parent: Vec<usize>,
    /// A changed chunk whose area holds a chunk, by chunk.
    owner: FxHashMap<ChunkPos, usize>,
}

impl RelightGroups {
    fn new(centers: impl Iterator<Item = ChunkPos>) -> Self {
        let mut groups = RelightGroups {
            parent: Vec::new(),
            owner: FxHashMap::default(),
        };
        for (index, center) in centers.enumerate() {
            groups.parent.push(index);
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let pos = ChunkPos::new(center.x + dx, center.z + dz);
                    match groups.owner.get(&pos) {
                        Some(&other) => groups.join(index, other),
                        None => {
                            groups.owner.insert(pos, index);
                        }
                    }
                }
            }
        }
        groups
    }

    fn root(&mut self, mut index: usize) -> usize {
        while self.parent[index] != index {
            let next = self.parent[self.parent[index]];
            self.parent[index] = next;
            index = next;
        }
        index
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.parent[a] = b;
    }

    /// The group (its root index) of the area holding `pos`.
    fn of(&mut self, pos: ChunkPos) -> Option<usize> {
        let owner = *self.owner.get(&pos)?;
        Some(self.root(owner))
    }
}
