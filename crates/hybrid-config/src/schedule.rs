//! Scheduled tasks (`[schedule]`, `/hybrid schedule`): restarts, backups, announcements and
//! console commands at fixed local times, without cron or plugins.
//!
//! ```toml
//! [schedule]
//! timezone = "Europe/Berlin"   # empty: the system's time zone
//! countdown = ["10m", "5m", "1m", "30s", "10s", "5s", "4s", "3s", "2s", "1s"]
//!
//! [schedule.tasks.nightly-restart]
//! type = "restart"
//! when = "daily 04:00"
//! ```
//!
//! A task's `when` ([`When`]) is read here; when it runs next is the server's business (it
//! needs the time zone).

/// Default seconds left at which a scheduled restart's countdown speaks.
pub const DEFAULT_COUNTDOWN: [u32; 14] = [600, 300, 60, 30, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1];

/// Longest task name.
pub const MAX_NAME: usize = 32;

/// The `[schedule]` section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schedule {
    /// `timezone`: an IANA name (`Europe/Berlin`); empty for the system's time zone.
    pub timezone: String,
    /// `countdown`: seconds left at which a scheduled restart speaks, largest first; the
    /// countdown starts at the largest.
    pub countdown: Vec<u32>,
    /// The tasks of `[schedule.tasks.<name>]`, by name.
    pub tasks: Vec<Task>,
}

impl Default for Schedule {
    fn default() -> Self {
        Schedule {
            timezone: String::new(),
            countdown: DEFAULT_COUNTDOWN.to_vec(),
            tasks: Vec::new(),
        }
    }
}

/// What a task does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// `type = "restart"`: `/hybrid restart` with a countdown; `text` is its reason.
    Restart {
        /// The reason shown in the countdown (empty: "Scheduled restart").
        reason: String,
    },
    /// `type = "backup"`: `/hybrid backup`.
    Backup,
    /// `type = "announce"`: `text` (`&` colour codes or a JSON text component) to every player.
    Announce {
        /// The text.
        text: String,
        /// `action-bar = true`: above the hotbar instead of the chat.
        action_bar: bool,
    },
    /// `type = "command"`: `command` as the console.
    Command {
        /// The command line, without `/`.
        command: String,
    },
}

impl Action {
    /// The `type` of the action.
    pub fn kind(&self) -> &'static str {
        match self {
            Action::Restart { .. } => "restart",
            Action::Backup => "backup",
            Action::Announce { .. } => "announce",
            Action::Command { .. } => "command",
        }
    }
}

/// A scheduled task of `[schedule.tasks.<name>]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    /// The name (`[A-Za-z0-9_-]`).
    pub name: String,
    /// What it does.
    pub action: Action,
    /// `when`, as written.
    pub when_text: String,
    /// `when`, read.
    pub when: When,
    /// `paused = true`: it does not run until resumed.
    pub paused: bool,
    /// `wake = true`: wakes a sleeping server (`performance.sleep`) to run.
    pub wake: bool,
    /// `catch-up`: a run missed while the server was off or asleep runs once after the start.
    /// Default true for backups; never for restarts.
    pub catch_up: bool,
    /// `countdown` of a restart: its own steps instead of `schedule.countdown`.
    pub countdown: Option<Vec<u32>>,
}

