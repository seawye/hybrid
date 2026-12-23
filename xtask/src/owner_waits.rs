//! The owner wait check, part of `cargo xtask lints`: a thread that owns a world never blocks
//! without serving it (way H of `docs/architecture/plugin-world-access.md`).
//!
//! Every blocking wait of a world owner goes through `hybrid_handover::owner_wait` (or a
//! `PollingWait` before each sleep of a wait with a short timeout of its own): while it waits,
//! the thread lends the worlds it holds, so no wait cycle between owners can hang. The crates
//! whose code runs on world owners may therefore use no raw blocking call (a channel receive, a
//! thread join, a condition variable, an event listener) besides the ones listed here, each
//! with the reason it cannot close a cycle. Test code is not checked.

use std::path::Path;
use std::process::Command;

use crate::Result;

/// The sources of the crates whose code runs on world owners.
const CRATES: [&str; 6] = [
    "crates/hybrid-server/src/",
    "crates/hybrid-world/src/",
    "crates/hybrid-game/src/",
    "crates/hybrid-plugin-host/src/",
    "crates/hybrid-plugin-bridge/src/",
    "crates/hybrid-command-exec/src/",
];

/// What blocks the calling thread.
const BLOCKING: [&str; 5] = [
    "Condvar",
    ".recv()",
    ".recv_timeout(",
    ".join()",
    ".listen()",
];

/// Raw blocking calls that cannot close a wait cycle: (file, code of the line, reason).
const ALLOWED: &[(&str, &str, &str)] = &[
    (
        "crates/hybrid-server/src/compute.rs",
        "self.state.done.listen()",
        "a fork-join's own event with a short timeout; it serves through a PollingWait",
    ),
    (
        "crates/hybrid-world/src/chunks/reads.rs",
        ".recv_timeout(Duration::from_millis(1))",
        "a synchronous chunk load polls its results; it serves through a PollingWait",
    ),
    (
        "crates/hybrid-world/src/chunks/checkpoint.rs",
        ".recv_timeout(Duration::from_millis(1))",
        "a synchronous save polls its results; it serves through a PollingWait",
    ),
    (
        "crates/hybrid-server/src/server/lent.rs",
        "replies.recv_timeout(",
        "the barrier of a lend polls the replies; it serves through a PollingWait",
    ),
    (
        "crates/hybrid-server/src/server.rs",
        "self.receiver.recv()",
        "the server thread holds no world while the world threads tick (parallel mode)",
    ),
    (
        "crates/hybrid-server/src/server.rs",
        ".recv_timeout(Duration::from_nanos(self.next_tick - now));",
        "between ticks a waiting thread's request reaches the server thread as a message",
    ),
    (
        "crates/hybrid-server/src/compute/pool.rs",
        "Condvar",
        "the workers of the compute pool own no world",
    ),
    (
        "crates/hybrid-server/src/compute/pool.rs",
        "ready.listen()",
        "the workers of the compute pool own no world",
    ),
    (
        "crates/hybrid-server/src/compute/pool.rs",
        "handle.join()",
        "the pool's shutdown, after the worlds stopped",
    ),
    (
        "crates/hybrid-plugin-host/src/api/chunks.rs",
        "rx.recv()",
        "refused inside callbacks: only threads without a world wait here",
    ),
    (
        "crates/hybrid-plugin-host/src/hang_report.rs",
        "finished.recv_timeout(timeout)",
        "the hang report of a stuck plugin, bounded by its timeout",
    ),
    (
        "crates/hybrid-plugin-bridge/src/openbukkit.rs",
        "fetched.recv()",
        "the layer's setup before the worlds load",
    ),
    (
        "crates/hybrid-plugin-bridge/src/openbukkit.rs",
        ".join()",
        "the layer's setup before the worlds load",
    ),
    (
        "crates/hybrid-plugin-bridge/src/layer_setup.rs",
        ".join()",
        "a plugin layer's install unpacks its archive before the worlds load",
    ),
    (
        "crates/hybrid-plugin-bridge/src/player_configure.rs",
        ".recv();",
        "a thread of the configuration event owns no world",
    ),
    (
        "crates/hybrid-plugin-bridge/src/resources.rs",
        "ended.recv_timeout(INTERVAL)",
        "the thread that reads the memory and CPU use owns no world",
    ),
    (
        "crates/hybrid-server/src/blocks.rs",
        ".join()",
        "loading the game data at start, before the worlds exist",
    ),
    (
        "crates/hybrid-server/src/packs.rs",
        ".join()",
        "loading the packs at start, before the worlds exist",
    ),
    (
        "crates/hybrid-server/src/net.rs",
        "job.join()",
        "preparing the Vanilla data at start, before the worlds exist",
    ),
    (
        "crates/hybrid-server/src/server/startup.rs",
        "search.join()",
        "the start, before the worlds tick",
    ),
    (
        "crates/hybrid-server/src/server/pre_login.rs",
        ".recv();",
        "a login thread owns no world",
    ),
    (
        "crates/hybrid-server/src/server/backup.rs",
        "wait.recv()",
        "the server thread holds no world while the world threads save between ticks",
    ),
    (
        "crates/hybrid-server/src/server/crash.rs",
        "saved.recv_timeout(left)",
        "the stop after a crash, bounded by its timeout",
    ),
    (
        "crates/hybrid-server/src/server/persistence.rs",
        "t.handle.join()",
        "an unloaded world's thread, whose world was taken, ends without waiting for anyone",
    ),
    (
        "crates/hybrid-server/src/server/shutdown.rs",
        "thread.handle.join()",
        "the stop: the world threads end without waiting for the server thread",
    ),
    (
        "crates/hybrid-server/src/server/shutdown.rs",
        "finished.recv()",
        "the stop: the players' leaves run on the world threads without waiting for the server \
         thread, and a crashed world drops its task",
    ),
    (
        "crates/hybrid-server/src/server/shutdown.rs",
        "backup.join()",
        "the stop, after the worlds stopped",
    ),
    (
        "crates/hybrid-server/src/watchdog.rs",
        ".recv_timeout(",
        "the watchdog owns no world",
    ),
    (
        "crates/hybrid-server/src/watchdog.rs",
        "handle.join()",
        "the watchdog owns no world",
    ),
    (
        "crates/hybrid-server/src/operator/trim.rs",
        "rx.recv_timeout(",
        "the trim tool runs on its own thread without a world",
    ),
    (
        "crates/hybrid-server/src/operator/trim/work.rs",
        "rx.recv_timeout(",
        "the trim tool runs on its own thread without a world",
    ),
    (
        "crates/hybrid-server/src/session_recording/recorder.rs",
        "thread.join()",
        "the recorder's writer thread ends at the stop without a world",
    ),
    (
        "crates/hybrid-server/src/updates/download.rs",
        ".join()",
        "the update download runs on its own thread without a world",
    ),
    (
        "crates/hybrid-server/src/chunk_packets/preencode.rs",
        "round.results.recv()",
        "test code (`#[cfg(test)]`)",
    ),
];

