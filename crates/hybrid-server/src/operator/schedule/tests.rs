use super::*;

fn ts(text: &str) -> Timestamp {
    text.parse().unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn when(text: &str) -> hybrid_config::schedule::When {
    hybrid_config::schedule::When::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn zone(name: &str) -> TimeZone {
    let (tz, warning) = clock::zone(name);
    assert_eq!(warning, None);
    tz
}

fn next(text: &str, tz: &TimeZone, after: &str) -> String {
    clock::next_after(&when(text), tz, ts(after)).map_or_else(|| "never".into(), |t| t.to_string())
}

#[test]
fn next_run_in_local_time() {
    let berlin = zone("Europe/Berlin");
    // Sat 2026-12-05 23:22 CET: the next 04:00 is Sunday's, 03:00 UTC.
    assert_eq!(
        next("daily 04:00", &berlin, "2026-12-05T22:22:00Z"),
        "2026-12-06T03:00:00Z"
    );
    // At the run itself the next one is a day later.
    assert_eq!(
        next("daily 04:00", &berlin, "2026-12-06T03:00:00Z"),
        "2026-12-07T03:00:00Z"
    );
    // Monday to Friday from a Saturday: Monday.
    assert_eq!(
        next("mon-fri 06:30", &berlin, "2026-12-05T22:22:00Z"),
        "2026-12-07T05:30:00Z"
    );
    assert_eq!(
        next("every 6h", &berlin, "2026-12-05T22:22:00Z"),
        "2026-12-05T23:00:00Z"
    );
    let new_york = zone("America/New_York");
    assert_eq!(
        next("cron 30 9 * * 1-5", &new_york, "2026-12-05T22:22:00Z"),
        "2026-12-07T14:30:00Z"
    );
    // 29 February on a Monday by day of month only: the next leap year's.
    assert_eq!(
        next("cron 0 0 29 2 *", &berlin, "2026-12-05T22:22:00Z"),
        "2028-02-28T23:00:00Z"
    );
    assert_eq!(
        next("cron 0 0 31 2 *", &berlin, "2026-12-05T22:22:00Z"),
        "never"
    );
}

#[test]
fn spring_forward_moves_fixed_times_and_drops_interval_ones() {
    // Europe/Berlin, Sun 2026-03-29: 02:00 CET becomes 03:00 CEST (01:00 UTC).
    let berlin = zone("Europe/Berlin");
    // 02:30 does not exist: it runs at 03:30 CEST.
    assert_eq!(
        next("daily 02:30", &berlin, "2026-03-28T23:00:00Z"),
        "2026-03-29T01:30:00Z"
    );
    // The day after it is 02:30 CEST again.
    assert_eq!(
        next("daily 02:30", &berlin, "2026-03-29T01:30:00Z"),
        "2026-03-30T00:30:00Z"
    );
    // Every 30 minutes: 01:30 CET, then 03:00 CEST; the skipped 02:00 and 02:30 do not run.
    assert_eq!(
        next("every 30m", &berlin, "2026-03-29T00:15:00Z"),
        "2026-03-29T00:30:00Z"
    );
    assert_eq!(
        next("every 30m", &berlin, "2026-03-29T00:30:00Z"),
        "2026-03-29T01:00:00Z"
    );
    // A daily 02:00 and 03:00 on that day: 03:00 CEST once for both.
    assert_eq!(
        next("02:00, 03:00", &berlin, "2026-03-28T23:00:00Z"),
        "2026-03-29T01:00:00Z"
    );
    assert_eq!(
        next("02:00, 03:00", &berlin, "2026-03-29T01:00:00Z"),
        "2026-03-30T00:00:00Z"
    );
}

#[test]
fn fall_back_runs_fixed_times_once_and_intervals_twice() {
    // Europe/Berlin, Sun 2026-10-25: 03:00 CEST becomes 02:00 CET (01:00 UTC).
    let berlin = zone("Europe/Berlin");
    // 02:30 comes twice: a daily task runs at the first one (00:30 UTC) only.
    assert_eq!(
        next("daily 02:30", &berlin, "2026-10-24T23:00:00Z"),
        "2026-10-25T00:30:00Z"
    );
    assert_eq!(
        next("daily 02:30", &berlin, "2026-10-25T00:30:00Z"),
        "2026-10-26T01:30:00Z"
    );
    // Every 30 minutes runs in both hours: 02:30 CEST, 02:00 CET, 02:30 CET, 03:00 CET.
    let mut at = ts("2026-10-25T00:30:00Z");
    let mut runs = Vec::new();
    for _ in 0..3 {
        at = clock::next_after(&when("every 30m"), &berlin, at).unwrap_or(at);
        runs.push(at.to_string());
    }
    assert_eq!(
        runs,
        [
            "2026-10-25T01:00:00Z",
            "2026-10-25T01:30:00Z",
            "2026-10-25T02:00:00Z"
        ]
    );
    // Hourly cron times repeat as well; a cron time at a fixed hour does not.
    assert_eq!(
        next("cron 30 * * * *", &berlin, "2026-10-25T00:30:00Z"),
        "2026-10-25T01:30:00Z"
    );
    assert_eq!(
        next("cron 30 2 * * *", &berlin, "2026-10-25T00:30:00Z"),
        "2026-10-26T01:30:00Z"
    );
}

#[test]
fn unknown_zone_falls_back_with_a_warning() {
    let (_, warning) = clock::zone("Mars/Olympus");
    assert!(warning.is_some_and(|w| w.contains("Mars/Olympus")));
    assert_eq!(clock::zone_name(&zone("Europe/Berlin")), "Europe/Berlin");
}

fn schedule(text: &str) -> Arc<Schedule> {
    let table: hybrid_config::toml::Table = text.parse().unwrap_or_default();
    let schedule = Schedule::from_toml(Some(hybrid_config::toml::Value::Table(table)))
        .unwrap_or_else(|e| panic!("{e}"));
    Arc::new(schedule)
}

fn temp_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("hybrid-schedule-{name}-{}", std::process::id()));
    let _ = hybrid_platform::fs::remove_dir_all(&dir);
    dir
}

