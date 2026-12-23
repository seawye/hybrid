//! Hybrid's own commands (#250): `hybrid <sub>` (`soul`, also `hybrid:`): `version`,
//! `status`, `profile`, `lag`, `chunks`, `entities`, `memory`, `reload config`, `debug`,
//! `session [mark [<note>]]`, and Paper's `tps` and `mspt`. They cost nothing while nobody runs
//! them: everything is read when asked, and what needs every world runs on the worlds between
//! their ticks and answers a moment later.
//!
//! Texts are translatable (`hybrid.command.*`) with their English text as the fallback.
#![allow(
    clippy::cast_precision_loss,
    reason = "statistics, timings and test data: counts and durations stay far below 2^52 and the target ranges"
)]

use hybrid_base::jcast;
use hybrid_data::names;
use std::fmt::Write as _;
use std::path::Path;

use hybrid_base::ChunkPos;
use hybrid_command::error::CommandError;
use hybrid_command::{Arg as ErrArg, Parsed};
use hybrid_command_exec::syntax::{CommandId, HybridOp};
use hybrid_data::entity::EntityTypeId;
use hybrid_protocol::text::style::{self, Rating};
use hybrid_protocol::text::{Arg, ClickEvent, Component, HoverEvent};

use super::Env;
use super::plugins_cmd::{LICENSE, THANKS, WEBSITE};
use super::source::CommandSource;
use crate::diagnostics::{self, Detail, WorldSnapshot};
use crate::global::Global;
use crate::profiler::{Finished, Kind, Report, Row, WorldProfile};
use crate::server::Server;
use crate::tick_rate::TickWindow;
use crate::world::WorldId;

mod memory;
use memory::memory;
#[cfg(test)]
use memory::memory_impl;

/// The windows of `tps`, `mspt` and `hybrid status`: label and ticks (at 20 ticks per second).
const WINDOWS: [(&str, usize); 3] = [("5s", 100), ("1m", 1200), ("5m", 6000)];
/// Default length of `profile`.
const PROFILE_SECONDS: i32 = 10;
/// Entity types `entities` lists.
const TYPES_SHOWN: usize = 10;

pub(super) use hybrid_command_exec::hybrid_help::{arg, t};

pub(super) fn plain(text: impl Into<String>) -> Arg {
    Arg::String(text.into())
}

/// A value argument (white).
pub(super) fn value(text: impl Into<String>) -> Arg {
    arg(style::value(text))
}

/// A name argument (yellow).
pub(super) fn name(text: impl Into<String>) -> Arg {
    arg(style::name(text))
}

/// A count argument with thousands separators.
pub(super) fn count(n: impl Into<u64>) -> Arg {
    value(style::number(n.into()))
}

/// A world's name without the `minecraft:` namespace.
pub(super) fn short(dimension: &str) -> &str {
    dimension.strip_prefix("minecraft:").unwrap_or(dimension)
}

/// A failure with a text of these commands (the client knows no `hybrid.*` key, `%s`
/// passes the translatable text with its fallback on).
pub(super) fn err(key: &str, fallback: &str) -> CommandError {
    CommandError::new(
        "%s",
        vec![ErrArg::Component(Box::new(t(key, fallback, vec![])))],
    )
}

/// Runs a `hybrid` subcommand.
pub(crate) fn run(
    op: HybridOp,
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    env: &mut Env<'_>,
    server: &crate::frame::Frame,
) -> Result<i32, CommandError> {
    let global = &*server.global;
    let frame = &server.shared();
    match op {
        HybridOp::Help => {
            let page = parsed.args.int("page").copied().unwrap_or(1);
            let page = usize::try_from(page).unwrap_or(1);
            for line in super::hybrid_help::help_lines(source, page) {
                source.send_system(&global.parts(), line);
            }
            Ok(1)
        }
        HybridOp::Version => {
            for line in version_lines(&global.edge.version) {
                source.send_system(&global.parts(), line);
            }
            Ok(1)
        }
        HybridOp::Tps => {
            let (windows, rate) = windows(global);
            source.send_system(&global.parts(), tps_line(&windows, rate));
            Ok(windows.first().map_or(0, |w| jcast::d2i(w.tps.round())))
        }
        HybridOp::Mspt => {
            let (windows, rate) = windows(global);
            for line in mspt_lines(&windows, rate) {
                source.send_system(&global.parts(), line);
            }
            Ok(windows.first().map_or(0, |w| jcast::d2i(w.mean.round())))
        }
        HybridOp::Status => on_server(frame, source, Detail::Counts, None, status),
        HybridOp::Memory => on_server(frame, source, Detail::Memory, None, memory),
        HybridOp::Chunks => {
            let world = world_arg(parsed, global)?;
            on_server(frame, source, Detail::Chunks, world, chunks)
        }
        HybridOp::Entities => {
            let world = world_arg(parsed, global)?;
            let only = match parsed.args.identifier("type") {
                Some(id) => Some(EntityTypeId::by_name(id).ok_or_else(|| {
                    CommandError::new(
                        "argument.resource.not_found",
                        vec![
                            ErrArg::Str(id.clone()),
                            ErrArg::Str(names::entity_sub_predicate_type::ENTITY_TYPE.into()),
                        ],
                    )
                })?),
                None => None,
            };
            on_server(frame, source, Detail::Entities(only), world, entities)
        }
        HybridOp::Profile => profile(parsed, source, global),
        HybridOp::Lag | HybridOp::LagStop | HybridOp::LagShow => {
            super::lag_cmd::run(op, parsed, source, global)
        }
        HybridOp::ReloadConfig => reload(source, frame),
        HybridOp::Config
        | HybridOp::ConfigList
        | HybridOp::ConfigGet
        | HybridOp::ConfigSet
        | HybridOp::ConfigReset
        | HybridOp::ConfigSearch => super::config_cmd::run(op, parsed, source, frame),
        HybridOp::Debug => super::hybrid_debug::debug(parsed, source, env, server),
        HybridOp::Schedule(op) => super::schedule_cmd::run(op, parsed, source, frame),
        HybridOp::Session => session(None, source, global, frame),
        HybridOp::SessionMark => {
            let note = parsed.args.string("note").map_or("", String::as_str);
            session(Some(note), source, global, frame)
        }
        HybridOp::Plugins
        | HybridOp::PluginsReload
        | HybridOp::PluginsEnable
        | HybridOp::PluginsDisable
        | HybridOp::PluginsLoad => super::plugin_manager::run(op, parsed, source, server),
        HybridOp::Tunnel
        | HybridOp::TunnelOn
        | HybridOp::TunnelOnConfirm
        | HybridOp::TunnelOff
        | HybridOp::TunnelName => super::tunnel_cmd::run(op, parsed, source, frame),
        HybridOp::Multiversion => super::multiversion_cmd::run(parsed, source, frame),
        // The operator subcommands.
        _ => super::admin_cmd::run(op, parsed, source, env, server),
    }
}