/// Whether `name` is a valid task name.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl Schedule {
    /// Reads the `[schedule]` section.
    pub fn from_toml(value: Option<toml::Value>) -> Result<Schedule, String> {
        let mut schedule = Schedule::default();
        let table = match value {
            None => return Ok(schedule),
            Some(toml::Value::Table(table)) => table,
            Some(other) => return Err(format!("schedule: expected a table, found {other}")),
        };
        for (key, value) in table {
            match key.as_str() {
                "timezone" => {
                    string(&value, "schedule.timezone")?
                        .trim()
                        .clone_into(&mut schedule.timezone);
                }
                "countdown" => schedule.countdown = countdown(&value, "schedule.countdown")?,
                "tasks" => {
                    let toml::Value::Table(tasks) = value else {
                        return Err("schedule.tasks: expected a table".to_owned());
                    };
                    for (name, section) in tasks {
                        let toml::Value::Table(section) = section else {
                            return Err(format!("schedule.tasks.{name}: expected a table"));
                        };
                        schedule.tasks.push(Task::from_toml(&name, &section)?);
                    }
                }
                other => log::warn!(
                    "{}: unknown key {other:?} in schedule is ignored",
                    crate::HYBRID_FILE
                ),
            }
        }
        Ok(schedule)
    }

    /// The task called `name`.
    pub fn task(&self, name: &str) -> Option<&Task> {
        self.tasks.iter().find(|t| t.name == name)
    }

    /// The countdown steps of `task`, largest first.
    pub fn countdown_of<'a>(&'a self, task: &'a Task) -> &'a [u32] {
        task.countdown.as_deref().unwrap_or(&self.countdown)
    }
}

fn string(value: &toml::Value, key: &str) -> Result<String, String> {
    match value {
        toml::Value::String(s) => Ok(s.clone()),
        other => Err(format!("{key}: expected a string, found {other}")),
    }
}

fn boolean(value: &toml::Value, key: &str) -> Result<bool, String> {
    match value {
        toml::Value::Boolean(b) => Ok(*b),
        other => Err(format!("{key}: expected true or false, found {other}")),
    }
}

/// A countdown list: durations (`"10m"`, `"30s"`) or seconds, sorted largest first.
fn countdown(value: &toml::Value, key: &str) -> Result<Vec<u32>, String> {
    let toml::Value::Array(items) = value else {
        return Err(format!(
            "{key}: expected a list like [\"5m\", \"1m\", \"10s\"]"
        ));
    };
    let mut steps = items
        .iter()
        .map(|item| match item {
            toml::Value::Integer(i) => u32::try_from(*i)
                .ok()
                .filter(|s| (1..=86_400).contains(s))
                .ok_or_else(|| format!("{key}: {i} is not between 1 and 86400 seconds")),
            toml::Value::String(s) => parse_duration(s).map_err(|e| format!("{key}: {e}")),
            other => Err(format!("{key}: expected a duration, found {other}")),
        })
        .collect::<Result<Vec<_>, _>>()?;
    steps.sort_unstable_by(|a, b| b.cmp(a));
    steps.dedup();
    Ok(steps)
}

/// `90`, `30s`, `10m`, `1h` as seconds (1 s to 24 h).
pub fn parse_duration(text: &str) -> Result<u32, String> {
    let text = text.trim();
    let split = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let factor = match unit.trim() {
        "" | "s" => 1,
        "m" | "min" => 60,
        "h" => 3600,
        _ => return Err(format!("{text:?} is no duration (like 30s, 10m, 1h)")),
    };
    number
        .parse::<u32>()
        .ok()
        .and_then(|n| n.checked_mul(factor))
        .filter(|s| (1..=86_400).contains(s))
        .ok_or_else(|| format!("{text:?} is no duration between 1s and 24h"))
}

