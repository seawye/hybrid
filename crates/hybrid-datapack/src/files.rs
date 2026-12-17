//! The files of data packs as the loaders read them: from the pack's folder, or, for a folder
//! with a mounted bundle, from one file.
//!
//! The Vanilla pack has about ten thousand small files. Opening each one costs little on a
//! fast disk but minutes on slow storage (an SD card), so [`crate::vanilla::ensure_vanilla_pack`]
//! writes the extracted folder once more as one bundle file (`<cache>/vanilla/<sha1>.bundle`)
//! and mounts it: the bundle is read once from start to end and checked, its index stays in
//! memory (about half a MiB) and the files' bytes are read from it when asked for. Everything
//! that lists or reads pack files goes through [`read_dir`], [`read`], [`is_dir`] and
//! [`is_file`], which serve the paths below a mounted folder from its bundle and every other
//! path from the file system, unchanged. A bundle that is missing, broken or of another format
//! or pack is built again; when that fails the folder is read as before. The folder stays: it
//! is what the bundle is built from.
//!
//! The mounts are this module's state (a process-wide table, like the file system it stands
//! in for), changed only by [`mount_pack`] and [`unmount_pack`].
//!
//! Where the platform already serves the pack folder from one archive
//! ([`hybrid_platform::fs::folder_archive`], the browser), no bundle is made.

mod bundle;

use std::ffi::OsString;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use bundle::{Bundle, Item};

/// The mounted pack folders and their bundles.
static MOUNTS: RwLock<Vec<(PathBuf, Arc<Bundle>)>> = RwLock::new(Vec::new());
/// Held while a bundle is opened or built, so one process builds it once.
static MOUNTING: Mutex<()> = Mutex::new(());

/// The bundle file of the pack folder `dir`.
pub fn bundle_path(dir: &Path) -> PathBuf {
    let mut name = dir.file_name().unwrap_or_default().to_os_string();
    name.push(".bundle");
    dir.with_file_name(name)
}

/// The bundle and item of `path`, if it lies below a mounted folder: `Some((bundle, None))`
/// when the bundle has no such file or folder.
fn resolve(path: &Path) -> Option<(Arc<Bundle>, Option<Item>)> {
    let mounts = MOUNTS.read().unwrap_or_else(PoisonError::into_inner);
    if mounts.is_empty() {
        return None;
    }
    let (rel, bundle) = mounts
        .iter()
        .find_map(|(dir, bundle)| Some((path.strip_prefix(dir).ok()?, bundle)))?;
    let bundle = Arc::clone(bundle);
    drop(mounts);
    let mut item = Bundle::root();
    for component in rel.components() {
        match component {
            Component::Normal(name) => {
                let found = name
                    .to_str()
                    .filter(|_| bundle.is_dir(item))
                    .and_then(|name| bundle.child(item, name));
                match found {
                    Some(child) => item = child,
                    None => return Some((bundle, None)),
                }
            }
            Component::CurDir => {}
            // `..` and the like: left to the file system.
            _ => return None,
        }
    }
    Some((bundle, Some(item)))
}

/// `std::fs::read`.
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    match resolve(path) {
        Some((bundle, Some(item))) => bundle.read(item).or_else(|e| {
            if e.kind() == io::ErrorKind::IsADirectory {
                return Err(e);
            }
            log::warn!(
                "Reading {} from its bundle failed ({e}); reading the file instead",
                path.display()
            );
            hybrid_platform::fs::read(path)
        }),
        Some((_, None)) => Err(io::ErrorKind::NotFound.into()),
        None => hybrid_platform::fs::read(path),
    }
}

/// `Path::is_dir`.
pub fn is_dir(path: &Path) -> bool {
    match resolve(path) {
        Some((bundle, item)) => item.is_some_and(|item| bundle.is_dir(item)),
        None => path.is_dir(),
    }
}

/// `Path::is_file`.
pub fn is_file(path: &Path) -> bool {
    match resolve(path) {
        Some((bundle, item)) => item.is_some_and(|item| !bundle.is_dir(item)),
        None => path.is_file(),
    }
}

/// `std::fs::read_dir`: the entries of the folder `path`, in the order the file system lists
/// them (a bundle keeps the order its folder was listed in).
pub fn read_dir(path: &Path) -> io::Result<ReadDir> {
    match resolve(path) {
        Some((bundle, Some(item))) if bundle.is_dir(item) => {
            let entries: Vec<DirEntry> = bundle
                .entries(item)
                .map(|entry| DirEntry {
                    path: path.join(bundle.name(entry)),
                    dir: bundle.is_dir(entry),
                })
                .collect();
            Ok(ReadDir(Inner::Bundle(entries.into_iter())))
        }
        Some((_, Some(_))) => Err(io::ErrorKind::NotADirectory.into()),
        Some((_, None)) => Err(io::ErrorKind::NotFound.into()),
        None => hybrid_platform::fs::read_dir(path).map(|r| ReadDir(Inner::Fs(r))),
    }
}

