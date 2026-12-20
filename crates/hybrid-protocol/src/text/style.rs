//! The look of Hybrid's own commands, shared by the server and the proxy so that every
//! command answers the same way (`docs/commands.md`, "How the commands look"):
//!
//! - a header `--- Title ---` (dashes dark grey, title gold), with pages `--- Title (1/3) ---`;
//! - help entries `/command <argument> - description`: the command aqua (a click puts it into
//!   the chat input), arguments grey, the dash dark grey, the description white;
//! - fields `Label: value`: label grey, value white, names (players, worlds, plugins) yellow;
//! - success green, errors red, warnings gold; ratings green, yellow or red;
//! - actions as `[Action]` buttons, details that do not fit one line on hover;
//! - lines short enough for the default chat width ([`MAX_LINE`]), long lists in pages.
//!
//! The console gets the same components: the logger shows the colours or strips them. Log
//! lines mark what matters with the same colours through [`console`]: success green, names
//! yellow, values white, titles gold, warnings gold.

use std::fmt;

use super::{ClickEvent, Color, Component, HoverEvent, NamedColor};

/// Titles of headers and sections.
pub const TITLE: NamedColor = NamedColor::Gold;
/// Header dashes, separators, brackets, what is unavailable.
pub const DECOR: NamedColor = NamedColor::DarkGray;
/// Commands one can click.
pub const COMMAND: NamedColor = NamedColor::Aqua;
/// Arguments of a command.
pub const ARGUMENT: NamedColor = NamedColor::Gray;
/// Labels and plain text.
pub const TEXT: NamedColor = NamedColor::Gray;
/// Descriptions of help entries.
pub const DESCRIPTION: NamedColor = NamedColor::White;
/// Values: numbers, sizes, times.
pub const VALUE: NamedColor = NamedColor::White;
/// Names: players, worlds, plugins, files, keys.
pub const NAME: NamedColor = NamedColor::Yellow;
/// Something worked.
pub const SUCCESS: NamedColor = NamedColor::Green;
/// Something failed.
pub const ERROR: NamedColor = NamedColor::Red;
/// Something needs attention.
pub const WARNING: NamedColor = NamedColor::Gold;

/// Characters that fit one line of the chat at its default width (320 pixels): longer lines
/// wrap, so what does not fit goes into a hover text.
pub const MAX_LINE: usize = 53;

/// Text in a colour.
pub fn colored(text: impl Into<String>, color: NamedColor) -> Component {
    Component::text(text).color(Color::Named(color))
}

/// A component (a translatable text, say) in a colour.
pub fn paint(c: Component, color: NamedColor) -> Component {
    c.color(Color::Named(color))
}

/// Plain text: grey.
pub fn text(c: Component) -> Component {
    paint(c, TEXT)
}

/// A value: white.
pub fn value(text: impl Into<String>) -> Component {
    colored(text, VALUE)
}

/// A name: yellow.
pub fn name(text: impl Into<String>) -> Component {
    colored(text, NAME)
}

/// A success: green.
pub fn success(c: Component) -> Component {
    paint(c, SUCCESS)
}

/// A failure: red.
pub fn error(c: Component) -> Component {
    paint(c, ERROR)
}

/// A warning: gold.
pub fn warning(c: Component) -> Component {
    paint(c, WARNING)
}

/// Part of a log line in a colour of the palette, as `§` codes: the console shows them as
/// terminal colours, the log file and consoles without colours strip them. Formats without
/// allocating.
pub fn console<T: fmt::Display>(color: NamedColor, text: T) -> Console<T> {
    Console(color, text)
}

/// See [`console`].
#[derive(Debug)]
pub struct Console<T>(NamedColor, T);

impl<T: fmt::Display> fmt::Display for Console<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "§{}{}§r", self.0.legacy_code(), self.1)
    }
}

/// How good a value is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rating {
    /// Green.
    Good,
    /// Yellow.
    Fair,
    /// Red.
    Bad,
}

/// A value coloured by how good it is.
pub fn rated(text: impl Into<String>, rating: Rating) -> Component {
    colored(
        text,
        match rating {
            Rating::Good => NamedColor::Green,
            Rating::Fair => NamedColor::Yellow,
            Rating::Bad => NamedColor::Red,
        },
    )
}

/// ` · ` between parts of a line.
pub fn separator() -> Component {
    colored(" · ", DECOR)
}

/// `--- Title ---`.
pub fn header(title: Component) -> Component {
    colored("--- ", DECOR)
        .append(paint(title, TITLE))
        .append(colored(" ---", DECOR))
}

/// `--- Title (page/pages) ---`; a single page shows no numbers.
pub fn header_page(title: Component, page: usize, pages: usize) -> Component {
    if pages <= 1 {
        return header(title);
    }
    colored("--- ", DECOR)
        .append(paint(title, TITLE))
        .append(colored(format!(" ({page}/{pages})"), TITLE))
        .append(colored(" ---", DECOR))
}

/// A section title within an answer: gold.
pub fn section(title: Component) -> Component {
    paint(title, TITLE)
}

/// `Label: value`, the label grey.
pub fn field(label: Component, value: Component) -> Component {
    paint(Component::empty(), TEXT)
        .append(label)
        .append(Component::text(": "))
        .append(value)
}

/// An entry of a list: ` • ` and the entry.
pub fn item(entry: Component) -> Component {
    colored(" • ", DECOR).append(entry)
}

