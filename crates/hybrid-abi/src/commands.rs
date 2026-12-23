//! `hybrid.commands`: command trees, running commands and permissions.

use super::prelude::*;

decl! {
    types {
        /// Runs a command; `result` receives the command's result value.
        pub type CommandFn = unsafe extern "C" fn(
            user: *mut c_void,
            ctx: Ctx,
            invocation: *const CommandInvocation,
            result: *mut i32,
        ) -> Status;
        /// Answers a custom suggestion provider of a command argument.
        pub type SuggestFn = unsafe extern "C" fn(
            user: *mut c_void,
            ctx: Ctx,
            request: *const SuggestRequest,
            sink: *const ListSink<Str>,
        ) -> Status;
    }
    consts {
        /// Command node kinds ([`CommandNode::kind`]).
        pub mod node: u32 {
            /// A literal word.
            LITERAL = 0,
            /// An argument.
            ARGUMENT = 1,
        }
        /// Special node indices.
        pub mod node_index: u32 {
            /// [`CommandNode::parent`] of top-level nodes.
            ROOT = u32::MAX,
        }
        /// Command argument types ([`CommandNode::arg_type`], [`CommandArg::kind`]).
        pub mod arg: u32 {
            /// `true` or `false` ([`CommandArg::integer`] 0 or 1).
            BOOL = 0,
            /// A 32-bit integer, bounds from `min`/`max` ([`CommandArg::integer`]).
            INTEGER = 1,
            /// A 64-bit integer ([`CommandArg::integer`]).
            LONG = 2,
            /// A 32-bit float ([`CommandArg::number`]).
            FLOAT = 3,
            /// A 64-bit float ([`CommandArg::number`]).
            DOUBLE = 4,
            /// One word ([`CommandArg::text`]).
            WORD = 5,
            /// A word or a quoted string ([`CommandArg::text`]).
            STRING = 6,
            /// The rest of the input ([`CommandArg::text`]).
            GREEDY_STRING = 7,
            /// One player: a name or a selector ([`CommandArg::entities`], one entry).
            PLAYER = 8,
            /// Players: names or selectors ([`CommandArg::entities`]).
            PLAYERS = 9,
            /// A block position, relative coordinates resolved ([`CommandArg::pos`]).
            BLOCK_POS = 10,
            /// One entity: a selector or a UUID ([`CommandArg::entities`], one entry).
            ENTITY = 11,
            /// Entities: a selector or a UUID ([`CommandArg::entities`]).
            ENTITIES = 12,
            /// A position, relative and local coordinates resolved ([`CommandArg::vec`]).
            VEC3 = 13,
            /// A rotation, relative values resolved ([`CommandArg::vec`]: `x` yaw, `y` pitch).
            ROTATION = 14,
            /// A resource location, e.g. `minecraft:stone` ([`CommandArg::text`], with its
            /// namespace).
            IDENTIFIER = 15,
            /// A block state with optional NBT, as typed ([`CommandArg::text`]).
            BLOCK_STATE = 16,
            /// An item with optional components, as typed ([`CommandArg::text`]), e.g.
            /// `diamond_sword[damage=5]`.
            ITEM_STACK = 17,
            /// A text component in SNBT or JSON, as typed ([`CommandArg::text`]).
            COMPONENT = 18,
            /// An SNBT compound, as typed ([`CommandArg::text`]).
            NBT_COMPOUND = 19,
            /// A game mode ([`CommandArg::integer`], one of [`game_mode`]).
            GAME_MODE = 20,
            /// A duration like `5s` or `2d`, in ticks ([`CommandArg::integer`]).
            TIME = 21,
            /// A UUID in its text form ([`CommandArg::text`]).
            UUID = 22,
            /// Since 1.8. A loaded world by its dimension id, e.g. `minecraft:the_nether`
            /// ([`CommandArg::integer`]: its [`WorldHandle`], `index` in the low and `generation`
            /// in the high 32 bits; [`CommandArg::text`]: the id). An id of no loaded world
            /// fails the command like Vanilla's `argument.dimension.invalid`.
            WORLD = 23,
            /// Since 1.8. A position like [`VEC3`] but whole numbers stay on the block corner
            /// (Paper's `finePosition()`; [`CommandArg::vec`]).
            FINE_POSITION = 24,
            /// Since 1.8. An entry of a registry ([`CommandSpec::registries`]) that must exist,
            /// e.g. `minecraft:sharpness` ([`CommandArg::text`], with its namespace). Only
            /// built-in registries and those sent to clients.
            RESOURCE = 25,
            /// Since 1.8. A key of a registry ([`CommandSpec::registries`]), not checked
            /// against its entries ([`CommandArg::text`], with its namespace).
            RESOURCE_KEY = 26,
            /// Since 1.8. A named colour of the chat formatting ([`CommandArg::integer`]: 0 =
            /// black ..= 15 = white; [`CommandArg::text`]: its name).
            NAMED_COLOR = 27,
            /// Since 1.8. A colour as six hex digits ([`CommandArg::integer`]: `0xRRGGBB`).
            HEX_COLOR = 28,
            /// Since 1.8. An item predicate, e.g. `#minecraft:swords[damage=0]`, as typed
            /// ([`CommandArg::text`]).
            ITEM_PREDICATE = 29,
            /// Since 1.8. A block predicate, e.g. `#minecraft:logs[axis=y]`, as typed
            /// ([`CommandArg::text`]).
            BLOCK_PREDICATE = 30,
            /// Since 1.8. An integer range like `1..5`, `..3` or `7` ([`CommandArg::vec`]: `x`
            /// the minimum, `y` the maximum, infinite when open; [`CommandArg::text`] as typed).
            INTEGER_RANGE = 31,
            /// Since 1.8. A number range like `0.5..2` (as [`INTEGER_RANGE`]).
            DOUBLE_RANGE = 32,
            /// Since 1.8. The rest of the input as a chat message (Vanilla's `message`, signed by
            /// the client): [`CommandArg::text`] as a JSON text component, selectors replaced by
            /// the names they select (when the sender may use selectors).
            SIGNED_MESSAGE = 33,
            /// Since 1.8. A scoreboard display slot, e.g. `sidebar.team.red`
            /// ([`CommandArg::integer`]: the slot's protocol id; [`CommandArg::text`] its name).
            SCOREBOARD_DISPLAY_SLOT = 34,
            /// Since 1.8. An objective criterion, e.g. `minecraft.mined:minecraft.stone`
            /// ([`CommandArg::text`]).
            OBJECTIVE_CRITERIA = 35,
            /// Since 1.8. A yaw angle in degrees, `~` relative to the sender's yaw, wrapped to
            /// -180..180 ([`CommandArg::number`]).
            ANGLE = 36,
            /// Since 1.8. A set of axes like `xz` ([`CommandArg::integer`]: bits 1 `x`, 2 `y`,
            /// 4 `z`; [`CommandArg::text`] as typed).
            AXES = 37,
            /// Since 1.8. A block column `x z`, relative coordinates resolved
            /// ([`CommandArg::pos`], `y` 0).
            COLUMN_BLOCK_POS = 38,
            /// Since 1.8. A column position `x z`, relative coordinates resolved
            /// ([`CommandArg::vec`], `y` 0).
            COLUMN_FINE_POSITION = 39,
            /// Since 1.8. Player profiles: a selector of players or a name of an online, known
            /// or (online mode) existing account ([`CommandArg::entities`]: their UUIDs).
            PLAYER_PROFILES = 40,
            /// Since 1.8. A structure mirror ([`CommandArg::integer`]: 0 `none`, 1
            /// `left_right`, 2 `front_back`; [`CommandArg::text`] its name).
            TEMPLATE_MIRROR = 41,
            /// Since 1.8. A structure rotation ([`CommandArg::integer`]: 0 `none`, 1
            /// `clockwise_90`, 2 `180`, 3 `counterclockwise_90`; [`CommandArg::text`] its name).
            TEMPLATE_ROTATION = 42,
            /// Since 1.8. A heightmap type, e.g. `motion_blocking` ([`CommandArg::text`]).
            HEIGHTMAP = 43,
            /// Since 1.8. An entity anchor ([`CommandArg::integer`]: 0 `feet`, 1 `eyes`;
            /// [`CommandArg::text`] its name).
            ENTITY_ANCHOR = 44,
            /// Since 1.8. A text style in SNBT or JSON, e.g. `{bold:true}`, as typed
            /// ([`CommandArg::text`]).
            STYLE = 45,
        }
        /// Command senders ([`Sender::kind`]).
        pub mod sender: u32 {
            /// The server console.
            CONSOLE = 0,
            /// A player ([`Sender::entity`]).
            PLAYER = 1,
            /// A command block or command block minecart.
            COMMAND_BLOCK = 2,
            /// The entity (also a player) that the console, a function or a plugin runs a
            /// command as, e.g. through `execute as` ([`Sender::entity`]); its feedback goes to
            /// the console. A player's command stays `PLAYER`, whoever it runs as.
            ENTITY = 3,
        }
        /// Answers of a permission provider and of `has_permission`.
        pub mod permission: u32 {
            /// Denied.
            DENY = 0,
            /// Granted.
            ALLOW = 1,
            /// Not decided: the server's default applies (operators and the console).
            UNDEFINED = 2,
        }
        /// Flags of [`CommandSpec::flags`]. Since 1.4.
        pub mod command_flag: u32 {
            /// The tree's suggestion providers may wait (a database, a web request): while a
            /// plugin has such a tree, the host answers every player's tab completion off the
            /// tick, on a thread of its own, so a slow provider holds up no world. Providers
            /// never get a world either way.
            ASYNC_SUGGEST = 1,
        }
        /// Who has a registered permission node when no provider decides.
        pub mod permission_default: u32 {
            /// Nobody.
            FALSE = 0,
            /// Everyone.
            TRUE = 1,
            /// Operators (the default of unregistered nodes).
            OP = 2,
            /// Everyone but operators.
            NOT_OP = 3,
        }
    }
    structs {
        /// One node of a command tree.
        pub struct CommandNode {
            /// Index of the parent in the node array, or [`node_index::ROOT`]. Parents come
            /// first.
            pub parent: u32,
            /// One of [`node`].
            pub kind: u32,
            /// The literal, or the argument's name.
            pub name: Str,
            /// One of [`arg`] (arguments only).
            pub arg_type: u32,
            /// Non-zero when `min` applies.
            pub has_min: Bool,
            /// Lower bound of numeric arguments.
            pub min: f64,
            /// Non-zero when `max` applies.
            pub has_max: Bool,
            /// Upper bound of numeric arguments.
            pub max: f64,
            /// Permission level needed (0 = everyone .. 4 = owners).
            pub level: u32,
            /// Permission node needed besides the level; empty for none.
            pub permission: Str,
            /// The plugin's number of the command that runs when the input ends here; 0 = none.
            pub executes: u32,
            /// The plugin's number of the suggestion provider of this argument; 0 = none.
            pub suggests: u32,
        }
        /// A command tree to add to the server's command tree.
        pub struct CommandSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The nodes.
            pub nodes: Items<CommandNode>,
            /// Runs the commands of this tree.
            pub execute: CommandFn,
            /// Answers the suggestion providers of this tree.
            pub suggest: Option<SuggestFn>,
            /// Passed to `execute` and `suggest`; never freed (commands live as long as the
            /// server).
            pub user: *mut c_void,
            /// Since 1.4. Bits of [`command_flag`] (a smaller record has none).
            pub flags: u32,
            /// Since 1.8. The registries of [`arg::RESOURCE`] and [`arg::RESOURCE_KEY`] nodes by
            /// node index, e.g. `minecraft:enchantment` (a smaller record or a shorter array has
            /// none; the entries of other nodes are ignored).
            pub registries: Items<Str>,
        }
        /// Who runs a command.
        pub struct Sender {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`sender`].
            pub kind: u32,
            /// The player or entity (`PLAYER`, `ENTITY`).
            pub entity: Uuid,
            /// The sender's world, [`WorldHandle::NONE`] for the console.
            pub world: WorldHandle,
            /// The sender's position.
            pub pos: Vec3,
            /// Since 1.9 (a smaller record has none). Where the output for this sender goes when
            /// the command came from a remote console: the id of the RCON connection (or of the
            /// control socket's command) for [`Commands::answer`]; 0 for none. `kind` is
            /// `CONSOLE`, or `ENTITY` after `execute as`. Given to [`Commands::run`] with
            /// `CONSOLE`, the line runs as that remote console and its feedback joins the
            /// answer. Ids are never used again while the server runs.
            pub answer: u64,
        }
        /// A parsed command argument. In an array the arguments are `size` bytes apart.
        pub struct CommandArg {
            /// Size of this record in bytes (the same for all arguments of an array).
            pub size: u32,
            /// The argument's name.
            pub name: Str,
            /// One of [`arg`].
            pub kind: u32,
            /// Integer and boolean values.
            pub integer: i64,
            /// Float values.
            pub number: f64,
            /// String values.
            pub text: Str,
            /// Block positions.
            pub pos: BlockPos,
            /// Positions and rotations (`VEC3`, `ROTATION`).
            pub vec: Vec3,
            /// Players and entities selected (`PLAYER`, `PLAYERS`, `ENTITY`, `ENTITIES`).
            pub entities: Items<Uuid>,
        }
        /// A command to run.
        pub struct CommandInvocation {
            /// Size of this record in bytes.
            pub size: u32,
            /// The plugin's number of the command ([`CommandNode::executes`]).
            pub command: u32,
            /// Who runs it.
            pub sender: *const Sender,
            /// The whole command line without `/`.
            pub line: Str,
            /// The arguments, `size` bytes apart.
            pub args: Items<CommandArg>,
        }
        /// What a command [`Commands::run`] ran ended with.
        pub struct CommandResult {
            /// Non-zero when the line's first word names a command the sender may use.
            pub known: Bool,
            /// Non-zero when the whole line parsed (else it did not run; the sender got the
            /// error).
            pub parsed: Bool,
            /// The number of its successful results (more than one through `execute` forks).
            pub successes: i32,
            /// The sum of its result values (what `execute store result` stores of one result).
            pub result: i32,
        }
        /// (1.2) A top-level command of the server's own tree.
        pub struct ServerCommand {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its name, e.g. `teleport`, `tp` or `minecraft:version`.
            pub name: Str,
            /// The permission node a permission provider decides it by, e.g.
            /// `minecraft.command.teleport` (also for its alias `tp`); empty for none.
            pub permission: Str,
            /// The permission level needed when no provider decides (0 = everyone .. 4 = owners).
            pub level: u32,
            /// Non-zero for an alias that redirects to another command.
            pub alias: Bool,
        }
        /// A request for suggestions of a custom provider.
        pub struct SuggestRequest {
            /// Size of this record in bytes.
            pub size: u32,
            /// The plugin's number of the provider ([`CommandNode::suggests`]).
            pub provider: u32,
            /// Who asks.
            pub sender: *const Sender,
            /// The text of the argument typed so far.
            pub remaining: Str,
            /// The arguments parsed before this one, `size` bytes apart.
            pub args: Items<CommandArg>,
            /// Since 1.6. Non-zero when the sender's position includes a rotation.
            pub has_rotation: Bool,
            /// Since 1.6. Yaw of the command source in degrees.
            pub yaw: f32,
            /// Since 1.6. Pitch of the command source in degrees.
            pub pitch: f32,
            /// Since 1.7. Where the suggestions begin: the provider may set the byte offset into
            /// `remaining` (a character boundary, at most its length) from which its suggestions
            /// replace the typed text; 0 = the argument's start. Other values are ignored.
            pub start: *mut u32,
        }
    }
}

