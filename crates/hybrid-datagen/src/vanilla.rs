//! Server jars: download with SHA-1 check, Mojang's data generator, the remapper for obfuscated
//! jars and our extractor (`tools/extractor`). The JDK they run on: [`crate::jdk`].

use std::fmt::Write as _;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;
use sha1::{Digest, Sha1};

use crate::Result;
pub use crate::fetch::{download, http_json};
use crate::jdk::exe;
pub use crate::jdk::{java_home, java_tool};
use crate::normalize::VersionInfo;

const MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

/// Quiet mode (build scripts): the output of Java and the progress lines are not printed; a
/// failing tool's output goes into the error instead.
static QUIET: AtomicBool = AtomicBool::new(false);

/// Turns quiet mode on (see [`QUIET`]).
pub fn set_quiet(quiet: bool) {
    QUIET.store(quiet, Ordering::Relaxed);
}

/// Prints a progress line unless quiet.
pub fn progress(line: &str) {
    if !QUIET.load(Ordering::Relaxed) {
        println!("{line}");
    }
}

/// Mojang's version manifest.
pub fn manifest() -> Result<Value> {
    http_json(MANIFEST)
}

/// A version's server jar run through Mojang's data generator and our extractor, in
/// `<work root>/<id>/`.
#[derive(Debug)]
pub struct Extracted {
    /// `release`, `snapshot`, ... from the manifest.
    pub kind: String,
    pub release_time: String,
    pub work: PathBuf,
    /// The unbundled server jar (classes and the built-in data pack).
    pub inner_jar: PathBuf,
    /// Datagen output (`reports/`).
    pub generated: PathBuf,
    /// Extractor output.
    pub extracted: PathBuf,
    /// Whether Mojang published mappings (none since the jars are unobfuscated).
    pub mappings: bool,
    pub info: VersionInfo,
}

/// Which extractor runs against a jar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extractor {
    /// Everything `data/vanilla/` needs (`Main`, needs the current API).
    Full,
    /// What `data/multiversion/` needs (`MultiversionMain`, runs against every version from
    /// 1.20.5 on; obfuscated jars are remapped with Mojang's mappings first).
    Multiversion,
}

