//! Measuring scenarios: runs, repeats, startup, players and steps.

use super::{
    Ctx, Kind, Scenario, Step, built, commands, first_line, headline, median, pregen, protocol,
    save, servers,
};
use crate::Result;
use crate::loadtest::{
    self, BOTS_SATURATED_PERCENT, Options, Session, Target, bench_cmd, bench_json, install, round,
    show,
};
use serde_json::{Value, json};
use servers::target_of;
use std::process::{Command, Stdio};
use std::time::Duration;

/// At most this many runs more than asked for: they replace runs on an overloaded host or
/// settle a large spread between the runs.
const EXTRA_RUNS: usize = 2;
/// Repeated runs whose headlines differ by more than this share of their median (max − min) are
/// marked unreliable: the benchmark server (a VM on a shared host) did not hold still.
const MAX_DEVIATION_PERCENT: f64 = 30.0;

/// One run of a scenario on a server: the result with its limits, the host load during it and
/// the headline; the instance is stopped afterwards.
fn measure_once(ctx: &mut Ctx, scenario: &Scenario, server: &str) -> Value {
    ctx.limits = Value::Null;
    let before = loadtest::load_sample(&ctx.host);
    let mut result = match run_one(ctx, scenario, server) {
        Ok(r) => r,
        Err(e) => match e.strip_prefix("unsupported: ") {
            Some(why) => json!({ "status": "unsupported", "note": first_line(why) }),
            None => json!({ "status": "error", "note": first_line(&e) }),
        },
    };
    if result["status"].is_null() {
        result["status"] = json!("ok");
    }
    // Hybrid's rule profile, checked at every start (`start`): the gate compares a profile
    // variant only with a published result that was checked the same way.
    if result["status"] == "ok"
        && let Ok((Target::Hybrid, Some(profile))) = target_of(server)
    {
        result["profile"] = json!(profile);
    }
    result["limits"] = ctx.limits.take();
    result["load"] =
        loadtest::load_window(&before, &loadtest::load_sample(&ctx.host), &ctx.hardware);
    if result["load"]["unreliable"] == true {
        println!(
            "   host overloaded during the run (load {} per CPU, steal {} %): unreliable",
            result["load"]["host_load_per_cpu"], result["load"]["steal_percent"],
        );
    }
    if scenario.name == "join-storm" {
        result["bot_cpus"] = ctx.hardware["bots"]["cpus"].clone();
    }
    // A vanished JVM is a measurement error, unless it ended under the load of a ramp or of a
    // built scenario.
    if let Ok((target, _)) = target_of(server) {
        if !matches!(scenario.kind, Kind::Pregen) && small_java(ctx, target) {
            if let Err(e) = stop(ctx, target)
                && !reference_stop(&mut result, &e, matches!(scenario.kind, Kind::Built { .. }))
                && result["status"] != "error"
            {
                result["status"] = json!("error");
                result["note"] = json!(first_line(&e));
            }
        } else {
            let _ = bench_cmd(&ctx.host, &["stop", target.name()]);
        }
        if matches!(target, Target::Velocity | Target::HybridProxy) {
            let _ = bench_cmd(&ctx.host, &["stop", "hybrid"]);
        }
    }
    result["headline"] = headline(scenario, &result);
    println!(
        "   {}: {} {} ({})",
        scenario.headline.0,
        show(&result["headline"]),
        scenario.headline.1,
        result["status"].as_str().unwrap_or("?"),
    );
    result
}

/// The reason of a reference JVM's stop during a measurement (`oom-kill`, `exit-code (watchdog)`,
/// ...) in the error of `hybrid-bench stop <server> require-active`.
pub(super) fn stop_reason(error: &str) -> Option<String> {
    error
        .split_once("stopped during measurement: ")
        .map(|(_, reason)| first_line(reason))
}

/// [`stopped_under_load`] for any result, and for one that is already an error (its setup lost
/// the connection) only when the kernel killed the JVM for memory or its watchdog ended it
/// while a built scenario set up its load (summoning 4 000 animals): a start or configuration
/// error stays an error.
fn reference_stop(result: &mut Value, error: &str, built: bool) -> bool {
    if result["status"] == "error"
        && !(built
            && stop_reason(error)
                .is_some_and(|reason| reason == "oom-kill" || reason.ends_with("(watchdog)")))
    {
        return false;
    }
    stopped_under_load(result, error, built)
}