/// `hybrid version`: the version (a click copies it), a thank-you, website and licence.
fn version_lines(version: &str) -> Vec<Component> {
    vec![
        style::header(Component::text("Hybrid")),
        style::value(version)
            .hover(HoverEvent::ShowText(Component::text(
                "Click to copy to clipboard",
            )))
            .click(ClickEvent::CopyToClipboard(version.to_owned())),
        style::text(t("version.thanks", THANKS, vec![])),
        style::field(
            t("version.website", "Website", vec![]),
            style::colored(WEBSITE, style::COMMAND)
                .click(ClickEvent::OpenUrl(WEBSITE.to_owned()))
                .hover(HoverEvent::ShowText(Component::text("Click to open"))),
        ),
        style::field(
            t("version.license", "License", vec![]),
            style::value(LICENSE),
        ),
    ]
}

/// The tick windows and the target tick rate.
fn windows(global: &Global) -> (Vec<TickWindow>, f64) {
    let times = global
        .ticking
        .tick_times
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let windows = WINDOWS
        .iter()
        .map(|(_, ticks)| times.window(*ticks).unwrap_or(EMPTY))
        .collect();
    drop(times);
    (windows, f64::from(global.ticking.tick_rate().tick_rate()))
}

const EMPTY: TickWindow = TickWindow {
    ticks: 0,
    tps: 0.0,
    mean: 0.0,
    p50: 0.0,
    p95: 0.0,
    max: 0.0,
    min: 0.0,
};

/// A TPS value like Paper's: at most the tick rate (`*` when above it), rated.
fn tps_value(tps: f64, rate: f64) -> Component {
    let shown = tps.min(rate);
    let text = format!("{}{shown:.2}", if tps > rate * 1.05 { "*" } else { "" });
    let rating = if shown >= rate * 0.9 {
        Rating::Good
    } else if shown >= rate * 0.75 {
        Rating::Fair
    } else {
        Rating::Bad
    };
    style::rated(text, rating)
}

/// Milliseconds rated by the share of the tick budget.
fn ms_value(ms: f64, rate: f64) -> Component {
    let budget = 1000.0 / rate.max(0.1);
    let rating = if ms < budget * 0.6 {
        Rating::Good
    } else if ms <= budget {
        Rating::Fair
    } else {
        Rating::Bad
    };
    style::rated(format!("{ms:.1}"), rating)
}

/// Paper's `tps` line.
fn tps_line(windows: &[TickWindow], rate: f64) -> Component {
    let args = windows
        .iter()
        .map(|w| arg(tps_value(w.tps, rate)))
        .collect();
    style::text(t("tps", "TPS from last 5s, 1m, 5m: %s, %s, %s", args))
}

/// Paper's `mspt`: average, minimum and maximum per window.
fn mspt_lines(windows: &[TickWindow], rate: f64) -> Vec<Component> {
    let mut line = style::colored("◴ ", style::TITLE);
    for (i, w) in windows.iter().enumerate() {
        if i > 0 {
            line = line.append(style::colored(", ", style::DECOR));
        }
        line = line
            .append(ms_value(w.mean, rate))
            .append(style::colored("/", style::DECOR))
            .append(ms_value(w.min, rate))
            .append(style::colored("/", style::DECOR))
            .append(ms_value(w.max, rate));
    }
    vec![
        style::section(t(
            "mspt",
            "Server tick times (avg/min/max) from last 5s, 1m, 5m:",
            vec![],
        )),
        line,
    ]
}

/// The world of the optional `world` argument.
pub(super) fn world_arg(
    parsed: &Parsed<CommandId>,
    global: &Global,
) -> Result<Option<WorldId>, CommandError> {
    if parsed.args.identifier("world").is_none() {
        return Ok(None);
    }
    super::execute::dimension(&global.parts(), &parsed.args, "world").map(Some)
}

/// What the server adds to the worlds' snapshots.
#[derive(Debug, Clone)]
struct ServerFacts {
    memory_limit: Option<u64>,
    cores: f64,
    plugins: usize,
    /// Whether the Open Bukkit Layer (a JVM inside the process) is enabled.
    jvm: bool,
    /// What the allocator holds, as far as it tells.
    allocator: crate::budget::AllocatorMemory,
    /// What the open connections hold; `None` without a network.
    net: Option<hybrid_net::NetMemory>,
}

/// A byte figure, or `unknown` where the system did not tell it.
fn bytes_or_unknown(bytes: Option<u64>) -> String {
    bytes.map_or_else(|| "unknown".to_owned(), diagnostics::bytes)
}

