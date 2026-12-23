//! Plugin commands: trees copied at registration, handed to the server for its command tree
//! ([`PluginHost::command_trees`]) and run through the plugin's callbacks.
//!
//! A node that runs a command carries the command key `(tree << 16) | command number`
//! ([`CommandNode::executes`]); suggestion providers are named
//! `hybrid-plugin:<tree>:<provider>`. A development reload keeps the trees and replaces the
//! callbacks.

use crate::lockcheck::{CheckedMutex, CheckedRwLock};
use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use hybrid_abi::commands::{self as cmd, arg, node, sender};
use hybrid_abi::{self as abi, status};

use crate::api::Error;
use crate::context::CallCtx;
use crate::{Inner, Plugin, PluginHost, SendPtr, Shared};

/// Prefix of the suggestion provider names of plugin arguments.
pub const SUGGEST_PREFIX: &str = "hybrid-plugin:";

/// Who runs a plugin command.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sender {
    /// One of [`sender`]; with `CONSOLE` (the default) a sender with a player counts
    /// as `PLAYER`.
    pub kind: u32,
    /// The player (or entity for `ENTITY`), `None` for the console and command blocks.
    pub player: Option<u128>,
    /// The sender's world.
    pub world: Option<u32>,
    /// The sender's position.
    pub pos: [f64; 3],
    /// Where a remote console's output goes ([`cmd::Sender::answer`]); 0 for none.
    pub answer: u64,
}

/// A parsed argument value.
#[derive(Clone, Debug, PartialEq)]
pub enum ArgValue {
    /// `bool`.
    Bool(bool),
    /// `integer`.
    Integer(i64),
    /// `long`.
    Long(i64),
    /// `float`.
    Float(f64),
    /// `double`.
    Double(f64),
    /// Any string argument.
    Text(String),
    /// Selected players.
    Players(Vec<u128>),
    /// A resolved block position.
    Pos([i32; 3]),
    /// Selected entities.
    Entities(Vec<u128>),
    /// A resolved position.
    Vec3([f64; 3]),
    /// A resolved rotation: yaw and pitch.
    Rotation([f64; 2]),
    /// A value of an argument type plugins get as text ([`arg`] kind and the text).
    Raw(u32, String),
    /// A value of an argument type plugins get as an integer ([`arg`] kind and value).
    Int(u32, i64),
    /// A value of the argument types since commands 1.8, as the plugin gets it.
    Typed(Box<TypedArg>),
}

/// The fields of a [`cmd::CommandArg`] an argument type since commands 1.8 fills (the others
/// stay zero).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TypedArg {
    /// One of [`arg`].
    pub kind: u32,
    /// [`cmd::CommandArg::integer`].
    pub integer: i64,
    /// [`cmd::CommandArg::number`].
    pub number: f64,
    /// [`cmd::CommandArg::text`].
    pub text: String,
    /// [`cmd::CommandArg::pos`].
    pub pos: [i32; 3],
    /// [`cmd::CommandArg::vec`].
    pub vec: [f64; 3],
    /// [`cmd::CommandArg::entities`].
    pub entities: Vec<u128>,
    /// A world index: [`cmd::CommandArg::integer`] becomes its handle.
    pub world: Option<u32>,
}

/// A parsed argument.
#[derive(Clone, Debug, PartialEq)]
pub struct Arg {
    /// The argument's name.
    pub name: String,
    /// Its value.
    pub value: ArgValue,
}

#[derive(Clone, Debug, PartialEq)]
struct Node {
    parent: Option<usize>,
    literal: bool,
    name: String,
    arg_type: u32,
    min: Option<f64>,
    max: Option<f64>,
    level: u8,
    permission: Option<String>,
    executes: u32,
    suggests: u32,
    /// The registry of `RESOURCE` and `RESOURCE_KEY` arguments.
    registry: Option<String>,
}

/// The callbacks of a tree.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Callbacks {
    execute: cmd::CommandFn,
    suggest: Option<cmd::SuggestFn>,
}

