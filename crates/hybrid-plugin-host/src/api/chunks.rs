//! `hybrid.chunks`: the host side of [`hybrid_abi::chunks`].

use crate::lockcheck::CheckedMutex;
#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the types of the definition"
)]
use hybrid_abi::chunks::*;
#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::{
    Aabb, BlockBox, BlockPos, BlockState, Bool, Bytes, Ctx, DataValue, Each, In, InOut, ItemStack,
    Items, ItemsMut, Key, Location, Opt, Owner, PluginId, Ptr, Str, Text, Uuid, Value, Vec3,
    WorldHandle,
};

hybrid_abi::hybrid_chunks!(crate::api::generate::host_interface {
    global ChunksGlobal, read ChunksRead, write ChunksWrite, host ChunksHost;
});

impl ChunksHost for crate::api::HostCall<'_> {
    fn read_queued(&self, world: WorldHandle, data: &mut ChunkData) -> crate::api::Result<()> {
        queued(self, world, data, |w, world, data| {
            crate::api::ChunksWrite::read(w, world, data)
        })
    }

    fn write_queued(&self, world: WorldHandle, data: &mut ChunkData) -> crate::api::Result<()> {
        queued(self, world, data, |w, world, data| {
            crate::api::ChunksWrite::write(w, world, data)
        })
    }

    fn request(
        &self,
        world: WorldHandle,
        x: i32,
        z: i32,
        flags: u32,
        spec: &ChunkRequestSpec,
    ) -> crate::api::Result<u64> {
        if (spec.size as usize) < size_of::<ChunkRequestSpec>() {
            return Err(crate::api::Error::invalid(
                "the chunk request spec is too small",
            ));
        }
        if flags & !chunk_request_flag::GENERATE != 0 {
            return Err(crate::api::Error::invalid("unknown chunk request flags"));
        }
        let generate = flags & chunk_request_flag::GENERATE != 0;
        self.inner
            .tasks
            .request_chunk(self.inner, self.plugin, world, (x, z), generate, spec)
            .map_err(crate::api::Error::from)
    }

    fn capture_queued(
        &self,
        world: WorldHandle,
        chunks: &[i64],
        out: &mut [u64],
    ) -> crate::api::Result<()> {
        use crate::api::Error;
        if chunks.len() > chunk_limits::MAX_CAPTURE_BATCH as usize {
            return Err(Error::new(
                hybrid_abi::status::LIMIT,
                "too many chunks for one capture batch",
            ));
        }
        if out.len() != chunks.len() {
            return Err(Error::invalid("a capture batch needs one handle per chunk"));
        }
        if chunks.is_empty() {
            return Ok(());
        }
        let positions = chunks.to_vec();
        let handles = run_on_owner(self.inner, world.index, move |w| {
            if !w.owns(&crate::api::Subject::World(world)) {
                return Err(Error::not_found("the world handle is stale"));
            }
            let mut handles = Vec::with_capacity(positions.len());
            for &packed in &positions {
                let (x, z) = unpack(packed);
                match crate::api::ChunksRead::capture(&*w, world, x, z) {
                    Ok(handle) => handles.push(handle),
                    Err(e) => {
                        for handle in handles {
                            drop(take_capture(handle));
                        }
                        return Err(e);
                    }
                }
            }
            Ok(handles)
        })?;
        out.copy_from_slice(&handles);
        Ok(())
    }

    fn release_capture(&self, capture: u64) -> crate::api::Result<()> {
        drop(take_capture(capture));
        Ok(())
    }
}

/// A chunk position packed as Vanilla's `ChunkPos.toLong`: x in the low 32 bits, z in the
/// high ones.
#[allow(
    clippy::cast_possible_truncation,
    reason = "each half of the packed value is one coordinate"
)]
const fn unpack(packed: i64) -> (i32, i32) {
    (packed as i32, (packed >> 32) as i32)
}

