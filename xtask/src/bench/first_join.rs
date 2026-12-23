//! The `first-join` scenario: how long after its start a server has its first player in the
//! world. One player (`loadbot --first-join`) tries to join from before the start on, the same
//! client with the same view distance for every server.
//!
//! [`ROUNDS`] times: a start with a new world, then a restart of that world (the player comes
//! back to where it left). Every start gives the seconds from the start of the server's process
//! until [`TIMES`].

use super::{Ctx, median, reset};
use crate::Result;
use crate::loadtest::{Target, bench_cmd, bench_json, round, show};
use serde_json::{Map, Value, json};
use std::time::Duration;

const ROUNDS: usize = 5;
/// Between the player's leaving and the stop, and between the stop and the next start.
const PAUSE: Duration = Duration::from_secs(5);
/// What `hybrid-bench first-join` measures, in seconds.
pub(super) const TIMES: [&str; 4] = ["status_s", "done_s", "in_world_s", "full_view_s"];
/// The two kinds of start.
pub(super) const STARTS: [&str; 2] = ["new_world", "restart"];

/// [`super::Kind::FirstJoin`] on one server.
pub(super) fn first_join(
    ctx: &mut Ctx,
    server: &str,
    target: Target,
    profile: Option<&str>,
) -> Result<Value> {
    let expected = super::protocol(ctx.root)?;
    if target == Target::Hybrid {
        // A load test's rules drop-in would win over the bench's profile.
        crate::loadtest::clear_rules(&ctx.host)?;
    }
    let mut runs = Vec::new();
    for round in 1..=ROUNDS {
        let limits = ctx.profile.clone();
        reset(ctx, target.name(), &limits)?;
        for kind in STARTS {
            std::thread::sleep(PAUSE);
            let mut args = vec!["first-join", target.name()];
            args.extend(profile);
            let mut run = bench_json(&ctx.host, &args)?;
            super::measure::check_start(ctx, target, profile, &run)?;
            if run["protocol"].as_i64() != Some(expected) {
                return Err(format!(
                    "unsupported: speaks protocol {} ({}), the bots speak {expected}",
                    run["protocol"],
                    run["version"].as_str().unwrap_or("?"),
                ));
            }
            if !run["in_world_s"].is_number() || !run["done_s"].is_number() {
                return Err(format!("round {round}, {kind}: no complete start: {run}"));
            }
            println!(
                "   round {round} {kind}: server list {}, done {}, in the world {}, whole view {} s",
                show(&run["status_s"]),
                show(&run["done_s"]),
                show(&run["in_world_s"]),
                show(&run["full_view_s"]),
            );
            run["start"] = json!(kind);
            runs.push(run);
            std::thread::sleep(PAUSE);
            bench_cmd(&ctx.host, &["stop", target.name()])?;
        }
    }
    let first = &runs[0];
    if let Some(v) = first["version"].as_str() {
        ctx.versions.insert(server.to_owned(), v.to_owned());
    }
    let mut result = json!({
        "version": first["version"],
        "protocol": first["protocol"],
        "java_heap": first["java_heap"],
        "rounds": ROUNDS,
        "view_distance": 10,
    });
    for kind in STARTS {
        result[kind] = summary(&runs, kind);
    }
    result["runs"] = Value::Array(runs);
    Ok(result)
}

/// Median, lowest and highest of every time over the starts of one kind.
fn summary(runs: &[Value], kind: &str) -> Value {
    let mut out = Map::new();
    for time in TIMES {
        let values: Vec<f64> = runs
            .iter()
            .filter(|r| r["start"] == kind)
            .filter_map(|r| r[time].as_f64())
            .collect();
        let min = values.iter().copied().reduce(f64::min);
        let max = values.iter().copied().reduce(f64::max);
        out.insert(
            time.to_owned(),
            json!({"median": round(median(values)), "min": round(min), "max": round(max)}),
        );
    }
    Value::Object(out)
}