/// Turns the worlds' snapshots into the lines of a command's answer.
type Answer = fn(&Global, &ServerFacts, &[WorldSnapshot], Detail, Option<&str>) -> Vec<Component>;

/// Runs on the server: takes a snapshot of every world (or of `only`), then `answer` sends
/// the lines to `source`.
fn on_server(
    frame: &std::sync::Arc<crate::frame::Frame>,
    source: &CommandSource,
    detail: Detail,
    only: Option<WorldId>,
    answer: Answer,
) -> Result<i32, CommandError> {
    let handle = frame.handle.get().ok_or_else(not_running)?;
    let source = source.clone();
    handle.run_global(move |server: &mut Server| {
        let limits = *server.limits();
        // Only `hybrid memory` asks the allocator and walks the connections.
        let memory = matches!(detail, Detail::Memory);
        let facts = ServerFacts {
            memory_limit: limits.memory,
            cores: limits.cpu,
            plugins: server.global().plugin.plugins.list().len(),
            jvm: server
                .global()
                .plugin
                .plugins
                .plugins()
                .iter()
                .any(|id| id == crate::plugins::OPENBUKKIT_ID),
            allocator: if memory {
                server.allocator_memory()
            } else {
                crate::budget::AllocatorMemory::default()
            },
            net: memory
                .then(|| {
                    server
                        .global()
                        .edge
                        .connections
                        .get()
                        .map(hybrid_net::Connections::memory)
                })
                .flatten(),
        };
        let only_name =
            only.and_then(|w| server.global().world.dimensions.name(w).map(str::to_owned));
        let global = std::sync::Arc::clone(server.global_arc());
        server.gather_worlds(
            move |w| (only.is_none_or(|o| o == w.id())).then(|| diagnostics::snapshot(w, detail)),
            move |snapshots| {
                let snapshots: Vec<WorldSnapshot> = snapshots.into_iter().flatten().collect();
                for line in answer(&global, &facts, &snapshots, detail, only_name.as_deref()) {
                    source.send_system(&global.parts(), line);
                }
            },
        );
    });
    Ok(1)
}

pub(super) fn not_running() -> CommandError {
    err("not_running", "The server is not running")
}

/// A label and its value.
pub(super) fn field(key: &str, label: &str, value: Component) -> Component {
    style::field(t(key, label, vec![]), value)
}

/// A hover text of lines.
fn lines_hover(c: Component, lines: &[String]) -> Component {
    style::hover(c, Component::text(lines.join("\n")))
}

/// The required plugins that are not running (`plugins.required`), while there are any.
fn required_line(global: &Global) -> Option<Component> {
    let missing = global.plugin.plugins.missing_required();
    if missing.is_empty() {
        return None;
    }
    let names: Vec<&str> = missing.iter().map(|m| m.name.as_str()).collect();
    let reasons: Vec<String> = missing
        .iter()
        .map(|m| format!("{}: {}", m.name, m.reason))
        .collect();
    Some(lines_hover(
        style::colored(
            format!(
                "Only operators can join, required plugin not running: {}",
                names.join(", ")
            ),
            style::ERROR,
        ),
        &reasons,
    ))
}