/// A reference JVM (Paper, Vanilla) that ended during a 1c1g ramp or a built scenario (`built`:
/// redstone, farm; killed for memory, stopped by its watchdog) reached its capacity there: the
/// result is `failed` with the reason (and the ramp's step) under `reference_stopped`, like a
/// server that stops answering its bots. False when a ramp measured no step, the scenario is no
/// load (startup) or the stop failed for another reason (the result stays an error).
fn stopped_under_load(result: &mut Value, error: &str, built: bool) -> bool {
    let Some(reason) = stop_reason(error) else {
        return false;
    };
    let reason = reason.as_str();
    let step = result["steps"].as_array().and_then(|steps| {
        steps
            .iter()
            .find(|s| s["server_stopped"] == true)
            .or(steps.last())
    });
    let (stopped, at) = match step {
        Some(step) => (
            json!({"reason": reason, "target": step["target"], "movement": step["movement"]}),
            format!(
                "the server stopped during the step with {} players ({}): {reason}",
                step["target"],
                step["movement"].as_str().unwrap_or("?")
            ),
        ),
        None if built => (
            json!({"reason": reason}),
            format!("the server stopped under the scenario's load: {reason}"),
        ),
        None => return false,
    };
    result["note"] = match result["note"].as_str() {
        Some(note) => json!(format!("{note}; {at}")),
        None => json!(at),
    };
    result["status"] = json!("failed");
    result["reference_stopped"] = stopped;
    true
}

/// The spread of headlines in percent of their median: (max − min) / median.
fn deviation_percent(headlines: &[f64]) -> Option<f64> {
    let med = median(headlines.to_vec())?;
    let (min, max) = headlines
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(*v), b.max(*v))
        });
    (med != 0.0).then(|| (max - min) / med.abs() * 100.0)
}

/// `repeat` runs of a scenario on a server on a quiet host. A run on an overloaded host (load or
/// steal, [`loadtest::load_window`]) is run again, and when 3 or more quiet runs differ by more
/// than [`MAX_DEVIATION_PERCENT`] more runs follow; both within [`EXTRA_RUNS`] extra runs. The
/// result is the quiet run with the median headline (all its numbers from one run); with more
/// than one run it records them under `repeats` and is `noisy` when the quiet runs still differ
/// too much.
pub(super) fn measure(ctx: &mut Ctx, scenario: &Scenario, server: &str, repeat: usize) -> Value {
    let mut runs: Vec<Value> = Vec::new();
    loop {
        let r = measure_once(ctx, scenario, server);
        if ctx.profile == "1c1g" && matches!(server, "paper" | "vanilla") && r["status"] == "error"
        {
            return r;
        }
        let failed = r["status"] != "ok";
        runs.push(r);
        let quiet_runs = runs
            .iter()
            .filter(|r| r["load"]["unreliable"] != true)
            .count();
        let quiet: Vec<f64> = runs
            .iter()
            .filter(|r| r["load"]["unreliable"] != true)
            .filter_map(|r| r["headline"].as_f64())
            .collect();
        if failed || runs.len() >= repeat + EXTRA_RUNS {
            break;
        }
        if quiet_runs >= repeat {
            let noisy = quiet.len() >= 3
                && deviation_percent(&quiet).is_some_and(|d| d > MAX_DEVIATION_PERCENT);
            if !noisy {
                break;
            }
            println!(
                "   the runs differ by {:.0} % (over {MAX_DEVIATION_PERCENT} %): one more run",
                deviation_percent(&quiet).unwrap_or(0.0)
            );
        } else if runs.last().is_some_and(|r| r["load"]["unreliable"] == true) {
            println!("   run again on a quiet host");
        }
    }
    summarize(scenario, runs)
}

fn summarize(scenario: &Scenario, mut runs: Vec<Value>) -> Value {
    let Kind::Weak { steps, .. } = &scenario.kind else {
        return select_run(scenario, runs);
    };
    // Preserve attempt order, including overloaded and incomplete runs, before median selection.
    let mut samples = Vec::with_capacity(runs.len());
    for (i, run) in runs.iter_mut().enumerate() {
        let mut phases = match run
            .as_object_mut()
            .and_then(|obj| obj.shift_remove("phases"))
        {
            Some(Value::Array(phases)) => phases,
            _ => Vec::new(),
        };
        for &(_, movement, _) in steps.iter().skip(phases.len()) {
            phases.push(json!({
                "movement": movement, "mspt": null, "tick_ns": null, "cpu_stat": null,
                "max_received_ms": null, "nr_periods": null, "nr_throttled": null, "throttled_usec": null,
            }));
        }
        for phase in &phases {
            println!(
                "   run {} {}: MSPT p99 {} max {} ms, throttled {} us",
                i + 1,
                phase["movement"].as_str().unwrap_or("-"),
                show(&phase["mspt"]["p99"]),
                show(&phase["mspt"]["max"]),
                show(&phase["throttled_usec"]),
            );
        }
        samples.push(json!({
            "run": i + 1, "status": run["status"], "load": run["load"],
            "max_mspt": run["max_mspt"], "phases": phases,
        }));
    }
    let mut result = select_run(scenario, runs);
    result["weak_runs"] = Value::Array(samples);
    result
}

