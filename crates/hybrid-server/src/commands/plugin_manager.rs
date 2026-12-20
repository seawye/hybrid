//! `hybrid plugins` (#568): the plugins with their state and version, and the manager of
//! the plugins a plugin hosts (the Open Bukkit Layer's Java plugins): `reload` loads all of
//! them anew while players stay online, `reload <plugin>`, `enable`, `disable` and `load
//! <file>` act on one. The hosting plugin does the single operations and answers the sender
//! itself; reloading all restarts it (`PluginHost::restart`).

use hybrid_command::Arg as ErrArg;
use hybrid_command::Parsed;
use hybrid_command::error::CommandError;
use hybrid_command_exec::syntax::{CommandId, HybridOp};
use hybrid_plugin_host::{PluginEntry, RestartDone, manager_op};
use hybrid_protocol::text::style;
use hybrid_protocol::text::{Arg, ClickEvent, Component, HoverEvent};

use super::source::CommandSource;
use crate::global::Global;
use crate::server::Server;

/// Answers a reload of all hosted plugins once it ended.
pub(crate) type Reply = Box<dyn FnOnce(&Global, Vec<Component>) + Send>;

/// A text of these commands: key `hybrid.command.plugins.<key>`, English fallback.
fn t(key: &str, fallback: &str, args: Vec<Arg>) -> Component {
    Component::translatable_args(format!("hybrid.command.plugins.{key}"), args)
        .fallback(fallback)
}

fn value(text: impl Into<String>) -> Arg {
    Arg::Component(Box::new(style::value(text)))
}

fn err(key: &str, fallback: &str, args: Vec<Arg>) -> CommandError {
    CommandError::new(
        "%s",
        vec![ErrArg::Component(Box::new(t(key, fallback, args)))],
    )
}

/// Runs a `hybrid plugins` subcommand.
pub(crate) fn run(
    op: HybridOp,
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    frame: &crate::frame::Frame,
) -> Result<i32, CommandError> {
    let global = &*frame.global;
    let name = |arg: &str| {
        parsed
            .args
            .string(arg)
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
    };
    let (code, target) = match op {
        HybridOp::Plugins => return Ok(list(source, global, super::admin_cmd::page(parsed))),
        HybridOp::PluginsReload => match name("plugin") {
            Some(plugin) => (manager_op::RELOAD, plugin),
            None => return reload_all(source, frame),
        },
        HybridOp::PluginsEnable => (manager_op::ENABLE, name("plugin").unwrap_or_default()),
        HybridOp::PluginsDisable => (manager_op::DISABLE, name("plugin").unwrap_or_default()),
        _ => match name("file") {
            Some(file) => (manager_op::LOAD, file),
            None => return Ok(load_choices(source, global)),
        },
    };
    if code == manager_op::LOAD && native_library(&target) {
        return Err(err(
            "native",
            "Native plugins load when the server starts: restart it to load %s",
            vec![value(target)],
        ));
    }
    if global.plugin.plugins.plugin_manager().is_none() {
        return Err(CommandError::new(
            "%s",
            vec![ErrArg::Component(Box::new(no_manager()))],
        ));
    }
    source.send_system(&global.parts(), started(code, &target));
    if code == manager_op::DISABLE {
        global
            .plugin
            .plugins
            .manage(code, &target, &source.plugin_sender())
            .map_err(|e| err("unavailable", UNAVAILABLE, vec![Arg::String(e)]))?;
        return Ok(1);
    }
    // What loads jars from disk checks `plugins.openbukkit.pins` first, with the server's settings.
    let handle = frame
        .handle
        .get()
        .ok_or_else(|| err("not_running", "The server is not running", vec![]))?;
    let source = source.clone();
    handle.run_global(move |server: &mut Server| {
        let managed = server.hosted_jars_pinned().and_then(|()| {
            server
                .global()
                .plugin
                .plugins
                .manage(code, &target, &source.plugin_sender())
        });
        if let Err(e) = managed {
            source.send_failure(
                &source.global(),
                t("unavailable", UNAVAILABLE, vec![Arg::String(e)]),
            );
        }
    });
    Ok(1)
}

