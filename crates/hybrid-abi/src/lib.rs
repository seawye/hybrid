//! The stable C ABI for plugins and providers: `repr(C)` tables generated from one declarative
//! API definition, as interfaces per area, each with its own version.
//!
//! Everything that crosses the boundary between the server and a plugin library is declared
//! here, once: plain C types (integers, floats, `repr(C)` records, `(ptr, len)` strings,
//! function pointers), never Rust types such as `Box`, `Vec`, `String` or trait objects.
//! Plugins therefore depend neither on the server's compiler version nor on its dependencies.
//! Memory is freed by the side that allocated it. Each declaration is recorded as data
//! ([`layout`]): the snapshot tests compare it with the recorded snapshots, and the C header
//! (`include/hybrid.h`), the reference documentation and the bindings of other languages
//! are generated from it.
//!
//! # Entry point and root table
//!
//! A plugin library exports `hybrid_plugin_abi` ([`ENTRY_SYMBOL`], type [`EntryFn`]); it
//! returns a [`PluginInfo`] with `abi_major` 1 before any other plugin code runs. The host
//! validates it and calls [`PluginInfo::load`] with the [`HostRoot`]: a small table with the
//! log, the message of the last failed call ([`HostRoot::last_error`]) and
//! [`HostRoot::interface`], which hands out the table of each interface by name and version
//! (e.g. [`players::Players`] as `hybrid.players` 1.x). A plugin fetches every table it uses
//! once in `load`; a call through a table costs one indirect call.
//!
//! # Versions
//!
//! Every interface has its own `major.minor`: a minor appends functions at the end of its table
//! and fields at the end of its size-prefixed records; nothing is ever removed or changed, so the
//! major version stays 1 (the snapshot tests refuse anything else). In an array, such records are
//! `size` bytes apart, so readers step by the `size` of the elements, not by the record size they
//! were built with. A plugin asks for the minor its SDK was built against; an older host answers
//! null, so the plugin can refuse to load with a clear message or do without an optional
//! interface.
//!
//! # Owners
//!
//! Functions annotated `[global]` take the calling [`PluginId`], are thread-safe and may be
//! called from any thread after `load`. Functions annotated `[read(x)]` or `[write(x)]` take the
//! [`Ctx`] of the callback that runs and touch state of the owner of their subject `x` (an
//! entity, a world, a block): they answer [`status::WRONG_OWNER`] when the context does not
//! own it (schedule a task on its owner instead, [`scheduler`]). Contracts name "the owner of
//! x", never a thread: today a world owns its blocks and entities; regions of a world may own
//! them later without an ABI change. A context is valid only during its callback; a stale one
//! is refused with [`status::WRONG_PHASE`]. `[read]` functions also answer in read-only contexts
//! (events fired while the world is ticking). Inside the handlers of `PLAYER_INTERACT`,
//! `INVENTORY_CLICK`, `INVENTORY_DRAG`, `CRAFT_ITEM` (a container's menu) and
//! `INVENTORY_MOVE_ITEM` the event's world lends its level: block, block entity and block
//! container writes apply at once there, and the action after the event runs on them. A loaded
//! chunk's plugin data (`worlds::set_plugin_data` with `data_scope::CHUNK`) is writable there
//! too and inside `BLOCK_GROW`, `BLOCK_FORM`, `BLOCK_SPREAD`, `BLOCK_FADE`,
//! `FLUID_LEVEL_CHANGE` and `BLOCK_FLUID_FLOW`; other writes and other in-tick events answer
//! [`status::WRONG_OWNER`]. The [`owner::GLOBAL`] owner owns no world; only the
//! explicit [`owner::EXCLUSIVE`] owner owns every world (no world ticks while it runs).
//!
//! # Values
//!
//! - Players and entities are [`Uuid`]s; worlds are [`WorldHandle`]s (index and generation:
//!   a handle of an unloaded world is refused with [`status::NOT_FOUND`]).
//! - Types of blocks, items, entities, effects, attributes, damage, biomes are [`Key`]s:
//!   run-scoped numbers for names (`data.key`), compared as numbers.
//! - Block states are [`BlockState`]s: run-scoped numeric ids (`blocks.parse_state`).
//! - Item stacks are [`ItemStack`] handles owned by the host (`items`); SNBT only for import and
//!   export.
//! - Texts are [`Text`]: plain text or a JSON text component.
//!
//! # Results and errors
//!
//! Every function returns a [`Status`]; results go to its last parameter `out`: a value of a
//! record through a pointer, a string through a [`StrBuf`] ([`status::BUFFER_TOO_SMALL`] with
//! the needed length when it does not fit), bytes through a [`ByteSink`] and lists through a
//! [`ListSink`] that receives one element after another. After a failure
//! [`HostRoot::last_error`] tells the reason as text.
//!
//! # User data
//!
//! A registration (a task, an event or packet handler, a goal, a chunk request, a registry
//! change, a structure transformer) hands the host a `user` pointer with its [`DropFn`]. One
//! rule holds for every function of every interface: the host takes the data over only when
//! the call answers [`status::OK`]; from then on it calls `drop(user)` exactly once, when it
//! lets go of the registration. A refused call (any other status, also one the host refused
//! after it had looked at the data) never calls `drop`: the caller still owns `user` and frees
//! it itself.

