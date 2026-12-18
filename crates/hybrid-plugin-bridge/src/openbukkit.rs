//! One-step setup of Paper and Spigot plugins (`plugins.openbukkit.auto-setup`): when `plugins/`
//! holds Bukkit plugin jars, the Open Bukkit Layer (a native plugin that hosts a
//! JVM) and a Java runtime are installed into `plugins/openbukkit/` before the plugins load.
//! The layer release is pinned with its SHA-256 per target (`openbukkit.txt`), and so is the
//! runtime, Eclipse Temurin from Adoptium (`java-runtime.txt`, the newest feature release; a
//! runtime in `plugins/openbukkit/runtime/` older than that is replaced). An installed layer older than
//! the pinned release is replaced by it (`plugins.openbukkit.auto-update`), as a whole: a start
//! after an interrupted update finds the old layer. Without Bukkit jars nothing happens; with
//! `plugins.openbukkit.pins` set, the layer only starts when every jar is pinned.

use hybrid_platform::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};
use hybrid_config::OpenBukkitRules;
use hybrid_plugin_host::loader;
use hybrid_protocol::text::style;

/// The pinned layer release (see the file).
const PINS: &str = include_str!("../openbukkit.txt");
/// The pinned Java runtime per target (see the file).
const RUNTIME_PINS: &str = include_str!("../java-runtime.txt");
/// The plugin id of the layer.
pub const LAYER_ID: &str = "openbukkit";
/// Where an update keeps the replaced layer until the new one is in place
/// (below `plugins/`).
const PREVIOUS_LAYER: &str = ".cache/openbukkit-previous";
/// The plugin id and folder of the layer before its rename (layer 0.1.30 and older).
pub const FORMER_LAYER_ID: &str = "bukkit";
/// Where the former layer's folder is kept once the Open Bukkit Layer replaces it (below
/// `plugins/`).
const FORMER_LAYER_KEPT: &str = ".cache/bukkit-former-layer";
/// Where the layer releases are published.
const RELEASES: &str = "https://github.com/seawye/hybrid-bukkit-layer/releases";
/// Oldest Java release the pinned layer runs on (an operator's Java of at least this is used as
/// it is): the pin's `java` line, which carries `java` of the layer's plugin.toml.
const JAVA: u32 = pinned_java(PINS.as_bytes());
const _: () = assert!(JAVA > 0, "openbukkit.txt has no line `java <release>`");

/// The release of the first line `java <release>` in `pins`; 0 without one.
const fn pinned_java(pins: &[u8]) -> u32 {
    let mut rest = pins;
    let mut line_start = true;
    while let [first, tail @ ..] = rest {
        if line_start && let [b'j', b'a', b'v', b'a', b' ', digits @ ..] = rest {
            return leading_number(digits);
        }
        line_start = *first == b'\n';
        rest = tail;
    }
    0
}

/// The decimal number at the start of `digits` (0 without one).
const fn leading_number(mut digits: &[u8]) -> u32 {
    let mut n = 0u32;
    while let [digit @ b'0'..=b'9', tail @ ..] = digits {
        n = n.saturating_mul(10).saturating_add((*digit - b'0') as u32);
        digits = tail;
    }
    n
}

type Result<T> = std::result::Result<T, String>;

/// The layer archive for this platform: file name, download URL and SHA-256.
struct Archive {
    version: String,
    file: String,
    url: String,
    sha256: String,
}

/// The pinned archive of this target, if the pinned release has one.
fn pinned(target: &str) -> Option<Archive> {
    let lines = PINS
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let mut version = None;
    for line in lines {
        if let Some(v) = line.strip_prefix("version ") {
            version = Some(v.trim().to_owned());
            continue;
        }
        let (Some(version), Some((sha256, file))) =
            (&version, line.split_once(char::is_whitespace))
        else {
            continue;
        };
        let file = file.trim().trim_start_matches('*');
        if file == format!("{LAYER_ID}-{version}-{target}.tar.gz") {
            return Some(Archive {
                url: format!("{RELEASES}/download/v{version}/{file}"),
                file: file.to_owned(),
                sha256: sha256.to_ascii_lowercase(),
                version: version.clone(),
            });
        }
    }
    None
}

/// Whether the Bukkit jars in `plugins` may run: always without `plugins.openbukkit.pins`, else only
/// when every jar's SHA-256 is pinned. Logs the jars that are not. Checked at the start and
/// before every `hybrid plugins` operation that loads jars.
pub fn jars_allowed(plugins: &Path, rules: &OpenBukkitRules) -> bool {
    let pins: Vec<String> = rules
        .pins
        .split(',')
        .map(|pin| {
            pin.rsplit('=')
                .next()
                .unwrap_or(pin)
                .trim()
                .to_ascii_lowercase()
        })
        .filter(|pin| !pin.is_empty())
        .collect();
    if pins.is_empty() {
        return true;
    }
    let mut allowed = true;
    for jar in loader::bukkit_jars(plugins) {
        let sha256 = sha256_file(&jar).unwrap_or_default();
        if !pins.contains(&sha256) {
            log::error!(
                "{} (SHA-256 {sha256}) is not in plugins.openbukkit.pins: no Paper/Spigot plugin is \
                 loaded",
                jar.display()
            );
            allowed = false;
        }
    }
    allowed
}

