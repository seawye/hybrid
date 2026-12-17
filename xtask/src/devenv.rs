//! Local development tasks and optional remote benchmark hosts.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::Result;

pub(crate) fn ab_hosts() -> Vec<String> {
    let mut hosts = Vec::new();
    for key in ["HYBRID_AB_HOST", "HYBRID_NIGHTLY_HOST"] {
        if let Ok(host) = std::env::var(key)
            && !host.is_empty()
            && !hosts.contains(&host)
        {
            hosts.push(host);
        }
    }
    hosts
}

pub(crate) fn runs_nightly(host: &str) -> bool {
    std::env::var("HYBRID_NIGHTLY_HOST").is_ok_and(|h| h == host)
}

/// Runs a command and fails if it does not succeed.
pub fn run(cmd: &mut Command) -> Result<()> {
    let status = cmd.status().map_err(|e| format!("{cmd:?}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{cmd:?} failed: {status}"))
    }
}

/// Builds the `hybrid` binary with `profile` and returns its path.
fn build(root: &Path, profile: &str) -> Result<PathBuf> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    run(Command::new(cargo).current_dir(root).args([
        "build",
        "--locked",
        "-p",
        "hybrid",
        "--profile",
        profile,
    ]))?;
    let dir = if profile == "dev" { "debug" } else { profile };
    Ok(root.join("target").join(dir).join("hybrid"))
}

/// `cargo xtask dev [--release] [-- <server args>]`: builds and runs the server in `./run`.
pub fn dev(root: &Path, args: &[&str]) -> Result<()> {
    let (own, server_args) = match args.iter().position(|a| *a == "--") {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (args, &[][..]),
    };
    let profile = match own {
        [] => "dev",
        ["--release"] => "release-fast",
        _ => return Err(crate::USAGE.to_owned()),
    };
    let binary = build(root, profile)?;
    let run_dir = root.join("run");
    std::fs::create_dir_all(&run_dir).map_err(|e| format!("{}: {e}", run_dir.display()))?;
    run(Command::new(binary).current_dir(run_dir).args(server_args))
}
