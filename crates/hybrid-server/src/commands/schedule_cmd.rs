//! `hybrid schedule ...` (#716): the scheduled tasks of `[schedule]` with their next runs,
//! and their changes. `add`, `remove`, `pause` and `resume` write `hybrid.toml` (comments
//! stay) and reload it, like `hybrid config set`; `run` and `skip` change nothing on disk.

use std::fmt::Write as _;
use std::sync::Arc;

use jiff::Timestamp;
use hybrid_command::Parsed;
use hybrid_command::error::CommandError;
use hybrid_command_exec::syntax::{CommandId, ScheduleOp};
use hybrid_config::schedule::{self, Action, NewTask, Schedule, Task, When};
use hybrid_protocol::text::style;
use hybrid_protocol::text::{ClickEvent, Component, NamedColor};

use super::admin_cmd::{on_server, page, reply};
use super::hybrid_cmd::{arg, err, name, t, value};
use super::source::CommandSource;
use crate::operator::schedule::{self as scheduler, clock};
use crate::server::Server;

const CMD: &str = "/hybrid schedule";
/// Tasks per page of the list (two lines each).
const PER_PAGE: usize = 5;
/// Examples of `<when>` for the tab completion.
const WHEN_EXAMPLES: [&str; 6] = [
    "daily 04:00",
    "mon-fri 06:00",
    "weekends 12:00",
    "every 30m",
    "every 6h",
    "cron 0 4 * * *",
];

/// Runs a `schedule` subcommand.
pub(super) fn run(
    op: ScheduleOp,
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    let task = parsed.args.string("task").cloned().unwrap_or_default();
    match op {
        ScheduleOp::List => {
            let page = page(parsed);
            on_server(frame, source, move |server, source| {
                for line in list(server, page) {
                    reply(source, line);
                }
            })
        }
        ScheduleOp::AddRestart
        | ScheduleOp::AddBackup
        | ScheduleOp::AddAnnounce
        | ScheduleOp::AddCommand => add(op, parsed, source, frame),
        ScheduleOp::Remove => on_server(frame, source, move |server, source| {
            for line in remove(server, &task) {
                reply(source, line);
            }
        }),
        ScheduleOp::Run => on_server(frame, source, move |server, source| {
            reply(source, run_now(server, &task));
        }),
        ScheduleOp::Skip => on_server(frame, source, move |server, source| {
            reply(source, skip(server, &task));
        }),
        ScheduleOp::Pause | ScheduleOp::Resume => {
            let pausing = op == ScheduleOp::Pause;
            on_server(frame, source, move |server, source| {
                for line in pause(server, &task, pausing) {
                    reply(source, line);
                }
            })
        }
    }
}

/// The task names for the suggestions.
pub(crate) fn names(frame: &std::sync::Arc<crate::frame::Frame>) -> Vec<String> {
    frame.operator.schedule.names()
}

/// The `<when>` examples for the suggestions; quoted where the argument needs it.
pub(crate) fn when_examples(quoted: bool) -> Vec<String> {
    WHEN_EXAMPLES
        .iter()
        .map(|w| {
            if quoted {
                format!("\"{w}\"")
            } else {
                (*w).to_owned()
            }
        })
        .collect()
}

fn unknown(task: &str) -> Component {
    style::error(t(
        "schedule.unknown",
        "There is no scheduled task %s",
        vec![name(task)],
    ))
    .append(Component::text(" "))
    .append(style::run(
        style::colored("[list]", style::COMMAND),
        CMD,
        Component::text("Show the scheduled tasks"),
    ))
}

/// `When` with a line that says what is wrong.
fn parse_when(text: &str) -> Result<When, CommandError> {
    When::parse(text).map_err(|e| {
        CommandError::new(
            "%s",
            vec![hybrid_command::Arg::Component(Box::new(t(
                "schedule.when.invalid",
                "Invalid time: %s",
                vec![value(e)],
            )))],
        )
    })
}

