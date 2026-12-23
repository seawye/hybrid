//! Discovery, `plugin.toml`, package layout, load validation (architecture 6.6) and the load
//! order.
//!
//! A package is a directory or a zip file (`.soul`) with `plugin.toml` and the library at
//! `native/<target-triple>/<file>` (a directory may also hold the library next to
//! `plugin.toml`, which suits development builds).

use hybrid_platform::fs;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use hybrid_abi as abi;
use sha2::{Digest, Sha256};

/// The target triple of this server; libraries for other targets are refused.
pub const TARGET: &str = abi::TARGET;

/// Largest `plugin.toml` accepted.
const MAX_MANIFEST: u64 = 64 * 1024;
/// Largest library accepted from a `.soul`.
const MAX_LIBRARY: u64 = 512 * 1024 * 1024;

/// How a plugin is called from several threads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Threading {
    /// Never on two threads at once (the host holds a per-plugin lock around every call).
    Serialized,
    /// The plugin is thread-safe and may be called from several world threads at once.
    Concurrent,
}

/// `plugin.toml`.
#[derive(Clone, Debug)]
pub struct Manifest {
    /// Unique id: `[a-z0-9_-]`, 1 to 64 characters; also the name of the data folder.
    pub id: String,
    /// Display name.
    pub name: String,
    /// The plugin's version.
    pub version: String,
    /// Plugin API version the plugin needs, `major.minor`.
    pub api: (u16, u16),
    /// Base name of the library (`hello` → `libhello.so`, `hello.dll`, `libhello.dylib`).
    pub library: String,
    /// Plugins that must be loaded before this one.
    pub depends: Vec<String>,
    /// Plugins loaded before this one when present.
    pub soft_depends: Vec<String>,
    /// Threading mode.
    pub threading: Threading,
    /// What the plugin declares it uses (`files`, `network`, `admin`): shown, not enforced.
    pub uses: Vec<String>,
    /// Slots the plugin may fill (`chunk-generator`).
    pub provides: Vec<String>,
    /// What the plugin does, for `/version <plugin>`; may be empty.
    pub description: String,
    /// Its authors.
    pub authors: Vec<String>,
    /// Its website; may be empty.
    pub website: String,
    /// `sleep-safe`: it keeps nothing running for nobody, so a server with it loaded may sleep
    /// (`performance.sleep`); the sleep stops it and the wake starts it again.
    pub sleep_safe: bool,
}

fn strings(table: &toml::Table, key: &str) -> Result<Vec<String>, String> {
    match table.get(key) {
        None => Ok(Vec::new()),
        Some(toml::Value::Array(items)) if items.len() <= 64 => items
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("{key}: expected strings"))
            })
            .collect(),
        Some(_) => Err(format!("{key}: expected a list of at most 64 strings")),
    }
}

