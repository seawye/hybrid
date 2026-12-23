//! The operator subcommands of `hybrid`: `players`, `ping`, `worlds`, `restart`, `backup`
//! (with `backup save`), `pregen` and `dump`. What changes the server runs on the global owner
//! and answers a moment later; what only reads costs nothing while nobody asks.

use hybrid_platform::time::{Duration, SystemTime};
use std::fmt::Write as _;

use hybrid_command::error::CommandError;
use hybrid_command::{Parsed, Source as _};
use hybrid_command_exec::syntax::{CommandId, HybridOp};
use hybrid_protocol::text::style;
use hybrid_protocol::text::{ClickEvent, Component, HoverEvent};

use super::Env;
use super::hybrid_cmd::{arg, count, err, name, not_running, plain, short, t, value};
use super::hybrid_debug::{client_short, client_text, ping_value};
use super::source::CommandSource;
use crate::global::Global;
use crate::operator::restart;
use crate::player_list::Uuid;
use crate::server::Server;
use crate::world::WorldId;

/// Runs an operator subcommand.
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
        HybridOp::Players => Ok(players(source, global, page(parsed))),
        HybridOp::Ping => ping(parsed, source, env),
        HybridOp::Worlds => worlds(source, frame),
        HybridOp::BackupSave => save_status(source, frame),
        HybridOp::Restart | HybridOp::RestartCancel | HybridOp::RestartUpdate => {
            super::restart_cmd::run(op, parsed, source, frame)
        }
        HybridOp::Update | HybridOp::UpdateCancel | HybridOp::UpdateDownload => {
            super::update_cmd::run(op, parsed, source, frame)
        }
        HybridOp::BackupNow
        | HybridOp::BackupStatus
        | HybridOp::BackupList
        | HybridOp::BackupRestore
        | HybridOp::BackupRestoreConfirm
        | HybridOp::BackupRestoreCancel
        | HybridOp::BackupExport => super::backup_cmd::run(op, parsed, source, frame),
        HybridOp::PregenStart
        | HybridOp::PregenConfirm
        | HybridOp::PregenStatus
        | HybridOp::PregenPause
        | HybridOp::PregenResume
        | HybridOp::PregenCancel => super::pregen_cmd::run(op, parsed, source, global, frame),
        HybridOp::Dump => dump(source, frame),
        _ => Err(err("unknown", "Unknown subcommand")),
    }
}

/// Runs `task` on the global owner with the source.
pub(super) fn on_server(
    frame: &std::sync::Arc<crate::frame::Frame>,
    source: &CommandSource,
    task: impl FnOnce(&mut Server, &CommandSource) + Send + 'static,
) -> Result<i32, CommandError> {
    let handle = frame.handle.get().ok_or_else(not_running)?;
    let source = source.clone();
    handle.run_global(move |server| task(server, &source));
    Ok(1)
}

pub(super) fn reply(source: &CommandSource, line: Component) {
    source.send_system(&source.global(), line);
}

/// Entries per page of `players` and `backup list`.
pub(super) const PER_PAGE: usize = 10;

/// The `page` argument, 1 without one.
pub(super) fn page(parsed: &Parsed<CommandId>) -> usize {
    parsed
        .args
        .int("page")
        .and_then(|p| usize::try_from(*p).ok())
        .unwrap_or(1)
}

/// A file name in a line (its full path on hover, a click copies it).
pub(super) fn file(path: &std::path::Path) -> Component {
    let shown = path.display().to_string();
    let file_name = path
        .file_name()
        .map_or_else(|| shown.clone(), |n| n.to_string_lossy().into_owned());
    style::name(file_name)
        .hover(HoverEvent::ShowText(Component::text(format!(
            "{shown}\nClick to copy the path"
        ))))
        .click(ClickEvent::CopyToClipboard(shown))
}

