//! `hybrid.chunks` for plugins: how far chunks are loaded, loading and keeping
//! them, snapshots for other threads and whole-section batches.

use hybrid_abi::chunks::{ChunkData, StructureRef};
use hybrid_abi::{BlockPos as AbiPos, WorldHandle, status};
use hybrid_plugin_host::api::{
    Caller, ChunksGlobal, ChunksRead, ChunksWrite, Error, Result, chunks as host_chunks,
};

use super::{LevelView, PluginWorld, ReadWorld, Services, chunk_batch, chunk_state};

/// Whether chunk coordinates are inside the world's coordinate limits.
pub(super) fn valid_chunk(x: i32, z: i32) -> Result<()> {
    if x.unsigned_abs() < 1_875_000 && z.unsigned_abs() < 1_875_000 {
        Ok(())
    } else {
        Err(Error::invalid("the chunk is outside the world"))
    }
}

/// A loaded chunk of a level; [`status::NOT_LOADED`] otherwise.
fn loaded_chunk(
    level: &hybrid_game::level::Level,
    x: i32,
    z: i32,
) -> Result<&hybrid_chunk::ProtoChunk> {
    valid_chunk(x, z)?;
    level
        .chunks
        .chunk(hybrid_base::ChunkPos::new(x, z))
        .map(|c| &**c)
        .ok_or_else(|| Error::new(status::NOT_LOADED, "the chunk is not loaded"))
}

/// The structures reaching into a loaded chunk.
fn structures(
    level: &hybrid_game::level::Level,
    x: i32,
    z: i32,
    out: &mut dyn FnMut(&StructureRef),
) -> Result<()> {
    loaded_chunk(level, x, z)?;
    let found = hybrid_game::mob::chunk_structures(level, hybrid_base::ChunkPos::new(x, z))
        .unwrap_or_default();
    let pos = |p: hybrid_base::BlockPos| AbiPos {
        x: p.x,
        y: p.y,
        z: p.z,
    };
    for (name, bounds) in found {
        out(&StructureRef {
            size: hybrid_abi::size_of::<StructureRef>(),
            structure: hybrid_plugin_host::api::keys::intern(&name)?,
            min: pos(bounds.min),
            max: pos(bounds.max),
        });
    }
    Ok(())
}

/// The sky and block light of a loaded chunk, section by section as `DataLayer`s.
fn light(level: &hybrid_game::level::Level, x: i32, z: i32) -> Result<Vec<u8>> {
    let chunk = loaded_chunk(level, x, z)?;
    let sections = chunk.chunk.section_count();
    let min_y = chunk.chunk.min_section().saturating_mul(16);
    let mut out = vec![0u8; sections * 2048 * 2];
    let (sky, block) = out.split_at_mut(sections * 2048);
    let int = |v: usize| i32::try_from(v).unwrap_or(0);
    for index in 0..sections * 4096 {
        // `y << 8 | z << 4 | x` over all sections: y counts from the chunk's bottom.
        let (lx, lz, y) = (index & 15, (index >> 4) & 15, index >> 8);
        let pos = hybrid_base::BlockPos::new(x * 16 + int(lx), min_y + int(y), z * 16 + int(lz));
        let (sky_light, block_light) = level.light(pos);
        let shift = (index & 1) * 4;
        let byte = index >> 1;
        sky[byte] |= u8::try_from(sky_light.clamp(0, 15)).unwrap_or(0) << shift;
        block[byte] |= u8::try_from(block_light.clamp(0, 15)).unwrap_or(0) << shift;
    }
    Ok(out)
}

/// `CHUNKS_SAVED`: the chunks the world handed to storage with changed blocks since its last
/// tick. Without subscribers it costs one mask test and the world tracks nothing.
pub fn report_saved(world: &mut dyn crate::PluginPorts, global: &dyn crate::PluginFrame) {
    let wants = global
        .plugin()
        .plugins
        .wants(hybrid_abi::events::event::CHUNKS_SAVED);
    let Some(saved) = world.level_mut().chunks.track_saved(wants) else {
        return;
    };
    if saved.is_empty() {
        return;
    }
    let packed: Vec<i64> = saved
        .into_iter()
        .map(hybrid_base::ChunkPos::as_long)
        .collect();
    let plugins = global.plugin().plugins.clone();
    plugins.chunks_saved(&mut PluginWorld(world, global), &packed);
}

impl ChunksGlobal for Services {
    fn capture_nbt(&self, _caller: &Caller<'_>, capture: u64) -> Result<Vec<u8>> {
        let capture = host_chunks::take_capture(capture)
            .ok_or_else(|| Error::not_found("no such chunk capture"))?;
        capture
            .nbt()?
            .ok_or_else(|| Error::not_found("the chunk was never generated"))
    }
}

