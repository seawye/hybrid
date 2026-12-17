//! Providers for replaceable systems: chunk generators, populators, the permission provider
//! and the player data store. Register them in `load`; at most one plugin provides each slot.

use std::ffi::c_void;

use hybrid_abi::slots::{
    GenChunk, GenStepMask, GenWorld, GeneratorSpec, PlayerDataSpec, PlayerDataWorld, PopulatorSpec,
    generator_flag, player_record,
};
use hybrid_abi::{self as abi, Status, Uuid, status};

use crate::entry::guard;
use crate::error::Result;
use crate::raw;
use crate::text::str;

/// The world a generator or populator works for.
#[derive(Debug)]
pub struct GenWorldView<'a> {
    raw: &'a GenWorld,
}

impl<'a> GenWorldView<'a> {
    /// The dimension type (`minecraft:overworld`).
    pub fn dimension(&self) -> &'a str {
        // SAFETY: the host's string is valid during the call.
        unsafe { str(self.raw.dimension) }
    }

    /// The world's name.
    pub fn name(&self) -> &'a str {
        // SAFETY: as above.
        unsafe { str(self.raw.name) }
    }

    /// The world seed.
    pub fn seed(&self) -> i64 {
        self.raw.seed
    }

    /// Lowest block Y.
    pub fn min_y(&self) -> i32 {
        self.raw.min_y
    }

    /// Height in blocks.
    pub fn height(&self) -> u32 {
        self.raw.height
    }

    /// The biomes by their numeric id (the index).
    pub fn biomes(&self) -> Vec<&'a str> {
        // SAFETY: the host's list is valid during the call.
        unsafe { crate::event::strs(self.raw.biomes) }
    }
}

/// A chunk (or a 3×3 area in the populate step) being generated.
#[derive(Debug)]
pub struct GenChunkView<'a> {
    raw: &'a GenChunk,
}

impl GenChunkView<'_> {
    /// Chunk X (the centre of an area).
    pub fn x(&self) -> i32 {
        self.raw.x
    }

    /// Chunk Z.
    pub fn z(&self) -> i32 {
        self.raw.z
    }

    /// Chunks around the centre the arrays cover.
    pub fn radius(&self) -> u32 {
        self.raw.radius
    }

    /// Lowest block Y.
    pub fn min_y(&self) -> i32 {
        self.raw.min_y
    }

    /// Height in blocks.
    pub fn height(&self) -> u32 {
        self.raw.height
    }

    /// The numeric block state ids (index `((y - min_y) * w + z) * w + x`, `w = 16 * (2r + 1)`).
    pub fn blocks(&mut self) -> &mut [u32] {
        // SAFETY: the host's array is valid and exclusive during the call.
        unsafe { self.raw.blocks.as_mut_slice() }
    }

    /// The numeric biome ids of the 4×4×4 cells.
    pub fn biomes(&mut self) -> &mut [u32] {
        // SAFETY: as above.
        unsafe { self.raw.biomes.as_mut_slice() }
    }

    /// The width of the arrays in blocks.
    pub fn width(&self) -> usize {
        16 * (2 * self.raw.radius as usize + 1)
    }

    /// Sets a block (coordinates relative to the area's lowest corner, `y` absolute).
    pub fn set(&mut self, x: usize, y: i32, z: usize, state: u32) {
        let w = self.width();
        let Ok(dy) = usize::try_from(y - self.raw.min_y) else {
            return;
        };
        if let Some(b) = self.blocks().get_mut((dy * w + z) * w + x) {
            *b = state;
        }
    }
}

