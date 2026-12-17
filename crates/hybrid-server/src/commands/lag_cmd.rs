//! `hybrid lag [<seconds>]`, `hybrid lag stop` and `hybrid lag <ranking> [<page>]`
//! (#665): the built-in lag finder. A measurement times the worlds' ticks for a while (see
//! [`crate::profiler`]); at its end the source gets a summary of every ranking, the full
//! rankings stay for their pages until the next measurement. Chunk lines teleport on click.

use std::sync::{Arc, PoisonError};

use hybrid_command::Parsed;
use hybrid_command::error::CommandError;
use hybrid_command_exec::syntax::{CommandId, HybridOp};
use hybrid_protocol::text::style::{self, Rating};
use hybrid_protocol::text::{ClickEvent, Component};

use super::hybrid_cmd::{chunk_line, err, plain, t, value};
use super::source::CommandSource;
use crate::global::Global;
use crate::profiler::lag::{self, LagReport, LagRow, View};
use crate::profiler::{Finished, Kind, WorldProfile};

/// Default length of a measurement in seconds.
const SECONDS: i32 = 10;
/// Rows of each ranking in the summary.
const SUMMARY_ROWS: usize = 3;
/// Rows per page of a ranking.
const PER_PAGE: usize = 10;

/// Runs a `hybrid lag` subcommand.
pub(super) fn run(
    op: HybridOp,
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    global: &Global,
) -> Result<i32, CommandError> {
    match op {
        HybridOp::LagStop => {
            if !global.diagnostics.stats.profiler.stop(Kind::Lag) {
                return Err(err("lag.not_running", "No lag measurement is running"));
            }
            source.send_system(
                &global.parts(),
                style::text(t(
                    "lag.stopping",
                    "Stopping the measurement, the report follows...",
                    vec![],
                )),
            );
            Ok(1)
        }
        HybridOp::LagShow => {
            let view = parsed
                .input
                .split_whitespace()
                .skip_while(|word| *word != "lag")
                .nth(1)
                .and_then(View::of_word)
                .unwrap_or(View::Chunks);
            let page = parsed.args.int("page").copied().unwrap_or(1);
            let page = usize::try_from(page).unwrap_or(1);
            let report = global
                .diagnostics
                .stats
                .lag
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
                .ok_or_else(|| {
                    err(
                        "lag.no_report",
                        "No lag report yet: start a measurement with /hybrid lag",
                    )
                })?;
            for line in view_lines(&report, view, page) {
                source.send_system(&global.parts(), line);
            }
            Ok(i32::try_from(report.rows(view).len()).unwrap_or(i32::MAX))
        }
        _ => start(parsed, source, global),
    }
}

/// `hybrid lag [<seconds>]`: starts a measurement.
fn start(
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    global: &Global,
) -> Result<i32, CommandError> {
    let seconds = parsed.args.int("seconds").copied().unwrap_or(SECONDS);
    let seconds = u32::try_from(seconds).unwrap_or(1).max(1);
    if !global
        .diagnostics
        .stats
        .profiler
        .start(source.clone(), Kind::Lag, seconds)
    {
        return Err(err(
            "lag.running",
            "A measurement is already running (/hybrid lag stop ends it)",
        ));
    }
    global.plugin.plugins.start_timings();
    source.send_system(
        &global.parts(),
        style::text(t(
            "lag.started",
            "Measuring for %s s, the report follows... ",
            vec![value(seconds.to_string())],
        ))
        .append(style::button(
            t("lag.stop", "Stop", vec![]),
            Component::text("Click to end the measurement now"),
            ClickEvent::RunCommand("/hybrid lag stop".to_owned()),
        )),
    );
    Ok(i32::try_from(seconds).unwrap_or(i32::MAX))
}

/// The end of a lag measurement: keeps the report and sends its summary.
pub(crate) fn lag_finished(
    global: &Global,
    finished: &Finished,
    worlds: &[(String, WorldProfile)],
) {
    let report = Arc::new(lag::report(finished, worlds));
    *global
        .diagnostics
        .stats
        .lag
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&report));
    for line in summary_lines(&report) {
        finished.source.send_system(&global.parts(), line);
    }
}

/// The title of a ranking.
fn title(view: View) -> Component {
    match view {
        View::Chunks => t("lag.chunks", "Chunks", vec![]),
        View::Entities => t("lag.entities", "Entity types", vec![]),
        View::Blocks => t("lag.blocks", "Blocks and redstone", vec![]),
        View::Worlds => t("lag.worlds", "Worlds", vec![]),
        View::Plugins => t("lag.plugins", "Plugins", vec![]),
    }
}

/// How bad a share of the tick time is.
fn rating(percent: f64) -> Rating {
    if percent >= 20.0 {
        Rating::Bad
    } else if percent >= 5.0 {
        Rating::Fair
    } else {
        Rating::Good
    }
}

