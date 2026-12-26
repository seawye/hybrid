//! The host side of the plugin ABI ([`hybrid_abi`]).
//!
//! Every interface of the definition has a module here; [`generate::host_interface!`] generates its
//! traits, C functions and table from the definition. The server implements the `*Global`
//! traits ([`Server`]) and, per world, the `*Read` and `*Write` traits ([`WorldRead`],
//! [`World`]); the host implements the `*Host` traits on [`HostCall`]. The root table
//! ([`root`]) hands the tables out by name and version.

use std::borrow::Cow;
use std::sync::Arc;

use hybrid_abi::{self as abi, BlockPos, PluginId, Status, Uuid, WorldHandle, status};

use crate::context::{CallCtx, ctx};
use crate::{Inner, Plugin};

pub(crate) mod effects;
pub mod generate;
pub(crate) mod root;
pub(crate) mod route;

pub(crate) use route::{on_owner, on_owner_or_queue};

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
pub mod entities;
pub mod events;
pub mod fakeplayers;
pub mod hosting;
pub mod inventories;
pub mod items;
pub mod keys;
pub mod lifecycle;
pub mod loot;
pub mod maps;
pub mod menu_storage;
pub mod menu_targets;
pub mod network;
pub mod persistent;
pub mod players;
pub mod raids;
pub mod recipes;
pub mod scheduler;
pub mod scoreboard;
pub mod server;
pub mod services;
pub mod slots;
pub mod structures;
pub mod translations;
pub mod trim;
pub mod worldgen;
pub mod worlds;
pub mod write_behind;

pub use advancements::{AdvancementsGlobal, AdvancementsRead};
pub use ai::{AiRead, AiWrite};
pub use bedrock::BedrockGlobal;
pub use blocks::{BlocksGlobal, BlocksRead, BlocksWrite};
pub use bossbars::{BossBarsGlobal, BossBarsRead, BossBarsWrite};
pub use chunks::{ChunksGlobal, ChunksRead, ChunksWrite};
pub use client::ClientGlobal;
pub use commands::{CommandsGlobal, CommandsWrite};
pub use data::DataGlobal;
pub use entities::{EntitiesGlobal, EntitiesRead, EntitiesWrite};
pub use fakeplayers::FakePlayersWorld;
pub use hosting::HostingGlobal;
pub use inventories::{InventoriesGlobal, InventoriesRead, InventoriesWrite};
pub use items::ItemsGlobal;
pub use loot::LootRead;
pub use maps::MapsGlobal;
pub use menu_storage::{MenuStorageGlobal, MenuStorageWrite};
pub use menu_targets::{MenuTargetsRead, MenuTargetsWrite};
pub use network::NetworkGlobal;
pub use players::{PlayersGlobal, PlayersRead, PlayersWrite};
pub use raids::{RaidsRead, RaidsWrite};
pub use recipes::{RecipesGlobal, RecipesRead, RecipesWrite};
pub use scheduler::SchedulerGlobal;
pub use scoreboard::ScoreboardGlobal;
pub use server::ServerGlobal;
pub use structures::{StructuresGlobal, StructuresRead, StructuresWrite};
pub use trim::TrimGlobal;
pub use worldgen::{StructureDecision, StructureHook, StructurePart, StructureTransformers};
pub use worlds::{WorldsGlobal, WorldsRead, WorldsWrite};

/// Why a host function failed: a status code and a message for `last_error`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// One of [`status`].
    pub code: Status,
    message: Cow<'static, str>,
}

impl Error {
    /// An error with a message.
    pub fn new(code: Status, message: impl Into<Cow<'static, str>>) -> Error {
        Error {
            code,
            message: message.into(),
        }
    }

    /// An error with only a code.
    pub const fn code(code: Status) -> Error {
        Error {
            code,
            message: Cow::Borrowed(""),
        }
    }

    /// The function is not supported here.
    pub const fn unsupported() -> Error {
        Error::code(status::UNSUPPORTED)
    }

    /// Something named does not exist.
    pub fn not_found(what: impl Into<Cow<'static, str>>) -> Error {
        Error::new(status::NOT_FOUND, what)
    }

    /// An argument is wrong.
    pub fn invalid(why: impl Into<Cow<'static, str>>) -> Error {
        Error::new(status::INVALID_ARGUMENT, why)
    }

