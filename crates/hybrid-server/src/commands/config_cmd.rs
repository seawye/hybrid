//! `hybrid config` (#615): every key of `hybrid.toml` by command, in game and in the
//! console. `config [list [<section>] [<page>]]` browses the sections and keys with their
//! values and where they come from, `get <key>` shows one key in full, `set <key> <value>` and
//! `reset <key>` change the file (keeping its comments, order and formatting) and reload it,
//! `search <text>` finds keys. The keys come from the rule catalogue, the same one that
//! generates `docs/configuration.md`, so new rules appear here by themselves.
//!
//! Secrets are never shown and only the console may change them. Everything that reads or
//! writes the configuration runs on the server thread, like `hybrid reload config`.

use hybrid_command::SuggestionsBuilder;
use hybrid_command::error::CommandError;
use hybrid_command::{Arg as ErrArg, Parsed};
use hybrid_command_exec::syntax::{CommandId, HybridOp, suggest};
use hybrid_config::edit::{self, KeyPath, Source};
use hybrid_config::{Config, HYBRID_FILE, toml};
use hybrid_protocol::text::style;
use hybrid_protocol::text::{ClickEvent, Component};

use super::hybrid_cmd::{not_running, t};
use super::source::{CommandSource, SourceKind};
use crate::global::Global;
use crate::server::Server;

/// The command, for clicks and hints.
const COMMAND: &str = "/hybrid config";
/// Keys per page of a section.
const PER_PAGE: usize = 8;
/// Sections per page of the overview.
const SECTIONS_PER_PAGE: usize = 10;
/// Matches `search` shows.
const SEARCH_SHOWN: usize = 10;
/// Characters of a value a list line shows; the rest is on hover.
const VALUE_WIDTH: usize = 20;

/// Work on the server thread that answers with lines.
type Task = Box<dyn FnOnce(&Server) -> Vec<Component> + Send>;

/// Runs a `hybrid config` subcommand.
pub(super) fn run(
    op: HybridOp,
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    let handle = frame.handle.get().ok_or_else(not_running)?;
    let arg = |name: &str| parsed.args.string(name).map_or("", String::as_str).trim();
    let task: Task = match op {
        HybridOp::ConfigList => {
            let (section, page) = section_and_page(arg("section"));
            Box::new(move |s| list(s.config(), &dimensions(s), &section, page))
        }
        HybridOp::ConfigGet => {
            let path = key(arg("key"))?;
            Box::new(move |s| get(s.config(), &path))
        }
        HybridOp::ConfigSet => {
            let (path, value) = setting(arg("setting"), source)?;
            let source = source.clone();
            handle.run_global(move |s: &mut Server| {
                for line in set(s, &path, &value) {
                    source.send_system(&source.global(), line);
                }
            });
            return Ok(1);
        }
        HybridOp::ConfigReset => {
            let path = key(arg("key"))?;
            if console_only_key(&path) && !console(source) {
                return Err(console_only(&path));
            }
            let source = source.clone();
            handle.run_global(move |s: &mut Server| {
                for line in reset(s, &path) {
                    source.send_system(&source.global(), line);
                }
            });
            return Ok(1);
        }
        HybridOp::ConfigSearch => {
            let text = arg("text").to_ascii_lowercase();
            Box::new(move |s| search(s.config(), &text))
        }
        _ => Box::new(|s| list(s.config(), &dimensions(s), "", 1)),
    };
    let source = source.clone();
    handle.run_global(move |s: &mut Server| {
        for line in task(s) {
            source.send_system(&source.global(), line);
        }
    });
    Ok(1)
}

/// The loaded worlds' dimension keys.
fn dimensions(server: &Server) -> Vec<String> {
    server
        .global_arc()
        .world
        .dimensions
        .names()
        .map(str::to_owned)
        .collect()
}

/// Whether the sender is the server console (secrets may be changed there only, not over RCON).
fn console(source: &CommandSource) -> bool {
    matches!(source.kind, SourceKind::Console)
}

/// A failure with a plain text.
fn failure(text: impl Into<String>) -> CommandError {
    CommandError::new(
        "%s",
        vec![ErrArg::Component(Box::new(Component::text(text)))],
    )
}

