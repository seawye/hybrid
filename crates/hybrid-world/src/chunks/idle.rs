//! What the chunks do while no job is in flight: free the job buffers (#291), pack the blocks of
//! chunks left below full (#591) and move the data of the loaded chunks into fresh memory once
//! many chunks unloaded (#508); and unloading a chunk early on a plugin's request.

use std::sync::Arc;

use hybrid_base::ChunkPos;

use super::cold::Slot;
use super::{Chunks, MAX_LEVEL};

/// Ticks without a chunk job after which the slots' job buffers are freed (30 s), and again
/// every such interval while no job runs.
const IDLE_TRIM_TICKS: u64 = 30 * 20;

/// Chunks compacted per tick: about 50 KiB each, so a round costs the tick well under a
/// millisecond however many chunks are loaded.
const COMPACT_PER_TICK: usize = 32;

/// Chunks below full whose dense blocks are packed per tick: packing a chunk builds the
/// palettes of all its sections, so a few per tick keep the round well under a millisecond.
const PACK_PER_TICK: usize = 4;

/// The idle state of a world's chunks.
#[derive(Debug, Default)]
pub(super) struct Idle {
    /// The last tick a job was in flight.
    last_busy: u64,
    /// The job buffers were freed since the last job.
    trimmed: bool,
    /// Chunks unloaded since the last compaction round started.
    pub(super) unloaded: usize,
    /// Chunks the running compaction round has still to copy.
    queue: Vec<ChunkPos>,
    /// Chunks below full whose dense blocks the running round has still to pack.
    pack: Vec<ChunkPos>,
}

impl Chunks {
    /// A plugin's `World.unloadChunk`: a chunk no ticket keeps (its level above [`MAX_LEVEL`]:
    /// no player near, not forced, no plugin ticket) unloads in two ticks instead of after the
    /// unload delay, so the game writes back what it holds in the tick before
    /// ([`Chunks::unloading_next_tick`]); without `save` its block changes since the last save
    /// are not saved. `false` while a ticket keeps it; `true` for a chunk that is not loaded.
    pub fn request_unload(&mut self, pos: ChunkPos, save: bool) -> bool {
        let at = self.tick + 2;
        let Some(holder) = self.holders.map_mut().get_mut(&pos) else {
            return self
                .system
                .as_mut()
                .and_then(|system| system.request_unload(pos, save, at))
                .unwrap_or(true);
        };
        if holder.level <= MAX_LEVEL {
            return false;
        }
        if !save {
            holder.dirty = false;
        }
        holder.unload_at = Some(holder.unload_at.map_or(at, |due| due.min(at)));
        self.unload_candidates.insert(pos);
        true
    }

    /// Frees the job buffers of the generator and the light engine once no job has been in
    /// flight for [`IDLE_TRIM_TICKS`], and again every such interval while none is: chunks
    /// unloaded meanwhile hand their dense section arrays back to the generator's pool.
    ///
    /// Then, if at least as many chunks unloaded since the last round as are loaded now (a
    /// player flew through new terrain and stopped), the loaded chunks are compacted
    /// ([`hybrid_chunk::chunk::Chunk::compact`]), a few per tick: their arrays were spread
    /// over allocator pages that the unloaded chunks shared, which stayed resident for them
    /// (after a fast flight about as much memory as the loaded chunks hold); the copies fill
    /// pages together and the old pages go back to the system.
    pub(super) fn trim_when_idle(&mut self) {
        if self.system.as_ref().is_some_and(|s| s.in_flight > 0) {
            self.idle.last_busy = self.tick;
            self.idle.trimmed = false;
            return;
        }
        let idle = self.tick - self.idle.last_busy;
        if idle < IDLE_TRIM_TICKS {
            return;
        }
        if !self.idle.trimmed || idle.is_multiple_of(IDLE_TRIM_TICKS) {
            if !self.idle.trimmed {
                self.idle.pack.extend(
                    self.holders
                        .iter()
                        .filter(|(_, holder)| {
                            matches!(&holder.chunk, Slot::Live(chunk) if chunk.chunk.is_dense())
                        })
                        .map(|(pos, _)| *pos),
                );
                if let Some(system) = &self.system {
                    system.dense(&mut self.idle.pack);
                }
            }
            self.idle.trimmed = true;
            self.slots.generator.trim_idle();
            self.slots.light.release_memory();
            if self.idle.queue.is_empty() && self.idle.unloaded >= self.loaded().max(1) {
                self.idle.unloaded = 0;
                self.idle.queue.extend(self.holders.keys().copied());
                if let Some(system) = &self.system {
                    self.idle.queue.extend(system.positions());
                }
            }
        }
        self.pack_some();
        self.compact_some();
    }

    /// Packs the dense blocks of the next [`PACK_PER_TICK`] chunks of the running round:
    /// chunks waiting below full for their neighbours (the edge of the generated area) keep
    /// a dense array per section (8 KiB) until generation goes on, which may be never. Packed,
    /// the next generation step runs on their paletted sections, as for chunks from storage.
    /// When the round ends, the arrays the chunks handed back to the generator's pool are freed.
    fn pack_some(&mut self) {
        if self.idle.pack.is_empty() {
            return;
        }
        let at = self.idle.pack.len().saturating_sub(PACK_PER_TICK);
        let batch: Vec<ChunkPos> = self.idle.pack.drain(at..).collect();
        for pos in batch {
            self.with_unshared(pos, |chunk| {
                chunk.chunk.pack_blocks();
            });
        }
        if self.idle.pack.is_empty() {
            self.slots.generator.trim_idle();
        }
    }

    /// Compacts the next [`COMPACT_PER_TICK`] chunks of the running round. Chunks a job or a
    /// snapshot holds are skipped; cold chunks keep their packed form.
    fn compact_some(&mut self) {
        if self.idle.queue.is_empty() {
            return;
        }
        let at = self.idle.queue.len().saturating_sub(COMPACT_PER_TICK);
        let batch: Vec<ChunkPos> = self.idle.queue.drain(at..).collect();
        for pos in batch {
            self.with_unshared(pos, |chunk| chunk.chunk.compact());
        }
    }

    /// Runs `f` on the chunk at `pos` if it is unpacked and nothing else holds it (no job,
    /// no snapshot).
    fn with_unshared(&mut self, pos: ChunkPos, f: impl FnOnce(&mut hybrid_chunk::ProtoChunk)) {
        if let Some(holder) = self.holders.map_mut().get_mut(&pos) {
            if let Slot::Live(chunk) = &mut holder.chunk
                && let Some(chunk) = Arc::get_mut(chunk)
            {
                f(chunk);
            }
        } else if let Some(system) = &mut self.system {
            system.with_unshared(pos, f);
        }
    }
}