/// Whether `line` makes a blocking call, outside a comment.
fn blocking(line: &str) -> bool {
    let code = line.split("//").next().unwrap_or("");
    BLOCKING.iter().any(|call| code.contains(call))
}

/// Whether a raw blocking call on `line` of `file` is allowed.
fn allowed(file: &str, line: &str) -> bool {
    ALLOWED
        .iter()
        .any(|(f, code, _)| *f == file && line.contains(code))
}

/// Whether `file` is test code.
fn test_file(file: &str) -> bool {
    file.ends_with("_tests.rs") || file.ends_with("/tests.rs") || file.contains("/tests/")
}

/// The raw blocking calls of `text` (`file`) that are not allowed, up to its test module.
fn problems(file: &str, text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut found = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.trim() == "#[cfg(test)]" {
            let next = lines[i + 1..]
                .iter()
                .map(|l| l.trim())
                .find(|l| !l.is_empty())
                .unwrap_or("");
            if next.starts_with("mod ") || next.contains(" mod ") {
                break;
            }
        }
        if blocking(line) && !allowed(file, line) {
            found.push(format!("{file}:{}: {}", i + 1, line.trim()));
        }
    }
    found
}

/// Fails on a raw blocking call outside [`ALLOWED`] in the crates of world owners.
pub fn check(root: &Path) -> Result<()> {
    let specs: Vec<String> = CRATES.iter().map(|c| format!("{c}*.rs")).collect();
    let out = Command::new("git")
        .current_dir(root)
        .args(["ls-files", "-z", "--"])
        .args(&specs)
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    if !out.status.success() {
        return Err(format!("git ls-files: {}", out.status));
    }
    let mut found = Vec::new();
    for file in out.stdout.split(|b| *b == 0).filter(|f| !f.is_empty()) {
        let file = String::from_utf8_lossy(file).into_owned();
        if test_file(&file) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(root.join(&file)) else {
            continue;
        };
        found.extend(problems(&file, &text));
    }
    if found.is_empty() {
        println!("lints: world owners block only in waits that serve");
        return Ok(());
    }
    Err(format!(
        "lints: raw blocking calls in code of world owners (wait through \
         hybrid_handover::owner_wait, or list the call in xtask/src/owner_waits.rs with the \
         reason it cannot close a wait cycle):\n  {}",
        found.join("\n  ")
    ))
}

#[cfg(test)]
mod tests {
    use super::problems;

    #[test]
    fn raw_waits_are_found_outside_tests_and_the_allowed_list() {
        let file = "crates/hybrid-server/src/world.rs";
        let text = "fn a() {\n    let x = rx.recv();\n    // rx.recv() in a comment\n    \
                    let y = owner_wait(Wait::Receive, || rx.try_recv().ok());\n}\n\
                    #[cfg(test)]\nmod tests {\n    fn b() { rx.recv(); }\n}\n";
        assert_eq!(
            problems(file, text),
            ["crates/hybrid-server/src/world.rs:2: let x = rx.recv();"]
        );
        let allowed = "crates/hybrid-server/src/server.rs";
        assert_eq!(
            problems(allowed, "let Ok(msg) = self.receiver.recv() else {"),
            Vec::<String>::new()
        );
        assert_eq!(problems(allowed, "handle.join();").len(), 1);
    }
}
