//! Syntax of the system commands: debug, fetchprofile, jfr, random, schedule, spectate,
//! stopwatch, test, version, waypoint.

use hybrid_command::{ArgumentType, Builder, Dispatcher, StringKind, argument, literal};
use hybrid_data::names;

use super::{
    CommandId, FetchProfileOp, HybridOp, RandomOp, StopwatchOp, TestOp, WaypointOp, level, suggest,
};

fn int() -> ArgumentType {
    ArgumentType::Integer {
        min: None,
        max: None,
    }
}

fn entity() -> ArgumentType {
    ArgumentType::Entity {
        single: true,
        players_only: false,
    }
}

/// `DebugCommand`.
pub(super) fn register_debug(d: &mut Dispatcher<CommandId>) {
    d.register(
        literal("debug")
            .requires(level::ADMINS)
            .then(literal("start").executes(CommandId::DebugStart))
            .then(literal("stop").executes(CommandId::DebugStop))
            .then(
                literal("function").requires(level::ADMINS).then(
                    argument("name", ArgumentType::Function)
                        .suggests(suggest::FUNCTIONS)
                        .executes(CommandId::DebugFunction),
                ),
            ),
    );
}

/// `RandomCommand`.
pub(super) fn register_random(d: &mut Dispatcher<CommandId>) {
    let draw = |name: &str, op: RandomOp| {
        literal(name).then(
            argument("range", ArgumentType::IntRange)
                .executes(CommandId::Random(op))
                .then(
                    argument("sequence", ArgumentType::Identifier)
                        .suggests(suggest::RANDOM_SEQUENCES)
                        .requires(level::GAMEMASTERS)
                        .executes(CommandId::Random(op)),
                ),
        )
    };
    let seed = |op: RandomOp| {
        let id = CommandId::Random(op);
        argument("seed", int()).executes(id).then(
            argument("includeWorldSeed", ArgumentType::Bool)
                .executes(id)
                .then(argument("includeSequenceId", ArgumentType::Bool).executes(id)),
        )
    };
    d.register(
        literal("random")
            .then(draw("value", RandomOp::Value))
            .then(draw("roll", RandomOp::Roll))
            .then(
                literal("reset")
                    .requires(level::GAMEMASTERS)
                    .then(
                        literal("*")
                            .executes(CommandId::Random(RandomOp::ResetAll))
                            .then(seed(RandomOp::ResetAllWithDefaults)),
                    )
                    .then(
                        argument("sequence", ArgumentType::Identifier)
                            .suggests(suggest::RANDOM_SEQUENCES)
                            .executes(CommandId::Random(RandomOp::Reset))
                            .then(seed(RandomOp::ResetWithSeed)),
                    ),
            ),
    );
}

/// `FetchProfileCommand`.
pub(super) fn register_fetch_profile(d: &mut Dispatcher<CommandId>) {
    let fetch = CommandId::FetchProfile;
    d.register(
        literal("fetchprofile")
            .requires(level::GAMEMASTERS)
            .then(
                literal("name").then(
                    argument("name", ArgumentType::String(StringKind::GreedyPhrase))
                        .executes(fetch(FetchProfileOp::Name)),
                ),
            )
            .then(
                literal("id")
                    .then(argument("id", ArgumentType::Uuid).executes(fetch(FetchProfileOp::Id))),
            )
            .then(
                literal("entity")
                    .then(argument("entity", entity()).executes(fetch(FetchProfileOp::Entity))),
            ),
    );
}

/// `ScheduleCommand`.
pub(super) fn register_schedule(d: &mut Dispatcher<CommandId>) {
    d.register(
        literal("schedule")
            .requires(level::GAMEMASTERS)
            .then(
                literal("function").then(
                    argument("function", ArgumentType::Function)
                        .suggests(suggest::FUNCTIONS)
                        .then(
                            argument("time", ArgumentType::Time { min: 0 })
                                .executes(CommandId::ScheduleFunction(true))
                                .then(
                                    literal("append").executes(CommandId::ScheduleFunction(false)),
                                )
                                .then(
                                    literal("replace").executes(CommandId::ScheduleFunction(true)),
                                ),
                        ),
                ),
            )
            .then(
                literal("clear").then(
                    argument("function", ArgumentType::Identifier)
                        .suggests(suggest::SCHEDULED)
                        .executes(CommandId::ScheduleClear),
                ),
            ),
    );
}

