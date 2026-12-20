//! Waiting for a joined player's area: a loaded host generates slower, so a fixed time saves
//! a different generated area on every run. The session waits until the load bot has its whole
//! view and the server has finished what the player's tickets ask for (its CPU use falls to
//! idle), so every server saves the same area.

use std::path::Path;
use std::time::{Duration, Instant};

use super::{PLAYER, Server};

/// The most a session waits for each condition.
const LIMIT: Duration = Duration::from_secs(60);
/// Below this CPU use (cores) for [`QUIET_SECONDS`] in a row the server has nothing to generate
/// left; a world generating uses one or more cores.
const IDLE_CORES: f64 = 0.5;
const QUIET_SECONDS: u32 = 2;

/// Waits until `dir`'s load bot has its whole view, then until the server is idle; says so
/// when a condition did not come within [`LIMIT`].
pub(super) fn wait_generated(server: &mut Server, dir: &Path) {
    if !full_view(server, &dir.join("bot.log")) {
        println!(
            "roundtrip: {}: {PLAYER} had no full view after 60 s",
            dir.display()
        );
    }
    if !idle(server) {
        println!(
            "roundtrip: {}: the server was not idle after 60 s",
            dir.display()
        );
    }
}

/// Waits until the load bot has logged its whole view (it logs a sample each second).
fn full_view(server: &mut Server, bot_log: &Path) -> bool {
    let until = Instant::now() + LIMIT;
    while Instant::now() < until {
        let log = std::fs::read_to_string(bot_log).unwrap_or_default();
        if log
            .split("\"full_view_ms\":[")
            .skip(1)
            .any(|rest| !rest.starts_with(']'))
        {
            return true;
        }
        server.pause(Duration::from_millis(200));
    }
    false
}

/// Waits until the server process used less than [`IDLE_CORES`] for [`QUIET_SECONDS`] in a
/// row. Without `/proc` (not Linux) it does not wait.
fn idle(server: &mut Server) -> bool {
    let pid = server.child.id();
    let until = Instant::now() + LIMIT;
    let Some(mut last) = cpu_seconds(pid) else {
        return true;
    };
    let mut quiet = 0;
    while Instant::now() < until {
        server.pause(Duration::from_secs(1));
        let Some(now) = cpu_seconds(pid) else {
            return true;
        };
        quiet = if now - last < IDLE_CORES {
            quiet + 1
        } else {
            0
        };
        last = now;
        if quiet >= QUIET_SECONDS {
            return true;
        }
    }
    false
}

/// The CPU time (user and system) the process used so far, in seconds.
fn cpu_seconds(pid: u32) -> Option<f64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // After the command name in parentheses the fields start at the 3rd; utime and stime are
    // the 14th and 15th, in clock ticks of 1/100 s.
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    let ticks = fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?;
    Some(ticks as f64 / 100.0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn own_cpu_time() {
        if cfg!(target_os = "linux") {
            assert!(super::cpu_seconds(std::process::id()).is_some());
        }
    }
}