impl Task {
    fn from_toml(name: &str, section: &toml::Table) -> Result<Task, String> {
        if !valid_name(name) {
            return Err(format!(
                "schedule.tasks.{name:?}: a task name has 1 to {MAX_NAME} letters, digits, \
                 '-' or '_'"
            ));
        }
        let key = |k: &str| format!("schedule.tasks.{name}.{k}");
        let get = |k: &str| section.get(k);
        let text = |k: &str| get(k).map(|v| string(v, &key(k))).transpose();
        let when_text = text("when")?.ok_or_else(|| format!("{}: missing", key("when")))?;
        let when = When::parse(&when_text).map_err(|e| format!("{}: {e}", key("when")))?;
        let kind = text("type")?.ok_or_else(|| {
            format!(
                "{}: missing (restart, backup, announce or command)",
                key("type")
            )
        })?;
        let action = match kind.as_str() {
            "restart" => Action::Restart {
                reason: text("text")?.unwrap_or_default(),
            },
            "backup" => Action::Backup,
            "announce" => Action::Announce {
                text: text("text")?.ok_or_else(|| format!("{}: missing", key("text")))?,
                action_bar: get("action-bar")
                    .map(|v| boolean(v, &key("action-bar")))
                    .transpose()?
                    .unwrap_or(false),
            },
            "command" => {
                let command =
                    text("command")?.ok_or_else(|| format!("{}: missing", key("command")))?;
                let command = command.trim().trim_start_matches('/').to_owned();
                if command.is_empty() {
                    return Err(format!("{}: empty", key("command")));
                }
                Action::Command { command }
            }
            other => {
                return Err(format!(
                    "{}: {other:?} is none of restart, backup, announce, command",
                    key("type")
                ));
            }
        };
        let flag = |k: &str| get(k).map(|v| boolean(v, &key(k))).transpose();
        for k in section.keys() {
            if !KEYS.contains(&k.as_str()) {
                log::warn!(
                    "{}: unknown key {k:?} in schedule.tasks.{name} is ignored",
                    crate::HYBRID_FILE
                );
            }
        }
        Ok(Task {
            name: name.to_owned(),
            catch_up: flag("catch-up")?.unwrap_or(matches!(action, Action::Backup))
                && !matches!(action, Action::Restart { .. }),
            action,
            when_text,
            when,
            paused: flag("paused")?.unwrap_or(false),
            wake: flag("wake")?.unwrap_or(false),
            countdown: get("countdown")
                .map(|v| countdown(v, &key("countdown")))
                .transpose()?,
        })
    }
}

/// The keys of a task's section.
const KEYS: [&str; 9] = [
    "type",
    "when",
    "text",
    "command",
    "action-bar",
    "paused",
    "wake",
    "catch-up",
    "countdown",
];

/// Minutes of a day.
pub const MINUTES_PER_DAY: u16 = 1440;

/// When a task runs, in local wall-clock time, minute by minute (like cron):
///
/// - `daily 04:00`, `04:00`, `04:00, 16:30`: at these times every day;
/// - `mon-fri 04:00`, `sat,sun 10:00`, `weekdays 06:00`, `weekends 12:00`: on these days;
/// - `every 30m`, `every 2h`, `hourly`: at the multiples of the interval since midnight;
/// - `cron 0 4 * * 1-5`: a cron expression (minute, hour, day of month, month, day of week).
///
/// Times a daylight saving change skips run an hour later; in an hour that repeats, fixed
/// times run once, intervals and hourly cron times in both.
#[derive(Clone, PartialEq, Eq)]
pub struct When {
    /// Bit `m`: minute `m` of the day.
    minutes: [u64; 23],
    /// Bit `d`: day of month `d` (1 to 31).
    days: u32,
    /// Bit `m`: month `m` (1 to 12).
    months: u16,
    /// Bit `w`: day of week `w` (0 Sunday to 6 Saturday).
    weekdays: u8,
    /// Days of month and of week both restricted: a day matching either counts (cron).
    either_day: bool,
    /// Runs in both occurrences of a repeated hour and not in skipped ones.
    repeats: bool,
}

impl std::fmt::Debug for When {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("When")
            .field("minutes", &self.minutes().count())
            .field("weekdays", &self.weekdays)
            .field("repeats", &self.repeats)
            .finish_non_exhaustive()
    }
}

const ALL_DAYS: u32 = 0xFFFF_FFFE;
const ALL_MONTHS: u16 = 0x1FFE;
const ALL_WEEKDAYS: u8 = 0x7F;
const WEEKDAY_NAMES: [&str; 7] = [
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
];
const MONTH_NAMES: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