/// `VersionCommand` (with the dedicated server's permission check), as `label`.
pub(super) fn register_version(d: &mut Dispatcher<CommandId>, label: &str) {
    d.register(
        literal(label)
            .requires(level::GAMEMASTERS)
            .executes(CommandId::Version),
    );
}

/// Paper's `plugins` and its alias `pl`.
pub(super) fn register_plugins(d: &mut Dispatcher<CommandId>) {
    for label in ["plugins", "pl"] {
        d.register(
            literal(label)
                .permission("bukkit.command.plugins")
                .executes(CommandId::Plugins),
        );
    }
}

/// Paper's `/paper` admin subcommands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaperOp {
    /// `/paper version`.
    Version,
    /// `/paper dumpplugins`.
    DumpPlugins,
    /// `/paper entity list [<world>]`.
    EntityList,
    /// `/paper chunkinfo [<world>]`.
    ChunkInfo,
    /// `/paper mobcaps [<world>]`.
    Mobcaps,
}

/// Paper's `paper` admin command (`version`, `dumpplugins`, `entity list`, `chunkinfo`,
/// `mobcaps`).
pub(super) fn register_paper(d: &mut Dispatcher<CommandId>) {
    let world = || argument("world", ArgumentType::Dimension);
    for label in ["paper", "paper:paper"] {
        d.register(
            literal(label)
                .permission_or_level("bukkit.command.paper", level::OWNERS)
                .then(literal("version").executes(CommandId::Paper(PaperOp::Version)))
                .then(literal("dumpplugins").executes(CommandId::Paper(PaperOp::DumpPlugins)))
                .then(
                    literal("entity").then(
                        literal("list")
                            .executes(CommandId::Paper(PaperOp::EntityList))
                            .then(world().executes(CommandId::Paper(PaperOp::EntityList))),
                    ),
                )
                .then(
                    literal("chunkinfo")
                        .executes(CommandId::Paper(PaperOp::ChunkInfo))
                        .then(world().executes(CommandId::Paper(PaperOp::ChunkInfo))),
                )
                .then(
                    literal("mobcaps")
                        .executes(CommandId::Paper(PaperOp::Mobcaps))
                        .then(world().executes(CommandId::Paper(PaperOp::Mobcaps))),
                ),
        );
    }
}

/// Bukkit's `version [<plugin>]` and its aliases `ver` and `about`.
pub(super) fn register_bukkit_version(d: &mut Dispatcher<CommandId>) {
    for label in ["version", "ver", "about"] {
        d.register(
            literal(label)
                .permission("bukkit.command.version")
                .executes(CommandId::BukkitVersion)
                .then(
                    argument("plugin", ArgumentType::String(StringKind::GreedyPhrase))
                        .suggests(suggest::PLUGINS)
                        .executes(CommandId::BukkitVersion),
                ),
        );
    }
}

