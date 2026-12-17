//! Resumable replays (`--progress <file>`): the `sessions.jsonl` lines of a run so far, so
//! that a run killed at its time limit is continued by the next one instead of starting over.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;
use sha2::{Digest, Sha256};

fn checksum(identity: &str, results: &str) -> [u8; 32] {
    Sha256::new()
        .chain_update(identity)
        .chain_update(results)
        .finalize()
        .into()
}

/// The scenarios of a `--progress` file that need not run again: those found equal or not
/// comparable (not a resync), by name with their line.
pub(super) fn resumed(path: &Path) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    if let Ok(identity) = std::env::var("HYBRID_REPLAY_IDENTITY")
        && std::fs::read(path.with_extension("sha256")).ok().as_deref()
            != Some(checksum(&identity, &text).as_slice())
    {
        return BTreeMap::new();
    }
    text.lines()
        .filter_map(|line| {
            let v: Value = serde_json::from_str(line).ok()?;
            let done = v["resyncs"].as_u64() == Some(0)
                && matches!(v["result"].as_str(), Some("equal" | "not-comparable"));
            let name = v["scenario"].as_str().filter(|_| done)?;
            Some((name.to_owned(), line.to_owned()))
        })
        .collect()
}

/// Keeps the `sessions.jsonl` lines so far in the `--progress` file (written whole, then
/// renamed: a run killed while writing leaves the last complete one).
pub(super) fn save(path: Option<&Path>, results: &str) {
    let Some(path) = path else {
        return;
    };
    let tmp = path.with_extension("tmp");
    let write = || {
        std::fs::write(&tmp, results)?;
        if let Ok(identity) = std::env::var("HYBRID_REPLAY_IDENTITY") {
            std::fs::write(path.with_extension("sha256"), checksum(&identity, results))?;
        }
        std::fs::rename(&tmp, path)
    };
    if let Err(e) = write() {
        eprintln!("parity-fuzz: {}: {e}", path.display());
    }
}

/// How many of the resumed scenarios were found equal.
pub(super) fn equal(resumed: &BTreeMap<String, String>) -> u64 {
    resumed
        .values()
        .filter(|l| {
            serde_json::from_str::<Value>(l).is_ok_and(|v| v["result"].as_str() == Some("equal"))
        })
        .count() as u64
}