#[derive(Debug)]
struct Tree {
    plugin: u32,
    nodes: Vec<Node>,
    callbacks: Callbacks,
    user: SendPtr,
}

#[derive(Debug, Default)]
pub(crate) struct Commands {
    trees: CheckedRwLock<Vec<Tree>>,
    /// How many trees the server's command tree has; trees after it were added after the start
    /// and wait for [`PluginHost::late_command_trees`].
    applied: AtomicUsize,
    /// Set by a registration after the start; one atomic load per tick otherwise.
    late: AtomicBool,
    /// During a development reload: the plugin and how many of its trees were registered again.
    reload: CheckedMutex<Option<(u32, usize)>>,
    /// Set when a child plugin's trees were dropped: the server builds its tree anew.
    rebuild: AtomicBool,
    /// Set once a tree with [`cmd::command_flag::ASYNC_SUGGEST`] was added.
    async_suggest: AtomicBool,
}

/// The nodes of a spec.
fn copy_nodes(
    nodes: &[cmd::CommandNode],
    registries: &[Option<&str>],
) -> Result<Vec<Node>, String> {
    if nodes.is_empty() || nodes.len() > MAX_NODES {
        return Err("a command needs 1 to 4096 nodes".into());
    }
    nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let mut node = copy_node(i, n)?;
            if !node.literal && matches!(node.arg_type, arg::RESOURCE | arg::RESOURCE_KEY) {
                match registries.get(i).copied().flatten() {
                    Some(r) if !r.is_empty() && r.len() <= 256 => {
                        node.registry = Some(r.to_owned());
                    }
                    _ => return Err(format!("the argument {} needs a registry", node.name)),
                }
            }
            Ok(node)
        })
        .collect()
}

/// The most nodes of a tree.
const MAX_NODES: usize = 4096;

/// Checks and copies node `i` of a tree.
fn copy_node(i: usize, raw: &cmd::CommandNode) -> Result<Node, String> {
    // SAFETY: the plugin's strings are valid for the call.
    let name = unsafe { raw.name.to_str() }.ok_or("a node name is not UTF-8")?;
    // SAFETY: as above.
    let permission = unsafe { raw.permission.to_str() }.ok_or("a permission is not UTF-8")?;
    if name.is_empty() || name.len() > 64 || name.contains(' ') {
        return Err(format!("invalid node name {name:?}"));
    }
    let parent = (raw.parent != cmd::node_index::ROOT)
        .then(|| usize::try_from(raw.parent).unwrap_or(usize::MAX));
    if parent.is_some_and(|p| p >= i) || (i > 0 && parent.is_none()) {
        return Err("node parents must come first, with one root".into());
    }
    if raw.kind == node::ARGUMENT && raw.arg_type > arg::STYLE {
        return Err(format!("unknown argument type {}", raw.arg_type));
    }
    if raw.executes > 0xffff || raw.suggests > 0xffff {
        return Err("command and provider numbers must be below 65536".into());
    }
    Ok(Node {
        parent,
        literal: raw.kind != node::ARGUMENT,
        name: name.to_owned(),
        arg_type: raw.arg_type,
        min: (raw.has_min != 0).then_some(raw.min),
        max: (raw.has_max != 0).then_some(raw.max),
        level: u8::try_from(raw.level.min(4)).unwrap_or(4),
        permission: (!permission.is_empty()).then(|| permission.to_owned()),
        executes: raw.executes,
        suggests: raw.suggests,
        registry: None,
    })
}

