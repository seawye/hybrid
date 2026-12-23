//! The subcommands of `hybrid` and their permission nodes.

use super::{ScheduleOp, level};

/// The subcommands of Hybrid's own `hybrid` (`soul`) command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HybridOp {
    /// `hybrid [help [<page>]]`: the subcommands the source may use, in pages.
    Help,
    /// `hybrid version`.
    Version,
    /// `hybrid status`: version, uptime, TPS, MSPT, memory, CPU and the worlds.
    Status,
    /// Paper's `tps` (also `hybrid:tps`).
    Tps,
    /// Paper's `mspt` (also `hybrid:mspt`).
    Mspt,
    /// `hybrid profile [<seconds>]`.
    Profile,
    /// `hybrid lag [<seconds>]`: starts a lag measurement.
    Lag,
    /// `hybrid lag stop`.
    LagStop,
    /// `hybrid lag (chunks|entities|blocks|worlds|plugins) [<page>]`: a ranking of the last
    /// lag report.
    LagShow,
    /// `hybrid chunks [<world>]`.
    Chunks,
    /// `hybrid entities [<world> [<type>]]`.
    Entities,
    /// `hybrid memory`.
    Memory,
    /// `hybrid reload config`.
    ReloadConfig,
    /// `hybrid config`: the sections of `hybrid.toml` (#615).
    Config,
    /// `hybrid config list [<section>] [<page>]`.
    ConfigList,
    /// `hybrid config get <key>`.
    ConfigGet,
    /// `hybrid config set <key> <value>`.
    ConfigSet,
    /// `hybrid config reset <key>`.
    ConfigReset,
    /// `hybrid config search <text>`.
    ConfigSearch,
    /// `hybrid debug <player>`.
    Debug,
    /// `hybrid session`: the session recording (#374), only with `debug.session-recording`.
    Session,
    /// `hybrid session mark [<note>]`.
    SessionMark,
    /// `hybrid plugins [list]`: the plugins with their state and version.
    Plugins,
    /// `hybrid plugins reload [<plugin>]`: every hosted (Java) plugin, or one.
    PluginsReload,
    /// `hybrid plugins enable <plugin>`.
    PluginsEnable,
    /// `hybrid plugins disable <plugin>`.
    PluginsDisable,
    /// `hybrid plugins load [<file>]`: a plugin jar added while the server runs (none: the
    /// jars to choose from).
    PluginsLoad,
    /// `hybrid restart [<seconds> [<reason>]]`: a restart after a countdown.
    Restart,
    /// `hybrid restart cancel`.
    RestartCancel,
    /// `hybrid restart update [<seconds> [<reason>]]`: a restart onto the new server
    /// program waiting next to the running one.
    RestartUpdate,
    /// `hybrid update [<seconds> [<reason>]]`: asks GitHub at once for a newer build of
    /// `updates.channel`, downloads and verifies it, then restarts onto it like `restart update`.
    Update,
    /// `hybrid update cancel`: like `restart cancel`.
    UpdateCancel,
    /// `hybrid update download`: only downloads it, for the next start or restart.
    UpdateDownload,
    /// `hybrid backup status`.
    BackupStatus,
    /// `hybrid backup [now] [<name>]`.
    BackupNow,
    /// `hybrid backup list`.
    BackupList,
    /// `hybrid backup restore [<backup>]`: what a restore would do, or the scheduled one.
    BackupRestore,
    /// `hybrid backup restore <backup> confirm`: restores at the next start.
    BackupRestoreConfirm,
    /// `hybrid backup restore cancel`.
    BackupRestoreCancel,
    /// `hybrid backup export <backup>`: an incremental backup as one zip archive.
    BackupExport,
    /// `hybrid backup save`: what the worlds still have to write.
    BackupSave,
    /// `hybrid schedule ...`: the scheduled tasks (#716).
    Schedule(ScheduleOp),
    /// `hybrid players [<page>]`.
    Players,
    /// `hybrid ping [<player>]`.
    Ping,
    /// `hybrid worlds`.
    Worlds,
    /// `hybrid pregen start [<world>] [center <x> <z> | spawn] [radius <radius>
    /// [blocks|chunks]] [shape square|circle]`, `... start [<world>] worldborder`: shows what
    /// it would cost and asks for `confirm`.
    PregenStart,
    /// `hybrid pregen confirm`: starts what `start` showed.
    PregenConfirm,
    /// `hybrid pregen status`.
    PregenStatus,
    /// `hybrid pregen pause [<world>]`.
    PregenPause,
    /// `hybrid pregen continue [<world>]` (also `resume`).
    PregenResume,
    /// `hybrid pregen cancel [<world>]`.
    PregenCancel,
    /// `hybrid dump`: a zip for bug reports.
    Dump,
    /// `hybrid tunnel [status]`: the tunnel to the relay (#673).
    Tunnel,
    /// `hybrid tunnel on`.
    TunnelOn,
    /// `hybrid tunnel on confirm`: on also with `online-mode=false`.
    TunnelOnConfirm,
    /// `hybrid tunnel off`.
    TunnelOff,
    /// `hybrid tunnel name [<name>]`: an own tunnel name, or the default one.
    TunnelName,
    /// `hybrid multiversion [blocks [<version> [<page>]]]`: the stand-in blocks clients of
    /// older versions see, with the server owner's (`multiversion-blocks.toml`).
    Multiversion,
}

