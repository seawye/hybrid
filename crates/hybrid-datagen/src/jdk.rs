//! The JDK the data pipeline runs Mojang's server jar and our extractor on: one of the machine,
//! or else a pinned Eclipse Temurin build downloaded into the cache. Kept apart from
//! [`crate::vanilla`]: a new pin changes no extracted data, so it must not change the cache key.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::Result;
use crate::vanilla::{download, progress, remove_dir, run, sha256_file};

/// The pinned JDK downloads (Eclipse Temurin from Adoptium's GitHub releases): Java major
/// version, OS, architecture, archive name, SHA-256. Nothing else is ever downloaded and run; a
/// new version needs its new sums (`<archive>.sha256.txt` next to each asset).
const PINNED: &[(u64, &str, &str, &str, &str)] = &[
    (
        25,
        "linux",
        "x86_64",
        "OpenJDK25U-jdk_x64_linux_hotspot_25.0.5.1_2.tar.gz",
        "760f91b22c3efc9bd1b64ff950598231be82928cc807e30691a0e7a2995a62c0",
    ),
    (
        25,
        "linux",
        "aarch64",
        "OpenJDK25U-jdk_aarch64_linux_hotspot_25.0.5.1_2.tar.gz",
        "c37879e0d08eeb1baa69fcbb7758cd455b7b1c0ceab1e2a136ccb1713c530984",
    ),
    (
        25,
        "macos",
        "x86_64",
        "OpenJDK25U-jdk_x64_mac_hotspot_25.0.5.1_2.tar.gz",
        "b4b96fb7b9babd1b4faab1238e1835d0d7dd77b0690d220643c749a9ac00db36",
    ),
    (
        25,
        "macos",
        "aarch64",
        "OpenJDK25U-jdk_aarch64_mac_hotspot_25.0.5.1_2.tar.gz",
        "248353ea41be39d5d2c1c67c7ce0ae4d1668966aacd0c5308464bc1be42f677b",
    ),
    (
        25,
        "windows",
        "x86_64",
        "OpenJDK25U-jdk_x64_windows_hotspot_25.0.5.1_2.zip",
        "849d380ab0a64d9098e7d3a2de28beb73841c3b255c8284f019ccd8748c5eb5b",
    ),
];

/// The release the pinned archives belong to (URL-encoded `jdk-25.0.5.1+2`).
const PINNED_RELEASE: &str =
    "https://github.com/adoptium/temurin25-binaries/releases/download/jdk-25.0.5.1%2B2";

/// `HYBRID_JAVA_HOME`, then `JAVA_HOME`, then the tool on `PATH`.
pub fn java_tool(name: &str) -> PathBuf {
    for var in ["HYBRID_JAVA_HOME", "JAVA_HOME"] {
        if let Some(home) = std::env::var_os(var) {
            let tool = PathBuf::from(home).join("bin").join(exe(name));
            if tool.exists() {
                return tool;
            }
        }
    }
    PathBuf::from(name)
}