/// `schedule add <name> <type> <when> [<text>]`: checked here, written on the server.
fn add(
    op: ScheduleOp,
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    let task = parsed.args.string("name").cloned().unwrap_or_default();
    let when = parsed.args.string("when").cloned().unwrap_or_default();
    let text = parsed.args.string("text").cloned().unwrap_or_default();
    if !schedule::valid_name(&task) {
        return Err(err(
            "schedule.name.invalid",
            "A task name has 1 to 32 letters, digits, - or _",
        ));
    }
    parse_when(&when)?;
    let (kind, text_key) = match op {
        ScheduleOp::AddRestart => ("restart", None),
        ScheduleOp::AddBackup => ("backup", None),
        ScheduleOp::AddAnnounce => ("announce", Some("text")),
        _ => ("command", Some("command")),
    };
    on_server(frame, source, move |server, source| {
        if server.config().schedule.task(&task).is_some() {
            reply(
                source,
                style::error(t(
                    "schedule.exists",
                    "A task %s exists already",
                    vec![name(&task)],
                )),
            );
            return;
        }
        let new = NewTask {
            name: &task,
            kind,
            when: when.trim(),
            text: text_key.map(|key| (key, text.as_str())),
        };
        let edited = super::config_cmd::edit_file(server, |file| {
            schedule::add_task_in_text(file, &new).map(Some)
        });
        let mut lines = written(edited);
        if lines.is_empty() {
            log::info!("{} scheduled the task {task}", source.text_name());
            lines.push(style::success(t(
                "schedule.added",
                "Scheduled %s",
                vec![name(&task)],
            )));
            lines.extend(next_line(server, &task));
        }
        for line in lines {
            reply(source, line);
        }
    })
}

/// The lines of a failed change of the file; none when it was written and reloaded.
fn written(
    edited: Result<Option<Result<crate::server::ReloadReport, String>>, Vec<Component>>,
) -> Vec<Component> {
    match edited {
        Err(lines) => lines,
        Ok(Some(Err(e))) => vec![style::error(t(
            "schedule.reload_failed",
            "Written, but reloading the configuration failed: %s",
            vec![value(e)],
        ))],
        Ok(_) => Vec::new(),
    }
}

/// `Next run: Sun 04:00 (in 4h 20m)` of the task `name`.
fn next_line(server: &Server, task: &str) -> Option<Component> {
    let schedule = Arc::clone(&server.config().schedule);
    let (views, tz) = server
        .frame()
        .operator
        .schedule
        .view(&schedule, server.frame().operator.dir());
    let view = views.into_iter().find(|v| v.name == task)?;
    Some(style::text(t(
        "schedule.next",
        "Next run: %s",
        vec![arg(next_text(view.next, &tz, Timestamp::now()))],
    )))
}

fn next_text(next: Option<Timestamp>, tz: &jiff::tz::TimeZone, now: Timestamp) -> Component {
    match next {
        Some(at) => style::hover(
            style::value(format!(
                "{} ({})",
                clock::short_text(at, tz, now),
                t_in(at, now)
            )),
            Component::text(clock::full_text(at, tz)),
        ),
        None => style::colored("never", NamedColor::Red),
    }
}

fn t_in(at: Timestamp, now: Timestamp) -> String {
    format!("in {}", clock::until_text(at, now))
}