#![no_std]

use core::ffi::c_void;
use core::marker::PhantomData;

use crate::macros::decl;

mod macros;
mod view;

pub mod cheader;
pub mod conformance;
pub mod layout;

pub mod advancements;
pub mod ai;
pub mod audio;
pub mod bedrock;
pub mod blocks;
pub mod bossbars;
pub mod chunks;
pub mod client;
pub mod commands;
pub mod data;
pub mod embed;
pub mod entities;
pub mod events;
pub mod fakeplayers;
pub mod hosting;
pub mod inventories;
pub mod items;
pub mod lifecycle;
pub mod loot;
pub mod maps;
pub mod menu_storage;
pub mod menu_targets;
pub mod meta;
pub mod network;
pub mod players;
pub mod raids;
pub mod recipes;
pub mod scheduler;
pub mod scoreboard;
pub mod server;
pub mod services;
pub mod slots;
pub mod structures;
mod target;
pub mod tiers;
pub mod translations;
pub mod trim;
pub mod worldgen;
pub mod worlds;

pub use target::TARGET;

/// Major version of the ABI (the root table and the info record).
pub const ABI_MAJOR: u16 = 1;
/// Minor version of the root table and the info record.
pub const ABI_MINOR: u16 = 3;

/// The symbol every plugin library exports (type [`EntryFn`]).
pub const ENTRY_SYMBOL: &str = "hybrid_plugin_abi";

/// An opaque per-call context the host passes to callbacks. It is only valid during the call.
#[repr(C)]
#[derive(Debug)]
pub struct Context {
    _opaque: [u8; 0],
}

/// The size of a record as its `size` field holds it.
#[allow(
    clippy::cast_possible_truncation,
    reason = "ABI records are far smaller than 4 GiB"
)]
pub const fn size_of<T>() -> u32 {
    core::mem::size_of::<T>() as u32
}

/// The context a callback receives; valid only during the callback.
pub type Ctx = *mut Context;
/// A record the callee reads (never null).
pub type In<T> = *const T;
/// A record the callee reads, or null for none.
pub type Opt<T> = *const T;
/// A record the callee reads and writes (never null).
pub type InOut<T> = *mut T;
/// Opaque data (a service table).
pub type Ptr = *const c_void;

/// An array the caller passes: `len` elements at `ptr` (may dangle when `len` is 0).
#[repr(C)]
#[derive(Debug)]
pub struct Items<T> {
    /// First element.
    pub ptr: *const T,
    /// Number of elements.
    pub len: usize,
}

impl<T> Clone for Items<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Items<T> {}

impl<T> Items<T> {
    /// The elements of `s`.
    pub const fn new(s: &[T]) -> Items<T> {
        Items {
            ptr: s.as_ptr(),
            len: s.len(),
        }
    }

    /// No elements.
    pub const EMPTY: Items<T> = Items {
        ptr: core::ptr::NonNull::dangling().as_ptr(),
        len: 0,
    };
}

/// A caller-owned array the callee fills: room for `len` elements at `ptr`.
#[repr(C)]
#[derive(Debug)]
pub struct ItemsMut<T> {
    /// First element.
    pub ptr: *mut T,
    /// Number of elements.
    pub len: usize,
}

impl<T> Clone for ItemsMut<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for ItemsMut<T> {}