fn select_run(scenario: &Scenario, mut runs: Vec<Value>) -> Value {
    if runs.len() == 1 {
        return runs.pop().unwrap_or(Value::Null);
    }
    let headlines: Vec<Value> = runs.iter().map(|r| r["headline"].clone()).collect();
    let mut quiet: Vec<(usize, f64)> = runs
        .iter()
        .enumerate()
        .filter(|(_, r)| r["load"]["unreliable"] != true)
        .filter_map(|(i, r)| r["headline"].as_f64().map(|h| (i, h)))
        .collect();
    quiet.sort_by(|a, b| a.1.total_cmp(&b.1));
    let values: Vec<f64> = quiet.iter().map(|(_, h)| *h).collect();
    let deviation = deviation_percent(&values);
    // The median quiet run; without one the last run (marked by its own load).
    let pick = quiet
        .get(quiet.len().saturating_sub(1) / 2)
        .map_or(runs.len() - 1, |(i, _)| *i);
    let mut result = runs.swap_remove(pick);
    let noisy = values.len() >= 2 && deviation.is_some_and(|d| d > MAX_DEVIATION_PERCENT);
    result["repeats"] = json!({
        "runs": headlines.len(),
        "headlines": headlines,
        "quiet_runs": values.len(),
        "deviation_percent": round(deviation),
        "noisy": noisy,
    });
    println!(
        "   {} runs ({} quiet, spread {} %): median {} {}{}",
        result["repeats"]["runs"],
        values.len(),
        show(&result["repeats"]["deviation_percent"]),
        show(&result["headline"]),
        scenario.headline.1,
        if noisy {
            ", unreliable: the runs differ too much"
        } else {
            ""
        },
    );
    result
}

/// Whether a result does not hold as a measurement: the host was overloaded during it, or its
/// repeated runs differed too much.
pub(super) fn unreliable_result(r: &Value) -> bool {
    r["load"]["unreliable"] == true || r["repeats"]["noisy"] == true
}

/// Builds and installs what the scenarios need.
pub(super) fn prepare(ctx: &Ctx, scenarios: &[&Scenario], deploy: bool) -> Result<()> {
    let mut build = vec![
        "build",
        "--locked",
        "--profile",
        "release-fast",
        "-p",
        "loadbot",
    ];
    if deploy {
        build.extend(["-p", "hybrid", "-p", "hybrid-proxy"]);
    }
    crate::devenv::run(crate::devenv::cargo(ctx.root).args(&build))?;
    install(&ctx.host, "loadbot", &ctx.bin_dir.join("loadbot"))?;
    if deploy && scenarios.iter().any(|s| matches!(s.kind, Kind::Pregen)) {
        crate::devenv::run(crate::devenv::cargo(ctx.root).args([
            "build",
            "--locked",
            "--profile",
            "release-fast",
            "-p",
            "hybrid-server",
            "--example",
            "chunk_bench",
        ]))?;
        install(
            &ctx.host,
            "chunk_bench",
            &ctx.bin_dir.join("examples/chunk_bench"),
        )?;
    }
    if !deploy {
        return Ok(());
    }
    install(&ctx.host, "hybrid-proxy", &ctx.bin_dir.join("hybrid-proxy"))?;
    let binary = ctx.bin_dir.join("hybrid");
    let file = std::fs::File::open(&binary).map_err(|e| format!("{}: {e}", binary.display()))?;
    crate::devenv::run(
        Command::new("ssh")
            .args([&ctx.host, "hybrid-deploy", "30901"])
            .stdin(Stdio::from(file)),
    )?;
    bench_cmd(&ctx.host, &["stop", "hybrid"]).map(drop)
}

fn run_one(ctx: &mut Ctx, scenario: &Scenario, server: &str) -> Result<Value> {
    let (target, profile) = target_of(server)?;
    match &scenario.kind {
        Kind::Startup => startup(ctx, server, target, profile),
        Kind::FirstJoin => super::first_join::first_join(ctx, server, target, profile),
        Kind::Players {
            steps,
            settle,
            hold,
        } => players(ctx, server, target, profile, steps, *settle, *hold),
        Kind::Built { setup, cycle } => built(ctx, server, target, *setup, *cycle),
        Kind::Pregen => pregen(ctx, target),
        Kind::Save => save(ctx, server, target),
        Kind::Chunks => super::chunks::chunks(ctx, server, target, profile),
        Kind::Weak {
            limits,
            steps,
            settle,
            hold,
        } => weak(ctx, server, target, limits, steps, *settle, *hold),
    }
}