/// A chunk generator instance for one world.
pub trait ChunkGenerator: Send + Sync + 'static {
    /// Which built-in steps run ([`abi::slots::gen_step`]) and which this generator does.
    fn steps(&self) -> GenStepMask;
    /// Runs one of its steps for chunks.
    fn step(&self, step: u32, chunks: &mut [GenChunkView<'_>]) -> Result<()>;
}

type Create = dyn Fn(&GenWorldView<'_>) -> Result<Box<dyn ChunkGenerator>> + Send + Sync;

/// Provides a named chunk generator (worlds choose it by name); `replace` also makes it the
/// generator of worlds without one. `create` makes one instance per world.
pub fn generator(
    name: &str,
    replace: bool,
    create: impl Fn(&GenWorldView<'_>) -> Result<Box<dyn ChunkGenerator>> + Send + Sync + 'static,
) -> Result<()> {
    unsafe extern "C" fn create_fn(
        user: *mut c_void,
        world: *const GenWorld,
        instance: *mut *mut c_void,
    ) -> Status {
        guard(|| {
            // SAFETY: `user` is the factory; the records are valid for the call.
            let (f, world, instance) = unsafe {
                (
                    &*user.cast::<Box<Create>>(),
                    world.as_ref(),
                    instance.as_mut(),
                )
            };
            let (Some(world), Some(instance)) = (world, instance) else {
                return status::INVALID_ARGUMENT;
            };
            match f(&GenWorldView { raw: world }) {
                Ok(generator) => {
                    *instance = Box::into_raw(Box::new(generator)).cast();
                    status::OK
                }
                Err(e) => {
                    raw::log(
                        abi::log_level::ERROR,
                        &format!("creating a generator failed: {e}"),
                    );
                    e.status()
                }
            }
        })
    }
    unsafe extern "C" fn destroy(instance: *mut c_void) {
        if !instance.is_null() {
            // SAFETY: `instance` is a boxed generator made by `create_fn`.
            drop(unsafe { Box::from_raw(instance.cast::<Box<dyn ChunkGenerator>>()) });
        }
    }
    unsafe extern "C" fn steps(instance: *mut c_void, out: *mut GenStepMask) -> Status {
        guard(|| {
            // SAFETY: `instance` is a boxed generator; `out` is valid for the call.
            let (g, out) = unsafe { (&*instance.cast::<Box<dyn ChunkGenerator>>(), out.as_mut()) };
            let Some(out) = out else {
                return status::INVALID_ARGUMENT;
            };
            *out = g.steps();
            status::OK
        })
    }
    unsafe extern "C" fn run_step(
        instance: *mut c_void,
        step: u32,
        chunks: abi::Items<GenChunk>,
    ) -> Status {
        guard(|| {
            // SAFETY: `instance` is a boxed generator; the chunks are valid for the call.
            let (g, chunks) = unsafe {
                (
                    &*instance.cast::<Box<dyn ChunkGenerator>>(),
                    chunks.as_slice(),
                )
            };
            let mut views: Vec<GenChunkView<'_>> =
                chunks.iter().map(|raw| GenChunkView { raw }).collect();
            match g.step(step, &mut views) {
                Ok(()) => status::OK,
                Err(e) => e.status(),
            }
        })
    }
    let user: *mut Box<Create> = Box::into_raw(Box::new(Box::new(create)));
    let spec = GeneratorSpec {
        size: hybrid_abi::size_of::<GeneratorSpec>(),
        name: abi::Str::new(name),
        flags: if replace { generator_flag::REPLACE } else { 0 },
        user: user.cast(),
        create: create_fn,
        destroy,
        steps,
        run_step,
        biomes: None,
        populate: None,
        populate_with_data: None,
    };
    raw::slots::generator(&spec)
}

type Populate = dyn Fn(&GenWorldView<'_>, &mut [GenChunkView<'_>]) -> Result<()> + Send + Sync;

/// Provides a populator that runs after a stage of every world's generation
/// ([`abi::slots::gen_stage`]).
pub fn populator(
    stage: u32,
    f: impl Fn(&GenWorldView<'_>, &mut [GenChunkView<'_>]) -> Result<()> + Send + Sync + 'static,
) -> Result<()> {
    unsafe extern "C" fn populate(
        user: *mut c_void,
        world: *const GenWorld,
        chunks: abi::Items<GenChunk>,
    ) -> Status {
        guard(|| {
            // SAFETY: `user` is the populator; the records are valid for the call.
            let (f, world, chunks) = unsafe {
                (
                    &*user.cast::<Box<Populate>>(),
                    world.as_ref(),
                    chunks.as_slice(),
                )
            };
            let Some(world) = world else {
                return status::INVALID_ARGUMENT;
            };
            let mut views: Vec<GenChunkView<'_>> =
                chunks.iter().map(|raw| GenChunkView { raw }).collect();
            match f(&GenWorldView { raw: world }, &mut views) {
                Ok(()) => status::OK,
                Err(e) => e.status(),
            }
        })
    }
    let user: *mut Box<Populate> = Box::into_raw(Box::new(Box::new(f)));
    let spec = PopulatorSpec {
        size: hybrid_abi::size_of::<PopulatorSpec>(),
        stage,
        user: user.cast(),
        populate,
    };
    raw::slots::populator(&spec)
}

/// A permission provider's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    /// Granted.
    Allow,
    /// Refused.
    Deny,
    /// The node's default decides.
    Undefined,
}