/// `hybrid players [<page>]`: the players with ping, client and world, by name; a click
/// shows a player's debug.
fn players(source: &CommandSource, global: &Global, page: usize) -> i32 {
    let mut list = global.roster.players.snapshot();
    list.sort_by_key(|p| p.name.to_lowercase());
    // Addresses only for those who may see them in `debug` too.
    let addresses = source.permission_level() >= hybrid_command_exec::syntax::level::OWNERS;
    let (entries, page, pages) = style::page(&list, page, PER_PAGE);
    reply(
        source,
        style::header_page(
            t(
                "players",
                "Players online: %s/%s",
                vec![
                    plain(list.len().to_string()),
                    plain(global.roster.players.max_players().to_string()),
                ],
            ),
            page,
            pages,
        ),
    );
    if list.is_empty() {
        reply(
            source,
            style::text(t("players.none", "Nobody is online", vec![])),
        );
    }
    for p in entries {
        let world = global.world.dimensions.name_or_overworld(p.world);
        let mut hover = format!(
            "{}\n{}\n{}",
            p.uuid,
            client_text(p.bedrock, p.details.as_deref()),
            world
        );
        if addresses {
            let _ = write!(hover, "\n{}", p.ip);
        }
        hover.push_str("\nClick for details");
        let line = style::item(style::name(p.name.clone()))
            .append(style::separator())
            .append(ping_value(p.sink.latency_ms()))
            .append(style::separator())
            .append(style::value(client_short(p.bedrock, p.details.as_deref())))
            .append(style::separator())
            .append(style::colored(short(world), style::TEXT));
        reply(
            source,
            style::run(
                line,
                &format!("/hybrid debug {}", p.name),
                Component::text(hover),
            ),
        );
    }
    if let Some(pager) = style::pager("/hybrid players", page, pages) {
        reply(source, pager);
    }
    i32::try_from(list.len()).unwrap_or(i32::MAX)
}

/// `hybrid ping [<player>]`: the own ping, or another player's with
/// `hybrid.command.ping.others`.
fn ping(
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let global = env.global;
    let uuid = match parsed.args.selector("player") {
        Some(selector) => {
            let (node, level) = HybridOp::PING_OTHERS;
            let target = super::select::single(env, source, selector)?;
            if target.uuid != source.uuid().unwrap_or(0)
                && !source.meets(&hybrid_command::Requirement {
                    level,
                    permission: Some(node),
                    node_decides: true,
                })
            {
                return Err(err(
                    "ping.others",
                    "You may not see the ping of other players",
                ));
            }
            target.uuid
        }
        None => source
            .uuid()
            .ok_or_else(|| err("ping.player", "Only players have a ping"))?,
    };
    let entry = global
        .roster
        .players
        .snapshot()
        .into_iter()
        .find(|p| p.uuid == Uuid(uuid))
        .ok_or_else(|| CommandError::new("argument.entity.notfound.player", vec![]))?;
    let ms = entry.sink.latency_ms();
    reply(
        source,
        style::text(t(
            "ping",
            "Ping of %s: %s",
            vec![name(entry.name), arg(ping_value(ms))],
        )),
    );
    Ok(i32::try_from(ms).unwrap_or(i32::MAX))
}

/// What one world tells `worlds` and `save`.
struct WorldFacts {
    id: WorldId,
    dimension: String,
    chunks: usize,
    full_chunks: usize,
    entities: usize,
    players: usize,
    center: (i32, i32),
    save: (usize, Option<usize>, usize),
}

fn world_facts(w: &mut crate::world::ServerWorld) -> WorldFacts {
    let level = w.level();
    WorldFacts {
        id: w.id(),
        dimension: w.dimension().to_owned(),
        chunks: level.chunks.loaded(),
        full_chunks: level.chunks.full(),
        entities: level.entities.store.len(),
        players: level.entities.player_count(),
        center: (
            hybrid_base::math::floor(level.border.center_x()),
            hybrid_base::math::floor(level.border.center_z()),
        ),
        save: level.chunks.save_state(),
    }
}