/// Hybrid's own `hybrid <sub>` and its alias `soul`, also namespaced `hybrid:`; Paper's
/// `tps` and `mspt` as commands of their own, without a namespace only with `options.bukkit`.
/// `session` and `replay` only exist with their settings. Each subcommand needs its node
/// `hybrid.command.<sub>`, which a permission plugin can grant or deny; without its answer
/// the default permission level of [`HybridOp::SUBCOMMANDS`].
pub(super) fn register_hybrid(d: &mut Dispatcher<CommandId>, options: super::ServerCommands) {
    let run = CommandId::Hybrid;
    let world = || argument("world", ArgumentType::Dimension);
    for label in ["hybrid", "soul", "hybrid:hybrid", "hybrid:soul"] {
        let mut root = operator_nodes(
            literal(label)
                .executes(run(HybridOp::Help))
                .then(
                    literal("help")
                        .executes(run(HybridOp::Help))
                        .then(page().executes(run(HybridOp::Help))),
                )
                .then(guarded(
                    HybridOp::Version,
                    literal("version").executes(run(HybridOp::Version)),
                ))
                .then(guarded(
                    HybridOp::Status,
                    literal("status").executes(run(HybridOp::Status)),
                ))
                .then(guarded(
                    HybridOp::Profile,
                    literal("profile").executes(run(HybridOp::Profile)).then(
                        argument(
                            "seconds",
                            ArgumentType::Integer {
                                min: Some(1),
                                max: Some(600),
                            },
                        )
                        .suggests(suggest::HYBRID_SECONDS)
                        .executes(run(HybridOp::Profile)),
                    ),
                ))
                .then(guarded(HybridOp::Lag, lag_node()))
                .then(guarded(
                    HybridOp::Chunks,
                    literal("chunks")
                        .executes(run(HybridOp::Chunks))
                        .then(world().executes(run(HybridOp::Chunks))),
                ))
                .then(guarded(
                    HybridOp::Entities,
                    literal("entities").executes(run(HybridOp::Entities)).then(
                        world().executes(run(HybridOp::Entities)).then(
                            argument(
                                "type",
                                ArgumentType::Resource {
                                    registry: names::registry::ENTITY_TYPE,
                                },
                            )
                            .executes(run(HybridOp::Entities)),
                        ),
                    ),
                ))
                .then(guarded(
                    HybridOp::Memory,
                    literal("memory").executes(run(HybridOp::Memory)),
                ))
                .then(guarded(
                    HybridOp::ReloadConfig,
                    literal("reload").then(literal("config").executes(run(HybridOp::ReloadConfig))),
                ))
                .then(guarded(
                    HybridOp::Debug,
                    literal("debug").then(
                        argument(
                            "player",
                            ArgumentType::Entity {
                                single: true,
                                players_only: true,
                            },
                        )
                        .executes(run(HybridOp::Debug)),
                    ),
                ))
                .then(guarded(HybridOp::Plugins, plugins_node())),
        );
        if options.session {
            root = root.then(guarded(
                HybridOp::Session,
                literal("session").executes(run(HybridOp::Session)).then(
                    literal("mark").executes(run(HybridOp::SessionMark)).then(
                        argument("note", ArgumentType::String(StringKind::GreedyPhrase))
                            .executes(run(HybridOp::SessionMark)),
                    ),
                ),
            ));
        }
        d.register(root);
    }
    let mut short = vec!["hybrid:tps", "hybrid:mspt"];
    if options.bukkit {
        short.extend(["tps", "mspt"]);
    }
    for label in short {
        let (op, (node, level)) = if label.ends_with("tps") {
            (HybridOp::Tps, HybridOp::TPS)
        } else {
            (HybridOp::Mspt, HybridOp::MSPT)
        };
        d.register(
            literal(label)
                .executes(run(op))
                .permission_or_level(node, level),
        );
    }
}

/// `hybrid lag [<seconds>]`, `lag stop` and `lag <ranking> [<page>]`.
fn lag_node() -> Builder<CommandId> {
    let run = CommandId::Hybrid;
    let mut node = literal("lag")
        .executes(run(HybridOp::Lag))
        .then(
            argument(
                "seconds",
                ArgumentType::Integer {
                    min: Some(1),
                    max: Some(300),
                },
            )
            .suggests(suggest::HYBRID_SECONDS)
            .executes(run(HybridOp::Lag)),
        )
        .then(literal("stop").executes(run(HybridOp::LagStop)));
    for ranking in ["chunks", "entities", "blocks", "worlds", "plugins"] {
        node = node.then(
            literal(ranking)
                .executes(run(HybridOp::LagShow))
                .then(page().executes(run(HybridOp::LagShow))),
        );
    }
    node
}

/// A subcommand node with its permission node and default level of
/// [`HybridOp::SUBCOMMANDS`].
fn guarded(op: HybridOp, node: Builder<CommandId>) -> Builder<CommandId> {
    let (_, _, permission, default) = HybridOp::SUBCOMMANDS
        .into_iter()
        .find(|(o, ..)| *o == op)
        .unwrap_or((op, "", "hybrid.command", level::OWNERS));
    node.permission_or_level(permission, default)
}