type Provider = dyn Fn(Uuid, &str) -> Permission + Send + Sync;

/// Becomes the server's permission provider.
pub fn permission_provider(
    f: impl Fn(Uuid, &str) -> Permission + Send + Sync + 'static,
) -> Result<()> {
    unsafe extern "C" fn provide(
        user: *mut c_void,
        player: Uuid,
        node: abi::Str,
        out: *mut u32,
    ) -> Status {
        guard(|| {
            // SAFETY: `user` is the provider; the node and `out` are valid for the call.
            let (f, node, out) =
                unsafe { (&*user.cast::<Box<Provider>>(), str(node), out.as_mut()) };
            let Some(out) = out else {
                return status::INVALID_ARGUMENT;
            };
            *out = match f(player, node) {
                Permission::Allow => abi::commands::permission::ALLOW,
                Permission::Deny => abi::commands::permission::DENY,
                Permission::Undefined => abi::commands::permission::UNDEFINED,
            };
            status::OK
        })
    }
    let user: *mut Box<Provider> = Box::into_raw(Box::new(Box::new(f)));
    // SAFETY: the provider box is never freed: providers live as long as the process.
    let user = unsafe { raw::RawPtr::new(user.cast_const().cast()) };
    raw::slots::permissions(provide, user)
}

/// The records of a player in a player data store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerRecord {
    /// Its data: named NBT (uncompressed) in Vanilla's player file layout.
    Data,
    /// Its statistics: UTF-8 JSON.
    Stats,
    /// Its advancements: UTF-8 JSON.
    Advancements,
}

/// The world whose players a [`PlayerDataStore`] keeps.
#[derive(Debug)]
pub struct PlayerDataWorldView<'a> {
    raw: &'a PlayerDataWorld,
}

impl<'a> PlayerDataWorldView<'a> {
    /// `level-name`.
    pub fn name(&self) -> &'a str {
        // SAFETY: the host's string is valid during the call.
        unsafe { str(self.raw.name) }
    }

    /// The world's folder.
    pub fn dir(&self) -> &'a str {
        // SAFETY: as above.
        unsafe { str(self.raw.dir) }
    }
}

/// Where the server keeps its players' records instead of the world's files. Reads come from
/// any thread, also while a write runs; writes come one after another in the server's order
/// from one thread that is never a tick's. `Ok(None)` is "no such record"; every failure is an
/// `Err` (the player's join is then refused and nothing is written over the record). Joins
/// wait for `read`: answer fast or from a cache.
pub trait PlayerDataStore: Send + Sync + 'static {
    /// Opens the store, once at startup before any other call.
    fn open(&self, world: &PlayerDataWorldView<'_>) -> Result<()>;
    /// A record of `player`.
    fn read(&self, player: Uuid, record: PlayerRecord) -> Result<Option<Vec<u8>>>;
    /// Replaces a record of `player`.
    fn write(&self, player: Uuid, record: PlayerRecord, data: &[u8]) -> Result<()>;
    /// The players with a [`PlayerRecord::Data`] record.
    fn known(&self) -> Result<Vec<Uuid>>;
    /// The server stops: after the last write (and after the plugin's `disable`).
    fn close(&self) {}
}

