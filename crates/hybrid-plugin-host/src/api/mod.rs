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

pub mod advancements;
pub mod ai;
pub mod bedrock;
pub mod blocks;
pub mod bossbars;
pub mod chunks;
pub mod client;
pub mod commands;
pub mod data;
pub mod entities;
pub mod events;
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
pub mod trim;
pub mod worldgen;
pub mod worlds;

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

/// One map shared by the tasks of a world barrier, queried with live positions.
pub type RegionMap = std::rc::Rc<dyn Fn(BlockPos) -> Option<(i32, i32)>>;

/// Membership in the connected component at callback entry.
pub type RegionFilter = Box<dyn Fn(BlockPos) -> bool>;

/// What a world tells about itself for the owner checks.
pub trait Owned {
    /// The world's handle.
    fn handle(&self) -> WorldHandle;
    /// Whether this world owns `subject` now.
    fn owns(&self, subject: &Subject) -> bool;
    /// Per-world scheduling has no additional block restriction.
    fn region_map(&self) -> Option<RegionMap> {
        None
    }
    /// Resolve live positions on each access, including after a teleport.
    fn entity_position(&self, _id: Uuid) -> Option<BlockPos> {
        None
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
        CommandsWrite, PlayersWrite, RaidsWrite, RecipesWrite, StructuresWrite, WorldsWrite
}

/// The id of the plugin whose owner-bound call runs on this thread (the caller of a
/// `[read]` or `[write]` function, which gets no [`Caller`]); `None` outside such a call.
pub fn calling_plugin_id() -> Option<String> {
    let id = crate::context::calling_plugin()?;
    let (_, plugin) = crate::Inner::resolve(id)?;
    Some(plugin.id().to_owned())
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

/// Runs a `[read]` function on the world that owns `subject`.
pub(crate) fn read(
    raw: abi::Ctx,
    subject: Subject,
    f: impl FnOnce(&dyn WorldRead) -> Result<()>,
) -> Result<()> {
    on_world(raw, subject, false, |world| f(world))
}

/// Runs a `[write]` function on the world that owns `subject`.
pub(crate) fn write(
    raw: abi::Ctx,
    subject: Subject,
    f: impl FnOnce(&mut dyn World) -> Result<()>,
) -> Result<()> {
    on_world(raw, subject, true, f)
}

/// Runs `f` on the world that owns `subject`; `write` counts the call as a `[write]` call of
/// the plugin.
fn on_world(
    raw: abi::Ctx,
    subject: Subject,
    write: bool,
    f: impl FnOnce(&mut dyn World) -> Result<()>,
) -> Result<()> {
    with_context(raw, |ctx| {
        if write {
            ctx.plugin
                .writes
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        on_owner(ctx, &subject, write, f)
    })
}

fn with_context(raw: abi::Ctx, f: impl FnOnce(&mut CallCtx<'_, '_>) -> Result<()>) -> Result<()> {
    // SAFETY: checked against the contexts of this thread's running callbacks.
    let mut ctx = unsafe { ctx(raw) }.ok_or_else(Error::wrong_phase)?;
    f(&mut ctx)
}

fn check_region(
    contains: &dyn Fn(BlockPos) -> bool,
    subject: &Subject,
    write: bool,
    position: impl FnOnce(Uuid) -> Option<BlockPos>,
) -> Result<()> {
    let allowed = match *subject {
        Subject::Block(_, pos) => contains(pos),
        Subject::Entity(id) => position(id).is_some_and(contains),
        Subject::World(_) => !write,
        Subject::Any => true,
    };
    allowed.then_some(()).ok_or_else(Error::wrong_owner)
}

#[test]
fn region_access_follows_entity_and_refuses_foreign_writes() {
    let pos = |x| BlockPos { x, y: 0, z: 0 };
    let here = |p: BlockPos| p.x < 0;
    let entity = Subject::Entity(Uuid::from_u128(1));
    assert!(check_region(&here, &entity, true, |_| Some(pos(-1))).is_ok());
    for subject in [
        entity,
        Subject::Block(WorldHandle::NONE, pos(1)),
        Subject::World(WorldHandle::NONE),
    ] {
        assert_eq!(
            check_region(&here, &subject, true, |_| Some(pos(1)))
                .unwrap_err()
                .code,
            abi::status::WRONG_OWNER
        );
    }
}

/// Runs `f` on the world of a context that owns `subject`.
pub(crate) fn on_owner<R>(
    ctx: &mut CallCtx<'_, '_>,
    subject: &Subject,
    write: bool,
    f: impl FnOnce(&mut dyn World) -> Result<R>,
) -> Result<R> {
    if let Some(world) = ctx.world.as_deref_mut() {
        if let Some(filter) = &ctx.filter {
            if !world.owns(subject) {
                return Err(Error::wrong_owner());
            }
            check_region(filter.as_ref(), subject, write, |id| {
                world.entity_position(id)
            })?;
            return f(world);
        }
        if world.owns(subject) {
            return f(world);
        }
        if !matches!(subject, Subject::Entity(_))
            && (write || !matches!(subject, Subject::World(_)))
        {
            return Err(Error::wrong_owner());
        }
        let mut call = Some(f);
        let mut result = Err(Error::wrong_owner());
        crate::context::visit_peer(subject, &mut |other| {
            if other.owns(subject)
                && let Some(call) = call.take()
            {
                result = call(other);
            }
        });
        if !write && call.is_some() {
            // The other world ticks: its state as it ended its last tick. What that view
            // cannot answer belongs to its owner.
            world.last_tick(subject, &mut |other| {
                if let Some(call) = call.take() {
                    result = call(other).map_err(|e| {
                        if e.code == status::UNSUPPORTED {
                            Error::wrong_owner()
                        } else {
                            e
                        }
                    });
                }
            });
        }
        return result;
    }
    let worlds = ctx.worlds.as_deref_mut().ok_or_else(Error::wrong_owner)?;
    let index = match *subject {
        Subject::World(world) | Subject::Block(world, _) => world.index,
        Subject::Any => 0,
        Subject::Entity(entity) => worlds
            .entity_world(entity.to_u128())
            .ok_or_else(|| Error::not_found("no loaded world holds the entity"))?,
    };
    let mut f = Some(f);
    let mut result = Err(Error::not_found("the world is not loaded"));
    worlds.with_world(index, &mut |world| {
        if let Some(f) = f.take() {
            result = if world.owns(subject) {
                f(world)
            } else {
                Err(Error::not_found("the world does not hold the subject"))
            };
        }
        status::OK
    });
    result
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
