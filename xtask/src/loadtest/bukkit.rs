//! Bukkit plugins in a load test (`--bukkit <jar>`, `--layer <dir>`, `--scenario plugin-writes`):
//! the jars go into the plugins directory of `hybrid@30901`, where the server sets up the
//! released Open Bukkit Layer itself (`plugins.openbukkit.auto-setup`; the test servers have a
//! Java runtime), or `--layer` installs a layer build as `plugins/openbukkit/` instead. The run
//! removes jars, layer and plugin data again.
//!
//! The scenario `plugin-writes` runs the layer's write-load plugin (`WriteLoad.jar` of the
//! layer build, `examples/writeload`) under survival bots: it writes from move, interact, place,
//! break and damage events, from a synchronous task and from an asynchronous task and an
//! overworld listener into the Nether. Every step records the plugin's callbacks and failed
//! writes per kind and the callback time (`plugin` in the step), from its `stats.json`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Map, Value, json};

use super::{Options, PLUGINS, Session, Target, command_output, round, ssh};
use crate::Result;

/// The steps of `--scenario plugin-writes` unless `--steps` sets them.
pub(super) const WRITES_STEPS: &[u64] = &[50, 100, 200];
/// The movement of `--scenario plugin-writes` unless `--movement` sets it: walking, placing and
/// breaking blocks, attacking mobs.
pub(super) const WRITES_MOVEMENT: &str = "survival";
/// The totals the write-load plugin keeps up to date (its data folder below `plugins/`).
const STATS: &str = "WriteLoad/stats.json";

/// The Bukkit part of a run.
#[derive(Debug, Default)]
pub(crate) struct Bukkit {
    pub(super) jars: Vec<PathBuf>,
    /// A layer build (the files of `plugins/openbukkit/`) instead of the released layer.
    pub(super) layer: Option<PathBuf>,
}

impl Bukkit {
    pub(super) fn is_empty(&self) -> bool {
        self.jars.is_empty()
    }

    /// Checks the files before anything runs; the rules the run needs.
    pub(super) fn check(&self) -> Result<Vec<(String, String)>> {
        for jar in &self.jars {
            if !jar.is_file() || jar.extension().is_none_or(|e| e != "jar") {
                return Err(format!("--bukkit {}: not a jar file", jar.display()));
            }
        }
        if let Some(layer) = &self.layer {
            if self.jars.is_empty() {
                return Err("--layer needs a Bukkit plugin (--bukkit <jar>)".into());
            }
            if !layer.join("plugin.toml").is_file() {
                return Err(format!(
                    "--layer {}: not a layer build (no plugin.toml)",
                    layer.display()
                ));
            }
        }
        let mut rules = Vec::new();
        if !self.jars.is_empty() {
            rules.push(("plugins.enabled".to_owned(), "true".to_owned()));
        }
        if self.layer.is_some() {
            // A layer build keeps its version: never replaced by the release.
            rules.push((
                "plugins.openbukkit.auto-update".to_owned(),
                "false".to_owned(),
            ));
        }
        Ok(rules)
    }

    /// What the run's results say about it.
    pub(super) fn info(&self) -> Value {
        json!({
            "jars": self.jars.iter().map(|j| j.display().to_string()).collect::<Vec<_>>(),
            "layer": self.layer.as_ref().map_or_else(
                || "released (auto-setup)".to_owned(),
                |l| l.display().to_string()
            ),
        })
    }