impl Commands {
    /// Adds the tree of a spec.
    pub(crate) fn register(
        &self,
        inner: &Inner,
        plugin: &Plugin,
        spec: &cmd::CommandSpec,
    ) -> crate::api::Result<()> {
        // Before 1.4 the record ends before `flags`.
        if (spec.size as usize) < std::mem::offset_of!(cmd::CommandSpec, flags) {
            return Err(Error::invalid("the command spec is too small"));
        }
        let flags = if (spec.size as usize) >= std::mem::offset_of!(cmd::CommandSpec, flags) + 4 {
            spec.flags
        } else {
            0
        };
        if flags & !cmd::command_flag::ASYNC_SUGGEST != 0 {
            return Err(Error::invalid("unknown command flags"));
        }
        // The registries since 1.8.
        let has_registries = (spec.size as usize)
            >= std::mem::offset_of!(cmd::CommandSpec, registries)
                + size_of::<abi::Items<abi::Str>>();
        // SAFETY: the plugin passes nodes and strings valid for the call.
        let (nodes, registries): (&[cmd::CommandNode], Vec<Option<&str>>) = unsafe {
            let registries = if has_registries {
                spec.registries.as_slice()
            } else {
                &[]
            };
            (
                spec.nodes.as_slice(),
                registries.iter().map(|r| r.to_str()).collect(),
            )
        };
        let registries = registries.as_slice();
        let nodes = copy_nodes(nodes, registries).map_err(|e| {
            log::error!("[{}] Invalid command: {e}", plugin.id());
            Error::invalid(e)
        })?;
        let callbacks = Callbacks {
            execute: spec.execute,
            suggest: spec.suggest,
        };
        self.add(inner, plugin, nodes, callbacks, spec.user)?;
        if flags & cmd::command_flag::ASYNC_SUGGEST != 0 {
            self.async_suggest.store(true, Ordering::Release);
        }
        Ok(())
    }

    /// Removes the plugin's trees of the top-level command `name` (their places stay, so the
    /// keys of the other trees do not change) and asks the server to build its tree anew;
    /// whether it had one.
    pub(crate) fn remove(&self, plugin: u32, name: &str) -> bool {
        let mut trees = self.trees.write().unwrap_or_else(PoisonError::into_inner);
        let mut removed = false;
        for tree in trees.iter_mut().filter(|t| t.plugin == plugin) {
            if tree.nodes.first().is_some_and(|root| root.name == name) {
                tree.nodes.clear();
                removed = true;
            }
        }
        drop(trees);
        if removed {
            self.request_rebuild();
        }
        removed
    }

    /// Adds a checked tree; during a development reload it replaces the callbacks of the
    /// plugin's tree of the same place.
    fn add(
        &self,
        inner: &Inner,
        plugin: &Plugin,
        nodes: Vec<Node>,
        callbacks: Callbacks,
        user: *mut std::ffi::c_void,
    ) -> crate::api::Result<()> {
        let late = !inner.may_register(plugin);
        // A disabled (or unloaded) plugin registers nothing after the start.
        if late && !plugin.enabled.load(Ordering::Acquire) {
            return Err(Error::wrong_phase());
        }
        let mut trees = self.trees.write().unwrap_or_else(PoisonError::into_inner);
        if inner.is_reloading(plugin) {
            let mut reload = self.reload.lock().unwrap_or_else(PoisonError::into_inner);
            let Some((_, done)) = reload.as_mut() else {
                return Err(Error::wrong_phase());
            };
            let existing = trees
                .iter_mut()
                .filter(|t| t.plugin == plugin.local)
                .nth(*done);
            *done += 1;
            let name = nodes.first().map_or("", |n| n.name.as_str());
            match existing {
                Some(tree) => {
                    if tree.nodes != nodes {
                        log::warn!(
                            "[{}] The command /{name} changed; its new syntax takes effect after a restart",
                            plugin.id(),
                        );
                    }
                    tree.callbacks = callbacks;
                    tree.user = Shared(user);
                }
                None => log::warn!(
                    "[{}] The new command /{name} takes effect after a restart",
                    plugin.id(),
                ),
            }
            return Ok(());
        }
        let own = || trees.iter().filter(|t| t.plugin == plugin.local).count();
        crate::quota::tree(plugin, own)?;
        if trees.len() >= 0xffff {
            return Err(Error::new(status::ERROR, "too many command trees"));
        }
        trees.push(Tree {
            plugin: plugin.local,
            nodes,
            callbacks,
            user: Shared(user),
        });
        // The server has its tree already when a child plugin loads while it runs.
        if late || (inner.is_running() && plugin.child_loading.load(Ordering::Acquire)) {
            self.late.store(true, Ordering::Release);
        }
        Ok(())
    }