/// `<seconds> [<reason>]` of a restart.
fn restart_seconds(op: HybridOp) -> Builder<CommandId> {
    argument(
        "seconds",
        ArgumentType::Integer {
            min: Some(0),
            max: Some(86_400),
        },
    )
    .suggests(suggest::HYBRID_SECONDS)
    .executes(CommandId::Hybrid(op))
    .then(reason(op))
}

fn reason(op: HybridOp) -> Builder<CommandId> {
    argument("reason", ArgumentType::String(StringKind::GreedyPhrase))
        .executes(CommandId::Hybrid(op))
}

/// `<page>` of a list in pages.
fn page() -> Builder<CommandId> {
    argument(
        "page",
        ArgumentType::Integer {
            min: Some(1),
            max: None,
        },
    )
}

/// The `name` of a backup: greedy, so that every text reaches the command's check of the name.
fn backup_name() -> Builder<CommandId> {
    argument("name", ArgumentType::String(StringKind::GreedyPhrase))
        .executes(CommandId::Hybrid(HybridOp::BackupNow))
}

/// A `<backup>` of `/hybrid backup restore|export`: `latest`, a time stamp or a name.
fn backup_arg(op: HybridOp) -> Builder<CommandId> {
    argument("backup", ArgumentType::String(StringKind::SingleWord))
        .suggests(suggest::HYBRID_BACKUPS)
        .executes(CommandId::Hybrid(op))
}

fn one_player() -> ArgumentType {
    ArgumentType::Entity {
        single: true,
        players_only: true,
    }
}

/// The operator subcommands: `players`, `ping`, `worlds`, `restart`, `update`, `backup`,
/// `pregen`, `dump`, `tunnel` and `multiversion`.
fn operator_nodes(root: Builder<CommandId>) -> Builder<CommandId> {
    let run = CommandId::Hybrid;
    let status = |name: &str, op: HybridOp| literal(name).executes(run(op));
    root.then(guarded(
        HybridOp::Players,
        status("players", HybridOp::Players).then(page().executes(run(HybridOp::Players))),
    ))
    .then(guarded(
        HybridOp::Ping,
        status("ping", HybridOp::Ping)
            .then(argument("player", one_player()).executes(run(HybridOp::Ping))),
    ))
    .then(guarded(
        HybridOp::Worlds,
        status("worlds", HybridOp::Worlds),
    ))
    .then(guarded(
        HybridOp::Restart,
        status("restart", HybridOp::Restart)
            .then(status("cancel", HybridOp::RestartCancel))
            .then(
                status("update", HybridOp::RestartUpdate)
                    .then(restart_seconds(HybridOp::RestartUpdate)),
            )
            .then(restart_seconds(HybridOp::Restart)),
    ))
    .then(guarded(
        HybridOp::Update,
        status("update", HybridOp::Update)
            .then(status("cancel", HybridOp::UpdateCancel))
            .then(status("download", HybridOp::UpdateDownload))
            .then(restart_seconds(HybridOp::Update)),
    ))
    .then(guarded(
        HybridOp::BackupStatus,
        status("backup", HybridOp::BackupNow)
            .then(backup_name())
            .then(status("status", HybridOp::BackupStatus))
            .then(status("save", HybridOp::BackupSave))
            .then(status("now", HybridOp::BackupNow).then(backup_name()))
            .then(
                status("list", HybridOp::BackupList)
                    .then(page().executes(run(HybridOp::BackupList))),
            )
            .then(
                status("restore", HybridOp::BackupRestore)
                    .then(status("cancel", HybridOp::BackupRestoreCancel))
                    .then(
                        backup_arg(HybridOp::BackupRestore)
                            .then(status("confirm", HybridOp::BackupRestoreConfirm)),
                    ),
            )
            .then(literal("export").then(backup_arg(HybridOp::BackupExport))),
    ))
    .then(guarded(
        HybridOp::Schedule(ScheduleOp::List),
        schedule_node(),
    ))
    .then(guarded(HybridOp::PregenStatus, pregen_node()))
    .then(guarded(HybridOp::Config, config_node()))
    .then(guarded(HybridOp::Dump, status("dump", HybridOp::Dump)))
    .then(guarded(
        HybridOp::Tunnel,
        status("tunnel", HybridOp::Tunnel)
            .then(status("status", HybridOp::Tunnel))
            .then(
                status("on", HybridOp::TunnelOn).then(status("confirm", HybridOp::TunnelOnConfirm)),
            )
            .then(status("off", HybridOp::TunnelOff))
            .then(
                status("name", HybridOp::TunnelName).then(
                    argument("name", ArgumentType::String(StringKind::SingleWord))
                        .executes(run(HybridOp::TunnelName)),
                ),
            ),
    ))
    .then(guarded(
        HybridOp::Multiversion,
        status("multiversion", HybridOp::Multiversion).then(
            status("blocks", HybridOp::Multiversion).then(
                argument("version", ArgumentType::String(StringKind::SingleWord))
                    .executes(run(HybridOp::Multiversion))
                    .then(page().executes(run(HybridOp::Multiversion))),
            ),
        ),
    ))
}