const NONE: [&str; 0] = [];

fn names(due: &[Due]) -> Vec<&str> {
    due.iter().map(|d| d.name.as_str()).collect()
}

const TASKS: &str = r#"
timezone = "UTC"
countdown = ["5m", "10s"]
[tasks.backup]
type = "backup"
when = "every 1h"
[tasks.night]
type = "restart"
when = "daily 04:00"
[tasks.hello]
type = "announce"
when = "every 1h"
text = "&6Hi"
"#;

#[test]
fn due_tasks_skips_and_the_restart_countdown() {
    let dir = temp_dir("due");
    let s = schedule(TASKS);
    let scheduler = Scheduler::default();
    assert_eq!(
        names(&scheduler.due(&s, ts("2026-12-05T22:30:00Z"), &dir)),
        NONE
    );
    assert!(dir.join(STATE_FILE).exists());
    let due = scheduler.due(&s, ts("2026-12-05T23:00:00Z"), &dir);
    assert_eq!(names(&due), ["backup", "hello"]);
    assert_eq!(scheduler.toggle_skip(&s, &dir, "hello"), Some(true));
    assert_eq!(scheduler.toggle_skip(&s, &dir, "nope"), None);
    assert_eq!(
        names(&scheduler.due(&s, ts("2026-12-06T00:00:00Z"), &dir)),
        ["backup"]
    );
    assert_eq!(
        names(&scheduler.due(&s, ts("2026-12-06T01:00:00Z"), &dir)),
        ["backup", "hello"]
    );
    // The restart's countdown starts at its longest step, 5 minutes before 04:00.
    assert!(!names(&scheduler.due(&s, ts("2026-12-06T03:54:59Z"), &dir)).contains(&"night"));
    let due = scheduler.due(&s, ts("2026-12-06T03:55:00Z"), &dir);
    assert_eq!(
        due,
        [Due {
            name: "night".into(),
            restart_in: Some(300)
        }]
    );
    let (views, _) = scheduler.view(&s, &dir);
    let night = views
        .iter()
        .find(|v| v.name == "night")
        .and_then(|v| v.next);
    assert_eq!(
        night.map(|t| t.to_string()).as_deref(),
        Some("2026-12-07T04:00:00Z")
    );
    let _ = hybrid_platform::fs::remove_dir_all(&dir);
}

#[test]
fn missed_runs_catch_up_backups_but_never_restarts() {
    let dir = temp_dir("missed");
    let s = schedule(TASKS);
    let before = Scheduler::default();
    assert_eq!(
        names(&before.due(&s, ts("2026-12-05T02:30:00Z"), &dir)),
        NONE
    );
    // The server was off from 02:30 until the next day: the backup runs once, the restart
    // and the announcement do not.
    let after = Scheduler::default();
    let due = after.due(&s, ts("2026-12-06T10:10:00Z"), &dir);
    assert_eq!(names(&due), ["backup"]);
    assert_eq!(
        names(&after.due(&s, ts("2026-12-06T10:20:00Z"), &dir)),
        NONE
    );
    // A run missed while the server ran (the machine slept) is dropped unless it catches up.
    assert_eq!(
        names(&after.due(&s, ts("2026-12-06T13:30:00Z"), &dir)),
        ["backup"]
    );
    let _ = hybrid_platform::fs::remove_dir_all(&dir);
}

#[test]
fn wakes_only_for_tasks_that_ask() {
    let dir = temp_dir("wake");
    let s = schedule(&format!("{TASKS}wake = true\n"));
    let scheduler = Scheduler::default();
    let at = scheduler.wake_at(&s, &dir);
    assert!(at.is_some_and(|at| at > Timestamp::now().as_second()));
    assert_eq!(Scheduler::default().wake_at(&schedule(TASKS), &dir), None);
    let _ = hybrid_platform::fs::remove_dir_all(&dir);
}

#[test]
fn announcements_take_colour_codes_and_json() {
    let english = |c: &Component| c.to_string_in(&|_| None);
    assert_eq!(
        english(&announcement("&6Vote &lnow&r && win")),
        "§6Vote §lnow§r & win"
    );
    assert_eq!(
        english(&announcement("{\"text\":\"Hi\",\"color\":\"gold\"}")),
        "Hi"
    );
    assert_eq!(english(&announcement("&zNo code")), "&zNo code");
}