    /// Starts counting the re-registered trees of a reloaded plugin.
    pub(crate) fn begin_reload(&self, plugin: u32) {
        *self.reload.lock().unwrap_or_else(PoisonError::into_inner) = Some((plugin, 0));
    }

    /// Empties the trees of a restarted plugin: the next dispatcher the server builds leaves
    /// them out (their places stay, so the keys of the other trees do not change).
    /// Asks the server to build its command tree anew ([`PluginHost::take_commands_rebuild`]).
    pub(crate) fn request_rebuild(&self) {
        self.rebuild.store(true, Ordering::Release);
    }

    pub(crate) fn drop_plugin(&self, plugin: u32) {
        let mut trees = self.trees.write().unwrap_or_else(PoisonError::into_inner);
        for tree in trees.iter_mut().filter(|t| t.plugin == plugin) {
            tree.nodes.clear();
        }
    }
}

/// A plugin's command tree, as the server adds it to its command tree.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandTree {
    /// The id of the plugin that registered it.
    pub plugin: String,
    /// Whether no tree registered before it has a top-level command of the same name: such a
    /// tree takes the name of a built-in command (which stays reachable as
    /// `minecraft:<name>`), a later one is skipped when the name is taken.
    pub first_of_name: bool,
    /// Whether the plugin runs inside another one: it takes no name of a built-in command.
    pub hosted: bool,
    /// The top-level command: always a literal.
    pub root: CommandNode,
}

/// A node of a [`CommandTree`].
#[derive(Clone, Debug, PartialEq)]
pub struct CommandNode {
    /// The literal or the argument's name.
    pub name: String,
    /// The argument type, one of [`arg`]; `None` for a literal.
    pub argument: Option<u32>,
    /// The lowest value of a number argument.
    pub min: Option<f64>,
    /// The highest value of a number argument.
    pub max: Option<f64>,
    /// The permission level the node needs (0 to 4).
    pub level: u8,
    /// The permission node the node needs, if any.
    pub permission: Option<String>,
    /// The command key the server passes to [`PluginHost::execute_command`] when the line ends
    /// here; `None` when it does not run anything.
    pub executes: Option<u32>,
    /// The suggestion provider of an argument, for [`PluginHost::suggest`].
    pub suggests: Option<String>,
    /// The registry of a `RESOURCE` or `RESOURCE_KEY` argument, as the plugin named it.
    pub registry: Option<String>,
    /// The nodes that follow.
    pub children: Vec<CommandNode>,
}

impl PluginHost {
    /// The plugins' command trees for the server's command tree, built before the server
    /// starts (and again after [`Self::take_commands_rebuild`]).
    pub fn command_trees(&self) -> Vec<CommandTree> {
        let commands = &self.inner.commands;
        let trees = commands
            .trees
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        let out = self.export_trees(&trees, 0);
        commands.applied.store(trees.len(), Ordering::Release);
        out
    }

    /// Whether a removed child plugin's commands must leave the server's command tree: the
    /// server builds it anew ([`Self::command_trees`]); true once per removal.
    pub fn take_commands_rebuild(&self) -> bool {
        self.inner.commands.rebuild.swap(false, Ordering::AcqRel)
    }

    /// Whether a plugin added a tree whose suggestion providers may wait
    /// ([`cmd::command_flag::ASYNC_SUGGEST`]): the server answers tab completions off the tick.
    pub fn async_suggestions(&self) -> bool {
        self.inner.commands.async_suggest.load(Ordering::Acquire)
    }

    /// Whether plugins registered commands since the last [`Self::late_command_trees`].
    pub fn late_commands_pending(&self) -> bool {
        self.inner.commands.late.load(Ordering::Acquire)
    }