/// `hybrid status`.
fn status(
    global: &Global,
    facts: &ServerFacts,
    worlds: &[WorldSnapshot],
    _: Detail,
    _: Option<&str>,
) -> Vec<Component> {
    let (windows, rate) = windows(global);
    let process = hybrid_platform::limits::process();
    let version = global.edge.version.as_str();
    let mut lines = vec![
        style::header(t("status", "Hybrid status", vec![])),
        field(
            "status.version",
            "Version",
            style::value(version.strip_prefix("Hybrid ").unwrap_or(version)),
        ),
        field(
            "status.uptime",
            "Uptime",
            style::value(diagnostics::uptime(
                global.diagnostics.stats.started.elapsed(),
            )),
        ),
    ];
    lines.extend(required_line(global));
    let mut tps = style::text(Component::text("TPS: "));
    let mut mspt = style::text(Component::text("MSPT: "));
    let mut details = Vec::new();
    for (i, ((label, _), w)) in WINDOWS.iter().zip(&windows).enumerate() {
        if i > 0 {
            tps = tps.append(style::colored(", ", style::DECOR));
            mspt = mspt.append(style::colored(", ", style::DECOR));
        }
        tps = tps.append(tps_value(w.tps, rate));
        mspt = mspt.append(ms_value(w.mean, rate));
        details.push(format!(
            "{label}: avg {:.1}, p50 {:.1}, p95 {:.1}, max {:.1} ms ({} ticks)",
            w.mean, w.p50, w.p95, w.max, w.ticks
        ));
    }
    lines.push(lines_hover(tps, &["Last 5s, 1m, 5m".to_owned()]));
    lines.push(lines_hover(mspt, &details));
    let mut memory = vec![format!("Peak: {}", bytes_or_unknown(process.peak))];
    if facts.jvm {
        memory.push("Includes the Open Bukkit Layer's JVM".to_owned());
    }
    lines.push(lines_hover(
        style::text(t(
            "status.memory",
            "Memory: %s of %s",
            vec![
                value(bytes_or_unknown(process.rss)),
                value(limit_text(facts.memory_limit)),
            ],
        )),
        &memory,
    ));
    if let Some(cpu) = process.cpu_seconds {
        let (percent, over) = global.diagnostics.stats.cpu_percent(cpu);
        let threads = process
            .threads
            .map_or_else(|| "?".to_owned(), |t| t.to_string());
        lines.push(lines_hover(
            style::text(t(
                "status.cpu",
                "CPU: %s%% of one core (%s cores)",
                vec![
                    value(format!("{percent:.1}")),
                    value(format!("{:.1}", facts.cores)),
                ],
            )),
            &[
                format!("Over the last {}", diagnostics::uptime(over)),
                format!("Threads: {threads}"),
            ],
        ));
    }
    lines.push(field(
        "status.players",
        "Players",
        style::value(format!(
            "{} / {}",
            global.roster.players.count(),
            global.roster.players.max_players()
        )),
    ));
    let mut totals = (0, 0, 0);
    for w in worlds {
        totals.0 += w.chunks;
        totals.1 += w.entities;
        totals.2 += w.block_entities;
        lines.push(style::run(
            style::item(style::name(short(&w.dimension)).append(style::text(t(
                "status.world",
                ": %s chunks, %s entities",
                vec![count(w.chunks as u64), count(w.entities as u64)],
            )))),
            &format!("/hybrid chunks {}", w.dimension),
            Component::text(format!(
                "{}\nFull chunks: {}\nBlock entities: {} ({} ticking)\nPlayers: {}\n\
                 Click for the top chunks",
                w.dimension, w.full_chunks, w.block_entities, w.ticking_block_entities, w.players
            )),
        ));
    }
    lines.push(lines_hover(
        style::text(t(
            "status.total",
            "Total: %s chunks, %s entities",
            vec![count(totals.0 as u64), count(totals.1 as u64)],
        )),
        &[format!(
            "Block entities: {}",
            style::number(totals.2 as u64)
        )],
    ));
    let mut waste = hybrid_world::chunks::ChunkWaste::default();
    for w in worlds {
        waste.add(w.waste);
    }
    if waste.made_full > 0 {
        lines.push(lines_hover(
            style::text(t(
                "status.chunk_waste",
                "Chunk work since start: %s made full, %s skipped or cancelled, %s finished unneeded, %s unloaded before full, %s full unloaded unsent, %s loaded again within %s s",
                vec![
                    count(waste.made_full),
                    count(waste.steps_skipped + waste.loads_cancelled),
                    count(waste.done_unneeded),
                    count(waste.unloaded_unfinished),
                    count(waste.unloaded_unsent),
                    count(waste.reloaded),
                    value((hybrid_world::chunks::RELOAD_WINDOW_TICKS / 20).to_string()),
                ],
            )),
            &["Work done for chunks no player got or needed any more; /hybrid profile shows it for a time window".to_owned()],
        ));
    }
    lines.push(style::run(
        field(
            "status.plugins",
            "Plugins",
            style::value(facts.plugins.to_string()),
        ),
        "/hybrid plugins",
        Component::text("Click to list them"),
    ));
    lines.extend(generator_failures(global));
    lines
}

/// The failed plugin world generators of `status` (#714).
fn generator_failures(global: &Global) -> Vec<Component> {
    global
        .plugin
        .plugins
        .generator_failures()
        .into_iter()
        .map(|f| {
            style::hover(
                style::error(t(
                    "status.generator_failed",
                    "World generator of %s failed in %s: no new chunks there until a restart",
                    vec![
                        arg(style::name(f.plugin.clone())),
                        arg(style::name(f.world.clone())),
                    ],
                )),
                Component::text(format!(
                    "{}\nSaved chunks still load; the other worlds are not affected.\n\
                     Check the plugin's errors in the server log or update it, then restart.",
                    f.what
                )),
            )
        })
        .collect()
}

/// The memory limit, or `no limit`.
fn limit_text(limit: Option<u64>) -> String {
    limit.map_or_else(|| "no limit".to_owned(), diagnostics::bytes)
}

/// A chunk of a top list as a line: teleports there on click.
pub(super) fn chunk_line(
    dimension: &str,
    pos: ChunkPos,
    text: Component,
    hover: String,
) -> Component {
    let (x, z) = (pos.x * 16 + 8, pos.z * 16 + 8);
    let short = short(dimension);
    let mut hover = hover;
    if !hover.is_empty() {
        hover.push('\n');
    }
    let _ = write!(hover, "{short}, blocks {x} {z}\nClick to teleport");
    style::run(
        style::item(
            style::name(format!("{short} {} {}", pos.x, pos.z))
                .append(style::text(Component::text(": ").append(text))),
        ),
        &format!("/execute in {dimension} run tp @s {x} ~ {z}"),
        Component::text(hover),
    )
}

fn type_name(kind: EntityTypeId) -> &'static str {
    let name = kind.name();
    name.strip_prefix("minecraft:").unwrap_or(name)
}

fn where_text(only: Option<&str>) -> String {
    only.map_or_else(|| "all worlds".to_owned(), |w| short(w).to_owned())
}

/// The top chunks of all snapshots, most first.
fn top_chunks(worlds: &[WorldSnapshot]) -> Vec<(&str, &diagnostics::ChunkCount)> {
    let mut all: Vec<(&str, &diagnostics::ChunkCount)> = worlds
        .iter()
        .flat_map(|w| w.top_chunks.iter().map(move |c| (w.dimension.as_str(), c)))
        .collect();
    all.sort_by_key(|(_, c)| std::cmp::Reverse(c.entities + c.block_entities));
    all.truncate(diagnostics::TOP);
    all
}

/// `hybrid chunks [<world>]`.
fn chunks(
    _: &Global,
    _: &ServerFacts,
    worlds: &[WorldSnapshot],
    _: Detail,
    only: Option<&str>,
) -> Vec<Component> {
    chunks_impl(worlds, only)
}

