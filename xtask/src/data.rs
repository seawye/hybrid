//! `cargo xtask vanilla update|export`, `multiversion add`, `codegen`: the Vanilla data commands
//! on top of `hybrid-datagen` (the data itself lives in the per-machine cache, the
//! repository pins the versions).

use std::path::{Path, PathBuf};

use crate::cache::{self, Pin};
use crate::normalize::{self, Snapshot, VersionInfo};
use crate::vanilla::{self, Extracted, Extractor};
use crate::{Result, write};

/// The pin of an extracted version.
pub fn pin(info: &VersionInfo) -> Pin {
    Pin {
        id: info.id.clone(),
        jar_sha1: info.jar_sha1.clone(),
    }
}

/// Stores the normalised data of a fully extracted version in the cache.
pub fn store_full(root: &Path, x: &Extracted) -> Result<PathBuf> {
    cache::store(root, &pin(&x.info), Extractor::Full, |out| {
        normalize::run(
            &x.generated.join("reports"),
            &x.extracted,
            &x.inner_jar,
            &x.info,
            out,
        )
    })
}

/// The pin of the native version `x` (`data/vanilla/version.toml`): its info and the SHA-256 of
/// its inner server jar, without which the server downloads the whole jar on a first start.
pub fn pin_toml(x: &Extracted) -> Result<String> {
    let inner_sha256 = sha256_file(&x.inner_jar)?;
    Ok(format!(
        "{}server_inner_jar_sha256 = \"{inner_sha256}\"\n",
        x.info.to_toml()
    ))
}

/// `cargo xtask vanilla update [<version>] [--jar <server.jar>]`: extracts a version, stores
/// its data in the cache, pins it in `data/vanilla/version.toml` and prints a change report.
pub fn update(root: &Path, version: Option<&str>, local_jar: Option<&Path>) -> Result<()> {
    let before = Snapshot::load(&cache::current(root)?);
    let manifest = vanilla::manifest()?;
    let x = vanilla::extract(
        root,
        &root.join("target/vanilla"),
        &manifest,
        version,
        local_jar,
        Extractor::Full,
        None,
    )?;
    let dir = store_full(root, &x)?;
    write(&root.join("data/vanilla/version.toml"), &pin_toml(&x)?)?;
    let after = Snapshot::load(&dir);

    let report = normalize::change_report(&before, &after);
    let report_path = x.work.join("change-report.md");
    write(&report_path, &report)?;
    println!("{report}");
    println!("data: {}", dir.display());
    println!("change report: {}", report_path.display());
    Ok(())
}

/// `cargo xtask multiversion add <id>...`: extracts older versions for the multi-version layer,
/// stores their data in the cache and pins them in `data/multiversion/<id>/version.toml`.
pub fn multiversion_add(root: &Path, args: &[&str]) -> Result<()> {
    if args.is_empty() {
        return Err(crate::USAGE.to_owned());
    }
    let manifest = vanilla::manifest()?;
    for id in args {
        let x = vanilla::extract(
            root,
            &root.join("target/vanilla"),
            &manifest,
            Some(id),
            None,
            Extractor::Multiversion,
            None,
        )?;
        let dir = cache::store(root, &pin(&x.info), Extractor::Multiversion, |out| {
            crate::keep::keep(&x, out)
        })?;
        write(
            &root
                .join("data/multiversion")
                .join(&x.info.id)
                .join("version.toml"),
            &x.info.to_toml(),
        )?;
        println!("multiversion: pinned {} ({})", x.info.id, dir.display());
    }
    Ok(())
}

/// `cargo xtask vanilla export <dir>`: the data of all pinned versions in the layout
/// `HYBRID_DATA_DIR` expects (`vanilla/`, `multiversion/<id>/`), extracted first if needed:
/// for offline builds and build machines without Java.
pub fn export(root: &Path, args: &[&str]) -> Result<()> {
    let [dir] = args else {
        return Err(crate::USAGE.to_owned());
    };
    let out = PathBuf::from(dir);
    vanilla::remove_dir(&out)?;
    let jobs = std::thread::available_parallelism().map_or(2, |n| n.get().min(4));
    // The current version extracts beside the older ones (each entry has its own work folder):
    // on a missing cache their extractions overlap instead of running one after the other.
    let (current, kept) = std::thread::scope(|s| {
        let current = s.spawn(|| cache::current(root));
        let kept = cache::kept(root, jobs);
        let current = current
            .join()
            .unwrap_or_else(|_| Err("the extraction of the current version panicked".to_owned()));
        (current, kept)
    });
    copy_dir(&current?, &out.join("vanilla"))?;
    for (pin, data) in cache::kept_pins(root)?.iter().zip(kept?) {
        copy_dir(&data, &out.join("multiversion").join(&pin.id))?;
    }
    println!("vanilla data exported to {}", out.display());
    Ok(())
}

/// `cargo xtask codegen [--check]`: generates the tables of `hybrid-data` and
/// `hybrid-multiversion` from the cached data into `target/generated/` for reading (the
/// build generates them itself); `--check` only generates them in memory.
pub fn codegen(root: &Path, check: bool) -> Result<()> {
    let current = cache::current(root)?;
    let jobs = std::thread::available_parallelism().map_or(2, |n| n.get().min(4));
    let kept = cache::kept(root, jobs)?;
    let sets = [
        ("hybrid-data", crate::codegen::generate(&current)?),
        (
            "hybrid-multiversion",
            crate::multiversion::generate(&current, &kept)?,
        ),
    ];
    if check {
        println!("codegen: the tables generate from the pinned data");
        return Ok(());
    }
    for (krate, files) in sets {
        let out = root.join("target/generated").join(krate);
        vanilla::remove_dir(&out)?;
        for (name, contents) in files {
            write(&out.join(name), &contents)?;
        }
        println!("codegen: wrote {}", out.display());
    }
    Ok(())
}

pub(crate) fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let path = entry
            .map_err(|e| format!("{}: {e}", from.display()))?
            .path();
        let Some(name) = path.file_name() else {
            continue;
        };
        if path.is_dir() {
            copy_dir(&path, &to.join(name))?;
        } else {
            std::fs::copy(&path, to.join(name)).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}

/// The SHA-256 of `path` in lower-case hex.
fn sha256_file(path: &Path) -> Result<String> {
    use sha2::Digest as _;
    use std::fmt::Write as _;
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(sha2::Sha256::digest(&bytes)
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        }))
}