    /// The command trees plugins registered after the start, collected since the last call;
    /// `None` when there are none. The server appends them to its command tree. Callers
    /// serialize the calls (the server under the lock of its command tree).
    pub fn late_command_trees(&self) -> Option<Vec<CommandTree>> {
        let commands = &self.inner.commands;
        // A tree was removed: the rebuild that follows takes the late trees too (appending
        // one of a removed name now would rename the removed command).
        if commands.rebuild.load(Ordering::Acquire) || !commands.late.swap(false, Ordering::AcqRel)
        {
            return None;
        }
        let trees = commands
            .trees
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        let from = commands.applied.load(Ordering::Acquire);
        if from >= trees.len() {
            return None;
        }
        let out = self.export_trees(&trees, from);
        commands.applied.store(trees.len(), Ordering::Release);
        Some(out)
    }

    fn export_trees(&self, trees: &[Tree], from: usize) -> Vec<CommandTree> {
        let mut out = Vec::new();
        for (index, tree) in trees.iter().enumerate().skip(from) {
            let Some(root) = tree.nodes.first() else {
                continue;
            };
            let plugin = self.inner.plugin(tree.plugin);
            // Late trees of a plugin disabled before they were applied are dropped.
            if from > 0
                && plugin
                    .as_ref()
                    .is_some_and(|p| !p.enabled.load(Ordering::Acquire))
            {
                continue;
            }
            let hosted = plugin.as_ref().is_some_and(|p| p.parent.is_some());
            let id = plugin.map(|p| p.id().to_owned()).unwrap_or_default();
            if !root.literal {
                log::error!(
                    "[{id}] A command must start with a literal; /{} is skipped",
                    root.name
                );
                continue;
            }
            let first_of_name = !trees
                .iter()
                .take(index)
                .any(|t| t.nodes.first().is_some_and(|r| r.name == root.name));
            let tree_index = u32::try_from(index).unwrap_or(0);
            out.push(CommandTree {
                plugin: id,
                first_of_name,
                hosted,
                root: export_node(tree, 0, tree_index),
            });
        }
        out
    }

    /// Runs plugin command `command` (the number given to the key mapping). `world` is the
    /// sender's world when the caller owns it. Returns the command's result, `None` when the
    /// plugin failed or is disabled. It may nest into a call of the plugin on this thread (the
    /// plugin ran the line itself).
    pub fn execute_command(
        &self,
        command: u32,
        sender: &Sender,
        line: &str,
        args: &[Arg],
        world: Option<&mut dyn crate::api::World>,
    ) -> Option<i32> {
        let (tree_index, number) = (command >> 16, command & 0xffff);
        // Copied out: no lock is held while the plugin runs (it may register commands, and
        // another thread may wait for it).
        let (plugin, callbacks, user) = {
            let trees = self
                .inner
                .commands
                .trees
                .read()
                .unwrap_or_else(PoisonError::into_inner);
            let tree = trees.get(usize::try_from(tree_index).ok()?)?;
            (self.inner.plugin(tree.plugin)?, tree.callbacks, tree.user)
        };
        let mut result = 0;
        let mut ctx = CallCtx::new(world, &plugin);
        let (raw_args, _entities) = encode_args(&self.inner, args);
        let raw_sender = encode_sender(&self.inner, sender);
        let invocation = cmd::CommandInvocation {
            size: hybrid_abi::size_of::<cmd::CommandInvocation>(),
            command: number,
            sender: &raw const raw_sender,
            line: abi::Str::new(line),
            args: abi::Items::new(&raw_args),
        };
        let execute = callbacks.execute;
        let s = plugin.call_command(&mut ctx, |ctx| {
            crate::context::open_call(ctx, |raw| {
                // SAFETY: the plugin's callback and user data live as long as its library; the
                // records, strings and context are valid for the call.
                unsafe { execute(user.0, raw, &raw const invocation, &raw mut result) }
            })
        });
        (s == status::OK).then_some(result)
    }

    /// Answers a plugin's suggestion provider (`provider` as registered in the tree).
    pub fn suggest(
        &self,
        provider: &str,
        sender: &Sender,
        args: &[Arg],
        remaining: &str,
    ) -> Vec<String> {
        self.suggest_with_rotation(provider, sender, args, remaining, None)
            .1
    }