/// Runs `f` on the world's owner from a thread outside plugin callbacks, waiting for it.
fn run_on_owner<R: Send + 'static>(
    inner: &crate::Inner,
    world: u32,
    f: impl FnOnce(&mut dyn crate::api::World) -> crate::api::Result<R> + Send + 'static,
) -> crate::api::Result<R> {
    use crate::api::Error;
    // Waiting inside a callback could deadlock: its thread may own a world or a plugin's lock
    // the target world's owner needs.
    if crate::crash::in_plugin_call() {
        return Err(Error::new(
            hybrid_abi::status::WRONG_OWNER,
            "a queued batch call cannot wait inside a plugin callback",
        ));
    }
    let server = inner.server().ok_or_else(Error::wrong_phase)?;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let task = Box::new(move |w: &mut dyn crate::api::World| {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(w)))
            .unwrap_or_else(|_| {
                log::error!("A batch block call panicked on the world's owner; it failed");
                Err(Error::code(hybrid_abi::status::ERROR))
            });
        let _ = tx.send(result);
    });
    if !server.run_on_world(world, task) {
        return Err(Error::not_found("the world is not loaded"));
    }
    // The task holds the sender: it answers, or it is dropped unrun (the world unloaded).
    rx.recv()
        .unwrap_or_else(|_| Err(Error::not_found("the world was unloaded")))
}

/// Before `chunks.load` on a thread that holds no world and runs no callback (a plugin's own
/// thread): waits until the chunk is full without holding the world
/// ([`crate::scheduler::Tasks::await_chunk`]), so the load's handover finds it loaded instead
/// of keeping the world lent while it generates. Every other caller loads as before.
pub(crate) fn await_off_owner(raw: Ctx, world: WorldHandle, x: i32, z: i32) {
    if crate::crash::in_plugin_call() {
        return;
    }
    let Some(plugin) = crate::context::thread_plugin(raw) else {
        return;
    };
    let Some(inner) = crate::Inner::resolve(plugin.abi_id).map(|(inner, _)| inner) else {
        return;
    };
    inner.tasks.await_chunk(&inner, &plugin, world, (x, z));
}

/// Runs a batch call on the world's owner from a plugin thread, waiting for it. A call that
/// loads its chunk ([`batch_flag::LOAD`]) first tries without loading; when the chunk is not
/// loaded it waits for it outside the owner ([`crate::scheduler::Tasks::await_chunk`]), so
/// the owner does not stand while the chunk generates.
fn queued(
    call: &crate::api::HostCall<'_>,
    world: WorldHandle,
    data: &mut ChunkData,
    f: fn(&mut dyn crate::api::World, WorldHandle, &mut ChunkData) -> crate::api::Result<()>,
) -> crate::api::Result<()> {
    let load = data.flags & batch_flag::LOAD;
    if load != 0 {
        data.flags &= !batch_flag::LOAD;
        let loaded = queued_once(call, world, data, f);
        data.flags |= load;
        match loaded {
            Err(e)
                if matches!(
                    e.code,
                    hybrid_abi::status::NOT_FOUND | hybrid_abi::status::NOT_LOADED
                ) =>
            {
                call.inner
                    .tasks
                    .await_chunk(call.inner, call.plugin, world, (data.x, data.z));
            }
            done => return done,
        }
    }
    queued_once(call, world, data, f)
}

/// [`queued`] once, as the call asks.
fn queued_once(
    call: &crate::api::HostCall<'_>,
    world: WorldHandle,
    data: &mut ChunkData,
    f: fn(&mut dyn crate::api::World, WorldHandle, &mut ChunkData) -> crate::api::Result<()>,
) -> crate::api::Result<()> {
    let data: crate::SendPtr = crate::Shared(std::ptr::from_mut(data).cast());
    run_on_owner(call.inner, world.index, move |w| {
        let data = data;
        if !w.owns(&crate::api::Subject::World(world)) {
            return Err(crate::api::Error::not_found("the world handle is stale"));
        }
        // SAFETY: the plugin's record is valid for its call, whose thread waits until this
        // returns.
        f(w, world, unsafe { &mut *data.0.cast::<ChunkData>() })
    })
}

