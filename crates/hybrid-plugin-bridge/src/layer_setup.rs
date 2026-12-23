//! Installing and updating a layer: a plugin package that hosts other plugins (the Open Bukkit
//! Layer for Paper and Spigot jars, the WebAssembly layer for `.wasm` components), released
//! apart from the server and pinned per Hybrid version with the SHA-256 of its archive per
//! target (a pin file: a line `version <x.y.z>`, then the lines of the release's SHA256SUMS,
//! `<sha256>  <id>-<version>-<target>.tar.gz`). The archive is taken from `plugins/` when it is
//! there, else downloaded into `plugins/.cache/`, checked by SHA-256 and unpacked into
//! `plugins/<id>/`. An update replaces the layer as a whole; files of the layer folder that the
//! archive does not hold (the operator's) stay, and a start after an interrupted update finds
//! the old layer.

use hybrid_platform::fs;
use std::io::{Read as _, Write as _};
use std::path::Path;

use hybrid_plugin_host::loader;
use hybrid_protocol::text::style;
use sha2::{Digest as _, Sha256};

pub(crate) type Result<T> = std::result::Result<T, String>;

/// A layer released apart from the server.
pub(crate) struct Layer {
    /// Its plugin id, folder below `plugins/` and archive name prefix.
    pub id: &'static str,
    /// Its name in the log ("Open Bukkit Layer").
    pub name: &'static str,
    /// The text of its pin file.
    pub pins: &'static str,
    /// Where its releases are published.
    pub releases: &'static str,
    /// Its settings group (`plugins.<group>`, with `auto-setup` and `auto-update`).
    pub settings: &'static str,
    /// Its repository and the command that builds it into `build/dist/plugins/<id>/`.
    pub build: &'static str,
    /// What an update keeps, for the log ("its Java runtime and config.toml").
    pub kept: &'static str,
    /// Folders of the layer that are all its own: an update does not carry older ones over.
    pub own: &'static [&'static str],
}

/// The layer archive for this platform: file name, download URL and SHA-256.
pub(crate) struct Archive {
    pub version: String,
    pub file: String,
    pub url: String,
    pub sha256: String,
}

impl Layer {
    /// The layer's folder.
    pub fn dir(&self, plugins: &Path) -> std::path::PathBuf {
        plugins.join(self.id)
    }

    /// Where an update keeps the replaced layer until the new one is in place (below
    /// `plugins/`).
    fn previous(&self, plugins: &Path) -> std::path::PathBuf {
        plugins.join(".cache").join(format!("{}-previous", self.id))
    }

