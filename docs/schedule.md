# Scheduled tasks

Hybrid runs restarts, backups, announcements and console commands at fixed times by itself,
without cron and without a plugin. The tasks live in `hybrid.toml` under `[schedule]`; the
command `/hybrid schedule` (`/soul schedule`) lists them with their next runs and adds,
removes, pauses, skips or runs them.

## Configuration

```toml
[schedule]
# IANA time zone of the times below; empty (the default) is the system's time zone
# (the TZ environment variable, else /etc/localtime).
timezone = "Europe/Berlin"
# When a scheduled restart's countdown speaks; it starts at the largest step.
# Durations ("10m", "30s", "1h") or seconds. Default below.
countdown = ["10m", "5m", "1m", "30s", "10s", "9s", "8s", "7s", "6s", "5s", "4s", "3s", "2s", "1s"]

[schedule.tasks.nightly-restart]
type = "restart"
when = "daily 04:00"
text = "Nightly restart"          # optional: the reason shown in the countdown

[schedule.tasks.backup]
type = "backup"
when = "every 6h"

[schedule.tasks.vote]
type = "announce"
when = "every 30m"
text = "&6Vote for us: &e/vote"

[schedule.tasks.weekly-cleanup]
type = "command"
when = "cron 0 5 * * sun"
command = "kill @e[type=item]"
```

Keys of a task (`[schedule.tasks.<name>]`, the name has 1 to 32 letters, digits, `-` or `_`):

| Key | Values | |
|---|---|---|
| `type` | `restart`, `backup`, `announce`, `command` | What the task does. |
| `when` | see below | When it runs. |
| `text` | text | `announce`: the message; `restart`: the reason in the countdown (optional). |
| `command` | command line | `command`: run as the console, with or without `/`. |
| `action-bar` | `true`/`false` (default `false`) | `announce`: above the hotbar instead of the chat. |
| `paused` | `true`/`false` (default `false`) | A paused task does not run (`/hybrid schedule pause`). |
| `catch-up` | `true`/`false` (default `true` for backups, else `false`) | A run missed while the server was off, asleep or suspended runs once after the start. Never for restarts. |
| `wake` | `true`/`false` (default `false`) | Wakes a sleeping server (`performance.sleep`) to run. Without it a scheduled task wakes nothing. |
| `countdown` | list like `schedule.countdown` | `restart`: its own countdown steps. |

Changes to the file apply with `/hybrid reload config`; the commands below write the file
(its comments, order and formatting stay) and reload it themselves.

### Times

All times are local wall-clock times of `schedule.timezone`, to the minute:

| `when` | Runs |
|---|---|
| `daily 04:00`, `04:00` | every day at 04:00 |
| `04:00, 16:30` | every day at both times (also after a list of days) |
| `mon-fri 06:00`, `sat,sun 10:00`, `fri-mon 22:00` | on these days of the week (`mon` or `monday`) |
| `weekdays 06:00`, `weekends 12:00` | Monday to Friday; Saturday and Sunday |
| `every 30m`, `every 2h`, `hourly` | at the multiples of the interval since midnight (`every 6h`: 00:00, 06:00, 12:00, 18:00); 1 minute to 24 hours |
| `cron 0 4 * * 1-5` | a cron expression: minute, hour, day of month, month, day of week (`*`, `5`, `1-5`, `*/15`, `0-30/10`, lists, `jan`–`dec`, `sun`–`sat`, 0 and 7 are Sunday; day of month and day of week both set: either matches) |

Daylight saving time follows cron's rules: a time that the change to summer time skips (02:30
in Central Europe) runs an hour later (03:30) for fixed times and not at all for intervals; in
the hour that repeats in autumn, fixed times run once (the first time), intervals and hourly
cron times (`cron 30 * * * *`) in both hours.

### Restarts and their countdown

A restart task uses `/hybrid restart`: its countdown starts at the largest step before the
time (10 minutes by default), players see it in the chat and in the last ten seconds above the
hotbar, then the server restarts (on Linux with `restart.keep-players` the players stay
connected; see [Updating without downtime](updating.md)). `/hybrid restart cancel` or
`/hybrid schedule skip <task>` cancel a running countdown; the next run stays. A restart
that was due while the server did not run is never caught up, and none starts while another
restart is scheduled already.

### Missed runs, pause and sleep

What a task last handled is kept in `cache/schedule.json`, so the server knows after a start
which runs it missed while it was off or asleep: backups (and tasks with `catch-up = true`) run
once right after the start, everything else waits for its next time and the log names the
missed run. A run that comes more than a minute late while the server runs (the machine was
suspended) counts as missed as well.

The tasks run while the server is paused (`pause-when-empty-seconds`), so a nightly backup of
an empty server is made. A sleeping server (`performance.sleep`) runs nothing; a task with
`wake = true` (not a restart) wakes it at its time, runs and lets it fall asleep again later.

With no task scheduled the scheduler costs nothing.

## Commands

All need permission level 4 by default; each action has its own permission node.

| Command | Permission | |
|---|---|---|
| `/hybrid schedule [list [<page>]]` | `hybrid.command.schedule` | The time zone and every task with its type, time and next run (relative, the full date on hover); paused and skipped tasks are marked. Buttons run (`[skip]`, `[pause]`/`[resume]`) or fill in (`[run]`, `[remove]`) the actions. |
| `/hybrid schedule add <name> restart\|backup <when>` | `hybrid.command.schedule.add` | Adds a restart or backup task, e.g. `/soul schedule add nightly restart daily 04:00`. |
| `/hybrid schedule add <name> announce\|command "<when>" <text>` | `hybrid.command.schedule.add` | Adds an announcement or command task; the time in quotes, e.g. `/soul schedule add vote announce "every 30m" &6Vote for us!`. |
| `/hybrid schedule remove <task>` | `hybrid.command.schedule.remove` | Removes the task (and cancels its running restart countdown). |
| `/hybrid schedule run <task>` | `hybrid.command.schedule.run` | Runs the task now (a restart: its full countdown); its times stay. |
| `/hybrid schedule skip <task>` | `hybrid.command.schedule.skip` | Skips the task's next run; again: no longer. During a restart countdown of the task: cancels it. |
| `/hybrid schedule pause <task>`, `resume <task>` | `hybrid.command.schedule.pause` | Pauses the task (`paused = true` in the file) or resumes it. |

Every answer says what happened or why not (unknown task, invalid time, a task of that name
exists, the file could not be written). Tab completion offers the task names and examples of
`<when>`. Announcements take `&` colour and format codes (`&6`, `&l`, `&r`; `&&` for `&`) or a
JSON text component (`{"text":"Hi","color":"gold"}`).