/// Moves the layer of before the rename (`plugins/bukkit/`, plugin id `bukkit`) to
/// [`FORMER_LAYER_KEPT`] once the Open Bukkit Layer is installed. Both would load: each starts a
/// JVM of its own runtime in the server process, and the second one fails (its Java library
/// binds to the first JVM's: on Windows an access violation while it starts), besides loading
/// every Bukkit plugin twice. Returns whether the former layer is still in `plugins` (it could
/// not be moved): the server must then skip it.
pub fn retire_former(plugins: &Path) -> bool {
    let former = plugins.join(FORMER_LAYER_ID);
    let Ok(manifest) = fs::read_to_string(former.join("plugin.toml")) else {
        return false;
    };
    let field = |name: &str| {
        manifest.lines().find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim() == name).then(|| value.trim().trim_matches('"').to_owned())
        })
    };
    if field("id").as_deref() != Some(FORMER_LAYER_ID)
        || !plugins.join(LAYER_ID).join("plugin.toml").is_file()
    {
        return false;
    }
    let version = field("version").unwrap_or_default();
    let kept = plugins.join(FORMER_LAYER_KEPT);
    let _ = fs::remove_dir_all(&kept);
    let moved = kept
        .parent()
        .is_some_and(|parent| fs::create_dir_all(parent).is_ok())
        && fs::rename(&former, &kept).is_ok();
    if moved {
        log::warn!(
            "{} (the Bukkit layer {version} from before its rename) is moved to {}: the Open Bukkit \
             Layer in {} replaces it, and both in one server stop it. Settings of its config.toml \
             can be carried over to the new one by hand.",
            former.display(),
            kept.display(),
            plugins.join(LAYER_ID).display()
        );
    } else {
        log::error!(
            "{} (the Bukkit layer {version} from before its rename) could not be moved away and is \
             not loaded: the Open Bukkit Layer in {} replaces it. Delete the folder.",
            former.display(),
            plugins.join(LAYER_ID).display()
        );
    }
    !moved
}

/// Puts the layer an interrupted update moved away back in place.
fn recover(plugins: &Path) {
    let previous = plugins.join(PREVIOUS_LAYER);
    let layer = plugins.join(LAYER_ID);
    if previous.is_dir() && !layer.exists() {
        match fs::rename(&previous, &layer) {
            Ok(()) => log::warn!(
                "An update of the Open Bukkit Layer was interrupted: {} is restored",
                layer.display()
            ),
            Err(e) => log::error!("Cannot restore {}: {e}", layer.display()),
        }
    }
}

/// Installs what the Paper and Spigot plugins in `plugins` need, as far as `rules` allow.
/// Failures are logged; the server starts anyway (the layer then reports what is missing).
///
/// Downloads run one after another (side by side they slow each other down far more than
/// they gain), the unpacking beside them: the Java runtime downloads first, then the layer
/// while the runtime unpacks.
pub fn prepare(plugins: &Path, rules: &OpenBukkitRules) {
    let jars = loader::bukkit_jars(plugins);
    if jars.is_empty() {
        return;
    }
    recover(plugins);
    let layer = plugins.join(LAYER_ID);
    let installed = layer.join("plugin.toml").is_file();
    let outdated = if installed { outdated(&layer) } else { None };
    // The layer's archive holds no runtime and no `config.toml`: a layer installed now finds
    // the same Java as before.
    let java = java_found(&layer);
    let runtime = layer.join("runtime");
    let pinned_java = pinned_runtime(RUNTIME_PINS, loader::TARGET)
        .map_or_else(|_| JAVA.to_string(), |(version, ..)| version);
    let stale = rules.auto_setup && java && runtime_outdated(&layer, &pinned_java);
    if installed && java && !stale && outdated.is_none() {
        return;
    }
    let names = jars
        .iter()
        .filter_map(|p| p.file_name()?.to_str())
        .collect::<Vec<_>>()
        .join(", ");
    log::info!(
        "Found {} Paper/Spigot plugin(s) ({names}). They run on the Open Bukkit Layer.",
        jars.len()
    );
    let pinned = pinned(loader::TARGET);
    let will_have_layer = installed || (rules.auto_setup && pinned.is_some());
    let java_job = ((!java || stale) && will_have_layer && rules.auto_setup).then(|| {
        if stale {
            log::info!(
                "The Java runtime in {} is older than Eclipse Temurin {pinned_java}: updating \
                 it, so plugins built for newer Java run ...",
                runtime.display()
            );
        } else {
            log::info!(
                "No Java {JAVA} runtime found: downloading Eclipse Temurin {pinned_java} into {} \
                 (once) ...",
                runtime.display()
            );
        }
        let staging = plugins.join(".cache").join("java-runtime");
        let (done, fetched) = std::sync::mpsc::channel();
        let job = hybrid_platform::thread::named("Java runtime".into()).spawn(move || {
            let downloaded = move || {
                let _ = done.send(());
            };
            fetch_java(&staging, downloaded).map(|name| (name, staging))
        });
        // Ends with the download (or the thread).
        let _ = fetched.recv();
        job
    });
    if let Some((old, archive)) = outdated {
        update(plugins, rules, &old, &archive);
    } else if !installed {
        install(plugins, rules, pinned);
    }
    if java && !stale {
        return;
    }
    let Some(job) = java_job else {
        if will_have_layer {
            log::warn!(
                "No Java {JAVA} runtime for the Open Bukkit Layer and plugins.openbukkit.auto-setup is \
                 off. Unpack a Java {JAVA} runtime (e.g. Eclipse Temurin from \
                 https://adoptium.net) into {}, or set JAVA_HOME or jvm.java-home in {}.",
                runtime.display(),
                layer.join("config.toml").display()
            );
        }
        return;
    };
    let fetched = job
        .map_err(|e| e.to_string())
        .and_then(|job| {
            job.join()
                .unwrap_or_else(|_| Err("the download panicked".into()))
        })
        .and_then(|(name, staging)| {
            if !layer.join("plugin.toml").is_file() {
                // The layer could not be installed: its runtime is not kept either.
                let _ = remove_dir(&staging);
                return Ok(None);
            }
            remove_dir(&runtime)?;
            fs::rename(&staging, &runtime).map_err(|e| format!("{}: {e}", runtime.display()))?;
            Ok(Some(name))
        });
    match fetched {
        Ok(Some(name)) => log::info!("Java runtime {name} installed in {}.", runtime.display()),
        Ok(None) => {}
        Err(e) if stale => log::warn!(
            "Cannot update the Java runtime in {}: {e}. Plugins run on the one there.",
            runtime.display()
        ),
        Err(e) => log::error!(
            "Cannot download a Java {JAVA} runtime: {e}. Unpack a Java {JAVA} runtime into {}, \
             or set JAVA_HOME.",
            runtime.display()
        ),
    }
}