    /// Puts the jars (and the layer build) into the plugins directory; a layer an earlier run
    /// left behind goes first, so the released layer is set up anew without `--layer`.
    pub(super) fn install(&self, host: &str) -> Result<()> {
        ssh(
            host,
            &format!(
                "install -d -o hybrid -g hybrid {PLUGINS} && cd {PLUGINS} && rm -rf -- \
                 openbukkit .cache {}",
                self.names().join(" ")
            ),
        )?;
        for jar in &self.jars {
            let file = std::fs::File::open(jar).map_err(|e| format!("{}: {e}", jar.display()))?;
            let name = file_name(jar);
            crate::devenv::run(
                Command::new("ssh")
                    .args([
                        host,
                        &format!(
                            "cat > '{PLUGINS}/{name}' && chown hybrid:hybrid \
                             '{PLUGINS}/{name}'"
                        ),
                    ])
                    .stdin(Stdio::from(file)),
            )?;
        }
        if let Some(layer) = &self.layer {
            let tar = Command::new("tar")
                .arg("-C")
                .arg(layer)
                .args(["-cf", "-", "."])
                .stdout(Stdio::piped())
                .spawn()
                .map_err(|e| format!("tar: {e}"))?;
            let stdout = tar.stdout.ok_or("no tar output")?;
            crate::devenv::run(
                Command::new("ssh")
                    .args([
                        host,
                        &format!(
                            "install -d {PLUGINS}/openbukkit && tar -xf - --no-same-owner -C \
                             {PLUGINS}/openbukkit && chown -R hybrid:hybrid \
                             {PLUGINS}/openbukkit"
                        ),
                    ])
                    .stdin(Stdio::from(stdout)),
            )?;
        }
        Ok(())
    }

    /// Removes the jars, their data folders and the layer (with what auto-setup cached).
    pub(super) fn remove(&self, host: &str) {
        if self.is_empty() {
            return;
        }
        let script = format!(
            "cd {PLUGINS} && rm -rf -- openbukkit .cache {}",
            self.names().join(" ")
        );
        if let Err(e) = ssh(host, &script) {
            eprintln!("warning: cannot remove the Bukkit plugins from {PLUGINS}: {e}");
        }
    }

    /// The jar files and the data folders named like them (without `.jar`, and `WriteLoad`).
    fn names(&self) -> Vec<String> {
        let mut names = vec![format!("'{}'", STATS.split('/').next().unwrap_or_default())];
        for jar in &self.jars {
            let name = file_name(jar);
            names.push(format!("'{name}'"));
            names.push(format!("'{}'", name.trim_end_matches(".jar")));
        }
        names
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().replace('\'', ""))
        .unwrap_or_default()
}

/// The write-load plugin's totals now (`None` without the plugin or before its first write).
pub(super) fn stats(host: &str) -> Option<Value> {
    let text =
        command_output(Command::new("ssh").args([host, &format!("cat {PLUGINS}/{STATS}")])).ok()?;
    serde_json::from_str(&text).ok()
}

