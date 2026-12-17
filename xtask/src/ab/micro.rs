//! `cargo xtask ab <A> <B> -- micro -p <package> --bench <name> [<filter>] [--rounds <n>]`: the
//! micro benchmarks of one bench binary (`[[bench]]` on `tools/microbench`) of two revisions on
//! the A/B machine. Both bench binaries are built like the server sides (build box, else here;
//! release-fast with all features of the package, like `cargo xtask microbench ab`), copied to
//! the machine under the pair's lock and run in turns (A B, B A, ...), pinned to the same CPUs:
//! one thread of every physical core of the session's CPU set but the first, which keeps the
//! machine's own work (ssh, interrupts) away from the measured ones. Every run gives the median
//! time per iteration of each benchmark; the summary compares them over the rounds.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use super::pregen::REMOTE;
use crate::Result;

/// Rounds unless `--rounds` (here or before the `--`) says otherwise: six runs per side
/// narrow the 95 % interval to about a percent on a quiet machine.
pub(super) const ROUNDS: usize = 6;
/// Measuring time per benchmark and run (the harness default is 3000 ms): short runs, more
/// rounds.
const MEASURE_MS: u64 = 500;
/// The CPUs a run is pinned to: one thread of each physical core of the CPU set, without the
/// first core (all of them when there is only one).
const PIN: &str = "import os
cores = {}
for c in sorted(os.sched_getaffinity(0)):
    p = \"/sys/devices/system/cpu/cpu%d/topology/thread_siblings_list\" % c
    key = open(p).read().strip() if os.path.exists(p) else str(c)
    cores.setdefault(key, c)
v = list(cores.values())
print(\",\".join(map(str, v[1:] or v)))";

/// What `micro` measures.
pub(super) struct Args {
    package: String,
    bench: String,
    filter: Option<String>,
    pub(super) rounds: Option<usize>,
}

/// Reads `micro -p <package> --bench <name> [<filter>] [--rounds <n>]`.
pub(super) fn parse(inner: &[&str]) -> Result<Args> {
    const USAGE: &str = "ab: micro -p <package> --bench <name> [<filter>] [--rounds <n>]";
    let mut a = Args {
        package: String::new(),
        bench: String::new(),
        filter: None,
        rounds: None,
    };
    let name = |v: &str| {
        let ok = !v.is_empty()
            && v.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if ok {
            Ok(v.to_owned())
        } else {
            Err(USAGE.to_owned())
        }
    };
    let mut it = inner.iter().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().copied().ok_or(USAGE.to_owned());
        match *arg {
            "-p" | "--package" => a.package = name(value()?)?,
            "--bench" => a.bench = name(value()?)?,
            "--rounds" => {
                let n = value()?.parse().ok().filter(|n| *n >= 2);
                a.rounds = Some(n.ok_or("micro --rounds needs a number (2 or more)")?);
            }
            f if !f.starts_with('-') && a.filter.is_none() => a.filter = Some(f.replace('\'', "")),
            _ => return Err(USAGE.to_owned()),
        }
    }
    if a.package.is_empty() || a.bench.is_empty() {
        return Err(USAGE.to_owned());
    }
    if a.package == "hybrid-plugin-host" {
        return Err(
            "ab micro: the dispatch bench needs its bench plugin next to it, which ab \
                    does not build: use `cargo xtask microbench ab <A> <B> -p \
                    hybrid-plugin-host --host <host>`"
                .into(),
        );
    }
    Ok(a)
}

impl Args {
    /// The cache directory of a built side below `target/ab/bin`.
    pub(super) fn dir(&self, commit: &str) -> String {
        format!("{commit}-micro-{}-{}", self.package, self.bench)
    }

    /// The cargo arguments of the build.
    fn cargo_args(&self) -> Vec<&str> {
        vec![
            "bench",
            "--no-run",
            "--locked",
            "--profile",
            "release-fast",
            "--all-features",
            "-p",
            &self.package,
            "--bench",
            &self.bench,
            "--message-format=json-render-diagnostics",
        ]
    }

    /// The build on the build box: prints the bench binary's path as its last line. Only the
    /// artifact of the bench target counts: `cargo bench` also builds the package's binaries.
    pub(super) fn remote_script(&self) -> String {
        format!(
            "set -o pipefail; cargo {} | {}",
            self.cargo_args().join(" "),
            remote_filter(&self.bench)
        )
    }

    /// Builds the bench binary in `tree` (its own target directory) and returns its path.
    pub(super) fn build_local(&self, tree: &Path) -> Result<PathBuf> {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
        let mut cmd = Command::new(cargo);
        cmd.current_dir(tree)
            .env_remove("CARGO_TARGET_DIR")
            .args(self.cargo_args())
            .stderr(Stdio::inherit());
        let out = cmd.output().map_err(|e| format!("{cmd:?}: {e}"))?;
        if !out.status.success() {
            return Err(format!("building the bench {} failed", self.bench));
        }
        bench_executable(&String::from_utf8_lossy(&out.stdout), &self.bench)
            .ok_or_else(|| format!("cargo named no binary of the bench {}", self.bench))
    }

    /// The command line shown in the summary.
    pub(super) fn shown(&self) -> String {
        format!(
            "bench {} of {}{}",
            self.bench,
            self.package,
            self.filter
                .as_ref()
                .map_or(String::new(), |f| format!(", filter `{f}`"))
        )
    }
}

