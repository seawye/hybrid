//! Hybrid's chunk work for nothing per load test step: its `hybrid status` counters at
//! the start and the end of the hold window.

use std::process::Command;

use serde_json::{Value, json};

use super::{COMMAND_TIMEOUT_S, Target, bench_json, command_output, round};

/// The phrases of the counters in Hybrid's `hybrid status` line `Chunk work since start:
/// ...`, in [`ChunkWork`] order.
const CHUNK_WORK: [&str; 6] = [
    "made full",
    "skipped or cancelled",
    "finished unneeded",
    "unloaded before full",
    "full unloaded unsent",
    "loaded again",
];

/// Hybrid's chunk work counters since its start (see [`CHUNK_WORK`]).
pub(super) type ChunkWork = [u64; 6];

/// Hybrid's chunk work counters now: `hybrid status` on its console, its line read back
/// from the server's journal. `None` for the other servers and when the line did not come.
pub(super) fn now(host: &str, target: Target) -> Option<ChunkWork> {
    if target != Target::Hybrid {
        return None;
    }
    let timeout = COMMAND_TIMEOUT_S.to_string();
    bench_json(
        host,
        &[
            "timed",
            target.name(),
            &timeout,
            "Chunk work since start",
            "hybrid",
            "status",
        ],
    )
    .ok()?;
    let out = command_output(Command::new("ssh").args([
        host,
        &format!(
            "journalctl -q -u {} -o cat -n 2000 | grep 'Chunk work since start' | tail -n 1",
            target.unit()
        ),
    ]))
    .ok()?;
    parse_chunk_work(&out)
}

/// The counters of a `Chunk work since start: 1 234 made full, 5 skipped or cancelled, ...`
/// line: the number (digits, any thousands separators) before each phrase of [`CHUNK_WORK`].
fn parse_chunk_work(line: &str) -> Option<ChunkWork> {
    let (_, rest) = line.split_once("Chunk work since start:")?;
    let mut work = [0; 6];
    let mut items = rest.split(", ");
    for (slot, phrase) in work.iter_mut().zip(CHUNK_WORK) {
        let (number, _) = items.next()?.split_once(phrase)?;
        let digits: String = number.chars().filter(char::is_ascii_digit).collect();
        *slot = digits.parse().ok()?;
    }
    Some(work)
}

/// The chunk work of one step from the counters at its start and end: the counts, the share of
/// chunks made full whose work was for nothing (jobs finished unneeded, full chunks unloaded
/// unsent) and the share loaded again within seconds of their unload (churn).
pub(super) fn step(start: &ChunkWork, end: &ChunkWork) -> Value {
    let d: Vec<u64> = end
        .iter()
        .zip(start)
        .map(|(e, s)| e.saturating_sub(*s))
        .collect();
    let made_full = d[0];
    let per_full = |n: u64| round((made_full > 0).then(|| n as f64 * 100.0 / made_full as f64));
    json!({
        "made_full": made_full,
        "skipped_or_cancelled": d[1],
        "finished_unneeded": d[2],
        "unloaded_before_full": d[3],
        "unloaded_unsent": d[4],
        "reloaded": d[5],
        "wasted_percent": per_full(d[2] + d[4]),
        "reloaded_percent": per_full(d[5]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_work_line_is_parsed() {
        let line = "[12:00:01 INFO]: Chunk work since start: 12,345 made full, 6 skipped or \
                    cancelled, 7 finished unneeded, 1,008 unloaded before full, 9 full unloaded \
                    unsent, 10 loaded again within 10 s";
        assert_eq!(parse_chunk_work(line), Some([12_345, 6, 7, 1008, 9, 10]));
        assert_eq!(parse_chunk_work("Hybrid status"), None);
    }
}
