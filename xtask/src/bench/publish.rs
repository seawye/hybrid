//! Publishing results and finding changes against the history.

use super::{
    Better, Ctx, HISTORY_MAX, REMOTE_RESULTS, RESULTS, SCENARIOS, Scenario, environment, median,
    num, report, servers, unreliable_result,
};
use crate::Result;
use crate::loadtest;
use serde_json::{Map, Value, json};
use servers::{SERVERS, display};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// `cargo xtask bench publish <time|latest|results.json>`: publishes a finished suite run: a
/// local results.json, or the run directory /opt/hybrid/bench/suite/<time>/ on the test
/// server (`latest`: the newest one). Runs from before `run.json` was stored there are put
/// together from the raw per-server files; their commit stays unknown.
pub(super) fn publish(root: &Path, source: &str) -> Result<()> {
    let local = Path::new(source);
    let run = if local.is_file() {
        crate::read_json(local)?
    } else {
        let host = loadtest::bench_host()?;
        let stamp = if source == "latest" {
            let out = loadtest::command_output(
                Command::new("ssh").args([&host, &format!("ls -1 {REMOTE_RESULTS}")]),
            )?;
            out.lines()
                .filter(|l| l.ends_with('Z'))
                .max()
                .ok_or("no suite runs on the test server")?
                .to_owned()
        } else if source.len() == 16 && source.ends_with('Z') && !source.contains('/') {
            source.to_owned()
        } else {
            return Err(format!(
                "{source}: neither a results.json nor a run time like 20261125T040943Z"
            ));
        };
        remote_run(&host, &stamp)?
    };
    if run["dirty"] == true {
        return Err("the run was made from a checkout with local changes".into());
    }
    publish_results(root, &run)
}

/// The run of a suite directory on the test server.
fn remote_run(host: &str, stamp: &str) -> Result<Value> {
    let dir = format!("{REMOTE_RESULTS}/{stamp}");
    let out = loadtest::command_output(Command::new("ssh").args([
        host,
        &format!("cd {dir} && for f in *.json; do printf '%s\\t' \"$f\"; cat \"$f\"; echo; done"),
    ]))?;
    let mut files = BTreeMap::new();
    for line in out.lines() {
        if let Some((name, text)) = line.split_once('\t') {
            let v: Value = serde_json::from_str(text).map_err(|e| format!("{dir}/{name}: {e}"))?;
            files.insert(name.trim_end_matches(".json").to_owned(), v);
        }
    }
    if let Some(run) = files.remove("run") {
        return Ok(run);
    }
    let mut scenarios = Map::new();
    let mut versions = BTreeMap::new();
    for scenario in SCENARIOS {
        let mut per_server = Map::new();
        for (server, _, _) in SERVERS {
            if let Some(r) = files.get(&format!("{}-{server}", scenario.name)) {
                if let Some(v) = r["version"].as_str() {
                    versions.insert((*server).to_owned(), v.to_owned());
                }
                per_server.insert((*server).to_owned(), r.clone());
            }
        }
        if !per_server.is_empty() {
            scenarios.insert(
                scenario.name.to_owned(),
                scenario_entry(scenario, stamp, &Value::Null, &per_server),
            );
        }
    }
    if scenarios.is_empty() {
        return Err(format!("no results in {dir}"));
    }
    let root = Path::new(".");
    let ctx = Ctx {
        host: host.to_owned(),
        root,
        bin_dir: root.to_path_buf(),
        versions,
        jars: BTreeMap::new(),
        hardware: Value::Null,
        limits: Value::Null,
        profile: loadtest::LIMITS.to_owned(),
    };
    Ok(json!({
        "suite": 1,
        "date": stamp,
        "commit": null,
        "code_commit": null,
        "dirty": false,
        "environment": environment(&ctx),
        "scenarios": scenarios,
    }))
}

