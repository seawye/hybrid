//! Commands: trees built like Brigadier's builders, run on the owner of their sender.
//!
//! Callbacks that use the plugin's state name the plugin type on their node
//! (`Command::<Self>::literal(..)`), so the compiler knows what `this` is.
//!
//! ```no_run
//! # use hybrid_plugin::prelude::*;
//! # struct P;
//! # impl Plugin for P { fn load(load: &mut Load<Self>) -> Result<Self> {
//! load.command(
//!     Command::literal("heal")
//!         .requires("myplugin.heal")
//!         .then(Command::argument("target", ArgType::Player).executes(|_, ctx, inv| {
//!             for player in inv.players("target") {
//!                 ctx.entity(player).set(prop::HEALTH, &Value::float(20.0))?;
//!             }
//!             Ok(1)
//!         })),
//! )?;
//! # Ok(P) } }
//! ```

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "bounds of 64-bit integer arguments travel as f64, as in Brigadier"
)]

use std::ffi::c_void;

use hybrid_abi::commands::{self as cmd, arg, node};
use hybrid_abi::{self as abi, BlockPos, ListSink, Status, Uuid, Vec3, WorldHandle, status};

use crate::ctx::Ctx;
use crate::entry::{Handover, Mode, Serialized, guard};
use crate::error::{Error, Result};
use crate::raw;
use crate::text::{Text, str};

/// The type of a command argument.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum ArgType {
    /// `true` or `false`.
    Bool,
    /// A 32-bit integer with optional bounds.
    Integer {
        /// Lower bound.
        min: Option<i32>,
        /// Upper bound.
        max: Option<i32>,
    },
    /// A 64-bit integer with optional bounds.
    Long {
        /// Lower bound.
        min: Option<i64>,
        /// Upper bound.
        max: Option<i64>,
    },
    /// A 32-bit float with optional bounds.
    Float {
        /// Lower bound.
        min: Option<f32>,
        /// Upper bound.
        max: Option<f32>,
    },
    /// A 64-bit float with optional bounds.
    Double {
        /// Lower bound.
        min: Option<f64>,
        /// Upper bound.
        max: Option<f64>,
    },
    /// One word.
    Word,
    /// A word or a quoted string.
    String,
    /// The rest of the input.
    GreedyString,
    /// One player: a name or a selector like `@p`.
    Player,
    /// Players: names or selectors like `@a`.
    Players,
    /// A block position; relative coordinates (`~ ~1 ~`) are resolved.
    BlockPos,
    /// One entity: a selector or a UUID.
    Entity,
    /// Entities: a selector or a UUID.
    Entities,
    /// A position; relative and local coordinates are resolved.
    Vec3,
    /// A rotation (yaw and pitch).
    Rotation,
    /// A resource location like `minecraft:stone`.
    Identifier,
    /// A block state with optional NBT, e.g. `oak_log[axis=x]`.
    BlockState,
    /// An item with optional components.
    ItemStack,
    /// A text component.
    Component,
    /// An SNBT compound.
    NbtCompound,
    /// A game mode.
    GameMode,
    /// A duration like `5s` in ticks.
    Time,
    /// A UUID.
    Uuid,
}

impl ArgType {
    fn encode(self) -> (u32, Option<f64>, Option<f64>) {
        match self {
            ArgType::Bool => (arg::BOOL, None, None),
            ArgType::Integer { min, max } => (arg::INTEGER, min.map(f64::from), max.map(f64::from)),
            ArgType::Long { min, max } => (arg::LONG, min.map(|v| v as f64), max.map(|v| v as f64)),
            ArgType::Float { min, max } => (arg::FLOAT, min.map(f64::from), max.map(f64::from)),
            ArgType::Double { min, max } => (arg::DOUBLE, min, max),
            ArgType::Word => (arg::WORD, None, None),
            ArgType::String => (arg::STRING, None, None),
            ArgType::GreedyString => (arg::GREEDY_STRING, None, None),
            ArgType::Player => (arg::PLAYER, None, None),
            ArgType::Players => (arg::PLAYERS, None, None),
            ArgType::BlockPos => (arg::BLOCK_POS, None, None),
            ArgType::Entity => (arg::ENTITY, None, None),
            ArgType::Entities => (arg::ENTITIES, None, None),
            ArgType::Vec3 => (arg::VEC3, None, None),
            ArgType::Rotation => (arg::ROTATION, None, None),
            ArgType::Identifier => (arg::IDENTIFIER, None, None),
            ArgType::BlockState => (arg::BLOCK_STATE, None, None),
            ArgType::ItemStack => (arg::ITEM_STACK, None, None),
            ArgType::Component => (arg::COMPONENT, None, None),
            ArgType::NbtCompound => (arg::NBT_COMPOUND, None, None),
            ArgType::GameMode => (arg::GAME_MODE, None, None),
            ArgType::Time => (arg::TIME, None, None),
            ArgType::Uuid => (arg::UUID, None, None),
        }
    }
}

