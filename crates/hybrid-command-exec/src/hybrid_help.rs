//! The help of `hybrid` (#608): `/hybrid [help [<page>]]` lists the subcommands the
//! sender may use in pages, each with its arguments and a short description (the full usage
//! and the permission node on hover, a click fills it in); a line of `hybrid` that does not
//! parse gets its usage below the error. Also the tab completion values of its arguments.

use std::sync::{Arc, PoisonError};

use crate::syntax::{HybridOp, suggest};
use hybrid_command::{Requirement, Source as _};
use hybrid_protocol::text::style;
use hybrid_protocol::text::{Arg, Component, NamedColor};

use super::source::{CommandSource, SourceKind};
use crate::Parts;

/// A text of the `hybrid` commands: key `hybrid.command.<key>`, English fallback.
pub fn t(key: &str, fallback: &str, args: Vec<Arg>) -> Component {
    Component::translatable_args(format!("hybrid.command.{key}"), args).fallback(fallback)
}

/// A component argument of a `hybrid` text.
pub fn arg(c: Component) -> Arg {
    Arg::Component(Box::new(c))
}

/// A subcommand in the help: name, arguments shown in the list, every form, description.
struct Sub {
    name: &'static str,
    arguments: &'static str,
    forms: &'static [&'static str],
    description: &'static str,
}

const fn sub(
    name: &'static str,
    arguments: &'static str,
    forms: &'static [&'static str],
    description: &'static str,
) -> Sub {
    Sub {
        name,
        arguments,
        forms,
        description,
    }
}

/// Every subcommand of [`HybridOp::SUBCOMMANDS`]; a list line stays within the chat width.
const SUBS: [Sub; 23] = [
    sub("version", "", &[""], "Server version"),
    sub("status", "", &[""], "TPS, tick times, memory"),
    sub("memory", "", &[""], "Memory use"),
    sub("chunks", "[<world>]", &["[<world>]"], "Busiest chunks"),
    sub(
        "entities",
        "[<world>]",
        &["[<world> [<type>]]"],
        "Entities by type",
    ),
    sub(
        "profile",
        "[<seconds>]",
        &["[<seconds>]"],
        "Profile the server",
    ),
    sub(
        "lag",
        "[<seconds>]",
        &[
            "[<seconds>]",
            "stop",
            "chunks|entities|blocks|worlds|plugins [<page>]",
        ],
        "Find lag",
    ),
    sub("reload", "config", &["config"], "Reload hybrid.toml"),
    sub(
        "config",
        "[<action>]",
        &[
            "[list [<section>] [<page>]]",
            "get <key>",
            "set <key> <value>",
            "reset <key>",
            "search <text>",
        ],
        "Change settings",
    ),
    sub("debug", "<player>", &["<player>"], "Connection details"),
    sub(
        "session",
        "[mark]",
        &["", "mark [<note>]"],
        "Session recording",
    ),
    sub(
        "plugins",
        "[<action>]",
        &[
            "[list [<page>]]",
            "reload [<plugin>]",
            "enable <plugin>",
            "disable <plugin>",
            "load [<file>]",
        ],
        "Manage plugins",
    ),
    sub("players", "[<page>]", &["[<page>]"], "Online players"),
    sub("ping", "[<player>]", &["[<player>]"], "Latency"),
    sub("worlds", "", &[""], "Loaded worlds"),
    sub(
        "restart",
        "[<seconds>]",
        &[
            "[<seconds> [<reason>]]",
            "update [<seconds> [<reason>]]",
            "cancel",
        ],
        "Restart the server",
    ),
    sub(
        "update",
        "[<seconds>]",
        &["[<seconds> [<reason>]]", "download", "cancel"],
        "Update the server",
    ),
    sub(
        "backup",
        "[<name>]",
        &[
            "[<name>]",
            "now [<name>]",
            "status",
            "list [<page>]",
            "save",
            "restore <backup> | cancel",
            "export <backup>",
        ],
        "Backups",
    ),
    sub(
        "schedule",
        "[<action>]",
        &[
            "[list [<page>]]",
            "add <name> restart|backup <when>",
            "add <name> announce|command \"<when>\" <text>",
            "remove <task>",
            "run <task>",
            "skip <task>",
            "pause|resume <task>",
        ],
        "Scheduled tasks",
    ),
    sub(
        "pregen",
        "[<action>]",
        &[
            "start [<world>] [center <x> <z>|spawn] [radius <n> [blocks|chunks]] \
             [shape square|circle]",
            "start [<world>] worldborder",
            "confirm",
            "status",
            "pause [<world>]",
            "continue [<world>]",
            "cancel [<world>]",
        ],
        "Generate chunks",
    ),
    sub("dump", "", &[""], "Bug report file"),
    sub(
        "tunnel",
        "[<action>]",
        &["[status]", "on", "off", "name [<name>]"],
        "No port forwarding",
    ),
    sub(
        "multiversion",
        "[<action>]",
        &["blocks", "blocks <version> [<page>]"],
        "Older clients",
    ),
];

