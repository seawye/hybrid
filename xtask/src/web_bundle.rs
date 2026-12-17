//! `cargo xtask web-bundle <out dir>`: the versioned web bundle of a release. It holds the web
//! shell's module and runtime (`cargo xtask web`) with a `manifest.json` (version, commit, file
//! names, sizes and SHA-256). Every import between the files is relative, so the names stay as
//! they are; the bundle as a whole is content-addressed by the manifest's `hash`, and a website
//! serves it under `/runtime/<hash>/`. Written to `<out>/<name>/`, `<out>/<name>.tar.gz` and
//! `<out>/<name>.json` (the manifest again), `<name>` = `hybrid-<version>-mc<minecraft>-web`.
//! With LICENSE, NOTICE and the module's THIRD-PARTY-LICENSES (`scripts/release/
//! third-party-licenses.py`, needs cargo-about). No Mojang data: the runtime downloads the
//! Vanilla data from Mojang's CDN at the first start.

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use serde_json::json;
use sha2::Digest as _;

use crate::Result;

/// The runtime (`runtime.js`, the page's one import, and what it loads) followed by the
/// developer page, which imports the runtime relatively and so sits next to it.
const FILES: [&str; 14] = [
    "hybrid-web.wasm",
    "runtime.js",
    "store.js",
    "mirror.js",
    "files-worker.js",
    "host.js",
    "kernel.js",
    "thread.js",
    "wasi.js",
    "zip.js",
    "storage-opfs.js",
    "index.html",
    "app.js",
    "style.css",
];

/// `web-bundle <out dir>`.
pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    let [out] = args else {
        return Err("usage: cargo xtask web-bundle <out dir>".to_owned());
    };
    let built = crate::web::build(root)?;
    let name = format!(
        "hybrid-{}-mc{}-web",
        workspace_version(root)?,
        minecraft(root)?
    );
    let out = std::path::absolute(out).map_err(|e| format!("{out}: {e}"))?;
    let dir = out.join(&name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for file in FILES {
        let from = built.join(file);
        std::fs::copy(&from, dir.join(file)).map_err(|e| format!("{}: {e}", from.display()))?;
    }
    for file in ["LICENSE", "NOTICE"] {
        std::fs::copy(root.join(file), dir.join(file)).map_err(|e| format!("{file}: {e}"))?;
    }
    third_party(root, &dir.join("THIRD-PARTY-LICENSES"))?;
    let mut files = Vec::new();
    for file in FILES
        .into_iter()
        .chain(["LICENSE", "NOTICE", "THIRD-PARTY-LICENSES"])
    {
        let path = dir.join(file);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        files.push((file, bytes.len(), hex(&sha2::Sha256::digest(&bytes))));
    }
    let manifest = manifest(root, &files)?;
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())? + "\n";
    for path in [dir.join("manifest.json"), out.join(format!("{name}.json"))] {
        std::fs::write(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let archive = out.join(format!("{name}.tar.gz"));
    pack(root, &out, &name, &archive)?;
    println!(
        "web-bundle: {} (hash {}), {}",
        dir.display(),
        manifest["hash"].as_str().unwrap_or_default(),
        archive.display()
    );
    Ok(())
}

/// The manifest of the bundle's files (name, size, SHA-256 in lower-case hex). `hash` is the
/// first 16 hex digits of the SHA-256 over the `sha256sum` lines of every file in name order:
/// it changes with any file and names the bundle's folder on a website.
fn manifest(root: &Path, files: &[(&str, usize, String)]) -> Result<serde_json::Value> {
    let mut sorted = files.to_vec();
    sorted.sort_by_key(|(name, ..)| *name);
    let sums = sorted.iter().fold(String::new(), |mut s, (name, _, sha)| {
        let _ = writeln!(s, "{sha}  {name}");
        s
    });
    let hash = hex(&sha2::Sha256::digest(sums.as_bytes()));
    let list: Vec<_> = files
        .iter()
        .map(|(path, size, sha256)| json!({ "path": path, "size": size, "sha256": sha256 }))
        .collect();
    Ok(json!({
        "format": 1,
        "name": "hybrid-web",
        "version": workspace_version(root)?,
        "minecraft": minecraft(root)?,
        "commit": commit(root)?,
        "target": "wasm32-wasip1-threads",
        "hash": &hash[..16],
        "entry": "runtime.js",
        "wasm": "hybrid-web.wasm",
        "workers": { "kernel": "kernel.js", "thread": "thread.js", "files": "files-worker.js" },
        "storage": "storage-opfs.js",
        "page": "index.html",
        "files": list,
    }))
}

/// `<out>/<name>.tar.gz` of the folder `<out>/<name>/`, the same bytes for the same files (name
/// order, no owners, the commit's time, gzip without a time stamp).
fn pack(root: &Path, out: &Path, name: &str, archive: &Path) -> Result<()> {
    let time = git(root, &["log", "-1", "--format=%ct"])?;
    let status = Command::new("tar")
        .current_dir(out)
        .args(["--sort=name", "--owner=0", "--group=0", "--numeric-owner"])
        .arg(format!("--mtime=@{time}"))
        .args(["--use-compress-program", "gzip -9n", "-cf"])
        .arg(archive.file_name().ok_or("web-bundle: no archive name")?)
        .arg(name)
        .status()
        .map_err(|e| format!("tar: {e}"))?;
    if !status.success() {
        return Err(format!("web-bundle: tar failed ({status})"));
    }
    Ok(())
}

/// The licences of everything the module is built from besides Hybrid itself.
fn third_party(root: &Path, to: &Path) -> Result<()> {
    let status = Command::new("python3")
        .current_dir(root)
        .arg("scripts/release/third-party-licenses.py")
        .args([
            "--crate",
            "hybrid-web",
            "--target",
            "wasm32-wasip1-threads",
            "--output",
        ])
        .arg(to)
        .status()
        .map_err(|e| format!("python3: {e}"))?;
    if !status.success() {
        return Err(format!(
            "web-bundle: third-party licences failed ({status})"
        ));
    }
    Ok(())
}

/// `version` of `[workspace.package]` in `Cargo.toml`.
fn workspace_version(root: &Path) -> Result<String> {
    let cargo: toml::Table = crate::read(&root.join("Cargo.toml"))?
        .parse()
        .map_err(|e| format!("Cargo.toml: {e}"))?;
    cargo
        .get("workspace")
        .and_then(|w| w.get("package"))
        .and_then(|p| p.get("version"))
        .and_then(|v| v.as_str())
        .map(str::to_owned)
        .ok_or_else(|| "Cargo.toml: no [workspace.package] version".to_owned())
}

/// The pinned Minecraft version (`id` in `data/vanilla/version.toml`).
fn minecraft(root: &Path) -> Result<String> {
    let version: toml::Table = crate::read(&root.join("data/vanilla/version.toml"))?
        .parse()
        .map_err(|e| format!("version.toml: {e}"))?;
    version
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::to_owned)
        .ok_or_else(|| "version.toml: `id` is missing".to_owned())
}

fn commit(root: &Path) -> Result<String> {
    git(root, &["rev-parse", "HEAD"])
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !output.status.success() {
        return Err(format!("git {}: {}", args.join(" "), output.status));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::with_capacity(64), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}
