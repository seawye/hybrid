//! Scheduled tasks (`[schedule]`, `/hybrid schedule`, #716): restarts with a countdown,
//! backups, announcements and console commands at fixed local times. Checked once a second on
//! the server (also while it is paused); with no task scheduled a tick costs one test.
//!
//! What a task last handled survives restarts in `cache/schedule.json`: at the start a backup
//! (or a task with `catch-up = true`) whose run was missed while the server was off or asleep
//! runs once; a missed restart never does. A sleeping server wakes for a task with
//! `wake = true`.

pub(crate) mod clock;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use hybrid_config::schedule::{Action, Schedule, Task};
use hybrid_protocol::text::Component;
use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::{lock, restart};
use crate::server::Server;

/// The file of what the tasks last handled, in the server folder.
const STATE_FILE: &str = "cache/schedule.json";
/// Seconds a run may come late (a long tick, a busy machine) and still run; later it counts
/// as missed (the machine was suspended).
const GRACE: i64 = 60;
/// Seconds a run missed while asleep may lie back and still run after a wake for it.
const WAKE_GRACE: i64 = 600;

/// The scheduler's state, shared by the server and the commands.
#[derive(Debug, Default)]
pub(crate) struct Scheduler {
    /// The Unix second of the last check: one check per second.
    last_check: AtomicI64,
    inner: Mutex<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    /// The schedule the entries were built from.
    built: Option<Arc<Schedule>>,
    tz: Option<TimeZone>,
    entries: Vec<Entry>,
    /// What each task last handled (Unix seconds), as in [`STATE_FILE`].
    done: BTreeMap<String, i64>,
    /// [`STATE_FILE`] was read.
    loaded: bool,
    /// Missed runs to catch up on (found at the start).
    catch_up: Vec<String>,
}

#[derive(Debug)]
struct Entry {
    name: String,
    when_text: String,
    next: Option<Timestamp>,
    /// The next run is skipped.
    skip: bool,
}

/// A task to run now.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Due {
    /// The task's name.
    pub(crate) name: String,
    /// For a restart: seconds until it, so the countdown ends on time.
    pub(crate) restart_in: Option<u64>,
}

/// A task in the list of `/hybrid schedule`.
#[derive(Debug)]
pub(crate) struct View {
    pub(crate) name: String,
    pub(crate) next: Option<Timestamp>,
    pub(crate) skip: bool,
}

impl Scheduler {
    /// The task names, for the suggestions.
    pub(crate) fn names(&self) -> Vec<String> {
        lock(&self.inner)
            .entries
            .iter()
            .map(|e| e.name.clone())
            .collect()
    }

    /// The tasks with their next run, and the time zone.
    pub(crate) fn view(&self, schedule: &Arc<Schedule>, dir: &Path) -> (Vec<View>, TimeZone) {
        let mut inner = lock(&self.inner);
        inner.sync(schedule, Timestamp::now(), dir);
        let views = inner
            .entries
            .iter()
            .map(|e| View {
                name: e.name.clone(),
                next: e.next,
                skip: e.skip,
            })
            .collect();
        (views, inner.tz.clone().unwrap_or_else(TimeZone::system))
    }

    /// Skips the next run of `name`, or no longer; the new state, `None` for an unknown task.
    pub(crate) fn toggle_skip(
        &self,
        schedule: &Arc<Schedule>,
        dir: &Path,
        name: &str,
    ) -> Option<bool> {
        let mut inner = lock(&self.inner);
        inner.sync(schedule, Timestamp::now(), dir);
        let entry = inner.entries.iter_mut().find(|e| e.name == name)?;
        entry.skip = !entry.skip;
        Some(entry.skip)
    }

    /// The earliest run of a task with `wake = true`: when a sleeping server wakes.
    pub(crate) fn wake_at(&self, schedule: &Arc<Schedule>, dir: &Path) -> Option<i64> {
        let mut inner = lock(&self.inner);
        inner.sync(schedule, Timestamp::now(), dir);
        inner
            .entries
            .iter()
            .filter(|e| {
                schedule.task(&e.name).is_some_and(|t| {
                    t.wake && !t.paused && !matches!(t.action, Action::Restart { .. })
                })
            })
            .filter_map(|e| e.next)
            .map(Timestamp::as_second)
            .min()
    }

    /// The tasks due at `now`; moves their next runs on and records them.
    pub(crate) fn due(&self, schedule: &Arc<Schedule>, now: Timestamp, dir: &Path) -> Vec<Due> {
        let mut inner = lock(&self.inner);
        inner.sync(schedule, now, dir);
        let mut due: Vec<Due> = std::mem::take(&mut inner.catch_up)
            .into_iter()
            .map(|name| Due {
                name,
                restart_in: None,
            })
            .collect();
        let changed = inner.advance(schedule, now, &mut due);
        if changed || !due.is_empty() {
            save(dir, &inner.done);
        }
        due
    }
}