/// Installs the pinned layer `archive` into `plugins/openbukkit/`, as far as `rules` allow.
fn install(plugins: &Path, rules: &OpenBukkitRules, archive: Option<Archive>) {
    let layer = plugins.join(LAYER_ID);
    let Some(archive) = archive else {
        log::warn!(
            "There is no released Open Bukkit Layer for this Hybrid version on {} yet. Build it \
             (https://github.com/seawye/hybrid-bukkit-layer, scripts/build.sh) and copy \
             build/dist/plugins/openbukkit/ to {}.",
            loader::TARGET,
            layer.display()
        );
        return;
    };
    if !rules.auto_setup {
        log::warn!(
            "The Open Bukkit Layer is not installed and plugins.openbukkit.auto-setup is off. Download \
             {} (SHA-256 {}) and put it into {}; the next start unpacks it.",
            archive.url,
            archive.sha256,
            plugins.display()
        );
        return;
    }
    log::info!("Installing the Open Bukkit Layer {} ...", archive.version);
    match install_layer(plugins, &archive) {
        Ok(()) => log::info!(
            "Open Bukkit Layer {} installed in {}.",
            archive.version,
            layer.display()
        ),
        Err(e) => log::error!(
            "Cannot install the Open Bukkit Layer: {e}. Download {} (SHA-256 {}) and put it into {}; \
             the next start unpacks it.",
            archive.url,
            archive.sha256,
            plugins.display()
        ),
    }
}

/// The installed layer's version and the pinned archive, when the installed one is older. A
/// version that is not `<number>.<number>...` (a build of its own) is never replaced.
fn outdated(layer: &Path) -> Option<(String, Archive)> {
    let archive = pinned(loader::TARGET)?;
    let installed = fs::read_to_string(layer.join("plugin.toml"))
        .ok()?
        .parse::<hybrid_config::toml::Table>()
        .ok()?
        .get("version")?
        .as_str()?
        .to_owned();
    let key = |v: &str| {
        v.split('.')
            .map(|part| part.parse::<u64>().ok())
            .collect::<Option<Vec<_>>>()
    };
    (key(&installed)? < key(&archive.version)?).then_some((installed, archive))
}

