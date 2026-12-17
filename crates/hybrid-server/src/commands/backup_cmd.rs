//! `hybrid backup ...`: backups on request, their status and list, restores (scheduled for
//! the next start, never into the running world) and exports of incremental backups as zip
//! archives. What reads the backup folder runs on its own thread.

use std::path::{Path, PathBuf};

use hybrid_command::Parsed;
use hybrid_command::error::CommandError;
use hybrid_command_exec::syntax::{CommandId, HybridOp};
use hybrid_protocol::text::style;
use hybrid_protocol::text::{ClickEvent, Component, HoverEvent};
use hybrid_storage::backup::{self as storage, BackupEntry, Format};

use super::admin_cmd::{
    PER_PAGE, age_text, file, on_server, page, readable_duration, reply, took_text,
};
use super::hybrid_cmd::{arg, name, plain, t, value};
use super::source::CommandSource;
use crate::server::Server;

const CMD: &str = "/hybrid backup";

/// Runs a `backup` subcommand.
pub(super) fn run(
    op: HybridOp,
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    match op {
        HybridOp::BackupNow => backup_now(parsed, source, frame),
        HybridOp::BackupList => {
            let page = page(parsed);
            on_server(frame, source, move |server, source| {
                let (dir, level, _) = location(server);
                in_background(source, "Backup list", move |source| {
                    backup_list(source, &dir, &level, page);
                });
            })
        }
        HybridOp::BackupRestore | HybridOp::BackupRestoreConfirm => {
            let wanted = parsed.args.string("backup").cloned();
            let confirm = op == HybridOp::BackupRestoreConfirm;
            on_server(frame, source, move |server, source| match wanted {
                Some(wanted) => restore(server, source, wanted, confirm),
                None => restore_status(server, source),
            })
        }
        HybridOp::BackupRestoreCancel => on_server(frame, source, |server, source| {
            let line = match storage::cancel_pending(server.frame().operator.dir()) {
                Ok(true) => {
                    log::info!("{} cancelled the scheduled restore", source.text_name());
                    style::success(t(
                        "backup.restore.cancelled",
                        "The scheduled restore is cancelled",
                        vec![],
                    ))
                }
                Ok(false) => {
                    style::text(t("backup.restore.none", "No restore is scheduled", vec![]))
                }
                Err(e) => style::error(Component::text(e.to_string())),
            };
            reply(source, line);
        }),
        HybridOp::BackupExport => {
            let wanted = parsed.args.string("backup").cloned().unwrap_or_default();
            on_server(frame, source, move |server, source| {
                let (dir, level, _) = location(server);
                let level_compression = server.config().server.backup.compression_level;
                in_background(source, "Backup export", move |source| {
                    export(source, &dir, &level, &wanted, level_compression);
                });
            })
        }
        _ => backup_status(source, frame),
    }
}

/// The backup folder, the level name and the server folder.
fn location(server: &Server) -> (PathBuf, String, PathBuf) {
    let base = server.frame().operator.dir().to_owned();
    let dir = base.join(&server.config().server.backup.directory);
    let level = server.config().properties.level_name.clone();
    server
        .frame()
        .operator
        .backups
        .set_location(dir.clone(), level.clone());
    (dir, level, base)
}

/// Runs `task` on a thread of its own: reading the backup folder may take a moment.
fn in_background(
    source: &CommandSource,
    thread: &str,
    task: impl FnOnce(&CommandSource) + Send + 'static,
) {
    let to = source.clone();
    let spawned = hybrid_platform::thread::named(thread.to_owned()).spawn(move || task(&to));
    if let Err(e) = spawned {
        log::error!("Cannot start the thread {thread}: {e}");
        reply(
            source,
            style::error(t(
                "backup.thread",
                "Could not start the work in the background: %s",
                vec![value(e.to_string())],
            )),
        );
    }
}

/// The names `<backup>` takes, for the suggestions: `latest`, the time stamps and the labels.
pub(crate) fn names(frame: &std::sync::Arc<crate::frame::Frame>) -> Vec<String> {
    let Some((dir, level)) = frame.operator.backups.location() else {
        return Vec::new();
    };
    let Ok(entries) = hybrid_platform::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names = vec!["latest".to_owned()];
    for entry in entries.flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        if let Some((stamp, label)) = storage::archive_parts(&file, &level) {
            names.push(stamp.to_owned());
            names.extend(label.map(str::to_owned));
        }
    }
    names.sort();
    names.dedup();
    names
}