impl Inner {
    /// Reads the state file once and rebuilds the entries after a change of the schedule.
    fn sync(&mut self, schedule: &Arc<Schedule>, now: Timestamp, dir: &Path) {
        if self
            .built
            .as_ref()
            .is_some_and(|built| Arc::ptr_eq(built, schedule))
        {
            return;
        }
        let first = !self.loaded;
        if first {
            self.done = load(dir);
            self.loaded = true;
        }
        let (tz, warning) = clock::zone(&schedule.timezone);
        if let Some(warning) = warning {
            log::warn!("{warning}");
        }
        let mut old = std::mem::take(&mut self.entries);
        let mut added = false;
        for task in &schedule.tasks {
            if let Some(i) = old
                .iter()
                .position(|e| e.name == task.name && e.when_text == task.when_text)
            {
                let mut entry = old.swap_remove(i);
                entry.next = clock::next_after(&task.when, &tz, now);
                self.entries.push(entry);
                continue;
            }
            if first
                && let Some(&done) = self.done.get(&task.name)
                && let Some(missed) = Timestamp::from_second(done)
                    .ok()
                    .and_then(|done| clock::next_after(&task.when, &tz, done))
                    .filter(|&missed| missed <= now)
            {
                let late = now.as_second() - missed.as_second();
                if task.catch_up || (task.wake && late <= WAKE_GRACE) {
                    if !task.paused {
                        log::info!(
                            "Scheduled task {} missed its run at {}: running it now",
                            task.name,
                            clock::full_text(missed, &tz)
                        );
                        self.catch_up.push(task.name.clone());
                    }
                } else {
                    log::info!(
                        "Scheduled task {} missed its run at {} while the server was off",
                        task.name,
                        clock::full_text(missed, &tz)
                    );
                }
            }
            self.done.insert(task.name.clone(), now.as_second());
            added = true;
            self.entries.push(Entry {
                name: task.name.clone(),
                when_text: task.when_text.clone(),
                next: clock::next_after(&task.when, &tz, now),
                skip: false,
            });
        }
        self.done.retain(|name, _| schedule.task(name).is_some());
        self.tz = Some(tz);
        self.built = Some(Arc::clone(schedule));
        if added {
            save(dir, &self.done);
        }
    }

    /// Moves the runs that came on; the due ones go to `due`. Whether anything changed.
    fn advance(&mut self, schedule: &Schedule, now: Timestamp, due: &mut Vec<Due>) -> bool {
        let Some(tz) = self.tz.clone() else {
            return false;
        };
        let mut changed = false;
        for entry in &mut self.entries {
            let (Some(task), Some(next)) = (schedule.task(&entry.name), entry.next) else {
                continue;
            };
            let lead = match task.action {
                Action::Restart { .. } => {
                    i64::from(schedule.countdown_of(task).first().copied().unwrap_or(0))
                }
                _ => 0,
            };
            if next.as_second() - lead > now.as_second() {
                continue;
            }
            changed = true;
            let late = now.as_second() - next.as_second();
            self.done.insert(entry.name.clone(), now.as_second());
            entry.next = clock::next_after(&task.when, &tz, next.max(now));
            if task.paused {
                continue;
            }
            if std::mem::take(&mut entry.skip) {
                log::info!("Skipped the scheduled task {} once", entry.name);
            } else if late > GRACE && !task.catch_up {
                log::info!(
                    "Scheduled task {} missed its run at {} (the server did not run)",
                    entry.name,
                    clock::full_text(next, &tz)
                );
            } else {
                due.push(Due {
                    name: entry.name.clone(),
                    restart_in: matches!(task.action, Action::Restart { .. })
                        .then(|| u64::try_from(-late).unwrap_or(0)),
                });
            }
        }
        changed
    }
}

fn state_path(dir: &Path) -> PathBuf {
    dir.join(STATE_FILE)
}

fn load(dir: &Path) -> BTreeMap<String, i64> {
    let path = state_path(dir);
    let Ok(text) = hybrid_platform::fs::read_to_string(&path) else {
        return BTreeMap::new();
    };
    match serde_json::from_str::<serde_json::Value>(&text) {
        Ok(value) => value
            .get("done")
            .and_then(serde_json::Value::as_object)
            .map(|done| {
                done.iter()
                    .filter_map(|(name, at)| Some((name.clone(), at.as_i64()?)))
                    .collect()
            })
            .unwrap_or_default(),
        Err(e) => {
            log::warn!("Ignoring the unreadable {}: {e}", path.display());
            BTreeMap::new()
        }
    }
}