/// A library base name: 1 to 64 of `A-Z`, `a-z`, `0-9`, `_` and `-`, so that it stays a plain
/// file name inside the package and the cache.
fn valid_library(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub(crate) fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// The folders the server reads in a package folder: libraries, translations, and the content
/// of a package that is also a data or resource pack.
const PACKAGE_FOLDERS: [&str; 4] = [NATIVE, LANG, "data", "assets"];

/// The package folder with the libraries per target.
const NATIVE: &str = "native";
/// The package folder with the plugin's translations.
pub(crate) const LANG: &str = "lang";

/// Whether a child plugin may not have the id `id`: its folder lies in the package folder of
/// its hosting plugin, so it would be one the server reads the package from, or a name Windows
/// keeps for devices.
pub(crate) fn reserved_child_id(id: &str) -> bool {
    let device = id
        .strip_prefix("com")
        .or_else(|| id.strip_prefix("lpt"))
        .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
    device || PACKAGE_FOLDERS.contains(&id) || ["con", "prn", "aux", "nul"].contains(&id)
}

impl Manifest {
    /// Parses `plugin.toml`.
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let table: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
        let string = |key: &str| -> Result<Option<String>, String> {
            match table.get(key) {
                None => Ok(None),
                Some(toml::Value::String(s)) if s.len() <= 256 => Ok(Some(s.clone())),
                Some(_) => Err(format!("{key}: expected a string of at most 256 bytes")),
            }
        };
        let id = string("id")?.ok_or("id is missing")?;
        if !valid_id(&id) {
            return Err(format!("id {id:?}: use 1 to 64 of a-z, 0-9, _ and -"));
        }
        let api = string("api")?.ok_or("api is missing (e.g. api = \"1.0\")")?;
        let api = api
            .split_once('.')
            .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
            .ok_or_else(|| format!("api {api:?}: expected major.minor"))?;
        let threading = match string("threading")?.as_deref() {
            None | Some("serialized") => Threading::Serialized,
            Some("concurrent") => Threading::Concurrent,
            Some(other) => {
                return Err(format!(
                    "threading {other:?}: expected \"serialized\" or \"concurrent\""
                ));
            }
        };
        let library = string("library")?.unwrap_or_else(|| id.replace('-', "_"));
        if !valid_library(&library) {
            return Err(format!(
                "library {library:?}: use 1 to 64 of A-Z, a-z, 0-9, _ and -"
            ));
        }
        let depends = strings(&table, "depends")?;
        if let Some(bad) = depends.iter().find(|d| !valid_id(d)) {
            return Err(format!("depends: invalid id {bad:?}"));
        }
        Ok(Manifest {
            name: string("name")?.unwrap_or_else(|| id.clone()),
            version: string("version")?.unwrap_or_else(|| "0.0.0".to_owned()),
            library,
            api,
            depends,
            soft_depends: strings(&table, "soft-depends")?,
            threading,
            uses: strings(&table, "uses")?,
            provides: strings(&table, "provides")?,
            description: string("description")?.unwrap_or_default(),
            authors: strings(&table, "authors")?,
            website: string("website")?.unwrap_or_default(),
            sleep_safe: match table.get("sleep-safe") {
                None => false,
                Some(toml::Value::Boolean(b)) => *b,
                Some(_) => return Err("sleep-safe: expected true or false".to_owned()),
            },
            id,
        })
    }
}

/// The library file name of a base name on this platform.
pub fn library_file(name: &str) -> String {
    format!(
        "{}{name}{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    )
}

/// A discovered package, before loading.
#[derive(Debug)]
pub struct Package {
    /// The directory or `.soul` file.
    pub path: PathBuf,
    /// Its manifest.
    pub manifest: Manifest,
    /// The library for this target, copied into `plugins/.cache/` from the bytes that were
    /// hashed, so that the loaded file is the hashed one.
    pub library: PathBuf,
    /// SHA-256 of the library, hex.
    pub sha256: String,
}

/// Finds the packages in `dir`. Broken packages are logged and skipped.
pub fn discover(dir: &Path) -> Vec<Package> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    let mut packages = Vec::new();
    for path in paths {
        if !is_package(&path) {
            continue;
        }
        let result = if is_soul(&path) {
            open_soul(dir, &path)
        } else {
            open_dir(dir, &path)
        };
        match result {
            Ok(package) => packages.push(package),
            Err(e) => log::error!("Skipping plugin {}: {e}", path.display()),
        }
    }
    prune_cache(dir, &packages);
    packages
}

/// Removes the cached libraries no package in `dir` has any more (earlier builds).
fn prune_cache(dir: &Path, packages: &[Package]) {
    let Ok(entries) = fs::read_dir(dir.join(".cache")) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let hidden = entry
            .file_name()
            .to_str()
            .is_none_or(|n| n.starts_with('.'));
        if !hidden && path.is_file() && !packages.iter().any(|p| p.library == path) {
            // A library still mapped by this process cannot be removed on Windows.
            let _ = fs::remove_file(&path);
        }
    }
}

fn is_soul(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "soul")
}

/// Whether [`discover`] tries to load `path`: a `.soul` file or a directory with a
/// `plugin.toml`, not hidden.
fn is_package(path: &Path) -> bool {
    let hidden = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_none_or(|n| n.starts_with('.'));
    !hidden && (is_soul(path) || path.join("plugin.toml").is_file())
}

/// Whether a package is also a data pack: `pack.mcmeta` at its root (beside `data/`).
pub fn has_data_pack(path: &Path) -> bool {
    if !is_soul(path) {
        return path.join("pack.mcmeta").is_file();
    }
    fs::File::open(path)
        .ok()
        .and_then(|file| zip::ZipArchive::new(file).ok())
        .is_some_and(|mut zip| zip.by_name("pack.mcmeta").is_ok())
}