const UNAVAILABLE: &str = "The plugins cannot be managed now: %s";

/// Whether `file` names a native plugin library, which loads only at the start.
fn native_library(file: &str) -> bool {
    std::path::Path::new(file).extension().is_some_and(|e| {
        ["so", "dll", "dylib"]
            .iter()
            .any(|n| e.eq_ignore_ascii_case(n))
    })
}

/// Why nothing can load, enable or disable a plugin while the server runs: no installed
/// plugin hosts plugins.
fn no_manager() -> Component {
    t(
        "no_manager",
        "No installed plugin manages plugins while the server runs; Java plugins need the Open Bukkit Layer. Other plugins load when the server starts",
        vec![],
    )
}

/// The first answer of an operation the hosting plugin does in its next tick; it answers
/// with the result itself.
fn started(code: u32, target: &str) -> Component {
    let (key, fallback) = match code {
        manager_op::LOAD => ("loading", "Loading plugins/%s..."),
        manager_op::ENABLE => ("enabling", "Enabling %s..."),
        manager_op::DISABLE => ("disabling", "Disabling %s..."),
        _ => ("reloading_one", "Reloading %s..."),
    };
    style::text(t(key, fallback, vec![value(target)]))
}

/// `hybrid plugins load` without a file: the jars of the plugins folder to choose from,
/// each loads on click.
fn load_choices(source: &CommandSource, global: &Global) -> i32 {
    let files = files(global);
    for line in load_choices_lines(&files, global.plugin.plugins.plugin_manager().is_some()) {
        source.send_system(&global.parts(), line);
    }
    i32::try_from(files.len()).unwrap_or(i32::MAX)
}

fn load_choices_lines(files: &[String], managed: bool) -> Vec<Component> {
    if !managed {
        return vec![style::error(no_manager())];
    }
    if files.is_empty() {
        return vec![style::warning(t(
            "load.none",
            "There is no plugin jar in the plugins folder: put one there, then /hybrid plugins load <file>",
            vec![],
        ))];
    }
    let mut lines = vec![style::header(t(
        "load.choose",
        "Plugin jars: %s",
        vec![Arg::String(files.len().to_string())],
    ))];
    lines.extend(files.iter().map(|file| {
        style::item(style::run(
            style::name(file.clone()),
            &format!("/hybrid plugins load {file}"),
            Component::text(format!(
                "/hybrid plugins load {file}\nLoads and enables it (a loaded one says so)"
            )),
        ))
    }));
    lines
}

/// Plugins per page of the list.
const PER_PAGE: usize = 10;

/// `hybrid plugins [list [<page>]]`: a line per plugin, native ones first, then the hosted
/// ones by group, each with version and state.
fn list(source: &CommandSource, global: &Global, page: usize) -> i32 {
    let entries = global.plugin.plugins.list();
    for line in list_lines(
        &entries,
        global.plugin.plugins.plugin_manager().is_some(),
        page,
    ) {
        source.send_system(&global.parts(), line);
    }
    i32::try_from(entries.len()).unwrap_or(i32::MAX)
}