fn save(dir: &Path, done: &BTreeMap<String, i64>) {
    let path = state_path(dir);
    let text = serde_json::json!({ "done": done }).to_string();
    let written = path
        .parent()
        .map_or(Ok(()), hybrid_platform::fs::create_dir_all)
        .and_then(|()| hybrid_platform::fs::write(&path, text));
    if let Err(e) = written {
        log::warn!("Cannot write {}: {e}", path.display());
    }
}

/// Runs once per tick on the server, also while it is paused: the due tasks, once a second.
pub(crate) fn tick(server: &mut Server) {
    if server.config().schedule.tasks.is_empty() {
        return;
    }
    let now = Timestamp::now();
    let scheduler = &server.frame().operator.schedule;
    if scheduler
        .last_check
        .swap(now.as_second(), Ordering::Relaxed)
        == now.as_second()
    {
        return;
    }
    let schedule = Arc::clone(&server.config().schedule);
    let dir = server.frame().operator.dir().to_owned();
    for due in scheduler.due(&schedule, now, &dir) {
        if let Some(task) = schedule.task(&due.name) {
            // `run` logs why a task did not run.
            let _ = run(server, &schedule, task, due.restart_in);
        }
    }
}

/// Runs `task` now (a restart: its countdown, ending in `restart_in` seconds or after the
/// longest step). `Err` says why it did not run.
pub(crate) fn run(
    server: &mut Server,
    schedule: &Schedule,
    task: &Task,
    restart_in: Option<u64>,
) -> Result<(), String> {
    let frame = std::sync::Arc::clone(server.frame());
    let result = match &task.action {
        Action::Restart { reason } => {
            let global = server.global();
            if frame.operator.restart.plan().is_some() {
                Err("a restart is scheduled already".to_owned())
            } else {
                let steps = schedule.countdown_of(task);
                let seconds =
                    restart_in.unwrap_or_else(|| u64::from(steps.first().copied().unwrap_or(0)));
                let reason = if reason.is_empty() {
                    global.edge.console_text(
                        &Component::translatable_args("hybrid.restart.scheduled", vec![])
                            .fallback("Scheduled restart"),
                    )
                } else {
                    reason.clone()
                };
                if restart::schedule_with(
                    global,
                    server.frame(),
                    seconds,
                    &reason,
                    Some(steps.into()),
                    Some(task.name.clone()),
                ) {
                    Ok(())
                } else {
                    Err("a plugin cancelled the restart".to_owned())
                }
            }
        }
        Action::Backup => {
            if server.start_backup(None) {
                Ok(())
            } else {
                Err("a backup runs already, or a plugin cancelled it".to_owned())
            }
        }
        Action::Announce { text, action_bar } => {
            let line = announcement(text);
            let global = server.global();
            log::info!("[Announcement] {}", global.edge.console_text(&line));
            global
                .roster
                .players
                .broadcast_system(line, *action_bar, None);
            Ok(())
        }
        Action::Command { command } => {
            server.run_console_command(command);
            Ok(())
        }
    };
    match &result {
        Ok(()) => log::info!(
            "Ran the scheduled task {} ({})",
            task.name,
            task.action.kind()
        ),
        Err(e) => log::warn!("Scheduled task {} did not run: {e}", task.name),
    }
    result
}

/// Cancels the restart countdown `name` started; whether one ran.
pub(crate) fn cancel_countdown(server: &Server, name: &str) -> bool {
    let frame = std::sync::Arc::clone(server.frame());
    let global = server.global();
    let ours = frame
        .operator
        .restart
        .plan()
        .is_some_and(|plan| plan.task.as_deref() == Some(name));
    ours && restart::cancel(global, server.frame()).is_some()
}

/// The text of an announcement: a JSON text component (`{...}`, `[...]`, `"..."`), else text
/// with `&` colour and format codes (`&6`, `&l`, `&r`; `&&` is a `&`).
pub(crate) fn announcement(text: &str) -> Component {
    let trimmed = text.trim_start();
    if trimmed.starts_with(['{', '[', '"'])
        && let Ok(json) = serde_json::from_str::<serde_json::Value>(trimmed)
    {
        return Component::from_json(&json);
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek().copied()) {
            ('&', Some('&')) => {
                out.push('&');
                chars.next();
            }
            ('&', Some(code)) if code.is_ascii_hexdigit() || "klmnorKLMNOR".contains(code) => {
                out.push('§');
                out.push(code.to_ascii_lowercase());
                chars.next();
            }
            _ => out.push(c),
        }
    }
    Component::text(out)
}

#[cfg(test)]
mod tests;