/// [`Kind::Weak`]: the limits apply from the start; `reset` drops them again.
fn weak(
    ctx: &mut Ctx,
    server: &str,
    target: Target,
    limits: &str,
    steps: &[Step],
    settle: u64,
    hold: u64,
) -> Result<Value> {
    reset(ctx, target.name(), limits)?;
    let (_, profile) = target_of(server)?;
    let result = (|| {
        let started = start(ctx, target, profile)?;
        if let Some(v) = started["version"].as_str() {
            ctx.versions.insert(server.to_owned(), v.to_owned());
        }
        std::thread::sleep(Duration::from_secs(15));
        let idle = bench_json(&ctx.host, &["idle", target.name(), "30"])?;
        let mut o = options(steps, settle, hold);
        o.join_rate = 1.0;
        o.tick_samples = true;
        let mut session = Session::open(&ctx.host, target, &o, &[])?;
        let measured = loadtest::ramp(&o, &mut session);
        let phases = std::mem::take(&mut session.phases);
        session.close();
        let measured = match measured {
            Ok(steps) => steps,
            Err(e) => {
                return Ok(json!({"status": "error", "note": first_line(&e), "phases": phases}));
            }
        };
        let max_mspt = measured
            .iter()
            .filter_map(|s| s["mspt"]["max"].as_f64())
            .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
        let teleports: u64 = measured
            .iter()
            .filter_map(|s| s["bots"]["teleports"].as_u64())
            .sum();
        let bot_cpus = ctx.hardware["bots"]["cpus"].as_f64();
        let mut result = json!({
            "cpu_quota_percent": ctx.limits["cpu_quota_percent"],
            "memory_limit_mib": ctx.limits["memory_max_mib"],
            "start_s": started["ready_s"],
            "idle_rss_mib": idle["rss_mib"],
            "idle_cpu_percent": idle["cpu_percent"],
            "max_mspt": round(max_mspt),
            "phases": phases,
            "teleports": teleports,
            "steps": measured.iter().map(|s| compact_step(s, bot_cpus)).collect::<Vec<_>>(),
        });
        if measured.len() < o.steps.len() {
            result["status"] = json!("failed");
            result["note"] = json!("the bot did not stay online");
        }
        Ok(result)
    })();
    let _ = bench_cmd(&ctx.host, &["reset", target.name()]);
    result
}

/// Stops `name`, gives it a fresh world and the hardware profile `limits` for its next start;
/// keeps the profile for the result.
pub(super) fn reset(ctx: &mut Ctx, name: &str, limits: &str) -> Result<()> {
    bench_cmd(&ctx.host, &["reset", name])?;
    ctx.limits = bench_json(&ctx.host, &["limit", name, limits])?;
    Ok(())
}

/// `hybrid-bench start`; for Hybrid also checks that the server runs the rule profile
/// asked for: a run in another profile measures another configuration under this one's name
/// (#656: `hybrid-paper` rows that ran the `vanilla` profile).
pub(super) fn start(ctx: &mut Ctx, target: Target, profile: Option<&str>) -> Result<Value> {
    let started = start_with(&ctx.host, target, profile, &[])?;
    if matches!(target, Target::Paper | Target::Vanilla) {
        check_java(&mut ctx.limits, &started, &ctx.profile)?;
    }
    Ok(started)
}

fn check_java(limits: &mut Value, started: &Value, profile: &str) -> Result<()> {
    let heap = &started["java_heap"];
    // Older helpers do not report the command line. Never accept one for the new series.
    if heap.is_null() && profile != "1c1g" {
        return Ok(());
    }
    if profile == "1c1g" {
        limits["java_heap"] = heap.clone();
    }
    if heap != super::java_heap(profile) {
        return Err(format!("unexpected Java heap for {profile}: {heap}"));
    }
    if profile == "1c1g"
        && (limits["profile"] != profile || started["memory_max_bytes"] != "1073741824")
    {
        return Err("expected the 1c1g profile with a 1 GiB memory limit".into());
    }
    Ok(())
}

/// [`start`] with environment variables for this start of Hybrid (`NAME=value`).
pub(super) fn start_with(
    host: &str,
    target: Target,
    profile: Option<&str>,
    env: &[&str],
) -> Result<Value> {
    if target == Target::Hybrid {
        // A load test's rules drop-in sorts after the bench's profile drop-in and would win.
        crate::loadtest::clear_rules(host)?;
    }
    let mut args = vec!["start", target.name()];
    if profile.is_some() || !env.is_empty() {
        // `start` reads the environment after the profile.
        args.push(profile.unwrap_or("vanilla"));
        args.extend(env);
    }
    let started = bench_json(host, &args)?;
    check_profile(host, target, profile)?;
    Ok(started)
}

/// Whether Hybrid runs the rule profile asked for.
fn check_profile(host: &str, target: Target, profile: Option<&str>) -> Result<()> {
    if let (Target::Hybrid, Some(want)) = (target, profile) {
        let used = used_profile(host)?;
        if used != want {
            return Err(format!(
                "hybrid was asked for the {want} profile but runs the {used} profile"
            ));
        }
    }
    Ok(())
}

/// The checks of [`start`] for a server that `hybrid-bench` started another way (`started`:
/// what it printed).
pub(super) fn check_start(
    ctx: &mut Ctx,
    target: Target,
    profile: Option<&str>,
    started: &Value,
) -> Result<()> {
    check_profile(&ctx.host, target, profile)?;
    if matches!(target, Target::Paper | Target::Vanilla) {
        check_java(&mut ctx.limits, started, &ctx.profile)?;
    }
    Ok(())
}