/// The published entry of one scenario of a run.
pub(super) fn scenario_entry(
    scenario: &Scenario,
    stamp: &str,
    commit: &Value,
    results: &Map<String, Value>,
) -> Value {
    json!({
        "title": scenario.title,
        "what": scenario.what,
        "headline": {
            "label": scenario.headline.0,
            "unit": scenario.headline.1,
            "better": match scenario.headline.2 { Better::Lower => "lower", Better::Higher => "higher" },
        },
        "date": stamp,
        "commit": commit,
        "results": results,
    })
}

/// A number besides the headline that the history keeps and the regression check compares.
pub(super) struct Metric {
    pub(super) key: &'static str,
    pub(super) label: &'static str,
    pub(super) unit: &'static str,
    pub(super) better: Better,
    get: fn(&Value) -> Value,
}

impl Metric {
    /// The metric's value in a scenario result.
    pub(super) fn value(&self, r: &Value) -> Value {
        (self.get)(r)
    }
}

/// The extra metrics of a scenario (the headline is always compared too).
pub(super) fn metrics_of(name: &str) -> Vec<Metric> {
    let m = |key, label, unit, better, get| Metric {
        key,
        label,
        unit,
        better,
        get,
    };
    match name {
        "startup" => vec![
            m("cold_start_s", "cold start", "s", Better::Lower, |r| {
                r["cold_start_s"].clone()
            }),
            m("warm_start_s", "warm start", "s", Better::Lower, |r| {
                r["warm_start_s"].clone()
            }),
        ],
        "first-join" => vec![m(
            "restart_in_world_s",
            "first player after a restart",
            "s",
            Better::Lower,
            |r| r["restart"]["in_world_s"]["median"].clone(),
        )],
        "pregen" => vec![
            m(
                "cpu_ms_per_chunk",
                "CPU per chunk",
                "ms",
                Better::Lower,
                |r| r["cpu_ms_per_chunk"].clone(),
            ),
            m(
                "load_chunks_per_s",
                "loading from disk",
                "chunks/s",
                Better::Higher,
                |r| r["load_chunks_per_s"].clone(),
            ),
            m("peak_rss_mib", "peak RSS", "MiB", Better::Lower, |r| {
                r["peak_rss_mib"].clone()
            }),
        ],
        "chunks" => vec![
            m(
                "pregen_chunks_per_s_1",
                "chunks generated per second, 1 worker",
                "chunks/s",
                Better::Higher,
                |r| r["pregen_chunks_per_s_1"].clone(),
            ),
            m(
                "flight_load_chunks_per_s",
                "chunks loaded per second in fast flight",
                "chunks/s",
                Better::Higher,
                |r| r["flight_load_chunks_per_s"].clone(),
            ),
            m(
                "teleport_first_chunk_ms",
                "first chunk after a teleport",
                "ms",
                Better::Lower,
                |r| r["teleport_first_chunk_ms"].clone(),
            ),
            m(
                "teleport_full_view_ms",
                "whole view after a teleport",
                "ms",
                Better::Lower,
                |r| r["teleport_full_view_ms"].clone(),
            ),
        ],
        "save" => vec![m(
            "flight_mspt_p95",
            "MSPT p95 while flying",
            "ms",
            Better::Lower,
            |r| r["flight_mspt_p95"].clone(),
        )],
        "weak" => vec![
            m("idle_rss_mib", "idle RSS", "MiB", Better::Lower, |r| {
                r["idle_rss_mib"].clone()
            }),
            m(
                "player_rss_mib",
                "RSS with one player",
                "MiB",
                Better::Lower,
                |r| {
                    r["steps"]
                        .as_array()
                        .and_then(|s| s.last())
                        .map_or(Value::Null, |s| s["rss_mib"].clone())
                },
            ),
            m("teleports", "server teleports", "", Better::Lower, |r| {
                r["teleports"].clone()
            }),
        ],
        "redstone" | "mobs" | "farm" | "monsters" | "cramming" | "villagers" | "mobs-far"
        | "items" | "hoppers" | "smelters" | "tnt" | "fluids" | "light" => vec![
            m("mspt_p95", "MSPT p95", "ms", Better::Lower, |r| {
                r["mspt"]["p95"].clone()
            }),
            m("rss_mib", "RSS", "MiB", Better::Lower, |r| {
                r["rss_mib"].clone()
            }),
        ],
        _ => vec![
            m(
                "last_mspt_p95",
                "MSPT p95 at the last step",
                "ms",
                Better::Lower,
                // A last step that measured the load bots ([`loadtest::step_invalid`]) has
                // no server MSPT to compare.
                |r| {
                    r["steps"]
                        .as_array()
                        .and_then(|s| s.last())
                        .filter(|s| loadtest::step_invalid(s, None).is_none())
                        .map_or(Value::Null, |s| s["mspt"]["p95"].clone())
                },
            ),
            m(
                "last_rss_mib",
                "RSS at the last step",
                "MiB",
                Better::Lower,
                |r| {
                    r["steps"]
                        .as_array()
                        .and_then(|s| s.last())
                        .map_or(Value::Null, |s| s["rss_mib"].clone())
                },
            ),
        ],
    }
}