type Exec<P, M> =
    dyn Fn(<M as Mode<P>>::This<'_>, &Ctx<'_>, &Invocation<'_>) -> Result<i32> + Send + Sync;
type Suggest<P, M> = dyn Fn(<M as Mode<P>>::This<'_>, &Ctx<'_>, &SuggestRequest<'_>) -> Result<Vec<String>>
    + Send
    + Sync;

enum Kind {
    Literal(String),
    Argument(String, ArgType),
}

/// A command node with its children.
pub struct Command<P, M = Serialized>
where
    M: Mode<P>,
    P: 'static,
{
    kind: Kind,
    level: u8,
    permission: Option<String>,
    executes: Option<Box<Exec<P, M>>>,
    suggests: Option<Box<Suggest<P, M>>>,
    children: Vec<Command<P, M>>,
}

impl<P: 'static, M: Mode<P>> std::fmt::Debug for Command<P, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match &self.kind {
            Kind::Literal(n) | Kind::Argument(n, _) => n,
        };
        f.debug_struct("Command")
            .field("name", name)
            .field("children", &self.children)
            .finish_non_exhaustive()
    }
}

impl<P: Send + 'static, M: Mode<P>> Command<P, M> {
    fn node(kind: Kind) -> Self {
        Command {
            kind,
            level: 0,
            permission: None,
            executes: None,
            suggests: None,
            children: Vec::new(),
        }
    }

    /// A literal word.
    pub fn literal(name: &str) -> Self {
        Command::node(Kind::Literal(name.to_owned()))
    }

    /// An argument.
    pub fn argument(name: &str, ty: ArgType) -> Self {
        Command::node(Kind::Argument(name.to_owned(), ty))
    }

    /// Adds a child node.
    #[must_use]
    pub fn then(mut self, child: Command<P, M>) -> Self {
        self.children.push(child);
        self
    }

    /// Requires an operator level (0 to 4).
    #[must_use]
    pub fn requires_level(mut self, level: u8) -> Self {
        self.level = level;
        self
    }

    /// Requires a permission node.
    #[must_use]
    pub fn requires(mut self, node: &str) -> Self {
        self.permission = Some(node.to_owned());
        self
    }

    /// Runs `f` when the command ends at this node; its value is the command's result. An
    /// error's message is sent to the sender.
    #[must_use]
    pub fn executes<F>(mut self, f: F) -> Self
    where
        F: Fn(M::This<'_>, &Ctx<'_>, &Invocation<'_>) -> Result<i32> + Send + Sync + 'static,
    {
        self.executes = Some(Box::new(f));
        self
    }

    /// Suggests values for this argument.
    #[must_use]
    pub fn suggests<F>(mut self, f: F) -> Self
    where
        F: Fn(M::This<'_>, &Ctx<'_>, &SuggestRequest<'_>) -> Result<Vec<String>>
            + Send
            + Sync
            + 'static,
    {
        self.suggests = Some(Box::new(f));
        self
    }
}

/// The callbacks of one registered tree, numbered from 1 in the nodes.
struct Tree<P: 'static, M: Mode<P>> {
    execs: Vec<Box<Exec<P, M>>>,
    suggests: Vec<Box<Suggest<P, M>>>,
}