/// `schedule [list [<page>]]`.
fn list(server: &Server, page_no: usize) -> Vec<Component> {
    let schedule = Arc::clone(&server.config().schedule);
    if schedule.tasks.is_empty() {
        return vec![
            style::text(t("schedule.empty", "No tasks are scheduled", vec![])),
            style::text(t(
                "schedule.empty.hint",
                "Add one: %s",
                vec![arg(style::usage(
                    &format!("{CMD} add"),
                    "<name> restart|backup|announce|command <when>",
                ))],
            )),
        ];
    }
    let (views, tz) = server
        .frame()
        .operator
        .schedule
        .view(&schedule, server.frame().operator.dir());
    let now = Timestamp::now();
    let (entries, page_no, pages) = style::page(&views, page_no, PER_PAGE);
    let mut lines = vec![
        style::header_page(
            t("schedule.title", "Scheduled tasks", vec![]),
            page_no,
            pages,
        ),
        style::field(
            t("schedule.zone", "Time zone", vec![]),
            style::value(format!(
                "{} (now {})",
                clock::zone_name(&tz),
                clock::short_text(now, &tz, now)
            )),
        ),
    ];
    let countdown = server
        .frame()
        .operator
        .restart
        .plan()
        .and_then(|plan| plan.task);
    for view in entries {
        let Some(task) = schedule.task(&view.name) else {
            continue;
        };
        lines.push(style::item(task_line(task)));
        let state = if task.paused {
            style::colored("paused", NamedColor::Gold)
        } else if countdown.as_deref() == Some(task.name.as_str()) {
            style::colored("restart countdown running", NamedColor::Gold)
        } else if view.skip {
            style::colored("next run skipped", NamedColor::Gold)
                .append(Component::text(", then "))
                .append(next_text(view.next, &tz, now))
        } else {
            next_text(view.next, &tz, now)
        };
        lines.push(
            Component::text("   ")
                .append(state)
                .append(Component::text(" "))
                .append(buttons(task)),
        );
    }
    lines.extend(style::pager(&format!("{CMD} list"), page_no, pages));
    lines
}

/// `name · type · when`, the details on hover.
fn task_line(task: &Task) -> Component {
    let mut details = format!("Type: {}\nWhen: {}", task.action.kind(), task.when_text);
    match &task.action {
        Action::Restart { reason } if !reason.is_empty() => {
            let _ = write!(details, "\nReason: {reason}");
        }
        Action::Announce { text, action_bar } => {
            let _ = write!(details, "\nText: {text}");
            if *action_bar {
                details.push_str("\nAbove the hotbar");
            }
        }
        Action::Command { command } => {
            let _ = write!(details, "\nCommand: /{command}");
        }
        _ => {}
    }
    if task.catch_up {
        details.push_str("\nCatches up on missed runs");
    }
    if task.wake {
        details.push_str("\nWakes a sleeping server");
    }
    style::hover(style::name(task.name.clone()), Component::text(details))
        .append(style::colored(" · ", style::DECOR))
        .append(style::colored(task.action.kind(), style::TEXT))
        .append(style::colored(" · ", style::DECOR))
        .append(style::value(task.when_text.clone()))
}

fn buttons(task: &Task) -> Component {
    let command = |action: &str| format!("{CMD} {action} {}", task.name);
    let suggest = |label: &str, action: &str, what: &str| {
        style::button(
            Component::text(label),
            Component::text(what),
            ClickEvent::SuggestCommand(command(action)),
        )
    };
    let run_button = |label: &str, action: &str, what: &str| {
        style::button(
            Component::text(label),
            Component::text(what),
            ClickEvent::RunCommand(command(action)),
        )
    };
    let pause = if task.paused {
        run_button("resume", "resume", "Run it again at its times")
    } else {
        run_button("pause", "pause", "Stop running it until resumed")
    };
    suggest("run", "run", "Run it now (click to fill in)")
        .append(Component::text(" "))
        .append(run_button("skip", "skip", "Skip its next run (again: not)"))
        .append(Component::text(" "))
        .append(pause)
        .append(Component::text(" "))
        .append(suggest("remove", "remove", "Remove it (click to fill in)"))
}

/// `schedule remove <task>`.
fn remove(server: &mut Server, task: &str) -> Vec<Component> {
    if server.config().schedule.task(task).is_none() {
        return vec![unknown(task)];
    }
    let cancelled = scheduler::cancel_countdown(server, task);
    let edited =
        super::config_cmd::edit_file(server, |file| schedule::remove_task_in_text(file, task));
    let mut lines = written(edited);
    if lines.is_empty() {
        log::info!("Removed the scheduled task {task}");
        lines.push(style::success(t(
            "schedule.removed",
            "Removed the task %s",
            vec![name(task)],
        )));
        if cancelled {
            lines.push(style::text(t(
                "schedule.countdown_cancelled",
                "Its restart countdown was cancelled",
                vec![],
            )));
        }
    }
    lines
}