fn list_lines(entries: &[PluginEntry], managed: bool, page: usize) -> Vec<Component> {
    let mut sorted: Vec<&PluginEntry> = entries.iter().collect();
    sorted.sort_by_key(|e| (e.group.clone(), e.name.to_lowercase()));
    let (shown, page, pages) = style::page(&sorted, page, PER_PAGE);
    let mut lines = vec![style::header_page(
        t(
            "list",
            "Plugins: %s",
            vec![Arg::String(entries.len().to_string())],
        ),
        page,
        pages,
    )];
    if entries.is_empty() {
        lines.push(style::text(t(
            "list.none",
            "No plugins are installed",
            vec![],
        )));
    }
    for entry in shown {
        let state = if entry.enabled && !entry.reason.is_empty() {
            style::error(t("failing", "enabled, failing", vec![]))
        } else if entry.enabled {
            style::success(t("enabled", "enabled", vec![]))
        } else {
            style::error(t("disabled", "disabled", vec![]))
        };
        let mut hover = entry.name.clone();
        if !entry.description.is_empty() {
            hover.push('\n');
            hover.push_str(&entry.description);
        }
        if !entry.authors.is_empty() {
            hover.push_str("\nBy ");
            hover.push_str(&entry.authors.join(", "));
        }
        if !entry.reason.is_empty() {
            hover.push_str(if entry.enabled {
                "\nFailed: "
            } else {
                "\nDisabled: "
            });
            hover.push_str(&entry.reason);
        }
        lines.push(
            style::item(
                style::name(entry.name.clone())
                    .append(Component::text(" "))
                    .append(style::value(entry.version.clone()))
                    .append(style::separator())
                    .append(state)
                    .append(style::separator())
                    .append(style::colored(
                        entry.group.as_deref().unwrap_or("Hybrid"),
                        style::TEXT,
                    )),
            )
            .hover(HoverEvent::ShowText(Component::text(hover))),
        );
    }
    lines.extend(style::pager("/hybrid plugins list", page, pages));
    if managed {
        let button = |label: &str, command: &str, what: &str| {
            style::button(
                Component::text(label),
                Component::text(format!("{command}\n{what}")),
                ClickEvent::SuggestCommand(format!("{command} ")),
            )
        };
        lines.push(
            button(
                "Reload all",
                "/hybrid plugins reload",
                "Loads all Java plugins anew",
            )
            .append(Component::text(" "))
            .append(button(
                "Enable",
                "/hybrid plugins enable",
                "Enables a plugin",
            ))
            .append(Component::text(" "))
            .append(button(
                "Disable",
                "/hybrid plugins disable",
                "Disables a plugin",
            ))
            .append(Component::text(" "))
            .append(button(
                "Load",
                "/hybrid plugins load",
                "Loads a new jar from plugins/",
            )),
        );
    }
    lines
}

/// `hybrid plugins reload`: restarts the hosting plugin on the server thread; the summary
/// follows when it is enabled again.
fn reload_all(source: &CommandSource, frame: &crate::frame::Frame) -> Result<i32, CommandError> {
    let global = &*frame.global;
    if global.plugin.plugins.plugin_manager().is_none() {
        return Err(err(
            "none",
            "No installed plugin hosts plugins that can be reloaded",
            vec![],
        ));
    }
    let handle = frame
        .handle
        .get()
        .ok_or_else(|| err("not_running", "The server is not running", vec![]))?;
    let source = source.clone();
    handle.run_global(move |server: &mut Server| {
        source.send_system(
            &source.global(),
            style::text(t("reloading", "Reloading all Java plugins...", vec![])),
        );
        let to = source.clone();
        let reply: Reply = Box::new(move |global, lines| {
            for line in lines {
                to.send_system(&global.parts(), line);
            }
        });
        if let Err(e) = server.reload_hosted_plugins(reply, source.uuid().is_some()) {
            source.send_failure(
                &source.global(),
                t(
                    "reload_failed",
                    "Reloading the plugins failed: %s",
                    vec![Arg::String(e)],
                ),
            );
        }
    });
    Ok(1)
}

/// Up to this many running plugins, the reload summary names each with its version.
const SUMMARY_NAMES: usize = 10;