/// The plugin's work between two of its totals: per kind callbacks and writes per second, the
/// share of failed writes and the mean and largest callback time; over all callbacks the
/// callback time's p50 and p99 (log2 buckets: the bucket's upper end) and the most frequent
/// failure messages.
pub(super) fn step(a: &Value, b: &Value) -> Value {
    let seconds =
        (b["time_ms"].as_f64().unwrap_or(0.0) - a["time_ms"].as_f64().unwrap_or(0.0)) / 1000.0;
    if seconds <= 0.0 {
        return json!({ "error": "the plugin wrote no totals during the hold" });
    }
    let diff = |a: &Value, b: &Value| b.as_f64().unwrap_or(0.0) - a.as_f64().unwrap_or(0.0);
    let mut kinds = Map::new();
    let (mut calls, mut writes, mut errors, mut nanos) = (0.0, 0.0, 0.0, 0.0);
    for (name, kb) in b["kinds"].as_object().into_iter().flatten() {
        let ka = &a["kinds"][name];
        let (c, w, e, n) = (
            diff(&ka["calls"], &kb["calls"]),
            diff(&ka["writes"], &kb["writes"]),
            diff(&ka["errors"], &kb["errors"]),
            diff(&ka["ns"], &kb["ns"]),
        );
        (calls, writes, errors, nanos) = (calls + c, writes + w, errors + e, nanos + n);
        kinds.insert(
            name.clone(),
            json!({
                "calls_per_s": round(Some(c / seconds)),
                "writes_per_s": round(Some(w / seconds)),
                "failed_percent": round((w > 0.0).then(|| e * 100.0 / w)),
                "callback_us_mean": round((c > 0.0).then(|| n / c / 1000.0)),
                "callback_us_max_so_far": round(kb["max_ns"].as_f64().map(|m| m / 1000.0)),
            }),
        );
    }
    let buckets: Vec<f64> = b["hist_log2_ns"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, v)| diff(&a["hist_log2_ns"][i], v))
        .collect();
    let quantile = |q: f64| {
        let total: f64 = buckets.iter().sum();
        let mut seen = 0.0;
        buckets.iter().enumerate().find_map(|(i, n)| {
            seen += n;
            (total > 0.0 && seen >= total * q).then(|| 2f64.powi(i as i32 + 1) / 1000.0)
        })
    };
    let mut failures: Vec<(String, f64)> = b["errors"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(m, n)| (m.clone(), diff(&a["errors"][m], n)))
        .filter(|(_, n)| *n > 0.0)
        .collect();
    failures.sort_by(|x, y| y.1.total_cmp(&x.1));
    failures.truncate(5);
    json!({
        "seconds": round(Some(seconds)),
        "calls_per_s": round(Some(calls / seconds)),
        "writes_per_s": round(Some(writes / seconds)),
        "failed_percent": round((writes > 0.0).then(|| errors * 100.0 / writes)),
        "callback_us_mean": round((calls > 0.0).then(|| nanos / calls / 1000.0)),
        "callback_us_p50": round(quantile(0.5)),
        "callback_us_p99": round(quantile(0.99)),
        "callback_ms_per_s": round(Some(nanos / 1e6 / seconds)),
        "kinds": kinds,
        "failures": failures.into_iter().map(|(m, n)| json!({ "message": m, "count": n })).collect::<Vec<_>>(),
    })
}

/// Applies the scenario `name` to `o` (before the `--steps` and `--movement` defaults); the
/// movement.
pub(super) fn scenario<'a>(
    name: &str,
    o: &mut Options,
    steps_given: bool,
    step_movements: &mut Vec<Option<String>>,
    movement: Option<&'a str>,
) -> Result<Option<&'a str>> {
    if name != "plugin-writes" {
        return Err(format!("--scenario: unknown scenario {name:?}"));
    }
    if o.bukkit.is_empty() {
        return Err(
            "--scenario plugin-writes needs the write-load plugin: --bukkit <layer \
                    checkout>/build/dist/plugins/WriteLoad.jar (its scripts/build.sh)"
                .into(),
        );
    }
    if !steps_given {
        o.steps = WRITES_STEPS.to_vec();
        *step_movements = vec![None; o.steps.len()];
    }
    Ok(movement.or(Some(WRITES_MOVEMENT)))
}

/// The write-load plugin's totals when the run has Bukkit plugins on Hybrid.
pub(super) fn session_stats(o: &Options, session: &Session) -> Option<Value> {
    (session.target == Target::Hybrid && !o.bukkit.is_empty())
        .then(|| stats(&session.host))
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_takes_the_difference_of_the_totals() {
        let mut hist = vec![0; 64];
        let a = json!({"time_ms": 1000, "kinds": {"move": {"calls": 10, "writes": 10, "errors": 0, "ns": 10000, "max_ns": 5000}},
            "hist_log2_ns": hist, "errors": {}});
        hist[9] = 90; // 512..1023 ns
        hist[19] = 10; // ~0.5..1 ms
        let b = json!({"time_ms": 11000, "kinds": {"move": {"calls": 110, "writes": 210, "errors": 20, "ns": 1_010_000, "max_ns": 900_000}},
            "hist_log2_ns": hist, "errors": {"IllegalStateException: not allowed": 20}});
        let s = step(&a, &b);
        assert_eq!(s["calls_per_s"], json!(10.0));
        assert_eq!(s["failed_percent"], json!(10.0));
        assert_eq!(s["callback_us_mean"], json!(10.0));
        assert_eq!(s["callback_us_p50"], json!(1.02));
        assert_eq!(s["callback_us_p99"], json!(1048.58));
        assert_eq!(s["failures"][0]["count"], json!(20.0));
    }
}