/// The subcommands of `hybrid schedule` (#716).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScheduleOp {
    /// `schedule [list [<page>]]`.
    List,
    /// `schedule add <name> restart <when>`.
    AddRestart,
    /// `schedule add <name> backup <when>`.
    AddBackup,
    /// `schedule add <name> announce "<when>" <text>`.
    AddAnnounce,
    /// `schedule add <name> command "<when>" <command>`.
    AddCommand,
    /// `schedule remove <task>`.
    Remove,
    /// `schedule run <task>`: now.
    Run,
    /// `schedule skip <task>`: its next run (again: not).
    Skip,
    /// `schedule pause <task>`.
    Pause,
    /// `schedule resume <task>`.
    Resume,
}

/// `hybrid schedule [list [<page>]] | add <name> <type> <when> [<text>] | remove|run|skip|
/// pause|resume <task>`: each action with its own permission node (default level 4).
fn schedule_node() -> Builder<CommandId> {
    let run = |op| CommandId::Hybrid(HybridOp::Schedule(op));
    let task = |name: &str, node: &'static str, op| {
        literal(name).permission_or_level(node, level::OWNERS).then(
            argument("task", ArgumentType::String(StringKind::SingleWord))
                .suggests(suggest::HYBRID_SCHEDULE_TASKS)
                .executes(run(op)),
        )
    };
    let simple = |kind: &str, op| {
        literal(kind).then(
            argument("when", ArgumentType::String(StringKind::GreedyPhrase))
                .suggests(suggest::HYBRID_SCHEDULE_WHEN)
                .executes(run(op)),
        )
    };
    let with_text = |kind: &str, op| {
        literal(kind).then(
            argument("when", ArgumentType::String(StringKind::QuotablePhrase))
                .suggests(suggest::HYBRID_SCHEDULE_WHEN_QUOTED)
                .then(
                    argument("text", ArgumentType::String(StringKind::GreedyPhrase))
                        .executes(run(op)),
                ),
        )
    };
    literal("schedule")
        .executes(run(ScheduleOp::List))
        .then(
            literal("list")
                .executes(run(ScheduleOp::List))
                .then(page().executes(run(ScheduleOp::List))),
        )
        .then(
            literal("add")
                .permission_or_level("hybrid.command.schedule.add", level::OWNERS)
                .then(
                    argument("name", ArgumentType::String(StringKind::SingleWord))
                        .then(simple("restart", ScheduleOp::AddRestart))
                        .then(simple("backup", ScheduleOp::AddBackup))
                        .then(with_text("announce", ScheduleOp::AddAnnounce))
                        .then(with_text("command", ScheduleOp::AddCommand)),
                ),
        )
        .then(task(
            "remove",
            "hybrid.command.schedule.remove",
            ScheduleOp::Remove,
        ))
        .then(task("run", "hybrid.command.schedule.run", ScheduleOp::Run))
        .then(task(
            "skip",
            "hybrid.command.schedule.skip",
            ScheduleOp::Skip,
        ))
        .then(task(
            "pause",
            "hybrid.command.schedule.pause",
            ScheduleOp::Pause,
        ))
        .then(task(
            "resume",
            "hybrid.command.schedule.pause",
            ScheduleOp::Resume,
        ))
}