/// Whether `dir` holds a package [`discover`] would try to load (without opening it).
pub fn has_packages(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|entries| entries.flatten().any(|e| is_package(&e.path())))
}

/// The Paper and Spigot plugins in `dir`: `*.jar` files with a `plugin.yml` or
/// `paper-plugin.yml`, sorted. The Open Bukkit Layer (a package) loads them.
pub fn bukkit_jars(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut jars: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("jar"))
                && fs::File::open(path)
                    .ok()
                    .and_then(|file| zip::ZipArchive::new(file).ok())
                    .is_some_and(|zip| {
                        zip.index_for_name("plugin.yml").is_some()
                            || zip.index_for_name("paper-plugin.yml").is_some()
                    })
        })
        .collect();
    jars.sort();
    jars
}

/// The WebAssembly plugins in `dir`: `wasm/*.wasm` files, sorted. The WebAssembly plugin layer (a
/// package in `wasm/`) loads them.
pub fn wasm_plugins(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir.join("wasm")) else {
        return Vec::new();
    };
    let mut plugins: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|path| {
            // As the layer finds them.
            path.extension().is_some_and(|e| e == "wasm") && path.is_file()
        })
        .collect();
    plugins.sort();
    plugins
}

fn read_limited(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() as u64 > max {
        return Err(format!("{} is larger than {max} bytes", path.display()));
    }
    Ok(bytes)
}

fn open_dir(dir: &Path, path: &Path) -> Result<Package, String> {
    let text = String::from_utf8(read_limited(&path.join("plugin.toml"), MAX_MANIFEST)?)
        .map_err(|_| "plugin.toml is not UTF-8".to_owned())?;
    let manifest = Manifest::parse(&text).map_err(|e| format!("plugin.toml: {e}"))?;
    let file = library_file(&manifest.library);
    let read = |library: PathBuf| {
        library
            .is_file()
            .then(|| read_limited(&library, MAX_LIBRARY))
            .transpose()
    };
    let native = read(path.join(NATIVE).join(TARGET).join(&file))?;
    let bytes = match (native, read(path.join(&file))?) {
        (Some(native), Some(beside)) if native != beside => {
            return Err(format!(
                "it holds two different libraries, {file} and {NATIVE}/{TARGET}/{file}; delete \
                 the one that does not belong to it"
            ));
        }
        (Some(bytes), _) | (None, Some(bytes)) => bytes,
        (None, None) => return Err(format!("no library {NATIVE}/{TARGET}/{file}")),
    };
    let sha256 = hex(&Sha256::digest(&bytes));
    let library = stage(dir, &manifest.id, &file, &bytes, &sha256)?;
    Ok(Package {
        path: path.to_owned(),
        manifest,
        library,
        sha256,
    })
}

fn open_soul(dir: &Path, path: &Path) -> Result<Package, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut read = |name: &str, max: u64| -> Result<Vec<u8>, String> {
        let entry = zip
            .by_name(name)
            .map_err(|_| format!("{name} is missing"))?;
        let mut bytes = Vec::new();
        entry
            .take(max + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > max {
            return Err(format!("{name} is larger than {max} bytes"));
        }
        Ok(bytes)
    };
    let text = String::from_utf8(read("plugin.toml", MAX_MANIFEST)?)
        .map_err(|_| "plugin.toml is not UTF-8".to_owned())?;
    let manifest = Manifest::parse(&text).map_err(|e| format!("plugin.toml: {e}"))?;
    let file = library_file(&manifest.library);
    let bytes = read(&format!("{NATIVE}/{TARGET}/{file}"), MAX_LIBRARY)?;
    let sha256 = hex(&Sha256::digest(&bytes));
    let library = stage(dir, &manifest.id, &file, &bytes, &sha256)?;
    Ok(Package {
        path: path.to_owned(),
        manifest,
        library,
        sha256,
    })
}