fn chunks_impl(worlds: &[WorldSnapshot], only: Option<&str>) -> Vec<Component> {
    let mut lines = vec![style::header(t(
        "chunks",
        "Top chunks in %s",
        vec![plain(where_text(only))],
    ))];
    for (dimension, c) in top_chunks(worlds) {
        let hover = c
            .types
            .iter()
            .map(|(k, n)| format!("{}: {n}", type_name(*k)))
            .collect::<Vec<_>>()
            .join("\n");
        lines.push(chunk_line(
            dimension,
            c.pos,
            t(
                "chunks.entry",
                "%s entities, %s block entities",
                vec![count(c.entities as u64), count(c.block_entities as u64)],
            ),
            hover,
        ));
    }
    if lines.len() == 1 {
        lines.push(style::text(t("chunks.none", "No loaded chunks", vec![])));
    }
    lines
}

/// `hybrid entities [<world> [<type>]]`.
fn entities(
    _: &Global,
    _: &ServerFacts,
    worlds: &[WorldSnapshot],
    detail: Detail,
    only: Option<&str>,
) -> Vec<Component> {
    entities_impl(worlds, detail, only)
}

fn entities_impl(worlds: &[WorldSnapshot], detail: Detail, only: Option<&str>) -> Vec<Component> {
    let total: usize = worlds.iter().map(|w| w.entities).sum();
    let mut types: Vec<(EntityTypeId, usize)> = Vec::new();
    for w in worlds {
        for (kind, n) in &w.types {
            match types.iter_mut().find(|(k, _)| k == kind) {
                Some((_, count)) => *count += n,
                None => types.push((*kind, *n)),
            }
        }
    }
    types.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut lines = vec![style::header(t(
        "entities",
        "Entities in %s: %s",
        vec![plain(where_text(only)), plain(style::number(total as u64))],
    ))];
    let world = only.unwrap_or(names::dimension::OVERWORLD);
    for (kind, n) in types.iter().take(TYPES_SHOWN) {
        lines.push(style::run(
            style::item(
                style::name(type_name(*kind))
                    .append(style::text(Component::text(": ")))
                    .append(style::value(style::number(*n as u64))),
            ),
            &format!("/hybrid entities {world} {}", kind.name()),
            Component::text("Click for the chunks with the most of them"),
        ));
    }
    if types.len() > TYPES_SHOWN {
        lines.push(style::text(t(
            "entities.more",
            "... and %s more types",
            vec![plain((types.len() - TYPES_SHOWN).to_string())],
        )));
    }
    if let Detail::Entities(Some(kind)) = detail {
        lines.push(style::section(t(
            "entities.chunks",
            "Chunks with the most %s:",
            vec![plain(type_name(kind))],
        )));
        for (dimension, c) in top_chunks(worlds) {
            lines.push(chunk_line(
                dimension,
                c.pos,
                style::value(style::number(c.entities as u64)),
                String::new(),
            ));
        }
    }
    lines
}

/// `hybrid profile [<seconds>]`.
fn profile(
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    global: &Global,
) -> Result<i32, CommandError> {
    let seconds = parsed
        .args
        .int("seconds")
        .copied()
        .unwrap_or(PROFILE_SECONDS);
    let seconds = u32::try_from(seconds).unwrap_or(1).max(1);
    if !global
        .diagnostics
        .stats
        .profiler
        .start(source.clone(), Kind::Profile, seconds)
    {
        return Err(err("profile.running", "A profile is already running"));
    }
    global.plugin.plugins.start_timings();
    source.send_system(
        &global.parts(),
        style::text(t(
            "profile.started",
            "Profiling for %s s, the summary follows...",
            vec![value(seconds.to_string())],
        )),
    );
    Ok(i32::try_from(seconds).unwrap_or(i32::MAX))
}

/// The end of a profile: writes the report under `dir` and sends its summary.
pub(crate) fn profile_finished(
    global: &Global,
    dir: &Path,
    finished: &Finished,
    worlds: &[(String, WorldProfile)],
) {
    let report = crate::profiler::report(finished, worlds);
    let text = crate::profiler::report_text(&report, &global.edge.version);
    let name = format!(
        "profile-{}.txt",
        crate::session_recording::utc_name(hybrid_platform::time::wall())
    );
    let path = dir.join(&name);
    let written = hybrid_platform::fs::create_dir_all(dir)
        .and_then(|()| hybrid_platform::fs::write(&path, text));
    if let Err(e) = &written {
        log::warn!("Cannot write the profile {}: {e}", path.display());
    }
    for line in profile_lines(&report, written.is_ok().then_some(path.as_path())) {
        finished.source.send_system(&global.parts(), line);
    }
}

fn row_line(r: &Row) -> Component {
    row_line_of(
        r,
        if r.chunk.is_some() {
            "entity ticks"
        } else {
            "ticks"
        },
    )
}

/// A report row with `what` its count counts in the hover.
fn row_line_of(r: &Row, what: &str) -> Component {
    let text = style::item(
        style::value(format!("{:>6.2} ms ", r.millis_per_tick))
            .append(style::colored(format!("{:>5.1}% ", r.percent), style::TEXT))
            .append(style::name(r.name.clone())),
    );
    text.hover(HoverEvent::ShowText(Component::text(format!(
        "{:.3} ms per tick, {:.2}% of the tick time\n{} {what}",
        r.millis_per_tick, r.percent, r.count,
    ))))
}

