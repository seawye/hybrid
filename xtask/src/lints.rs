//! `cargo xtask lints`: the clean-code check (#502).
//!
//! Runs clippy over the workspace with the workspace lints (Cargo.toml) and fails on any warning
//! and on any source file longer than [`MAX_FILE_LINES`] lines. A rule that does not fit a place
//! is switched off there with `#[allow(..., reason = "...")]`. It also holds the unsafe code of
//! each crate against its recorded count ([`crate::unsafe_count`]) and the plugin host's locks
//! ([`crate::host_locks`]), the blocking waits of world owners ([`crate::owner_waits`]), and
//! the core's operating-system access through the platform layer
//! ([`crate::platform_check`]), and the crate table of the architecture guide against the
//! workspace ([`crate::crate_map`]), that no crate adds `minecraft:` by hand
//! ([`crate::ident_check`]) or names a Vanilla registry entry by a string literal
//! ([`crate::names_check`]), the layer order of crates and game modules
//! ([`crate::layer_check`]) and the facade of the game crate ([`crate::facade_check`]). A test
//! harness binary (`crates/hybrid-test/src/bin/`) whose `main` ends in an unconditional
//! `ExitCode::SUCCESS` fails it too: its exit status must come from what ran (#1036).

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::Result;

/// Source files may have at most this many lines.
const MAX_FILE_LINES: usize = 1500;
/// At most this many warnings are shown per file and lint.
const SHOW: usize = 10;
/// The crash-point lints. Like clippy's own exemption of `#[cfg(test)]` code (clippy.toml), they
/// do not apply to integration tests, benches, examples and build scripts: a panic there fails a
/// test or a build, never a running server.
const CRASH_LINTS: [&str; 5] = [
    "clippy::unwrap_used",
    "clippy::expect_used",
    "clippy::panic",
    "clippy::todo",
    "clippy::unimplemented",
];
const EXEMPT_TARGETS: [&str; 4] = ["test", "bench", "example", "custom-build"];
/// The thread rules of clippy.toml (every server thread through `hybrid_platform::thread::named`,
/// with its fixed stack) hold for the code of the server; tests (also test plugins under
/// `tests/`), the tasks and tools of the developers (`xtask`, `tools/`) and the test harness
/// start plain threads.
const THREAD_RULES: [&str; 2] = ["std::thread::", "tokio::runtime::Builder"];
const THREAD_EXEMPT_FILES: [&str; 3] = ["xtask/", "tools/", "crates/hybrid-test/"];

/// The test harness binaries: their `main` must not end in an unconditional success.
const HARNESS_BINS: &str = "crates/hybrid-test/src/bin";

/// Warnings per file and lint, with the rendered messages to show.
#[derive(Default)]
struct Found {
    counts: BTreeMap<String, BTreeMap<String, usize>>,
    rendered: BTreeMap<(String, String), Vec<String>>,
}

pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    let packages = match args {
        [] => None,
        // Clippy over the whole workspace once any package is affected: cargo re-checks only
        // what changed and what depends on it, the rest is fresh. `-p <affected>...` would unify
        // the features of those packages alone, unlike every workspace run (the pre-warmed
        // quick-check slots, the train, ci.yml), and so re-check every dependency with other
        // features: minutes on a loaded machine.
        ["--since", rev] => match crate::affected::packages(root, rev)? {
            Some(p) if p.is_empty() => Some(p),
            _ => None,
        },
        ["--target", target, packages @ ..] => return cross(root, target, packages),
        _ => {
            return Err(
                "usage: cargo xtask lints [--since <rev> | --target <triple> -p <package>...]"
                    .to_owned(),
            );
        }
    };
    let found = clippy(root, packages.as_deref(), &ALL_TARGETS)?;
    let lines = file_lines(root)?;
    let harness = harness_exits(root)?;
    let failures: Vec<String> = [
        check(&found, &lines, &harness),
        crate::unsafe_count::check(root),
        crate::platform_check::check(root),
        crate::host_locks::check(root),
        crate::owner_waits::check(root),
        crate::crate_map::check(root),
        crate::ident_check::check(root),
        crate::names_check::check(root),
        crate::layer_check::check(root),
        crate::facade_check::check(root),
    ]
    .into_iter()
    .filter_map(Result::err)
    .collect();
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}

/// The flags of the clippy run over the host: every target and feature of the packages.
const ALL_TARGETS: [&str; 3] = ["--all-targets", "--all-features", "--locked"];