/// Puts both bench binaries on `host` (under the pair's lock): `run/A/bench`, `run/B/bench`;
/// the Vanilla data some benches extract stays in `micro-cache` between pairs.
pub(super) fn prepare(host: &str, binaries: [&Path; 2]) -> Result<()> {
    ssh(
        host,
        &format!(
            "rm -rf {REMOTE}/run && mkdir -p {REMOTE}/micro-cache {REMOTE}/run/A {REMOTE}/run/B"
        ),
        None,
    )?;
    for (label, binary) in ["A", "B"].into_iter().zip(binaries) {
        let dest = format!("{REMOTE}/run/{label}/bench");
        ssh(
            host,
            &format!("cat > {dest} && chmod 755 {dest}"),
            Some(binary),
        )?;
    }
    Ok(())
}

/// One run of side `label`: `{"cpus": .., "benchmarks": [{"name", "ns"}]}`, the median time per
/// iteration of every benchmark. A failed run keeps the lines it got.
pub(super) fn measure(host: &str, a: &Args, label: &str) -> Result<Value> {
    let filter = a.filter.as_deref().unwrap_or_default();
    let cmd = format!(
        "cd {REMOTE}/run/{label} && cpus=$(python3 -c '{PIN}') && echo \"cpus $cpus\" && \
         MICROBENCH_MEASURE_MS={MEASURE_MS} HYBRID_CACHE={REMOTE}/micro-cache \
         taskset -c \"$cpus\" ./bench --bench '{filter}'"
    );
    let out = Command::new("ssh")
        .args([host, &cmd])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("ssh: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let cpus = stdout
        .lines()
        .find_map(|l| l.strip_prefix("cpus "))
        .unwrap_or("?");
    println!("   pinned to CPUs {cpus}");
    let benchmarks: Vec<Value> = stdout
        .lines()
        .filter_map(crate::microbench::parse_line)
        .map(|(name, ns)| {
            println!("   {name}: {ns:.1} ns");
            json!({ "name": name, "ns": ns })
        })
        .collect();
    if !out.status.success() {
        println!("   run failed: the bench exited with {}", out.status);
    }
    Ok(if benchmarks.is_empty() {
        Value::Null
    } else {
        json!({ "cpus": cpus, "benchmarks": benchmarks })
    })
}

/// The compared numbers of one run: every benchmark's median time per iteration.
pub(super) fn metrics(result: &Value) -> Vec<(String, Option<f64>)> {
    result["benchmarks"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|b| {
            let name = b["name"].as_str().unwrap_or("?");
            (format!("{name} (ns/iter)"), b["ns"].as_f64())
        })
        .collect()
}

/// Runs `command` on `host`, with `input` as its stdin.
fn ssh(host: &str, command: &str, input: Option<&Path>) -> Result<()> {
    let stdin = match input {
        Some(p) => {
            Stdio::from(std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?)
        }
        None => Stdio::null(),
    };
    crate::devenv::run(Command::new("ssh").args([host, command]).stdin(stdin))
}

/// The shell filter on the build box's cargo messages: the executable of the bench target
/// `bench`, like [`bench_executable`].
fn remote_filter(bench: &str) -> String {
    format!(
        "grep -F '\"kind\":[\"bench\"]' | grep -F '\"name\":\"{bench}\"' \
         | sed -n 's/.*\"executable\":\"\\([^\"]*\\)\".*/\\1/p' | tail -n 1"
    )
}

/// The executable of the bench target `bench` in cargo's JSON messages: `cargo bench` also
/// builds the package's binaries, whose artifacts may come later.
fn bench_executable(messages: &str, bench: &str) -> Option<PathBuf> {
    messages
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|m| m["target"]["kind"] == json!(["bench"]) && m["target"]["name"] == bench)
        .filter_map(|m| m["executable"].as_str().map(PathBuf::from))
        .next_back()
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::process::{Command, Stdio};

    use super::{bench_executable, remote_filter};

    /// Artifacts as `cargo bench --no-run` reports them, the package's binary after the bench.
    const MESSAGES: &str = concat!(
        r#"{"reason":"compiler-artifact","target":{"kind":["lib"],"crate_types":["lib"],"name":"hybrid_test"},"executable":null}"#,
        "\n",
        r#"{"reason":"compiler-artifact","target":{"kind":["bench"],"crate_types":["bin"],"name":"tick"},"executable":"/t/release-fast/deps/tick-1a2b"}"#,
        "\n",
        r#"{"reason":"compiler-artifact","target":{"kind":["bench"],"crate_types":["bin"],"name":"ticks"},"executable":"/t/release-fast/deps/ticks-3c4d"}"#,
        "\n",
        r#"{"reason":"compiler-artifact","target":{"kind":["bin"],"crate_types":["bin"],"name":"parity-fuzz"},"executable":"/t/release-fast/parity-fuzz"}"#,
        "\n",
        r#"{"reason":"build-finished","success":true}"#,
        "\n",
    );

    #[test]
    fn the_local_build_picks_the_bench_not_a_later_binary() {
        let exe = bench_executable(MESSAGES, "tick");
        assert_eq!(
            exe.as_deref(),
            Some("/t/release-fast/deps/tick-1a2b".as_ref())
        );
        assert!(bench_executable(MESSAGES, "parity-fuzz").is_none());
    }

    #[test]
    fn the_build_box_filter_picks_the_same_binary() {
        let mut child = Command::new("bash")
            .args(["-c", &remote_filter("tick")])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("bash runs");
        child
            .stdin
            .take()
            .expect("stdin is piped")
            .write_all(MESSAGES.as_bytes())
            .expect("the messages are written");
        let out = child.wait_with_output().expect("bash ends");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "/t/release-fast/deps/tick-1a2b"
        );
    }
}