/// A backup by stamp and label: its file path on hover, a click copies it.
fn entry_name(entry: &BackupEntry) -> Component {
    let path = entry.path.display().to_string();
    let mut line = style::name(entry.stamp.clone());
    if let Some(label) = &entry.label {
        line = line.append(Component::text(" ")).append(style::hover(
            style::value(format!("[{label}]")),
            Component::text("Named: kept, not deleted by backup.keep"),
        ));
    }
    line.hover(HoverEvent::ShowText(Component::text(format!(
        "{path}\nClick to copy the path"
    ))))
    .click(ClickEvent::CopyToClipboard(path))
}

/// The answer when `wanted` names no backup.
fn not_found(source: &CommandSource, wanted: &str) {
    reply(
        source,
        style::error(t(
            "backup.missing",
            "No backup %s; see the list",
            vec![name(wanted)],
        ))
        .append(Component::text(" "))
        .append(list_button()),
    );
}

fn list_button() -> Component {
    style::button(
        Component::text("List"),
        Component::text(format!("{CMD} list")),
        ClickEvent::RunCommand(format!("{CMD} list")),
    )
}

/// `hybrid backup [now] [<name>]`: a backup at once; a named one is kept out of the
/// `backup.keep` rotation.
fn backup_now(
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    let label = parsed
        .args
        .string("name")
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty());
    if let Some(label) = &label
        && !storage::valid_label(label)
    {
        let rule = t(
            "backup.name",
            "A backup name has 1 to %s letters, digits, - and _",
            vec![plain(storage::MAX_LABEL.to_string())],
        );
        return Err(CommandError::new(
            "%s",
            vec![hybrid_command::Arg::Component(Box::new(rule))],
        ));
    }
    on_server(frame, source, move |server, source| {
        if label.is_some() && server.backup_running() {
            let line = t(
                "backup.busy",
                "A backup is running; start the named one when it is written",
                vec![],
            );
            reply(source, style::error(line));
            return;
        }
        let line = if server.backup_running() {
            style::text(t(
                "backup.running",
                "A backup is running; you are told when it is written",
                vec![],
            ))
        } else if server.start_backup(label) {
            style::success(t(
                "backup.started",
                "Backup started; you are told when it is written",
                vec![],
            ))
        } else {
            let line = t("backup.prevented", "A plugin prevented the backup", vec![]);
            reply(source, style::error(line));
            return;
        };
        // Only now: a prevented backup would otherwise answer with the next one's result. The
        // backup ends after a save that needs ticks, so it cannot end before this.
        let waiter = source.clone();
        server
            .frame()
            .operator
            .backups
            .wait(Box::new(move |result| backup_result(&waiter, result)));
        reply(source, line);
    })
}

/// `hybrid backup status`.
fn backup_status(
    source: &CommandSource,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    on_server(frame, source, |server, source| {
        let backups = &server.frame().operator.backups;
        let (running, last) = backups.status();
        let rules = &server.config().server.backup;
        reply(source, style::header(t("backup", "Backups", vec![])));
        if let Some(since) = running {
            reply(
                source,
                style::field(
                    t("backup.since", "Running since", vec![]),
                    style::value(age_text(since)),
                ),
            );
        }
        if let Some(last) = last {
            let text = match &last.archive {
                Ok(path) => file(path).append(style::text(Component::text(format!(
                    " ({}, {})",
                    age_text(last.at),
                    took_text(last.took)
                )))),
                Err(e) => style::hover(
                    style::error(Component::text("failed")),
                    Component::text(e.clone()),
                )
                .append(style::text(Component::text(format!(
                    " ({})",
                    age_text(last.at)
                )))),
            };
            reply(source, style::field(t("backup.last", "Last", vec![]), text));
        }
        let auto = match (rules.interval.get(), server.next_backup_in()) {
            (Some(minutes), Some(next)) => style::value(format!(
                "every {}, next in {}",
                readable_duration(u64::from(minutes) * 60),
                readable_duration(next.as_secs())
            )),
            _ => style::hover(
                style::warning(Component::text("off")),
                Component::text("backup.interval in hybrid.toml"),
            ),
        };
        reply(
            source,
            style::field(t("backup.auto", "Automatic", vec![]), auto),
        );
        let format = match rules.format {
            hybrid_config::BackupFormat::Incremental => style::hover(
                style::value("incremental"),
                Component::text("Unchanged files are stored once for all backups"),
            ),
            hybrid_config::BackupFormat::Zip => style::value("zip"),
        };
        reply(
            source,
            style::field(t("backup.format", "Format", vec![]), format),
        );
        reply(source, remote_field(server));
        if let Some(pending) = storage::pending(server.frame().operator.dir()) {
            reply(source, pending_line(&pending));
        }
        reply(
            source,
            style::button(
                Component::text("Back up now"),
                Component::text(format!("{CMD} [<name>]")),
                ClickEvent::SuggestCommand(format!("{CMD} ")),
            )
            .append(Component::text(" "))
            .append(list_button()),
        );
    })
}