pub(super) fn publish_results(root: &Path, run: &Value) -> Result<()> {
    let dir = root.join(RESULTS);
    let stamp = run["date"].as_str().ok_or("the run has no date")?;
    let latest_path = dir.join("latest.json");
    let mut latest = crate::read_json(&latest_path).unwrap_or_else(|_| json!({ "scenarios": {} }));
    let series = &run["environment"]["series"];
    if latest["date"].is_string() && latest["environment"]["series"] != *series {
        return Err("cannot combine benchmark series with different Java heap settings".into());
    }
    if latest["date"].as_str().is_some_and(|d| d > stamp) {
        return Err(format!(
            "results of a newer run ({}) are already published",
            latest["date"]
        ));
    }
    for key in [
        "suite",
        "date",
        "commit",
        "code_commit",
        "hardware",
        "environment",
    ] {
        latest[key] = run[key].clone();
    }
    for (name, scenario) in run["scenarios"].as_object().into_iter().flatten() {
        let old = latest["scenarios"][name].take();
        let mut scenario = scenario.clone();
        // Servers of the scenario left out of this run keep their last result, marked with its
        // date; servers the scenario no longer runs drop out.
        let listed = SCENARIOS
            .iter()
            .find(|s| s.name == name)
            .map_or(&[][..], |s| s.servers);
        for (server, r) in old["results"].as_object().into_iter().flatten() {
            if scenario["results"].get(server).is_none() && listed.contains(&server.as_str()) {
                let mut r = r.clone();
                if r["measured"].is_null() {
                    r["measured"] = json!({ "date": old["date"], "commit": old["commit"] });
                }
                scenario["results"][server] = r;
            }
        }
        latest["scenarios"][name] = scenario;
    }
    let history_path = dir.join("history.json");
    let mut history = crate::read_json(&history_path)
        .ok()
        .and_then(|h| h.as_array().cloned())
        .unwrap_or_default();
    // Publishing a run again replaces its entry.
    history.retain(|h| h["date"].as_str() != Some(stamp));
    let mut headlines = Map::new();
    let mut metrics = Map::new();
    let mut overloaded = Vec::new();
    for (name, scenario) in run["scenarios"].as_object().into_iter().flatten() {
        let defs = metrics_of(name);
        let mut per_server_headline = Map::new();
        let mut per_server_metrics = Map::new();
        for (server, r) in scenario["results"].as_object().into_iter().flatten() {
            per_server_headline.insert(server.clone(), r["headline"].clone());
            if unreliable_result(r) {
                overloaded.push(json!(format!("{name}/{server}")));
            }
            let values: Map<String, Value> = defs
                .iter()
                .filter(|_| r["status"] != "unsupported" && r["status"] != "error")
                .map(|d| (d.key.to_owned(), (d.get)(r)))
                .filter(|(_, v)| v.is_number())
                .collect();
            if !values.is_empty() {
                per_server_metrics.insert(server.clone(), Value::Object(values));
            }
        }
        headlines.insert(name.clone(), Value::Object(per_server_headline));
        metrics.insert(name.clone(), Value::Object(per_server_metrics));
    }
    let mut entry = json!({
        "date": run["date"],
        "commit": run["code_commit"],
        "headline": headlines,
        "metrics": metrics,
    });
    if series.is_string() {
        entry["series"] = series.clone();
    }
    if let Some(b) = run["hardware"]["baseline"].as_str() {
        entry["baseline"] = json!(b);
    }
    if !overloaded.is_empty() {
        entry["unreliable"] = json!(overloaded);
    }
    history.push(entry);
    history.sort_by(|a, b| a["date"].as_str().cmp(&b["date"].as_str()));
    let skip = history.len().saturating_sub(HISTORY_MAX);
    let history: Vec<Value> = history.into_iter().skip(skip).collect();
    let pretty = |v: &Value| serde_json::to_string_pretty(v).map_err(|e| e.to_string());
    crate::write(&latest_path, &(pretty(&latest)? + "\n"))?;
    // The whole run, one compact line per scenario.
    let mut raw = format!(
        "{{\"suite\":{},\"date\":{},\"commit\":{},\"code_commit\":{},\"environment\":{},\"scenarios\":{{\n",
        run["suite"], run["date"], run["commit"], run["code_commit"], run["environment"]
    );
    let lines: Vec<String> = run["scenarios"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, sc)| format!("{}:{sc}", Value::String(name.clone())))
        .collect();
    raw.push_str(&lines.join(",\n"));
    raw.push_str("\n}}\n");
    crate::write(&dir.join("runs").join(format!("{stamp}.json")), &raw)?;
    // One line per run keeps the history diff small.
    let lines: Vec<String> = history
        .iter()
        .map(|h| serde_json::to_string(h).map_err(|e| e.to_string()))
        .collect::<Result<_>>()?;
    crate::write(&history_path, &format!("[\n{}\n]\n", lines.join(",\n")))?;
    report(root)
}

