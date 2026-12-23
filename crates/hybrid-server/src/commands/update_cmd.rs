//! `hybrid update [<seconds> [<reason>]]`, `hybrid update download` and `hybrid update
//! cancel`: asks GitHub at once for a newer build of `updates.channel`, downloads and verifies
//! it off the tick thread (`crate::updates::update_now`), then restarts onto it like
//! `restart update` (or, where the process cannot restart itself, exits for its process
//! manager).

use std::path::Path;

use hybrid_command::Parsed;
use hybrid_command::error::CommandError;
use hybrid_command_exec::syntax::{CommandId, HybridOp};
use hybrid_protocol::text::style;
use hybrid_protocol::text::{ClickEvent, Component};

use super::admin_cmd::{on_server, reply};
use super::hybrid_cmd::{t, value};
use super::source::CommandSource;
use crate::server::Server;
use crate::updates::{Found, Outcome, Source, update_now};

/// Runs an `update` subcommand.
pub(super) fn run(
    op: HybridOp,
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    if op == HybridOp::UpdateCancel {
        return super::restart_cmd::run(HybridOp::RestartCancel, parsed, source, frame);
    }
    let then = Then {
        restart: op == HybridOp::Update,
        seconds: parsed.args.int("seconds").copied(),
        reason: parsed.args.string("reason").cloned().unwrap_or_default(),
    };
    on_server(frame, source, move |server, source| {
        start(server, source, then);
    })
}

/// What follows a finished download.
struct Then {
    /// Restart onto it (`update`), else only keep it for the next start (`update download`).
    restart: bool,
    seconds: Option<i32>,
    reason: String,
}

/// Starts the check and download on a thread of its own; its answer comes on the server.
fn start(server: &Server, source: &CommandSource, then: Then) {
    let Some(manual) = server.updates().map(crate::updates::Updates::manual) else {
        reply(
            source,
            style::error(t(
                "update.unsupported",
                "This server cannot update itself: it runs inside another program. Update \
                 that program instead.",
                vec![],
            )),
        );
        return;
    };
    let channel = server.config().server.updates.channel;
    let channel_name = hybrid_config::RuleValue::to_toml(&channel)
        .as_str()
        .unwrap_or_default()
        .to_owned();
    reply(
        source,
        style::text(t(
            "update.checking",
            "Looking for a newer Hybrid version (channel %s) ...",
            vec![value(channel_name)],
        )),
    );
    let (handle, owner) = (server.handle(), source.clone());
    let spawned = hybrid_platform::thread::named("Update".to_owned()).spawn(move || {
        let (outcome, other) = update_now(&manual, channel, &Source::new());
        handle.run_global(move |server| answer(server, &owner, outcome, other.as_ref(), &then));
    });
    if let Err(e) = spawned {
        reply(source, failed(None, &e.to_string()));
    }
}

/// Answers what [`update_now`] found and did, then schedules the restart.
fn answer(
    server: &Server,
    source: &CommandSource,
    outcome: Outcome,
    other: Option<&Found>,
    then: &Then,
) {
    match outcome {
        Outcome::Newest => reply(
            source,
            style::success(t(
                "update.newest",
                "Hybrid %s is the newest version for Minecraft %s",
                vec![
                    value(env!("CARGO_PKG_VERSION")),
                    value(hybrid_data::version::VERSION_ID),
                ],
            )),
        ),
        Outcome::Failed { found, why } => reply(source, failed(found.as_ref(), &why)),
        Outcome::Ready {
            found,
            new,
            checked,
        } => {
            reply(source, ready(&found, &new));
            if then.restart {
                restart(server, source, then, &found, &checked);
            } else {
                reply(
                    source,
                    style::text(t(
                        "update.download.done",
                        "It is used on the next start or /hybrid restart",
                        vec![],
                    )),
                );
            }
        }
    }
    if let Some(other) = other {
        reply(
            source,
            style::text(t(
                "update.other",
                "Hybrid %s for Minecraft %s is out too: it is only named, update to another \
                 Minecraft version yourself. %s",
                vec![
                    value(other.name.clone()),
                    value(other.minecraft.clone()),
                    super::hybrid_cmd::arg(link(&other.url)),
                ],
            )),
        );
    }
}

/// The downloaded build, its warnings and the plugin layers that follow it.
fn ready(found: &Found, new: &Path) -> Component {
    let mut line = style::success(t(
        "update.ready",
        "Hybrid %s is downloaded and verified: %s",
        vec![value(found.name.clone()), value(new.display().to_string())],
    ));
    if found.dev {
        line = line.append(Component::text("\n")).append(style::warning(t(
            "update.dev",
            "This is a development build: unstable, for testing only. Back up your worlds; the \
             Windows program may not be code-signed.",
            vec![],
        )));
    }
    if !found.layers.is_empty() {
        line = line.append(Component::text("\n")).append(style::text(t(
            "update.layers",
            "At its first start it updates the installed plugin layers to the ones made for it: \
             %s",
            vec![value(found.layers.join(", "))],
        )));
    }
    if started_from_jar(new) {
        line = line.append(Component::text("\n")).append(style::text(t(
            "update.jar",
            "Started from the server jar: the update stays until a jar of another release is \
             started. Upload the jar of the new release to keep it for good.",
            vec![],
        )));
    }
    line
}

/// Restarts onto the new program: in the same process where it can take the players over,
/// else by exiting for the process manager.
fn restart(
    server: &Server,
    source: &CommandSource,
    then: &Then,
    found: &Found,
    checked: &hybrid_net::handover::Checked,
) {
    let config = &server.config().server.restart;
    let host = &server.global().host;
    if config.keep_players && host.hands_over() {
        super::restart_cmd::schedule(server, source, then.seconds, &then.reason, Some(checked));
        return;
    }
    let reason = if then.reason.is_empty() {
        format!("Update to {}", found.name)
    } else {
        then.reason.clone()
    };
    super::restart_cmd::schedule(server, source, then.seconds, &reason, None);
    reply(
        source,
        style::warning(t(
            "update.exit",
            "The server then exits with code %s (restart.exit-code): what started it (the \
             start script, panel, systemd, Docker's restart policy or the Hybrid Builder) \
             must start it again, and then it runs %s. Without that, start it again yourself.",
            vec![
                value(config.exit_code.to_string()),
                value(found.name.clone()),
            ],
        )),
    );
}

fn failed(found: Option<&Found>, why: &str) -> Component {
    let line = match found {
        Some(found) => style::error(t(
            "update.failed",
            "Cannot update to %s: %s.",
            vec![value(found.name.clone()), value(why)],
        )),
        None => style::error(t(
            "update.failed.none",
            "Cannot update: %s.",
            vec![value(why)],
        )),
    };
    match found {
        Some(found) => line.append(Component::text(" ")).append(link(&found.url)),
        None => line,
    }
}

/// A button that opens a release page.
fn link(url: &str) -> Component {
    style::button(
        Component::text("Download page"),
        Component::text(url.to_owned()),
        ClickEvent::OpenUrl(url.to_owned()),
    )
}

/// Whether `new` lies in the folder the server jar unpacks the program into
/// (`.hybrid/bin/<version>/`).
fn started_from_jar(new: &Path) -> bool {
    let mut parts = new
        .components()
        .rev()
        .skip(2)
        .map(std::path::Component::as_os_str);
    parts.next().is_some_and(|p| p == "bin") && parts.next().is_some_and(|p| p == ".hybrid")
}
