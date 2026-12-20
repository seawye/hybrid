//! `hybrid tunnel [status] | on [confirm] | off | name [<name>]` (#673): play with friends
//! without port forwarding. `on`, `off` and `name` change `tunnel.*` in `hybrid.toml`
//! (keeping its formatting) and reload it, which starts, restarts or stops the tunnel; `status`
//! shows where it stands and the address players join (a click copies it). With
//! `online-mode=false`, `on` refuses until `on confirm`: anyone could join under any name.

use hybrid_command::error::CommandError;
use hybrid_command::{Arg as ErrArg, Parsed};
use hybrid_command_exec::syntax::{CommandId, HybridOp};
use hybrid_config::edit::{self, KeyPath};
use hybrid_config::toml;
use hybrid_net::tunnel::TunnelState;
use hybrid_protocol::text::style::{self, Rating};
use hybrid_protocol::text::{ClickEvent, Component, HoverEvent};

use super::hybrid_cmd::{field, not_running, t};
use super::source::CommandSource;
use crate::server::Server;

const COMMAND: &str = "/hybrid tunnel";
/// The relay's refusal code for "own names are off".
const NAMES_OFF: u8 = 11;

/// Runs a `hybrid tunnel` subcommand.
pub(super) fn run(
    op: HybridOp,
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    let handle = frame.handle.get().ok_or_else(not_running)?;
    let name = parsed
        .args
        .string("name")
        .map(|n| n.trim().to_ascii_lowercase());
    if let Some(name) = &name
        && !valid_name(name)
    {
        return Err(CommandError::new(
            "%s",
            vec![ErrArg::Component(Box::new(t(
                "tunnel.bad_name",
                "A tunnel name has 3 to 32 characters: a-z, 0-9 and - (not at the start or end)",
                vec![],
            )))],
        ));
    }
    let source = source.clone();
    handle.run_global(move |s: &mut Server| {
        let lines = match op {
            HybridOp::TunnelOn if refuses_offline(s.config().properties.online_mode, op) => {
                offline_refusal()
            }
            HybridOp::TunnelOn | HybridOp::TunnelOnConfirm => {
                let mut lines = Vec::new();
                if !s.config().properties.online_mode {
                    lines.push(offline_warning());
                }
                lines.extend(change(s, "tunnel.enabled", &toml::Value::Boolean(true)));
                lines
            }
            HybridOp::TunnelOff => change(s, "tunnel.enabled", &toml::Value::Boolean(false)),
            HybridOp::TunnelName => change(
                s,
                "tunnel.name",
                &toml::Value::String(name.clone().unwrap_or_default()),
            ),
            _ => status(s),
        };
        for line in lines {
            source.send_system(&source.global(), line);
        }
    });
    Ok(1)
}

/// Whether turning the tunnel on is refused: `online-mode=false` without `confirm`.
fn refuses_offline(online_mode: bool, op: HybridOp) -> bool {
    !online_mode && op == HybridOp::TunnelOn
}

/// The danger of a tunnel to a server in offline mode.
fn offline_warning() -> Component {
    style::warning(t(
        "tunnel.offline",
        "online-mode=false: through the tunnel anyone on the internet can join under any name, also as an operator, and the connections are not encrypted",
        vec![],
    ))
}

/// `tunnel on` with `online-mode=false`: the warning and how to confirm it.
fn offline_refusal() -> Vec<Component> {
    vec![
        offline_warning(),
        style::text(
            t(
                "tunnel.offline_confirm",
                "The tunnel stays off. To publish the server anyway:",
                vec![],
            )
            .append(Component::text(" "))
            .append(button(
                "Turn on anyway",
                "on confirm",
                "Publish this offline-mode server through the tunnel",
            )),
        ),
    ]
}