    /// Like [`Self::suggest`], with yaw and pitch from the same source as the sender, and
    /// the byte offset into `remaining` where the suggestions begin (0 unless the provider set
    /// a valid one).
    pub fn suggest_with_rotation(
        &self,
        provider: &str,
        sender: &Sender,
        args: &[Arg],
        remaining: &str,
        rotation: Option<(f32, f32)>,
    ) -> (usize, Vec<String>) {
        let Some((tree_index, number)) = provider
            .strip_prefix(SUGGEST_PREFIX)
            .and_then(|rest| rest.split_once(':'))
            .and_then(|(t, n)| Some((t.parse::<usize>().ok()?, n.parse::<u32>().ok()?)))
        else {
            return (0, Vec::new());
        };
        // Copied out as in `execute_command`.
        let found = {
            let trees = self
                .inner
                .commands
                .trees
                .read()
                .unwrap_or_else(PoisonError::into_inner);
            trees
                .get(tree_index)
                .and_then(|tree| Some((tree.callbacks, self.inner.plugin(tree.plugin)?, tree.user)))
        };
        let Some((callbacks, plugin, user)) = found else {
            return (0, Vec::new());
        };
        let mut out: Vec<String> = Vec::new();
        let mut start = 0u32;
        let mut ctx = CallCtx::new(None, &plugin);
        if let Some(suggest) = callbacks.suggest {
            let (raw_args, _entities) = encode_args(&self.inner, args);
            let raw_sender = encode_sender(&self.inner, sender);
            let (yaw, pitch) = rotation.unwrap_or_default();
            let request = cmd::SuggestRequest {
                size: hybrid_abi::size_of::<cmd::SuggestRequest>(),
                provider: number,
                sender: &raw const raw_sender,
                remaining: abi::Str::new(remaining),
                args: abi::Items::new(&raw_args),
                has_rotation: u32::from(rotation.is_some()),
                yaw,
                pitch,
                start: &raw mut start,
            };
            let sink = abi::ListSink::<abi::Str> {
                size: hybrid_abi::size_of::<abi::ListSink<abi::Str>>(),
                state: std::ptr::from_mut(&mut out).cast(),
                push: push_suggestion,
            };
            plugin.call("a suggestion provider", || {
                // SAFETY: as in `execute_command`.
                unsafe { suggest(user.0, ctx.as_raw(), &raw const request, &raw const sink) }
            });
        }
        let start = usize::try_from(start)
            .ok()
            .filter(|&s| remaining.is_char_boundary(s))
            .unwrap_or(0);
        (start, out)
    }
}

/// Largest number of suggestions taken from one provider call.
const MAX_SUGGESTIONS: usize = 10_000;

unsafe extern "C" fn push_suggestion(state: *mut std::ffi::c_void, text: *const abi::Str) {
    let _ = std::panic::catch_unwind(|| {
        // SAFETY: the host passes its own `Vec<String>` as state for the call.
        let Some(out) = (unsafe { state.cast::<Vec<String>>().as_mut() }) else {
            return;
        };
        // SAFETY: the plugin passes a string record valid for the call, or null; its string
        // is valid for the call.
        if let Some(s) = unsafe { text.as_ref() }.and_then(|t| unsafe { t.to_str() })
            && out.len() < MAX_SUGGESTIONS
            && s.len() <= 256
        {
            out.push(s.to_owned());
        }
    });
}

fn export_node(tree: &Tree, index: usize, tree_index: u32) -> CommandNode {
    let Some(node) = tree.nodes.get(index) else {
        return CommandNode {
            name: String::new(),
            argument: None,
            min: None,
            max: None,
            level: 0,
            permission: None,
            executes: None,
            suggests: None,
            registry: None,
            children: Vec::new(),
        };
    };
    CommandNode {
        name: node.name.clone(),
        argument: (!node.literal).then_some(node.arg_type),
        min: node.min,
        max: node.max,
        level: node.level,
        permission: node.permission.clone(),
        executes: (node.executes != 0).then_some((tree_index << 16) | node.executes),
        suggests: (node.suggests != 0 && !node.literal)
            .then(|| format!("{SUGGEST_PREFIX}{tree_index}:{}", node.suggests)),
        registry: node.registry.clone(),
        children: tree
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.parent == Some(index))
            .map(|(child, _)| export_node(tree, child, tree_index))
            .collect(),
    }
}