/// Clippy with the same rules over the libraries and binaries of `packages` (`-p <name>` each)
/// built for another `target` (WebAssembly): code behind `cfg(target_os = ...)` is seen only
/// there. Their tests and the build scripts run on the host and are linted by the host's run.
fn cross(root: &Path, target: &str, packages: &[&str]) -> Result<()> {
    let mut names = Vec::new();
    let mut it = packages.iter();
    while let Some(arg) = it.next() {
        match (*arg, it.next()) {
            ("-p", Some(name)) => names.push((*name).to_owned()),
            _ => {
                return Err(format!(
                    "lints --target: expected `-p <package>`, got `{arg}`"
                ));
            }
        }
    }
    if names.is_empty() {
        return Err("lints --target: name the packages with -p".to_owned());
    }
    let found = clippy(root, Some(&names), &["--locked", "--target", target])?;
    check(&found, &BTreeMap::new(), &[])
}

/// Prints every warning and oversized file; any of them fails.
fn check(found: &Found, lines: &BTreeMap<String, usize>, harness: &[String]) -> Result<()> {
    let mut failures = 0;
    for file in harness {
        failures += 1;
        eprintln!(
            "{file}: main ends in an unconditional ExitCode::SUCCESS: a test harness must fail \
             when a side did not run or its results fail (#1036)"
        );
    }
    for (file, lints) in &found.counts {
        for (lint, &count) in lints {
            failures += 1;
            eprintln!("{file}: {count} × {lint}:");
            let shown = found.rendered.get(&(file.clone(), lint.clone()));
            for message in shown.into_iter().flatten().take(SHOW) {
                eprintln!("{message}");
            }
        }
    }
    for (file, &n) in lines {
        if n > MAX_FILE_LINES {
            failures += 1;
            eprintln!(
                "{file}: {n} lines, at most {MAX_FILE_LINES} allowed: split it along a clear \
                 seam instead of growing it"
            );
        }
    }
    if failures > 0 {
        return Err(format!(
            "lints: {failures} clean-code violations (see above). Fix them; an `allow` needs \
             `reason = \"...\"`. The rules are in CONTRIBUTING.md (Clean code)."
        ));
    }
    println!("lints: no violations");
    Ok(())
}