    /// The context does not own the subject.
    pub const fn wrong_owner() -> Error {
        Error::code(status::WRONG_OWNER)
    }

    /// Not possible in this phase (no server yet, a stale context).
    pub const fn wrong_phase() -> Error {
        Error::code(status::WRONG_PHASE)
    }

    /// The message, or a description of the code when there is none.
    pub fn message(&self) -> &str {
        if !self.message.is_empty() {
            return &self.message;
        }
        match self.code {
            status::UNSUPPORTED => "not supported",
            status::NOT_FOUND => "not found",
            status::WRONG_OWNER => "the context does not own the subject",
            status::INVALID_ARGUMENT => "invalid argument",
            status::WRONG_PHASE => "not possible in this phase",
            status::DISABLED => "the plugin is disabled",
            status::NOT_LOADED => "not loaded",
            status::LIMIT => "a limit was exceeded",
            status::BUFFER_TOO_SMALL => "the buffer is too small",
            status::DENIED => "denied",
            _ => "failed",
        }
    }
}

impl From<Status> for Error {
    fn from(code: Status) -> Error {
        Error::code(code)
    }
}

/// The result of a host function.
pub type Result<T> = std::result::Result<T, Error>;

/// Who calls a `[global]` function: a plugin, or the server itself.
#[derive(Clone, Copy, Debug)]
pub struct Caller<'a> {
    plugin: Option<&'a Plugin>,
}

impl<'a> Caller<'a> {
    /// The caller `plugin`.
    pub(crate) fn new(plugin: &'a Plugin) -> Self {
        Caller {
            plugin: Some(plugin),
        }
    }
}

impl Caller<'static> {
    /// The server itself (its own calls, tests): its id is [`Caller::SERVER`].
    pub const fn server() -> Self {
        Caller { plugin: None }
    }
}

impl Caller<'_> {
    /// The id of [`Caller::server`].
    pub const SERVER: &'static str = "hybrid";

    /// The plugin's id (its name in `plugin.toml`), [`Caller::SERVER`] for the server.
    pub fn id(&self) -> &str {
        self.plugin.map_or(Self::SERVER, |p| p.id())
    }

    /// The calling plugin, `None` for the server.
    pub(crate) fn plugin(&self) -> Option<&Plugin> {
        self.plugin
    }

    /// Whether the caller is a child plugin: one another plugin runs in a sandbox.
    pub fn sandboxed(&self) -> bool {
        self.plugin.is_some_and(|p| p.parent.is_some())
    }

    /// The plugin's number, unique among the plugins of this run; 0 for the server.
    pub fn number(&self) -> u32 {
        self.plugin.map_or(0, |p| p.abi_id)
    }

    /// Whether the calling thread may wait for slow work such as a request to a service: one
    /// outside plugin callbacks (a plugin's own thread) or a background task's.
    pub fn may_wait(&self) -> bool {
        !crate::crash::in_plugin_call() || crate::scheduler::in_background()
    }
}

/// The subject of an owner-bound function: what the calling context must own.
#[derive(Clone, Copy, Debug)]
pub enum Subject {
    /// A world as a whole.
    World(WorldHandle),
    /// A block of a world.
    Block(WorldHandle, BlockPos),
    /// An entity (players too), wherever it is.
    Entity(Uuid),
    /// Something no world owns (a container of `create_container`): every context may use
    /// it; a context of several worlds uses it on its first.
    Any,
}

impl From<WorldHandle> for Subject {
    fn from(world: WorldHandle) -> Subject {
        Subject::World(world)
    }
}

impl From<(WorldHandle, BlockPos)> for Subject {
    fn from((world, pos): (WorldHandle, BlockPos)) -> Subject {
        Subject::Block(world, pos)
    }
}

impl From<Uuid> for Subject {
    fn from(entity: Uuid) -> Subject {
        Subject::Entity(entity)
    }
}

/// The owner of a [`abi::inventories::Holder`]: its entity, its block or, for a container
/// (and a kind the function then refuses), any.
impl From<&abi::inventories::Holder> for Subject {
    fn from(holder: &abi::inventories::Holder) -> Subject {
        use abi::inventories::holder;
        match holder.kind {
            holder::ENTITY | holder::MENU => Subject::Entity(holder.entity),
            holder::BLOCK | holder::BLOCK_ENTITY => Subject::Block(holder.world, holder.pos),
            _ => Subject::Any,
        }
    }
}