impl When {
    fn empty() -> When {
        When {
            minutes: [0; 23],
            days: ALL_DAYS,
            months: ALL_MONTHS,
            weekdays: ALL_WEEKDAYS,
            either_day: false,
            repeats: false,
        }
    }

    fn set_minute(&mut self, minute: u16) {
        let m = usize::from(minute);
        if let Some(word) = self.minutes.get_mut(m / 64) {
            *word |= 1 << (m % 64);
        }
    }

    /// The minutes of a matching day it runs at, ascending.
    pub fn minutes(&self) -> impl Iterator<Item = u16> + '_ {
        (0..MINUTES_PER_DAY).filter(|&m| {
            let m = usize::from(m);
            self.minutes
                .get(m / 64)
                .is_some_and(|word| word & (1 << (m % 64)) != 0)
        })
    }

    /// Whether it runs on the day `day` (1 to 31) of `month` (1 to 12), a `weekday` (0 Sunday to
    /// 6 Saturday).
    pub fn day_matches(&self, month: u8, day: u8, weekday: u8) -> bool {
        if self.months & (1 << month.min(15)) == 0 {
            return false;
        }
        let by_day = self.days & (1 << day.min(31)) != 0;
        let by_weekday = self.weekdays & (1 << weekday.min(7)) != 0;
        if self.either_day {
            by_day || by_weekday
        } else {
            by_day && by_weekday
        }
    }

    /// Whether it runs in both occurrences of a repeated hour (intervals, hourly cron times)
    /// and leaves out times a daylight saving change skips.
    pub fn repeats(&self) -> bool {
        self.repeats
    }

    /// Reads a `when` text.
    pub fn parse(text: &str) -> Result<When, String> {
        let lower = text.trim().to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("cron ") {
            return Self::cron(rest);
        }
        if lower == "hourly" {
            return Self::every("1h");
        }
        if let Some(rest) = lower.strip_prefix("every ") {
            return Self::every(rest);
        }
        Self::times(&lower)
    }

    fn every(rest: &str) -> Result<When, String> {
        let rest = rest.trim();
        let split = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
        let (number, unit) = rest.split_at(split);
        let factor: u32 = match unit.trim() {
            "m" | "min" | "mins" | "minute" | "minutes" => 1,
            "h" | "hour" | "hours" => 60,
            _ => {
                return Err(format!(
                    "\"every {rest}\": write like every 30m or every 2h"
                ));
            }
        };
        let minutes = number
            .parse::<u32>()
            .ok()
            .and_then(|n| n.checked_mul(factor))
            .filter(|m| (1..=u32::from(MINUTES_PER_DAY)).contains(m))
            .ok_or_else(|| format!("\"every {rest}\": the interval must be 1m to 24h"))?;
        let mut when = When::empty();
        for m in (0..u32::from(MINUTES_PER_DAY)).step_by(minutes as usize) {
            when.set_minute(u16::try_from(m).unwrap_or(0));
        }
        when.repeats = true;
        Ok(when)
    }

    /// `[days] HH:MM[, HH:MM...]`.
    fn times(text: &str) -> Result<When, String> {
        let mut when = When::empty();
        let mut words = text.split_whitespace().peekable();
        if let Some(first) = words.peek().copied()
            && !first.starts_with(|c: char| c.is_ascii_digit())
        {
            words.next();
            when.weekdays = match first {
                "daily" => ALL_WEEKDAYS,
                "weekdays" => 0b011_1110,
                "weekends" => 0b100_0001,
                days => weekdays(days)?,
            };
        }
        let mut any = false;
        for time in words.flat_map(|w| w.split(',')).filter(|t| !t.is_empty()) {
            let minute = parse_clock(time)?;
            when.set_minute(minute);
            any = true;
        }
        if !any {
            return Err(format!(
                "{text:?} names no time: write like \"daily 04:00\", \"mon-fri 06:30\", \
                 \"every 30m\" or \"cron 0 4 * * *\""
            ));
        }
        Ok(when)
    }

    /// The five fields of a cron expression.
    fn cron(rest: &str) -> Result<When, String> {
        let fields: Vec<&str> = rest.split_whitespace().collect();
        let [minute, hour, day, month, weekday] = fields[..] else {
            return Err(format!(
                "\"cron {rest}\": a cron expression has five fields: minute hour day month weekday"
            ));
        };
        let minutes = cron_field(minute, 0, 59, &[], "minute")?;
        let hours = cron_field(hour, 0, 23, &[], "hour")?;
        let mut when = When::empty();
        for h in 0..24u16 {
            if hours & (1 << h) == 0 {
                continue;
            }
            for m in 0..60u16 {
                if minutes & (1 << m) != 0 {
                    when.set_minute(h * 60 + m);
                }
            }
        }
        when.days = u32::try_from(cron_field(day, 1, 31, &[], "day")?).unwrap_or(ALL_DAYS);
        when.months =
            u16::try_from(cron_field(month, 1, 12, &MONTH_NAMES, "month")?).unwrap_or(ALL_MONTHS);
        let short: Vec<&str> = WEEKDAY_NAMES.iter().map(|n| &n[..3]).collect();
        let weekdays = cron_field(weekday, 0, 7, &short, "weekday")?;
        // 7 is Sunday too.
        let weekdays = (weekdays | (weekdays >> 7)) & u64::from(ALL_WEEKDAYS);
        when.weekdays = u8::try_from(weekdays).unwrap_or(ALL_WEEKDAYS);
        when.either_day = !day.starts_with('*') && !weekday.starts_with('*');
        when.repeats = hour.starts_with('*');
        Ok(when)
    }
}