/// The `Remote` line of the status: off, uploading, or the last upload.
fn remote_field(server: &Server) -> Component {
    let label = t("backup.remote", "Remote", vec![]);
    let Some(remote) = crate::server::backup::remote(server.config()) else {
        return style::field(
            label,
            style::hover(
                style::text(Component::text("off")),
                Component::text("backup.remote.endpoint in hybrid.toml"),
            ),
        );
    };
    let target = format!("{}/{}/{}", remote.endpoint, remote.bucket, remote.prefix);
    let (uploading, last) = server.frame().operator.backups.upload_status();
    let state = match (uploading, last) {
        (Some(since), _) => style::value(format!("uploading since {}", age_text(since))),
        (None, Some((at, Ok(done)))) => {
            style::success(Component::text(format!("{done}, {}", age_text(at))))
        }
        (None, Some((at, Err(e)))) => style::hover(
            style::error(Component::text(format!("failed {}", age_text(at)))),
            Component::text(e),
        ),
        (None, None) => style::text(Component::text("after the next backup")),
    };
    let check = remote.check().err();
    let state = match check {
        Some(problem) => style::hover(
            style::warning(Component::text("incomplete")),
            Component::text(problem),
        ),
        None => state,
    };
    style::field(
        label,
        style::hover(style::name(remote.bucket.clone()), Component::text(target))
            .append(style::separator())
            .append(state),
    )
}

/// The line of a scheduled restore, with a button to cancel it.
fn pending_line(backup: &str) -> Component {
    style::warning(t(
        "backup.restore.pending",
        "Restores %s at the next start",
        vec![name(backup)],
    ))
    .append(Component::text(" "))
    .append(style::button(
        Component::text("Cancel"),
        Component::text(format!("{CMD} restore cancel")),
        ClickEvent::RunCommand(format!("{CMD} restore cancel")),
    ))
}

fn backup_result(source: &CommandSource, result: &crate::operator::BackupResult) {
    let line = match &result.archive {
        Ok(path) => style::success(t(
            "backup.done",
            "Backup written: %s (%s)",
            vec![arg(file(path)), plain(took_text(result.took))],
        )),
        Err(e) => style::error(t(
            "backup.failed",
            "The backup failed: %s",
            vec![plain(e.clone())],
        )),
    };
    reply(source, line);
}

/// The backups of `level` in `dir`, newest first, the page `page`.
fn backup_list(source: &CommandSource, dir: &Path, level: &str, page: usize) {
    let backups = storage::list(dir, level);
    let total = storage::folder_size(dir);
    let (entries, page, pages) = style::page(&backups, page, PER_PAGE);
    reply(
        source,
        style::hover(
            style::header_page(
                t(
                    "backup.list",
                    "Backups: %s, %s stored",
                    vec![
                        plain(backups.len().to_string()),
                        plain(crate::diagnostics::bytes(total)),
                    ],
                ),
                page,
                pages,
            ),
            Component::text(dir.display().to_string()),
        ),
    );
    if backups.is_empty() {
        reply(
            source,
            style::text(t("backup.none", "No backups yet", vec![])),
        );
    }
    for entry in entries {
        let age = entry.modified.map(age_text).unwrap_or_default();
        // An incremental backup shows the size of the world it holds; the hover tells what it
        // added to the folder.
        let size = match entry.format {
            Format::Zip => style::hover(
                style::value(crate::diagnostics::bytes(entry.size)),
                Component::text("Zip archive"),
            ),
            Format::Incremental => style::hover(
                style::value(crate::diagnostics::bytes(entry.size)),
                Component::text(format!(
                    "World size; {} stored new with this backup",
                    crate::diagnostics::bytes(entry.added)
                )),
            ),
        };
        let id = entry.label.clone().unwrap_or_else(|| entry.stamp.clone());
        let restore = format!("{CMD} restore {}", entry.stamp);
        reply(
            source,
            style::item(
                entry_name(entry)
                    .append(style::separator())
                    .append(size)
                    .append(style::separator())
                    .append(style::colored(age, style::TEXT))
                    .append(Component::text(" "))
                    .append(style::button(
                        Component::text("Restore"),
                        Component::text(format!("Restore {id} at the next start")),
                        ClickEvent::SuggestCommand(restore),
                    )),
            ),
        );
    }
    if let Some(pager) = style::pager(&format!("{CMD} list"), page, pages) {
        reply(source, pager);
    }
}