pub(crate) fn encode_sender(inner: &Inner, sender: &Sender) -> cmd::Sender {
    cmd::Sender {
        size: hybrid_abi::size_of::<cmd::Sender>(),
        kind: if sender.kind != sender::CONSOLE {
            sender.kind
        } else if sender.player.is_some() {
            sender::PLAYER
        } else {
            sender::CONSOLE
        },
        entity: abi::Uuid::from_u128(sender.player.unwrap_or(0)),
        world: match (sender.world, inner.server()) {
            (Some(index), Some(server)) => crate::api::world_handle(server.api(), index),
            _ => abi::WorldHandle::NONE,
        },
        pos: abi::Vec3 {
            x: sender.pos[0],
            y: sender.pos[1],
            z: sender.pos[2],
        },
        answer: sender.answer,
    }
}

/// The records of `args` and the entity arrays they point to (keep both alive).
fn encode_args(inner: &Inner, args: &[Arg]) -> (Vec<cmd::CommandArg>, Vec<Vec<abi::Uuid>>) {
    let entities: Vec<Vec<abi::Uuid>> = args
        .iter()
        .map(|a| match &a.value {
            ArgValue::Players(p) | ArgValue::Entities(p) => {
                p.iter().map(|u| abi::Uuid::from_u128(*u)).collect()
            }
            ArgValue::Typed(t) => t
                .entities
                .iter()
                .map(|u| abi::Uuid::from_u128(*u))
                .collect(),
            _ => Vec::new(),
        })
        .collect();
    let records = args
        .iter()
        .zip(&entities)
        .map(|(a, entities)| {
            let mut r = cmd::CommandArg {
                size: hybrid_abi::size_of::<cmd::CommandArg>(),
                name: abi::Str::new(&a.name),
                kind: arg::BOOL,
                integer: 0,
                number: 0.0,
                text: abi::Str::EMPTY,
                pos: abi::BlockPos { x: 0, y: 0, z: 0 },
                vec: abi::Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
                entities: abi::Items::new(entities),
            };
            match &a.value {
                ArgValue::Bool(b) => r.integer = i64::from(*b),
                ArgValue::Integer(v) => (r.kind, r.integer) = (arg::INTEGER, *v),
                ArgValue::Long(v) => (r.kind, r.integer) = (arg::LONG, *v),
                ArgValue::Float(v) => (r.kind, r.number) = (arg::FLOAT, *v),
                ArgValue::Double(v) => (r.kind, r.number) = (arg::DOUBLE, *v),
                ArgValue::Text(s) => (r.kind, r.text) = (arg::STRING, abi::Str::new(s)),
                ArgValue::Players(_) => r.kind = arg::PLAYERS,
                ArgValue::Entities(_) => r.kind = arg::ENTITIES,
                ArgValue::Vec3([x, y, z]) => {
                    (r.kind, r.vec) = (
                        arg::VEC3,
                        abi::Vec3 {
                            x: *x,
                            y: *y,
                            z: *z,
                        },
                    );
                }
                ArgValue::Rotation([yaw, pitch]) => {
                    (r.kind, r.vec) = (
                        arg::ROTATION,
                        abi::Vec3 {
                            x: *yaw,
                            y: *pitch,
                            z: 0.0,
                        },
                    );
                }
                ArgValue::Raw(kind, s) => (r.kind, r.text) = (*kind, abi::Str::new(s)),
                ArgValue::Int(kind, v) => (r.kind, r.integer) = (*kind, *v),
                ArgValue::Typed(t) => {
                    r.kind = t.kind;
                    r.integer = match (t.world, inner.server()) {
                        (Some(index), Some(server)) => {
                            let h = crate::api::world_handle(server.api(), index);
                            i64::from(h.index) | (i64::from(h.generation) << 32)
                        }
                        (Some(_), None) => {
                            let h = abi::WorldHandle::NONE;
                            i64::from(h.index) | (i64::from(h.generation) << 32)
                        }
                        (None, _) => t.integer,
                    };
                    r.number = t.number;
                    r.text = abi::Str::new(&t.text);
                    let [x, y, z] = t.pos;
                    r.pos = abi::BlockPos { x, y, z };
                    let [x, y, z] = t.vec;
                    r.vec = abi::Vec3 { x, y, z };
                }
                ArgValue::Pos([x, y, z]) => {
                    (r.kind, r.pos) = (
                        arg::BLOCK_POS,
                        abi::BlockPos {
                            x: *x,
                            y: *y,
                            z: *z,
                        },
                    );
                }
            }
            r
        })
        .collect();
    (records, entities)
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" fn execute(
        _: *mut std::ffi::c_void,
        _: abi::Ctx,
        _: *const cmd::CommandInvocation,
        _: *mut i32,
    ) -> abi::Status {
        status::OK
    }

    fn node(parent: Option<usize>, literal: bool, name: &str) -> Node {
        Node {
            parent,
            literal,
            name: name.into(),
            arg_type: arg::WORD,
            min: None,
            max: None,
            level: 0,
            permission: None,
            executes: 1,
            suggests: 0,
            registry: None,
        }
    }

    fn push(host: &PluginHost, name: &str, late: bool) {
        let commands = &host.inner.commands;
        commands
            .trees
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Tree {
                plugin: 0,
                nodes: vec![node(None, true, name), node(Some(0), false, "word")],
                callbacks: Callbacks {
                    execute,
                    suggest: None,
                },
                user: Shared(std::ptr::null_mut()),
            });
        if late {
            commands.late.store(true, Ordering::Release);
        }
    }

    #[test]
    fn late_trees_are_handed_out_once_per_call() {
        let host = PluginHost::empty();
        push(&host, "early", false);
        let trees = host.command_trees();
        assert_eq!(trees.len(), 1);
        assert_eq!(trees[0].root.name, "early");
        assert_eq!(trees[0].root.children[0].executes, Some(1));
        assert!(host.late_command_trees().is_none());

        push(&host, "/set", true);
        push(&host, "worldedit:/set", true);
        push(&host, "early", true);
        let late = host
            .late_command_trees()
            .expect("late trees are handed out");
        let names: Vec<_> = late.iter().map(|t| t.root.name.as_str()).collect();
        assert_eq!(names, ["/set", "worldedit:/set", "early"]);
        assert_eq!(late[0].root.executes, Some(1 << 16 | 1));
        assert_eq!(late[0].root.children[0].argument, Some(arg::WORD));
        assert!(late[0].first_of_name);
        assert!(!late[2].first_of_name, "an earlier tree has the name");
        assert!(host.late_command_trees().is_none());
    }

    #[test]
    fn invalid_trees_change_nothing() {
        let host = PluginHost::empty();
        assert_eq!(host.command_trees().len(), 0);
        assert!(copy_nodes(&[], &[]).is_err());
        // A resource argument needs its registry.
        let raw = |parent, kind, name: &'static str| cmd::CommandNode {
            parent,
            kind,
            name: abi::Str::new(name),
            arg_type: arg::RESOURCE,
            has_min: 0,
            min: 0.0,
            has_max: 0,
            max: 0.0,
            level: 0,
            permission: abi::Str::EMPTY,
            executes: 1,
            suggests: 0,
        };
        let nodes = [
            raw(cmd::node_index::ROOT, node::LITERAL, "enchant"),
            raw(0, node::ARGUMENT, "enchantment"),
        ];
        assert!(copy_nodes(&nodes, &[]).is_err());
        let registries = [None, Some("test:registry")];
        let copied = copy_nodes(&nodes, &registries).expect("valid tree");
        assert_eq!(copied[1].registry.as_deref(), Some("test:registry"));
        assert!(!host.inner.commands.late.load(Ordering::Acquire));
        assert!(host.late_command_trees().is_none());
    }
}