/// Downloads (or takes) the server jar of `version` (default: the latest release) into
/// `<work_root>/<id>/`, verifies its SHA-1, fetches the mappings if there are any, and runs
/// datagen and the extractor (sources from `<root>/tools/extractor`). With `pinned_sha1` (the
/// repository's pin) the metadata must name exactly that jar, checked before anything is
/// downloaded or run.
pub fn extract(
    root: &Path,
    work_root: &Path,
    manifest: &Value,
    version: Option<&str>,
    local_jar: Option<&Path>,
    extractor: Extractor,
    pinned_sha1: Option<&str>,
) -> Result<Extracted> {
    let id = match version {
        Some(v) => v.to_owned(),
        None => str_at(manifest, &["latest", "release"])?.to_owned(),
    };
    let entry = manifest["versions"]
        .as_array()
        .and_then(|vs| vs.iter().find(|v| v["id"] == id.as_str()))
        .ok_or_else(|| format!("version {id} is not in the version manifest"))?;
    let meta = http_json(str_at(entry, &["url"])?)?;
    let jar_url = str_at(&meta, &["downloads", "server", "url"])?.to_owned();
    let jar_sha1 = str_at(&meta, &["downloads", "server", "sha1"])?.to_owned();
    if let Some(pinned) = pinned_sha1
        && pinned != jar_sha1
    {
        return Err(format!(
            "{id}: Mojang's manifest names server jar {jar_sha1}, but {pinned} is pinned"
        ));
    }
    let java_major = meta["javaVersion"]["majorVersion"].as_u64().unwrap_or(0);
    progress(&format!(
        "vanilla: extracting {id} (server.jar {jar_sha1}, Java {java_major})"
    ));
    let java_home = java_home(java_major, &crate::cache::cache_root(root))?;
    let java = |name: &str| match &java_home {
        Some(home) => home.join("bin").join(exe(name)),
        None => PathBuf::from(name),
    };

    let work = work_root.join(&id);
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let jar = work.join("server.jar");
    if let Some(local) = local_jar {
        std::fs::copy(local, &jar).map_err(|e| format!("{}: {e}", local.display()))?;
    } else if !jar.exists() || sha1_file(&jar)? != jar_sha1 {
        progress(&format!("downloading {jar_url}"));
        download(&jar_url, &jar)?;
    }
    let actual = sha1_file(&jar)?;
    if actual != jar_sha1 {
        return Err(format!(
            "server.jar SHA-1 mismatch: expected {jar_sha1}, got {actual}"
        ));
    }
    // The mappings come from the same metadata as the jar's SHA-1, which matches the pin.
    let mappings = match meta["downloads"]["server_mappings"]["url"].as_str() {
        Some(url) => {
            let sha1 = str_at(&meta, &["downloads", "server_mappings", "sha1"])?;
            let file = work.join("server_mappings.txt");
            if !file.exists() || sha1_file(&file)? != sha1 {
                progress(&format!("downloading {url}"));
                download(url, &file)?;
            }
            let actual = sha1_file(&file)?;
            if actual != sha1 {
                return Err(format!(
                    "server_mappings.txt SHA-1 mismatch: expected {sha1}, got {actual}"
                ));
            }
            true
        }
        None => false,
    };

    // Mojang's data generator. The bundler also unpacks the inner jar and its libraries.
    let generated = work.join("generated");
    remove_dir(&generated)?;
    run(Command::new(java("java"))
        .current_dir(&work)
        .arg("-DbundlerMainClass=net.minecraft.data.Main")
        .args(["-jar", "server.jar", "--reports", "--output", "generated"]))
    .map_err(|e| format!("{e}\n(datagen needs Java {java_major})"))?;

    let inner = work
        .join("versions")
        .join(&id)
        .join(format!("server-{id}.jar"));
    // Obfuscated jars (before 26.1) get Mojang's names, which the extractor is written against.
    let named = if mappings && extractor == Extractor::Multiversion {
        let named = work.join(format!("server-{id}-named.jar"));
        remap(
            root,
            &work_root.join("_remapper"),
            &java,
            &inner,
            &work.join("server_mappings.txt"),
            &named,
        )?;
        named
    } else {
        inner.clone()
    };
    let mut classpath = vec![named];
    collect_jars(&work.join("libraries"), &mut classpath)?;
    classpath.sort();
    let sep = if cfg!(windows) { ";" } else { ":" };
    let cp = classpath
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(sep);

    // Our extractor, compiled against exactly this jar. The golden harness is left out: it uses
    // much more of the game's API and must not stop the data of a new version.
    let classes = work.join("extractor-classes");
    remove_dir(&classes)?;
    let sources = extractor_sources(root, extractor)?;
    let main = match extractor {
        Extractor::Full => "dev.hybrid.extractor.Main",
        Extractor::Multiversion => "dev.hybrid.extractor.MultiversionMain",
    };
    run(Command::new(java("javac"))
        .args(["-encoding", "UTF-8", "-nowarn", "-d"])
        .arg(&classes)
        .arg("-cp")
        .arg(&cp)
        .args(&sources))?;
    let extracted = work.join("extracted");
    remove_dir(&extracted)?;
    run(Command::new(java("java"))
        .current_dir(&work)
        .arg("-cp")
        .arg(format!("{}{sep}{cp}", classes.display()))
        .arg(main)
        .arg(&extracted))?;

    let version_json: Value = serde_json::from_slice(&zip_entry(&inner, "version.json")?)
        .map_err(|e| format!("version.json: {e}"))?;
    let info = VersionInfo::new(&version_json, jar_url, jar_sha1)?;
    Ok(Extracted {
        kind: entry["type"].as_str().unwrap_or_default().to_owned(),
        release_time: entry["releaseTime"].as_str().unwrap_or_default().to_owned(),
        work,
        inner_jar: inner,
        generated,
        extracted,
        mappings,
        info,
    })
}

/// The extractor sources compiled for `extractor`, sorted. The golden harness is left out: it
/// uses much more of the game's API and must not stop the data of a new version.
pub fn extractor_sources(root: &Path, extractor: Extractor) -> Result<Vec<PathBuf>> {
    let mut sources = Vec::new();
    collect_files(&root.join("tools/extractor/src"), "java", &mut sources)?;
    sources.retain(|p| !p.components().any(|c| c.as_os_str() == "golden"));
    if extractor == Extractor::Multiversion {
        sources.retain(|p| p.ends_with("MultiversionMain.java") || p.ends_with("Packets.java"));
    }
    sources.sort();
    Ok(sources)
}

