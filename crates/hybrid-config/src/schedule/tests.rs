use super::*;

fn when(text: &str) -> When {
    When::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn minutes(text: &str) -> Vec<u16> {
    when(text).minutes().collect()
}

#[test]
fn daily_weekdays_and_lists() {
    assert_eq!(minutes("daily 04:00"), [240]);
    assert_eq!(minutes("04:00, 16:30"), [240, 990]);
    let w = when("mon-fri 06:30");
    assert_eq!(w.minutes().collect::<Vec<_>>(), [390]);
    // 2026-12-07 is a Monday (weekday 1), 2026-12-06 a Sunday.
    assert!(w.day_matches(12, 7, 1));
    assert!(!w.day_matches(12, 6, 0));
    let wrap = when("fri-mon 10:00");
    assert!(wrap.day_matches(1, 1, 0) && wrap.day_matches(1, 1, 5) && !wrap.day_matches(1, 1, 3));
    assert!(when("weekends 12:00").day_matches(1, 1, 6));
    assert!(!when("weekends 12:00").day_matches(1, 1, 2));
    assert!(when("Saturday,sun 9:05").day_matches(1, 1, 0));
    assert!(!when("daily 04:00").repeats());
}

#[test]
fn intervals_align_to_midnight_and_repeat() {
    let w = when("every 30m");
    assert_eq!(w.minutes().count(), 48);
    assert!(w.repeats());
    assert_eq!(minutes("every 6h"), [0, 360, 720, 1080]);
    assert_eq!(minutes("every 7 hours"), [0, 420, 840, 1260]);
    assert_eq!(minutes("hourly").len(), 24);
    assert_eq!(minutes("every 24h"), [0]);
}

#[test]
fn cron_fields() {
    assert_eq!(minutes("cron 0 4 * * *"), [240]);
    assert_eq!(minutes("cron */15 1 * * *"), [60, 75, 90, 105]);
    assert_eq!(minutes("cron 0,30 9-10 * * *"), [540, 570, 600, 630]);
    let w = when("cron 0 4 * * mon-fri");
    assert!(w.day_matches(3, 2, 1) && !w.day_matches(3, 1, 0));
    // Day of month and day of week both restricted: either matches.
    let either = when("cron 0 0 1 * 0");
    assert!(either.day_matches(5, 1, 3) && either.day_matches(5, 2, 0));
    assert!(!either.day_matches(5, 2, 3));
    // 7 is Sunday too; month names.
    assert!(when("cron 0 0 * jan 7").day_matches(1, 4, 0));
    assert!(!when("cron 0 0 * jan 7").day_matches(2, 1, 0));
    assert!(when("cron 0 * * * *").repeats());
    assert!(!when("cron 0 3 * * *").repeats());
}

#[test]
fn errors_name_the_problem() {
    for (text, part) in [
        ("daily", "names no time"),
        ("daily 24:00", "no time of day"),
        ("4 o'clock", "no time of day"),
        ("funday 04:00", "is no day"),
        ("every 0m", "1m to 24h"),
        ("every 25h", "1m to 24h"),
        ("every soon", "every 30m"),
        ("cron 0 4 * *", "five fields"),
        ("cron 60 4 * * *", "between 0 and 59"),
        ("cron 0 5-4 * * *", "backwards"),
        ("cron */0 4 * * *", "positive"),
    ] {
        let e = When::parse(text).err().unwrap_or_default();
        assert!(e.contains(part), "{text}: {e}");
    }
}

#[test]
fn reads_the_section() {
    let table: toml::Table = r#"
        timezone = "Europe/Berlin"
        countdown = ["1m", 10, "5m", "10s"]
        [tasks.night]
        type = "restart"
        when = "daily 04:00"
        countdown = ["30s"]
        catch-up = true
        [tasks.save]
        type = "backup"
        when = "every 6h"
        paused = true
        [tasks.vote]
        type = "announce"
        when = "every 30m"
        text = "&6Vote!"
        action-bar = true
        [tasks.say]
        type = "command"
        when = "cron 0 12 * * *"
        command = "/say noon"
        wake = true
    "#
    .parse()
    .unwrap_or_default();
    let s = Schedule::from_toml(Some(toml::Value::Table(table))).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(s.timezone, "Europe/Berlin");
    assert_eq!(s.countdown, [300, 60, 10]);
    let names: Vec<&str> = s.tasks.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["night", "save", "say", "vote"]);
    let night = s.task("night").unwrap_or_else(|| panic!("night"));
    // A restart never catches up.
    assert!(!night.catch_up);
    assert_eq!(s.countdown_of(night), [30]);
    let save = s.task("save").unwrap_or_else(|| panic!("save"));
    assert!(save.paused && save.catch_up && save.action == Action::Backup);
    let say = s.task("say").unwrap_or_else(|| panic!("say"));
    assert!(say.wake && !say.catch_up);
    assert_eq!(
        say.action,
        Action::Command {
            command: "say noon".into()
        }
    );
    assert_eq!(
        s.task("vote").map(|t| t.action.clone()),
        Some(Action::Announce {
            text: "&6Vote!".into(),
            action_bar: true
        })
    );
    assert_eq!(Schedule::from_toml(None), Ok(Schedule::default()));
}

