//! `cargo xtask size [--update]` and `cargo xtask size --binary <file> --key <os-arch/file>
//! [--update] [--warn]`: the binary size ratchet (#677).
//!
//! The release builds (fat LTO, one codegen unit) take too long for every check run, so CI
//! builds `hybrid` with the `release-fast` profile (the release profile without LTO, with 16
//! codegen units, `release-allocator` on) for its own target and holds its stripped size against
//! `size-baseline.toml` (`[release-fast]`, one entry per target). It is larger than the release
//! binary of the same target but grows with it: new code and data show in both. The release
//! workflow holds every release binary (stripped by the profile) against its `[release]` entry
//! the same way, with `--warn`, so a release is never held up by it.
//!
//! More than [`MAX_GROWTH_PERCENT`] above the baseline fails. `--update` records the current
//! size: raising the baseline is a deliberate, reviewed change.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::Result;

/// The baseline file, relative to the repository root.
const BASELINE: &str = "size-baseline.toml";
/// Growth beyond the baseline that fails the check.
const MAX_GROWTH_PERCENT: f64 = 5.0;
/// Shrinking more than this asks to lower the baseline.
const SHRINK_HINT_PERCENT: f64 = 5.0;
const USAGE: &str = "usage: cargo xtask size [--update] | cargo xtask size --binary <file> --key <os-arch/file> [--update] [--warn]";

/// `[release-fast]` by target triple, `[release]` by release artifact (`<os>-<arch>/<file>`).
#[derive(Default)]
struct Baseline {
    release_fast: BTreeMap<String, u64>,
    release: BTreeMap<String, u64>,
}

pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    let (mut update, mut warn) = (false, false);
    let (mut binary, mut key) = (None, None);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match *arg {
            "--update" => update = true,
            "--warn" => warn = true,
            "--binary" => binary = Some(PathBuf::from(it.next().ok_or(USAGE)?)),
            "--key" => key = Some((*it.next().ok_or(USAGE)?).to_owned()),
            _ => return Err(USAGE.to_owned()),
        }
    }
    let path = root.join(BASELINE);
    let mut baseline = read(&path)?;
    let (table, key, size, what) = match (binary, key) {
        (Some(file), Some(key)) => {
            let size = std::fs::metadata(&file)
                .map_err(|e| format!("{}: {e}", file.display()))?
                .len();
            (&mut baseline.release, key, size, "release")
        }
        (None, None) => {
            let target = host_target()?;
            let size = release_fast_size(root, &target)?;
            (&mut baseline.release_fast, target, size, "release-fast")
        }
        _ => return Err(USAGE.to_owned()),
    };
    let label = format!("hybrid ({what}, {key})");
    if update {
        table.insert(key, size);
        std::fs::write(&path, render(&baseline)).map_err(|e| format!("{BASELINE}: {e}"))?;
        println!("{label}: {} recorded in {BASELINE}", mb(size));
        return Ok(());
    }
    let Some(&base) = table.get(&key) else {
        return report(
            warn,
            &format!(
                "{label}: {}, no entry in {BASELINE}; `cargo xtask size --update` records it",
                mb(size)
            ),
        );
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "binary sizes are far below 2^52"
    )]
    let change = (size as f64 / base as f64 - 1.0) * 100.0;
    let line = format!(
        "{label}: {}, baseline {} ({change:+.1} %, limit +{MAX_GROWTH_PERCENT} %)",
        mb(size),
        mb(base)
    );
    if change > MAX_GROWTH_PERCENT {
        return report(
            warn,
            &format!(
                "{line}. Find what grew and shrink it; if the growth is intended, record it with \
                 `cargo xtask size --update` (docs/development.md, \"Binary size\")."
            ),
        );
    }
    println!("{line}");
    if change < -SHRINK_HINT_PERCENT {
        println!("smaller than recorded: `cargo xtask size --update` lowers the baseline");
    }
    Ok(())
}

/// A failed check: an error, or with `--warn` a warning (a GitHub annotation in Actions).
fn report(warn: bool, message: &str) -> Result<()> {
    if !warn {
        return Err(message.to_owned());
    }
    if std::env::var_os("GITHUB_ACTIONS").is_some() {
        println!("::warning::{message}");
    } else {
        println!("warning: {message}");
    }
    Ok(())
}