/// Receives a list one element after another; each element (and what it borrows) is valid only
/// during its `push`.
#[repr(C)]
#[derive(Debug)]
pub struct ListSink<T> {
    /// Size of this record in bytes.
    pub size: u32,
    /// Passed to `push`.
    pub state: *mut c_void,
    /// Receives one element.
    pub push: unsafe extern "C" fn(state: *mut c_void, item: *const T),
}

impl<T> Clone for ListSink<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for ListSink<T> {}

/// The result type `Each<T>` of a definition: a list of `T` through a [`ListSink`].
#[derive(Debug)]
pub struct Each<T>(PhantomData<T>);

/// How a result of a definition reaches the caller ([`OutParam`]).
pub trait Output {
    /// The C type of the `out` parameter.
    type Param;
}

/// The C type of the `out` parameter for a result type `T`.
pub type OutParam<T> = <T as Output>::Param;

impl Output for Str {
    type Param = *mut StrBuf;
}

impl Output for Bytes {
    type Param = *const ByteSink;
}

impl<T> Output for Each<T> {
    type Param = *const ListSink<T>;
}

macro_rules! output_by_pointer {
    ($($t:ty),*) => { $( impl $crate::Output for $t { type Param = *mut $t; } )* };
}

output_by_pointer!(
    u8, u16, u32, u64, i32, i64, f32, f64, Uuid, Vec3, BlockPos, Aabb
);