/// The chat summary of a profile.
fn profile_lines(report: &Report, file: Option<&Path>) -> Vec<Component> {
    let tps = if report.seconds > 0.0 {
        report.ticks as f64 / report.seconds
    } else {
        0.0
    };
    let mut lines = vec![
        style::header(t(
            "profile.done",
            "Profile of %s s",
            vec![plain(format!("{:.1}", report.seconds))],
        )),
        style::text(t(
            "profile.ticks",
            "%s ticks, %s ms per tick, TPS %s",
            vec![
                count(report.ticks),
                value(format!("{:.2}", report.mspt)),
                value(format!("{tps:.2}")),
            ],
        )),
        style::section(t("profile.phases", "Tick phases:", vec![])),
    ];
    lines.extend(report.phases.iter().take(8).map(row_line));
    if !report.entity_types.is_empty() {
        lines.push(style::section(t(
            "profile.entities",
            "Entities by type:",
            vec![],
        )));
        lines.extend(report.entity_types.iter().take(5).map(row_line));
    }
    if !report.spawning.is_empty() {
        lines.push(style::section(t(
            "profile.spawning",
            "Spawning by category:",
            vec![],
        )));
        lines.extend(
            report
                .spawning
                .iter()
                .map(|r| row_line_of(r, "spawn attempts")),
        );
    }
    if !report.block_work.is_empty() {
        lines.push(style::section(t(
            "profile.block_work",
            "Block work by kind:",
            vec![],
        )));
        lines.extend(
            report
                .block_work
                .iter()
                .take(5)
                .map(|r| row_line_of(r, "calls")),
        );
    }
    if !report.chunks.is_empty() {
        lines.push(style::section(t(
            "profile.chunks",
            "Chunks by entity time:",
            vec![],
        )));
        for r in report.chunks.iter().take(5) {
            match &r.chunk {
                Some((dimension, pos)) => lines.push(chunk_line(
                    dimension,
                    *pos,
                    style::value(format!(
                        "{:.2} ms, {} entity ticks",
                        r.millis_per_tick, r.count
                    )),
                    String::new(),
                )),
                None => lines.push(row_line(r)),
            }
        }
    }
    if report.sync_loads.0 > 0 {
        lines.push(style::warning(t(
            "profile.sync_loads",
            "%s synchronous chunk loads blocked the tick (%s ms)",
            vec![
                plain(report.sync_loads.0.to_string()),
                plain(report.sync_loads.1.as_millis().to_string()),
            ],
        )));
    }
    if report.relights.computed > 0 {
        lines.push(style::text(t(
            "profile.relights",
            "Light after block changes: %s chunks in %s ms, %s thrown away and computed again",
            vec![
                count(report.relights.computed),
                value(report.relights.time.as_millis().to_string()),
                count(report.relights.discarded),
            ],
        )));
    }
    let w = &report.waste;
    if w.made_full > 0 || w.steps_skipped + w.loads_cancelled + w.unloaded_unfinished > 0 {
        lines.push(style::text(t(
            "profile.chunk_waste",
            "Chunk work for nothing: %s skipped or cancelled, %s finished unneeded, %s unloaded before full, %s full unloaded unsent, %s loaded again within %s s (of %s made full)",
            vec![
                count(w.steps_skipped + w.loads_cancelled),
                count(w.done_unneeded),
                count(w.unloaded_unfinished),
                count(w.unloaded_unsent),
                count(w.reloaded),
                value((hybrid_world::chunks::RELOAD_WINDOW_TICKS / 20).to_string()),
                count(w.made_full),
            ],
        )));
    }
    if let Some(path) = file {
        let shown = path.display().to_string();
        let file_name = path
            .file_name()
            .map_or_else(|| shown.clone(), |n| n.to_string_lossy().into_owned());
        lines.push(field(
            "profile.file",
            "Report",
            style::name(file_name)
                .hover(HoverEvent::ShowText(Component::text(format!(
                    "{shown}\nClick to copy the path"
                ))))
                .click(ClickEvent::CopyToClipboard(shown)),
        ));
    }
    lines
}

/// `hybrid reload config`.
fn reload(
    source: &CommandSource,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    let handle = frame.handle.get().ok_or_else(not_running)?;
    let source = source.clone();
    handle.run_global(move |server: &mut Server| {
        let mut lines = reload_lines(&server.reload_config_report());
        let warnings = server.reload_multiversion();
        lines.extend(
            warnings
                .into_iter()
                .map(|w| style::warning(Component::text(w))),
        );
        for line in lines {
            source.send_system(&source.global(), line);
        }
    });
    Ok(1)
}

fn reload_lines(result: &Result<crate::server::ReloadReport, String>) -> Vec<Component> {
    let report = match result {
        Ok(report) => report,
        Err(e) => {
            return vec![
                style::error(t(
                    "reload.failed",
                    "Reloading hybrid.toml failed, the old values stay:",
                    vec![],
                )),
                style::item(style::value(e.clone())),
            ];
        }
    };
    let mut lines = vec![style::success(t(
        "reload.done",
        "Reloaded hybrid.toml",
        vec![],
    ))];
    if report.applied.is_empty() && report.restart.is_empty() {
        lines.push(style::text(t(
            "reload.unchanged",
            "Nothing changed",
            vec![],
        )));
    }
    if !report.applied.is_empty() {
        lines.push(style::text(t("reload.applied", "Applied now:", vec![])));
        lines.extend(
            report
                .applied
                .iter()
                .map(|k| style::item(style::name(k.clone()))),
        );
    }
    if !report.restart.is_empty() {
        lines.push(style::warning(t(
            "reload.restart",
            "Apply after a restart:",
            vec![],
        )));
        lines.extend(
            report
                .restart
                .iter()
                .map(|k| style::item(style::name(k.clone()))),
        );
    }
    lines
}

/// `hybrid session [mark [<note>]]`: the session recording, or marks its running session
/// for checking (`mark` in `meta.json`).
fn session(
    mark: Option<&str>,
    source: &CommandSource,
    global: &Global,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    use crate::session_recording::Mark;
    frame.handle.get().ok_or_else(not_running)?;
    let recording = &global.diagnostics.session;
    let line = match mark {
        Some(note) => match recording.mark(note) {
            Mark::Marked(tick) => style::success(t(
                "session.marked",
                "Session marked at tick %s",
                vec![value(tick.to_string())],
            )),
            Mark::NoSession => {
                style::error(t("session.none", "No session is being recorded", vec![]))
            }
            Mark::Limited => style::error(t(
                "session.mark_limited",
                "Not marked: one mark per second, at most 100 per session",
                vec![],
            )),
        },
        None => session_line(&recording.recording_state()),
    };
    source.send_system(&global.parts(), line);
    Ok(1)
}

