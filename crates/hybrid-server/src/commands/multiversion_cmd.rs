//! `hybrid multiversion [blocks [<version> [<page>]]]`: the stand-in blocks clients of older
//! versions see. Without a version it lists the server owner's (`multiversion-blocks.toml`) in
//! effect; with one, every block that version lacks and what its clients see instead, the
//! server owner's choices marked.

use hybrid_command::error::CommandError;
use hybrid_command::{Arg as ErrArg, Parsed};
use hybrid_command_exec::syntax::CommandId;
use hybrid_multiversion::{STAND_INS_FILE, SUPPORTED, StandIns, Version};
use hybrid_protocol::text::{Component, style};

use super::admin_cmd::{PER_PAGE, page};
use super::hybrid_cmd::{count, name, not_running, plain, t};
use super::source::CommandSource;
use crate::server::Server;

const COMMAND: &str = "/hybrid multiversion blocks";

/// Runs `hybrid multiversion`.
pub(super) fn run(
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    let version = match parsed.args.string("version") {
        Some(given) => Some(
            *SUPPORTED
                .iter()
                .find(|v| v.names.contains(&given.as_str()))
                .ok_or_else(|| unknown_version(given))?,
        ),
        None => None,
    };
    let page = page(parsed);
    let handle = frame.handle.get().ok_or_else(not_running)?;
    let source = source.clone();
    handle.run_global(move |server: &mut Server| {
        let lines = match (server.stand_ins(), version) {
            (Some(stand_ins), Some(v)) => version_lines(stand_ins, &v, page),
            (Some(stand_ins), None) => overview(stand_ins),
            (None, _) => vec![style::error(t(
                "not_running",
                "The server is not running",
                vec![],
            ))],
        };
        for line in lines {
            source.send_system(&source.global(), line);
        }
    });
    Ok(1)
}

fn unknown_version(given: &str) -> CommandError {
    let supported: Vec<&str> = SUPPORTED
        .iter()
        .flat_map(|v| v.names.iter().copied())
        .collect();
    CommandError::new(
        "%s",
        vec![ErrArg::Component(Box::new(t(
            "multiversion.unknown_version",
            "No supported older version %s; supported: %s",
            vec![plain(given), plain(supported.join(", "))],
        )))],
    )
}

/// The server owner's stand-ins in effect, each with the versions whose clients see it.
fn overview(stand_ins: &StandIns) -> Vec<Component> {
    let overridden = stand_ins.overridden();
    let mut lines = vec![style::header(t(
        "multiversion.blocks",
        "Stand-in blocks for older clients",
        vec![],
    ))];
    if overridden.is_empty() {
        lines.push(style::text(t(
            "multiversion.blocks.built_in",
            "Only the built-in stand-ins apply (no entries in %s)",
            vec![name(STAND_INS_FILE)],
        )));
    } else {
        lines.push(style::text(t(
            "multiversion.blocks.own",
            "From %s:",
            vec![name(STAND_INS_FILE)],
        )));
    }
    for (source, target, versions) in overridden {
        lines.push(style::item(
            style::name(short(source))
                .append(style::colored(" → ", style::DECOR))
                .append(style::value(short(target)))
                .append(style::separator())
                .append(style::colored(versions.join(", "), style::TEXT)),
        ));
    }
    lines.push(style::text(t(
        "multiversion.blocks.more",
        "Every stand-in of a version: %s",
        vec![plain(format!("{COMMAND} <version>"))],
    )));
    lines
}

/// Every block `version` lacks with what its clients see, one page.
fn version_lines(stand_ins: &StandIns, version: &Version, page: usize) -> Vec<Component> {
    let shown = stand_ins.shown(version);
    let (entries, page, pages) = style::page(&shown, page, PER_PAGE);
    let mut lines = vec![style::header_page(
        t(
            "multiversion.blocks.version",
            "Blocks %s clients lack: %s",
            vec![
                plain(version.id),
                count(u64::try_from(shown.len()).unwrap_or(0)),
            ],
        ),
        page,
        pages,
    )];
    for &(block, instead, own) in entries {
        let mut line = style::item(style::name(short(block)))
            .append(style::colored(" → ", style::DECOR))
            .append(style::value(instead.map_or("air", short)));
        if own {
            line = line
                .append(style::separator())
                .append(style::colored(STAND_INS_FILE, style::TEXT));
        }
        lines.push(line);
    }
    let command = format!("{COMMAND} {}", version.id);
    lines.extend(style::pager(&command, page, pages));
    lines
}

/// A block name without the `minecraft:` namespace.
fn short(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}