/// Help entries per page.
const PER_PAGE: usize = 8;

/// The labels of the command.
const LABELS: [&str; 4] = ["hybrid", "soul", "hybrid:hybrid", "hybrid:soul"];

/// The subcommands `source` may use, with their permission node; those the server left out
/// (`session` without its setting) are not there.
fn allowed(source: &CommandSource) -> Vec<(&'static Sub, &'static str)> {
    let commands = Arc::clone(
        &source
            .global()
            .systems
            .commands
            .read()
            .unwrap_or_else(PoisonError::into_inner),
    );
    HybridOp::SUBCOMMANDS
        .into_iter()
        .filter(|(_, name, ..)| commands.find(&["hybrid", name]).is_some())
        .filter(|(_, _, node, level)| {
            source.meets(&Requirement {
                level: *level,
                permission: Some(node),
                node_decides: true,
            })
        })
        .filter_map(|(_, name, node, _)| SUBS.iter().find(|s| s.name == name).map(|s| (s, node)))
        .collect()
}

/// The full usage of a subcommand, a line per form.
fn forms(sub: &Sub) -> String {
    sub.forms
        .iter()
        .map(|form| {
            if form.is_empty() {
                format!("/hybrid {}", sub.name)
            } else {
                format!("/hybrid {} {form}", sub.name)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `hybrid help [<page>]`: the page of the subcommands `source` may use.
pub fn help_lines(source: &CommandSource, page: usize) -> Vec<Component> {
    help_page(&allowed(source), page)
}

fn help_page(allowed: &[(&Sub, &str)], page: usize) -> Vec<Component> {
    let (entries, page, pages) = style::page(allowed, page, PER_PAGE);
    let mut lines = vec![style::header_page(
        t("help", "Hybrid commands", vec![]),
        page,
        pages,
    )];
    for (sub, node) in entries {
        let details = Component::text(forms(sub)).append(style::colored(
            format!("\nPermission: {node}"),
            NamedColor::DarkGray,
        ));
        lines.push(style::help_entry(
            &format!("/hybrid {}", sub.name),
            sub.arguments,
            t(&format!("help.{}", sub.name), sub.description, vec![]),
            Some(details),
        ));
    }
    lines.extend(style::pager("/hybrid help", page, pages));
    lines
}

/// Below the error of a `hybrid` line that does not parse: the usage of its subcommand, or
/// where the help is. Nothing for other commands and for command blocks.
pub fn send_usage_hint(source: &CommandSource, global: &Parts<'_>, command: &str) {
    if matches!(
        source.kind,
        SourceKind::CommandBlock(_) | SourceKind::Server
    ) {
        return;
    }
    for line in usage_hint(&allowed(source), command) {
        source.send_system(global, line);
    }
}

fn usage_hint(allowed: &[(&Sub, &str)], command: &str) -> Vec<Component> {
    let mut words = command.trim_start_matches('/').split_whitespace();
    if !words.next().is_some_and(|label| LABELS.contains(&label)) {
        return Vec::new();
    }
    let Some(sub) = words
        .next()
        .and_then(|name| allowed.iter().find(|(s, _)| s.name == name))
        .map(|(s, _)| *s)
    else {
        return vec![style::text(t(
            "help.hint",
            "See %s for the commands",
            vec![arg(style::run(
                style::colored("/hybrid help", style::COMMAND),
                "/hybrid help",
                Component::text("Click to show the commands"),
            ))],
        ))];
    };
    let command = format!("/hybrid {}", sub.name);
    let label = style::text(t("usage", "Usage:", vec![]));
    match sub.forms {
        [form] => vec![
            label
                .append(Component::text(" "))
                .append(style::usage(&command, form)),
        ],
        forms => std::iter::once(label)
            .chain(
                forms
                    .iter()
                    .map(|form| style::item(style::usage(&command, form))),
            )
            .collect(),
    }
}

/// The values of the `hybrid.*` suggestion providers.
pub fn suggestions(provider: &str) -> Vec<String> {
    let values: &[&str] = match provider {
        suggest::HYBRID_SECONDS => &["10", "30", "60", "300"],
        suggest::HYBRID_RADIUS => &["500", "1000", "2500", "5000", "10000"],
        _ => &[],
    };
    values.iter().map(|v| (*v).to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn english(c: &Component) -> String {
        c.to_string_in(&|_| None)
    }

    fn all() -> Vec<(&'static Sub, &'static str)> {
        SUBS.iter().map(|s| (s, "hybrid.command.x")).collect()
    }

    #[test]
    fn every_subcommand_has_help_and_fits_the_chat() {
        for (_, name, ..) in HybridOp::SUBCOMMANDS {
            let sub = SUBS.iter().find(|s| s.name == name);
            let sub = sub.unwrap_or_else(|| panic!("no help for {name}"));
            let line = format!(
                "/hybrid {} {} - {}",
                sub.name, sub.arguments, sub.description
            );
            assert!(line.len() <= style::MAX_LINE, "{line}");
        }
        for sub in &SUBS {
            let listed = HybridOp::SUBCOMMANDS
                .iter()
                .any(|(_, n, ..)| *n == sub.name);
            assert!(listed, "help for {} that is no subcommand", sub.name);
        }
    }

    #[test]
    fn help_pages_and_usage() {
        let pages = SUBS.len().div_ceil(PER_PAGE);
        assert!(pages > 1, "the help must show its pager");
        let lines = help_page(&all(), 1);
        let text: Vec<String> = lines.iter().map(english).collect();
        assert_eq!(text.len(), PER_PAGE + 2);
        assert_eq!(text[0], format!("--- Hybrid commands (1/{pages}) ---"));
        assert_eq!(text[1], "/hybrid version - Server version");
        assert_eq!(text[PER_PAGE + 1], format!("« Page 1/{pages} »"));
        // A page past the end shows the last one: the rest of the entries, header and pager.
        let last: Vec<String> = help_page(&all(), pages + 4).iter().map(english).collect();
        let rest = SUBS.len() - (pages - 1) * PER_PAGE;
        assert_eq!(last.len(), rest + 2);
        assert_eq!(
            last[0],
            format!("--- Hybrid commands ({pages}/{pages}) ---")
        );
        assert!(last[rest].starts_with(&format!("/hybrid {} ", SUBS[SUBS.len() - 1].name)));
        let hint: Vec<String> = usage_hint(&all(), "soul debug")
            .iter()
            .map(english)
            .collect();
        assert_eq!(hint, ["Usage: /hybrid debug <player>"]);
        let hint = usage_hint(&all(), "hybrid backup x");
        assert_eq!(hint.len(), 8);
        assert_eq!(english(&hint[4]), " • /hybrid backup list [<page>]");
        assert_eq!(
            english(&usage_hint(&all(), "hybrid nope")[0]),
            "See /hybrid help for the commands"
        );
        assert_eq!(usage_hint(&all(), "give @s stone").len(), 0);
    }
}
