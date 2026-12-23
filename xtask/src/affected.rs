//! `cargo xtask affected <rev>`: the workspace packages a change since `<rev>` can affect.
//!
//! A changed file inside a package affects that package and every workspace package that
//! depends on it (normal, dev or build dependency, transitively). A changed file outside every
//! package affects the whole workspace, unless it is one of [`NO_BUILD_INPUT`], which no build
//! reads, or `Cargo.lock`: a lock change affects the packages whose resolved dependency graph
//! reaches a lock entry that was added or changed ([`lock_changes`]). The quick check skips clippy
//! when no package is affected (`cargo xtask lints --since <rev>`); else it lints the workspace,
//! where cargo re-checks only the affected packages.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::Result;

/// Paths outside the packages that no build script, `include_str!` or `include_bytes!` reads
/// (a directory ends in `/`). Anything else outside the packages affects every package.
const NO_BUILD_INPUT: [&str; 21] = [
    ".config/",
    ".dockerignore",
    ".gitattributes",
    ".github/",
    ".gitignore",
    "benchmarks/",
    "CHANGELOG.md",
    "CODE_OF_CONDUCT.md",
    "CONTRIBUTING.md",
    "deny.toml",
    "deploy/",
    "Dockerfile",
    "docs/",
    "fuzz/",
    "provenance.toml",
    "README.md",
    "rustfmt.toml",
    "SECURITY.md",
    "scripts/",
    "size-baseline.toml",
    "unsafe-baseline.toml",
];
/// Inside [`NO_BUILD_INPUT`], but read by a build.
const BUILD_INPUT: [&str; 1] = ["scripts/release/"];
/// The lock file, read by [`lock_changes`].
const LOCK: &str = "Cargo.lock";
/// Files of a package that change how every package is linted.
const LINT_RULES: [&str; 2] = ["xtask/src/lints.rs", "xtask/src/affected.rs"];

pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    let [since] = args else {
        return Err("usage: cargo xtask affected <rev>".to_owned());
    };
    match packages(root, since)? {
        None => println!("(the whole workspace)"),
        Some(p) => p.iter().for_each(|p| println!("{p}")),
    }
    Ok(())
}

/// The files a change since `since` touches: committed, uncommitted or untracked.
pub(crate) fn changed_files(root: &Path, since: &str) -> Result<Vec<String>> {
    let mut files = git(root, &["diff", "--name-only", "--no-renames", "-z", since])?;
    files.extend(git(
        root,
        &["ls-files", "-z", "--others", "--exclude-standard"],
    )?);
    Ok(files)
}

/// The packages a change since `since` (committed, uncommitted or untracked) can affect, sorted;
/// `None` for the whole workspace.
pub fn packages(root: &Path, since: &str) -> Result<Option<Vec<String>>> {
    let files = changed_files(root, since)?;
    let meta = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .current_dir(root)
        .args([
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--offline",
        ])
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !meta.status.success() {
        return Err(format!("cargo metadata: {}", meta.status));
    }
    let meta: Value =
        serde_json::from_slice(&meta.stdout).map_err(|e| format!("cargo metadata: {e}"))?;
    let prefix = format!(
        "{}/",
        meta["workspace_root"]
            .as_str()
            .ok_or("cargo metadata: no workspace_root")?
    );
    // Package directory (relative, ending in `/`) -> name; and name -> its path dependencies.
    let mut dirs = BTreeMap::new();
    let mut deps: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for p in meta["packages"].as_array().into_iter().flatten() {
        let (Some(name), Some(manifest)) = (p["name"].as_str(), p["manifest_path"].as_str()) else {
            continue;
        };
        let dir = manifest
            .strip_prefix(&prefix)
            .and_then(|m| m.strip_suffix("Cargo.toml"))
            .ok_or_else(|| format!("package {name} outside the workspace: {manifest}"))?;
        dirs.insert(dir.to_owned(), name.to_owned());
        let paths = p["dependencies"].as_array().into_iter().flatten();
        let paths = paths.filter_map(|d| d["path"].as_str());
        deps.insert(
            name.to_owned(),
            paths
                .filter_map(|d| d.strip_prefix(&prefix))
                .map(|d| format!("{d}/"))
                .collect(),
        );
    }
    let mut changed = BTreeSet::new();
    for file in &files {
        if LINT_RULES.contains(&file.as_str()) {
            return Ok(None);
        }
        if file == LOCK {
            let names: BTreeSet<&str> = dirs.values().map(String::as_str).collect();
            match lock_changes(root, since, &names)? {
                Some(packages) => changed.extend(packages),
                None => return Ok(None),
            }
            continue;
        }
        // The innermost package holding the file (packages nest: test plugins).
        let owner = dirs
            .iter()
            .filter(|(dir, _)| file.starts_with(dir.as_str()))
            .max_by_key(|(dir, _)| dir.len());
        match owner {
            Some((_, name)) => {
                changed.insert(name.clone());
            }
            None if outside_builds(file) => {}
            None => return Ok(None),
        }
    }
    // Reverse dependencies, until nothing new is reached.
    let mut affected = changed;
    loop {
        let more: Vec<String> = deps
            .iter()
            .filter(|(name, _)| !affected.contains(*name))
            .filter(|(_, on)| {
                on.iter()
                    .any(|d| dirs.get(d).is_some_and(|n| affected.contains(n)))
            })
            .map(|(name, _)| name.clone())
            .collect();
        if more.is_empty() {
            break;
        }
        affected.extend(more);
    }
    Ok(Some(affected.into_iter().collect()))
}