/// Registers a tree.
pub(crate) fn register<P: Send + 'static, M: Mode<P>>(command: Command<P, M>) -> Result<()> {
    let mut names: Vec<(String, Option<String>)> = Vec::new();
    let mut nodes = Vec::new();
    let mut tree = Tree::<P, M> {
        execs: Vec::new(),
        suggests: Vec::new(),
    };
    let mut queue = vec![(cmd::node_index::ROOT, command)];
    while let Some((parent, c)) = queue.pop() {
        let index = u32::try_from(nodes.len()).map_err(|_| Error::msg("command tree too large"))?;
        let (kind, name, ty) = match c.kind {
            Kind::Literal(name) => (node::LITERAL, name, (arg::BOOL, None, None)),
            Kind::Argument(name, ty) => (node::ARGUMENT, name, ty.encode()),
        };
        let executes = c.executes.map_or(0, |f| {
            tree.execs.push(f);
            u32::try_from(tree.execs.len()).unwrap_or(0)
        });
        let suggests = c.suggests.map_or(0, |f| {
            tree.suggests.push(f);
            u32::try_from(tree.suggests.len()).unwrap_or(0)
        });
        nodes.push(cmd::CommandNode {
            parent,
            kind,
            name: abi::Str::EMPTY,
            arg_type: ty.0,
            has_min: u32::from(ty.1.is_some()),
            min: ty.1.unwrap_or(0.0),
            has_max: u32::from(ty.2.is_some()),
            max: ty.2.unwrap_or(0.0),
            level: u32::from(c.level),
            permission: abi::Str::EMPTY,
            executes,
            suggests,
        });
        names.push((name, c.permission));
        for child in c.children.into_iter().rev() {
            queue.push((index, child));
        }
    }
    for (node, (name, permission)) in nodes.iter_mut().zip(&names) {
        node.name = abi::Str::new(name);
        node.permission = permission.as_deref().map_or(abi::Str::EMPTY, abi::Str::new);
    }
    // Kept by the host for good once accepted: command trees are never removed.
    let user = Handover::new(tree);
    let spec = cmd::CommandSpec {
        size: hybrid_abi::size_of::<cmd::CommandSpec>(),
        nodes: abi::Items::new(&nodes),
        execute: execute::<P, M>,
        suggest: Some(suggest::<P, M>),
        user: user.user(),
        flags: 0,
    };
    user.settle(raw::commands::add(&spec))
}

unsafe extern "C" fn execute<P: Send + 'static, M: Mode<P>>(
    user: *mut c_void,
    ctx: abi::Ctx,
    invocation: *const cmd::CommandInvocation,
    result: *mut i32,
) -> Status {
    guard(|| {
        // SAFETY: the host passes records valid for the call; `user` is this tree.
        let (tree, raw, result) = unsafe {
            (
                &*user.cast::<Tree<P, M>>(),
                invocation.as_ref(),
                result.as_mut(),
            )
        };
        let (Some(raw), Some(result)) = (raw, result) else {
            return status::INVALID_ARGUMENT;
        };
        let invocation = Invocation { raw };
        let ctx = Ctx::new(ctx);
        let index = usize::try_from(raw.command).unwrap_or(0);
        let Some(f) = index.checked_sub(1).and_then(|i| tree.execs.get(i)) else {
            return status::NOT_FOUND;
        };
        match M::with(|this| f(this, &ctx, &invocation)) {
            Some(Ok(value)) => {
                *result = value;
                status::OK
            }
            Some(Err(e)) => {
                let message = e.message().map_or_else(|| e.to_string(), str::to_owned);
                let _ = invocation.reply(&Text::plain(message));
                *result = 0;
                status::OK
            }
            None => status::WRONG_PHASE,
        }
    })
}