/// A row: `name: 1.23 ms · 4.5%`, the details on hover; a chunk teleports on click.
fn row_line(view: View, row: &LagRow) -> Component {
    let text = style::rated(
        format!("{:.2} ms", row.millis_per_tick),
        rating(row.percent),
    )
    .append(style::colored(
        format!(" · {:.1}%", row.percent),
        style::TEXT,
    ));
    let counted = if view == View::Plugins {
        "calls"
    } else {
        "ticks"
    };
    let mut hover = vec![
        format!(
            "{:.3} ms per tick, {:.2}% of the tick time",
            row.millis_per_tick, row.percent
        ),
        format!("{} {counted}", style::number(row.count)),
    ];
    hover.extend(row.details.iter().cloned());
    match &row.chunk {
        Some((dimension, pos)) => chunk_line(dimension, *pos, text, hover.join("\n")),
        None => style::hover(
            style::item(
                style::name(row.name.clone())
                    .append(style::text(Component::text(": ")))
                    .append(text),
            ),
            Component::text(hover.join("\n")),
        ),
    }
}

/// The summary at the end of a measurement: the top rows of every ranking.
fn summary_lines(report: &LagReport) -> Vec<Component> {
    let mut lines = vec![
        style::header(t("lag.report", "Lag report", vec![])),
        style::hover(
            style::text(t(
                "lag.ticks",
                "%s s, %s ticks, %s ms per tick, TPS %s",
                vec![
                    plain(format!("{:.1}", report.seconds)),
                    plain(style::number(report.ticks)),
                    value(format!("{:.2}", report.mspt)),
                    value(format!("{:.2}", report.tps())),
                ],
            )),
            Component::text(
                "Shares are of the server's tick time. Worlds tick in parallel,\n\
                 so their shares can add up to more than 100%.",
            ),
        ),
    ];
    for view in View::ALL {
        let rows = report.rows(view);
        if rows.is_empty() {
            continue;
        }
        let command = format!("/hybrid lag {}", view.word());
        lines.push(
            style::section(title(view))
                .append(Component::text(" "))
                .append(style::button(
                    t("lag.all", "All %s", vec![plain(rows.len().to_string())]),
                    Component::text(command.clone()),
                    ClickEvent::RunCommand(command),
                )),
        );
        lines.extend(
            rows.iter()
                .take(SUMMARY_ROWS)
                .map(|row| row_line(view, row)),
        );
    }
    if lines.len() == 2 {
        lines.push(style::text(t("lag.none", "Nothing was measured", vec![])));
    }
    lines
}

/// A page of a ranking.
fn view_lines(report: &LagReport, view: View, page: usize) -> Vec<Component> {
    let (rows, page, pages) = style::page(report.rows(view), page, PER_PAGE);
    let mut lines = vec![style::header_page(
        t(
            "lag.title",
            "Lag: %s",
            vec![super::hybrid_cmd::arg(title(view))],
        ),
        page,
        pages,
    )];
    if rows.is_empty() {
        lines.push(style::text(t("lag.none", "Nothing was measured", vec![])));
    }
    lines.extend(rows.iter().map(|row| row_line(view, row)));
    lines.extend(style::pager(
        &format!("/hybrid lag {}", view.word()),
        page,
        pages,
    ));
    lines
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use hybrid_base::ChunkPos;
    use hybrid_plugin_host::PluginTime;

    use super::*;

    fn english(c: &Component) -> String {
        c.to_string_in(&|_| None)
    }

    #[test]
    fn summary_and_pages() {
        let mut world = WorldProfile::new(
            (0, Duration::ZERO),
            hybrid_world::chunks::Relights::default(),
        );
        let zombie = hybrid_data::entity::EntityTypeId::by_name("minecraft:zombie").unwrap();
        for x in 0..12 {
            world.entities.by.insert(
                (zombie, ChunkPos::new(x, 0)),
                (Duration::from_millis(10 + u64::try_from(x).unwrap()), 1),
            );
        }
        let finished = Finished {
            source: (),
            kind: Kind::Lag,
            wall: Duration::from_secs(1),
            ticks: 1,
            server: [Duration::ZERO; 3],
            tick_time: Duration::from_millis(100),
            plugins: vec![PluginTime {
                name: "Example".into(),
                time: Duration::from_millis(1),
                calls: 3,
            }],
        };
        let report = lag::report(&finished, &[("minecraft:overworld".to_owned(), world)]);
        let text: Vec<String> = summary_lines(&report).iter().map(english).collect();
        assert_eq!(text[0], "--- Lag report ---");
        assert_eq!(text[1], "1.0 s, 1 ticks, 100.00 ms per tick, TPS 1.00");
        assert_eq!(text[2], "Chunks [All 12]");
        assert_eq!(text[3], " • overworld 11 0: 21.00 ms · 21.0%");
        assert!(text.contains(&"Plugins [All 1]".to_owned()), "{text:?}");
        assert!(
            text.contains(&" • Example: 1.00 ms · 1.0%".to_owned()),
            "{text:?}"
        );
        let page: Vec<String> = view_lines(&report, View::Chunks, 2)
            .iter()
            .map(english)
            .collect();
        assert_eq!(page[0], "--- Lag: Chunks (2/2) ---");
        assert_eq!(page.len(), 4);
        assert_eq!(page[3], "« Page 2/2 »");
    }
}