/// `hybrid config [list [<section>] [<page>] | get <key> | set <key> <value> | reset <key> |
/// search <text>]` (#615). Keys hold dots and world keys a namespace, so the arguments are
/// greedy and parsed by the command; the suggestions complete them part by part.
fn config_node() -> Builder<CommandId> {
    let run = CommandId::Hybrid;
    let rest = |name: &str, provider: &'static str, op: HybridOp| {
        argument(name, ArgumentType::String(StringKind::GreedyPhrase))
            .suggests(provider)
            .executes(run(op))
    };
    literal("config")
        .executes(run(HybridOp::Config))
        .then(literal("list").executes(run(HybridOp::Config)).then(rest(
            "section",
            suggest::HYBRID_CONFIG_SECTION,
            HybridOp::ConfigList,
        )))
        .then(literal("get").then(rest("key", suggest::HYBRID_CONFIG_KEY, HybridOp::ConfigGet)))
        .then(literal("set").then(rest(
            "setting",
            suggest::HYBRID_CONFIG_SET,
            HybridOp::ConfigSet,
        )))
        .then(literal("reset").then(rest(
            "key",
            suggest::HYBRID_CONFIG_KEY,
            HybridOp::ConfigReset,
        )))
        .then(
            literal("search").then(
                argument("text", ArgumentType::String(StringKind::GreedyPhrase))
                    .executes(run(HybridOp::ConfigSearch)),
            ),
        )
}

/// `hybrid pregen [status | start [<world>] [center <x> <z> | spawn] [radius <radius>
/// [blocks|chunks]] [shape square|circle] | start [<world>] worldborder | confirm |
/// pause [<world>] | continue [<world>] | cancel [<world>]]` (`resume` as an alias of
/// `continue`). The options of `start` come in this order, each one optional.
fn pregen_node() -> Builder<CommandId> {
    let run = CommandId::Hybrid;
    let world = || argument("world", ArgumentType::Dimension);
    let control = |name: &str, op: HybridOp| {
        literal(name)
            .executes(run(op))
            .then(world().executes(run(op)))
    };
    literal("pregen")
        .executes(run(HybridOp::PregenStatus))
        .then(literal("status").executes(run(HybridOp::PregenStatus)))
        .then(literal("confirm").executes(run(HybridOp::PregenConfirm)))
        .then(control("pause", HybridOp::PregenPause))
        .then(control("continue", HybridOp::PregenResume))
        .then(control("resume", HybridOp::PregenResume))
        .then(control("cancel", HybridOp::PregenCancel))
        .then(pregen_options(literal("start"), 0))
}

/// The options of `hybrid pregen start` from option `from` on (0 the world, 1 the center,
/// 2 the radius, 3 the shape) below `node`, which runs the command.
fn pregen_options(node: Builder<CommandId>, from: u8) -> Builder<CommandId> {
    let start = CommandId::Hybrid(HybridOp::PregenStart);
    let mut node = node.executes(start);
    if from == 0 {
        node = node
            .then(pregen_options(
                argument("world", ArgumentType::Dimension),
                1,
            ))
            .then(literal("worldborder").executes(start));
    }
    if from <= 1 {
        node = node
            .then(literal("center").then(pregen_options(
                argument("center", ArgumentType::ColumnPos),
                2,
            )))
            .then(pregen_options(literal("spawn"), 2));
        if from == 1 {
            node = node.then(literal("worldborder").executes(start));
        }
    }
    if from <= 2 {
        let radius = || {
            argument(
                "radius",
                ArgumentType::Integer {
                    min: Some(1),
                    max: Some(30_000_000),
                },
            )
            .suggests(suggest::HYBRID_RADIUS)
        };
        node = node.then(
            literal("radius").then(
                pregen_options(radius(), 3)
                    .then(pregen_options(literal("blocks"), 3))
                    .then(pregen_options(literal("chunks"), 3)),
            ),
        );
    }
    if from <= 3 {
        node = node.then(
            literal("shape")
                .then(literal("square").executes(start))
                .then(literal("circle").executes(start)),
        );
    }
    node
}