/// What a world tells about itself for the owner checks.
pub trait Owned {
    /// The world's handle.
    fn handle(&self) -> WorldHandle;
    /// Whether this world owns `subject` now.
    fn owns(&self, subject: &Subject) -> bool;
    /// Whether this world owns the entity `subject` only through the inventory its hook site
    /// lends, its entities not having it (a player between worlds): only the reads of that
    /// inventory answer here, the entity's other reads belong elsewhere.
    fn owns_inventory_only(&self, _subject: &Subject) -> bool {
        false
    }
    /// The answer of a `[write]` function this world does not implement: `UNSUPPORTED`; a
    /// view that cannot write (a read-only view of a ticking world) answers `WRONG_OWNER`.
    fn missing_write(&self) -> Error {
        Error::unsupported()
    }
    /// Runs `visitor` with a read-only view of `subject` in another world as that world ended
    /// its last tick, when this world can tell (a player of another world): what a callback
    /// that holds only its own world reads of the others, as on Paper when the other world
    /// ticked before. Nothing runs when it cannot tell.
    fn last_tick(&self, _subject: &Subject, _visitor: &mut dyn FnMut(&mut dyn World)) {}
    /// Whether this view answers for a player travelling between worlds ([`Self::last_tick`]):
    /// in no world, it misses no write a callback made into one.
    fn between_worlds(&self) -> bool {
        false
    }
    /// The queue of writes this world takes behind ([`write_behind`]): a view of a step that
    /// lends the world read-only has it; a world lent whole, which writes at once, has none.
    fn write_behind(&self) -> Option<&write_behind::WriteBehind> {
        None
    }
    /// The stamp of what a taking write takes, as it is now (an entity's identity and
    /// generation, a slot's contents, a block's state); `None` when this world cannot tell.
    fn stamp(&self, _take: &write_behind::Take) -> Option<u64> {
        None
    }
    /// The stamp of an item stack's contents, as [`Self::stamp`] gives a slot holding it;
    /// `None` when this world cannot tell.
    fn stack_stamp(&self, _stack: abi::ItemStack) -> Option<u64> {
        None
    }
    /// The UUID of an entity a queued spawn adds, drawn now as the world draws a new entity's;
    /// `None` when this world queues no spawn.
    fn new_uuid(&self) -> Option<Uuid> {
        None
    }
    /// The state a block of state `state` becomes when it is destroyed (the fluid it holds, as
    /// a block); `None` when this world queues no destroy.
    fn destroyed(&self, _state: abi::BlockState) -> Option<abi::BlockState> {
        None
    }
    /// Whether a block of state `state` dispenses (a dispenser or dropper); `None` when this
    /// world queues no dispense.
    fn dispenses(&self, _state: abi::BlockState) -> Option<bool> {
        None
    }
    /// `worlds.strike_lightning` of a queued strike, whose bolt gets the UUID the strike gave
    /// out; `missing_write` where the world cannot strike.
    fn strike_lightning_as(&mut self, _pos: abi::Vec3, _flags: u32, _uuid: Uuid) -> Result<Uuid> {
        Err(self.missing_write())
    }
}