/// Folders the server writes into and deletes from: like secrets, changed from the console
/// only (not in game, not over RCON).
const FOLDER_KEYS: &[&str] = &["backup.directory", "debug.session-recording-dir"];

/// Whether a key may only be changed from the console.
fn console_only_key(path: &KeyPath) -> bool {
    path.secret() || FOLDER_KEYS.contains(&path.key())
}

fn console_only(path: &KeyPath) -> CommandError {
    let (key, fallback) = if path.secret() {
        (
            "config.console_only",
            "%s is a secret and can only be changed from the console",
        )
    } else {
        (
            "config.console_only_folder",
            "%s is a folder of the server and can only be changed from the console",
        )
    };
    CommandError::new(
        "%s",
        vec![ErrArg::Component(Box::new(t(
            key,
            fallback,
            vec![super::hybrid_cmd::plain(path.display())],
        )))],
    )
}

/// The key of a command, or an error naming similar keys.
fn key(text: &str) -> Result<KeyPath, CommandError> {
    KeyPath::parse(text).map_err(|e| {
        let similar: Vec<String> = matching(text.trim_end_matches('.'))
            .into_iter()
            .take(3)
            .map(|p| p.display())
            .collect();
        if similar.is_empty() {
            failure(e)
        } else {
            failure(format!("{e} (did you mean {}?)", similar.join(", ")))
        }
    })
}

/// `<key> <value>` of `set`, checked.
fn setting(text: &str, source: &CommandSource) -> Result<(KeyPath, toml::Value), CommandError> {
    let (key_text, value) = text.split_once(' ').unwrap_or((text, ""));
    let path = key(key_text)?;
    if console_only_key(&path) && !console(source) {
        return Err(console_only(&path));
    }
    if value.trim().is_empty() {
        return Err(failure(format!(
            "{}: missing value; allowed: {}",
            path.display(),
            edit::allowed(&path)
        )));
    }
    let value =
        edit::parse_value(&path, value).map_err(|e| failure(format!("{}: {e}", path.display())))?;
    Ok((path, value))
}

/// `[<section>] [<page>]` of `list`.
fn section_and_page(text: &str) -> (String, usize) {
    let mut words: Vec<&str> = text.split_whitespace().collect();
    let page = match words.last().map(|w| w.parse::<usize>()) {
        Some(Ok(page)) => {
            words.pop();
            page
        }
        _ => 1,
    };
    let section = words.join(" ");
    (section.trim_end_matches('.').to_owned(), page)
}

/// Every key at the top level of the file (`profile` and every rule), in catalogue order.
fn top_keys() -> Vec<KeyPath> {
    std::iter::once(edit::PROFILE_KEY)
        .chain(edit::rules().map(|(r, _)| r.key))
        .filter_map(|k| KeyPath::parse(k).ok())
        .collect()
}

/// The keys of a world's section.
fn world_keys(dimension: &str) -> Vec<KeyPath> {
    edit::rules()
        .filter(|(_, world)| *world)
        .map(|(info, _)| KeyPath {
            world: Some(dimension.to_owned()),
            entry: edit::Entry::Rule { info, world: true },
        })
        .collect()
}

/// The top-level keys whose key or description holds `text`; key matches first.
fn matching(text: &str) -> Vec<KeyPath> {
    let text = text.to_ascii_lowercase();
    let (mut by_key, by_doc): (Vec<KeyPath>, Vec<KeyPath>) = top_keys()
        .into_iter()
        .filter(|p| {
            p.key().contains(&text)
                || p.info()
                    .is_some_and(|i| i.doc.to_ascii_lowercase().contains(&text))
        })
        .partition(|p| p.key().contains(&text));
    by_key.extend(by_doc);
    by_key
}

/// A value for a list line: at most [`VALUE_WIDTH`] characters.
fn short_value(text: &str) -> String {
    if text.chars().count() <= VALUE_WIDTH {
        return text.to_owned();
    }
    let mut short: String = text.chars().take(VALUE_WIDTH.saturating_sub(1)).collect();
    short.push('…');
    short
}