/// Block states and indices of a section; biomes of a section.
const VOLUME: usize = 4096;
/// Biomes of a section: one per 4³ cell or one per block.
const BIOMES: &[usize] = &[64, VOLUME];
/// The most sections a batch covers.
const MAX_SECTIONS: usize = 254;
/// The most block entity bytes a batch write takes.
const MAX_BLOCK_ENTITY_BYTES: usize = 1 << 26;
const BLOCK_ENTITIES: &str = "block_entities";

/// The sections of a batch record, checked.
///
/// # Safety
/// `data` comes from a plugin call: its pointers are valid for the call.
unsafe fn sections<'a>(data: &ChunkData) -> crate::api::Result<&'a mut [ChunkSection]> {
    use crate::api::Error;
    let known = batch_flag::LOAD | batch_flag::UPDATE | batch_flag::REPLACE_BLOCK_ENTITIES;
    if (data.size as usize) < size_of::<ChunkData>()
        || data.flags & !known != 0
        || data.sections.len > MAX_SECTIONS
    {
        return Err(Error::invalid("invalid chunk batch record"));
    }
    // SAFETY: guaranteed by the caller.
    let sections = unsafe { data.sections.as_mut_slice() };
    if sections
        .iter()
        .any(|s| (s.size as usize) < size_of::<ChunkSection>())
    {
        return Err(Error::invalid("invalid chunk section record"));
    }
    Ok(sections)
}

/// A slice a plugin passes with one of the lengths `lens`, `None` when it passes none; refused
/// when it has another length.
///
/// # Safety
/// As [`sections`].
unsafe fn exact<'a, T>(
    items: ItemsMut<T>,
    lens: &[usize],
    what: &'static str,
) -> crate::api::Result<Option<&'a mut [T]>> {
    // SAFETY: guaranteed by the caller.
    let slice = unsafe { items.as_mut_slice() };
    match slice.len() {
        0 => Ok(None),
        n if lens.contains(&n) => Ok(Some(slice)),
        _ => Err(crate::api::Error::invalid(what)),
    }
}