/// `hybrid backup restore`: the scheduled restore, or how to schedule one.
fn restore_status(server: &Server, source: &CommandSource) {
    match storage::pending(server.frame().operator.dir()) {
        Some(pending) => reply(source, pending_line(&pending)),
        None => reply(
            source,
            style::usage(&format!("{CMD} restore"), "<backup>")
                .append(Component::text(" "))
                .append(list_button()),
        ),
    }
}

/// `hybrid backup restore <backup> [confirm]`: shows what the restore does, or schedules it
/// for the next start once confirmed.
fn restore(server: &Server, source: &CommandSource, wanted: String, confirm: bool) {
    let (dir, level, base) = location(server);
    in_background(source, "Backup restore", move |source| {
        let Some(entry) = storage::resolve(&dir, &level, &wanted) else {
            not_found(source, &wanted);
            return;
        };
        let file_name = entry
            .path
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        let folders = match storage::folders(&entry.path) {
            Ok(folders) => folders,
            Err(e) => {
                reply(
                    source,
                    style::error(t(
                        "backup.unreadable",
                        "The backup cannot be read: %s",
                        vec![plain(e.to_string())],
                    )),
                );
                return;
            }
        };
        let folders = folders
            .iter()
            .map(|f| f.display().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        if !confirm {
            reply(
                source,
                style::header(t(
                    "backup.restore",
                    "Restore %s?",
                    vec![name(entry.display())],
                )),
            );
            reply(
                source,
                style::field(
                    t("backup.restore.replaces", "Replaces", vec![]),
                    style::value(folders),
                ),
            );
            reply(
                source,
                style::text(t(
                    "backup.restore.how",
                    "At the next start, before the worlds load. The worlds are kept as backup \
                     \"%s\" first; nothing changes while the server runs.",
                    vec![plain(storage::BEFORE_RESTORE)],
                )),
            );
            let confirm = format!("{CMD} restore {file_name} confirm");
            reply(
                source,
                style::button(
                    Component::text("Confirm"),
                    Component::text("Restore at the next start"),
                    ClickEvent::RunCommand(confirm),
                ),
            );
            return;
        }
        if let Err(e) = storage::schedule(&base, &file_name) {
            reply(source, style::error(Component::text(e.to_string())));
            return;
        }
        log::info!(
            "{} scheduled the restore of the backup {file_name} for the next start",
            source.text_name()
        );
        reply(
            source,
            style::success(t(
                "backup.restore.scheduled",
                "%s is restored at the next start (%s)",
                vec![name(entry.display()), value(folders)],
            ))
            .append(Component::text(" "))
            .append(style::button(
                Component::text("Restart"),
                Component::text("/hybrid restart [<seconds>]"),
                ClickEvent::SuggestCommand("/hybrid restart 60".to_owned()),
            ))
            .append(Component::text(" "))
            .append(style::button(
                Component::text("Cancel"),
                Component::text(format!("{CMD} restore cancel")),
                ClickEvent::RunCommand(format!("{CMD} restore cancel")),
            )),
        );
    });
}

/// `hybrid backup export <backup>`: writes an incremental backup as one zip archive into
/// `<backup folder>/exports/`.
fn export(source: &CommandSource, dir: &Path, level: &str, wanted: &str, compression: u8) {
    let Some(entry) = storage::resolve(dir, level, wanted) else {
        not_found(source, wanted);
        return;
    };
    if entry.format == Format::Zip {
        reply(
            source,
            style::text(t(
                "backup.export.zip",
                "%s is a zip archive already: %s",
                vec![name(entry.display()), arg(file(&entry.path))],
            )),
        );
        return;
    }
    let stem = entry
        .path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let out = dir.join("exports").join(format!("{stem}.zip"));
    reply(
        source,
        style::text(t(
            "backup.export.started",
            "Exporting %s; you are told when the archive is written",
            vec![name(entry.display())],
        )),
    );
    let started = hybrid_platform::time::now();
    let line = match storage::export(&entry.path, &out, compression) {
        Ok(len) => style::success(t(
            "backup.export.done",
            "Exported: %s (%s, %s)",
            vec![
                arg(file(&out)),
                plain(crate::diagnostics::bytes(len)),
                plain(took_text(started.elapsed())),
            ],
        )),
        Err(e) => {
            log::error!("Export of the backup {} failed: {e}", entry.path.display());
            style::error(t(
                "backup.export.failed",
                "The export failed: %s",
                vec![plain(e.to_string())],
            ))
        }
    };
    reply(source, line);
}
