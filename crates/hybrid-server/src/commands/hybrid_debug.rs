//! `hybrid debug <player>` and the client and ping texts that `players` shares with it.

use std::time::Duration;

use hybrid_command::error::CommandError;
use hybrid_command::{Arg as ErrArg, Parsed};
use hybrid_command_exec::syntax::CommandId;
use hybrid_protocol::text::style::{self, Rating};
use hybrid_protocol::text::{ClickEvent, Component, HoverEvent};

use super::Env;
use super::hybrid_cmd::{arg, field, name, plain, short, t, value};
use super::source::CommandSource;
use crate::player_list::Uuid;

/// What `debug` reads of the player in its world.
#[derive(Debug, Clone, Default)]
struct PlayerView {
    client_view: u8,
    view: i32,
    server_view: i32,
    language: String,
}

/// `hybrid debug <player>`: the facts at once, then the packet rates over one second.
pub(super) fn debug(
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    env: &mut Env<'_>,
    server: &crate::frame::Frame,
) -> Result<i32, CommandError> {
    let selector = parsed.args.selector("player").ok_or_else(|| {
        CommandError::new(
            "command.exception",
            vec![ErrArg::Str("missing argument player".into())],
        )
    })?;
    let target = super::select::single(env, source, selector)?;
    let global = env.global;
    let entry = global
        .roster
        .players
        .snapshot()
        .into_iter()
        .find(|p| p.uuid == Uuid(target.uuid))
        .ok_or_else(|| CommandError::new("argument.entity.notfound.player", vec![]))?;
    let source = source.clone();
    let world = entry.world;
    let queued = server.run_in_world(world, move |w| {
        let view = w
            .level()
            .entities
            .player_by_uuid(entry.uuid.0)
            .and_then(|id| w.level().entities.player(id))
            .map(|p| PlayerView {
                client_view: p.client.view_distance,
                view: p.chunk_view.view_distance,
                server_view: w.players.view_distance(),
                language: p.client.language.clone(),
            })
            .unwrap_or_default();
        let dimension = w.dimension().to_owned();
        for line in debug_lines(&entry, &view, &dimension) {
            source.send_system(&source.global(), line);
        }
        let Some(details) = entry.details.clone() else {
            return;
        };
        let before = (details.packets_received(), details.packets_sent());
        // The rates over the next second, from the connection's counters.
        let _ = hybrid_platform::thread::named("Packet rates".to_owned()).spawn(move || {
            hybrid_platform::thread::sleep(Duration::from_secs(1));
            let after = (details.packets_received(), details.packets_sent());
            source.send_system(
                &source.global(),
                style::text(t(
                    "debug.packets",
                    "Packets: %s/s in, %s/s out",
                    vec![
                        value(after.0.saturating_sub(before.0).to_string()),
                        value(after.1.saturating_sub(before.1).to_string()),
                    ],
                ))
                .hover(HoverEvent::ShowText(Component::text(format!(
                    "Since joining: {} in, {} out",
                    style::number(after.0),
                    style::number(after.1)
                )))),
            );
        });
    });
    if !queued {
        return Err(super::hybrid_cmd::not_running());
    }
    Ok(1)
}

/// The edition and client version of a player.
pub(super) fn client_text(bedrock: bool, details: Option<&hybrid_net::ClientDetails>) -> String {
    if bedrock {
        return "Bedrock (through the Bedrock frontend)".to_owned();
    }
    match details {
        Some(details) => java_text(details.protocol()),
        None => "Java (in-process connection)".to_owned(),
    }
}

/// A Java client of `protocol`.
fn java_text(protocol: i32) -> String {
    if protocol == hybrid_protocol::PROTOCOL_VERSION {
        return format!(
            "Java {} (protocol {protocol})",
            hybrid_protocol::VERSION_ID
        );
    }
    let name = hybrid_multiversion::Accepted::all()
        .version(protocol)
        .map_or_else(|| "?".to_owned(), |v| v.names.join("/"));
    format!("Java {name} (protocol {protocol}, through the multi-version layer)")
}

/// A short client text for a list line: `Java 26.3`, `Java 1.21.4`, `Bedrock`.
pub(super) fn client_short(
    bedrock: bool,
    details: Option<&hybrid_net::ClientDetails>,
) -> String {
    if bedrock {
        return "Bedrock".to_owned();
    }
    let Some(protocol) = details.map(hybrid_net::ClientDetails::protocol) else {
        return "Java".to_owned();
    };
    if protocol == hybrid_protocol::PROTOCOL_VERSION {
        return format!("Java {}", hybrid_protocol::VERSION_ID);
    }
    hybrid_multiversion::Accepted::all()
        .version(protocol)
        .and_then(|v| v.names.first())
        .map_or_else(|| "Java".to_owned(), |n| format!("Java {n}"))
}

fn debug_lines(
    entry: &crate::player_list::PlayerEntry,
    view: &PlayerView,
    dimension: &str,
) -> Vec<Component> {
    let brand = entry
        .details
        .as_ref()
        .and_then(|d| d.brand().map(str::to_owned))
        .unwrap_or_else(|| "unknown".to_owned());
    let ms = entry.sink.latency_ms();
    vec![
        style::header(t("debug", "Debug of %s", vec![plain(entry.name.clone())]))
            .hover(HoverEvent::ShowText(Component::text(format!(
                "{}\nClick to copy the UUID",
                entry.uuid
            ))))
            .click(ClickEvent::CopyToClipboard(entry.uuid.to_string())),
        style::hover(
            field(
                "debug.client",
                "Client",
                style::value(client_short(entry.bedrock, entry.details.as_deref())),
            ),
            Component::text(client_text(entry.bedrock, entry.details.as_deref())),
        ),
        style::text(t(
            "debug.brand",
            "Brand: %s, language: %s",
            vec![name(brand), value(view.language.clone())],
        )),
        style::text(t(
            "debug.connection",
            "Ping: %s, address: %s",
            vec![arg(ping_value(ms)), value(entry.ip.clone())],
        )),
        field("debug.world", "World", style::name(short(dimension))),
        style::text(t(
            "debug.view",
            "View distance: %s (client %s, server %s)",
            vec![
                value(view.view.to_string()),
                plain(view.client_view.to_string()),
                plain(view.server_view.to_string()),
            ],
        )),
    ]
}

/// A ping coloured by how good it is.
pub(super) fn ping_value(ms: u32) -> Component {
    let rating = match ms {
        ..150 => Rating::Good,
        150..300 => Rating::Fair,
        _ => Rating::Bad,
    };
    style::rated(format!("{ms} ms"), rating)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_names_edition_and_version() {
        assert_eq!(
            client_text(true, None),
            "Bedrock (through the Bedrock frontend)"
        );
        assert_eq!(client_text(false, None), "Java (in-process connection)");
        assert_eq!(
            java_text(hybrid_protocol::PROTOCOL_VERSION),
            format!(
                "Java {} (protocol {})",
                hybrid_protocol::VERSION_ID,
                hybrid_protocol::PROTOCOL_VERSION
            )
        );
        let older = hybrid_multiversion::Accepted::all().versions()[0];
        let text = java_text(older.protocol);
        assert!(text.contains(older.names[0]), "{text}");
        assert!(text.ends_with("through the multi-version layer)"), "{text}");
    }
}
