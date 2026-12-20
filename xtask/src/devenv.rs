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

/// A nested `cargo` without the variables `cargo run` set for xtask itself (`CARGO_PKG_*`,
/// `CARGO_MANIFEST_DIR`, ...). Build scripts that watch them (ring's `rerun-if-env-changed`)
/// would otherwise see other values than a plain `cargo build` of the same commit and rebuild
/// everything above them, overwriting binaries such a build made before.
pub fn cargo(root: &Path) -> Command {
    let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()));
    for (key, _) in std::env::vars_os() {
        if key.to_str().is_some_and(|k| {
            k.starts_with("CARGO_PKG_")
                || matches!(
                    k,
                    "CARGO_MANIFEST_DIR"
                        | "CARGO_MANIFEST_PATH"
                        | "CARGO_MANIFEST_LINKS"
                        | "CARGO_CRATE_NAME"
                        | "CARGO_BIN_NAME"
                        | "CARGO_PRIMARY_PACKAGE"
                )
        }) {
            cmd.env_remove(key);
        }
    }
    cmd.current_dir(root);
    cmd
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
    run(cargo(root).args(["build", "--locked", "-p", "hybrid", "--profile", profile]))?;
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

#[test]
fn nested_cargo_drops_the_variables_of_cargo_run() {
    // `cargo test` sets them for the test binary like `cargo run` does for xtask.
    assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
    let cmd = cargo(Path::new("."));
    let removed: Vec<_> = cmd
        .get_envs()
        .filter(|(_, v)| v.is_none())
        .filter_map(|(k, _)| k.to_str())
        .collect();
    assert!(removed.contains(&"CARGO_MANIFEST_DIR"));
    assert!(removed.contains(&"CARGO_PKG_NAME"));
    assert!(
        !removed
            .iter()
            .any(|k| *k == "CARGO_HOME" || *k == "CARGO_TARGET_DIR")
    );
}