    /// The pinned archive of `target`, if the pinned release has one.
    pub fn pinned(&self, target: &str) -> Option<Archive> {
        let lines = self
            .pins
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
            if file == format!("{}-{version}-{target}.tar.gz", self.id) {
                return Some(Archive {
                    url: format!("{}/download/v{version}/{file}", self.releases),
                    file: file.to_owned(),
                    sha256: sha256.to_ascii_lowercase(),
                    version: version.clone(),
                });
            }
        }
        None
    }

    /// Puts the layer an interrupted update moved away back in place.
    pub fn recover(&self, plugins: &Path) {
        let previous = self.previous(plugins);
        let layer = self.dir(plugins);
        if previous.is_dir() && !layer.exists() {
            match fs::rename(&previous, &layer) {
                Ok(()) => log::warn!(
                    "An update of the {} was interrupted: {} is restored",
                    self.name,
                    layer.display()
                ),
                Err(e) => log::error!("Cannot restore {}: {e}", layer.display()),
            }
        }
    }

    /// Installs the pinned layer `archive` into `plugins/<id>/`, as far as `auto_setup`
    /// allows; whether it is installed.
    pub fn install(&self, plugins: &Path, auto_setup: bool, archive: Option<Archive>) -> bool {
        let layer = self.dir(plugins);
        let Some(archive) = archive else {
            log::warn!(
                "There is no released {} for this Hybrid version on {} yet. Build it ({}) and \
                 copy build/dist/plugins/{}/ to {}.",
                self.name,
                loader::TARGET,
                self.build,
                self.id,
                layer.display()
            );
            return false;
        };
        if !auto_setup {
            log::warn!(
                "The {} is not installed and {}.auto-setup is off. Download {} (SHA-256 {}) and \
                 put it into {}; the next start unpacks it.",
                self.name,
                self.settings,
                archive.url,
                archive.sha256,
                plugins.display()
            );
            return false;
        }
        log::info!("Installing the {} {} ...", self.name, archive.version);
        match self.install_archive(plugins, &archive) {
            Ok(()) => {
                log::info!(
                    "{} {} installed in {}.",
                    self.name,
                    archive.version,
                    layer.display()
                );
                true
            }
            Err(e) => {
                log::error!(
                    "Cannot install the {}: {e}. Download {} (SHA-256 {}) and put it into {}; the \
                     next start unpacks it.",
                    self.name,
                    archive.url,
                    archive.sha256,
                    plugins.display()
                );
                false
            }
        }
    }

    /// The installed layer's version and the pinned archive, when the installed one is older.
    /// A version that is not `<number>.<number>...` (a build of its own) is never replaced.
    pub fn outdated(&self, plugins: &Path) -> Option<(String, Archive)> {
        let archive = self.pinned(loader::TARGET)?;
        let installed = fs::read_to_string(self.dir(plugins).join("plugin.toml"))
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

    /// Replaces the installed layer `old` with the pinned `archive`, as far as `auto_setup` and
    /// `auto_update` allow; whether it is replaced.
    pub fn update(
        &self,
        plugins: &Path,
        (auto_setup, auto_update): (bool, bool),
        old: &str,
        archive: &Archive,
    ) -> bool {
        let layer = self.dir(plugins);
        if !auto_update {
            log::info!(
                "The {} in {} is {old}; this Hybrid version is made for {}. It stays on {old} \
                 ({}.auto-update is off).",
                self.name,
                layer.display(),
                archive.version,
                self.settings
            );
            return false;
        }
        if !auto_setup && !plugins.join(&archive.file).is_file() {
            log::warn!(
                "The {} in {} is {old}; this Hybrid version is made for {}. {}.auto-setup is \
                 off: download {} (SHA-256 {}) into {}; the next start updates the layer.",
                self.name,
                layer.display(),
                archive.version,
                self.settings,
                archive.url,
                archive.sha256,
                plugins.display()
            );
            return false;
        }
        log::info!(
            "Updating the {} in {} from {old} to {}, the release made for this Hybrid version \
             ({} stay) ...",
            self.name,
            layer.display(),
            archive.version,
            self.kept
        );
        match self.install_archive(plugins, archive) {
            Ok(()) => {
                let line = format!("{} updated from {old} to {}.", self.name, archive.version);
                log::info!("{}", style::console(style::SUCCESS, line));
                true
            }
            Err(e) => {
                log::error!(
                    "Cannot update the {} to {}: {e}. It stays on {old}. Download {} (SHA-256 {}) \
                     into {}; the next start updates it.",
                    self.name,
                    archive.version,
                    archive.url,
                    archive.sha256,
                    plugins.display()
                );
                false
            }
        }
    }

    /// Unpacks the layer archive (`plugins/<file>` if it is there, else downloaded into
    /// `plugins/.cache/`) into `plugins/`: it holds `<id>/`.
    fn install_archive(&self, plugins: &Path, archive: &Archive) -> Result<()> {
        let local = plugins.join(&archive.file);
        let (path, actual) = if local.is_file() {
            (local, None)
        } else if let Some(bundled) = bundled_archive(&archive.file) {
            log::info!("Using bundled {} {}", self.name, bundled.display());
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
                let what = format!("the {} {}", self.name, archive.version);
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
        let staging = plugins.join(".cache").join(self.id);
        unpack(&path, &staging)?;
        let unpacked = staging.join(self.id);
        if !unpacked.join("plugin.toml").is_file() {
            return Err(format!("{} has no {}/plugin.toml", archive.file, self.id));
        }
        self.swap_in(plugins, &unpacked)?;
        remove_dir(&staging)?;
        Ok(())
    }

    /// Makes the unpacked layer `unpacked` the layer in `plugins/<id>/`. Files of an earlier
    /// install (config, data, the operator's files) are carried over, the layer's own files are
    /// replaced, and so are its [`own`](Self::own) folders. The old layer stays whole in
    /// [`previous`](Self::previous) until the new one is in place.
    pub fn swap_in(&self, plugins: &Path, unpacked: &Path) -> Result<()> {
        let layer = self.dir(plugins);
        let previous = self.previous(plugins);
        remove_dir(&previous)?;
        if layer.exists() {
            fs::rename(&layer, &previous).map_err(|e| format!("{}: {e}", layer.display()))?;
        }
        let own: Vec<_> = self.own.iter().map(|dir| previous.join(dir)).collect();
        let swapped = if previous.is_dir() {
            carry_over(&previous, unpacked, &|path| {
                own.iter().any(|own| own == path)
            })
        } else {
            Ok(())
        }
        .and_then(|()| {
            fs::rename(unpacked, &layer).map_err(|e| format!("{}: {e}", layer.display()))
        });
        if swapped.is_err() {
            self.recover(plugins);
            return swapped;
        }
        remove_dir(&previous)
    }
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

pub(crate) fn agent() -> hybrid_platform::http::Client {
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
pub(crate) fn download(url: &str, to: &Path, what: &str) -> Result<String> {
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
pub(crate) fn unpack(archive: &Path, dir: &Path) -> Result<()> {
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

pub(crate) fn remove_dir(dir: &Path) -> Result<()> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", dir.display()))
        }
        _ => Ok(()),
    }
}

pub(crate) fn sha256_file(path: &Path) -> Result<String> {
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

/// Hybrid distributions may ship the pinned layer beside the executable.
fn bundled_archive(file: &str) -> Option<std::path::PathBuf> {
    let candidate = hybrid_platform::env::current_exe()
        .ok()?
        .parent()?
        .join(file);
    candidate.is_file().then_some(candidate)
}