/// ASM (BSD-3-Clause) for the remapper, from Maven Central or its mirror: artifact, SHA-1.
const ASM: &[(&str, &str)] = &[
    ("asm", "2ceea6ab43bcae1979b2a6d85fc0ca429877e5ab"),
    ("asm-commons", "ab35de4c537184a09339069f1a3b3aacf2289149"),
    ("asm-tree", "b6b1b3366296163b4b1f540731aad0a2baa484d8"),
];
const ASM_VERSION: &str = "9.9.1";

/// Applies Mojang's mappings to an obfuscated jar (`tools/remapper/`). The result is kept.
fn remap(
    root: &Path,
    tools: &Path,
    java: &dyn Fn(&str) -> PathBuf,
    jar: &Path,
    mappings: &Path,
    out: &Path,
) -> Result<()> {
    if out.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(tools).map_err(|e| format!("{}: {e}", tools.display()))?;
    let mut classpath = Vec::new();
    for (artifact, sha1) in ASM {
        let file = tools.join(format!("{artifact}-{ASM_VERSION}.jar"));
        if !file.exists() || sha1_file(&file)? != *sha1 {
            crate::fetch::download_any(
                &crate::fetch::maven_central(&format!(
                    "org/ow2/asm/{artifact}/{ASM_VERSION}/{artifact}-{ASM_VERSION}.jar"
                )),
                &file,
            )?;
            if sha1_file(&file)? != *sha1 {
                return Err(format!("{}: SHA-1 mismatch", file.display()));
            }
        }
        classpath.push(file.display().to_string());
    }
    let sep = if cfg!(windows) { ";" } else { ":" };
    let classes = tools.join("classes");
    remove_dir(&classes)?;
    run(Command::new(java("javac"))
        .args(["-encoding", "UTF-8", "-nowarn", "-d"])
        .arg(&classes)
        .arg("-cp")
        .arg(classpath.join(sep))
        .arg(root.join("tools/remapper/Remap.java")))?;
    classpath.push(classes.display().to_string());
    let tmp = out.with_extension("part");
    run(Command::new(java("java"))
        .arg("-cp")
        .arg(classpath.join(sep))
        .arg("dev.hybrid.remapper.Remap")
        .arg(jar)
        .arg(mappings)
        .arg(&tmp))?;
    std::fs::rename(&tmp, out).map_err(|e| format!("{}: {e}", out.display()))
}

/// Runs a tool; quiet, its output goes into the error if it fails.
pub fn run(cmd: &mut Command) -> Result<()> {
    if QUIET.load(Ordering::Relaxed) {
        let out = cmd
            .output()
            .map_err(|e| format!("{}: {e}", cmd.get_program().display()))?;
        if out.status.success() {
            return Ok(());
        }
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let lines: Vec<&str> = text.lines().collect();
        let tail = lines[lines.len().saturating_sub(60)..].join("\n");
        return Err(format!(
            "{} failed: {}\n{tail}",
            cmd.get_program().display(),
            out.status
        ));
    }
    let status = cmd
        .status()
        .map_err(|e| format!("{}: {e}", cmd.get_program().display()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{} failed: {status}", cmd.get_program().display()))
    }
}

pub fn str_at<'a>(v: &'a Value, path: &[&str]) -> Result<&'a str> {
    path.iter()
        .fold(v, |v, k| &v[*k])
        .as_str()
        .ok_or_else(|| format!("missing {} in Mojang metadata", path.join(".")))
}

pub fn sha1_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hasher = Sha1::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = std::io::Read::read(&mut file, &mut buf)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().fold(String::new(), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    }))
}

pub fn sha256_file(path: &Path) -> Result<String> {
    use sha2::Sha256;
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Sha256::digest(&bytes)
        .iter()
        .fold(String::new(), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        }))
}

pub fn zip_entry(jar: &Path, name: &str) -> Result<Vec<u8>> {
    let file = std::fs::File::open(jar).map_err(|e| format!("{}: {e}", jar.display()))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("{}: {e}", jar.display()))?;
    let mut entry = zip
        .by_name(name)
        .map_err(|e| format!("{}!{name}: {e}", jar.display()))?;
    let mut buf = Vec::new();
    entry
        .read_to_end(&mut buf)
        .map_err(|e| format!("{}!{name}: {e}", jar.display()))?;
    Ok(buf)
}

pub fn remove_dir(dir: &Path) -> Result<()> {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", dir.display())),
    }
}

pub fn collect_jars(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    collect_files(dir, "jar", out)
}

pub fn collect_files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) -> Result<()> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        if path.is_dir() {
            collect_files(&path, ext, out)?;
        } else if path.extension().is_some_and(|e| e == ext) {
            out.push(path);
        }
    }
    Ok(())
}
