//! The host lock check, part of `cargo xtask lints`: the plugin host's locks are checked locks.
//!
//! Plugin code must never run while the host holds a lock (it may call back into the locked
//! system, or wait for a thread that waits for the lock). Debug builds check every call into a
//! plugin against the locks this thread holds (`hybrid_plugin_host::lockcheck`); that sees
//! only `CheckedMutex` and `CheckedRwLock`, so the host's code may use no plain `std::sync`
//! lock besides the files listed here.

use std::path::Path;
use std::process::Command;

use crate::Result;

/// The plugin host's sources.
const CRATE: &str = "crates/hybrid-plugin-host/src/";

/// Files that may use plain locks, with the reason.
const ALLOWED: &[(&str, &str)] = &[
    (
        "crates/hybrid-plugin-host/src/lockcheck.rs",
        "the checked locks themselves",
    ),
    (
        "crates/hybrid-plugin-host/src/serial_lock.rs",
        "the plugin's own lock, held for its calls by design, and its wait registry, held for \
         no call",
    ),
];

/// Whether `line` names a plain `Mutex` or `RwLock` (not a checked one), outside a comment.
fn plain_lock(line: &str) -> bool {
    let code = line.split("//").next().unwrap_or("");
    ["Mutex", "RwLock"].iter().any(|name| {
        code.match_indices(name).any(|(at, _)| {
            let before = code[..at].chars().next_back();
            let after = code[at + name.len()..].chars().next();
            !before.is_some_and(|c| c.is_alphanumeric() || c == '_')
                && !after.is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
    })
}

/// Fails on a plain lock in the plugin host outside [`ALLOWED`].
pub fn check(root: &Path) -> Result<()> {
    let out = Command::new("git")
        .current_dir(root)
        .args(["ls-files", "-z", "--", &format!("{CRATE}*.rs")])
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    if !out.status.success() {
        return Err(format!("git ls-files: {}", out.status));
    }
    let mut problems = Vec::new();
    for file in out.stdout.split(|b| *b == 0).filter(|f| !f.is_empty()) {
        let file = String::from_utf8_lossy(file).into_owned();
        if ALLOWED.iter().any(|(f, _)| *f == file) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(root.join(&file)) else {
            continue;
        };
        for (i, line) in text.lines().enumerate() {
            if plain_lock(line) {
                problems.push(format!("{file}:{}: {}", i + 1, line.trim()));
            }
        }
    }
    if problems.is_empty() {
        println!("lints: the plugin host's locks are checked locks");
        return Ok(());
    }
    Err(format!(
        "lints: plain locks in the plugin host (use lockcheck::CheckedMutex or CheckedRwLock, so \
         debug builds see a plugin called under them):\n  {}",
        problems.join("\n  ")
    ))
}

#[cfg(test)]
mod tests {
    use super::plain_lock;

    #[test]
    fn plain_locks_are_found_and_checked_ones_pass() {
        assert!(plain_lock("use std::sync::{Arc, Mutex};"));
        assert!(plain_lock("    list: RwLock<Vec<u32>>,"));
        assert!(!plain_lock("    list: CheckedMutex<Vec<u32>>,"));
        assert!(!plain_lock(
            "use crate::lockcheck::{CheckedMutex, CheckedRwLock};"
        ));
        assert!(!plain_lock("    // a Mutex in a comment"));
        assert!(!plain_lock("fn lock_mutexes() {}"));
    }
}