/// Runs clippy with JSON messages over `packages` (`None`: the workspace) and counts its warnings
/// per file and lint. Errors fail.
fn clippy(root: &Path, packages: Option<&[String]>, flags: &[&str]) -> Result<Found> {
    let select: Vec<&str> = match packages {
        None => vec!["--workspace"],
        Some([]) => {
            println!("lints: the change affects no package, no clippy run");
            return Ok(Found::default());
        }
        Some(p) => p.iter().flat_map(|p| ["-p", p.as_str()]).collect(),
    };
    println!("== cargo clippy {} {}", select.join(" "), flags.join(" "));
    let mut child = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .current_dir(root)
        .arg("clippy")
        .args(&select)
        .args(flags)
        .arg("--message-format=json")
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cargo clippy: {e}"))?;
    let stdout = child.stdout.take().ok_or("cargo clippy: no output")?;
    let root_prefix = format!("{}/", root.display());
    let mut found = Found::default();
    let mut seen = BTreeSet::new();
    let mut errors = 0;
    for json in BufReader::new(stdout).lines() {
        let json = json.map_err(|e| format!("cargo clippy: {e}"))?;
        let Ok(message) = serde_json::from_str::<Value>(&json) else {
            continue;
        };
        if message["reason"] != "compiler-message" {
            continue;
        }
        let diagnostic = &message["message"];
        let rendered = diagnostic["rendered"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        match diagnostic["level"].as_str() {
            Some("warning") => {}
            Some("error") => {
                errors += 1;
                eprint!("{rendered}");
                continue;
            }
            _ => continue,
        }
        let Some((file, line_no, column)) = primary_span(diagnostic, &root_prefix) else {
            continue;
        };
        let lint = diagnostic["code"]["code"]
            .as_str()
            .unwrap_or("warnings")
            .to_owned();
        let kind = message["target"]["kind"][0].as_str().unwrap_or_default();
        if CRASH_LINTS.contains(&lint.as_str()) && EXEMPT_TARGETS.contains(&kind) {
            continue;
        }
        if lint == "clippy::disallowed_methods"
            && THREAD_RULES.iter().any(|r| rendered.contains(r))
            && (EXEMPT_TARGETS.contains(&kind)
                || file.contains("/tests/")
                || THREAD_EXEMPT_FILES.iter().any(|f| file.starts_with(f)))
        {
            continue;
        }
        if !seen.insert((file.clone(), line_no, column, lint.clone())) {
            continue;
        }
        *found
            .counts
            .entry(file.clone())
            .or_default()
            .entry(lint.clone())
            .or_default() += 1;
        found
            .rendered
            .entry((file, lint))
            .or_default()
            .push(rendered);
    }
    let status = child.wait().map_err(|e| format!("cargo clippy: {e}"))?;
    if errors > 0 || !status.success() {
        return Err(format!("cargo clippy failed ({errors} errors, {status})"));
    }
    Ok(found)
}

/// The workspace file of a diagnostic: its primary span, followed out of macros defined
/// elsewhere. Generated files under a build script's `OUT_DIR` become `OUT_DIR/<package>/<file>`
/// so the report does not depend on the build directory.
fn primary_span(diagnostic: &Value, root_prefix: &str) -> Option<(String, u64, u64)> {
    let mut span = diagnostic["spans"]
        .as_array()?
        .iter()
        .find(|s| s["is_primary"] == true)?;
    loop {
        let file = span["file_name"].as_str()?;
        let file = file.strip_prefix(root_prefix).unwrap_or(file);
        let in_tree = !file.starts_with('/') && !file.starts_with('<');
        if let Some((build, generated)) = file.split_once("/out/")
            && let Some(package) = build.rsplit('/').next()
        {
            let package = package
                .rsplit_once('-')
                .map_or(package, |(name, _hash)| name);
            let file = format!("OUT_DIR/{package}/{generated}");
            return Some((
                file,
                span["line_start"].as_u64()?,
                span["column_start"].as_u64()?,
            ));
        }
        if in_tree {
            let (line, column) = (span["line_start"].as_u64()?, span["column_start"].as_u64()?);
            return Some((file.to_owned(), line, column));
        }
        span = &span["expansion"]["span"];
        if span.is_null() {
            return None;
        }
    }
}

/// Line counts of the tracked Rust sources.
fn file_lines(root: &Path) -> Result<BTreeMap<String, usize>> {
    let out = Command::new("git")
        .current_dir(root)
        .args(["ls-files", "-z", "--", "*.rs"])
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    if !out.status.success() {
        return Err(format!("git ls-files: {}", out.status));
    }
    let mut lines = BTreeMap::new();
    for file in out.stdout.split(|b| *b == 0).filter(|f| !f.is_empty()) {
        let file = String::from_utf8_lossy(file).into_owned();
        // A file deleted in the work tree but still in the index is simply skipped.
        let Ok(text) = std::fs::read_to_string(root.join(&file)) else {
            continue;
        };
        lines.insert(file, text.lines().count());
    }
    Ok(lines)
}

/// The harness binaries ([`HARNESS_BINS`]) whose `main` ends in an unconditional success.
fn harness_exits(root: &Path) -> Result<Vec<String>> {
    let out = Command::new("git")
        .current_dir(root)
        .args(["ls-files", "-z", "--", &format!("{HARNESS_BINS}/*.rs")])
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    if !out.status.success() {
        return Err(format!("git ls-files: {}", out.status));
    }
    Ok(out
        .stdout
        .split(|b| *b == 0)
        .filter(|f| !f.is_empty())
        .map(|f| String::from_utf8_lossy(f).into_owned())
        .filter(|file| {
            std::fs::read_to_string(root.join(file))
                .is_ok_and(|text| ends_in_unconditional_success(&text))
        })
        .collect())
}

/// Whether the `main` of `text` ends with `ExitCode::SUCCESS` as its tail expression (at the
/// function's own indentation, so not in a branch).
fn ends_in_unconditional_success(text: &str) -> bool {
    let mut in_main = false;
    let mut last = "";
    for line in text.lines() {
        if line.starts_with("fn main(") {
            in_main = true;
        } else if in_main && line == "}" {
            return last.trim_start() == last.strip_prefix("    ").unwrap_or("")
                && last.trim().ends_with("ExitCode::SUCCESS");
        } else if in_main && !line.trim().is_empty() && !line.trim_start().starts_with("//") {
            last = line;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::ends_in_unconditional_success;

    #[test]
    fn an_unconditional_harness_success_is_found() {
        let always = "fn main() -> std::process::ExitCode {\n    run();\n    std::process::ExitCode::SUCCESS\n}\n";
        assert!(ends_in_unconditional_success(always));
        let gated = "fn main() -> ExitCode {\n    if failed {\n        ExitCode::FAILURE\n    } else {\n        ExitCode::SUCCESS\n    }\n}\n";
        assert!(!ends_in_unconditional_success(gated));
        let derived = "fn main() -> ExitCode {\n    ExitCode::from(status)\n}\n";
        assert!(!ends_in_unconditional_success(derived));
    }
}