/// The entries of a folder ([`read_dir`]).
#[derive(Debug)]
pub struct ReadDir(Inner);

#[derive(Debug)]
enum Inner {
    Bundle(std::vec::IntoIter<DirEntry>),
    Fs(hybrid_platform::fs::ReadDir),
}

impl Iterator for ReadDir {
    type Item = io::Result<DirEntry>;

    fn next(&mut self) -> Option<io::Result<DirEntry>> {
        match &mut self.0 {
            Inner::Bundle(entries) => entries.next().map(Ok),
            Inner::Fs(entries) => entries.next().map(|entry| {
                entry.map(|entry| {
                    let path = entry.path();
                    // `Path::is_dir` follows symbolic links; the entry's own type does not.
                    let dir = match entry.file_type() {
                        Ok(kind) if !kind.is_symlink() => kind.is_dir(),
                        _ => path.is_dir(),
                    };
                    DirEntry { path, dir }
                })
            }),
        }
    }
}

/// A file or folder of [`read_dir`].
#[derive(Debug)]
pub struct DirEntry {
    path: PathBuf,
    dir: bool,
}

impl DirEntry {
    /// Its full path.
    pub fn path(&self) -> PathBuf {
        self.path.clone()
    }

    /// Its name.
    pub fn file_name(&self) -> OsString {
        self.path.file_name().unwrap_or_default().to_os_string()
    }

    /// Whether it is a folder (following symbolic links, like `Path::is_dir`).
    pub fn is_dir(&self) -> bool {
        self.dir
    }
}

/// Mounts the bundle of the pack folder `dir` ([`bundle_path`]), building it from the folder
/// first when it is missing, broken or stale; `fresh` (the folder was just extracted) builds
/// it in any case. When that fails, `dir` is read from the file system as before.
pub(crate) fn mount_pack(dir: &Path, fresh: bool) {
    if hybrid_platform::fs::folder_archive(dir).is_some() {
        return;
    }
    let _mounting = MOUNTING.lock().unwrap_or_else(PoisonError::into_inner);
    let mounted = || {
        MOUNTS
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .any(|(d, _)| d == dir)
    };
    if !fresh && mounted() {
        return;
    }
    let file = bundle_path(dir);
    let source = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    if !fresh {
        match Bundle::open(&file, source) {
            Ok(bundle) => {
                log::debug!("Reading the pack {} from {}", dir.display(), file.display());
                put(dir, bundle);
                return;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => log::warn!("{}: {e}; building it again", file.display()),
        }
    }
    let started = hybrid_platform::time::now();
    let built = bundle::build(dir, &file, source).and_then(|()| Bundle::open(&file, source));
    match built {
        Ok(bundle) => {
            log::info!(
                "Wrote the Vanilla data into one file for faster starts ({}, {:.1} s)",
                file.display(),
                started.elapsed().as_secs_f64()
            );
            put(dir, bundle);
        }
        Err(e) => {
            log::warn!(
                "Could not write {} ({e}); the Vanilla data is read from its folder",
                file.display()
            );
            unmount_pack(dir);
        }
    }
}

fn put(dir: &Path, bundle: Bundle) {
    let mut mounts = MOUNTS.write().unwrap_or_else(PoisonError::into_inner);
    mounts.retain(|(d, _)| d != dir);
    mounts.push((dir.to_path_buf(), Arc::new(bundle)));
}

/// Serves `dir` from the file system again and removes its bundle (its folder changed; the next
/// [`mount_pack`] builds it again).
pub(crate) fn unmount_pack(dir: &Path) {
    MOUNTS
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|(d, _)| d != dir);
    let _ = hybrid_platform::fs::remove_file(bundle_path(dir));
}