decl! {
    types {
        /// Result of a call: [`status::OK`] or an error code of [`status`].
        pub type Status = i32;
        /// Identifies the calling plugin in host calls; the host passes it to `load`.
        pub type PluginId = u32;
        /// Receives bytes (copied by the receiver before it returns).
        pub type ByteSinkFn = unsafe extern "C" fn(state: *mut c_void, data: Bytes);
        /// The plugin's entry point, exported as `hybrid_plugin_abi`.
        pub type EntryFn = unsafe extern "C" fn() -> *const PluginInfo;
        /// `PluginInfo::load`: fetch interfaces, register commands, events and providers.
        pub type LoadFn = unsafe extern "C" fn(root: *const HostRoot, plugin: PluginId) -> Status;
        /// `PluginInfo::enable` and `PluginInfo::disable`.
        pub type LifecycleFn = unsafe extern "C" fn(ctx: Ctx) -> Status;
        /// `PluginInfo::save_state`: writes the state to keep over a development reload.
        pub type SaveStateFn = unsafe extern "C" fn(sink: *const ByteSink) -> Status;
        /// `PluginInfo::restore_state`: takes over the state written by the previous build.
        pub type RestoreStateFn = unsafe extern "C" fn(state: Bytes) -> Status;
        /// Frees user data once the host no longer needs it, exactly once. A call that hands
        /// user data over and fails never calls it: the caller keeps its data.
        pub type DropFn = unsafe extern "C" fn(user: *mut c_void);
        /// A boolean: 0 or 1.
        pub type Bool = u32;
        /// A run-scoped number for a name of a registry entry (block, item, entity type, effect,
        /// attribute, damage type, biome, ...): the same name gives the same key in every
        /// plugin until the server stops. 0 is no key ([`key::NONE`]).
        pub type Key = u32;
        /// A run-scoped numeric block state id ([`block_state::NONE`] for none).
        pub type BlockState = u32;
        /// An item stack owned by the host ([`item_stack::EMPTY`] is the empty stack). Handles
        /// a plugin creates or gets as results are its own until it releases them
        /// (`items.release`); handles in event records are borrowed for the call.
        pub type ItemStack = u64;
        /// Replaces a text (copied by the receiver before it returns; `format` from
        /// [`text_format`]).
        pub type TextSetFn = unsafe extern "C" fn(state: *mut c_void, text: Str, format: u32);
        /// Replaces a list of item stacks (the host copies the stacks before it returns).
        pub type ItemsSetFn = unsafe extern "C" fn(state: *mut c_void, items: Items<ItemStack>);
    }
    consts {
        /// Result codes ([`Status`]).
        pub mod status: Status {
            /// Success.
            OK = 0,
            /// A failure without a more specific code.
            ERROR = 1,
            /// The host or plugin does not support this call or value.
            UNSUPPORTED = 2,
            /// The thing does not exist (offline player, unknown key, stale handle).
            NOT_FOUND = 3,
            /// The context does not own the subject; schedule a task on its owner instead.
            WRONG_OWNER = 4,
            /// An argument is invalid (bad UTF-8, unknown block state, out of range).
            INVALID_ARGUMENT = 5,
            /// The callee panicked; the panic was contained.
            PANICKED = 6,
            /// The call is not allowed now (registering after `load`, a stale context).
            WRONG_PHASE = 7,
            /// The plugin is disabled.
            DISABLED = 8,
            /// The chunk or world exists but is not loaded.
            NOT_LOADED = 9,
            /// A documented limit was exceeded.
            LIMIT = 10,
            /// The [`StrBuf`] is too small; its `len` holds the needed length.
            BUFFER_TOO_SMALL = 11,
            /// Denied by the server's rules or a permission.
            DENIED = 12,
        }
        /// Panic strategies ([`PluginInfo::panic_strategy`]).
        pub mod panic_strategy: u32 {
            /// `panic = "unwind"`: panics can be contained. Required.
            UNWIND = 0,
            /// `panic = "abort"`: a panic aborts the process. Refused by the host.
            ABORT = 1,
        }
        /// Flags of [`PluginInfo::flags`].
        pub mod plugin_flag: u32 {
            /// `enable` and `disable` run on the [`owner::EXCLUSIVE`] owner, with every world
            /// (plugin hosts whose plugins expect a main thread). Logged and measured.
            EXCLUSIVE_LIFECYCLE = 1,
            /// Every handler of the plugin may run on several threads at once, each for one
            /// region of a world: it reads and changes only what its event names, and changes
            /// anything else through tasks. A declaration for hosts that tick parts of a world
            /// in parallel; a host that ticks each world on one thread ignores it.
            REGION_SAFE = 2,
            /// Since ABI 1.2. The plugin may be called on several threads at once
            /// (`threading = "concurrent"` in `plugin.toml`, which hosts that read no manifest
            /// cannot see): without it the host calls the plugin on one thread at a time.
            CONCURRENT = 4,
            /// Since ABI 1.3. The plugin's log messages name their source themselves (a host of
            /// another plugin API logs its plugins' lines as `[Plugin] …` and its own as
            /// `[id] …`): the host logs them as they are. Without it, and on hosts before ABI
            /// 1.3, the host puts `[id] ` in front of every message.
            NAMED_LOG = 8,
        }
        /// Log levels.
        pub mod log_level: u32 {
            /// Errors.
            ERROR = 1,
            /// Warnings.
            WARN = 2,
            /// Information.
            INFO = 3,
            /// Debug output.
            DEBUG = 4,
            /// Trace output.
            TRACE = 5,
        }
        /// Text formats ([`Text::format`]).
        pub mod text_format: u32 {
            /// Plain text.
            PLAIN = 0,
            /// A JSON text component, e.g. `{"text":"Hi","color":"gold"}`.
            JSON = 1,
        }
        /// Special keys.
        pub mod key: Key {
            /// No key.
            NONE = 0,
        }
        /// Special block states.
        pub mod block_state: BlockState {
            /// No block: positions outside loaded chunks in reads, skipped entries in writes.
            NONE = u32::MAX,
        }
        /// Special item stacks.
        pub mod item_stack: ItemStack {
            /// The empty stack (air, count 0); never needs a release.
            EMPTY = 0,
        }
        /// Tags of [`Value`].
        pub mod value_tag: u32 {
            /// No value.
            NONE = 0,
            /// A boolean in `i` (0 or 1).
            BOOL = 1,
            /// An integer in `i`.
            INT = 2,
            /// A float in `f`.
            FLOAT = 3,
            /// A vector in `v`.
            VEC3 = 4,
            /// A UUID in `uuid`.
            UUID = 5,
            /// A key in `key`.
            KEY = 6,
            /// A text in `text` (borrowed for the call).
            TEXT = 7,
        }
        /// Owners: who may touch what ([`Owner::kind`]).
        pub mod owner: u32 {
            /// Server-wide state only (players, scoreboards, configuration): no world.
            GLOBAL = 0,
            /// One world (`Owner::world`).
            WORLD = 1,
            /// The owner of a block position (today its world; a region of it later).
            REGION = 2,
            /// The owner of an entity; follows it across worlds. A task on it ends when the
            /// entity is gone.
            ENTITY = 3,
            /// A background thread off the tick (I/O, databases): no game state.
            BACKGROUND = 4,
            /// Every world, while none ticks ("stop the world"; for plugin hosts whose plugins
            /// expect a main thread). Logged and measured per plugin.
            EXCLUSIVE = 5,
        }
        /// Event priorities: handlers run from the lowest to the highest value, then monitors.
        pub mod priority: i32 {
            /// First.
            LOWEST = -200,
            /// Early.
            LOW = -100,
            /// Default.
            NORMAL = 0,
            /// Late.
            HIGH = 100,
            /// Last that may change the event.
            HIGHEST = 200,
            /// Observes the outcome; must not change the event.
            MONITOR = 1000,
        }
        /// Game modes.
        pub mod game_mode: u32 {
            /// Survival.
            SURVIVAL = 0,
            /// Creative.
            CREATIVE = 1,
            /// Adventure.
            ADVENTURE = 2,
            /// Spectator.
            SPECTATOR = 3,
        }
        /// Hands.
        pub mod hand: u32 {
            /// The main hand.
            MAIN = 0,
            /// The off hand.
            OFF = 1,
        }
        /// Block faces and directions, Vanilla's `Direction` order.
        pub mod face: u32 {
            /// -Y.
            DOWN = 0,
            /// +Y.
            UP = 1,
            /// -Z.
            NORTH = 2,
            /// +Z.
            SOUTH = 3,
            /// -X.
            WEST = 4,
            /// +X.
            EAST = 5,
        }
        /// Value types of persistent data ([`DataValue::kind`]), the NBT tag ids they are
        /// stored as. Numbers and arrays are little-endian, strings UTF-8.
        pub mod data_type: u32 {
            /// One byte (`i8`).
            BYTE = 1,
            /// `i16`.
            SHORT = 2,
            /// `i32`.
            INT = 3,
            /// `i64`.
            LONG = 4,
            /// `f32`.
            FLOAT = 5,
            /// `f64`.
            DOUBLE = 6,
            /// Bytes.
            BYTE_ARRAY = 7,
            /// A UTF-8 string.
            STRING = 8,
            /// A list, as its SNBT text.
            LIST = 9,
            /// A compound (a nested container), as its SNBT text.
            COMPOUND = 10,
            /// `i32` values.
            INT_ARRAY = 11,
            /// `i64` values.
            LONG_ARRAY = 12,
        }
        /// Limits of persistent data.
        pub mod data_limits: u32 {
            /// The longest value in bytes that every 1.x host takes. Newer hosts have no limit.
            MAX_VALUE = 1 << 16,
            /// The most keys of one holder.
            MAX_KEYS = 256,
            /// The longest key in bytes.
            MAX_KEY = 256,
        }
        /// Limits of the root.
        pub mod limits: u32 {
            /// How many plugin calls may be nested on one thread; a deeper call is dropped.
            MAX_CALL_DEPTH = 8,
            /// The longest SNBT text that every 1.x host takes. Newer hosts have no limit: what
            /// they hand out they take back.
            MAX_SNBT = 1 << 21,
        }
    }
    structs {
        /// A borrowed UTF-8 string, valid for the call.
        pub struct Str {
            /// First byte (may dangle when `len` is 0).
            pub ptr: *const u8,
            /// Length in bytes.
            pub len: usize,
        }
        /// Borrowed bytes, valid for the call.
        pub struct Bytes {
            /// First byte (may dangle when `len` is 0).
            pub ptr: *const u8,
            /// Length in bytes.
            pub len: usize,
        }
        /// A caller-owned output buffer for a string. The callee writes up to `cap` bytes and
        /// sets `len` to the full length; when `len > cap` the caller retries with more room.
        pub struct StrBuf {
            /// The buffer.
            pub ptr: *mut u8,
            /// Its capacity in bytes.
            pub cap: usize,
            /// Set by the callee: the full length of the string.
            pub len: usize,
        }
        /// A UUID as two big-endian halves (`hi` holds the first 8 bytes). Players and entities
        /// are identified by it; a UUID that is no longer present fails with
        /// [`status::NOT_FOUND`].
        pub struct Uuid {
            /// Most significant bits.
            pub hi: u64,
            /// Least significant bits.
            pub lo: u64,
        }
        /// A block position.
        pub struct BlockPos {
            /// X.
            pub x: i32,
            /// Y.
            pub y: i32,
            /// Z.
            pub z: i32,
        }
        /// A position.
        pub struct Vec3 {
            /// X.
            pub x: f64,
            /// Y.
            pub y: f64,
            /// Z.
            pub z: f64,
        }
        /// A box of block positions, both corners inclusive (`min` ≤ `max` on every axis).
        /// Block arrays over a box are indexed `((y - min.y) * size_z + (z - min.z)) * size_x +
        /// (x - min.x)` (as [`slots::GenChunk`]).
        pub struct BlockBox {
            /// The lowest corner.
            pub min: BlockPos,
            /// The highest corner.
            pub max: BlockPos,
        }
        /// An axis-aligned box in world coordinates.
        pub struct Aabb {
            /// The lowest corner.
            pub min: Vec3,
            /// The highest corner.
            pub max: Vec3,
        }
        /// The start of every event record.
        pub struct EventHeader {
            /// Size of the whole event record in bytes.
            pub size: u32,
            /// One of [`event`].
            pub kind: u32,
            /// Non-zero when cancelled. Handlers of cancellable events may set or clear it.
            pub cancelled: u32,
        }
        /// A receiver of bytes.
        pub struct ByteSink {
            /// Size of this record in bytes.
            pub size: u32,
            /// Passed to `write`.
            pub state: *mut c_void,
            /// Receives a chunk of bytes; may be called several times.
            pub write: ByteSinkFn,
        }
        /// A world: its index and the generation of that index. A handle of a world that was
        /// unloaded is refused with [`status::NOT_FOUND`], also when the index is used again.
        pub struct WorldHandle {
            /// The index.
            pub index: u32,
            /// The generation.
            pub generation: u32,
        }
        /// A text and its format.
        pub struct Text {
            /// The text.
            pub text: Str,
            /// One of [`text_format`].
            pub format: u32,
        }
        /// A place in a world.
        pub struct Location {
            /// The world.
            pub world: WorldHandle,
            /// The position.
            pub pos: Vec3,
            /// Yaw in degrees.
            pub yaw: f32,
            /// Pitch in degrees.
            pub pitch: f32,
        }
        /// A tagged value of a property.
        pub struct Value {
            /// One of [`value_tag`].
            pub tag: u32,
            /// Booleans and integers.
            pub i: i64,
            /// Floats.
            pub f: f64,
            /// Vectors.
            pub v: Vec3,
            /// UUIDs.
            pub uuid: Uuid,
            /// Keys.
            pub key: Key,
            /// Texts (borrowed for the call).
            pub text: Str,
        }
        /// Where a task runs or who may touch something.
        pub struct Owner {
            /// One of [`owner`].
            pub kind: u32,
            /// The world (`WORLD`, `REGION`).
            pub world: WorldHandle,
            /// The position (`REGION`).
            pub pos: BlockPos,
            /// The entity (`ENTITY`).
            pub entity: Uuid,
        }
        /// A persistent data value: its type and its bytes.
        pub struct DataValue {
            /// One of [`data_type`].
            pub kind: u32,
            /// The value.
            pub bytes: Bytes,
        }
        /// Where a handler writes a replacement text.
        pub struct TextOut {
            /// Size of this record in bytes.
            pub size: u32,
            /// Passed to `set`.
            pub state: *mut c_void,
            /// Replaces the text; the last call wins.
            pub set: TextSetFn,
        }
        /// Where a handler writes a replacement list of item stacks.
        pub struct ItemsOut {
            /// Size of this record in bytes.
            pub size: u32,
            /// Passed to `set`.
            pub state: *mut c_void,
            /// Replaces the list; the last call wins.
            pub set: ItemsSetFn,
        }
        /// What a plugin library reports about itself before any other of its code runs.
        pub struct PluginInfo {
            /// Size of this record in bytes.
            pub size: u32,
            /// [`ABI_MAJOR`] (1).
            pub abi_major: u16,
            /// [`ABI_MINOR`] the plugin was built against (the minimum it needs).
            pub abi_minor: u16,
            /// One of [`panic_strategy`]; only `UNWIND` is accepted.
            pub panic_strategy: u32,
            /// Data version of the Minecraft release a provider was built for; 0 when the
            /// plugin provides no system (providers work with numeric block state ids).
            pub data_version: i32,
            /// Version of the SDK that built the plugin.
            pub sdk_version: Str,
            /// Target triple the library was built for, e.g. `x86_64-unknown-linux-gnu`.
            pub target: Str,
            /// Bits of [`plugin_flag`].
            pub flags: u32,
            /// Fetches interfaces, registers commands, events and providers. Registries are
            /// writable only here.
            pub load: LoadFn,
            /// Starts the plugin after the worlds exist (on the global owner).
            pub enable: LifecycleFn,
            /// Stops the plugin at shutdown or before a development reload.
            pub disable: LifecycleFn,
            /// Development reload: writes the state the next build takes over.
            pub save_state: Option<SaveStateFn>,
            /// Development reload: takes over the state of the previous build.
            pub restore_state: Option<RestoreStateFn>,
        }
        /// The root table every plugin's `load` receives.
        pub struct HostRoot {
            /// Size of this table in bytes.
            pub size: u32,
            /// The host's [`ABI_MAJOR`].
            pub abi_major: u16,
            /// The host's [`ABI_MINOR`].
            pub abi_minor: u16,
            /// The table of interface `name` (e.g. `hybrid.players`) with major version
            /// `major` and at least minor version `min_minor`; writes the host's minor to
            /// `minor_out` (may be null). Null when the host has no such interface.
            pub interface: unsafe extern "C" fn(
                plugin: PluginId,
                name: Str,
                major: u16,
                min_minor: u16,
                minor_out: *mut u16,
            ) -> *const c_void,
            /// Logs a message under the plugin's name (`level` from [`log_level`]); as it is
            /// with [`plugin_flag::NAMED_LOG`].
            pub log: unsafe extern "C" fn(plugin: PluginId, level: u32, message: Str),
            /// The message of this thread's last failed host call, e.g. `unknown block state
            /// minecraft:stne`; [`status::NOT_FOUND`] when the last call succeeded.
            pub last_error: unsafe extern "C" fn(out: *mut StrBuf) -> Status,
        }
    }
}