/// Where a value comes from, in words.
fn source_text(config: &Config, source: &Source) -> String {
    match source {
        Source::Env(name) => format!("environment variable {name}"),
        Source::File => HYBRID_FILE.to_owned(),
        Source::WorldSection => format!("the world's section of {HYBRID_FILE}"),
        Source::Hardware => format!(
            "profile {}, adapted to weak hardware (performance.hardware.auto-adapt)",
            config.profile
        ),
        Source::Profile => format!("profile {}", config.profile),
    }
}

/// The short tag of a source in a list line.
fn source_tag(source: &Source) -> Component {
    match source {
        Source::Env(_) => style::warning(Component::text(" env")),
        Source::File => style::colored(" file", style::DECOR),
        Source::WorldSection => style::colored(" world", style::DECOR),
        Source::Hardware => style::colored(" auto", style::DECOR),
        Source::Profile => style::colored(" default", style::DECOR),
    }
}

/// The details of a key: value, source, default, allowed values, when it applies and its
/// description, one per line.
fn details(config: &Config, path: &KeyPath) -> Vec<Component> {
    let shown = |v: Option<toml::Value>| v.map_or_else(String::new, |v| edit::shown(path, &v));
    let label = |key: &str, text: &str| style::text(t(key, text, vec![]));
    let mut lines = vec![
        style::field(
            label("config.value", "Value"),
            style::value(shown(edit::current(config, path))),
        ),
        style::field(
            label("config.source", "Source"),
            style::value(source_text(config, &edit::source(config, path))),
        ),
        style::field(
            label("config.default", "Default"),
            style::value(format!(
                "{} (profile {})",
                shown(edit::profile_value(config.profile, path)),
                config.profile
            )),
        ),
        style::field(
            label("config.allowed", "Allowed"),
            style::value(edit::allowed(path)),
        ),
        style::field(
            label("config.applies", "Applies"),
            if path.restart() {
                style::rated("after a restart", style::Rating::Fair)
            } else {
                style::rated("at once", style::Rating::Good)
            },
        ),
    ];
    if let Some(info) = path.info() {
        let doc: Vec<&str> = info.doc.lines().map(str::trim).collect();
        lines.push(style::text(Component::text(doc.join(" "))));
    }
    lines
}

/// A list line of a key: its name (relative to `prefix`), value and source; the details on
/// hover, a click fills in `set`.
fn entry_line(config: &Config, path: &KeyPath, prefix: &str) -> Component {
    let full = path.display();
    let name = full
        .strip_prefix(prefix)
        .and_then(|n| n.strip_prefix('.'))
        .unwrap_or(&full)
        .to_owned();
    let value = edit::current(config, path).map_or_else(String::new, |v| edit::shown(path, &v));
    let mut hover = style::name(full.clone());
    for line in details(config, path) {
        hover = hover.append(Component::text("\n")).append(line);
    }
    let name = style::name(name)
        .click(ClickEvent::SuggestCommand(format!("{COMMAND} set {full} ")))
        .hover(hybrid_protocol::text::HoverEvent::ShowText(hover));
    style::item(
        name.append(style::colored(": ", style::TEXT))
            .append(style::value(short_value(&value)))
            .append(source_tag(&edit::source(config, path))),
    )
}

/// `config [list [<page>]]`: the sections; `config list <section> [<page>]`: its keys.
fn list(config: &Config, dimensions: &[String], section: &str, page: usize) -> Vec<Component> {
    if section.is_empty() {
        return overview(config, dimensions, page);
    }
    let mut keys = top_keys();
    for dimension in dimensions {
        keys.extend(world_keys(dimension));
    }
    let (wanted, world) = normalize(section);
    if let Some(dimension) = world
        && !dimensions.contains(&dimension)
    {
        keys.extend(world_keys(&dimension));
    }
    let keys: Vec<KeyPath> = keys
        .into_iter()
        .filter(|p| {
            let full = p.display();
            full == wanted
                || full
                    .strip_prefix(wanted.as_str())
                    .is_some_and(|rest| rest.starts_with('.'))
        })
        .collect();
    if keys.is_empty() {
        return vec![style::error(t(
            "config.no_section",
            "No key starts with %s",
            vec![super::hybrid_cmd::name(section)],
        ))];
    }
    let (shown, page, pages) = style::page(&keys, page, PER_PAGE);
    let mut lines = vec![style::header_page(
        Component::text(format!("{HYBRID_FILE}: {wanted}")),
        page,
        pages,
    )];
    lines.extend(shown.iter().map(|p| entry_line(config, p, &wanted)));
    lines.extend(style::pager(
        &format!("{COMMAND} list {wanted}"),
        page,
        pages,
    ));
    lines
}