output_by_pointer!(CommandResult);

interface! {
    /// Command trees, running commands and permissions.
    pub interface Commands = "hybrid.commands" (1, 9), export hybrid_commands {
        /// Adds a command tree, also after `load`: the server adds the trees registered during
        /// a tick at its next tick and sends every player its command tree again. A top-level
        /// name of a server command replaces it (the server's stays as `minecraft:<name>`), one
        /// of an earlier plugin is skipped. [`Commands::remove`] removes a tree; adding one of
        /// the name again afterwards replaces it.
        fn add(plugin: PluginId, spec: In<CommandSpec>) [host];
        /// Runs a command line (without `/`) as the console in the next global phase.
        fn run_console(plugin: PluginId, line: Str) [global];
        /// Sends an online player its command tree again (after its permissions changed);
        /// [`status::NOT_FOUND`] for a player who is offline.
        fn update(plugin: PluginId, player: Uuid) [global];
        /// Registers a permission node with who has it when no provider decides (from
        /// [`permission_default`]); `node.*` patterns are not expanded.
        fn register_permission(plugin: PluginId, node: Str, fallback: u32) [host];
        /// Whether a player has a permission node (0 or 1): the permission provider's answer,
        /// else the node's default.
        fn has_permission(plugin: PluginId, player: Uuid, node: Str) -> Bool [host];
        /// (1.1) Runs a command line (without `/`) now, in the calling context, on `world` as
        /// `sender` and answers how it ended, like Paper's `dispatchCommand`. The console
        /// (`world` the overworld) runs at the world spawn with level 4, a player with its own
        /// level, another entity with level 0, a command block with level 2 at its position.
        /// The line runs on `world` only: what `execute in` sends to another world continues
        /// there in that world's next tick. The sender's feedback goes out as usual; no
        /// `ServerCommandEvent` fires. Commands plugins added during this tick exist already;
        /// a command of the calling plugin the line runs (`execute as @a run <its command>`)
        /// reaches it nested, with its own context. A command run from inside a running
        /// command nests at most 16 deep, then [`status::ERROR`]. [`status::WRONG_OWNER`] when the context
        /// does not own `world` (e.g. the read-only view of an event while the world ticks:
        /// queue the line for the world's owner with the same sender, never as the console);
        /// [`status::NOT_FOUND`] for a player or entity sender that is not in `world`.
        fn run(ctx: Ctx, world: WorldHandle, sender: In<Sender>, line: Str) -> CommandResult [write(world)];
        /// (1.2) The top-level commands of the server's command tree (Vanilla's, the
        /// server's and the plugins' added so far) in registration order, with the permission
        /// nodes they are checked by (Bukkit's `minecraft.command.<name>` for Vanilla's).
        fn server_commands(plugin: PluginId) -> Each<ServerCommand> [global];
        /// Since 1.4. Grants (`value` non-zero) or denies a permission node to an online
        /// player for `ticks` server ticks (0: until revoked or the player leaves), as Bukkit's
        /// `PermissionAttachment`: the host answers `has_permission` and the checks of command
        /// nodes from the newest grant of the node before it asks the permission provider.
        /// The player gets its command tree again and `PERMISSIONS_CHANGED` fires. Writes the
        /// grant's handle; the plugin's grants end when it is disabled.
        /// [`status::NOT_FOUND`] for a player who is offline.
        fn grant(plugin: PluginId, player: Uuid, node: Str, value: Bool, ticks: u32) -> u64 [global];
        /// Since 1.4. Ends a grant of the plugin (the player gets its command tree again and
        /// `PERMISSIONS_CHANGED` fires); [`status::NOT_FOUND`] for one that ended already.
        fn revoke(plugin: PluginId, grant: u64) [global];
        /// Since 1.4. Removes a top-level command the plugin added (a server command it
        /// replaced comes back under its name); every player gets its command tree again.
        /// Writes whether the plugin had a command of that name.
        fn remove(plugin: PluginId, name: Str) -> Bool [host];
        /// Since 1.5. The command storage compound of an id (`CommandStorage.get`, what
        /// `/data get storage` reads): uncompressed NBT with a named root compound, an empty
        /// one when the id has none. [`status::INVALID`] for an id that is no resource location.
        fn storage(plugin: PluginId, id: Str) -> Bytes [global];
        /// Since 1.5. Replaces the command storage compound of an id (`CommandStorage.set`,
        /// saved with the world): `nbt` is uncompressed NBT with a named root compound, an
        /// empty one removes the id. [`status::INVALID`] for an id that is no resource location
        /// or data that is no compound.
        fn set_storage(plugin: PluginId, id: Str, nbt: Bytes) [global];
        /// Since 1.5. The ids of the command storage that hold a compound
        /// (`CommandStorage.keys`).
        fn storage_keys(plugin: PluginId) -> Each<Str> [global];
        /// Since 1.9. Appends `text` to the answer ([`Sender::answer`]) of the remote command
        /// that runs there now, from any thread. End each message with a line break; colours
        /// are `§` codes, which RCON clients get as they are. [`status::NOT_FOUND`] once the
        /// answer went out: such output is lost, as on Paper, unless the same connection runs
        /// its next command by then. It never reaches another client.
        /// [`status::LIMIT`] when the answer is longer than 1 MiB.
        fn answer(plugin: PluginId, answer: u64, text: Str) [global];
        /// Since 1.9. Lets the answer of the remote command that runs there now wait until
        /// [`Commands::release_answer`], for a command that continues after its callback (in a
        /// later tick); writes the hold's handle. No tick waits, only the remote client, and at
        /// most 5 seconds: then the answer goes out as it is. A disabled plugin's holds end.
        /// [`status::NOT_FOUND`] when no command runs there, [`status::LIMIT`] when the plugin
        /// holds the answer 16 times.
        fn hold_answer(plugin: PluginId, answer: u64) -> u64 [global];
        /// Since 1.9. Ends a hold of the plugin; [`status::NOT_FOUND`] for one that ended
        /// already.
        fn release_answer(plugin: PluginId, hold: u64) [global];
    }
}

unit!(Commands);