/// `schedule pause|resume <task>`.
fn pause(server: &mut Server, task: &str, paused: bool) -> Vec<Component> {
    let Some(current) = server.config().schedule.task(task).map(|t| t.paused) else {
        return vec![unknown(task)];
    };
    if current == paused {
        return vec![style::text(if paused {
            t(
                "schedule.paused.already",
                "%s is paused already",
                vec![name(task)],
            )
        } else {
            t(
                "schedule.resumed.already",
                "%s is not paused",
                vec![name(task)],
            )
        })];
    }
    let cancelled = paused && scheduler::cancel_countdown(server, task);
    let edited = super::config_cmd::edit_file(server, |file| {
        schedule::set_paused_in_text(file, task, paused)
    });
    let mut lines = written(edited);
    if lines.is_empty() {
        log::info!(
            "{} the scheduled task {task}",
            if paused { "Paused" } else { "Resumed" }
        );
        if paused {
            lines.push(style::success(t(
                "schedule.paused",
                "Paused %s; it does not run until resumed",
                vec![name(task)],
            )));
        } else {
            lines.push(style::success(t(
                "schedule.resumed",
                "Resumed %s",
                vec![name(task)],
            )));
            lines.extend(next_line(server, task));
        }
        if cancelled {
            lines.push(style::text(t(
                "schedule.countdown_cancelled",
                "Its restart countdown was cancelled",
                vec![],
            )));
        }
    }
    lines
}

/// `schedule run <task>`: now; its times stay.
fn run_now(server: &mut Server, task: &str) -> Component {
    let schedule: Arc<Schedule> = Arc::clone(&server.config().schedule);
    let Some(found) = schedule.task(task) else {
        return unknown(task);
    };
    match scheduler::run(server, &schedule, found, None) {
        Ok(()) => style::success(match found.action {
            Action::Restart { .. } => t(
                "schedule.ran.restart",
                "Started the restart countdown of %s (%s)",
                vec![
                    name(task),
                    value(crate::operator::restart::duration_text(u64::from(
                        schedule.countdown_of(found).first().copied().unwrap_or(0),
                    ))),
                ],
            ),
            Action::Backup => t(
                "schedule.ran.backup",
                "Started the backup of %s; /hybrid backup status shows it",
                vec![name(task)],
            ),
            _ => t("schedule.ran", "Ran %s", vec![name(task)]),
        }),
        Err(e) => style::error(t(
            "schedule.run_failed",
            "%s did not run: %s",
            vec![name(task), value(e)],
        )),
    }
}

/// `schedule skip <task>`: its running restart countdown is cancelled, else its next run is
/// skipped (or no longer).
fn skip(server: &mut Server, task: &str) -> Component {
    if server.config().schedule.task(task).is_none() {
        return unknown(task);
    }
    if scheduler::cancel_countdown(server, task) {
        log::info!("Skipped the running restart of the scheduled task {task}");
        return style::success(t(
            "schedule.skipped.countdown",
            "Cancelled the running restart countdown of %s",
            vec![name(task)],
        ));
    }
    let schedule = Arc::clone(&server.config().schedule);
    let operator = &server.frame().operator;
    match operator
        .schedule
        .toggle_skip(&schedule, operator.dir(), task)
    {
        Some(true) => {
            log::info!("The next run of the scheduled task {task} is skipped");
            style::success(t(
                "schedule.skipped",
                "The next run of %s is skipped",
                vec![name(task)],
            ))
        }
        Some(false) => style::success(t(
            "schedule.unskipped",
            "The next run of %s is no longer skipped",
            vec![name(task)],
        )),
        None => unknown(task),
    }
}