fn mb(bytes: u64) -> String {
    #[expect(
        clippy::cast_precision_loss,
        reason = "binary sizes are far below 2^52"
    )]
    let mb = bytes as f64 / 1e6;
    format!("{mb:.2} MB ({bytes} bytes)")
}

/// The target `cargo build` builds for without `--target`.
fn host_target() -> Result<String> {
    let out = Command::new("rustc")
        .arg("-vV")
        .output()
        .map_err(|e| format!("rustc -vV: {e}"))?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("host: "))
        .map(str::to_owned)
        .ok_or_else(|| "rustc -vV names no host target".to_owned())
}

/// Builds `hybrid` with the release-fast profile and returns its stripped size.
fn release_fast_size(root: &Path, target: &str) -> Result<u64> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let status = Command::new(cargo)
        .current_dir(root)
        .args([
            "build",
            "--profile",
            "release-fast",
            "--locked",
            "-p",
            "hybrid",
        ])
        .args(["--features", "release-allocator"])
        .status()
        .map_err(|e| format!("cargo build: {e}"))?;
    if !status.success() {
        return Err(format!(
            "cargo build --profile release-fast failed ({status})"
        ));
    }
    let target_dir =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    let dir = target_dir.join("release-fast");
    if target.contains("windows") {
        // The symbols are in the .pdb next to it.
        let exe = dir.join("hybrid.exe");
        return std::fs::metadata(&exe)
            .map(|m| m.len())
            .map_err(|e| format!("{}: {e}", exe.display()));
    }
    // release-fast keeps the symbols (profiling); the release profile strips them.
    let stripped = dir.join("hybrid.size-stripped");
    let status = Command::new("strip")
        .arg("-o")
        .arg(&stripped)
        .arg(dir.join("hybrid"))
        .status()
        .map_err(|e| format!("strip (binutils): {e}"))?;
    if !status.success() {
        return Err(format!("strip failed ({status})"));
    }
    let size = std::fs::metadata(&stripped)
        .map_err(|e| format!("{}: {e}", stripped.display()))?
        .len();
    std::fs::remove_file(&stripped).map_err(|e| format!("{}: {e}", stripped.display()))?;
    Ok(size)
}

fn read(path: &Path) -> Result<Baseline> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Baseline::default()),
        Err(e) => return Err(format!("{BASELINE}: {e}")),
    };
    let doc: toml::Table = toml::from_str(&text).map_err(|e| format!("{BASELINE}: {e}"))?;
    let table = |name: &str| -> Result<BTreeMap<String, u64>> {
        let Some(t) = doc.get(name) else {
            return Ok(BTreeMap::new());
        };
        let t = t
            .as_table()
            .ok_or_else(|| format!("{BASELINE}: [{name}] is not a table"))?;
        t.iter()
            .map(|(k, v)| {
                let n = v
                    .as_integer()
                    .and_then(|n| u64::try_from(n).ok())
                    .ok_or_else(|| format!("{BASELINE}: {name}.{k} is not a size in bytes"))?;
                Ok((k.clone(), n))
            })
            .collect()
    };
    Ok(Baseline {
        release_fast: table("release-fast")?,
        release: table("release")?,
    })
}

fn render(baseline: &Baseline) -> String {
    let mut out = String::from(
        "# Binary sizes in bytes that `cargo xtask size` holds the builds against (#677); more than\n\
         # 5 % growth fails. Written by `cargo xtask size --update`, never edited by hand.\n\
         # [release-fast]: `cargo xtask size` (stripped release-fast build) per target; CI checks\n\
         # x86_64-unknown-linux-gnu. [release]: the release workflow's binaries per artifact\n\
         # (`cargo xtask size --binary <file> --key <os-arch/file> --warn`).\n",
    );
    for (name, table) in [
        ("release-fast", &baseline.release_fast),
        ("release", &baseline.release),
    ] {
        let _ = write!(out, "\n[{name}]\n");
        for (key, size) in table {
            let _ = writeln!(out, "\"{key}\" = {size}");
        }
    }
    out
}