#[test]
fn invalid_tasks_are_errors() {
    for (section, part) in [
        ("[tasks.x]\nwhen = \"04:00\"", "type: missing"),
        ("[tasks.x]\ntype = \"nap\"\nwhen = \"04:00\"", "none of"),
        ("[tasks.x]\ntype = \"backup\"", "when: missing"),
        (
            "[tasks.x]\ntype = \"announce\"\nwhen = \"04:00\"",
            "text: missing",
        ),
        (
            "[tasks.\"a b\"]\ntype = \"backup\"\nwhen = \"04:00\"",
            "task name",
        ),
        ("countdown = [\"2d\"]", "duration"),
    ] {
        let table: toml::Table = section.parse().unwrap_or_default();
        let e = Schedule::from_toml(Some(toml::Value::Table(table)))
            .err()
            .unwrap_or_default();
        assert!(e.contains(part), "{section}: {e}");
    }
}

#[test]
fn edits_keep_comments() {
    let text = "# my server\nprofile = \"balanced\" # keep\n";
    let added = add_task_in_text(
        text,
        &NewTask {
            name: "vote",
            kind: "announce",
            when: "every 30m",
            text: Some(("text", "&6Vote!")),
        },
    )
    .unwrap_or_default();
    assert!(added.starts_with(text), "{added}");
    assert!(added.contains("[schedule.tasks.vote]"), "{added}");
    assert!(!added.contains("[schedule]\n"), "{added}");
    let table: toml::Table = added.parse().unwrap_or_default();
    let s = Schedule::from_toml(table.get("schedule").cloned()).unwrap_or_default();
    assert_eq!(s.tasks.len(), 1);
    assert!(
        add_task_in_text(
            &added,
            &NewTask {
                name: "vote",
                kind: "backup",
                when: "04:00",
                text: None
            }
        )
        .is_err()
    );
    let paused = set_paused_in_text(&added, "vote", true)
        .ok()
        .flatten()
        .unwrap_or_default();
    assert!(paused.contains("paused = true"), "{paused}");
    let resumed = set_paused_in_text(&paused, "vote", false)
        .ok()
        .flatten()
        .unwrap_or_default();
    assert!(!resumed.contains("paused"), "{resumed}");
    assert_eq!(set_paused_in_text(text, "vote", true), Ok(None));
    let removed = remove_task_in_text(&added, "vote")
        .ok()
        .flatten()
        .unwrap_or_default();
    assert!(
        removed.starts_with(text) && !removed.contains("vote"),
        "{removed}"
    );
    assert_eq!(parse_duration("10m"), Ok(600));
    assert!(valid_name("night-restart_2") && !valid_name("a.b") && !valid_name(""));
}