fn save_text(save: (usize, Option<usize>, usize)) -> String {
    let (changed, round, backlog) = save;
    let mut text = format!("{} changed chunks", style::number(changed as u64));
    if let Some(left) = round {
        let _ = write!(text, ", {} saving", style::number(left as u64));
    }
    if backlog > 0 {
        let _ = write!(
            text,
            ", {} queued",
            crate::diagnostics::bytes(u64::try_from(backlog).unwrap_or(u64::MAX))
        );
    }
    text
}

/// `hybrid worlds`: the loaded worlds; a click teleports to the center of a world.
fn worlds(
    source: &CommandSource,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    on_server(frame, source, |server, source| {
        server.gather_worlds(world_facts, {
            let source = source.clone();
            move |facts| {
                let global = source.global();
                reply(
                    &source,
                    style::header(t(
                        "worlds",
                        "Worlds: %s",
                        vec![plain(facts.len().to_string())],
                    )),
                );
                for f in facts {
                    let kind = global.world.dimensions.kind(f.id).unwrap_or("?").to_owned();
                    let (view, simulation) =
                        global.world.dimensions.distances(f.id).unwrap_or((0, 0));
                    let hover = format!(
                        "{}\nType: {kind}\nFull chunks: {}\nView distance: {view}, simulation \
                         distance: {simulation}\nSaving: {}\nClick to teleport to its center",
                        f.dimension,
                        style::number(f.full_chunks as u64),
                        save_text(f.save)
                    );
                    let line =
                        style::item(style::name(short(&f.dimension))).append(style::text(t(
                            "worlds.entry",
                            ": %s chunks, %s entities, %s players",
                            vec![
                                count(f.chunks as u64),
                                count(f.entities as u64),
                                value(f.players.to_string()),
                            ],
                        )));
                    reply(
                        &source,
                        style::run(
                            line,
                            &format!(
                                "/execute in {} run tp @s {} ~ {}",
                                f.dimension, f.center.0, f.center.1
                            ),
                            Component::text(hover),
                        ),
                    );
                }
            }
        });
    })
}

/// `hybrid backup save`: what the worlds still have to write.
fn save_status(
    source: &CommandSource,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    on_server(frame, source, |server, source| {
        let auto = server
            .global()
            .world
            .level
            .auto_save
            .load(std::sync::atomic::Ordering::Relaxed);
        let next = Duration::from_millis(
            u64::try_from(server.ticks_until_autosave().max(0)).unwrap_or(0) * 50,
        );
        reply(source, style::header(t("save", "Save status", vec![])));
        let autosave = t("save.autosave", "Autosave", vec![]);
        reply(
            source,
            if auto {
                style::field(
                    autosave,
                    style::success(Component::text("on")).append(style::text(t(
                        "save.next",
                        ", next round in %s",
                        vec![value(restart::duration_text(next.as_secs()))],
                    ))),
                )
            } else {
                style::hover(
                    style::field(autosave, style::warning(Component::text("off"))),
                    Component::text("/save-on turns it on"),
                )
            },
        );
        server.gather_worlds(world_facts, {
            let source = source.clone();
            move |facts| {
                let mut pending = false;
                for f in &facts {
                    pending |= f.save.1.is_some() || f.save.2 > 0;
                    reply(
                        &source,
                        style::item(style::name(short(&f.dimension)).append(style::colored(
                            format!(": {}", save_text(f.save)),
                            style::TEXT,
                        ))),
                    );
                }
                reply(
                    &source,
                    if pending {
                        style::hover(
                            style::warning(t("save.pending", "Saves are being written", vec![])),
                            Component::text("A stop waits for them"),
                        )
                    } else {
                        style::hover(
                            style::success(t(
                                "save.idle",
                                "Nothing is waiting for the disk",
                                vec![],
                            )),
                            Component::text("Changed chunks are saved by the next round or a stop"),
                        )
                    },
                );
            }
        });
    })
}