/// `hybrid plugins [list | reload [<plugin>] | enable <plugin> | disable <plugin> |
/// load [<file>]]`.
fn plugins_node() -> Builder<CommandId> {
    let run = CommandId::Hybrid;
    let plugin = |op: HybridOp| {
        argument("plugin", ArgumentType::String(StringKind::GreedyPhrase))
            .suggests(suggest::PLUGINS)
            .executes(run(op))
    };
    literal("plugins")
        .executes(run(HybridOp::Plugins))
        .then(
            literal("list")
                .executes(run(HybridOp::Plugins))
                .then(page().executes(run(HybridOp::Plugins))),
        )
        .then(
            literal("reload")
                .executes(run(HybridOp::PluginsReload))
                .then(plugin(HybridOp::PluginsReload)),
        )
        .then(literal("enable").then(plugin(HybridOp::PluginsEnable)))
        .then(literal("disable").then(plugin(HybridOp::PluginsDisable)))
        .then(
            literal("load").executes(run(HybridOp::PluginsLoad)).then(
                argument("file", ArgumentType::String(StringKind::GreedyPhrase))
                    .suggests(suggest::PLUGIN_FILES)
                    .executes(run(HybridOp::PluginsLoad)),
            ),
        )
}

/// `SpectateCommand`.
pub(super) fn register_spectate(d: &mut Dispatcher<CommandId>) {
    d.register(
        literal("spectate")
            .requires(level::GAMEMASTERS)
            .executes(CommandId::Spectate)
            .then(
                argument("target", entity())
                    .executes(CommandId::Spectate)
                    .then(
                        argument(
                            "player",
                            ArgumentType::Entity {
                                single: true,
                                players_only: true,
                            },
                        )
                        .executes(CommandId::Spectate),
                    ),
            ),
    );
}

/// `StopwatchCommand`.
pub(super) fn register_stopwatch(d: &mut Dispatcher<CommandId>) {
    let op = CommandId::Stopwatch;
    let id = || argument("id", ArgumentType::Identifier);
    d.register(
        literal("stopwatch")
            .requires(level::GAMEMASTERS)
            .then(literal("create").then(id().executes(op(StopwatchOp::Create))))
            .then(
                literal("query").then(
                    id().suggests(suggest::STOPWATCHES)
                        .then(
                            argument(
                                "scale",
                                ArgumentType::Double {
                                    min: None,
                                    max: None,
                                },
                            )
                            .executes(op(StopwatchOp::Query)),
                        )
                        .executes(op(StopwatchOp::Query)),
                ),
            )
            .then(
                literal("restart").then(
                    id().suggests(suggest::STOPWATCHES)
                        .executes(op(StopwatchOp::Restart)),
                ),
            )
            .then(
                literal("remove").then(
                    id().suggests(suggest::STOPWATCHES)
                        .executes(op(StopwatchOp::Remove)),
                ),
            ),
    );
}

fn test_op(op: TestOp) -> CommandId {
    CommandId::Test(op)
}

/// `TestCommand.runWithRetryOptions`: `[<numberOfTimes> [<untilFailed> ...]]`, `more` adds
/// to `<untilFailed>`.
fn with_retries(
    node: Builder<CommandId>,
    op: TestOp,
    more: impl FnOnce(Builder<CommandId>) -> Builder<CommandId>,
) -> Builder<CommandId> {
    node.executes(test_op(op)).then(
        argument(
            "numberOfTimes",
            ArgumentType::Integer {
                min: Some(0),
                max: None,
            },
        )
        .executes(test_op(op))
        .then(more(
            argument("untilFailed", ArgumentType::Bool).executes(test_op(op)),
        )),
    )
}

/// `TestCommand.runWithRetryOptionsAndBuildInfo`: `... [<rotationSteps> [<testsPerRow>]]`.
fn with_build_info(node: Builder<CommandId>, op: TestOp) -> Builder<CommandId> {
    with_retries(node, op, |until| {
        until.then(
            // `IntegerArgumentType.integer(0, 3)` since 26.4.
            argument(
                "rotationSteps",
                ArgumentType::Integer {
                    min: Some(0),
                    max: Some(3),
                },
            )
            .executes(test_op(op))
            .then(argument("testsPerRow", int()).executes(test_op(op))),
        )
    })
}