unsafe extern "C" fn suggest<P: Send + 'static, M: Mode<P>>(
    user: *mut c_void,
    ctx: abi::Ctx,
    request: *const cmd::SuggestRequest,
    sink: *const ListSink<abi::Str>,
) -> Status {
    guard(|| {
        // SAFETY: the host passes records valid for the call; `user` is this tree.
        let (tree, Some(sink)) = (unsafe { (&*user.cast::<Tree<P, M>>(), sink.as_ref()) }) else {
            return status::INVALID_ARGUMENT;
        };
        // SAFETY: the first field is the record size. Only borrow fields within that
        // size, never the extended record itself on hosts before 1.6.
        let (index, request) = unsafe {
            let raw = request;
            let size = raw.cast::<u32>().as_ref().copied().unwrap_or(0) as usize;
            if size < std::mem::offset_of!(cmd::SuggestRequest, has_rotation) {
                return status::INVALID_ARGUMENT;
            }
            let rotation = (size >= size_of::<cmd::SuggestRequest>() && (*raw).has_rotation != 0)
                .then(|| ((*raw).yaw, (*raw).pitch));
            (
                usize::try_from((*raw).provider).unwrap_or(0),
                SuggestRequest {
                    sender: (*raw).sender,
                    remaining: str((*raw).remaining),
                    args: (*raw).args,
                    rotation,
                },
            )
        };
        let ctx = Ctx::new(ctx);
        let Some(f) = index.checked_sub(1).and_then(|i| tree.suggests.get(i)) else {
            return status::NOT_FOUND;
        };
        let list = M::with(|this| f(this, &ctx, &request));
        for s in list.and_then(Result::ok).unwrap_or_default() {
            let s = abi::Str::new(&s);
            // SAFETY: the host's sink is valid for the call and copies the string.
            unsafe { (sink.push)(sink.state, &raw const s) };
        }
        status::OK
    })
}

/// Who runs a command.
#[derive(Clone, Copy, Debug)]
pub enum Sender {
    /// The console.
    Console,
    /// A player.
    Player(Uuid),
    /// A command block at a position.
    CommandBlock(WorldHandle, Vec3),
    /// An entity (`/execute as`).
    Entity(Uuid),
}

/// The arguments of a command.
trait Args {
    fn raw_args(&self) -> abi::Items<cmd::CommandArg>;
    fn raw_sender(&self) -> *const cmd::Sender;

    fn find(&self, name: &str) -> Option<&cmd::CommandArg> {
        let items = self.raw_args();
        // They are `size` bytes apart (a newer host's records are longer); none when the host's
        // records are shorter than this SDK's.
        let stride = if items.len == 0 {
            0
        } else {
            // SAFETY: the host's array of `len` records is valid for the call.
            unsafe { (*items.ptr).size as usize }
        };
        let len = if stride >= size_of::<cmd::CommandArg>()
            && stride.is_multiple_of(align_of::<cmd::CommandArg>())
        {
            items.len
        } else {
            0
        };
        (0..len)
            // SAFETY: element `i` starts `i * stride` bytes in; it and its name are valid for
            // the call.
            .map(|i| unsafe { &*items.ptr.byte_add(i * stride) })
            // SAFETY: the host's names are valid for the call.
            .find(|a| unsafe { str(a.name) } == name)
    }

    /// The sender; an unknown one (the console's rights) when the host's record is too short.
    fn sender_record(&self) -> cmd::Sender {
        let raw = self.raw_sender();
        // SAFETY: the host's record is valid for the call; its size is read first.
        match unsafe { raw.as_ref() } {
            Some(s) if s.size as usize >= size_of::<cmd::Sender>() => *s,
            _ => cmd::Sender {
                size: abi::size_of::<cmd::Sender>(),
                kind: cmd::sender::CONSOLE,
                entity: Uuid::from_u128(0),
                world: WorldHandle::NONE,
                pos: Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
            },
        }
    }
}