/// A directory of the plugin folder `dir` that holds libraries to load (`.cache`, `.dev`), only
/// accessible to the server's user on Unix.
pub(crate) fn private_dir(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let cache = dir.join(name);
    fs::create_dir_all(&cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    fs::restrict_dir(&cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    Ok(cache)
}

/// Puts the library `bytes` with the hash `sha256` (hex) as `.cache/<id>-<sha256>-<file>` and
/// returns its path. A file already there is kept only if it still has that hash; otherwise it
/// is replaced atomically.
pub(crate) fn stage(
    dir: &Path,
    id: &str,
    file: &str,
    bytes: &[u8],
    sha256: &str,
) -> Result<PathBuf, String> {
    debug_assert!(valid_id(id) && !file.contains(['/', '\\']));
    let cache = private_dir(dir, ".cache")?;
    let name = format!("{id}-{sha256}-{file}");
    let library = cache.join(&name);
    if sha256_file(&library).ok().as_deref() != Some(sha256) {
        let temp = cache.join(format!(".{name}.{}.tmp", hybrid_platform::process::id()));
        let written = fs::write(&temp, bytes).and_then(|()| fs::rename(&temp, &library));
        if let Err(e) = written {
            let _ = fs::remove_file(&temp);
            return Err(format!("{}: {e}", library.display()));
        }
    }
    Ok(library)
}

/// SHA-256 of a file, hex.
pub fn sha256_file(path: &Path) -> Result<String, String> {
    let bytes = read_limited(path, MAX_LIBRARY)?;
    Ok(hex(&Sha256::digest(&bytes)))
}

/// SHA-256 of `bytes`, hex.
pub fn sha256_bytes(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// Orders packages so that dependencies come first; packages with missing dependencies or in
/// a cycle are logged and dropped. Ties keep the discovery order (sorted by path).
pub fn order(packages: Vec<Package>) -> Vec<Package> {
    let mut by_id: BTreeMap<String, Package> = BTreeMap::new();
    let mut discovery = Vec::new();
    for p in packages {
        if by_id.contains_key(&p.manifest.id) {
            log::error!(
                "Skipping plugin {}: a plugin with the id {} is already loaded",
                p.path.display(),
                p.manifest.id
            );
            continue;
        }
        discovery.push(p.manifest.id.clone());
        by_id.insert(p.manifest.id.clone(), p);
    }
    // Drop packages whose hard dependencies are missing, until nothing changes.
    loop {
        let missing: Vec<(String, String)> = by_id
            .values()
            .filter_map(|p| {
                p.manifest
                    .depends
                    .iter()
                    .find(|d| !by_id.contains_key(*d))
                    .map(|d| (p.manifest.id.clone(), d.clone()))
            })
            .collect();
        if missing.is_empty() {
            break;
        }
        for (id, dependency) in missing {
            log::error!("Skipping plugin {id}: it depends on {dependency}, which is not loaded");
            by_id.remove(&id);
        }
    }
    let mut ordered = Vec::new();
    let mut done: Vec<String> = Vec::new();
    while !by_id.is_empty() {
        let ready = discovery.iter().find(|id| {
            by_id.get(*id).is_some_and(|p| {
                p.manifest
                    .depends
                    .iter()
                    .chain(&p.manifest.soft_depends)
                    .all(|d| done.contains(d) || !by_id.contains_key(d) || d == *id)
            })
        });
        if let Some(id) = ready.cloned() {
            if let Some(p) = by_id.remove(&id) {
                ordered.push(p);
            }
            done.push(id);
        } else {
            for id in by_id.keys() {
                log::error!("Skipping plugin {id}: its dependencies form a cycle");
            }
            break;
        }
    }
    ordered
}

/// What a plugin library says it was built for (from its plugin info).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Built {
    /// The ABI version.
    pub(crate) abi: (u16, u16),
    /// [`abi::panic_strategy`].
    pub(crate) panic_strategy: u32,
    /// The target triple.
    pub(crate) target: abi::Str,
    /// The data version, 0 for any.
    pub(crate) data_version: i32,
}

/// Checks the ABI version a library was built for against this host's.
pub(crate) fn check_abi(major: u16, minor: u16) -> Result<(), String> {
    if major != abi::ABI_MAJOR || minor > abi::ABI_MINOR {
        return Err(format!(
            "built for plugin API {major}.{minor}, this server has {}.{}",
            abi::ABI_MAJOR,
            abi::ABI_MINOR
        ));
    }
    Ok(())
}

/// Checks what a library was built for against this host and the manifest (architecture 6.6,
/// steps 3 and 4).
pub(crate) fn validate(info: &Built, manifest: &Manifest, data_version: i32) -> Result<(), String> {
    let (major, minor) = info.abi;
    check_abi(major, minor)?;
    let (asked_major, asked_minor) = manifest.api;
    if asked_major != major || asked_minor > abi::ABI_MINOR {
        return Err(format!(
            "plugin.toml asks for plugin API {asked_major}.{asked_minor}, the library was built \
             for {major}.{minor}"
        ));
    }
    if info.panic_strategy != abi::panic_strategy::UNWIND {
        return Err(
            "built with panic = \"abort\"; a panic would kill the server. Build it with \
             panic = \"unwind\""
                .to_owned(),
        );
    }
    // SAFETY: the plugin's strings are static.
    let target = unsafe { info.target.to_str() }.unwrap_or_default();
    if target != TARGET {
        return Err(format!("built for {target}, this server runs on {TARGET}"));
    }
    if info.data_version != 0 && info.data_version != data_version {
        return Err(format!(
            "built for data version {}, this server has {data_version}",
            info.data_version
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = hybrid_platform::env::temp_dir().join(format!(
            "hybrid-loader-{name}-{}",
            hybrid_platform::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        assert!(fs::create_dir_all(&dir).is_ok());
        dir
    }

    #[test]
    fn a_library_name_must_be_a_plain_file_name() {
        let parse = |library: &str| {
            Manifest::parse(&format!(
                "id = \"a\"\napi = \"1.0\"\nlibrary = {library:?}\n"
            ))
        };
        assert!(parse("Hello_world-2").is_ok());
        for bad in ["../../../x", "a/b", "a\\b", "a.b", "", "C:x"] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_folder_with_two_different_libraries_is_refused() {
        let dir = temp_dir("two-libraries");
        let package = dir.join("hello");
        let file = library_file("hello");
        let native = package.join("native").join(TARGET);
        assert!(fs::create_dir_all(&native).is_ok());
        let manifest = "id = \"hello\"\napi = \"1.0\"\n";
        assert!(fs::write(package.join("plugin.toml"), manifest).is_ok());
        assert!(fs::write(native.join(&file), b"build 1").is_ok());
        assert_eq!(discover(&dir).len(), 1, "only in native/");
        assert!(fs::write(package.join(&file), b"build 1").is_ok());
        assert_eq!(discover(&dir).len(), 1, "the same library twice");
        assert!(fs::write(package.join(&file), b"build 2").is_ok());
        let refused = open_dir(&dir, &package).err().unwrap_or_default();
        assert!(refused.contains("two different libraries"), "{refused:?}");
        assert!(discover(&dir).is_empty());
        assert!(fs::remove_dir_all(package.join("native")).is_ok());
        assert_eq!(discover(&dir).len(), 1, "only beside plugin.toml");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_loaded_copy_is_the_hashed_one() {
        let dir = temp_dir("stage");
        let package = dir.join("hello");
        let file = library_file("hello");
        assert!(fs::create_dir_all(&package).is_ok());
        assert!(
            fs::write(
                package.join("plugin.toml"),
                "id = \"hello\"\napi = \"1.0\"\n"
            )
            .is_ok()
        );
        assert!(fs::write(package.join(&file), b"build 1").is_ok());
        let first = discover(&dir);
        assert_eq!(first.len(), 1);
        let sha = hex(&Sha256::digest(b"build 1"));
        assert_eq!(first[0].sha256, sha);
        assert_eq!(
            first[0].library,
            dir.join(".cache").join(format!("hello-{sha}-{file}"))
        );
        // A tampered cache file is replaced, not loaded.
        assert!(fs::write(&first[0].library, b"planted").is_ok());
        let again = discover(&dir);
        assert_eq!(
            fs::read(&again[0].library).ok().as_deref(),
            Some(&b"build 1"[..])
        );
        // A new build replaces the old copy.
        assert!(fs::write(package.join(&file), b"build 2").is_ok());
        let second = discover(&dir);
        assert_eq!(
            fs::read(&second[0].library).ok().as_deref(),
            Some(&b"build 2"[..])
        );
        assert!(!first[0].library.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
