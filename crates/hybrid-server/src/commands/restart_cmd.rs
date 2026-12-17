//! `hybrid restart [<seconds> [<reason>]]`, `hybrid restart update [<seconds>
//! [<reason>]]` and `hybrid restart cancel`.

use std::path::PathBuf;

use hybrid_command::Parsed;
use hybrid_command::error::CommandError;
use hybrid_command_exec::syntax::{CommandId, HybridOp};
use hybrid_net::handover;
use hybrid_protocol::text::style;
use hybrid_protocol::text::{ClickEvent, Component};

use super::admin_cmd::{on_server, reply};
use super::hybrid_cmd::{t, value};
use super::source::CommandSource;
use crate::operator::restart;
use crate::server::Server;

/// Runs a `restart` subcommand.
pub(super) fn run(
    op: HybridOp,
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    let seconds = parsed.args.int("seconds").copied();
    let reason = parsed.args.string("reason").cloned().unwrap_or_default();
    match op {
        HybridOp::RestartCancel => on_server(frame, source, |server, source| {
            let line = match restart::cancel(server.global(), server.frame()) {
                Some(_) => {
                    style::success(t("restart.cancelled", "The restart was cancelled", vec![]))
                }
                None => style::error(t("restart.none", "No restart is scheduled", vec![])),
            };
            reply(source, line);
        }),
        HybridOp::RestartUpdate => update(seconds, reason, source, frame),
        _ => on_server(frame, source, move |server, source| {
            schedule(server, source, seconds, &reason, None);
        }),
    }
}

/// Schedules the restart and answers; `update`: the version of the checked new program and
/// whether it takes the players over.
fn schedule(
    server: &Server,
    source: &CommandSource,
    seconds: Option<i32>,
    reason: &str,
    update: Option<&handover::Checked>,
) {
    let config = &server.config().server.restart;
    let seconds = seconds.map_or_else(
        || u64::from(config.countdown),
        |s| u64::try_from(s).unwrap_or(0),
    );
    let reason = match update {
        Some(checked) if reason.is_empty() => format!("Update to {}", checked.version),
        _ => reason.to_owned(),
    };
    if !restart::schedule(server.global(), server.frame(), seconds, &reason) {
        reply(
            source,
            style::error(t(
                "restart.prevented",
                "A plugin prevented the restart",
                vec![],
            )),
        );
        return;
    }
    let time = value(restart::duration_text(seconds));
    let head = match update {
        Some(checked) => t(
            "restart.update.scheduled",
            "The server updates to %s in %s",
            vec![value(checked.version.clone()), time],
        ),
        None => t("restart.scheduled", "The server restarts in %s", vec![time]),
    };
    let line = style::hover(
        style::success(head),
        Component::text(format!("Exit code: {}", config.exit_code)),
    )
    .append(Component::text(" "))
    .append(style::button(
        Component::text("Cancel"),
        Component::text("/hybrid restart cancel"),
        ClickEvent::RunCommand("/hybrid restart cancel".to_owned()),
    ))
    .append(Component::text("\n"))
    .append(players_line(
        config.keep_players,
        &server.global().host,
        update.is_none_or(|c| c.takes_players),
    ));
    reply(source, line);
}

/// Whether the players stay connected through the restart.
fn players_line(keep_players: bool, host: &crate::Host, takes_players: bool) -> Component {
    if !keep_players {
        style::warning(t(
            "restart.players.off",
            "The players are disconnected (restart.keep-players is off)",
            vec![],
        ))
    } else if !host.hands_over() {
        style::warning(t(
            "restart.players.unsupported",
            "The players are disconnected: keeping them connected needs Linux",
            vec![],
        ))
    } else if !takes_players {
        style::warning(t(
            "restart.players.format",
            "The players are disconnected and join again: the new version cannot take them over",
            vec![],
        ))
    } else {
        style::success(t(
            "restart.players.kept",
            "The players stay connected and only see the world reload",
            vec![],
        ))
    }
}

/// `restart update`: checks `<program>.new` off the server thread, then schedules the restart
/// that moves it over the program.
fn update(
    seconds: Option<i32>,
    reason: String,
    source: &CommandSource,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    on_server(frame, source, move |server, source| {
        let keep = server.config().server.restart.keep_players;
        let host = &server.global().host;
        let program = host.program.clone().filter(|_| keep && host.hands_over());
        let Some(program) = program else {
            reply(
                source,
                style::error(t(
                    "restart.update.unsupported",
                    "Updating in place needs Linux and restart.keep-players: replace the \
                     server program yourself, then use /hybrid restart",
                    vec![],
                )),
            );
            return;
        };
        let new: PathBuf = handover::new_program(&program);
        let shown = new.display().to_string();
        reply(
            source,
            style::text(t(
                "restart.update.checking",
                "Checking %s",
                vec![value(shown.clone())],
            )),
        );
        let (handle, owner, path) = (server.handle(), source.clone(), shown.clone());
        let spawned =
            hybrid_platform::thread::named("Update check".to_owned()).spawn(move || {
                let checked = handover::check(&new);
                handle.run_global(move |server| match checked {
                    Ok(checked) => schedule(server, &owner, seconds, &reason, Some(&checked)),
                    Err(e) => reply(&owner, failed(&e, &shown)),
                });
            });
        if let Err(e) = spawned {
            reply(source, failed(&e.to_string(), &path));
        }
    })
}

fn failed(why: &str, new: &str) -> Component {
    style::error(t(
        "restart.update.failed",
        "Cannot update: %s. Put the new server program at %s and try again.",
        vec![value(why), value(new)],
    ))
}
