//! Batch block functions for plugins: whole sections of a chunk read and written
//! as palette and indices (world editors), with biomes and block entities.

use hybrid_base::jcast;
use hybrid_platform::time::Duration;
use hybrid_plugin_host::lockcheck::CheckedMutex;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError, Weak};

use hybrid_abi::{block_state, status};
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::SectionBlocks;
use hybrid_data::block::BlockState;
use hybrid_game::level::{Level, update};
use hybrid_nbt::Tag;
use hybrid_plugin_host::WorldTask;
use hybrid_plugin_host::api::chunks::{ChunkRead, ChunkWrite};

use super::{PluginWorld, ReadWorld};
use crate::{PluginFrame, PluginPorts};
use hybrid_server_state::WorldId;

type Result<T> = std::result::Result<T, i32>;

/// How long a world's owner runs queued batch calls before it lets its next tick run.
const SLICE: Duration = Duration::from_millis(20);

/// The batch block calls of plugin threads, queued per world and run by the world's owner
/// between its ticks in slices of at most [`SLICE`]: an edit from many plugin threads at once
/// holds a tick back by one slice at most.
#[derive(Default)]
pub struct Queues(CheckedMutex<HashMap<u32, Arc<Queue>>>);

#[derive(Default)]
struct Queue {
    tasks: CheckedMutex<VecDeque<WorldTask>>,
    /// A drain of this queue is on its way to the world's owner.
    scheduled: AtomicBool,
}

impl Queue {
    fn pop(&self) -> Option<WorldTask> {
        self.tasks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
    }

    /// Drops every queued call unrun: their callers get [`status::NOT_FOUND`].
    fn abandon(&self) {
        self.tasks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.scheduled.store(false, Ordering::Release);
    }
}

/// A scheduled drain; abandons its queue when the world's owner drops it unrun (the world
/// unloaded, the server stopped).
struct Drain(Option<Arc<Queue>>);

impl Drop for Drain {
    fn drop(&mut self) {
        if let Some(queue) = self.0.take() {
            queue.abandon();
        }
    }
}

impl Queues {
    /// Queues `task` for the owner of `world`; `false` for an unknown or unloaded world.
    pub fn run(&self, frame: &Weak<dyn PluginFrame>, world: u32, task: WorldTask) -> bool {
        let queue = Arc::clone(
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(world)
                .or_default(),
        );
        queue
            .tasks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(task);
        if !queue.scheduled.swap(true, Ordering::AcqRel) && !schedule(frame, world, &queue) {
            queue.abandon();
            return false;
        }
        true
    }
}

/// Sends a drain of `queue` to the owner of `world`.
fn schedule(frame: &Weak<dyn PluginFrame>, world: u32, queue: &Arc<Queue>) -> bool {
    let (Some(live), Ok(id)) = (frame.upgrade(), u16::try_from(world)) else {
        return false;
    };
    let (weak, drain) = (Weak::clone(frame), Drain(Some(Arc::clone(queue))));
    live.run_in_world(WorldId(id), move |w| run_slice(w, &weak, world, drain))
}

/// Runs queued calls for one slice, then schedules the rest behind the world's next tick.
fn run_slice(
    w: &mut dyn PluginPorts,
    global: &Weak<dyn PluginFrame>,
    world: u32,
    mut drain: Drain,
) {
    let (Some(g), Some(queue)) = (global.upgrade(), drain.0.take()) else {
        return;
    };
    let start = hybrid_platform::time::now();
    while start.elapsed() < SLICE {
        if let Some(task) = queue.pop() {
            task(&mut PluginWorld(w, &*g));
            continue;
        }
        queue.scheduled.store(false, Ordering::Release);
        // A call queued between the pop and the store saw the drain still scheduled: take it.
        let empty = queue
            .tasks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty();
        if empty || queue.scheduled.swap(true, Ordering::AcqRel) {
            return;
        }
    }
    if !schedule(global, world, &queue) {
        queue.abandon();
    }
}

/// The chunk at `x`, `z` loaded full, loading it first with `load`.
fn chunk(level: &mut Level, x: i32, z: i32, load: bool) -> Result<ChunkPos> {
    let limit = 30_000_000 >> 4;
    if x.abs() > limit || z.abs() > limit {
        return Err(status::INVALID_ARGUMENT);
    }
    let pos = ChunkPos::new(x, z);
    if load && level.chunks.chunk(pos).is_none() {
        level.load_chunk_for_plugin(pos);
    }
    if level.chunks.chunk(pos).is_none() {
        return Err(status::NOT_FOUND);
    }
    Ok(pos)
}