/// The hardware baseline of a history entry ("" for runs before the hardware was recorded):
/// only runs of the same baseline are compared or drawn as one line.
pub(super) fn baseline(h: &Value) -> &str {
    h["baseline"].as_str().unwrap_or("")
}

/// Whether the host was overloaded while the history entry measured this scenario and server.
pub(super) fn unreliable(h: &Value, name: &str, server: &str) -> bool {
    let key = format!("{name}/{server}");
    h["unreliable"]
        .as_array()
        .is_some_and(|a| a.iter().any(|v| v.as_str() == Some(key.as_str())))
}

/// The entries of the newest baseline (the history is sorted by date).
pub(super) fn current_baseline(history: &[Value]) -> &[Value] {
    let Some(newest) = history.last() else {
        return history;
    };
    let first = history
        .iter()
        .rposition(|h| baseline(h) != baseline(newest))
        .map_or(0, |i| i + 1);
    &history[first..]
}

/// A change of one metric of one server against the runs before that measured it.
pub(super) struct Change {
    /// A Hybrid server (else a reference server).
    pub(super) ours: bool,
    pub(super) regression: bool,
    pub(super) text: String,
}

/// How many of the newest reliable runs form the base a run is compared with (their median), so
/// that one outlying run (a noisy host, a broken build) does not become the base on its own.
pub(super) const BASE_RUNS: usize = 3;

/// The base of a comparison: the median of the newest [`BASE_RUNS`] values (newest first).
pub(super) fn comparison_base(past: &[f64]) -> Option<f64> {
    let mut v: Vec<f64> = past.iter().take(BASE_RUNS).copied().collect();
    v.sort_by(f64::total_cmp);
    match v.len() {
        0 => None,
        n if n % 2 == 0 => Some(v[n / 2 - 1].midpoint(v[n / 2])),
        n => Some(v[n / 2]),
    }
}