/// `TestCommand`.
pub(super) fn register_test(d: &mut Dispatcher<CommandId>) {
    let tests = || {
        argument(
            "tests",
            ArgumentType::ResourceSelector {
                registry: names::registry::TEST_INSTANCE,
            },
        )
        .suggests(suggest::TEST_INSTANCES)
    };
    let plain = |op| with_retries(literal(op_name(op)), op, |b| b);
    let run_failed = with_build_info(
        literal("runfailed").then(with_build_info(
            argument("onlyRequiredTests", ArgumentType::Bool),
            TestOp::RunFailed,
        )),
        TestOp::RunFailed,
    );
    d.register(
        literal("test")
            .requires(level::GAMEMASTERS)
            .then(literal("run").then(with_build_info(tests(), TestOp::Run)))
            .then(
                literal("runmultiple").then(
                    tests()
                        .executes(test_op(TestOp::RunMultiple))
                        .then(argument("amount", int()).executes(test_op(TestOp::RunMultiple))),
                ),
            )
            .then(plain(TestOp::RunThese))
            .then(plain(TestOp::RunClosest))
            .then(plain(TestOp::RunThat))
            .then(run_failed)
            .then(literal("verify").then(tests().executes(test_op(TestOp::Verify))))
            .then(literal("locate").then(tests().executes(test_op(TestOp::Locate))))
            .then(literal("resetclosest").executes(test_op(TestOp::ResetClosest)))
            .then(literal("resetthese").executes(test_op(TestOp::ResetThese)))
            .then(literal("resetthat").executes(test_op(TestOp::ResetThat)))
            .then(literal("clearthat").executes(test_op(TestOp::ClearThat)))
            .then(literal("clearthese").executes(test_op(TestOp::ClearThese)))
            .then(
                literal("clearall")
                    .executes(test_op(TestOp::ClearAll))
                    .then(argument("radius", int()).executes(test_op(TestOp::ClearAll))),
            )
            .then(literal("stop").executes(test_op(TestOp::Stop)))
            .then(
                literal("pos").executes(test_op(TestOp::Pos)).then(
                    argument("var", ArgumentType::String(StringKind::SingleWord))
                        .executes(test_op(TestOp::Pos)),
                ),
            )
            .then(
                literal("create").then(
                    argument("id", ArgumentType::Identifier)
                        .executes(test_op(TestOp::Create))
                        .then(
                            argument("width", int())
                                .executes(test_op(TestOp::Create))
                                .then(argument("height", int()).then(
                                    argument("depth", int()).executes(test_op(TestOp::Create)),
                                )),
                        ),
                ),
            ),
    );
}

fn op_name(op: TestOp) -> &'static str {
    match op {
        TestOp::RunThese => "runthese",
        TestOp::RunClosest => "runclosest",
        _ => "runthat",
    }
}

/// `WaypointCommand`.
pub(super) fn register_waypoint(d: &mut Dispatcher<CommandId>) {
    let op = CommandId::Waypoint;
    d.register(
        literal("waypoint")
            .requires(level::GAMEMASTERS)
            .then(literal("list").executes(op(WaypointOp::List)))
            .then(
                literal("modify").then(
                    argument("waypoint", entity())
                        .then(
                            literal("color")
                                .then(
                                    argument("color", ArgumentType::TeamColor)
                                        .executes(op(WaypointOp::Color)),
                                )
                                .then(
                                    literal("hex").then(
                                        argument("color", ArgumentType::HexColor)
                                            .executes(op(WaypointOp::ColorHex)),
                                    ),
                                )
                                .then(literal("reset").executes(op(WaypointOp::ColorReset))),
                        )
                        .then(
                            literal("style")
                                .then(literal("reset").executes(op(WaypointOp::StyleReset)))
                                .then(
                                    literal("set").then(
                                        argument("style", ArgumentType::Identifier)
                                            .executes(op(WaypointOp::StyleSet)),
                                    ),
                                ),
                        ),
                ),
            ),
    );
}

/// `JfrCommand` (registered when the JVM profiler is available, as on a dedicated server).
pub(super) fn register_jfr(d: &mut Dispatcher<CommandId>) {
    d.register(
        literal("jfr")
            .requires(level::OWNERS)
            .then(literal("start").executes(CommandId::JfrStart))
            .then(literal("stop").executes(CommandId::JfrStop)),
    );
}