/// The rule profile the running hybrid@30901 logged at this start ("Using profile <name>",
/// written before the port opens; a few retries in case the log line is still on its way).
fn used_profile(host: &str) -> Result<String> {
    const UNIT: &str = "hybrid@30901";
    let script = format!(
        "journalctl -o cat _SYSTEMD_INVOCATION_ID=$(systemctl show -p InvocationID --value {UNIT}) \
         | grep -o -m1 'Using profile [a-z]*' || true"
    );
    for _ in 0..10 {
        let out = loadtest::command_output(Command::new("ssh").args([host, &script]))?;
        if let Some(name) = out.trim().strip_prefix("Using profile ") {
            return Ok(name.to_owned());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Err(format!(
        "{UNIT} logged no \"Using profile\" line at this start: cannot check its rule profile"
    ))
}

/// Fresh world, then start; records the version. With a proxy target the backend is
/// Hybrid on 30901.
pub(super) fn fresh_start(
    ctx: &mut Ctx,
    server: &str,
    target: Target,
    profile: Option<&str>,
) -> Result<Value> {
    let proxy = matches!(target, Target::Velocity | Target::HybridProxy);
    if proxy {
        let limits = ctx.profile.clone();
        reset(ctx, "hybrid", &limits)?;
        bench_json(&ctx.host, &["start", "hybrid", "vanilla"])?;
    }
    let limits = ctx.profile.clone();
    reset(ctx, target.name(), &limits)?;
    let started = start(ctx, target, profile)?;
    if let Some(v) = started["version"].as_str() {
        ctx.versions.insert(server.to_owned(), v.to_owned());
    }
    let expected = protocol(ctx.root)?;
    if !proxy && started["protocol"].as_i64() != Some(expected) {
        return Err(format!(
            "unsupported: speaks protocol {} ({}), the bots speak {expected}",
            started["protocol"],
            started["version"].as_str().unwrap_or("?"),
        ));
    }
    // Velocity answers a status ping of an unknown client with the newest protocol it knows;
    // an older one refuses every bot (outdated_client) and the ramp only ends at 0 players.
    if matches!(target, Target::Velocity)
        && started["protocol"].as_i64().is_none_or(|p| p < expected)
    {
        return Err(format!(
            "unsupported: Velocity knows protocols up to {}, the bots speak {expected}: pin a \
             newer VELOCITY_JAR in scripts/bench/references.env and provision the host",
            started["protocol"],
        ));
    }
    Ok(started)
}

/// Before the first scenario: the jars of the Java reference servers among `servers` (Vanilla,
/// Paper) must speak the bots' protocol, read from the jars without starting them. Fails the
/// whole run when one does not: measured against an older Minecraft version, every scenario of
/// that server would only end as unsupported. Keeps each jar's name, version and release
/// channel for the published environment.
pub(super) fn check_references(ctx: &mut Ctx, servers: &[&str]) -> Result<()> {
    let expected = protocol(ctx.root)?;
    let mut wrong = Vec::new();
    for server in servers {
        let (target, _) = target_of(server)?;
        if !matches!(target, Target::Paper | Target::Vanilla) {
            continue;
        }
        let jar = bench_json(&ctx.host, &["jar", target.name()]).map_err(|e| {
            format!("{server}: cannot read its jar ({e}); check the benchmark host")
        })?;
        let name = jar["jar"].as_str().unwrap_or("?").to_owned();
        println!(
            "{server}: {name}, Minecraft {}, protocol {}",
            jar["version"].as_str().unwrap_or("?"),
            jar["protocol"]
        );
        if jar["protocol"].as_i64() != Some(expected) {
            wrong.push(format!(
                "{server}: {name} speaks protocol {} (Minecraft {}), the bots speak {expected}",
                jar["protocol"],
                jar["version"].as_str().unwrap_or("?"),
            ));
        }
        ctx.jars.insert((*server).to_owned(), jar);
    }
    if wrong.is_empty() {
        return Ok(());
    }
    Err(format!(
        "the comparison servers on {} do not match the pinned Minecraft version \
         (data/vanilla/version.toml):\n- {}\nPin Paper with `cargo xtask bench pins` (Vanilla \
         follows data/vanilla/version.toml), then update the benchmark host.",
        ctx.host,
        wrong.join("\n- ")
    ))
}

fn small_java(ctx: &Ctx, target: Target) -> bool {
    ctx.profile == "1c1g" && matches!(target, Target::Paper | Target::Vanilla)
}

fn stop(ctx: &Ctx, target: Target) -> Result<String> {
    if small_java(ctx, target) {
        bench_cmd(&ctx.host, &["stop", target.name(), "require-active"])
    } else {
        bench_cmd(&ctx.host, &["stop", target.name()])
    }
}

fn startup(ctx: &mut Ctx, server: &str, target: Target, profile: Option<&str>) -> Result<Value> {
    let cold = fresh_start(ctx, server, target, profile)?;
    std::thread::sleep(Duration::from_secs(20));
    stop(ctx, target)?;
    let warm = start(ctx, target, profile)?;
    std::thread::sleep(Duration::from_secs(30));
    let idle = bench_json(&ctx.host, &["idle", target.name(), "30"])?;
    Ok(json!({
        "version": cold["version"],
        "protocol": cold["protocol"],
        "cold_start_s": cold["ready_s"],
        "warm_start_s": warm["ready_s"],
        "idle_rss_mib": idle["rss_mib"],
        "idle_cpu_percent": idle["cpu_percent"],
    }))
}

pub(super) fn options(steps: &[Step], settle: u64, hold: u64) -> Options {
    Options {
        targets: Vec::new(),
        steps: steps.iter().map(|s| s.0).collect(),
        movements: steps.iter().map(|s| s.1.to_owned()).collect(),
        rates: steps.iter().map(|s| s.2).collect(),
        tick_samples: false,
        hold: Duration::from_secs(hold),
        settle: Duration::from_secs(settle),
        join_rate: 20.0,
        chat_interval: 0.0,
        chat_mix: false,
        view_distance: 10,
        profile: "release-fast",
        limits: loadtest::LIMITS.to_owned(),
        deploy: false,
        gate: false,
        binary: None,
        plugins: Vec::new(),
        bukkit: loadtest::Bukkit::default(),
        fresh_players: false,
        fresh_world: false,
        rules: Vec::new(),
    }
}

fn players(
    ctx: &mut Ctx,
    server: &str,
    target: Target,
    profile: Option<&str>,
    steps: &[Step],
    settle: u64,
    hold: u64,
) -> Result<Value> {
    fresh_start(ctx, server, target, profile)?;
    if steps.iter().any(|s| fast_movement(s.1))
        && !matches!(target, Target::Velocity | Target::HybridProxy)
    {
        // Fast flight is not a cheat here: no server teleports the bots back. A server
        // without the rule flies them anyway or rejects; the teleports column shows it.
        let _ = commands(
            &ctx.host,
            target,
            &["gamerule player_movement_check false".to_owned()],
        )?;
    }
    let o = options(steps, settle, hold);
    let mut session = Session::open(&ctx.host, target, &o, &[])?;
    let measured = loadtest::ramp(&o, &mut session);
    session.close();
    let measured = measured?;
    let last = measured.last().cloned().unwrap_or_default();
    let wanted = *o.steps.last().unwrap_or(&0);
    let reached = last["players"].as_u64().unwrap_or(0);
    let bot_cpus = ctx.hardware["bots"]["cpus"].as_f64();
    let mut result = json!({
        "max_players_under_50ms": loadtest::max_players_under(&measured, 50.0, bot_cpus),
        "steps": measured.iter().map(|s| compact_step(s, bot_cpus)).collect::<Vec<_>>(),
    });
    if measured.len() < o.steps.len() || reached * 100 < wanted * 95 {
        let failed_at = o
            .steps
            .get(measured.len().saturating_sub(1))
            .copied()
            .unwrap_or(0);
        // The most players the step had online, not those left at its end (a server that
        // crashed or dropped them has none left).
        let peak = last["peak_players"].as_u64().unwrap_or(reached);
        // The steps before stand when the load generator was the limit: the server did not fail.
        if let Some(why) = generator_limit(&last, bot_cpus) {
            result["note"] = json!(format!(
                "ramp ended at {failed_at} players ({peak} online): {why}, a limit of the \
                 benchmark machine, not of the server"
            ));
        } else {
            let stopped = if last["server_stopped"] == true {
                ", then the server stopped"
            } else {
                ""
            };
            result["status"] = json!("failed");
            result["note"] = json!(format!(
                "failed at {failed_at} players ({peak} online{stopped})"
            ));
        }
    }
    Ok(result)
}

/// Whether bots with the movement `spec` move faster than Vanilla's movement check allows:
/// fast flight and hops.
fn fast_movement(spec: &str) -> bool {
    let mode = spec.split(':').next().unwrap_or_default();
    matches!(
        mode,
        "straight" | "spread" | "zigzag" | "circle" | "backforth" | "glide" | "hop" | "mix"
    )
}

/// Why a step that was not reached measured the load generator instead of the server: its load
/// bot ended, or the bots used (almost) all of their `bot_cpus` CPUs while it ramped or held.
/// A server that stopped failed whatever the bots did, and so did one that refused or timed out
/// logins: busy bots there are a symptom of the overloaded server (resent movement, corrections),
/// not the reason the ramp ended.
fn generator_limit(step: &Value, bot_cpus: Option<f64>) -> Option<String> {
    if step["server_stopped"] == true {
        return None;
    }
    if let Some(status) = step["bots_ended"].as_str() {
        return Some(format!("the load bot ended ({status})"));
    }
    if step["bots"]["failed"].as_u64().unwrap_or(0) > 0 {
        return None;
    }
    if let Some(why) = step["bots_saturated"].as_str() {
        return Some(why.to_owned());
    }
    let cpus = bot_cpus.filter(|c| *c > 0.0)?;
    let busiest = [&step["ramp_bots_cpu_percent"], &step["bots"]["cpu_percent"]]
        .iter()
        .filter_map(|c| c.as_f64())
        .reduce(f64::max)?;
    (busiest >= BOTS_SATURATED_PERCENT * cpus)
        .then(|| format!("the load bots used {busiest:.0} % of their {cpus} CPUs"))
}

/// The step metrics kept in the published results; `invalid` says why the step measured the
/// load bots instead of the server ([`loadtest::step_invalid`]).
fn compact_step(step: &Value, bot_cpus: Option<f64>) -> Value {
    let pick = |path: &[&str]| {
        let mut v = step;
        for p in path {
            v = &v[*p];
        }
        v.clone()
    };
    let mut compact = json!({
        "target": step["target"],
        "players": step["players"],
        "movement": step["movement"],
        "ramp_s": step["ramp_s"],
        "ramp_mspt_max": step["ramp_mspt_max"],
        "mspt": {
            "mean": pick(&["mspt", "mean"]),
            "p50": pick(&["mspt", "p50"]),
            "p95": pick(&["mspt", "p95"]),
            "p99": pick(&["mspt", "p99"]),
            "max": pick(&["mspt", "max"]),
        },
        "rss_mib": pick(&["server", "rss_mib"]),
        "rss_net_per_player_kib": pick(&["server", "rss_net_per_player_kib"]),
        "cpu_percent": pick(&["server", "cpu_percent"]),
        "net_tx_mbps": pick(&["server", "net_tx_mbps"]),
        "in_kbps_per_bot": pick(&["bots", "in_kbps_per_bot"]),
        "join_ms_p95": pick(&["bots", "join_ms_p95"]),
        "rtt_ms_p95": pick(&["bots", "rtt_ms_p95"]),
        "chunks_per_s_per_bot": pick(&["bots", "chunks_per_s_per_bot"]),
        "near_missing_percent": pick(&["bots", "near_missing_percent"]),
        "full_view_ms_p50": pick(&["bots", "full_view_ms_p50"]),
        "full_view_ms_p95": pick(&["bots", "full_view_ms_p95"]),
        "chunk_ms_p50": pick(&["bots", "chunk_ms_p50"]),
        "chunk_ms_p95": pick(&["bots", "chunk_ms_p95"]),
        "chunks_missed_percent": pick(&["bots", "chunks_missed_percent"]),
        "flight_blocks_per_s_per_bot": pick(&["bots", "flight_blocks_per_s_per_bot"]),
        "stalled_percent": pick(&["bots", "stalled_percent"]),
        "teleports": pick(&["bots", "teleports"]),
        "chunks_duplicate_percent": pick(&["bots", "chunks_duplicate_percent"]),
        "chunks_short_lived_percent": pick(&["bots", "chunks_short_lived_percent"]),
        "chunks_out_of_order_percent": pick(&["bots", "chunks_out_of_order_percent"]),
        "hop_ms_p50": pick(&["bots", "hop_ms_p50"]),
        "hop_ms_p95": pick(&["bots", "hop_ms_p95"]),
        // Hybrid only: its chunk work for nothing in the step.
        "chunk_work": pick(&["server", "chunk_work"]),
        // Server CPU per chunk the bots received: steadier than wall time on a busy machine.
        "cpu_ms_per_chunk": match (step["server"]["cpu_percent"].as_f64(), step["bots"]["chunks_per_s"].as_f64()) {
            (Some(cpu), Some(chunks)) if chunks > 0.0 => round(Some(cpu * 10.0 / chunks)),
            _ => Value::Null,
        },
        // The same per chunk that was of use (not sent twice, not gone again within a second).
        "cpu_ms_per_useful_chunk": match (step["server"]["cpu_percent"].as_f64(), step["bots"]["useful_chunks_per_s"].as_f64()) {
            (Some(cpu), Some(chunks)) if chunks > 0.0 => round(Some(cpu * 10.0 / chunks)),
            _ => Value::Null,
        },
        "failed": pick(&["bots", "failed"]),
        "disconnected": pick(&["bots", "disconnected"]),
        "peak_players": step["peak_players"],
        "server_stopped": step["server_stopped"],
        // The load bot's own CPU and why bots failed or were dropped: whether a step measured
        // the server or the load generator.
        "bots_cpu_percent": pick(&["bots", "cpu_percent"]),
        "ramp_bots_cpu_percent": step["ramp_bots_cpu_percent"],
        "bots_ended": step["bots_ended"],
        "bots_saturated": step["bots_saturated"],
        "invalid": loadtest::step_invalid(step, bot_cpus),
        "errors": step["errors"],
    });
    compact["ramp_complete"] = step["ramp_complete"].clone();
    compact
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_heap_follows_the_profile_on_every_start() {
        let mut limits = json!({"profile": "1c1g"});
        let mut started =
            json!({"java_heap": "-Xms256M -Xmx640M", "memory_max_bytes": "1073741824"});
        assert!(check_java(&mut limits, &Value::Null, "1c1g").is_err());
        assert!(check_java(&mut limits, &started, "1c1g").is_ok());
        assert_eq!(limits["java_heap"], started["java_heap"]);
        started["memory_max_bytes"] = json!("8589934592");
        assert!(check_java(&mut limits, &started, "1c1g").is_err());
        limits["profile"] = json!("4c8g");
        assert!(check_java(&mut limits, &started, "4c8g").is_err());
        started["java_heap"] = json!("-Xms1G -Xmx6G");
        assert!(check_java(&mut limits, &started, "4c8g").is_ok());
        assert!(check_java(&mut limits, &started, "1c1g").is_err());
    }

    #[test]
    fn a_reference_stopped_under_load_failed_at_its_step() {
        let error = "\"ssh\" \"local\" \"hybrid-bench 'stop' 'paper' 'require-active'\" failed: \
                     paper-loadtest.service stopped during measurement: oom-kill";
        let mut r = json!({"status": "failed", "note": "failed at 50 players", "steps": [
            {"target": 50, "movement": "straight:21.6", "server_stopped": false},
            {"target": 50, "movement": "straight:elytra", "server_stopped": true}
        ]});
        assert!(stopped_under_load(&mut r, error, false));
        assert_eq!(r["status"], "failed");
        assert_eq!(
            r["reference_stopped"],
            json!({"reason": "oom-kill", "target": 50, "movement": "straight:elytra"})
        );
        assert!(
            r["note"]
                .as_str()
                .unwrap()
                .ends_with("(straight:elytra): oom-kill")
        );
        let mut ok = json!({"status": "ok", "steps": [{"target": 100, "movement": "random"}]});
        assert!(stopped_under_load(&mut ok, error, false));
        assert_eq!(ok["reference_stopped"]["target"], 100);
        let mut startup = json!({"status": "ok"});
        assert!(!stopped_under_load(&mut startup, error, false));
        assert!(!stopped_under_load(
            &mut r,
            "ssh: connection refused",
            false
        ));
        // Redstone and farm have no steps: the built scenario itself is the load.
        let mut redstone = json!({"status": "ok", "commands": 466});
        assert!(stopped_under_load(&mut redstone, error, true));
        assert_eq!(redstone["status"], "failed");
        assert_eq!(redstone["reference_stopped"], json!({"reason": "oom-kill"}));
        assert!(!stopped_under_load(
            &mut startup,
            "ssh: connection refused",
            true
        ));
        // The farm's setup lost RCON because the JVM was killed for memory meanwhile.
        let mut farm = json!({"status": "error", "note": "ssh: Broken pipe (os error 32)"});
        assert!(!reference_stop(&mut farm, error, false));
        assert!(!reference_stop(
            &mut farm,
            &error.replace("oom-kill", "exit-code"),
            true
        ));
        assert_eq!(farm["status"], "error");
        assert!(reference_stop(&mut farm, error, true));
        assert_eq!(farm["status"], "failed");
        assert_eq!(farm["reference_stopped"], json!({"reason": "oom-kill"}));
        assert!(
            farm["note"]
                .as_str()
                .unwrap()
                .starts_with("ssh: Broken pipe")
        );
    }

    #[test]
    fn weak_preserves_spikes_outside_the_median_run() {
        let scenario = super::super::SCENARIOS
            .iter()
            .find(|s| s.name == "weak")
            .unwrap();
        let mut spike = json!({
            "status": "ok", "max_mspt": 12.43, "headline": 12.43,
            "phases": [
                {"movement": "straight:sprint", "mspt": {"max": 7.0}},
                {"movement": "straight:10", "mspt": {"max": 12.43, "p99": 6.2},
                 "tick_ns": [6200000, 12430000], "throttled_usec": 0}
            ]
        });
        let single = summarize(scenario, vec![spike.clone()]);
        assert!(single.get("repeats").is_none());
        assert_eq!(single["weak_runs"][0]["phases"], spike["phases"]);
        spike["load"] = json!({"unreliable": true});
        let quiet = json!({"status": "ok", "max_mspt": 8.5, "headline": 8.5});
        let result = summarize(scenario, vec![spike.clone(), quiet]);
        assert_eq!(result["headline"], 8.5);
        assert_eq!(result["repeats"]["headlines"], json!([12.43, 8.5]));
        assert_eq!(result["repeats"]["quiet_runs"], 1);
        assert_eq!(result["weak_runs"][0]["phases"], spike["phases"]);
        assert_eq!(
            result["weak_runs"][1]["phases"][1]["movement"],
            "straight:10"
        );
        assert!(result["weak_runs"][1]["phases"][1]["throttled_usec"].is_null());
    }
}