/// `HH:MM` as minute of the day.
fn parse_clock(text: &str) -> Result<u16, String> {
    let parsed = text.split_once(':').and_then(|(h, m)| {
        let (h, m) = (h.parse::<u16>().ok()?, m.parse::<u16>().ok()?);
        (h < 24 && m < 60 && text.len() <= 5).then_some(h * 60 + m)
    });
    parsed.ok_or_else(|| format!("{text:?} is no time of day (HH:MM, 00:00 to 23:59)"))
}

/// The weekday of a name (`mon`, `monday`): 0 Sunday to 6 Saturday.
fn weekday(name: &str) -> Option<u8> {
    if name.len() < 3 {
        return None;
    }
    WEEKDAY_NAMES
        .iter()
        .position(|full| full.starts_with(name))
        .and_then(|i| u8::try_from(i).ok())
}

/// `mon,wed-fri` as weekday bits.
fn weekdays(text: &str) -> Result<u8, String> {
    let mut bits = 0u8;
    for part in text.split(',').filter(|p| !p.is_empty()) {
        let bad = || {
            format!("{part:?} is no day: use daily, weekdays, weekends or days like mon,wed-fri")
        };
        match part.split_once('-') {
            Some((from, to)) => {
                let (from, to) = (weekday(from).ok_or_else(bad)?, weekday(to).ok_or_else(bad)?);
                let mut d = from;
                loop {
                    bits |= 1 << d;
                    if d == to {
                        break;
                    }
                    d = (d + 1) % 7;
                }
            }
            None => bits |= 1 << weekday(part).ok_or_else(bad)?,
        }
    }
    if bits == 0 {
        return Err(format!("{text:?} names no day"));
    }
    Ok(bits)
}