/// The workspace packages whose resolved dependencies (`Cargo.lock` in the work tree) reach a
/// lock entry that is new or differs from the one at `since`: a version, source, checksum or
/// dependency list changed. A dependency bumped or added changes its own entry, one removed the
/// list of the entry that had it, so every package that can build differently is among them.
/// `None` (the whole workspace) when the lock's other tables changed or it cannot be read.
fn lock_changes(
    root: &Path,
    since: &str,
    workspace: &BTreeSet<&str>,
) -> Result<Option<Vec<String>>> {
    let base = Command::new("git")
        .current_dir(root)
        .args(["show", &format!("{since}:{LOCK}")])
        .output()
        .map_err(|e| format!("git show {since}:{LOCK}: {e}"))?;
    let (Ok(head), true) = (
        std::fs::read_to_string(root.join(LOCK)),
        base.status.success(),
    ) else {
        return Ok(None);
    };
    let parse = |text: &str| text.parse::<toml::Table>().ok();
    let (Some(mut base), Some(mut head)) =
        (parse(&String::from_utf8_lossy(&base.stdout)), parse(&head))
    else {
        return Ok(None);
    };
    let (base_entries, head_entries) = (base.remove("package"), head.remove("package"));
    if base != head {
        return Ok(None);
    }
    let entries = |v: Option<toml::Value>| match v {
        Some(toml::Value::Array(a)) => a
            .into_iter()
            .filter_map(|e| match e {
                toml::Value::Table(t) => Some(t),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let (base_entries, head_entries): (Vec<toml::Table>, Vec<toml::Table>) =
        (entries(base_entries), entries(head_entries));
    let field = |t: &toml::Table, k: &str| {
        t.get(k)
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let key = |t: &toml::Table| (field(t, "name"), field(t, "version"), field(t, "source"));
    let base_keys: BTreeMap<_, _> = base_entries.iter().map(|t| (key(t), t)).collect();
    let keys: Vec<_> = head_entries.iter().map(key).collect();
    // Dependents of every entry; a dependency is `name`, `name version` or `name version (source)`.
    let mut dependents: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, entry) in head_entries.iter().enumerate() {
        let deps = entry.get("dependencies").and_then(toml::Value::as_array);
        for dep in deps.into_iter().flatten().filter_map(toml::Value::as_str) {
            let mut parts = dep.splitn(3, ' ');
            let (name, version) = (parts.next().unwrap_or_default(), parts.next());
            let source = parts
                .next()
                .map(|s| s.trim_start_matches('(').trim_end_matches(')'));
            let mut hits = keys.iter().enumerate().filter(|(_, (n, v, s))| {
                n == name && version.is_none_or(|w| v == w) && source.is_none_or(|w| s == w)
            });
            let (Some((d, _)), None) = (hits.next(), hits.next()) else {
                return Ok(None);
            };
            dependents.entry(d).or_default().push(i);
        }
    }
    let mut reached: BTreeSet<usize> = keys
        .iter()
        .enumerate()
        .filter(|(i, k)| base_keys.get(*k) != Some(&&head_entries[*i]))
        .map(|(i, _)| i)
        .collect();
    let mut todo: Vec<usize> = reached.iter().copied().collect();
    while let Some(i) = todo.pop() {
        for &d in dependents.get(&i).into_iter().flatten() {
            if reached.insert(d) {
                todo.push(d);
            }
        }
    }
    Ok(Some(
        reached
            .into_iter()
            .map(|i| &keys[i])
            .filter(|(name, _, source)| source.is_empty() && workspace.contains(name.as_str()))
            .map(|(name, _, _)| name.clone())
            .collect(),
    ))
}

/// Whether no build reads `file` ([`NO_BUILD_INPUT`]).
fn outside_builds(file: &str) -> bool {
    let listed = |p: &&str| {
        if p.ends_with('/') {
            file.starts_with(*p)
        } else {
            file == *p
        }
    };
    NO_BUILD_INPUT.iter().any(listed) && !BUILD_INPUT.iter().any(listed)
}

/// The NUL-separated paths `git` prints.
fn git(root: &Path, args: &[&str]) -> Result<Vec<String>> {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .map_err(|e| format!("git {}: {e}", args.join(" ")))?;
    if !out.status.success() {
        return Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out
        .stdout
        .split(|b| *b == 0)
        .filter(|f| !f.is_empty())
        .map(|f| String::from_utf8_lossy(f).into_owned())
        .collect())
}