/// Replaces the installed layer `old` with the pinned `archive`, as far as `rules` allow.
fn update(plugins: &Path, rules: &OpenBukkitRules, old: &str, archive: &Archive) {
    let layer = plugins.join(LAYER_ID);
    if !rules.auto_update {
        log::info!(
            "The Open Bukkit Layer in {} is {old}; this Hybrid version is made for {}. It stays \
             on {old} (plugins.openbukkit.auto-update is off).",
            layer.display(),
            archive.version
        );
        return;
    }
    if !rules.auto_setup && !plugins.join(&archive.file).is_file() {
        log::warn!(
            "The Open Bukkit Layer in {} is {old}; this Hybrid version is made for {}. \
             plugins.openbukkit.auto-setup is off: download {} (SHA-256 {}) into {}; the next start \
             updates the layer.",
            layer.display(),
            archive.version,
            archive.url,
            archive.sha256,
            plugins.display()
        );
        return;
    }
    log::info!(
        "Updating the Open Bukkit Layer in {} from {old} to {}, the release made for this Hybrid \
         version (its Java runtime and config.toml stay) ...",
        layer.display(),
        archive.version
    );
    match install_layer(plugins, archive) {
        Ok(()) => {
            let line = format!(
                "Open Bukkit Layer updated from {old} to {}.",
                archive.version
            );
            log::info!("{}", style::console(style::SUCCESS, line));
        }
        Err(e) => log::error!(
            "Cannot update the Open Bukkit Layer to {}: {e}. It stays on {old}. Download {} (SHA-256 \
             {}) into {}; the next start updates it.",
            archive.version,
            archive.url,
            archive.sha256,
            plugins.display()
        ),
    }
}

/// A bundled layer archive placed alongside the `hybrid` executable (release zip/tarball or
/// server jar unpack directory), avoiding network downloads on private builds.
fn bundled_archive(file: &str) -> Option<PathBuf> {
    let candidate = hybrid_platform::env::current_exe()
        .ok()?
        .parent()?
        .join(file);
    candidate.is_file().then_some(candidate)
}

/// Unpacks the layer archive (`plugins/<file>`, then alongside the server executable, else
/// downloaded into `plugins/.cache/`) into `plugins/`: it holds `openbukkit/`.
fn install_layer(plugins: &Path, archive: &Archive) -> Result<()> {
    let local = plugins.join(&archive.file);
    let (path, actual) = if local.is_file() {
        (local, None)
    } else if let Some(bundled) = bundled_archive(&archive.file) {
        log::info!("Using bundled Open Bukkit Layer {}", bundled.display());
        (bundled, None)
    } else {
        let cache = plugins.join(".cache");
        fs::create_dir_all(&cache).map_err(|e| format!("{}: {e}", cache.display()))?;
        let path = cache.join(&archive.file);
        let cached = sha256_file(&path).ok();
        let actual = if cached.as_deref() == Some(archive.sha256.as_str()) {
            cached
        } else {
            log::debug!("Downloading {}", archive.url);
            let what = format!("the Open Bukkit Layer {}", archive.version);
            Some(download(&archive.url, &path, &what)?)
        };
        (path, actual)
    };
    let actual = match actual {
        Some(actual) => actual,
        None => sha256_file(&path)?,
    };
    if actual != archive.sha256 {
        return Err(format!(
            "{}: SHA-256 is {actual}, expected {}",
            path.display(),
            archive.sha256
        ));
    }
    let staging = plugins.join(".cache").join("openbukkit");
    unpack(&path, &staging)?;
    let unpacked = staging.join(LAYER_ID);
    if !unpacked.join("plugin.toml").is_file() {
        return Err(format!("{} has no openbukkit/plugin.toml", archive.file));
    }
    swap_in(plugins, &unpacked)?;
    remove_dir(&staging)?;
    Ok(())
}

/// Makes the unpacked layer `unpacked` the layer in `plugins/openbukkit/`. Files of an earlier
/// install (config, libraries, runtime) are carried over, the layer's own files are replaced;
/// its adapters (`compat/`) are all its own, so older ones are not carried over. The old layer
/// stays whole in [`PREVIOUS_LAYER`] until the new one is in place.
fn swap_in(plugins: &Path, unpacked: &Path) -> Result<()> {
    let layer = plugins.join(LAYER_ID);
    let previous = plugins.join(PREVIOUS_LAYER);
    remove_dir(&previous)?;
    if layer.exists() {
        fs::rename(&layer, &previous).map_err(|e| format!("{}: {e}", layer.display()))?;
    }
    let compat = previous.join("compat");
    let swapped = if previous.is_dir() {
        carry_over(&previous, unpacked, &|path| path == compat)
    } else {
        Ok(())
    }
    .and_then(|()| fs::rename(unpacked, &layer).map_err(|e| format!("{}: {e}", layer.display())));
    if swapped.is_err() {
        recover(plugins);
        return swapped;
    }
    remove_dir(&previous)
}

/// Links (or copies) the entries of `from` that `to` lacks into `to`, through directories both
/// have; `from` stays as it is. Entries `skip` names are left out.
fn carry_over(from: &Path, to: &Path, skip: &dyn Fn(&Path) -> bool) -> Result<()> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if skip(&source) || (target.exists() && !(kind.is_dir() && target.is_dir())) {
            continue;
        }
        if kind.is_dir() {
            carry_over(&source, &target, skip)?;
        } else if kind.is_symlink() {
            copy_link(&source, &target)?;
        } else if fs::hard_link(&source, &target).is_err() {
            fs::copy(&source, &target).map_err(|e| format!("{}: {e}", target.display()))?;
        }
    }
    Ok(())
}

/// Recreates the symbolic link `source` (runtimes have some) as `target`.
fn copy_link(source: &Path, target: &Path) -> Result<()> {
    let link = fs::read_link(source).map_err(|e| format!("{}: {e}", source.display()))?;
    fs::symlink(&link, target, source.is_dir()).map_err(|e| format!("{}: {e}", target.display()))
}