/// A cron field as bits `min..=max`: `*`, `5`, `1-5`, `*/15`, `0-30/10`, lists, `names` from
/// `min`.
fn cron_field(text: &str, min: u8, max: u8, names: &[&str], what: &str) -> Result<u64, String> {
    let value = |v: &str| -> Result<u8, String> {
        let n = names
            .iter()
            .position(|n| *n == v)
            .and_then(|i| u8::try_from(i).ok())
            .map(|i| i + min)
            .or_else(|| v.parse::<u8>().ok())
            .filter(|n| (min..=max).contains(n));
        n.ok_or_else(|| format!("cron {what} {v:?} is not between {min} and {max}"))
    };
    let mut bits = 0u64;
    for part in text.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((range, step)) => {
                let step =
                    step.parse::<u8>().ok().filter(|s| *s > 0).ok_or_else(|| {
                        format!("cron {what} step {step:?} is no positive number")
                    })?;
                (range, step)
            }
            None => (part, 1),
        };
        let (from, to) = match range {
            "*" => (min, max),
            r => match r.split_once('-') {
                Some((a, b)) => (value(a)?, value(b)?),
                None if step > 1 => (value(r)?, max),
                None => {
                    let v = value(r)?;
                    (v, v)
                }
            },
        };
        if from > to {
            return Err(format!("cron {what} range {range:?} runs backwards"));
        }
        for v in (from..=to).step_by(usize::from(step)) {
            bits |= 1 << v;
        }
    }
    Ok(bits)
}

/// The TOML of a new task's section (the keys the command sets), for
/// [`add_task_in_text`].
#[derive(Debug)]
pub struct NewTask<'a> {
    /// The name.
    pub name: &'a str,
    /// `type`.
    pub kind: &'a str,
    /// `when`.
    pub when: &'a str,
    /// `text` (announce) or `command` (command), if any.
    pub text: Option<(&'a str, &'a str)>,
}

/// The file text with the task `[schedule.tasks.<name>]` added at its end; comments and
/// formatting stay.
pub fn add_task_in_text(text: &str, task: &NewTask<'_>) -> Result<String, String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("{e}"))?;
    let tasks = tasks_table(&mut doc)?;
    if tasks.contains_key(task.name) {
        return Err(format!("the task {} exists already", task.name));
    }
    let mut table = toml_edit::Table::new();
    table.insert("type", toml_edit::value(task.kind));
    table.insert("when", toml_edit::value(task.when));
    if let Some((key, value)) = task.text {
        table.insert(key, toml_edit::value(value));
    }
    tasks.insert(task.name, toml_edit::Item::Table(table));
    Ok(doc.to_string())
}

/// The file text without the task `name`; `None` if the file has none.
pub fn remove_task_in_text(text: &str, name: &str) -> Result<Option<String>, String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("{e}"))?;
    let tasks = tasks_table(&mut doc)?;
    Ok(tasks.remove(name).map(|_| doc.to_string()))
}

/// The file text with `paused = true` in the task `name`, or without `paused`; `None` if the
/// file has no such task.
pub fn set_paused_in_text(text: &str, name: &str, paused: bool) -> Result<Option<String>, String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("{e}"))?;
    let tasks = tasks_table(&mut doc)?;
    let Some(task) = tasks
        .get_mut(name)
        .and_then(toml_edit::Item::as_table_like_mut)
    else {
        return Ok(None);
    };
    if paused {
        task.insert("paused", toml_edit::value(true));
    } else {
        task.remove("paused");
    }
    Ok(Some(doc.to_string()))
}

/// `schedule.tasks`, created as implicit tables when missing.
fn tasks_table(doc: &mut toml_edit::DocumentMut) -> Result<&mut dyn toml_edit::TableLike, String> {
    let mut table: &mut dyn toml_edit::TableLike = doc.as_table_mut();
    for part in ["schedule", "tasks"] {
        if !table.contains_key(part) {
            let mut new = toml_edit::Table::new();
            new.set_implicit(true);
            table.insert(part, toml_edit::Item::Table(new));
        }
        table = table
            .get_mut(part)
            .and_then(toml_edit::Item::as_table_like_mut)
            .ok_or_else(|| format!("{part} in {} is not a table", crate::HYBRID_FILE))?;
    }
    Ok(table)
}

#[cfg(test)]
mod tests;
