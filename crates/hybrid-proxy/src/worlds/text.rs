//! How `/world` answers look: a coloured help like the usual server plugins, success in green,
//! errors in red, names yellow (the shared command style), commands clickable.

use hybrid_protocol::text::{ClickEvent, Color, Component, HoverEvent, NamedColor};

use super::command::Outcome;

fn named(text: impl Into<String>, color: NamedColor) -> Component {
    Component::text(text).color(Color::Named(color))
}

/// `parts` alternate between plain text (even) and highlighted names (odd).
fn line(parts: &[&str], base: NamedColor, mark: NamedColor) -> Component {
    let mut out = named("", base);
    for (i, part) in parts.iter().enumerate().filter(|(_, p)| !p.is_empty()) {
        out = out.append(if i % 2 == 1 {
            named(*part, mark)
        } else {
            Component::text(*part)
        });
    }
    out
}

pub(super) fn reply(c: Component) -> Outcome {
    Outcome::Reply(Box::new(c))
}

/// An error line: red, names yellow.
pub(super) fn bad(parts: &[&str]) -> Component {
    line(parts, NamedColor::Red, NamedColor::Yellow)
}

/// A success line: green, names yellow.
pub(super) fn good(parts: &[&str]) -> Component {
    line(parts, NamedColor::Green, NamedColor::Yellow)
}

/// An error: red, names yellow.
pub(super) fn err(parts: &[&str]) -> Outcome {
    reply(bad(parts))
}

/// A success: green, names yellow.
pub(super) fn ok(parts: &[&str]) -> Outcome {
    reply(good(parts))
}

/// The question `/world delete` asks, with `[Confirm]` and `[Cancel]`.
pub(super) fn delete_question(seconds: u64) -> Component {
    let button = |label: &str, color: NamedColor, command: &str, what: &str| {
        named(format!("[{label}]"), color)
            .click(ClickEvent::RunCommand(command.to_owned()))
            .hover(HoverEvent::ShowText(named(what, NamedColor::Gray)))
    };
    named(
        "Delete your world for good? Its Overworld, Nether and End are gone forever, \
         players on it go to the lobby and your invited friends lose access.\n",
        NamedColor::Red,
    )
    .append(button(
        "Confirm",
        NamedColor::Red,
        "/world delete confirm",
        "Delete your world now",
    ))
    .append(Component::text(" "))
    .append(button(
        "Cancel",
        NamedColor::Gray,
        "/world delete cancel",
        "Keep your world",
    ))
    .append(named(
        format!(" (within {seconds} seconds)"),
        NamedColor::DarkGray,
    ))
}

/// A note: grey, names yellow (messages to other players, hints).
pub(super) fn note(parts: &[&str]) -> Component {
    line(parts, NamedColor::Gray, NamedColor::Yellow)
}

/// An aqua command that puts itself into the chat input on click.
pub(super) fn command(text: &str, run: bool) -> Component {
    let (click, hover) = if run {
        (ClickEvent::RunCommand(text.to_owned()), "Click to run")
    } else {
        (
            ClickEvent::SuggestCommand(text.to_owned()),
            "Click to fill in",
        )
    };
    named(text.trim_end(), NamedColor::Aqua)
        .click(click)
        .hover(HoverEvent::ShowText(named(hover, NamedColor::Gray)))
}

/// A header line: `----- title -----`.
pub(super) fn header(title: &str) -> Component {
    named("--- ", NamedColor::DarkGray)
        .append(named(title, NamedColor::Gold))
        .append(named(" ---", NamedColor::DarkGray))
}

/// The `/world help` lines: command, argument, description.
const HELP: [(&str, &str, &str); 8] = [
    ("/world", "", "go to your world"),
    ("/world invite", "<player>", "let a friend in"),
    ("/world uninvite", "<player>", "take an invite back"),
    ("/world join", "<player>", "join a friend's world"),
    ("/world list", "", "your world and friends"),
    ("/world difficulty", "<difficulty>", "change it"),
    ("/world delete", "", "delete your world for good"),
    ("/lobby", "", "back to the lobby"),
];

/// The `/world help` line only admins see.
const ADMIN_HELP: (&str, &str, &str) = ("/world follow", "<player>", "watch a player, unseen");

/// `/world help`; with the admins' lines for an admin.
pub(super) fn help(admin: bool) -> Outcome {
    let mut out = header("Your world");
    let admin = admin.then_some(ADMIN_HELP);
    for (cmd, arg, what) in HELP.into_iter().chain(admin) {
        let typed = if arg.is_empty() {
            cmd.to_owned()
        } else {
            format!("{cmd} ")
        };
        out = out
            .append(Component::text("\n"))
            .append(command(&typed, false));
        if !arg.is_empty() {
            let mut a = named(format!(" {arg}"), NamedColor::Gray);
            if arg == "<difficulty>" {
                a = a.hover(HoverEvent::ShowText(named(
                    "peaceful, easy, normal or hard",
                    NamedColor::Gray,
                )));
            }
            out = out.append(a);
        }
        out = out
            .append(named(" - ", NamedColor::DarkGray))
            .append(named(what, NamedColor::White));
    }
    reply(out)
}