/// A section as [`KeyPath::display`] writes it (`worlds.the_nether.x` is
/// `worlds.minecraft:the_nether.x`), with the dimension of a world's section.
fn normalize(section: &str) -> (String, Option<String>) {
    let Some(rest) = section.strip_prefix("worlds.") else {
        return (section.to_owned(), None);
    };
    let (dimension, tail) = match rest.strip_prefix('"') {
        Some(quoted) => match quoted.split_once('"') {
            Some(split) => split,
            None => return (section.to_owned(), None),
        },
        None => rest.split_once('.').unwrap_or((rest, "")),
    };
    let dimension = hybrid_data::registry::qualify(dimension).into_owned();
    let mut canonical = world_section(&dimension);
    let tail = tail.trim_start_matches('.');
    if !tail.is_empty() {
        canonical.push('.');
        canonical.push_str(tail);
    }
    (canonical, Some(dimension))
}

/// `worlds.<dimension>`, quoted when the dimension has dots.
fn world_section(dimension: &str) -> String {
    if dimension.contains('.') {
        format!("worlds.\"{dimension}\"")
    } else {
        format!("worlds.{dimension}")
    }
}

/// The sections of the file: the first part of every key, and the loaded worlds' sections.
fn overview(config: &Config, dimensions: &[String], page: usize) -> Vec<Component> {
    let mut sections: Vec<(String, usize)> = Vec::new();
    for path in top_keys().iter().skip(1) {
        let first = path.key().split('.').next().unwrap_or_default();
        match sections.iter_mut().find(|(s, _)| s == first) {
            Some((_, n)) => *n = n.saturating_add(1),
            None => sections.push((first.to_owned(), 1)),
        }
    }
    let world_count = world_keys("").len();
    for dimension in dimensions {
        sections.push((world_section(dimension), world_count));
    }
    let (shown, page, pages) = style::page(&sections, page, SECTIONS_PER_PAGE);
    let profile = KeyPath {
        world: None,
        entry: edit::Entry::Profile,
    };
    let mut lines = vec![
        style::header_page(Component::text(HYBRID_FILE), page, pages),
        style::field(
            style::text(t("config.profile", "Profile", vec![])),
            style::name(config.profile.name())
                .click(ClickEvent::SuggestCommand(format!(
                    "{COMMAND} set {} ",
                    edit::PROFILE_KEY
                )))
                .hover(hybrid_protocol::text::HoverEvent::ShowText(
                    Component::text(source_text(config, &edit::source(config, &profile))),
                )),
        ),
    ];
    for (section, count) in shown {
        let command = format!("{COMMAND} list {section}");
        lines.push(style::item(
            style::run(
                style::colored(section.clone(), style::COMMAND),
                &command,
                Component::text(command.clone()),
            )
            .append(style::colored(format!(" ({count})"), style::DECOR)),
        ));
    }
    lines.extend(style::pager(&format!("{COMMAND} list"), page, pages));
    lines.push(
        style::usage(&format!("{COMMAND} get"), "<key>")
            .append(style::colored(" · ", style::DECOR))
            .append(style::usage(&format!("{COMMAND} search"), "<text>")),
    );
    lines
}

/// `config get <key>`.
fn get(config: &Config, path: &KeyPath) -> Vec<Component> {
    let full = path.display();
    let mut lines = vec![style::header(Component::text(full.clone()))];
    lines.extend(details(config, path));
    let change = style::button(
        Component::text("Change"),
        Component::text(format!("{COMMAND} set {full} <value>")),
        ClickEvent::SuggestCommand(format!("{COMMAND} set {full} ")),
    );
    let reset = style::button(
        Component::text("Reset"),
        Component::text(format!("{COMMAND} reset {full}")),
        ClickEvent::SuggestCommand(format!("{COMMAND} reset {full}")),
    );
    lines.push(change.append(Component::text(" ")).append(reset));
    lines
}