/// Hover text on a component.
pub fn hover(c: Component, text: Component) -> Component {
    c.hover(HoverEvent::ShowText(text))
}

/// `/command <arguments>`: the command aqua, the arguments grey; a click puts the command
/// into the chat input.
pub fn usage(command: &str, arguments: &str) -> Component {
    let mut line = colored(command, COMMAND);
    if !arguments.is_empty() {
        line = line.append(colored(format!(" {arguments}"), ARGUMENT));
    }
    suggest(line, command)
}

/// A click that puts `command` (and a space) into the chat input, with a hover saying so.
pub fn suggest(c: Component, command: &str) -> Component {
    c.click(ClickEvent::SuggestCommand(format!("{command} ")))
        .hover(HoverEvent::ShowText(Component::text("Click to fill in")))
}

/// A click that runs `command`, with `what` it does on hover.
pub fn run(c: Component, command: &str, what: Component) -> Component {
    c.click(ClickEvent::RunCommand(command.to_owned()))
        .hover(HoverEvent::ShowText(what))
}

/// `/command <arguments> - description` of a help list; `details` (the full usage, the
/// permission) on hover over the command.
pub fn help_entry(
    command: &str,
    arguments: &str,
    description: Component,
    details: Option<Component>,
) -> Component {
    let mut entry = usage(command, arguments);
    if let Some(details) = details {
        entry = entry.hover(HoverEvent::ShowText(
            details.append(colored("\nClick to fill in", DECOR)),
        ));
    }
    entry
        .append(colored(" - ", DECOR))
        .append(paint(description, DESCRIPTION))
}

/// `[label]` in green that does `click`, with `what` it does on hover.
pub fn button(label: Component, what: Component, click: ClickEvent) -> Component {
    colored("[", SUCCESS)
        .append(label)
        .append(Component::text("]"))
        .click(click)
        .hover(HoverEvent::ShowText(what))
}

/// The page `page` (from 1) of `items` with `per_page` each: the items, the page (clamped to
/// the last one) and the number of pages (at least 1).
pub fn page<T>(items: &[T], page: usize, per_page: usize) -> (&[T], usize, usize) {
    let per_page = per_page.max(1);
    let pages = items.len().div_ceil(per_page).max(1);
    let page = page.clamp(1, pages);
    let start = page.saturating_sub(1).saturating_mul(per_page);
    let end = start.saturating_add(per_page).min(items.len());
    (items.get(start..end).unwrap_or(&[]), page, pages)
}

/// `« Page 1/3 »` below a list of several pages: the arrows run `<command> <page>` for the
/// page before and after; `None` for a single page.
pub fn pager(command: &str, page: usize, pages: usize) -> Option<Component> {
    if pages <= 1 {
        return None;
    }
    let arrow = |symbol: &str, to: usize, active: bool| {
        if active {
            run(
                colored(symbol, COMMAND),
                &format!("{command} {to}"),
                Component::text(format!("Page {to}")),
            )
        } else {
            colored(symbol, DECOR)
        }
    };
    Some(
        arrow("«", page.saturating_sub(1), page > 1)
            .append(colored(format!(" Page {page}/{pages} "), TEXT))
            .append(arrow("»", page.saturating_add(1), page < pages)),
    )
}

/// A whole number with thousands separators: `1,234,567`.
pub fn number(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len().saturating_mul(2));
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && digits.len().saturating_sub(i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn console_parts_are_legacy_codes() {
        assert_eq!(console(SUCCESS, "Done").to_string(), "§aDone§r");
        assert_eq!(console(TITLE, 7).to_string(), "§67§r");
        assert_eq!(NamedColor::Black.legacy_code(), '0');
        assert_eq!(NamedColor::White.legacy_code(), 'f');
    }

    #[test]
    fn header_help_and_pager_read_well() {
        assert_eq!(
            header(Component::text("Hybrid")).plain(),
            "--- Hybrid ---"
        );
        assert_eq!(
            header_page(Component::text("Help"), 2, 3).plain(),
            "--- Help (2/3) ---"
        );
        let entry = help_entry(
            "/hybrid ping",
            "[<player>]",
            Component::text("Ping"),
            None,
        );
        assert_eq!(entry.plain(), "/hybrid ping [<player>] - Ping");
        let json = entry.to_json_string();
        assert!(json.contains("/hybrid ping "), "{json}");
        assert!(json.contains("aqua") && json.contains("gray"), "{json}");
        assert_eq!(pager("/x help", 1, 1), None);
        let pager = pager("/x help", 1, 3)
            .map(|p| p.to_json_string())
            .unwrap_or_default();
        assert!(
            pager.contains("/x help 2") && !pager.contains("/x help 0"),
            "{pager}"
        );
    }

    #[test]
    fn pages_and_numbers() {
        let items: Vec<u32> = (0..20).collect();
        assert_eq!(page(&items, 1, 8), (items.get(0..8).unwrap_or(&[]), 1, 3));
        assert_eq!(page(&items, 9, 8), (items.get(16..20).unwrap_or(&[]), 3, 3));
        assert_eq!(page::<u32>(&[], 2, 8), (&[][..], 1, 1));
        assert_eq!(number(0), "0");
        assert_eq!(number(999), "999");
        assert_eq!(number(1_234_567), "1,234,567");
    }
}
