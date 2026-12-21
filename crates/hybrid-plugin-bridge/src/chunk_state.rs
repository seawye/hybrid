//! Chunk states, captures, force-loaded chunks (`/forceload`) and plugin chunk tickets.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use super::ReadWorld;
use hybrid_abi::{chunks::chunk_state, status};
use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_game::level::FORCED_TICKET_LEVEL;
use hybrid_world::chunks::{
    AdmissionKind, BLOCK_TICKING_LEVEL, Chunks, ENTITY_TICKING_LEVEL, TicketId, Visibility,
};

use super::PluginWorld;

type Result<T> = std::result::Result<T, i32>;

pub(super) fn chunk_state(w: &impl ReadWorld, x: i32, z: i32) -> Result<u32> {
    let chunks = &w.level()?.chunks;
    let pos = ChunkPos::new(x, z);
    if chunks.visibility(pos) == Visibility::Hidden {
        return Ok(chunk_state::UNLOADED);
    }
    let level = chunks.level(pos);
    Ok(if level <= ENTITY_TICKING_LEVEL {
        chunk_state::ENTITY_TICKING
    } else if level == BLOCK_TICKING_LEVEL {
        chunk_state::BLOCK_TICKING
    } else {
        chunk_state::FULL
    })
}

/// A chunk captured for a plugin's reader on another thread (`chunk_capture`).
pub(super) fn chunk_capture(
    w: &impl ReadWorld,
    x: i32,
    z: i32,
) -> Result<Box<dyn hybrid_plugin_host::api::chunks::ChunkCaptured>> {
    let chunks = &w.level()?.chunks;
    Ok(Box::new(Captured {
        capture: chunks.capture_for_reader(ChunkPos::new(x, z)),
        info: chunks.info().clone(),
    }))
}

/// A captured chunk and its world's names and ids (for Vanilla's chunk NBT).
struct Captured {
    capture: hybrid_world::chunks::ChunkCapture,
    info: hybrid_chunk::slots::WorldInfo,
}

impl hybrid_plugin_host::api::chunks::ChunkCaptured for Captured {
    fn nbt(self: Box<Self>) -> Result<Option<Vec<u8>>> {
        use hybrid_world::chunks::ChunkCapture;
        let chunk = match self.capture {
            ChunkCapture::Live(live) => live.into_chunk(),
            ChunkCapture::Stored {
                store,
                codec,
                dimension,
                pos,
            } => match hybrid_storage::blocking::load(&*store, &*codec, dimension, &[pos]).pop() {
                Some(Ok(Some(chunk))) => std::sync::Arc::new(chunk),
                Some(Ok(None)) => return Ok(None),
                None => return Err(status::ERROR),
                Some(Err(e)) => {
                    log::warn!("A plugin's chunk read of {}, {} failed: {e}", pos.x, pos.z);
                    return Err(status::ERROR);
                }
            },
        };
        let root = hybrid_storage::Codec::new(&self.info)
            .write(&chunk)
            .map_err(|_| status::ERROR)?;
        let mut out = Vec::new();
        hybrid_nbt::write::write_named("", &root, &mut out).map_err(|_| status::ERROR)?;
        Ok(Some(out))
    }
}

/// `ServerLevel.setChunkForced` as `/forceload add` and `remove` of one chunk (saved with the
/// world's chunk tickets).
pub(super) fn force_load(w: &mut PluginWorld<'_>, x: i32, z: i32, on: bool) {
    w.0.level_mut().set_chunk_forced(ChunkPos::new(x, z), on);
}

/// The chunk tickets plugins hold in a world: while at least one plugin holds one on a chunk,
/// a load and a simulation ticket keep it loaded and entity ticking like a forced chunk. Each
/// plugin holds at most one per chunk; they are not saved.
#[derive(Debug, Default)]
pub struct PluginTickets {
    chunks: FxHashMap<ChunkPos, (Vec<Box<str>>, TicketId, TicketId)>,
    /// The plugins' asynchronous chunk requests.
    pub requests: super::chunk_requests::ChunkRequests,
}

impl PluginTickets {
    /// Adds or removes `plugin`'s ticket on a chunk.
    fn set(&mut self, chunks: &mut Chunks, plugin: &str, pos: ChunkPos, add: bool) {
        use std::collections::hash_map::Entry;
        match self.chunks.entry(pos) {
            Entry::Occupied(mut entry) => {
                let holders = &mut entry.get_mut().0;
                let held = holders.iter().position(|p| &**p == plugin);
                match (add, held) {
                    (true, None) => holders.push(plugin.into()),
                    (false, Some(i)) => {
                        holders.swap_remove(i);
                        if holders.is_empty() {
                            let (_, load, simulation) = entry.remove();
                            chunks.remove_ticket(load);
                            chunks.remove_simulation_ticket(simulation);
                            chunks.admission_mut().release(pos, AdmissionKind::Plugin);
                        }
                    }
                    _ => {}
                }
            }
            Entry::Vacant(slot) if add => {
                let load = chunks.add_ticket(pos, FORCED_TICKET_LEVEL);
                let simulation = chunks.add_simulation_ticket(pos, FORCED_TICKET_LEVEL);
                chunks
                    .admission_mut()
                    .register_external(pos, AdmissionKind::Plugin);
                slot.insert((vec![plugin.into()], load, simulation));
            }
            Entry::Vacant(_) => {}
        }
    }

    /// Drops every ticket `plugin` holds (it was disabled).
    pub fn drop_plugin(&mut self, chunks: &mut Chunks, plugin: &str) {
        let held: Vec<ChunkPos> = self
            .chunks
            .iter()
            .filter(|(_, (holders, ..))| holders.iter().any(|p| &**p == plugin))
            .map(|(pos, _)| *pos)
            .collect();
        for pos in held {
            self.set(chunks, plugin, pos, false);
        }
        self.requests.drop_plugin(chunks, plugin);
    }
}

/// Adds or removes a plugin's ticket on a chunk.
pub(super) fn chunk_ticket(w: &mut PluginWorld<'_>, plugin: &str, x: i32, z: i32, add: bool) {
    if add {
        w.1.plugin()
            .plugin_chunk_work
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let mut tickets = std::mem::take(w.0.plugin_tickets());
    tickets.set(
        &mut w.0.level_mut().chunks,
        plugin,
        ChunkPos::new(x, z),
        add,
    );
    *w.0.plugin_tickets() = tickets;
}

/// Drops a disabled plugin's chunk tickets in every world, each on its own thread.
pub(super) fn plugin_disabled(
    global: &dyn crate::PluginFrame,
    frame: &std::sync::Arc<dyn crate::PluginFrame>,
    plugin: &str,
) {
    for id in global.parts().world.dimensions.worlds() {
        let plugin = plugin.to_owned();
        frame.run_in_world(id, move |w| {
            let mut tickets = std::mem::take(w.plugin_tickets());
            tickets.drop_plugin(&mut w.level_mut().chunks, &plugin);
            *w.plugin_tickets() = tickets;
        });
    }
}

// --- World border -------------------------------------------------------------------------