/// `config search <text>`.
fn search(config: &Config, text: &str) -> Vec<Component> {
    let found = matching(text);
    if found.is_empty() {
        return vec![style::error(t(
            "config.not_found",
            "No key matches %s",
            vec![super::hybrid_cmd::name(text)],
        ))];
    }
    let mut lines = vec![style::header(Component::text(format!(
        "{HYBRID_FILE}: {text}"
    )))];
    lines.extend(
        found
            .iter()
            .take(SEARCH_SHOWN)
            .map(|p| entry_line(config, p, "")),
    );
    if found.len() > SEARCH_SHOWN {
        lines.push(style::text(t(
            "config.more",
            "%s more; search for more words",
            vec![super::hybrid_cmd::count(
                u64::try_from(found.len().saturating_sub(SEARCH_SHOWN)).unwrap_or(0),
            )],
        )));
    }
    lines
}

/// Reads the file, applies `change` to its text, checks and writes it, and reloads the
/// configuration. `Err` holds the lines of a failure.
pub(super) fn edit_file(
    server: &mut Server,
    change: impl FnOnce(&str) -> Result<Option<String>, String>,
) -> Result<Option<Result<crate::server::ReloadReport, String>>, Vec<Component>> {
    let fail = |e: String| {
        vec![
            style::error(t(
                "config.write_failed",
                "Could not change %s:",
                vec![super::hybrid_cmd::name(HYBRID_FILE)],
            )),
            style::item(style::value(e)),
        ]
    };
    let file = server.dir().join(HYBRID_FILE);
    let text = hybrid_platform::fs::read_to_string(&file).map_err(|e| fail(e.to_string()))?;
    let Some(edited) = change(&text).map_err(fail)? else {
        return Ok(None);
    };
    edit::validate(&edited).map_err(fail)?;
    if edited != text {
        edit::write_atomic(&file, &edited).map_err(|e| fail(e.to_string()))?;
    }
    Ok(Some(server.reload_config_report()))
}

/// The lines after a change: when it applies, or why it does not.
fn outcome(
    server: &Server,
    path: &KeyPath,
    reload: Result<crate::server::ReloadReport, String>,
) -> Vec<Component> {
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
    if let Some((name, _)) = edit::env_override(path) {
        let value = edit::current(server.config(), path)
            .map_or_else(String::new, |v| edit::shown(path, &v));
        lines.push(style::warning(t(
            "config.env",
            "The environment variable %s overrides it: the server keeps %s until it is removed",
            vec![
                super::hybrid_cmd::name(name),
                super::hybrid_cmd::value(value),
            ],
        )));
    } else if path.restart() {
        lines.push(
            style::rated("Takes effect after a restart ", style::Rating::Fair).append(
                style::button(
                    Component::text("Restart"),
                    Component::text("/hybrid restart"),
                    ClickEvent::SuggestCommand("/hybrid restart".to_owned()),
                ),
            ),
        );
    } else {
        lines.push(style::text(t("config.applied", "Applied now", vec![])));
    }
    lines
}

/// `config set <key> <value>`.
fn set(server: &mut Server, path: &KeyPath, value: &toml::Value) -> Vec<Component> {
    let reload = match edit_file(server, |text| {
        edit::set_in_text(text, path, value).map(Some)
    }) {
        Ok(Some(reload)) => reload,
        Ok(None) => return Vec::new(),
        Err(lines) => return lines,
    };
    let mut lines = vec![style::success(t(
        "config.set",
        "Set %s to %s",
        vec![
            super::hybrid_cmd::name(path.display()),
            super::hybrid_cmd::value(edit::shown(path, value)),
        ],
    ))];
    lines.extend(outcome(server, path, reload));
    lines
}