fn session_line(state: &crate::session_recording::RecordingState) -> Component {
    let label = t("session", "Session recording", vec![]);
    match (&state.session, state.on) {
        (Some((name, ticks, marks)), _) => style::hover(
            style::field(
                label,
                style::success(Component::text("on")).append(style::text(t(
                    "session.running",
                    ", %s ticks, %s marks",
                    vec![count(*ticks), value(marks.to_string())],
                ))),
            ),
            Component::text(format!("Session {name} (UTC)")),
        ),
        (None, true) => style::field(
            label,
            style::success(Component::text("on")).append(style::text(t(
                "session.waiting",
                ", waiting for a player",
                vec![],
            ))),
        ),
        (None, false) => style::hover(
            style::field(label, style::error(Component::text("off"))),
            Component::text("debug.session-recording in hybrid.toml"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn english(c: &Component) -> String {
        c.to_string_in(&|_| None)
    }

    fn window(tps: f64, mean: f64) -> TickWindow {
        TickWindow {
            ticks: 100,
            tps,
            mean,
            p50: mean,
            p95: mean * 2.0,
            max: mean * 3.0,
            min: mean / 2.0,
        }
    }

    #[test]
    fn version_names_thanks_website_and_licence() {
        let lines = version_lines("Hybrid 0.1.0 (Minecraft 26.3, abc1234)");
        let text: Vec<String> = lines.iter().map(english).collect();
        assert_eq!(
            text,
            [
                "--- Hybrid ---",
                "Hybrid 0.1.0 (Minecraft 26.3, abc1234)",
                "Thanks to everyone in the community who helped build Hybrid!",
                "Website: https://hybrid.local",
                "License: Apache-2.0",
            ]
        );
        assert!(lines[3].to_json_string().contains("open_url"));
    }

    #[test]
    fn tps_is_capped_coloured_and_starred_like_paper() {
        let line = tps_line(
            &[window(19.97, 2.0), window(25.0, 2.0), window(12.0, 2.0)],
            20.0,
        );
        assert_eq!(
            english(&line),
            "TPS from last 5s, 1m, 5m: 19.97, *20.00, 12.00"
        );
        let json = line.to_json_string();
        assert!(json.contains("green") && json.contains("red"), "{json}");
        assert!(line.to_json_string().contains("hybrid.command.tps"));
    }

    #[test]
    fn mspt_shows_avg_min_max_per_window() {
        let lines = mspt_lines(
            &[window(20.0, 2.0), window(20.0, 40.0), window(20.0, 80.0)],
            20.0,
        );
        assert_eq!(
            english(&lines[0]),
            "Server tick times (avg/min/max) from last 5s, 1m, 5m:"
        );
        assert_eq!(
            english(&lines[1]),
            "◴ 2.0/1.0/6.0, 40.0/20.0/120.0, 80.0/40.0/240.0"
        );
    }

    fn snapshot(dimension: &str) -> WorldSnapshot {
        let zombie = EntityTypeId::by_name("minecraft:zombie").unwrap();
        WorldSnapshot {
            dimension: dimension.into(),
            chunks: 10,
            full_chunks: 8,
            entities: 5,
            block_entities: 2,
            ticking_block_entities: 1,
            players: 1,
            waste: hybrid_world::chunks::ChunkWaste::default(),
            memory: Some(diagnostics::WorldMemory {
                chunks: 1 << 20,
                entities: 1024,
                block_entities: 512,
                packets: 4096,
                chunk_stored: 0,
                generation_state: 0,
                generation: 0,
                generation_jobs: 0,
                generator: true,
            }),
            top_chunks: vec![diagnostics::ChunkCount {
                pos: ChunkPos::new(2, -1),
                entities: 4,
                block_entities: 2,
                types: vec![(zombie, 4)],
            }],
            types: vec![(zombie, 5)],
        }
    }

    fn facts() -> ServerFacts {
        ServerFacts {
            memory_limit: Some(1 << 30),
            cores: 2.0,
            plugins: 3,
            jvm: true,
            allocator: crate::budget::AllocatorMemory::default(),
            net: None,
        }
    }

    #[test]
    fn chunks_lists_top_chunks_with_teleport() {
        let worlds = [
            snapshot("minecraft:overworld"),
            snapshot("minecraft:the_nether"),
        ];
        let lines = chunks_impl(&worlds, None);
        assert_eq!(english(&lines[0]), "--- Top chunks in all worlds ---");
        assert_eq!(
            english(&lines[1]),
            " • overworld 2 -1: 4 entities, 2 block entities"
        );
        let json = lines[1].to_json_string();
        assert!(
            json.contains("/execute in minecraft:overworld run tp @s 40 ~ -8"),
            "{json}"
        );
        assert!(json.contains("zombie: 4"), "{json}");
        assert_eq!(lines.len(), 3);
        assert_eq!(english(&chunks_impl(&[], None)[1]), "No loaded chunks");
    }

    #[test]
    fn memory_and_entities_sum_the_worlds() {
        let worlds = [
            snapshot("minecraft:overworld"),
            snapshot("minecraft:the_nether"),
        ];
        let texts = |lines: Vec<Component>| lines.iter().map(english).collect::<Vec<_>>();
        let zombie = EntityTypeId::by_name("minecraft:zombie").unwrap();
        let entity_lines = texts(entities_impl(&worlds, Detail::Entities(Some(zombie)), None));
        assert_eq!(entity_lines[0], "--- Entities in all worlds: 10 ---");
        assert_eq!(entity_lines[1], " • zombie: 10");
        assert_eq!(entity_lines[2], "Chunks with the most zombie:");
        let process = hybrid_platform::limits::ProcessStats {
            rss: Some(64 << 20),
            owned: None,
            peak: Some(80 << 20),
            threads: Some(8),
            cpu_seconds: Some(1.0),
        };
        let memory = texts(memory_impl(&facts(), &worlds, process, None));
        assert_eq!(memory[0], "--- Hybrid memory ---");
        assert_eq!(memory[1], "Process: 64.0 MiB of 1.0 GiB");
        assert_eq!(memory[2], " • Chunks: 2.0 MiB");
        assert_eq!(memory[3], " • Entities: 2.0 KiB");
        assert_eq!(memory[4], " • Block entities: 1.0 KiB");
        assert_eq!(memory[5], " • Chunk packets: 8.0 KiB");
        assert_eq!(memory[7], " • Chunk generation: 0 B");
        assert!(memory[8].starts_with(" • Other: "), "{memory:?}");
        let other = memory_impl(&facts(), &worlds, process, None)
            .pop()
            .map(|c| c.to_json_string());
        let other = other.unwrap_or_default();
        assert!(
            other.contains("3 plugins")
                && other.contains("JVM")
                && other.contains("World generators of overworld, the_nether"),
            "{other}"
        );
        // What the system does not tell is unknown, not 0 B (#565).
        let unknown = texts(memory_impl(
            &facts(),
            &worlds,
            hybrid_platform::limits::ProcessStats::default(),
            None,
        ));
        assert_eq!(unknown[1], "Process: unknown of 1.0 GiB");
        assert!(unknown[8].ends_with(": unknown"), "{unknown:?}");
        // With the allocator's pages known, "Other" is the heap the counted parts leave, and
        // what lies outside the heap gets its own line.
        let known = ServerFacts {
            allocator: crate::budget::AllocatorMemory {
                active: Some(40 << 20),
                reserve: Some(4 << 20),
            },
            net: Some(hybrid_net::NetMemory {
                connections: 2,
                buffers: 1 << 20,
                queued: 0,
            }),
            ..facts()
        };
        let owned = hybrid_platform::limits::ProcessStats {
            owned: Some(56 << 20),
            ..process
        };
        let split = texts(memory_impl(&known, &worlds, owned, None));
        assert_eq!(split[8], " • Network buffers: 1.0 MiB");
        assert_eq!(split[9], " • Program: 8.0 MiB");
        assert_eq!(split[10], " • Allocator reserve: 4.0 MiB");
        assert_eq!(split[11], " • Outside the heap: 12.0 MiB");
        assert_eq!(split[12], " • Other: 36.9 MiB");
    }

    #[test]
    fn reload_names_applied_and_restart_keys() {
        let report = crate::server::ReloadReport {
            applied: vec!["performance.tick.max-relights".into()],
            restart: vec!["network.threads".into()],
        };
        let lines: Vec<String> = reload_lines(&Ok(report)).iter().map(english).collect();
        assert_eq!(
            lines,
            [
                "Reloaded hybrid.toml",
                "Applied now:",
                " • performance.tick.max-relights",
                "Apply after a restart:",
                " • network.threads",
            ]
        );
        let failed: Vec<String> = reload_lines(&Err("bad value".into()))
            .iter()
            .map(english)
            .collect();
        assert_eq!(
            failed,
            [
                "Reloading hybrid.toml failed, the old values stay:",
                " • bad value"
            ]
        );
    }

    #[test]
    fn profile_summary_lists_phases_entities_and_the_file() {
        let report = Report {
            seconds: 10.0,
            ticks: 200,
            mspt: 4.0,
            phases: vec![Row {
                name: "overworld: entities".into(),
                millis_per_tick: 2.0,
                percent: 50.0,
                count: 200,
                chunk: None,
            }],
            entity_types: vec![Row {
                name: "zombie".into(),
                millis_per_tick: 1.0,
                percent: 25.0,
                count: 4000,
                chunk: None,
            }],
            chunks: vec![Row {
                name: "overworld 1 2".into(),
                millis_per_tick: 0.5,
                percent: 12.5,
                count: 2000,
                chunk: Some(("minecraft:overworld".into(), ChunkPos::new(1, 2))),
            }],
            plugins: Vec::new(),
            block_work: Vec::new(),
            unattributed: Vec::new(),
            spawning: vec![Row {
                name: "ambient".into(),
                millis_per_tick: 0.25,
                percent: 6.25,
                count: 900,
                chunk: None,
            }],
            sync_loads: (0, Duration::ZERO),
            relights: hybrid_world::chunks::Relights::default(),
            waste: hybrid_world::chunks::ChunkWaste::default(),
        };
        let lines: Vec<String> = profile_lines(&report, Some(Path::new("profiles/p.txt")))
            .iter()
            .map(english)
            .collect();
        assert_eq!(lines[0], "--- Profile of 10.0 s ---");
        assert_eq!(lines[1], "200 ticks, 4.00 ms per tick, TPS 20.00");
        assert_eq!(lines[2], "Tick phases:");
        assert!(lines[3].contains("overworld: entities"), "{lines:?}");
        assert!(lines[5].contains("zombie"), "{lines:?}");
        assert_eq!(lines[6], "Spawning by category:");
        assert!(lines[7].contains("ambient"), "{lines:?}");
        assert_eq!(lines[9], " • overworld 1 2: 0.50 ms, 2000 entity ticks");
        assert_eq!(lines[10], "Report: p.txt");
    }
}