/// `chunks.read`: turns a plugin's record into a [`ChunkRead`], lets `read` fill it and
/// writes back the palette lengths and the block entities.
///
/// # Safety
/// `data` comes from a plugin call: its pointers are valid for the call.
pub unsafe fn read_batch(
    data: &mut ChunkData,
    read: impl FnOnce(&mut ChunkRead<'_>) -> crate::api::Result<()>,
) -> crate::api::Result<()> {
    use crate::api::Error;
    // SAFETY: guaranteed by the caller.
    let sections = unsafe { sections(data) }?;
    let mut batch = ChunkRead {
        x: data.x,
        z: data.z,
        load: data.flags & batch_flag::LOAD != 0,
        sections: Vec::with_capacity(sections.len()),
        block_entities: (!data.block_entities_out.is_null()).then(Vec::new),
    };
    let mut lens = Vec::with_capacity(sections.len());
    for section in sections.iter() {
        // SAFETY: guaranteed by the caller; every section's arrays are its own.
        let palette = unsafe { section.palette.as_mut_slice() };
        // SAFETY: as above.
        let (indices, biomes) = unsafe {
            (
                exact(section.indices, &[VOLUME], "a section needs 4096 indices")?,
                exact(section.biomes, BIOMES, "a section has 64 or 4096 biomes")?,
            )
        };
        let (Some(indices), true) = (indices, palette.len() >= VOLUME) else {
            return Err(Error::invalid(
                "a read needs room for 4096 palette entries and 4096 indices",
            ));
        };
        batch.sections.push(SectionRead {
            y: section.y,
            palette,
            palette_len: 0,
            indices,
            biomes,
        });
    }
    read(&mut batch)?;
    lens.extend(batch.sections.iter().map(|s| s.palette_len));
    for (section, len) in sections.iter_mut().zip(lens) {
        section.palette_len = len;
    }
    let Some(list) = batch.block_entities else {
        return Ok(());
    };
    let mut root = hybrid_nbt::Compound::new();
    root.insert(
        BLOCK_ENTITIES,
        hybrid_nbt::Tag::List(hybrid_nbt::List(
            list.into_iter().map(hybrid_nbt::Tag::Compound).collect(),
        )),
    );
    let mut out = Vec::new();
    hybrid_nbt::write::write_named("", &root, &mut out)
        .map_err(|_| Error::new(hybrid_abi::status::ERROR, "cannot write block entity NBT"))?;
    crate::api::generate::Deliver::deliver(out, data.block_entities_out)
}

/// `chunks.write`: turns a plugin's record into a [`ChunkWrite`], lets `write` apply it
/// and writes back the number of changed blocks.
///
/// # Safety
/// As [`read_batch`].
pub unsafe fn write_batch(
    data: &mut ChunkData,
    write: impl FnOnce(&ChunkWrite<'_>) -> crate::api::Result<u32>,
) -> crate::api::Result<()> {
    use crate::api::Error;
    // SAFETY: guaranteed by the caller.
    let sections = unsafe { sections(data) }?;
    let mut batch = ChunkWrite {
        x: data.x,
        z: data.z,
        load: data.flags & batch_flag::LOAD != 0,
        update: data.flags & batch_flag::UPDATE != 0,
        replace_block_entities: data.flags & batch_flag::REPLACE_BLOCK_ENTITIES != 0,
        sections: Vec::with_capacity(sections.len()),
        block_entities: Vec::new(),
    };
    for section in sections.iter() {
        // SAFETY: guaranteed by the caller.
        let palette: &[u32] = unsafe { section.palette.as_mut_slice() };
        // SAFETY: as above.
        let (indices, biomes) = unsafe {
            (
                exact(section.indices, &[VOLUME], "a section has 4096 indices")?,
                exact(section.biomes, BIOMES, "a section has 64 or 4096 biomes")?,
            )
        };
        if palette.len() > VOLUME
            || indices
                .as_deref()
                .is_some_and(|i| i.iter().any(|&i| usize::from(i) >= palette.len()))
        {
            return Err(Error::invalid("an index is outside the palette"));
        }
        batch.sections.push(SectionWrite {
            y: section.y,
            palette,
            indices: indices.map(|i| &*i),
            biomes: biomes.map(|b| &*b),
        });
    }
    // SAFETY: guaranteed by the caller.
    let bytes = unsafe { data.block_entities_in.as_slice() };
    if bytes.len() > MAX_BLOCK_ENTITY_BYTES {
        return Err(Error::new(
            hybrid_abi::status::LIMIT,
            "too many block entity bytes",
        ));
    }
    if !bytes.is_empty() {
        let mut input = bytes;
        let mut budget = hybrid_nbt::Budget::file();
        let mut root = hybrid_nbt::read::read_named(&mut input, &mut budget)
            .map_err(|_| Error::invalid("the block entities are no NBT"))?;
        match root.remove(BLOCK_ENTITIES) {
            Some(hybrid_nbt::Tag::List(list)) => {
                for tag in list.0 {
                    let hybrid_nbt::Tag::Compound(c) = tag else {
                        return Err(Error::invalid("a block entity is no compound"));
                    };
                    batch.block_entities.push(c);
                }
            }
            None => {}
            Some(_) => return Err(Error::invalid("block_entities is no list")),
        }
    }
    data.changed = write(&batch)?;
    Ok(())
}

/// Captures plugins may hold at once: a plugin that never completes its captures cannot grow
/// the host's memory without bound.
const MAX_CAPTURES: usize = 1 << 16;

/// Chunks captured on their world's owner (`chunks.capture`) until a plugin thread completes
/// them (`chunks.capture_nbt`), by handle.
static CAPTURES: CheckedMutex<Option<Captures>> = CheckedMutex::new("chunks.captures", None);

/// The open captures and the last handle given out.
type Captures = (u64, std::collections::HashMap<u64, Box<dyn ChunkCaptured>>);

/// Keeps a capture for its completion; its handle.
pub fn add_capture(capture: Box<dyn ChunkCaptured>) -> crate::api::Result<u64> {
    let mut captures = CAPTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (next, map) = captures.get_or_insert_with(Default::default);
    if map.len() >= MAX_CAPTURES {
        return Err(crate::api::Error::new(
            hybrid_abi::status::LIMIT,
            "too many open chunk captures",
        ));
    }
    *next = next.wrapping_add(1).max(1);
    map.insert(*next, capture);
    Ok(*next)
}

/// Takes a capture by its handle.
pub fn take_capture(handle: u64) -> Option<Box<dyn ChunkCaptured>> {
    CAPTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_mut()
        .and_then(|(_, map)| map.remove(&handle))
}

/// One section of a batch read ([`ChunksWrite::read`]), filled by the world.
#[derive(Debug)]
pub struct SectionRead<'a> {
    /// Section Y.
    pub y: i32,
    /// Room for 4096 block state ids; the first `palette_len` are written.
    pub palette: &'a mut [u32],
    /// Entries of `palette` written.
    pub palette_len: u32,
    /// 4096 indices into `palette`, at `(y * 16 + z) * 16 + x`.
    pub indices: &'a mut [u16],
    /// The biome ids, when wanted: 64 at `(y * 4 + z) * 4 + x` or 4096 like `indices`.
    pub biomes: Option<&'a mut [u32]>,
}

/// A batch read of one chunk ([`hybrid_abi::ChunkData`]).
#[derive(Debug)]
pub struct ChunkRead<'a> {
    /// Chunk X.
    pub x: i32,
    /// Chunk Z.
    pub z: i32,
    /// Load the chunk first when it is not loaded ([`hybrid_abi::chunks::batch_flag::LOAD`]).
    pub load: bool,
    /// The sections to read.
    pub sections: Vec<SectionRead<'a>>,
    /// The chunk's block entities (`/data get block`), when wanted (`Some`, filled by the world).
    pub block_entities: Option<Vec<hybrid_nbt::Compound>>,
}