output_by_pointer!(WorldHandle, Location, Value, Owner, Ctx);

impl WorldHandle {
    /// No world.
    pub const NONE: WorldHandle = WorldHandle {
        index: u32::MAX,
        generation: 0,
    };
}

impl Str {
    /// A string borrowed from `s`.
    pub const fn new(s: &str) -> Str {
        Str {
            ptr: s.as_ptr(),
            len: s.len(),
        }
    }

    /// The empty string.
    pub const EMPTY: Str = Str::new("");
}

impl Bytes {
    /// Bytes borrowed from `b`.
    pub const fn new(b: &[u8]) -> Bytes {
        Bytes {
            ptr: b.as_ptr(),
            len: b.len(),
        }
    }

    /// No bytes.
    pub const EMPTY: Bytes = Bytes::new(&[]);
}

impl Uuid {
    /// No UUID (all zero).
    pub const NIL: Uuid = Uuid { hi: 0, lo: 0 };

    /// From a 128-bit value.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the halves of a 128-bit value"
    )]
    pub const fn from_u128(v: u128) -> Uuid {
        Uuid {
            hi: (v >> 64) as u64,
            lo: v as u64,
        }
    }

    /// As a 128-bit value.
    pub const fn to_u128(self) -> u128 {
        ((self.hi as u128) << 64) | self.lo as u128
    }

    /// Whether this is [`Uuid::NIL`].
    pub const fn is_nil(self) -> bool {
        self.hi == 0 && self.lo == 0
    }
}