/// Release all bundle handles between embedded servers.
#[cfg(feature = "embedding")]
pub fn retire() {
    MOUNTS
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    /// A pack folder with registry entries, tags, a function and a structure.
    fn pack(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("hybrid-bundle-{name}-{}", std::process::id()))
            .join("0123abcd");
        let _ = hybrid_platform::fs::remove_dir_all(&dir);
        let _ = hybrid_platform::fs::remove_file(bundle_path(&dir));
        let files: &[(&str, &[u8])] = &[
            (
                "data/minecraft/enchantment/sharpness.json",
                br#"{ "max_level": 5 }"#,
            ),
            (
                "data/minecraft/enchantment/smite.json",
                br#"{"max_level":5}"#,
            ),
            (
                "data/minecraft/enchantment/sub/x.json",
                br#"{"max_level":1}"#,
            ),
            (
                "data/minecraft/tags/enchantment/all.json",
                br##"{"values":["sharpness","#minecraft:more"]}"##,
            ),
            (
                "data/minecraft/tags/enchantment/more.json",
                br#"{"values":["smite"]}"#,
            ),
            ("data/minecraft/function/a.mcfunction", b"say hi\n"),
            ("data/other/structure/s.nbt", &[0x1f, 0x8b, 0, 0xff]),
            ("assets/minecraft/lang/en_us.json", b"{}"),
            (".complete", b""),
        ];
        for (path, bytes) in files {
            let path = dir.join(path);
            hybrid_platform::fs::create_dir_all(path.parent().unwrap()).unwrap();
            hybrid_platform::fs::write(path, bytes).unwrap();
        }
        hybrid_platform::fs::create_dir_all(dir.join("data/empty")).unwrap();
        dir
    }

    /// Every folder and file below `dir` as [`read_dir`] and [`read`] give them, in order.
    fn tree(dir: &Path, out: &mut Vec<(PathBuf, bool, Vec<u8>)>) {
        for entry in read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            assert_eq!(entry.is_dir(), is_dir(&path));
            assert_eq!(!entry.is_dir(), is_file(&path));
            if entry.is_dir() {
                out.push((path.clone(), true, Vec::new()));
                tree(&path, out);
            } else {
                out.push((path.clone(), false, read(&path).unwrap()));
            }
        }
    }

    fn snapshot(dir: &Path) -> (Vec<(PathBuf, bool, Vec<u8>)>, String) {
        let mut files = Vec::new();
        tree(dir, &mut files);
        let loaded = crate::load(&[dir]).unwrap();
        let registry = loaded.registry("minecraft:enchantment").unwrap();
        let entries: Vec<String> = registry
            .entries()
            .iter()
            .map(|e| format!("{}={}", e.id, e.json.get()))
            .collect();
        let loaded = format!(
            "{entries:?} {:?} {:?}",
            loaded.tags("minecraft:enchantment"),
            loaded.warnings
        );
        (files, loaded)
    }

    fn mounted(dir: &Path) -> bool {
        MOUNTS.read().unwrap().iter().any(|(d, _)| d == dir)
    }

    fn forget(dir: &Path) {
        MOUNTS.write().unwrap().retain(|(d, _)| d != dir);
    }

    #[test]
    fn bundle_serves_what_the_folder_has() {
        let dir = pack("same");
        let from_folder = snapshot(&dir);
        assert!(from_folder.0.len() > 10, "{from_folder:?}");
        mount_pack(&dir, false);
        assert!(mounted(&dir));
        assert!(bundle_path(&dir).is_file());
        assert_eq!(snapshot(&dir), from_folder);
        // Missing paths and files read as folders fail like on the file system.
        let missing = dir.join("data/minecraft/nothing.json");
        assert_eq!(read(&missing).unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(
            read_dir(&missing).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert!(!is_dir(&missing) && !is_file(&missing));
        let file = dir.join("data/minecraft/function/a.mcfunction");
        assert!(read_dir(&file).is_err());
        assert!(read(&dir.join("data")).is_err());
        // A second start opens the same bundle.
        forget(&dir);
        mount_pack(&dir, false);
        assert_eq!(snapshot(&dir), from_folder);
        unmount_pack(&dir);
        assert!(!bundle_path(&dir).exists());
        let _ = hybrid_platform::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn broken_or_stale_bundle_is_built_again() {
        let dir = pack("broken");
        let from_folder = snapshot(&dir);
        mount_pack(&dir, false);
        forget(&dir);
        let file = bundle_path(&dir);
        let good = hybrid_platform::fs::read(&file).unwrap();
        let mut broken = good.clone();
        let middle = broken.len() / 2;
        broken[middle] ^= 0x55;
        for bytes in [
            broken,
            good[..good.len() - 3].to_vec(),
            b"SSBUNDLE".to_vec(),
            Vec::new(),
        ] {
            hybrid_platform::fs::write(&file, &bytes).unwrap();
            assert_eq!(
                Bundle::open(&file, "0123abcd").unwrap_err().kind(),
                io::ErrorKind::InvalidData,
                "{} bytes",
                bytes.len()
            );
            mount_pack(&dir, false);
            assert!(mounted(&dir));
            assert_eq!(hybrid_platform::fs::read(&file).unwrap(), good);
            assert_eq!(snapshot(&dir), from_folder);
            forget(&dir);
        }
        // The bundle of another pack folder is not used.
        assert!(Bundle::open(&file, "fedc").is_err());
        unmount_pack(&dir);
        let _ = hybrid_platform::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn folder_is_read_when_no_bundle_can_be_written() {
        let dir = pack("unwritable");
        let from_folder = snapshot(&dir);
        // A folder in the bundle's place: the rename fails.
        hybrid_platform::fs::create_dir_all(bundle_path(&dir)).unwrap();
        mount_pack(&dir, false);
        assert!(!mounted(&dir));
        assert_eq!(snapshot(&dir), from_folder);
        let _ = hybrid_platform::fs::remove_dir_all(dir.parent().unwrap());
    }
}