/// The summary of a finished reload: how many hosted plugins run, which do not, the time.
pub(crate) fn reload_summary(done: &RestartDone, entries: &[PluginEntry]) -> Vec<Component> {
    let seconds = format!("{:.1}", done.elapsed.as_secs_f64());
    if let Err(e) = &done.result {
        return vec![
            style::error(t(
                "reload_broken",
                "Reloading the Java plugins failed after %s s:",
                vec![value(seconds)],
            )),
            style::item(style::value(e.clone())),
            style::text(t(
                "reload_broken.hint",
                "They stay off until the next reload or restart",
                vec![],
            )),
        ];
    }
    let hosted: Vec<&PluginEntry> = entries.iter().filter(|e| e.group.is_some()).collect();
    let off: Vec<&str> = hosted
        .iter()
        .filter(|e| !e.enabled)
        .map(|e| e.name.as_str())
        .collect();
    let mut lines = vec![style::success(t(
        "reloaded",
        "Reloaded %s Java plugins in %s s",
        vec![
            value((hosted.len() - off.len()).to_string()),
            value(seconds),
        ],
    ))];
    let running: Vec<&&PluginEntry> = hosted.iter().filter(|e| e.enabled).collect();
    if running.len() <= SUMMARY_NAMES {
        lines.extend(running.iter().map(|e| {
            style::item(
                style::name(e.name.clone())
                    .append(Component::text(" "))
                    .append(style::value(e.version.clone())),
            )
        }));
    }
    if !off.is_empty() {
        lines.push(style::hover(
            style::error(t("reloaded_off", "Not running:", vec![])),
            Component::text("Disabled or failed; see the server log"),
        ));
        lines.extend(off.iter().map(|name| style::item(style::name(*name))));
    }
    lines
}

/// Jar files in the plugins folder, for the tab completion of `hybrid plugins load`.
pub(crate) fn files(global: &Global) -> Vec<String> {
    let Ok(dir) = hybrid_platform::fs::read_dir(global.plugin.plugins.dir()) else {
        return Vec::new();
    };
    let mut names: Vec<String> = dir
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| {
            std::path::Path::new(n)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("jar"))
        })
        .collect();
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn entry(name: &str, group: Option<&str>, enabled: bool) -> PluginEntry {
        PluginEntry {
            group: group.map(str::to_owned),
            name: name.into(),
            version: "1.0".into(),
            description: String::new(),
            authors: Vec::new(),
            website: String::new(),
            enabled,
            reason: String::new(),
        }
    }

    fn english(c: &Component) -> String {
        c.to_string_in(&|_| None)
    }

    #[test]
    fn reload_summary_counts_the_hosted_plugins_and_names_the_ones_off() {
        let entries = [
            entry("openbukkit-jvm", None, true),
            entry("LuckPerms", Some("Bukkit"), true),
            entry("Broken", Some("Paper"), false),
        ];
        let done = RestartDone {
            plugin: "openbukkit-jvm".into(),
            result: Ok(()),
            elapsed: Duration::from_millis(2340),
        };
        let lines: Vec<String> = reload_summary(&done, &entries)
            .iter()
            .map(english)
            .collect();
        assert_eq!(
            lines,
            [
                "Reloaded 1 Java plugins in 2.3 s",
                " • LuckPerms 1.0",
                "Not running:",
                " • Broken",
            ]
        );
    }

    #[test]
    fn load_answers_with_the_jars_or_why_nothing_loads() {
        let lines = |files: &[&str], managed: bool| -> Vec<String> {
            let files: Vec<String> = files.iter().map(|f| (*f).to_owned()).collect();
            load_choices_lines(&files, managed)
                .iter()
                .map(english)
                .collect()
        };
        assert_eq!(
            lines(&["Chunky-1.5.66.jar"], true),
            ["--- Plugin jars: 1 ---", " • Chunky-1.5.66.jar"]
        );
        let json = load_choices_lines(&["Chunky.jar".to_owned()], true)
            .get(1)
            .map(Component::to_json_string)
            .unwrap_or_default();
        assert!(
            json.contains(r#""command":"/hybrid plugins load Chunky.jar""#),
            "{json}"
        );
        assert_eq!(
            lines(&[], true),
            [
                "There is no plugin jar in the plugins folder: put one there, then /hybrid plugins load <file>"
            ]
        );
        assert_eq!(
            lines(&["Chunky.jar"], false),
            [
                "No installed plugin manages plugins while the server runs; Java plugins need the Open Bukkit Layer. Other plugins load when the server starts"
            ]
        );
        assert_eq!(
            english(&started(manager_op::LOAD, "Chunky.jar")),
            "Loading plugins/Chunky.jar..."
        );
        assert_eq!(
            english(&started(manager_op::DISABLE, "Chunky")),
            "Disabling Chunky..."
        );
        assert!(native_library("hello.DLL") && native_library("libhello.so"));
        assert!(!native_library("Chunky.jar"));
    }
}