/// What the relay accepts as an own name (it checks again).
fn valid_name(name: &str) -> bool {
    (3..=32).contains(&name.len())
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Sets a key in `hybrid.toml`, reloads it (which applies the tunnel), then shows the
/// status.
fn change(server: &mut Server, key: &str, value: &toml::Value) -> Vec<Component> {
    let Ok(path) = KeyPath::parse(key) else {
        return Vec::new();
    };
    let reload = match super::config_cmd::edit_file(server, |text| {
        edit::set_in_text(text, &path, value).map(Some)
    }) {
        Ok(Some(reload)) => reload,
        Ok(None) => return Vec::new(),
        Err(lines) => return lines,
    };
    let mut lines = Vec::new();
    if let Err(e) = reload {
        lines.push(style::error(t(
            "reload.failed",
            "Reloading hybrid.toml failed, the old values stay:",
            vec![],
        )));
        lines.push(style::item(style::value(e)));
        return lines;
    }
    if let Some((env, _)) = edit::env_override(&path) {
        lines.push(style::warning(t(
            "config.env",
            "The environment variable %s overrides it: the server keeps %s until it is removed",
            vec![
                super::hybrid_cmd::name(env),
                super::hybrid_cmd::value(edit::shown(&path, value)),
            ],
        )));
    }
    lines.extend(status(server));
    lines
}

/// A button that runs a tunnel subcommand.
fn button(label: &str, sub: &str, what: &str) -> Component {
    style::button(
        Component::text(label),
        Component::text(what),
        ClickEvent::RunCommand(format!("{COMMAND} {sub}")),
    )
}

/// `hybrid tunnel [status]`.
fn status(server: &Server) -> Vec<Component> {
    let rules = &server.config().server.tunnel;
    let mut lines = vec![style::header(t("tunnel.title", "Tunnel", vec![]))];
    let relay = style::value(rules.relay.clone());
    let Some(tunnel) = server.tunnel() else {
        lines.push(field(
            "tunnel.state",
            "State",
            style::rated("off", Rating::Fair)
                .append(Component::text(" "))
                .append(button("Turn on", "on", "Connect to the relay")),
        ));
        lines.push(field("tunnel.relay", "Relay", relay));
        lines.push(style::text(t(
            "tunnel.explain",
            "Friends join your server through the relay, without port forwarding.",
            vec![],
        )));
        return lines;
    };
    let off = button("Turn off", "off", "Disconnect from the relay");
    match tunnel.state() {
        TunnelState::Online {
            address,
            max_players,
            since,
            relay: via,
            ..
        } => {
            lines.push(field(
                "tunnel.state",
                "State",
                style::rated("online", Rating::Good)
                    .append(Component::text(" "))
                    .append(off),
            ));
            lines.push(field(
                "tunnel.address",
                "Address",
                style::name(address.clone())
                    .hover(HoverEvent::ShowText(Component::text(
                        "Click to copy: friends add this server address",
                    )))
                    .click(ClickEvent::CopyToClipboard(address)),
            ));
            lines.push(field(
                "tunnel.relay",
                "Relay",
                relay.append(style::value(format!(" ({via})"))),
            ));
            lines.push(field(
                "tunnel.details",
                "Details",
                style::value(format!(
                    "up to {max_players} players at once, {} connection{} so far, online {}",
                    tunnel.streams(),
                    if tunnel.streams() == 1 { "" } else { "s" },
                    minutes(since.elapsed().as_secs())
                )),
            ));
        }
        TunnelState::Connecting { .. } => {
            lines.push(field(
                "tunnel.state",
                "State",
                style::rated("connecting", Rating::Fair)
                    .append(Component::text(" "))
                    .append(off),
            ));
            lines.push(field("tunnel.relay", "Relay", relay));
        }
        TunnelState::Retrying { error, at } => {
            let left = at.saturating_duration_since(hybrid_platform::time::now());
            lines.push(field(
                "tunnel.state",
                "State",
                style::rated(
                    format!("waiting, next try in {} s", left.as_secs()),
                    Rating::Fair,
                )
                .append(Component::text(" "))
                .append(off),
            ));
            lines.push(field("tunnel.relay", "Relay", relay));
            lines.push(style::item(style::value(error)));
        }
        TunnelState::Captcha { link, message } => {
            lines.push(field(
                "tunnel.state",
                "State",
                style::rated("waiting for the captcha", Rating::Fair)
                    .append(Component::text(" "))
                    .append(off),
            ));
            lines.push(field("tunnel.relay", "Relay", relay));
            if link.is_empty() {
                lines.push(style::item(style::value(message)));
            } else {
                lines.push(style::text(t(
                    "tunnel.captcha",
                    "Confirm once in a browser that a person runs this server; it connects by itself afterwards:",
                    vec![],
                )));
                lines.push(style::item(
                    style::name(link.clone())
                        .hover(HoverEvent::ShowText(Component::text("Click to open")))
                        .click(ClickEvent::OpenUrl(link)),
                ));
            }
        }
        TunnelState::Refused { code, message } => {
            lines.push(field(
                "tunnel.state",
                "State",
                style::rated("refused by the relay", Rating::Bad)
                    .append(Component::text(" "))
                    .append(off),
            ));
            lines.push(field("tunnel.relay", "Relay", relay));
            lines.push(style::item(style::error(Component::text(message))));
            if code == NAMES_OFF {
                lines.push(style::text(
                    t(
                        "tunnel.names_off",
                        "This relay gives every server a generated name.",
                        vec![],
                    )
                    .append(Component::text(" "))
                    .append(button(
                        "Use the generated name",
                        "name",
                        "Clear tunnel.name",
                    )),
                ));
            } else {
                lines.push(style::text(t(
                    "tunnel.rename",
                    "Choose another name with %s",
                    vec![super::hybrid_cmd::arg(style::usage(
                        &format!("{COMMAND} name"),
                        "<name>",
                    ))],
                )));
            }
        }
    }
    lines
}

fn minutes(secs: u64) -> String {
    match secs {
        0..60 => format!("{secs} s"),
        60..3600 => format!("{} min", secs / 60),
        _ => format!("{} h {} min", secs / 3600, secs % 3600 / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_times() {
        assert!(valid_name("my-castle"));
        assert!(!valid_name("ab"));
        assert!(!valid_name("-ab"));
        assert!(!valid_name("a_b"));
        assert!(!valid_name(&"a".repeat(33)));
        assert_eq!(minutes(59), "59 s");
        assert_eq!(minutes(3720), "1 h 2 min");
    }

    #[test]
    fn offline_mode_needs_a_confirmation() {
        assert!(refuses_offline(false, HybridOp::TunnelOn));
        assert!(!refuses_offline(false, HybridOp::TunnelOnConfirm));
        assert!(!refuses_offline(true, HybridOp::TunnelOn));
        assert!(!refuses_offline(false, HybridOp::TunnelOff));
    }
}