thread_local! {
    /// Palette index by block state id plus one (0: not in the palette) of the section being
    /// read; cleared again after each section.
    static INDEX: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn read_chunk(w: &mut PluginWorld<'_>, read: &mut ChunkRead<'_>) -> Result<()> {
    let level = w.0.level_mut();
    let pos = chunk(level, read.x, read.z, read.load)?;
    read_sections(level, pos, read)
}

/// `chunks.read` in a read-only view (an event fired while the world ticks): a chunk that is
/// loaded reads as from its owner; one that would have to be loaded first is `WRONG_OWNER`.
pub(super) fn read_loaded(w: &impl ReadWorld, read: &mut ChunkRead<'_>) -> Result<()> {
    let level = w.level()?;
    let limit = 30_000_000 >> 4;
    if read.x.abs() > limit || read.z.abs() > limit {
        return Err(status::INVALID_ARGUMENT);
    }
    let pos = ChunkPos::new(read.x, read.z);
    match level.chunks.chunk(pos) {
        Some(_) => read_sections(level, pos, read),
        None if read.load => Err(status::WRONG_OWNER),
        None => Err(status::NOT_FOUND),
    }
}

/// Fills a batch read from the loaded chunk at `pos`.
fn read_sections(level: &Level, pos: ChunkPos, read: &mut ChunkRead<'_>) -> Result<()> {
    let proto = level.chunks.chunk(pos).ok_or(status::NOT_FOUND)?;
    let chunk = &proto.chunk;
    let min = chunk.min_section();
    let count = chunk.section_count();
    let mut states = [0u16; 4096];
    for section in &mut read.sections {
        let index = usize::try_from(section.y - min)
            .ok()
            .filter(|&i| i < count)
            .ok_or(status::INVALID_ARGUMENT)?;
        match chunk.section_blocks(index) {
            SectionBlocks::Paletted(s) => s.blocks().copy_to(&mut states),
            blocks @ SectionBlocks::Dense(_) => {
                for (i, state) in states.iter_mut().enumerate() {
                    *state = blocks.block((i & 15) as u32, (i >> 8) as u32, ((i >> 4) & 15) as u32);
                }
            }
        }
        let mut len = 0u32;
        INDEX.with_borrow_mut(|lookup| {
            if lookup.is_empty() {
                lookup.resize(usize::from(u16::MAX) + 1, 0);
            }
            for (i, &state) in states.iter().enumerate() {
                let slot = &mut lookup[usize::from(state)];
                if *slot == 0 {
                    section.palette[len as usize] = u32::from(state);
                    len += 1;
                    *slot = len as u16;
                }
                section.indices[i] = *slot - 1;
            }
            for &state in &section.palette[..len as usize] {
                lookup[state as usize] = 0;
            }
        });
        section.palette_len = len;
        if let Some(biomes) = section.biomes.as_deref_mut() {
            let cells = &chunk.biome_sections()[index];
            let blocks = biomes.len() == 4096;
            for (i, biome) in biomes.iter_mut().enumerate() {
                // A 4³ cell of the API gives the biome of its first block (biomes are kept per
                // block since 26.4).
                let (x, y, z) = if blocks {
                    ((i & 15) as u32, (i >> 8) as u32, ((i >> 4) & 15) as u32)
                } else {
                    let i = i as u32;
                    ((i & 3) << 2, (i >> 4) << 2, ((i >> 2) & 3) << 2)
                };
                *biome = u32::from(cells.biome(x, y, z));
            }
        }
    }
    if let Some(out) = &mut read.block_entities {
        let mut positions: Vec<BlockPos> =
            level.block_entities.in_chunk(pos).map(|(p, _)| p).collect();
        positions.extend(proto.block_entities.iter().map(|d| d.pos));
        positions.sort_unstable_by_key(|p| (p.y, p.z, p.x));
        positions.dedup();
        out.extend(
            positions
                .into_iter()
                .filter_map(|p| level.block_entity_nbt(p)),
        );
    }
    Ok(())
}

pub(super) fn write_chunk(w: &mut PluginWorld<'_>, write: &ChunkWrite<'_>) -> Result<u32> {
    let level = w.0.level_mut();
    let biome_count = level.climate().map_or(0, |c| c.biomes.all().len());
    write_sections(level, write, biome_count)
}

/// [`write_chunk`] on the level, whose biomes have the ids below `biome_count`.
fn write_sections(level: &mut Level, write: &ChunkWrite<'_>, biome_count: usize) -> Result<u32> {
    let pos = chunk(level, write.x, write.z, write.load)?;
    let (min, count) = {
        let chunk = &level.chunks.chunk(pos).ok_or(status::NOT_FOUND)?.chunk;
        (chunk.min_section(), chunk.section_count())
    };
    let mut indices = Vec::with_capacity(write.sections.len());
    for section in &write.sections {
        let index = usize::try_from(section.y - min)
            .ok()
            .filter(|&i| i < count)
            .ok_or(status::INVALID_ARGUMENT)?;
        let block_ok = |&s: &u32| {
            s == block_state::NONE || u16::try_from(s).is_ok_and(|s| BlockState(s).is_valid())
        };
        let biome_ok = |&b: &u32| b == u32::MAX || (b as usize) < biome_count;
        if !section.palette.iter().all(block_ok)
            || !section.biomes.is_none_or(|b| b.iter().all(biome_ok))
        {
            return Err(status::INVALID_ARGUMENT);
        }
        indices.push(index);
    }
    if write.replace_block_entities
        && !write.block_entities.iter().all(|nbt| {
            position(nbt).is_some_and(|p| {
                p.chunk() == pos && (min..min + jcast::len(count)).contains(&(p.y >> 4))
            })
        })
    {
        return Err(status::INVALID_ARGUMENT);
    }
    let mut changed = 0usize;
    for section in &write.sections {
        let Some(ids) = section.indices else {
            continue;
        };
        let palette = section.palette;
        let state = |i: usize| {
            let s = palette[usize::from(ids[i])];
            (s != block_state::NONE).then_some(s as u16)
        };
        if write.update {
            for i in 0..4096 {
                let Some(s) = state(i) else {
                    continue;
                };
                let at = BlockPos::new(
                    (pos.x << 4) | jcast::len(i & 15),
                    (section.y << 4) | jcast::len(i >> 8),
                    (pos.z << 4) | jcast::len((i >> 4) & 15),
                );
                if level.set_block(at, BlockState(s), update::ALL) {
                    changed += 1;
                }
            }
        } else {
            changed += level
                .set_section_blocks(pos, section.y, state)
                .ok_or(status::NOT_FOUND)?;
        }
    }
    if write.sections.iter().any(|s| s.biomes.is_some()) {
        let biomes_changed = level
            .chunks
            .modify_chunk(pos, |proto| {
                let mut any = false;
                for (section, &index) in write.sections.iter().zip(&indices) {
                    let Some(biomes) = section.biomes else {
                        continue;
                    };
                    let blocks = proto.chunk.biomes_mut(index);
                    if biomes.len() == 4096 {
                        for (i, &b) in biomes.iter().enumerate() {
                            if b != u32::MAX {
                                let at = ((i & 15) as u32, (i >> 8) as u32, ((i >> 4) & 15) as u32);
                                any |= blocks.set_at(at.0, at.1, at.2, b as u16) != b as u16;
                            }
                        }
                        continue;
                    }
                    // A cell of the API sets its 4³ blocks.
                    for (i, &b) in biomes.iter().enumerate() {
                        if b == u32::MAX {
                            continue;
                        }
                        let (x, y, z) = ((i & 3) as u32, (i >> 4) as u32, ((i >> 2) & 3) as u32);
                        for (dx, dy, dz) in (0..64u32).map(|j| (j & 3, j >> 4, (j >> 2) & 3)) {
                            let at = ((x << 2) | dx, (y << 2) | dy, (z << 2) | dz);
                            any |= blocks.set_at(at.0, at.1, at.2, b as u16) != b as u16;
                        }
                    }
                }
                any
            })
            .ok_or(status::NOT_FOUND)?;
        if biomes_changed {
            hybrid_command_exec::resend_biomes(level, &[pos]);
        }
    }
    for nbt in &write.block_entities {
        let Some(at) = position(nbt).filter(|p| p.chunk() == pos) else {
            continue;
        };
        if write.replace_block_entities {
            // Refused only where the new block has no block entity: its data goes nowhere.
            level.load_block_entity_nbt_paper(at, nbt);
            continue;
        }
        match super::block_spawn::merge_into(level, at, nbt) {
            Ok(()) | Err(status::NOT_FOUND) => {}
            Err(s) => return Err(s),
        }
    }
    Ok(u32::try_from(changed).unwrap_or(u32::MAX))
}

/// The absolute position in block entity data.
fn position(nbt: &hybrid_nbt::Compound) -> Option<BlockPos> {
    let int = |key: &str| match nbt.get(key) {
        Some(Tag::Int(v)) => Some(*v),
        _ => None,
    };
    Some(BlockPos::new(int("x")?, int("y")?, int("z")?))
}

#[cfg(test)]
pub(super) mod tests;