macro_rules! chunks_read {
    ($ty:ty) => {
        impl ChunksRead for $ty {
            fn state(&self, _world: WorldHandle, x: i32, z: i32) -> Result<u32> {
                Ok(chunk_state::chunk_state(self, x, z)?)
            }

            fn capture(&self, _world: WorldHandle, x: i32, z: i32) -> Result<u64> {
                valid_chunk(x, z)?;
                host_chunks::add_capture(chunk_state::chunk_capture(self, x, z)?)
            }

            fn is_force_loaded(&self, _world: WorldHandle, x: i32, z: i32) -> Result<bool> {
                Ok(self
                    .level()?
                    .forced
                    .contains(hybrid_base::ChunkPos::new(x, z)))
            }

            fn force_loaded(&self, _world: WorldHandle, out: &mut dyn FnMut(&i64)) -> Result<()> {
                for pos in self.level()?.forced.sorted() {
                    out(&pos.as_long());
                }
                Ok(())
            }

            fn structures(
                &self,
                _world: WorldHandle,
                x: i32,
                z: i32,
                out: &mut dyn FnMut(&StructureRef),
            ) -> Result<()> {
                structures(self.level()?, x, z, out)
            }

            fn light(&self, _world: WorldHandle, x: i32, z: i32) -> Result<Vec<u8>> {
                light(self.level()?, x, z)
            }

            fn loaded(&self, _world: WorldHandle, out: &mut dyn FnMut(&i64)) -> Result<()> {
                self.level()?
                    .chunks
                    .for_each_full(&mut |pos| out(&pos.as_long()));
                Ok(())
            }
        }
    };
}

chunks_read!(PluginWorld<'_>);
chunks_read!(LevelView<'_>);

impl ChunksWrite for PluginWorld<'_> {
    fn load(&mut self, _world: WorldHandle, x: i32, z: i32) -> Result<()> {
        valid_chunk(x, z)?;
        let pos = hybrid_base::ChunkPos::new(x, z);
        let level = self.0.level_mut();
        level.load_chunk(pos);
        if level.chunks.is_full(pos) {
            Ok(())
        } else {
            Err(Error::new(status::NOT_LOADED, "chunk load failed"))
        }
    }

    fn set_force_loaded(
        &mut self,
        _world: WorldHandle,
        x: i32,
        z: i32,
        loaded: bool,
    ) -> Result<()> {
        valid_chunk(x, z)?;
        chunk_state::force_load(self, x, z, loaded);
        Ok(())
    }

    fn unload(&mut self, _world: WorldHandle, x: i32, z: i32, save: bool) -> Result<bool> {
        valid_chunk(x, z)?;
        Ok(self
            .0
            .level_mut()
            .chunks
            .request_unload(hybrid_base::ChunkPos::new(x, z), save))
    }

    fn set_inhabited_time(
        &mut self,
        _world: WorldHandle,
        x: i32,
        z: i32,
        ticks: i64,
    ) -> Result<()> {
        valid_chunk(x, z)?;
        if ticks < 0 {
            return Err(Error::invalid("the time is negative"));
        }
        if self
            .0
            .level_mut()
            .chunks
            .set_inhabited_time(hybrid_base::ChunkPos::new(x, z), ticks)
        {
            Ok(())
        } else {
            Err(Error::new(status::NOT_LOADED, "the chunk is not loaded"))
        }
    }

    fn refresh(&mut self, _world: WorldHandle, x: i32, z: i32) -> Result<bool> {
        valid_chunk(x, z)?;
        let pos = hybrid_base::ChunkPos::new(x, z);
        if chunk_state::chunk_state(self, x, z)? == hybrid_abi::chunks::chunk_state::UNLOADED {
            return Ok(false);
        }
        for (_, player) in self.0.level_mut().entities.all_players_mut() {
            player.connection.chunks.resend(pos);
        }
        Ok(true)
    }

    fn set_ticket(&mut self, _world: WorldHandle, x: i32, z: i32, held: bool) -> Result<()> {
        valid_chunk(x, z)?;
        // The ticket is the calling plugin's: the one whose callback runs on this thread.
        let plugin = hybrid_plugin_host::crash::current_plugin()
            .ok_or_else(|| Error::new(status::WRONG_PHASE, "no plugin call"))?;
        chunk_state::chunk_ticket(self, &plugin, x, z, held);
        Ok(())
    }

    fn read(&mut self, _world: WorldHandle, data: &mut ChunkData) -> Result<()> {
        // SAFETY: the record comes from the plugin's call, its pointers valid for it.
        unsafe { host_chunks::read_batch(data, |read| Ok(chunk_batch::read_chunk(self, read)?)) }
    }

    fn write(&mut self, _world: WorldHandle, data: &mut ChunkData) -> Result<()> {
        // SAFETY: as in `read`.
        unsafe {
            host_chunks::write_batch(data, |write| Ok(chunk_batch::write_chunk(self, write)?))
        }
    }
}

/// A read-only view writes nothing but reads chunks that are loaded: block
/// entities in a chunk's load event.
impl ChunksWrite for LevelView<'_> {
    fn read(&mut self, _world: WorldHandle, data: &mut ChunkData) -> Result<()> {
        // SAFETY: the record comes from the plugin's call, its pointers valid for it.
        unsafe { host_chunks::read_batch(data, |read| Ok(chunk_batch::read_loaded(self, read)?)) }
    }
}