/// The pinned Java runtime of `target`: `(version, file name, URL, SHA-256)`.
fn pinned_runtime(pins: &str, target: &str) -> Result<(String, String, String, String)> {
    let mut version = None;
    for line in pins.lines().map(str::trim) {
        if let Some(v) = line.strip_prefix("version ") {
            version = Some(v.trim().to_owned());
            continue;
        }
        let mut fields = line.split_whitespace();
        let (Some(t), Some(sha256), Some(url)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if t != target || line.starts_with('#') {
            continue;
        }
        let version = version.ok_or("java-runtime.txt: no version line")?;
        let name = url.rsplit('/').next().unwrap_or_default();
        let plain = !name.starts_with('.')
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'));
        if !url.starts_with("https://") || !plain || sha256.len() != 64 {
            return Err(format!("java-runtime.txt: invalid line for {target}"));
        }
        return Ok((
            version,
            name.to_owned(),
            url.to_owned(),
            sha256.to_ascii_lowercase(),
        ));
    }
    Err(format!("no pinned Java {JAVA} runtime for {target}"))
}

/// Downloads the pinned Eclipse Temurin (JRE) for this machine and unpacks it into
/// `staging/<name>/` (emptied first); returns the name. The archive is checked against its
/// pinned SHA-256 (hashed while it downloads) before it is unpacked. `downloaded` is called
/// when the download is through.
fn fetch_java(staging: &Path, downloaded: impl FnOnce()) -> Result<String> {
    let (version, name, link, sha256) = pinned_runtime(RUNTIME_PINS, loader::TARGET)?;
    // Windows runtimes come as .zip, the others as .tar.gz.
    let Some(base) = name
        .strip_suffix(".tar.gz")
        .or_else(|| name.strip_suffix(".zip"))
        .map(str::to_owned)
    else {
        return Err(format!(
            "{name}: only .tar.gz and .zip runtimes are unpacked"
        ));
    };
    let cache = staging.parent().unwrap_or(staging);
    fs::create_dir_all(cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    let archive = cache.join(&name);
    log::debug!("Downloading {link}");
    let fetched = download(
        &link,
        &archive,
        &format!("Eclipse Temurin {version} (Java runtime)"),
    );
    downloaded();
    let checked = fetched.and_then(|actual| {
        if actual == sha256 {
            Ok(())
        } else {
            Err(format!("{name}: SHA-256 is {actual}, expected {sha256}"))
        }
    });
    let unpacked = checked.and_then(|()| unpack(&archive, staging));
    let _ = fs::remove_file(&archive);
    if unpacked.is_err() {
        let _ = remove_dir(staging);
    }
    unpacked.map(|()| base)
}

/// Whether the layer in `layer` finds a Java runtime the way it searches: `jvm.java-home` of
/// its `config.toml` (trusted as set), `runtime/`, `$JAVA_HOME`, then `java` on the `PATH`.
fn java_found(layer: &Path) -> bool {
    if configured_java_home(layer) || runtime_home(&layer.join("runtime")).is_some() {
        return true;
    }
    if hybrid_platform::env::var_os("JAVA_HOME")
        .is_some_and(|home| usable_java(Path::new(&home)))
    {
        return true;
    }
    hybrid_platform::env::var_os("PATH").is_some_and(|path| {
        hybrid_platform::env::split_paths(&path)
            .map(|dir| dir.join(format!("java{}", std::env::consts::EXE_SUFFIX)))
            .filter(|java| java.is_file())
            .filter_map(|java| fs::canonicalize(java).ok())
            .any(|java| {
                java.parent()
                    .and_then(Path::parent)
                    .is_some_and(usable_java)
            })
    })
}

/// The Java home in `runtime` (itself or one directory below, as an archive unpacks; macOS
/// runtimes below that in `Contents/Home`).
fn runtime_home(runtime: &Path) -> Option<PathBuf> {
    if usable_java(runtime) {
        return Some(runtime.to_owned());
    }
    fs::read_dir(runtime)
        .ok()?
        .flatten()
        .flat_map(|e| [e.path().join("Contents/Home"), e.path()])
        .find(|home| usable_java(home))
}

/// Whether the layer runs on the runtime in `<layer>/runtime/` (no `jvm.java-home` set) and
/// that is older than the pinned release `pinned` (by `JAVA_RUNTIME_VERSION` of its `release`
/// file; a runtime without one is kept).
fn runtime_outdated(layer: &Path, pinned: &str) -> bool {
    if configured_java_home(layer) {
        return false;
    }
    let Some(home) = runtime_home(&layer.join("runtime")) else {
        return false;
    };
    let Ok(release) = fs::read_to_string(home.join("release")) else {
        return false;
    };
    let field = |key: &str| {
        release
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .map(|v| v.trim_matches('"').to_owned())
    };
    field("JAVA_RUNTIME_VERSION=")
        .or_else(|| field("JAVA_VERSION="))
        .is_some_and(|installed| version_numbers(&installed) < version_numbers(pinned))
}

/// The numbers of a Java version (`27.0.1.1+4` → `[27, 0, 1, 1, 4]`), up to the first part
/// that is none.
fn version_numbers(version: &str) -> Vec<u64> {
    version
        .split(['.', '_', '-', '+'])
        .map_while(|part| part.parse().ok())
        .collect()
}

/// Whether the layer's `config.toml` sets `jvm.java-home`.
fn configured_java_home(layer: &Path) -> bool {
    configured_java_home_path(layer).is_some()
}

/// The `java` binary of the runtime installed for the layer in `plugins/openbukkit/` (its
/// `jvm.java-home` or `runtime/`), else of `$JAVA_HOME` or the `PATH`; `None` without one.
/// Never downloads one.
pub fn java_binary(plugins: &Path) -> Option<PathBuf> {
    let layer = plugins.join(LAYER_ID);
    configured_java_home_path(&layer)
        .or_else(|| runtime_home(&layer.join("runtime")))
        .map(|home| {
            home.join("bin")
                .join(format!("java{}", std::env::consts::EXE_SUFFIX))
        })
        .filter(|java| java.is_file())
        .or_else(hybrid_base::jmath::JavaMath::find_java)
}

/// The `jvm.java-home` the layer's `config.toml` sets, if any.
fn configured_java_home_path(layer: &Path) -> Option<PathBuf> {
    fs::read_to_string(layer.join("config.toml"))
        .ok()
        .and_then(|text| text.parse::<hybrid_config::toml::Table>().ok())
        .and_then(|table| {
            table
                .get("jvm")?
                .get("java-home")?
                .as_str()
                .map(PathBuf::from)
        })
        .filter(|home| !home.as_os_str().is_empty())
}

/// Whether `home` is a Java home with `libjvm` (`bin/server/jvm.dll` on Windows) of at least
/// Java [`JAVA`] (by its `release` file; a home without one is taken as it is).
fn usable_java(home: &Path) -> bool {
    let libjvm = home
        .join(if cfg!(windows) { "bin" } else { "lib" })
        .join("server")
        .join(loader::library_file("jvm"));
    if !libjvm.is_file() {
        return false;
    }
    let Ok(release) = fs::read_to_string(home.join("release")) else {
        return true;
    };
    release
        .lines()
        .find_map(|line| line.strip_prefix("JAVA_VERSION="))
        .map(|v| v.trim_matches('"'))
        .and_then(|v| {
            let mut parts = v.split(['.', '_', '-', '+']);
            let first: u32 = parts.next()?.parse().ok()?;
            if first == 1 {
                parts.next()?.parse().ok()
            } else {
                Some(first)
            }
        })
        .is_none_or(|major| major >= JAVA)
}

fn agent() -> hybrid_platform::http::Client {
    hybrid_platform::http::Client::new(&hybrid_platform::http::Config {
        connect: Some(std::time::Duration::from_secs(30)),
        send: Some(std::time::Duration::from_secs(30)),
        response: Some(std::time::Duration::from_secs(60)),
        per_read: Some(std::time::Duration::from_secs(60)),
        https_only: true,
        ..hybrid_platform::http::Config::default()
    })
}

/// Downloads `url` (the download `what`, for the log) to `to` (through `<to>.part`); returns
/// its SHA-256 (hex), hashed while it downloads.
fn download(url: &str, to: &Path, what: &str) -> Result<String> {
    let part = to.with_extension("part");
    let result = (|| {
        let mut file = std::io::BufWriter::with_capacity(
            256 * 1024,
            fs::File::create(&part).map_err(|e| format!("{}: {e}", part.display()))?,
        );
        let response = agent().get(url).call().map_err(|e| format!("{url}: {e}"))?;
        let total = response
            .header("content-length")
            .and_then(|v| v.parse().ok());
        let body = response.into_reader(1 << 30);
        let mut reader = hybrid_datapack::download::Progress::new(body, what, total).quiet();
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = reader.read(&mut buf).map_err(|e| format!("{url}: {e}"))?;
            let Some(chunk) = buf.get(..n).filter(|c| !c.is_empty()) else {
                break;
            };
            hasher.update(chunk);
            file.write_all(chunk)
                .map_err(|e| format!("{}: {e}", part.display()))?;
        }
        file.flush()
            .map_err(|e| format!("{}: {e}", part.display()))?;
        drop(file);
        fs::rename(&part, to).map_err(|e| format!("{}: {e}", to.display()))?;
        Ok(hex(&hasher.finalize()))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

/// Unpacks a `.tar.gz` or `.zip` into `dir` (emptied first); entries cannot leave `dir`.
fn unpack(archive: &Path, dir: &Path) -> Result<()> {
    remove_dir(dir)?;
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let file = fs::File::open(archive).map_err(|e| format!("{}: {e}", archive.display()))?;
    if archive.extension().is_some_and(|e| e == "zip") {
        return zip::ZipArchive::new(std::io::BufReader::new(file))
            .and_then(|mut zip| zip.extract(dir))
            .map_err(|e| format!("{}: {e}", archive.display()));
    }
    // One thread inflates, this one writes the files: side by side they take about half as
    // long as one after the other.
    let fail = |e: std::io::Error| format!("{}: {e}", archive.display());
    let (reader, writer) = std::io::pipe().map_err(fail)?;
    std::thread::scope(|scope| {
        let inflate = scope.spawn(move || {
            let mut gz = flate2::read::GzDecoder::new(std::io::BufReader::new(file));
            let mut out = std::io::BufWriter::with_capacity(1 << 20, writer);
            std::io::copy(&mut gz, &mut out)?;
            out.flush()
        });
        let mut tar = tar::Archive::new(std::io::BufReader::with_capacity(1 << 20, reader));
        tar.set_preserve_permissions(true);
        let unpacked = match tar.unpack(dir) {
            // The padding after the last entry is read too, so the inflating thread ends.
            Ok(()) => std::io::copy(&mut tar.into_inner(), &mut std::io::sink()).map(drop),
            Err(e) => {
                // Stops the inflating thread.
                drop(tar);
                Err(e)
            }
        };
        let inflated = inflate
            .join()
            .unwrap_or_else(|_| Err(std::io::Error::other("the inflating thread panicked")));
        match (inflated, unpacked) {
            // The inflating thread stopped because the files could not be written.
            (Err(i), Err(u)) if i.kind() == std::io::ErrorKind::BrokenPipe => Err(fail(u)),
            (inflated, unpacked) => inflated.and(unpacked).map_err(fail),
        }
    })
}

fn remove_dir(dir: &Path) -> Result<()> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", dir.display()))
        }
        _ => Ok(()),
    }
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::with_capacity(64), |mut s, b| {
        use std::fmt::Write as _;
        let _ = write!(s, "{b:02x}");
        s
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layer_pin_names_its_java_release() {
        assert_eq!(pinned_java(b"# java 99\nversion 1.2.3\njava 27\n"), 27);
        assert_eq!(pinned_java(b"version 1.2.3\n"), 0);
    }

    /// Every pinned runtime is new enough for the pinned layer.
    #[test]
    fn every_runtime_pin_runs_the_layer() {
        for line in RUNTIME_PINS.lines().filter(|l| l.starts_with("version ")) {
            let version = line.trim_start_matches("version ");
            let feature = version_numbers(version).first().copied().unwrap_or(0);
            assert!(
                feature >= u64::from(JAVA),
                "Java {version} is older than Java {JAVA}"
            );
        }
    }

    #[test]
    fn pins_parse() {
        assert!(super::pinned("no-such-target").is_none());
        let target = hybrid_plugin_host::loader::TARGET;
        if let Some(archive) = super::pinned(target) {
            assert_eq!(archive.sha256.len(), 64);
            assert!(archive.url.ends_with(&archive.file));
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = hybrid_platform::env::temp_dir().join(format!(
            "hybrid-{name}-{}",
            hybrid_platform::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        assert!(fs::create_dir_all(&dir).is_ok());
        dir
    }

    fn write(path: &Path, text: &str) {
        assert!(fs::create_dir_all(path.parent().unwrap_or(path)).is_ok());
        assert!(fs::write(path, text).is_ok());
    }

    #[test]
    fn every_runtime_pin_is_https_with_a_plain_file_name() {
        for target in [
            "x86_64-unknown-linux-gnu",
            "aarch64-unknown-linux-gnu",
            "x86_64-apple-darwin",
            "aarch64-apple-darwin",
            "x86_64-pc-windows-msvc",
        ] {
            let pin = pinned_runtime(RUNTIME_PINS, target);
            assert!(
                pin.as_ref()
                    .is_ok_and(|(_, name, url, _)| url.ends_with(name.as_str())),
                "{pin:?}"
            );
        }
        let line = |url: &str| format!("version 1\nt {} {url}\n", "0".repeat(64));
        assert!(pinned_runtime(&line("https://example.invalid/a/jre.tar.gz"), "t").is_ok());
        assert!(pinned_runtime(&line("http://example.invalid/jre.tar.gz"), "t").is_err());
        assert!(pinned_runtime(&line("https://example.invalid/a/.."), "t").is_err());
        assert!(pinned_runtime(&line("https://example.invalid/a%2F..%2Fx.zip"), "t").is_err());
        assert!(pinned_runtime(&line("https://example.invalid/jre.zip"), "other").is_err());
    }

    #[test]
    fn an_older_runtime_in_runtime_is_replaced() {
        let layer = temp_dir("runtime-age");
        write(
            &layer
                .join("runtime/jdk/lib/server")
                .join(loader::library_file("jvm")),
            "",
        );
        if cfg!(windows) {
            write(
                &layer
                    .join("runtime/jdk/bin/server")
                    .join(loader::library_file("jvm")),
                "",
            );
        }
        let release = |v: &str| write(&layer.join("runtime/jdk/release"), v);
        release("JAVA_VERSION=\"25.0.5\"\nJAVA_RUNTIME_VERSION=\"25.0.5.1+2\"\n");
        assert!(runtime_outdated(&layer, "27.0.1.1+4"));
        assert!(!runtime_outdated(&layer, "25.0.5.1+2"));
        release("JAVA_VERSION=\"27.0.1.1\"\nJAVA_RUNTIME_VERSION=\"27.0.1.1+4\"\n");
        assert!(!runtime_outdated(&layer, "26.0.2.1+1"));
        release("JAVA_VERSION=\"25.0.5\"\nJAVA_RUNTIME_VERSION=\"25.0.5.1+2\"\n");
        write(
            &layer.join("config.toml"),
            "[jvm]\njava-home = \"/opt/java\"\n",
        );
        assert!(!runtime_outdated(&layer, "27.0.1.1+4"));
        let _ = fs::remove_dir_all(&layer);
    }

    #[test]
    fn an_update_replaces_the_layer_whole_and_keeps_its_data() {
        let plugins = temp_dir("layer-swap");
        let layer = plugins.join(LAYER_ID);
        write(&layer.join("plugin.toml"), "old");
        write(&layer.join("config.toml"), "mine");
        write(&layer.join("runtime/jre/release"), "JAVA_VERSION=25");
        write(&layer.join("compat/old.jar"), "old adapter");
        let unpacked = plugins.join(".cache/openbukkit/openbukkit");
        write(&unpacked.join("plugin.toml"), "new");
        write(&unpacked.join("compat/new.jar"), "new adapter");
        assert_eq!(swap_in(&plugins, &unpacked), Ok(()));
        let read = |path: &str| fs::read_to_string(layer.join(path)).ok();
        assert_eq!(read("plugin.toml").as_deref(), Some("new"));
        assert_eq!(read("config.toml").as_deref(), Some("mine"));
        assert_eq!(
            read("runtime/jre/release").as_deref(),
            Some("JAVA_VERSION=25")
        );
        assert_eq!(read("compat/new.jar").as_deref(), Some("new adapter"));
        assert_eq!(read("compat/old.jar"), None);
        assert!(!plugins.join(PREVIOUS_LAYER).exists());
        // An update interrupted after the old layer moved away: the next start restores it.
        assert!(fs::rename(&layer, plugins.join(PREVIOUS_LAYER)).is_ok());
        recover(&plugins);
        assert_eq!(read("plugin.toml").as_deref(), Some("new"));
        let _ = fs::remove_dir_all(&plugins);
    }

    #[test]
    fn the_former_layer_moves_away_once_the_open_bukkit_layer_is_there() {
        let plugins = temp_dir("former-layer");
        let manifest = "id = \"bukkit\"\nversion = \"0.1.30\"\nlibrary = \"hybrid_jvm\"\n";
        write(&plugins.join("bukkit/plugin.toml"), manifest);
        write(&plugins.join("bukkit/config.toml"), "mine");
        // Alone it stays: it is the server's Bukkit layer.
        assert!(!retire_former(&plugins));
        assert!(plugins.join("bukkit/plugin.toml").is_file());
        write(
            &plugins.join("openbukkit/plugin.toml"),
            "id = \"openbukkit\"\n",
        );
        assert!(!retire_former(&plugins));
        assert!(!plugins.join("bukkit").exists());
        let kept = plugins.join(FORMER_LAYER_KEPT);
        assert_eq!(
            fs::read_to_string(kept.join("config.toml")).ok().as_deref(),
            Some("mine")
        );
        // A plugin's own folder of that name is not the former layer.
        write(&plugins.join("bukkit/plugin.toml"), "id = \"other\"\n");
        assert!(!retire_former(&plugins));
        assert!(plugins.join("bukkit/plugin.toml").is_file());
        let _ = fs::remove_dir_all(&plugins);
    }

    #[test]
    fn pinned_jars_alone_start_the_layer() {
        use std::io::Write as _;
        let plugins = temp_dir("jar-pins");
        let jar = |name: &str, body: &str| {
            let file = fs::File::create(plugins.join(name)).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            assert!(
                zip.start_file("plugin.yml", zip::write::SimpleFileOptions::default())
                    .is_ok()
            );
            assert!(zip.write_all(body.as_bytes()).is_ok());
            assert!(zip.finish().is_ok());
            sha256_file(&plugins.join(name)).unwrap_or_default()
        };
        let a = jar("A.jar", "name: A");
        let b = jar("B.jar", "name: B");
        let rules = |pins: String| {
            use hybrid_config::RuleSet as _;
            let mut rules =
                hybrid_config::ServerRules::for_profile(hybrid_config::Profile::Vanilla)
                    .openbukkit;
            rules.pins = pins;
            rules
        };
        assert!(jars_allowed(&plugins, &rules(String::new())));
        assert!(!jars_allowed(&plugins, &rules(format!("A.jar={a}"))));
        assert!(jars_allowed(
            &plugins,
            &rules(format!("A.jar={a}, {}", b.to_uppercase()))
        ));
        let _ = fs::remove_dir_all(&plugins);
    }
}
