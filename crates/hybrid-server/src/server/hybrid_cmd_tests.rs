//! `/hybrid` on a running server (#250): every subcommand answers, also those that ask
//! every world between the ticks, the profiler writes its report, and the commands only
//! exist where they should. No Vanilla data: the texts are the English fallbacks.

use std::sync::mpsc;

use super::*;

fn start(name: &str, toml: &str) -> (PathBuf, Server) {
    let dir = std::env::temp_dir().join(format!("hybrid-cmd-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    fs::write(
        dir.join("server.properties"),
        "view-distance=2\nsimulation-distance=2\n",
    )
    .unwrap();
    fs::write(dir.join(HYBRID_FILE), toml).unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    builder.harness = true;
    (dir, builder.start().expect("server starts"))
}

fn step(server: &mut Server) {
    server.wait_until_next_tick(0, true);
    server.tick_server();
    server.wait_until_next_tick(0, true);
}

/// Runs `line` as an RCON-like source on the overworld and steps until the feedback holds
/// `until` (answers that need every world come between the ticks), at most 20 s.
fn run(server: &mut Server, line: &str, until: &str) -> String {
    let buffer = Arc::new(crate::commands::RconOutput::default());
    let global = Arc::clone(&server.global);
    let world = match &mut server.worlds {
        Worlds::Sequential(worlds) => worlds[0].as_mut().unwrap(),
        Worlds::Parallel(_) => panic!("sequential worlds"),
    };
    crate::commands::run_collected(world, &global.parts(), line, &buffer);
    let deadline = Instant::now() + Duration::from_secs(20);
    while !buffer.text().contains(until) && Instant::now() < deadline {
        step(server);
    }
    buffer.text()
}

#[test]
fn hybrid_commands_answer() {
    let (dir, mut server) = start("answer", "profile = \"vanilla\"\n");
    for _ in 0..5 {
        step(&mut server);
    }
    let help = run(&mut server, "hybrid", "Page");
    assert!(help.contains("--- Hybrid commands (1/3) ---"), "{help}");
    assert!(help.contains("/hybrid profile [<seconds>] - "), "{help}");
    let page = run(&mut server, "soul help 3", "Page");
    assert!(
        page.contains("(3/3)") && page.contains("/hybrid dump"),
        "{page}"
    );
    let usage = run(&mut server, "soul debug", "Usage");
    assert!(usage.contains("Usage: /hybrid debug <player>"), "{usage}");

    let version = run(&mut server, "soul version", "Apache");
    assert!(
        version.contains("Thanks to everyone in the community"),
        "{version}"
    );
    assert!(version.contains("License: Apache-2.0"), "{version}");

    let tps = run(&mut server, "hybrid:tps", "TPS");
    assert!(tps.starts_with("TPS from last 5s, 1m, 5m: "), "{tps}");
    let mspt = run(&mut server, "hybrid:mspt", "◴");
    assert!(mspt.contains("Server tick times (avg/min/max)"), "{mspt}");
    // Plain `/tps` only with the Paper commands.
    let plain = run(&mut server, "tps", "");
    assert!(!plain.starts_with("TPS"), "{plain}");

    let status = run(&mut server, "soul status", "Total");
    assert!(status.contains("Hybrid status"), "{status}");
    assert!(status.contains(" • overworld: "), "{status}");
    assert!(status.contains("Memory: "), "{status}");
    assert!(status.contains("Total: "), "{status}");

    let memory = run(&mut server, "soul memory", "Other");
    assert!(memory.contains(" • Chunks: "), "{memory}");
    assert!(memory.contains(" • Other: "), "{memory}");

    let chunks = run(&mut server, "soul chunks minecraft:overworld", "Top");
    assert!(chunks.contains("Top chunks in overworld"), "{chunks}");
    let entities = run(
        &mut server,
        "soul entities minecraft:overworld minecraft:zombie",
        "most zombie",
    );
    assert!(entities.contains("Entities in overworld: "), "{entities}");
    assert!(
        entities.contains("Chunks with the most zombie:"),
        "{entities}"
    );

    fs::write(
        dir.join(HYBRID_FILE),
        "profile = \"vanilla\"\n[performance.threads]\ncompute = 3\n[performance.survival]\ntime-sync-interval = 40\n",
    )
    .unwrap();
    let reload = run(&mut server, "soul reload config", "Reloaded");
    assert!(reload.contains("Reloaded hybrid.toml"), "{reload}");
    assert!(reload.contains("Apply after a restart:"), "{reload}");
    assert!(reload.contains("performance.threads.compute"), "{reload}");

    let debug = run(&mut server, "soul debug nobody", "");
    assert!(!debug.contains("Debug of"), "{debug}");

    let profile = run(&mut server, "soul profile 1", "Report");
    assert!(profile.contains("Profiling for 1 s"), "{profile}");
    assert!(profile.contains("Profile of "), "{profile}");
    let reports: Vec<_> = fs::read_dir(dir.join("profiles"))
        .expect("profiles folder")
        .flatten()
        .collect();
    assert_eq!(reports.len(), 1);
    let text = fs::read_to_string(reports[0].path()).unwrap();
    assert!(text.contains("Tick phases:"), "{text}");
    // The chat shows only the top phases; the report lists all of them.
    assert!(text.contains("overworld: "), "{text}");
    assert!(!server.global.diagnostics.stats.profiler.is_active());

    server.stop();
    drop(server);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn balanced_profile_has_plain_tps_and_mspt() {
    let (dir, mut server) = start(
        "balanced",
        "profile = \"balanced\"\n[performance.tick]\nparallel-dimensions = false\n",
    );
    step(&mut server);
    let tps = run(&mut server, "tps", "TPS");
    assert!(tps.starts_with("TPS from last 5s, 1m, 5m: "), "{tps}");
    let mspt = run(&mut server, "mspt", "◴");
    assert!(mspt.contains("Server tick times"), "{mspt}");
    server.stop();
    drop(server);
    let _ = fs::remove_dir_all(&dir);
}

/// Console Tab completion (#562): asked through the handle, answered in the next pre-phase from
/// the full tree at level 4, with the replaced range of each argument.
#[test]
fn console_completion_suggests_from_the_tree() {
    let (dir, mut server) = start("complete", "profile = \"vanilla\"\n");
    step(&mut server);
    let ask = |server: &mut Server, input: &str| {
        let (tx, rx) = mpsc::channel();
        let input = input.to_owned();
        server.handle().run_global(move |s| {
            let _ = tx.send(crate::commands::console_suggestions(
                &s.global().parts(),
                &**s.frame(),
                &input,
            ));
        });
        step(server);
        rx.recv_timeout(Duration::from_secs(5)).expect("an answer")
    };
    let (start, roots) = ask(&mut server, "");
    assert_eq!(start, 0);
    assert!(roots.iter().any(|r| r == "stop"), "{roots:?}");
    assert!(roots.iter().any(|r| r == "hybrid"), "{roots:?}");
    assert_eq!(ask(&mut server, "gamem"), (0, vec!["gamemode".to_owned()]));
    let (start, modes) = ask(&mut server, "gamemode cr");
    assert_eq!((start, modes), (9, vec!["creative".to_owned()]));
    server.stop();
    drop(server);
    let _ = fs::remove_dir_all(&dir);
}

/// The control socket's `suggest`: character offsets, spaces at the end count, blocked commands
/// only for the `admin` source; `run` with `colors` keeps the colours as `§` codes.
#[test]
fn control_socket_suggests_without_blocked_commands() {
    let (dir, mut server) = start(
        "control-suggest",
        "profile = \"vanilla\"\n[commands]\nblocked = [\"stop\"]\n",
    );
    step(&mut server);
    let ask = |server: &mut Server, request: serde_json::Value| {
        let (tx, rx) = mpsc::channel();
        server.handle().control(
            &request,
            Box::new(move |answer| {
                let _ = tx.send(answer);
            }),
        );
        step(server);
        rx.recv_timeout(Duration::from_secs(5)).expect("an answer")
    };
    let answer = ask(
        &mut server,
        serde_json::json!({"op": "suggest", "line": "gamemode cr"}),
    );
    assert_eq!(answer["start"], 9);
    assert_eq!(answer["suggestions"], serde_json::json!(["creative"]));
    let answer = ask(
        &mut server,
        serde_json::json!({"op": "suggest", "line": "st"}),
    );
    assert!(
        !answer["suggestions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s == "stop"),
        "{answer}"
    );
    let answer = ask(
        &mut server,
        serde_json::json!({"op": "suggest", "line": "st", "source": "admin"}),
    );
    assert!(
        answer["suggestions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s == "stop"),
        "{answer}"
    );
    let answer = ask(
        &mut server,
        serde_json::json!({"op": "suggest", "line": "gamerule "}),
    );
    assert_eq!(answer["start"], 9);
    assert!(
        answer["suggestions"].as_array().unwrap().len() > 10,
        "{answer}"
    );
    let answer = ask(
        &mut server,
        serde_json::json!({"op": "run", "line": "hybrid version", "colors": true}),
    );
    assert!(answer["feedback"].to_string().contains('§'), "{answer}");
    let answer = ask(
        &mut server,
        serde_json::json!({"op": "run", "line": "hybrid version"}),
    );
    assert!(!answer["feedback"].to_string().contains('§'), "{answer}");
    server.stop();
    drop(server);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_plugin_command_runs_at_once_with_its_result() {
    // A plugin's command runs now (`hybrid.commands.run`, #600): the result comes back at
    // once and the next line sees what the previous one did.
    use crate::plugins::plugin_run::{self, Sender};
    let (dir, mut server) = start("plugin-run", "profile = \"vanilla\"\n");
    let frame = Arc::clone(&server.frame);
    let world = match &mut server.worlds {
        Worlds::Sequential(worlds) => worlds[0].as_mut().unwrap(),
        Worlds::Parallel(_) => panic!("sequential worlds"),
    };
    let mut run = |line: &str| plugin_run::run(world, &*frame, Sender::Console, line).unwrap();

    let added = run("scoreboard objectives add t dummy");
    assert!(
        added.known && added.parsed && added.successes == 1,
        "{added:?}"
    );
    let set = run("scoreboard players set a t 7");
    assert_eq!((set.successes, set.result), (1, 7), "{set:?}");
    let stored = run("execute store result score b t run scoreboard players get a t");
    assert_eq!(stored.result, 7, "{stored:?}");
    let read = run("scoreboard players get b t");
    assert_eq!((read.successes, read.result), (1, 7), "{read:?}");

    let unknown = run("no_such_command");
    assert!(!unknown.known && !unknown.parsed, "{unknown:?}");
    let bad = run("scoreboard players set a t x");
    assert!(bad.known && !bad.parsed, "{bad:?}");
    let _ = fs::remove_dir_all(&dir);
}

/// `/hybrid schedule` (#716): add, list, skip, pause, resume, run and remove, written into
/// `hybrid.toml` with its comments, with completion of the task names.
#[test]
fn schedule_commands_change_the_file_and_answer() {
    let toml = "# my comment\nprofile = \"vanilla\"\n";
    let (dir, mut server) = start("schedule", toml);
    step(&mut server);
    let empty = run(&mut server, "soul schedule", "scheduled");
    assert!(empty.contains("No tasks are scheduled"), "{empty}");
    let added = run(
        &mut server,
        "soul schedule add hello announce \"every 30m\" &6Hi",
        "Next",
    );
    assert!(
        added.contains("Scheduled hello") && added.contains("Next run: "),
        "{added}"
    );
    let file = fs::read_to_string(dir.join(HYBRID_FILE)).unwrap();
    assert!(
        file.starts_with(toml) && file.contains("[schedule.tasks.hello]"),
        "{file}"
    );
    let bad = run(
        &mut server,
        "soul schedule add x backup daily 25:00",
        "Invalid",
    );
    assert!(bad.contains("no time of day"), "{bad}");
    let twice = run(
        &mut server,
        "soul schedule add hello backup daily 04:00",
        "exists",
    );
    assert!(twice.contains("A task hello exists already"), "{twice}");
    let list = run(&mut server, "soul schedule list", "hello");
    assert!(list.contains("hello · announce · every 30m"), "{list}");
    assert!(list.contains("[run] [skip] [pause] [remove]"), "{list}");
    let skip = run(&mut server, "soul schedule skip hello", "skipped");
    assert!(skip.contains("The next run of hello is skipped"), "{skip}");
    let paused = run(&mut server, "soul schedule pause hello", "Paused");
    assert!(paused.contains("Paused hello"), "{paused}");
    assert!(
        fs::read_to_string(dir.join(HYBRID_FILE))
            .unwrap()
            .contains("paused = true")
    );
    let resumed = run(&mut server, "soul schedule resume hello", "Resumed");
    assert!(resumed.contains("Resumed hello"), "{resumed}");
    let ran = run(&mut server, "soul schedule run hello", "Ran");
    assert!(ran.contains("Ran hello"), "{ran}");
    let (tx, rx) = mpsc::channel();
    server.handle().run_global(move |s| {
        let _ = tx.send(crate::commands::console_suggestions(
            &s.global().parts(),
            &**s.frame(),
            "soul schedule run ",
        ));
    });
    step(&mut server);
    let (_, names) = rx.recv_timeout(Duration::from_secs(5)).expect("an answer");
    assert_eq!(names, ["hello"]);
    let removed = run(&mut server, "soul schedule remove hello", "Removed");
    assert!(removed.contains("Removed the task hello"), "{removed}");
    let file = fs::read_to_string(dir.join(HYBRID_FILE)).unwrap();
    assert!(file.starts_with(toml) && !file.contains("hello"), "{file}");
    let unknown = run(&mut server, "soul schedule run nope", "There is");
    assert!(
        unknown.contains("There is no scheduled task nope"),
        "{unknown}"
    );
    server.stop();
    drop(server);
    let _ = fs::remove_dir_all(&dir);
}

/// Runs a line with a silent source like a function line, with or without its prepared steps:
/// (successes, result sum).
fn run_silent(world: &mut ServerWorld, global: &Global, line: &str, prepare: bool) -> (i32, i32) {
    use hybrid_command_exec::WorldPorts;
    use hybrid_command_exec::engine::{Accumulator, Callback, Line};
    use hybrid_command_exec::prepared::Prepared;
    use std::sync::atomic::AtomicI32;
    let parts = global.parts();
    let (level, frame) = WorldPorts::level_and_frame(world);
    let source = hybrid_command_exec::functions::game_loop_sender(&parts, frame).unwrap();
    let parsed = parts
        .systems
        .commands()
        .parse_command(line, &source)
        .unwrap();
    let prepared = if prepare {
        Some(Arc::new(
            Prepared::of(&parsed).expect("the line is prepared"),
        ))
    } else {
        None
    };
    let successes = Arc::new(AtomicI32::new(0));
    let sum = Arc::new(Accumulator::default());
    let callback = Callback::chain(
        &Callback::Count(Arc::clone(&successes)),
        &Callback::Accumulate(Arc::clone(&sum)),
    );
    let mut env = hybrid_command_exec::Env {
        frame,
        level,
        global: &parts,
        world: crate::world::WorldId(0),
        others: hybrid_command_exec::OtherLevels::none(),
    };
    let mut engine = hybrid_command_exec::functions::new_engine(&parts, env.world);
    let line = Line {
        parsed: Arc::new(parsed),
        signed: None,
        prepared,
    };
    engine.queue_command(line, source, callback);
    engine.run(&mut env);
    (successes.load(Ordering::Relaxed), sum.sum())
}

#[test]
fn prepared_score_lines_run_like_the_interpreter() {
    // Each line runs once through the general path on objectives `i…` and once through its
    // prepared steps on objectives `p…`: same successes, results and scores afterwards. The
    // lines cover the fallbacks too (missing and read-only objectives, auto display names,
    // missing scores, division by zero, UUID names, `@s` without an entity).
    let (dir, mut server) = start("prepared", "profile = \"vanilla\"\n");
    let global = Arc::clone(&server.global);
    let world = match &mut server.worlds {
        Worlds::Sequential(worlds) => worlds[0].as_mut().unwrap(),
        Worlds::Parallel(_) => panic!("sequential worlds"),
    };
    let setup = [
        "scoreboard objectives add {o} dummy",
        "scoreboard objectives add {q} dummy",
        "scoreboard objectives add {r} health",
        "scoreboard objectives add {a} dummy",
        "scoreboard objectives modify {a} displayautoupdate true",
    ];
    for line in [
        "forceload add 0 0",
        "summon marker 1 70 1 {UUID:[I;0,0,0,10]}",
    ] {
        run_silent(world, &global, line, false);
    }
    let lines = [
        "scoreboard players set #a {o} 7",
        "scoreboard players set $b.c {o} -3",
        "scoreboard players add #a {o} 2147483647",
        "scoreboard players remove $b.c {o} 5",
        "scoreboard players add #new {q} 4",
        "scoreboard players set #a {r} 1",
        "scoreboard players set #a {a} 1",
        "scoreboard players set #a {missing} 1",
        "scoreboard players set 00000000-0000-0000-0000-000000000001 {o} 9",
        "scoreboard players get #a {o}",
        "scoreboard players get #none {o}",
        "scoreboard players get #a {missing}",
        "scoreboard players operation #x {q} = #a {o}",
        "scoreboard players operation #x {q} += $b.c {o}",
        "scoreboard players operation #x {q} -= #x {q}",
        "scoreboard players operation #a {o} *= $b.c {o}",
        "scoreboard players operation #a {o} /= $b.c {o}",
        "scoreboard players operation #a {o} %= #a {o}",
        "scoreboard players operation #a {o} /= #zero {q}",
        "scoreboard players operation #a {o} %= #zero {q}",
        "scoreboard players operation #y {o} < $b.c {o}",
        "scoreboard players operation #y {o} > #fresh {q}",
        "scoreboard players operation #a {r} = #a {o}",
        "scoreboard players operation #a {a} = #a {o}",
        "scoreboard players operation #a {o} = #a {missing}",
        "execute if score #a {o} matches ..0 run scoreboard players add #hits {q} 1",
        "execute unless score #a {o} matches 1.. run scoreboard players add #hits {q} 1",
        "execute if score #none {o} matches ..0 run scoreboard players add #hits {q} 1",
        "execute unless score #none {o} matches ..0 run scoreboard players add #hits {q} 1",
        "execute if score #a {o} < $b.c {o} run scoreboard players add #hits {q} 1",
        "execute if score #a {o} >= #a {o} run scoreboard players add #hits {q} 1",
        "execute if score #a {o} = #none {o} run scoreboard players add #hits {q} 1",
        "execute unless score #a {o} > #none {o} run scoreboard players add #hits {q} 1",
        "execute if score #a {missing} matches 0 run scoreboard players add #hits {q} 1",
        "execute store result score #s {q} run scoreboard players get #hits {q}",
        "execute store success score $st {o} run scoreboard players get #none {o}",
        "execute store result score #s {missing} run scoreboard players get #a {o}",
        "execute store result score #s {a} store success score #t {q} run scoreboard players get #a {o}",
        "execute if score #a {o} matches 0.. store result score #u {q} run scoreboard players add #u {q} 3",
        "execute as 00000000-0000-0000-0000-00000000000a run scoreboard players set @s {o} 5",
        "execute as 00000000-0000-0000-0000-00000000000a run scoreboard players add @s {o} 2",
        "execute as @e[type=marker] run scoreboard players operation @s {q} = @s {o}",
        "execute as 00000000-0000-0000-0000-00000000000a run scoreboard players operation #a {o} += @s {q}",
        "execute as 00000000-0000-0000-0000-00000000000a run scoreboard players get @s {o}",
        "execute as 00000000-0000-0000-0000-00000000000a if score @s {o} matches 7 run scoreboard players add #hits {q} 1",
        "execute as 00000000-0000-0000-0000-00000000000a if score @s {o} > #a {o} run scoreboard players add #hits {q} 1",
        "execute as 00000000-0000-0000-0000-00000000000a if score #a {o} <= @s {q} run scoreboard players add #hits {q} 1",
        "execute as 00000000-0000-0000-0000-00000000000a store result score @s {q} run scoreboard players get #a {o}",
        "execute as 00000000-0000-0000-0000-00000000000a store result score @s {a} run scoreboard players get #a {o}",
        "execute as 00000000-0000-0000-0000-00000000000a run scoreboard players set @s {a} 3",
        "scoreboard players add @s {o} 1",
        "execute store result score @s {q} run scoreboard players get #a {o}",
        "execute if score @s {o} matches 7 run scoreboard players add #hits {q} 1",
        "execute store result storage t:{o} v double 0.37 run scoreboard players get #a {o}",
        "execute store success storage t:{o} w.x[0] int 1 run scoreboard players get #none {o}",
        "execute store result storage t:{o} n byte 2 run scoreboard players get #hits {q}",
        "execute store result score #sv {q} run data get storage t:{o} v 1000",
        "execute store result score #sn {q} run data get storage t:{o} n",
    ];
    let mut results = [Vec::new(), Vec::new()];
    for (k, prefix) in ["i", "p"].into_iter().enumerate() {
        let fill = |line: &str| {
            ["o", "q", "r", "a", "missing"]
                .into_iter()
                .fold(line.to_owned(), |l, o| {
                    l.replace(&format!("{{{o}}}"), &format!("{prefix}{o}"))
                })
        };
        for line in setup {
            run_silent(world, &global, &fill(line), false);
        }
        for line in lines {
            let outcome = run_silent(world, &global, &fill(line), k == 1);
            results[k].push((line, outcome));
        }
    }
    assert_eq!(results[0], results[1]);
    let board = global.parts().systems.game.scoreboard();
    let mut scores = [Vec::new(), Vec::new()];
    for holder in board.holders() {
        for (objective, score) in board
            .scores_of(holder)
            .into_iter()
            .flat_map(hybrid_game::scoreboard::HolderScores::iter)
        {
            let k = usize::from(objective.starts_with('p'));
            scores[k].push((holder.to_owned(), objective[1..].to_owned(), score.value));
        }
    }
    for s in &mut scores {
        s.sort();
    }
    assert_ne!(scores[0].len(), 0);
    assert!(
        scores[1]
            .iter()
            .any(|(h, o, _)| h == "00000000-0000-0000-0000-00000000000a" && o == "q"),
        "the marker's scores: {:?}",
        scores[1]
    );
    assert_eq!(scores[0], scores[1]);
    drop(board);
    let _ = fs::remove_dir_all(&dir);
}