pub(super) fn age_text(at: SystemTime) -> String {
    let secs = hybrid_platform::time::wall()
        .duration_since(at)
        .map_or(0, |d| d.as_secs());
    format!("{} ago", readable_duration(secs))
}

/// A duration in its largest fitting unit plus the next smaller one, if any: `45 s`, `12 min`,
/// `3 h 20 min`, `2 days 4 h`, `3 weeks`, `1 month 2 weeks`. A month counts 30 days, a year 365.
pub(super) fn readable_duration(secs: u64) -> String {
    const MIN: u64 = 60;
    const HOUR: u64 = 60 * MIN;
    const DAY: u64 = 24 * HOUR;
    const WEEK: u64 = 7 * DAY;
    const MONTH: u64 = 30 * DAY;
    const YEAR: u64 = 365 * DAY;
    // (length, singular, plural), largest first.
    const UNITS: [(u64, &str, &str); 7] = [
        (YEAR, "year", "years"),
        (MONTH, "month", "months"),
        (WEEK, "week", "weeks"),
        (DAY, "day", "days"),
        (HOUR, "h", "h"),
        (MIN, "min", "min"),
        (1, "s", "s"),
    ];
    let unit = |n: u64, (_, one, many): (u64, &str, &str)| {
        format!("{n} {}", if n == 1 { one } else { many })
    };
    let Some(i) = UNITS.iter().position(|&(len, ..)| secs >= len) else {
        return unit(0, UNITS[6]);
    };
    let big = UNITS[i];
    let mut text = unit(secs / big.0, big);
    // The second unit is always the next smaller one, so the text never skips a unit.
    if let Some(&small) = UNITS.get(i + 1) {
        let rest = secs % big.0 / small.0;
        if rest > 0 {
            text.push(' ');
            text.push_str(&unit(rest, small));
        }
    }
    text
}

/// How long an operation took: tenths of a second below a minute, else [`readable_duration`].
pub(super) fn took_text(took: Duration) -> String {
    if took.as_secs() < 60 {
        format!("{:.1} s", took.as_secs_f64())
    } else {
        readable_duration(took.as_secs())
    }
}

/// `hybrid dump`: a zip for bug reports in `dumps/`.
fn dump(
    source: &CommandSource,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    on_server(frame, source, |server, source| {
        reply(
            source,
            style::text(t("dump.writing", "Writing the dump...", vec![])),
        );
        let source = source.clone();
        crate::operator::dump::create(server, move |result| match result {
            Ok(path) => {
                reply(
                    &source,
                    style::success(t("dump.done", "Dump written: %s", vec![arg(file(&path))])),
                );
                reply(
                    &source,
                    style::warning(t(
                        "dump.check",
                        "Secrets are redacted; check it before sharing",
                        vec![],
                    )),
                );
            }
            Err(e) => reply(
                &source,
                style::error(t("dump.failed", "The dump failed: %s", vec![plain(e)])),
            ),
        });
    })
}

#[cfg(test)]
mod tests {
    use super::readable_duration;

    #[test]
    fn durations_use_at_most_two_fitting_units() {
        let cases = [
            (0, "0 s"),
            (1, "1 s"),
            (45, "45 s"),
            (60, "1 min"),
            (61, "1 min 1 s"),
            (12 * 60, "12 min"),
            (1000 * 60, "16 h 40 min"),
            (3600, "1 h"),
            (3 * 3600 + 20 * 60 + 59, "3 h 20 min"),
            (86_400, "1 day"),
            (2 * 86_400 + 4 * 3600, "2 days 4 h"),
            (8 * 86_400, "1 week 1 day"),
            (21 * 86_400, "3 weeks"),
            (30 * 86_400, "1 month"),
            (60 * 86_400 + 15 * 86_400, "2 months 2 weeks"),
            (365 * 86_400, "1 year"),
            (400 * 86_400, "1 year 1 month"),
        ];
        for (secs, text) in cases {
            assert_eq!(readable_duration(secs), text, "{secs} s");
        }
    }
}