/// `config reset <key>`.
fn reset(server: &mut Server, path: &KeyPath) -> Vec<Component> {
    let default = edit::profile_value(server.config().profile, path);
    let reload = match edit_file(server, |text| {
        edit::reset_in_text(text, path, default.as_ref())
    }) {
        Ok(Some(reload)) => reload,
        Ok(None) => {
            return vec![style::text(t(
                "config.not_set",
                "%s is not set in hybrid.toml",
                vec![super::hybrid_cmd::name(path.display())],
            ))];
        }
        Err(lines) => return lines,
    };
    let now =
        edit::current(server.config(), path).map_or_else(String::new, |v| edit::shown(path, &v));
    let mut lines = vec![style::success(t(
        "config.reset",
        "Reset %s: now %s",
        vec![
            super::hybrid_cmd::name(path.display()),
            super::hybrid_cmd::value(now),
        ],
    ))];
    lines.extend(outcome(server, path, reload));
    lines
}

/// Every key to complete: `profile`, every rule and every world rule of the loaded worlds.
fn completions(global: &Global) -> Vec<String> {
    let mut keys: Vec<String> = top_keys().iter().map(KeyPath::display).collect();
    for dimension in global.world.dimensions.names() {
        keys.extend(world_keys(dimension).iter().map(KeyPath::display));
    }
    keys
}

/// Where the parts of a key start: 0 and after every dot outside quotes (`worlds."a.b".x`).
fn part_starts(key: &str) -> impl Iterator<Item = usize> + '_ {
    let mut quoted = false;
    std::iter::once(0).chain(key.char_indices().filter_map(move |(i, c)| {
        match c {
            '"' => quoted = !quoted,
            '.' if !quoted => return Some(i.saturating_add(1)),
            _ => {}
        }
        None
    }))
}

/// Every section of `keys` (`performance`, `performance.threads`), each once.
fn sections(keys: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in keys {
        for start in part_starts(key).skip(1) {
            let section = key.get(..start.saturating_sub(1)).unwrap_or_default();
            if !out.iter().any(|s| s == section) {
                out.push(section.to_owned());
            }
        }
    }
    out
}

/// Suggests the whole entries of `candidates` that start with what is typed, or one of whose
/// parts does (`threads` finds `performance.threads.compute`, like Vanilla finds `stone` in
/// `minecraft:stone`); without such entries, those holding it.
///
/// Whole entries and never a part up to its dot (`movement.`): after Tab the Vanilla client
/// keeps the list it has and asks for no new one until the next typed character, so a part
/// would end the completion. The console completes the common prefix part by part itself.
fn suggest_keys(builder: &mut SuggestionsBuilder<'_>, candidates: &[String]) {
    let typed = builder.remaining_lower().to_owned();
    let mut out: Vec<&str> = candidates
        .iter()
        .filter(|key| {
            part_starts(key).any(|i| key.get(i..).is_some_and(|rest| rest.starts_with(&typed)))
        })
        .map(String::as_str)
        .collect();
    if out.is_empty() {
        out = candidates
            .iter()
            .filter(|k| k.contains(typed.as_str()))
            .map(String::as_str)
            .collect();
    }
    for part in out {
        builder.suggest(part);
    }
}

