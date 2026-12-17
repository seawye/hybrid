//! The benchmark machine's lock (`hybrid-bench lock`), held by every run that restarts the
//! benchmark instances.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;

use crate::Result;

/// The test server's benchmark lock: `xtask loadtest` and `xtask bench` restart the benchmark
/// instances (30900, 30901), so only one run may use them at a time. Held while this lives.
pub(crate) struct Lock(Option<Child>);

/// Names the host whose benchmark lock a calling `xtask ab` already holds for this run: the
/// run measures there without taking it again (it would wait for itself).
pub(crate) const LOCK_HELD: &str = "HYBRID_BENCH_LOCK_HELD";

/// Set to 1 to wait for the lock while the nightly benchmark series holds it (it keeps it for
/// hours): without it a run gives up at once instead of waiting blindly.
const WAIT_SERIES: &str = "HYBRID_BENCH_WAIT_SERIES";

impl Lock {
    /// Waits for the lock; `owner` is shown to runs that wait for it.
    pub(crate) fn take(host: &str, owner: &str) -> Result<Self> {
        Self::take_with(host, "hybrid-bench lock", owner)
    }

    /// Starts waiting for the lock of `host` without blocking: every line the remote command
    /// prints (`busy <owner>`, `locked`) goes to `lines` with `id`, then `None` when it ends.
    /// The lock is held once `locked` came; dropping the request earlier stops the waiting.
    pub(crate) fn request(
        host: &str,
        owner: &str,
        id: usize,
        lines: Sender<(usize, Option<String>)>,
    ) -> Result<Self> {
        let mut child = Command::new("ssh")
            .args([
                host,
                &format!("hybrid-bench lock '{}'", owner.replace('\'', "")),
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("ssh: {e}"))?;
        let out = child.stdout.take().ok_or("no ssh output")?;
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(std::io::Result::ok) {
                let locked = line == "locked";
                if lines.send((id, Some(line))).is_err() || locked {
                    return;
                }
            }
            let _ = lines.send((id, None));
        });
        Ok(Self(Some(child)))
    }

    /// Wait for the remote lock.
    fn take_with(host: &str, lock: &str, owner: &str) -> Result<Self> {
        if std::env::var(LOCK_HELD).is_ok_and(|h| h == host) {
            return Ok(Self(None));
        }
        let mut child = Command::new("ssh")
            .args([host, &format!("{lock} '{}'", owner.replace('\'', ""))])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("ssh: {e}"))?;
        let out = child.stdout.take().ok_or("no ssh output")?;
        for line in BufReader::new(out).lines().map_while(std::io::Result::ok) {
            if let Some(holder) = line.strip_prefix("busy") {
                if holder.starts_with(" the benchmark series")
                    && !std::env::var(WAIT_SERIES).is_ok_and(|v| v == "1")
                {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "{host}: the nightly benchmark series holds the lock until its run is \
                         done. Measure A/B pairs with `cargo xtask ab`, or set {WAIT_SERIES}=1 to wait for the series; `cargo xtask bench locks` shows every machine's \
                         lock and queue"
                    ));
                }
                println!("waiting for the lock on {host} (held by{holder})");
            } else if line == "locked" {
                return Ok(Self(Some(child)));
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        Err(format!("cannot take the lock on {host}"))
    }
}

impl Drop for Lock {
    /// Closing stdin ends the remote command (held or still waiting: its watchdog sees the end
    /// of input), which leaves the queue and gives the background work back; ssh ends with it.
    /// Only an ssh that does not end on its own (dead connection) is killed after a while.
    fn drop(&mut self) {
        let Some(child) = &mut self.0 else { return };
        drop(child.stdin.take());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            if !matches!(child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// `cargo xtask bench locks`: the benchmark lock of every benchmark machine at once: who holds
/// it, whether the nightly series is under way and who waits, so a run can go where it does not
/// have to wait.
pub(crate) fn overview() {
    // `queue` of `hybrid-bench`; machines provisioned before it existed show the holder only.
    let script = "hybrid-bench queue 2> /dev/null || { (flock -n 8) 8>> /run/hybrid-bench.lock \
                  && echo free || echo \"held by $(cat /run/hybrid-bench.owner 2> /dev/null)\"; }";
    let mut hosts = crate::devenv::ab_hosts();
    if let Ok(host) = super::bench_host()
        && !hosts.contains(&host)
    {
        hosts.push(host);
    }
    let asks: Vec<_> = hosts
        .iter()
        .map(|host| {
            let child = Command::new("ssh")
                .args(["-o", "ConnectTimeout=10", host, script])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
            (host, child)
        })
        .collect();
    for (host, child) in asks {
        let text = match child.and_then(std::process::Child::wait_with_output) {
            Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).into_owned(),
            _ => "unreachable\n".to_owned(),
        };
        println!("{host}:");
        for line in text.lines() {
            println!("  {line}");
        }
    }
}