/// One section of a batch write ([`ChunksWrite::write`]); checked by the host: indices
/// are inside the palette.
#[derive(Clone, Copy, Debug)]
pub struct SectionWrite<'a> {
    /// Section Y.
    pub y: i32,
    /// Block state ids; [`hybrid_abi::limits::NO_BLOCK`] keeps the block.
    pub palette: &'a [u32],
    /// 4096 indices into `palette`, at `(y * 16 + z) * 16 + x`; `None` writes no blocks.
    pub indices: Option<&'a [u16]>,
    /// The biome ids: 64 at `(y * 4 + z) * 4 + x` or 4096 like `indices`
    /// ([`hybrid_abi::limits::NO_BLOCK`] keeps one).
    pub biomes: Option<&'a [u32]>,
}

/// A batch write of one chunk ([`hybrid_abi::ChunkData`]).
#[derive(Debug)]
pub struct ChunkWrite<'a> {
    /// Chunk X.
    pub x: i32,
    /// Chunk Z.
    pub z: i32,
    /// Load the chunk first when it is not loaded ([`hybrid_abi::chunks::batch_flag::LOAD`]).
    pub load: bool,
    /// Vanilla's updates for every changed block ([`hybrid_abi::chunks::batch_flag::UPDATE`]).
    pub update: bool,
    /// The sections to write.
    pub sections: Vec<SectionWrite<'a>>,
    /// The block entity data replaces what is there instead of merging into it
    /// ([`hybrid_abi::chunks::batch_flag::REPLACE_BLOCK_ENTITIES`]).
    pub replace_block_entities: bool,
    /// Block entity data written after the blocks, with absolute `x`, `y`, `z`.
    pub block_entities: Vec<hybrid_nbt::Compound>,
}

/// A chunk captured on its world's owner ([`ChunksRead::capture`]), completed on another
/// thread.
pub trait ChunkCaptured: Send {
    /// The chunk as Vanilla's chunk NBT (a named root with an empty name, uncompressed);
    /// `None` for a chunk that was never saved. May wait for storage.
    fn nbt(self: Box<Self>) -> Result<Option<Vec<u8>>, hybrid_abi::Status>;
}