impl Text {
    /// Plain text borrowed from `s`.
    pub const fn plain(s: &str) -> Text {
        Text {
            text: Str::new(s),
            format: text_format::PLAIN,
        }
    }

    /// A JSON text component borrowed from `s`.
    pub const fn json(s: &str) -> Text {
        Text {
            text: Str::new(s),
            format: text_format::JSON,
        }
    }
}

/// The core of the ABI (root table, info record, shared records and constants) as data.
pub const CORE: crate::layout::Abi = crate::layout::Abi {
    major: ABI_MAJOR,
    minor: ABI_MINOR,
    types: declared::TYPES,
    groups: declared::GROUPS,
    consts: declared::CONSTS,
    structs: declared::STRUCTS,
    interfaces: &[],
};

/// Every unit of the ABI with its snapshot name.
pub const UNITS: &[(&str, &crate::layout::Abi)] = &[
    ("core", &CORE),
    ("lifecycle", &lifecycle::LAYOUT),
    ("data", &data::LAYOUT),
    ("events", &events::LAYOUT),
    ("commands", &commands::LAYOUT),
    ("players", &players::LAYOUT),
    ("scoreboard", &scoreboard::LAYOUT),
    ("bossbars", &bossbars::LAYOUT),
    ("server", &server::LAYOUT),
    ("entities", &entities::LAYOUT),
    ("ai", &ai::LAYOUT),
    ("worlds", &worlds::LAYOUT),
    ("blocks", &blocks::LAYOUT),
    ("chunks", &chunks::LAYOUT),
    ("items", &items::LAYOUT),
    ("inventories", &inventories::LAYOUT),
    ("menu_targets", &menu_targets::LAYOUT),
    ("menu_storage", &menu_storage::LAYOUT),
    ("recipes", &recipes::LAYOUT),
    ("advancements", &advancements::LAYOUT),
    ("scheduler", &scheduler::LAYOUT),
    ("network", &network::LAYOUT),
    ("slots", &slots::LAYOUT),
    ("hosting", &hosting::LAYOUT),
    ("bedrock", &bedrock::LAYOUT),
    ("loot", &loot::LAYOUT),
    ("raids", &raids::LAYOUT),
    ("maps", &maps::LAYOUT),
    ("worldgen", &worldgen::LAYOUT),
    ("client", &client::LAYOUT),
    ("structures", &structures::LAYOUT),
    ("trim", &trim::LAYOUT),
    ("services", &services::LAYOUT),
    ("audio", &audio::LAYOUT),
    ("fakeplayers", &fakeplayers::LAYOUT),
    ("translations", &translations::LAYOUT),
];