macro_rules! args_api {
    ($t:ident) => {
        impl $t<'_> {
            /// A `Bool` argument.
            pub fn bool(&self, name: &str) -> Option<bool> {
                self.find(name).map(|a| a.integer != 0)
            }

            /// An integer argument (`Integer`, `Long`, `Time`).
            pub fn int(&self, name: &str) -> Option<i64> {
                self.find(name).map(|a| a.integer)
            }

            /// A floating point argument (`Float`, `Double`).
            pub fn float(&self, name: &str) -> Option<f64> {
                self.find(name).map(|a| a.number)
            }

            /// A text argument (words, strings, identifiers, states, items, components, SNBT,
            /// game modes, UUIDs) as typed.
            pub fn string(&self, name: &str) -> Option<&str> {
                // SAFETY: the host's strings are valid for the call.
                self.find(name).map(|a| unsafe { str(a.text) })
            }

            /// The players of a `Player` or `Players` argument.
            pub fn players(&self, name: &str) -> Vec<Uuid> {
                self.entities(name)
            }

            /// The entities of an `Entity` or `Entities` argument.
            pub fn entities(&self, name: &str) -> Vec<Uuid> {
                self.find(name)
                    // SAFETY: the host's list is valid for the call.
                    .map(|a| unsafe { a.entities.as_slice() }.to_vec())
                    .unwrap_or_default()
            }

            /// A `BlockPos` argument.
            pub fn block_pos(&self, name: &str) -> Option<BlockPos> {
                self.find(name).map(|a| a.pos)
            }

            /// A `Vec3` argument, or a `Rotation` as (yaw, pitch, 0).
            pub fn vec3(&self, name: &str) -> Option<Vec3> {
                self.find(name).map(|a| a.vec)
            }

            /// Who runs the command.
            pub fn sender(&self) -> Sender {
                let s = self.sender_record();
                match s.kind {
                    cmd::sender::PLAYER => Sender::Player(s.entity),
                    cmd::sender::COMMAND_BLOCK => Sender::CommandBlock(s.world, s.pos),
                    cmd::sender::ENTITY => Sender::Entity(s.entity),
                    _ => Sender::Console,
                }
            }

            /// The sender's world, when it has one.
            pub fn world(&self) -> Option<WorldHandle> {
                let w = self.sender_record().world;
                (w.index != WorldHandle::NONE.index).then_some(w)
            }

            /// The sender's position.
            pub fn position(&self) -> Vec3 {
                self.sender_record().pos
            }
        }
    };
}

/// A command being run.
#[derive(Debug)]
pub struct Invocation<'a> {
    raw: &'a cmd::CommandInvocation,
}

impl Args for Invocation<'_> {
    fn raw_args(&self) -> abi::Items<cmd::CommandArg> {
        self.raw.args
    }

    fn raw_sender(&self) -> *const cmd::Sender {
        self.raw.sender
    }
}

args_api!(Invocation);

impl Invocation<'_> {
    /// The command line as typed, without `/`.
    pub fn line(&self) -> &str {
        // SAFETY: the host's string is valid for the call.
        unsafe { str(self.raw.line) }
    }

    /// The player who runs it, or an error for other senders.
    pub fn player(&self) -> Result<crate::Player> {
        match self.sender() {
            Sender::Player(uuid) => Ok(crate::Player::new(uuid)),
            _ => Err(Error::msg("only players can do that")),
        }
    }

    /// Sends a text to the sender (the console logs it).
    pub fn reply(&self, text: &Text) -> Result<()> {
        if let Sender::Player(uuid) = self.sender() {
            raw::players::send_message(uuid, text)
        } else {
            raw::log(abi::log_level::INFO, &text.plain_text());
            Ok(())
        }
    }
}

/// A request for suggestions.
#[derive(Debug)]
pub struct SuggestRequest<'a> {
    sender: *const cmd::Sender,
    remaining: &'a str,
    args: abi::Items<cmd::CommandArg>,
    rotation: Option<(f32, f32)>,
}

impl Args for SuggestRequest<'_> {
    fn raw_args(&self) -> abi::Items<cmd::CommandArg> {
        self.args
    }

    fn raw_sender(&self) -> *const cmd::Sender {
        self.sender
    }
}

args_api!(SuggestRequest);

impl SuggestRequest<'_> {
    /// What the sender typed for this argument so far.
    pub fn remaining(&self) -> &str {
        self.remaining
    }

    /// The command source's yaw and pitch in degrees, when supplied by the host.
    pub fn rotation(&self) -> Option<(f32, f32)> {
        self.rotation
    }
}

/// Runs a command line as the console.
pub fn run_console(line: &str) -> Result<()> {
    raw::commands::run_console(line)
}

/// Sends a player its command tree again (after its permissions changed).
pub fn update(player: Uuid) -> Result<()> {
    raw::commands::update(player)
}
