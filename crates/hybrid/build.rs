//! Embeds the short commit hash as `HYBRID_COMMIT`: from the environment variable of that
//! name (builds without `.git`, e.g. Docker), else from git, else `unknown`.
//!
//! Also puts the third-party licences into `OUT_DIR/THIRD-PARTY-LICENSES` for `license.rs`:
//! the file `HYBRID_THIRD_PARTY_LICENSES` names (release builds write it with
//! `scripts/release/third-party-licenses.py`), else a note; `HYBRID_THIRD_PARTY` says which.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=HYBRID_COMMIT");
    let commit = std::env::var("HYBRID_COMMIT")
        .ok()
        .filter(|commit| !commit.is_empty())
        .map(|commit| commit.chars().take(7).collect())
        .or_else(git_commit)
        .unwrap_or_else(|| "unknown".to_owned());
    println!("cargo:rustc-env=HYBRID_COMMIT={commit}");
    third_party();
    allocator();
    windows_stack();
}

/// On Windows the executable's header sets the stack of the main thread and of every thread
/// started without a size of its own (a JVM's threads without `-Xss`, the system's pools): the
/// same reservation as the server's own threads (`hybrid_platform::thread::STACK`) instead of
/// the linker's 1 MiB. Only touched pages take memory.
fn windows_stack() {
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") != "windows" {
        return;
    }
    let stack = if var("CARGO_CFG_TARGET_POINTER_WIDTH") == "64" {
        16 << 20
    } else {
        4 << 20
    };
    if var("CARGO_CFG_TARGET_ENV") == "msvc" {
        println!("cargo:rustc-link-arg-bins=/STACK:{stack}");
    } else {
        println!("cargo:rustc-link-arg-bins=-Wl,--stack,{stack}");
    }
}

/// Sets `alloc` to the allocator `src/alloc.rs` links: in the static (musl) builds and with the
/// feature `release-allocator` on Unix, jemalloc on x86-64 and mimalloc elsewhere (#591).
fn allocator() {
    println!("cargo:rustc-check-cfg=cfg(alloc, values(\"jemalloc\", \"mimalloc\"))");
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    let release = var("CARGO_CFG_TARGET_ENV") == "musl"
        || (std::env::var_os("CARGO_FEATURE_RELEASE_ALLOCATOR").is_some()
            && var("CARGO_CFG_TARGET_FAMILY")
                .split(',')
                .any(|f| f == "unix"));
    if release {
        let alloc = if var("CARGO_CFG_TARGET_ARCH") == "x86_64" {
            "jemalloc"
        } else {
            "mimalloc"
        };
        println!("cargo:rustc-cfg=alloc=\"{alloc}\"");
    }
}

fn third_party() {
    println!("cargo:rerun-if-env-changed=HYBRID_THIRD_PARTY_LICENSES");
    let out =
        PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("THIRD-PARTY-LICENSES");
    let source = std::env::var_os("HYBRID_THIRD_PARTY_LICENSES")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    let embedded = if let Some(path) = source {
        println!("cargo:rerun-if-changed={}", path.display());
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("HYBRID_THIRD_PARTY_LICENSES={}: {e}", path.display()));
        std::fs::write(&out, text).expect("write THIRD-PARTY-LICENSES");
        true
    } else {
        std::fs::write(
            &out,
            "This build does not include the third-party licences. Release builds do; \
             scripts/release/third-party-licenses.py writes them.\n",
        )
        .expect("write THIRD-PARTY-LICENSES");
        false
    };
    println!(
        "cargo:rustc-env=HYBRID_THIRD_PARTY={}",
        if embedded { "1" } else { "" }
    );
}

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    (output.status.success() && !text.trim().is_empty()).then(|| text.trim().to_owned())
}

fn git_commit() -> Option<String> {
    // Rebuild when HEAD moves: a commit, checkout or reset writes HEAD or its reflog.
    if let Some(dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        println!("cargo:rerun-if-changed={dir}/HEAD");
        println!("cargo:rerun-if-changed={dir}/logs/HEAD");
    }
    git(&["rev-parse", "--short=7", "HEAD"])
}