impl HybridOp {
    /// Whether running it may change a world, a player or the simulation's settings in a way a
    /// session replay on Vanilla cannot follow (the session recording marks it). Not:
    /// information, measurements, client displays and restarts (their kicks are
    /// recorded leaves), backups (only saves, a restore comes at the next start), schedules
    /// (their tasks count when they run). Exhaustive: every new subcommand must be classified
    /// here.
    #[must_use]
    pub const fn changes_replay(self) -> bool {
        match self {
            Self::ReloadConfig
            | Self::ConfigSet
            | Self::ConfigReset
            | Self::PluginsReload
            | Self::PluginsEnable
            | Self::PluginsDisable
            | Self::PluginsLoad
            | Self::PregenConfirm
            | Self::PregenResume => true,
            Self::Help
            | Self::Version
            | Self::Status
            | Self::Tps
            | Self::Mspt
            | Self::Profile
            | Self::Lag
            | Self::LagStop
            | Self::LagShow
            | Self::Chunks
            | Self::Entities
            | Self::Memory
            | Self::Config
            | Self::ConfigList
            | Self::ConfigGet
            | Self::ConfigSearch
            | Self::Debug
            | Self::Session
            | Self::SessionMark
            | Self::Plugins
            | Self::Restart
            | Self::RestartCancel
            | Self::RestartUpdate
            | Self::Update
            | Self::UpdateCancel
            | Self::UpdateDownload
            | Self::BackupStatus
            | Self::BackupNow
            | Self::BackupList
            | Self::BackupRestore
            | Self::BackupRestoreConfirm
            | Self::BackupRestoreCancel
            | Self::BackupExport
            | Self::BackupSave
            | Self::Schedule(_)
            | Self::Players
            | Self::Ping
            | Self::Worlds
            | Self::PregenStart
            | Self::PregenStatus
            | Self::PregenPause
            | Self::PregenCancel
            | Self::Dump
            | Self::Tunnel
            | Self::TunnelOn
            | Self::TunnelOnConfirm
            | Self::TunnelOff
            | Self::TunnelName
            | Self::Multiversion => false,
        }
    }

    /// Permission node of `hybrid ping <player>` (another player's ping), with its default
    /// level.
    pub const PING_OTHERS: (&'static str, u8) = ("hybrid.command.ping.others", level::GAMEMASTERS);
    /// Permission node of Paper's `tps`, with its default level.
    pub const TPS: (&'static str, u8) = ("hybrid.command.tps", level::GAMEMASTERS);
    /// Permission node of Paper's `mspt`, with its default level.
    pub const MSPT: (&'static str, u8) = ("hybrid.command.mspt", level::GAMEMASTERS);

    /// The subcommands with their permission nodes and default permission levels, in help
    /// order.
    pub const SUBCOMMANDS: [(HybridOp, &'static str, &'static str, u8); 23] = [
        (
            HybridOp::Version,
            "version",
            "hybrid.command.version",
            level::ALL,
        ),
        (
            HybridOp::Status,
            "status",
            "hybrid.command.status",
            level::ADMINS,
        ),
        (
            HybridOp::Memory,
            "memory",
            "hybrid.command.memory",
            level::ADMINS,
        ),
        (
            HybridOp::Chunks,
            "chunks",
            "hybrid.command.chunks",
            level::ADMINS,
        ),
        (
            HybridOp::Entities,
            "entities",
            "hybrid.command.entities",
            level::ADMINS,
        ),
        (
            HybridOp::Profile,
            "profile",
            "hybrid.command.profile",
            level::OWNERS,
        ),
        (HybridOp::Lag, "lag", "hybrid.command.lag", level::ADMINS),
        (
            HybridOp::ReloadConfig,
            "reload",
            "hybrid.command.reload",
            level::OWNERS,
        ),
        (
            HybridOp::Config,
            "config",
            "hybrid.command.config",
            level::OWNERS,
        ),
        (
            HybridOp::Debug,
            "debug",
            "hybrid.command.debug",
            level::OWNERS,
        ),
        (
            HybridOp::Session,
            "session",
            "hybrid.command.session",
            level::GAMEMASTERS,
        ),
        (
            HybridOp::Plugins,
            "plugins",
            "hybrid.command.plugins",
            level::OWNERS,
        ),
        (
            HybridOp::Players,
            "players",
            "hybrid.command.players",
            level::ADMINS,
        ),
        (HybridOp::Ping, "ping", "hybrid.command.ping", level::ALL),
        (
            HybridOp::Worlds,
            "worlds",
            "hybrid.command.worlds",
            level::ADMINS,
        ),
        (
            HybridOp::Restart,
            "restart",
            "hybrid.command.restart",
            level::OWNERS,
        ),
        (
            HybridOp::Update,
            "update",
            "hybrid.command.update",
            level::OWNERS,
        ),
        (
            HybridOp::BackupStatus,
            "backup",
            "hybrid.command.backup",
            level::OWNERS,
        ),
        (
            HybridOp::Schedule(ScheduleOp::List),
            "schedule",
            "hybrid.command.schedule",
            level::OWNERS,
        ),
        (
            HybridOp::PregenStatus,
            "pregen",
            "hybrid.command.pregen",
            level::OWNERS,
        ),
        (HybridOp::Dump, "dump", "hybrid.command.dump", level::OWNERS),
        (
            HybridOp::Tunnel,
            "tunnel",
            "hybrid.command.tunnel",
            level::OWNERS,
        ),
        (
            HybridOp::Multiversion,
            "multiversion",
            "hybrid.command.multiversion",
            level::OWNERS,
        ),
    ];
}