/// The suggestions of the `hybrid.config.*` providers.
pub(crate) fn suggest(provider: &str, global: &Global, builder: &mut SuggestionsBuilder<'_>) {
    let keys = completions(global);
    if provider == suggest::HYBRID_CONFIG_SECTION {
        suggest_keys(builder, &sections(&keys));
        return;
    }
    if provider != suggest::HYBRID_CONFIG_SET {
        suggest_keys(builder, &keys);
        return;
    }
    let remaining = builder.remaining();
    let Some((key_text, _)) = remaining.split_once(' ') else {
        suggest_keys(builder, &keys);
        return;
    };
    let Ok(path) = KeyPath::parse(key_text) else {
        return;
    };
    let start = builder
        .start()
        .saturating_add(key_text.len())
        .saturating_add(1);
    let mut values = builder.offset(start);
    let mut candidates = edit::suggested_values(&path);
    if let Some(info) = path.info()
        && let Some(default) = edit::profile_value(hybrid_config::Profile::default(), &path)
        && !info.secret
    {
        candidates.push(default.to_string());
    }
    candidates.dedup();
    values.suggest_matching(candidates.iter().map(String::as_str));
    builder.add(values);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_and_pages_parse() {
        assert_eq!(section_and_page(""), (String::new(), 1));
        assert_eq!(section_and_page("2"), (String::new(), 2));
        assert_eq!(
            section_and_page("performance.threads. 3"),
            ("performance.threads".to_owned(), 3)
        );
        assert_eq!(
            normalize("worlds.the_nether.spawning"),
            (
                "worlds.minecraft:the_nether.spawning".to_owned(),
                Some("minecraft:the_nether".to_owned())
            )
        );
        assert_eq!(
            normalize("worlds.\"a:b.c\""),
            ("worlds.\"a:b.c\"".to_owned(), Some("a:b.c".to_owned()))
        );
        assert_eq!(normalize("performance"), ("performance".to_owned(), None));
    }

    /// The suggestions for `typed` from `candidates`, as the client gets them.
    fn complete(candidates: &[String], typed: &str) -> Vec<String> {
        let prefix = "hybrid config get ";
        let input = format!("{prefix}{typed}");
        let mut builder = SuggestionsBuilder::new(&input, prefix.len());
        suggest_keys(&mut builder, candidates);
        let suggestions = builder.build();
        if !suggestions.texts().is_empty() {
            assert_eq!(
                suggestions.to_packet(0, &input, usize::MAX).start,
                prefix.len()
            );
        }
        suggestions
            .texts()
            .iter()
            .map(|s| (*s).to_owned())
            .collect()
    }

    /// #805: after Tab the client keeps its list and asks again only on the next typed
    /// character, so every suggestion is a whole key, already for the first part.
    #[test]
    fn keys_complete_whole_through_every_part() {
        let keys: Vec<String> = top_keys().iter().map(KeyPath::display).collect();
        let mut movement: Vec<String> = keys
            .iter()
            .filter(|k| k.starts_with("movement."))
            .cloned()
            .collect();
        movement.sort();
        assert!(movement.len() > 1, "{movement:?}");
        assert_eq!(complete(&keys, "movem"), movement);
        assert_eq!(complete(&keys, "movement."), movement);
        assert_eq!(complete(&keys, "MOVEMENT."), movement);
        let first = complete(&keys, "");
        assert_eq!(first.len(), keys.len());
        assert!(first.iter().all(|k| !k.ends_with('.')), "{first:?}");
        let threads = complete(&keys, "performance.threads.");
        assert!(threads.contains(&"performance.threads.compute".to_owned()));
        assert!(
            threads
                .iter()
                .all(|k| k.starts_with("performance.threads."))
        );
        // A later part finds the key, like Vanilla finds `stone` in `minecraft:stone`.
        let compute = complete(&keys, "compute");
        assert!(
            compute.contains(&"performance.threads.compute".to_owned()),
            "{compute:?}"
        );
        assert_eq!(complete(&keys, "no_such_key_at_all"), Vec::<String>::new());
    }

    #[test]
    fn world_keys_and_sections_complete_whole() {
        let mut keys = world_keys("minecraft:the_nether")
            .iter()
            .map(KeyPath::display)
            .collect::<Vec<_>>();
        keys.extend(world_keys("my:a.b").iter().map(KeyPath::display));
        let nether = complete(&keys, "worlds.minecraft:the_n");
        assert_eq!(nether.len(), world_keys("").len());
        assert!(
            nether
                .iter()
                .all(|k| k.starts_with("worlds.minecraft:the_nether."))
        );
        let quoted = complete(&keys, "worlds.\"my:a.b\".");
        assert_eq!(quoted.len(), world_keys("").len(), "{quoted:?}");
        let sections = sections(&keys);
        assert!(sections.contains(&"worlds".to_owned()), "{sections:?}");
        assert!(sections.contains(&"worlds.minecraft:the_nether".to_owned()));
        assert!(
            sections.contains(&"worlds.\"my:a.b\"".to_owned()),
            "{sections:?}"
        );
        assert!(
            !sections.iter().any(|s| s == "worlds.\"my:a"),
            "{sections:?}"
        );
        let listed = complete(&sections, "worlds.minecraft:the_neth");
        assert!(
            listed.contains(&"worlds.minecraft:the_nether".to_owned()),
            "{listed:?}"
        );
    }
}