macro_rules! super_traits {
    ($(#[$m:meta])* $name:ident: $($t:path),+) => {
        $(#[$m])*
        pub trait $name: $($t +)+ {}
        impl<T: $($t +)+ ?Sized> $name for T {}
    };
}

super_traits! {
    /// The `[global]` functions of every interface, answered by the server from any thread.
    Server: Send, Sync, AdvancementsGlobal, BedrockGlobal, BlocksGlobal, BossBarsGlobal,
        ChunksGlobal, ClientGlobal, CommandsGlobal, DataGlobal, EntitiesGlobal, HostingGlobal, InventoriesGlobal, ItemsGlobal, MenuStorageGlobal,
        MapsGlobal, NetworkGlobal, PlayersGlobal, RecipesGlobal, SchedulerGlobal, ScoreboardGlobal,
        ServerGlobal, StructuresGlobal, TrimGlobal, WorldsGlobal, WorldHandles
}

super_traits! {
    /// The `[read]` functions of every interface, answered by a world (or a read-only view of
    /// it while it ticks).
    WorldRead: Owned, AdvancementsRead, AiRead, BlocksRead, BossBarsRead, ChunksRead, EntitiesRead, InventoriesRead, MenuTargetsRead,
        LootRead, PlayersRead, RaidsRead, RecipesRead, StructuresRead, WorldsRead
}

super_traits! {
    /// Every owner-bound function, answered by a world its owner lends for a callback.
    World: WorldRead, AiWrite, BlocksWrite, BossBarsWrite, ChunksWrite, EntitiesWrite, InventoriesWrite, MenuStorageWrite, MenuTargetsWrite,
        CommandsWrite, FakePlayersWorld, PlayersWrite, RaidsWrite, RecipesWrite, StructuresWrite, WorldsWrite
}

/// The id of the plugin whose owner-bound call runs on this thread (the caller of a
/// `[read]` or `[write]` function, which gets no [`Caller`]); `None` outside such a call.
pub fn calling_plugin_id() -> Option<String> {
    let id = crate::context::calling_plugin()?;
    let (_, plugin) = crate::Inner::resolve(id)?;
    Some(plugin.id().to_owned())
}

/// The number of the plugin of [`calling_plugin_id`]; `None` outside such a call.
pub fn calling_plugin_number() -> Option<u32> {
    let id = crate::context::calling_plugin()?;
    let (_, plugin) = crate::Inner::resolve(id)?;
    Some(plugin.local)
}

/// A call of a `[host]` function: the host and the calling plugin.
#[derive(Debug)]
pub(crate) struct HostCall<'a> {
    pub(crate) inner: &'a Arc<Inner>,
    pub(crate) plugin: &'a Arc<Plugin>,
}

/// World handles for the host's own records (commands), which know worlds
/// by index only.
pub trait WorldHandles {
    /// The current handle of the world with index `index`; `None` when there is none.
    fn current_handle(&self, index: u32) -> Option<WorldHandle>;
}

/// The current handle of the world with index `index`; generation 0 when there is no such world
/// (refused as unknown wherever it is used).
pub(crate) fn world_handle(server: &dyn Server, index: u32) -> WorldHandle {
    server.current_handle(index).unwrap_or(WorldHandle {
        index,
        generation: 0,
    })
}

fn resolve(id: PluginId) -> Result<(Arc<Inner>, Arc<Plugin>)> {
    Inner::resolve(id).ok_or_else(|| Error::invalid("unknown plugin id"))
}

/// Counts a call that may change what a session replay compares ([`effects`]) as a `[write]`
/// call of the plugin.
fn note_change(plugin: &Plugin, changes: bool) {
    if changes {
        plugin
            .writes
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Runs a `[global]` function on the server; `changes`: it may change what a session replay
/// compares ([`effects::changes`]).
pub(crate) fn global(
    id: PluginId,
    changes: bool,
    f: impl FnOnce(&dyn Server, &Caller<'_>) -> Result<()>,
) -> Result<()> {
    let (inner, plugin) = resolve(id)?;
    note_change(&plugin, changes);
    if let Some(server) = inner.server() {
        return f(server.api(), &Caller::new(&plugin));
    }
    let early = inner.early_server().ok_or_else(Error::wrong_phase)?;
    f(early.api(), &Caller::new(&plugin)).map_err(|e| {
        if e.code == status::UNSUPPORTED {
            Error::wrong_phase()
        } else {
            e
        }
    })
}

/// Runs a `[host]` function; `changes` as for [`global`].
pub(crate) fn host(
    id: PluginId,
    changes: bool,
    f: impl FnOnce(&HostCall<'_>) -> Result<()>,
) -> Result<()> {
    let (inner, plugin) = resolve(id)?;
    note_change(&plugin, changes);
    f(&HostCall {
        inner: &inner,
        plugin: &plugin,
    })
}

/// Runs a `[host]` function that takes the callback's context.
pub(crate) fn host_ctx(
    raw: abi::Ctx,
    changes: bool,
    f: impl FnOnce(&HostCall<'_>, &mut CallCtx<'_, '_>) -> Result<()>,
) -> Result<()> {
    with_context(raw, |ctx| {
        let (inner, plugin) = resolve(ctx.plugin.abi_id)?;
        note_change(&plugin, changes);
        f(
            &HostCall {
                inner: &inner,
                plugin: &plugin,
            },
            ctx,
        )
    })
}

/// Runs a `[read]` function from what the world of `subject` publishes when it answers there,
/// else on the world that owns it ([`route::read_published_first`]).
pub(crate) fn read_published_first(
    raw: abi::Ctx,
    subject: Subject,
    mut f: impl FnMut(&dyn WorldRead) -> Result<()>,
) -> Result<()> {
    with_context(raw, |ctx| {
        route::read_published_first(ctx, &subject, |world| f(world))
    })
}

/// Runs a `[read]` function on the world that owns `subject`.
pub(crate) fn read(
    raw: abi::Ctx,
    subject: Subject,
    f: impl FnMut(&dyn WorldRead) -> Result<()>,
) -> Result<()> {
    with_context(raw, |ctx| read_in(ctx, &subject, f))
}

/// [`read`] with the context taken.
pub(crate) fn read_in(
    ctx: &mut CallCtx<'_, '_>,
    subject: &Subject,
    mut f: impl FnMut(&dyn WorldRead) -> Result<()>,
) -> Result<()> {
    route::read_on_owner(ctx, subject, |world| f(world))
}

/// Runs a `[read]` function of an inventory on the world that owns its holder `subject`, also
/// on one that owns only that inventory ([`Owned::owns_inventory_only`]).
pub(crate) fn read_inventory(
    raw: abi::Ctx,
    subject: Subject,
    f: impl FnMut(&dyn WorldRead) -> Result<()>,
) -> Result<()> {
    with_context(raw, |ctx| read_inventory_in(ctx, &subject, f))
}

/// [`read_inventory`] with the context taken.
pub(crate) fn read_inventory_in(
    ctx: &mut CallCtx<'_, '_>,
    subject: &Subject,
    mut f: impl FnMut(&dyn WorldRead) -> Result<()>,
) -> Result<()> {
    route::read_inventory_on_owner(ctx, subject, |world| f(world))
}

/// Runs a `[write]` function on the world that owns `subject`, counted as a `[write]` call of
/// the plugin. When the calling context's view of its own world cannot make it now, it waits
/// for the world's next apply point ([`write_behind`]): `queue` copies its arguments and
/// answers as the write will.
pub(crate) fn write_or_queue<R>(
    raw: abi::Ctx,
    subject: Subject,
    f: impl FnMut(&mut dyn World) -> Result<R>,
    queue: impl FnOnce(&write_behind::keep::CallArgs, &dyn World) -> Result<(R, write_behind::Queued)>,
    out: impl FnOnce(R) -> Result<()>,
) -> Result<()> {
    with_context(raw, |ctx| {
        ctx.plugin
            .writes
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        on_owner_or_queue(ctx, &subject, f, queue).and_then(out)
    })
}

/// Runs a `[write]` function on the world that owns `subject`, counted as a `[write]` call of
/// the plugin.
pub(crate) fn write(
    raw: abi::Ctx,
    subject: Subject,
    f: impl FnMut(&mut dyn World) -> Result<()>,
) -> Result<()> {
    with_context(raw, |ctx| {
        ctx.plugin
            .writes
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        on_owner(ctx, &subject, f)
    })
}

/// Runs `f` with the context `raw` names: a running callback's, or this thread's outside every
/// callback (`thread_ctx`); `WRONG_PHASE` for any other.
pub(crate) fn with_context(
    raw: abi::Ctx,
    f: impl FnOnce(&mut CallCtx<'_, '_>) -> Result<()>,
) -> Result<()> {
    // SAFETY: checked against the contexts of this thread's running callbacks.
    if let Some(mut ctx) = unsafe { ctx(raw) } {
        return f(&mut ctx);
    }
    let plugin = crate::context::thread_plugin(raw).ok_or_else(Error::wrong_phase)?;
    crate::context::calling_from_thread(&plugin, f)
}

/// A string field of a record a plugin passed; refused unless UTF-8.
///
/// # Safety
/// `s` points to `len` readable bytes valid for the call, or `len` is 0.
pub unsafe fn record_str<'a>(s: abi::Str) -> Result<&'a str> {
    // SAFETY: guaranteed by the caller.
    unsafe { generate::str_arg(s) }
}

/// A text field of a record a plugin passed.
///
/// # Safety
/// As [`record_str`].
pub unsafe fn record_text<'a>(t: abi::Text) -> Result<crate::Text<'a>> {
    // SAFETY: guaranteed by the caller.
    unsafe { generate::text_arg(t) }
}