/// The smallest change of a value in `unit` that counts as more than noise.
pub(super) fn noise_floor(unit: &str) -> f64 {
    match unit {
        "ms" => 0.5,
        "s" => 0.3,
        "MiB" => 16.0,
        "%" => 2.0,
        _ => 0.0,
    }
}

/// Changes of the newest history entry against the runs before, beyond the noise: against
/// the median of the last [`BASE_RUNS`] reliable runs, at least 10 % (and a small absolute step
/// per unit), or 3 robust deviations of the last 10 runs where the metric is noisier than that.
/// Only runs of the same baseline on a quiet host serve as the base.
pub(super) fn changes(latest: &Value, history: &[Value]) -> Vec<Change> {
    let Some((newest, before)) = current_baseline(history).split_last() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for sc_def in SCENARIOS {
        let name = sc_def.name;
        let Some(sc) = latest["scenarios"].get(name) else {
            continue;
        };
        let title = sc["title"].as_str().unwrap_or(name);
        let mut defs = vec![(
            "headline",
            sc_def.headline.0,
            sc_def.headline.1,
            sc_def.headline.2,
        )];
        defs.extend(
            metrics_of(name)
                .into_iter()
                .map(|m| (m.key, m.label, m.unit, m.better)),
        );
        for (server, _, _) in SERVERS {
            let value_in = |h: &Value, key: &str| -> Option<f64> {
                if key == "headline" {
                    h["headline"][name][*server].as_f64()
                } else {
                    h["metrics"][name][*server][key].as_f64()
                }
            };
            let measured_now = newest["headline"][name].get(*server).is_some();
            if !measured_now {
                continue;
            }
            for &(key, label, unit, better) in &defs {
                let past: Vec<f64> = before
                    .iter()
                    .rev()
                    .filter(|h| !unreliable(h, name, server))
                    .filter_map(|h| value_in(h, key))
                    .take(10)
                    .collect();
                let Some(prev) = comparison_base(&past) else {
                    continue;
                };
                let Some(now) = value_in(newest, key) else {
                    if key == "headline" {
                        let status = sc["results"][*server]["status"]
                            .as_str()
                            .unwrap_or("no result");
                        out.push(Change {
                            ours: server.starts_with("hybrid"),
                            regression: true,
                            text: format!(
                                "{}, {title}: {label} was {} {unit}, now none ({status})",
                                display(server),
                                num(&json!(prev)),
                            ),
                        });
                    }
                    continue;
                };
                if prev == 0.0 {
                    continue;
                }
                let floor = noise_floor(unit);
                let mut threshold = 0.10;
                if past.len() >= 3 {
                    let med = median(past.clone()).unwrap_or(prev);
                    let mad = median(past.iter().map(|v| (v - med).abs()).collect()).unwrap_or(0.0);
                    if med != 0.0 {
                        threshold = f64::max(threshold, 3.0 * 1.4826 * mad / med.abs());
                    }
                }
                let delta = now - prev;
                if delta.abs() < floor || (delta / prev).abs() < threshold {
                    continue;
                }
                let worse = match better {
                    Better::Lower => delta > 0.0,
                    Better::Higher => delta < 0.0,
                };
                out.push(Change {
                    ours: server.starts_with("hybrid"),
                    regression: worse,
                    text: format!(
                        "{}, {title}: {label} {} → {} {unit} ({:+.0} %, noise threshold ±{:.0} %){}",
                        display(server),
                        num(&json!(prev)),
                        num(&json!(now)),
                        delta / prev * 100.0,
                        threshold * 100.0,
                        if unreliable(newest, name, server) {
                            " ⚠ host overloaded during this run"
                        } else {
                            ""
                        },
                    ),
                });
            }
        }
    }
    out
}