/// `name` with the platform's executable suffix.
pub(crate) fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// A JDK of at least Java `major`: `HYBRID_JAVA_HOME`, `JAVA_HOME`, GitHub's
/// `JAVA_HOME_<major>_X64`/`_ARM64`, the `java` on `PATH` (`None`), a JDK provisioned earlier in
/// `<cache>/jdk/<major>/`, or else the pinned Eclipse Temurin build ([`PINNED`], SHA-256 checked)
/// downloaded there, so a fresh machine needs no manual setup.
pub fn java_home(major: u64, cache: &Path) -> Result<Option<PathBuf>> {
    let suffix = if cfg!(target_arch = "aarch64") {
        "ARM64"
    } else {
        "X64"
    };
    let vars = [
        "HYBRID_JAVA_HOME".to_owned(),
        "JAVA_HOME".to_owned(),
        format!("JAVA_HOME_{major}_{suffix}"),
    ];
    for var in &vars {
        if let Some(home) = std::env::var_os(var).map(PathBuf::from)
            && is_jdk(&home, major)
        {
            return Ok(Some(home));
        }
    }
    if java_major(Path::new("java")).is_some_and(|m| m >= major)
        && Command::new("javac").arg("-version").output().is_ok()
    {
        return Ok(None);
    }
    // One provisioned JDK serves every version: Java runs the bytecode of older releases.
    let want = major.max(PROVISIONED_JDK);
    let jdks = cache.join("jdk");
    let dir = jdks.join(want.to_string());
    if let Some(home) = find_jdk(&dir, major) {
        return Ok(Some(home));
    }
    std::fs::create_dir_all(&jdks).map_err(|e| format!("{}: {e}", jdks.display()))?;
    let lock_path = jdks.join(format!("{want}.lock"));
    let lock =
        std::fs::File::create(&lock_path).map_err(|e| format!("{}: {e}", lock_path.display()))?;
    lock.lock()
        .map_err(|e| format!("{}: {e}", lock_path.display()))?;
    if find_jdk(&dir, major).is_none() {
        provision_jdk(want, &dir)?;
    }
    find_jdk(&dir, major)
        .map(Some)
        .ok_or_else(|| format!("{}: no JDK {want} after the download", dir.display()))
}

/// The Java version provisioned when the machine has no suitable JDK (at least the one the
/// jar asks for).
const PROVISIONED_JDK: u64 = 25;

/// Whether `home` is a JDK (java and javac) of at least Java `major`.
fn is_jdk(home: &Path, major: u64) -> bool {
    home.join("bin").join(exe("javac")).exists()
        && java_major(&home.join("bin").join(exe("java"))).is_some_and(|m| m >= major)
}

/// The JDK unpacked in `dir` (`<dir>/<jdk>/` or, on macOS, `<dir>/<jdk>/Contents/Home/`).
fn find_jdk(dir: &Path, major: u64) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .flat_map(|p| [p.clone(), p.join("Contents").join("Home")])
        .find(|home| is_jdk(home, major))
}

/// The major version `java -version` reports (`"25.0.1"` → 25, `"1.8.0_402"` → 8).
fn java_major(java: &Path) -> Option<u64> {
    let out = Command::new(java).arg("-version").output().ok()?;
    let text = String::from_utf8_lossy(&out.stderr);
    let version = text.split('"').nth(1)?;
    let mut parts = version.split(['.', '_', '-', '+']);
    let first: u64 = parts.next()?.parse().ok()?;
    if first == 1 {
        parts.next()?.parse().ok()
    } else {
        Some(first)
    }
}

/// Downloads the pinned Eclipse Temurin `major` (JDK) for this machine into `dir`.
fn provision_jdk(major: u64, dir: &Path) -> Result<()> {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let Some(&(_, _, _, name, sha256)) = PINNED
        .iter()
        .find(|(m, o, a, _, _)| *m == major && *o == os && *a == arch)
    else {
        return Err(format!(
            "no pinned JDK {major} for {os}-{arch}: install a JDK {major} and set JAVA_HOME \
             (or HYBRID_JAVA_HOME), or pin one in crates/hybrid-datagen/src/jdk.rs"
        ));
    };
    let link = format!("{PINNED_RELEASE}/{name}");
    progress(&format!("downloading JDK {major}: {link}"));
    remove_dir(dir)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let archive = dir.join(name);
    download(&link, &archive)?;
    let actual = sha256_file(&archive)?;
    if actual != sha256 {
        let _ = std::fs::remove_file(&archive);
        return Err(format!(
            "{name}: SHA-256 mismatch: expected {sha256}, got {actual}"
        ));
    }
    // tar unpacks .tar.gz everywhere and .zip on Windows (bsdtar).
    run(Command::new("tar")
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(dir))?;
    std::fs::remove_file(&archive).map_err(|e| format!("{}: {e}", archive.display()))
}