fn player_record(record: u32) -> Option<PlayerRecord> {
    match record {
        player_record::DATA => Some(PlayerRecord::Data),
        player_record::STATS => Some(PlayerRecord::Stats),
        player_record::ADVANCEMENTS => Some(PlayerRecord::Advancements),
        _ => None,
    }
}

/// Becomes the server's player data store (declare `provides = ["player-data"]`).
pub fn player_data(store: impl PlayerDataStore) -> Result<()> {
    type Store = Box<dyn PlayerDataStore>;
    unsafe extern "C" fn open(user: *mut c_void, world: *const PlayerDataWorld) -> Status {
        guard(|| {
            // SAFETY: `user` is the store; the record is valid for the call.
            let (store, world) = unsafe { (&*user.cast::<Store>(), world.as_ref()) };
            let Some(raw) = world else {
                return status::INVALID_ARGUMENT;
            };
            match store.open(&PlayerDataWorldView { raw }) {
                Ok(()) => status::OK,
                Err(e) => {
                    raw::log(
                        abi::log_level::ERROR,
                        &format!("opening the player data store failed: {e}"),
                    );
                    e.status()
                }
            }
        })
    }
    unsafe extern "C" fn read(
        user: *mut c_void,
        player: Uuid,
        record: u32,
        out: *const abi::ByteSink,
    ) -> Status {
        guard(|| {
            // SAFETY: `user` is the store; the sink is valid for the call.
            let (store, out) = unsafe { (&*user.cast::<Store>(), out.as_ref()) };
            let (Some(out), Some(record)) = (out, player_record(record)) else {
                return status::UNSUPPORTED;
            };
            match store.read(player, record) {
                Ok(Some(bytes)) => {
                    // SAFETY: the sink's function takes its own state and the bytes for the
                    // call.
                    unsafe { (out.write)(out.state, abi::Bytes::new(&bytes)) };
                    status::OK
                }
                Ok(None) => status::OK,
                Err(e) => e.status(),
            }
        })
    }
    unsafe extern "C" fn write(
        user: *mut c_void,
        player: Uuid,
        record: u32,
        data: abi::Bytes,
    ) -> Status {
        guard(|| {
            // SAFETY: `user` is the store; the bytes are valid for the call.
            let (store, data) = unsafe { (&*user.cast::<Store>(), data.as_slice()) };
            let Some(record) = player_record(record) else {
                return status::UNSUPPORTED;
            };
            match store.write(player, record, data) {
                Ok(()) => status::OK,
                Err(e) => e.status(),
            }
        })
    }
    unsafe extern "C" fn known(user: *mut c_void, out: *const abi::ListSink<Uuid>) -> Status {
        guard(|| {
            // SAFETY: `user` is the store; the sink is valid for the call.
            let (store, out) = unsafe { (&*user.cast::<Store>(), out.as_ref()) };
            let Some(out) = out else {
                return status::INVALID_ARGUMENT;
            };
            match store.known() {
                Ok(players) => {
                    for player in players {
                        // SAFETY: the host's sink is valid for the call and copies the record.
                        unsafe { (out.push)(out.state, &raw const player) };
                    }
                    status::OK
                }
                Err(e) => e.status(),
            }
        })
    }
    unsafe extern "C" fn close(user: *mut c_void) {
        let _ = guard(|| {
            // SAFETY: `user` is the store.
            unsafe { &*user.cast::<Store>() }.close();
            status::OK
        });
    }
    let user: *mut Store = Box::into_raw(Box::new(Box::new(store)));
    let spec = PlayerDataSpec {
        size: hybrid_abi::size_of::<PlayerDataSpec>(),
        user: user.cast(),
        open,
        read,
        write,
        known,
        close: Some(close),
    };
    raw::slots::player_data(&spec)
}