/// A unit of one interface: its records and constants (the `declared` module of its file) and
/// its table.
macro_rules! unit {
    ($table:ident) => {
        /// This interface with its records and constants as data.
        pub const LAYOUT: $crate::layout::Abi = $crate::layout::Abi {
            major: $table::MAJOR,
            minor: $table::MINOR,
            types: declared::TYPES,
            groups: declared::GROUPS,
            consts: declared::CONSTS,
            structs: declared::STRUCTS,
            interfaces: &[$table::LAYOUT],
        };
    };
}

pub(crate) use unit;

pub(crate) use output_by_pointer;

/// The names the interface files use.
mod prelude {
    pub(crate) use core::ffi::c_void;

    #[allow(
        unused_imports,
        reason = "some are only named in the documentation of a file"
    )]
    pub(crate) use super::{
        Aabb, BlockBox, BlockPos, BlockState, Bool, ByteSink, Bytes, Ctx, DataValue, DropFn, Each,
        EventHeader, In, InOut, ItemStack, Items, ItemsMut, ItemsOut, Key, ListSink, Location, Opt,
        Owner, PluginId, Ptr, Status, Str, Text, TextOut, Uuid, Value, Vec3, WorldHandle,
        block_state, commands, data_limits, entities, face, game_mode, hand, item_stack, key,
        output_by_pointer, owner, priority, status, text_format, unit, value_tag, worlds,
    };
    pub(crate) use crate::macros::{decl, interface};
}

#[cfg(test)]
mod hybrid_extension_tests {
    /// Existing Bukkit-layer extensions keep their wire numbers when upstream adds events.
    #[test]
    fn extension_ids_are_stable_and_do_not_alias_upstream() {
        assert_eq!(super::events::gameplay_action::FLOWER_POT_MANIPULATE, 58);
        assert_eq!(super::events::gameplay_action::ARROW_BODY_COUNT, 59);
        assert_ne!(
            super::events::gameplay_action::FLOWER_POT_MANIPULATE,
            super::events::gameplay_action::ARROW_BODY_COUNT
        );
        assert_eq!(super::entities::prop::PLAYER_SPECTATOR_TARGET, 290);
        assert_eq!(
            super::trim::trim_format::SOULSHALE,
            super::trim::trim_format::HYBRID
        );
    }
}
