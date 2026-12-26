//! Upgrade of worlds last saved by Minecraft 1.12 to 1.19 (data versions 1139 to 3462) into
//! 1.20 worlds, once at startup, before the file fixes of 26.1 ([`crate::world_fix`]) and
//! before anything of the world is read (`docs/architecture/world-upgrade.md`).
//!
//! The original is never changed: every file is written into a copy next to it
//! (`<folder>.upgrading/`), records through `hybrid_datafix::pre120`, the rest copied. Only
//! when every record converted, the original folder is renamed into
//! `<folder>-before-upgrade-<data version>/` and the copy takes its place. If anything is
//! refused, the copy is removed and the error lists every refused record; the world stays as it
//! was. A start that stopped between the renames finishes them; one that stopped while copying
//! begins again.
//!
//! Records are read one at a time from region files opened read-only and written into new
//! region files, so memory stays at one record per worker.

use hybrid_data::names;
use hybrid_platform::fs;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use hybrid_base::ChunkPos;
use hybrid_data::registry::{BLOCK, BLOCK_ENTITY_TYPE, ENTITY_TYPE};
use hybrid_data::version::DATA_VERSION;
use hybrid_nbt::{Compound, Tag};

use crate::datafix::pre120::{self, ChunkContext, LegacyStructures, Refusal};
use crate::datafix::{self, data_version};
use crate::files;
use crate::region::RegionFile;

/// Written into a copy once every file is in it; the copy may then replace the original.
const MARKER: &str = "hybrid-upgrade-complete";
/// The suffix of the copy of a folder.
const STAGING: &str = ".upgrading";
/// Refused records listed in the error; the rest are counted.
const MAX_LISTED: usize = 50;
/// The first data version whose worlds keep their structures in the chunks (the legacy
/// structure files are moved into them before).
const CHUNK_STRUCTURES_VERSION: i64 = 1493;

/// Upgrades the world `level_name` in `server_dir` (with the `_nether` and `_the_end` folders
/// of Spigot worlds) if its `level.dat` is of 1.12 to 1.19 and `enabled`; such a world is
/// refused while not `enabled`. `workers` region files are upgraded at the same time. Returns
/// one line per change for the log.
pub fn upgrade_world(
    server_dir: &Path,
    level_name: &str,
    enabled: bool,
    workers: usize,
) -> io::Result<Vec<String>> {
    let folders: Vec<PathBuf> = ["", "_nether", "_the_end"]
        .iter()
        .map(|suffix| server_dir.join(format!("{level_name}{suffix}")))
        .collect();
    upgrade_folders(&folders, enabled, workers)
}

fn upgrade_folders(folders: &[PathBuf], enabled: bool, workers: usize) -> io::Result<Vec<String>> {
    let mut log = finish_swaps(folders)?;
    let Some(main) = folders.first() else {
        return Ok(log);
    };
    let Some(level) = files::read_gzip_nbt_or_old(&main.join("level.dat"))? else {
        return Ok(log);
    };
    let data = match level.get("Data") {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::new(),
    };
    let version = data_version(&data);
    if version >= i64::from(pre120::TARGET) {
        return Ok(log);
    }
    if version < i64::from(pre120::OLDEST) {
        return Err(refused(format!(
            "{} was last saved by a Minecraft version older than 1.12 (data version {version}); \
             this server upgrades worlds from 1.12 on. Nothing was changed. Open the world once \
             with Vanilla {} (`java -jar server.jar --forceUpgrade`) and start again.",
            main.display(),
            hybrid_data::version::VERSION_ID
        )));
    }
    if !enabled {
        return Err(refused(format!(
            "{} was last saved by a Minecraft version older than 1.20 (data version {version}). \
             Nothing was changed. Set `storage.upgrade-old-worlds = true` to let this server \
             upgrade it (the original is kept as a backup), or open it once with Vanilla {} \
             (`java -jar server.jar --forceUpgrade`) and start again.",
            main.display(),
            hybrid_data::version::VERSION_ID
        )));
    }
    let existing: Vec<&PathBuf> = folders.iter().filter(|f| f.is_dir()).collect();
    let job = Job::new(&existing, &data, version)?;
    for folder in &existing {
        remove_if_exists(&staged(folder))?;
    }
    let staged_ok = existing
        .iter()
        .try_for_each(|folder| job.stage_folder(folder, workers));
    let refusals = job
        .refusals
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let refused_count = job.refused.load(Ordering::Relaxed);
    if staged_ok.is_err() || refused_count > 0 {
        for folder in &existing {
            remove_if_exists(&staged(folder))?;
        }
        staged_ok?;
        return Err(refused(refusal_text(
            main,
            version,
            &refusals,
            refused_count,
        )));
    }
    for folder in &existing {
        files::write_atomic(&staged(folder).join(MARKER), b"", false)?;
    }
    log.push(format!(
        "upgraded {} from data version {version} (Minecraft 1.12 to 1.19) to 1.20",
        main.display()
    ));
    log.extend(finish_swaps(folders)?);
    Ok(log)
}

/// The copy of `folder`.
fn staged(folder: &Path) -> PathBuf {
    files::with_suffix(folder, STAGING)
}

/// The backup name of `folder`: `<folder>-before-upgrade-<version>`, numbered if taken.
fn backup_name(folder: &Path, version: i64) -> PathBuf {
    let base = files::with_suffix(folder, &format!("-before-upgrade-{version}"));
    let mut name = base.clone();
    let mut n = 2;
    while name.exists() {
        name = files::with_suffix(&base, &format!("-{n}"));
        n += 1;
    }
    name
}

/// Puts complete copies in place of their originals: the original is renamed into its backup,
/// then the copy into the original's name. Copies without the marker are incomplete and stay
/// for the next upgrade to replace.
fn finish_swaps(folders: &[PathBuf]) -> io::Result<Vec<String>> {
    let mut log = Vec::new();
    for folder in folders {
        let copy = staged(folder);
        let marker = copy.join(MARKER);
        if !marker.is_file() {
            continue;
        }
        if folder.exists() {
            let version = match files::read_gzip_nbt_or_old(&folder.join("level.dat"))? {
                Some(root) => match root.get("Data") {
                    Some(Tag::Compound(data)) => data_version(data),
                    _ => 0,
                },
                None => 0,
            };
            let backup = backup_name(folder, version);
            fs::rename(folder, &backup)?;
            log.push(format!(
                "kept the original of {} as {}",
                folder.display(),
                backup.display()
            ));
        }
        fs::rename(&copy, folder)?;
        fs::remove_file(folder.join(MARKER))?;
    }
    Ok(log)
}

fn remove_if_exists(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn refused(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, message)
}

fn refusal_text(main: &Path, version: i64, refusals: &[String], count: usize) -> String {
    let mut text = format!(
        "{} (data version {version}) was not upgraded: {count} record(s) cannot be converted \
         safely. Nothing was changed.",
        main.display()
    );
    for line in refusals {
        text.push_str("\n  - ");
        text.push_str(line);
    }
    if count > refusals.len() {
        let _ = write!(text, "\n  … and {} more", count - refusals.len());
    }
    text
}

/// What a region file holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Chunks,
    Entities,
    Poi,
}

/// A region file to upgrade.
struct RegionTask {
    src: PathBuf,
    dst: PathBuf,
    kind: Kind,
    dimension: String,
}

/// The upgrade of one world.
struct Job {
    version: i64,
    /// The generator type of each dimension (Vanilla's datafixing context).
    generators: BTreeMap<String, String>,
    /// The legacy structure files of each dimension (worlds before 1493).
    structures: BTreeMap<String, LegacyStructures>,
    refusals: Mutex<Vec<String>>,
    refused: AtomicUsize,
}

impl Job {
    fn new(folders: &[&PathBuf], data: &Compound, version: i64) -> io::Result<Job> {
        let mut structures = BTreeMap::new();
        if version < CHUNK_STRUCTURES_VERSION {
            for dimension in [
                names::dimension::OVERWORLD,
                names::dimension::THE_NETHER,
                names::dimension::THE_END,
            ] {
                let mut roots = Vec::new();
                for (folder, id) in LegacyStructures::files(dimension) {
                    let file = Path::new(folder).join("data").join(format!("{id}.dat"));
                    let found = folders.iter().map(|f| f.join(&file)).find(|p| p.is_file());
                    if let Some(path) = found
                        && let Some(root) = files::read_gzip_nbt(&path)?
                    {
                        roots.push(root);
                    }
                }
                structures.insert(dimension.to_owned(), LegacyStructures::read(roots));
            }
        }
        Ok(Job {
            version,
            generators: generators(data),
            structures,
            refusals: Mutex::new(Vec::new()),
            refused: AtomicUsize::new(0),
        })
    }

    fn refuse(&self, what: String) {
        if self.refused.fetch_add(1, Ordering::Relaxed) < MAX_LISTED {
            self.refusals
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(what);
        }
    }

    fn generator(&self, dimension: &str) -> &str {
        self.generators
            .get(dimension)
            .map_or(names::worldgen::chunk_generator::NOISE, String::as_str)
    }

    /// Copies `folder` into its staging copy, upgrading every record on the way.
    fn stage_folder(&self, folder: &Path, workers: usize) -> io::Result<()> {
        let copy = staged(folder);
        let mut regions = Vec::new();
        self.stage_dir(folder, &copy, Path::new(""), &mut regions)?;
        let next = AtomicUsize::new(0);
        let failed: Mutex<Option<io::Error>> = Mutex::new(None);
        std::thread::scope(|scope| {
            for _ in 0..workers.clamp(1, regions.len().max(1)) {
                scope.spawn(|| {
                    while let Some(task) = regions.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if let Err(e) = self.upgrade_region(task) {
                            let mut failed = failed
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            failed.get_or_insert(e);
                            break;
                        }
                    }
                });
            }
        });
        match failed
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
        {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    /// Copies the folder `src` (at `rel` in the world folder) into `dst`; region files are
    /// collected into `regions`, the other records upgraded at once.
    fn stage_dir(
        &self,
        src: &Path,
        dst: &Path,
        rel: &Path,
        regions: &mut Vec<RegionTask>,
    ) -> io::Result<()> {
        fs::create_dir_all(dst)?;
        let mut entries: Vec<_> = fs::read_dir(src)?.collect::<io::Result<_>>()?;
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let (from, to, at) = (entry.path(), dst.join(&name), rel.join(&name));
            if entry.file_type()?.is_dir() {
                self.stage_dir(&from, &to, &at, regions)?;
                continue;
            }
            let parent = rel.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let dimension_dir = rel.parent().unwrap_or(Path::new(""));
            match (name.as_str(), parent) {
                ("session.lock" | "level.dat_old", "") if rel.as_os_str().is_empty() => {}
                ("level.dat", "") if rel.as_os_str().is_empty() => self.stage_level(&from, &to)?,
                (file, "region" | "entities" | "poi") if file.ends_with(".mca") => {
                    regions.push(RegionTask {
                        src: from,
                        dst: to,
                        kind: match parent {
                            "region" => Kind::Chunks,
                            "entities" => Kind::Entities,
                            _ => Kind::Poi,
                        },
                        dimension: dimension_key(dimension_dir),
                    });
                }
                (file, "playerdata") if file.ends_with(".dat") => {
                    self.stage_player(&from, &to, &at)?;
                }
                (file, "data") if file.ends_with(".dat") => {
                    self.stage_saved_data(&from, &to, &at)?;
                }
                _ => {
                    fs::copy(&from, &to)?;
                }
            }
        }
        Ok(())
    }

    /// `level.dat` (also the copies in Spigot's dimension folders): its `Data` and the
    /// singleplayer `Player` in it to 1.20.
    fn stage_level(&self, from: &Path, to: &Path) -> io::Result<()> {
        let Some(mut level) = files::read_gzip_nbt_or_old(from)? else {
            return Ok(());
        };
        let Some(Tag::Compound(data)) = level.get_mut("Data") else {
            fs::copy(from, to)?;
            return Ok(());
        };
        if let Some(Tag::Compound(player)) = data.get_mut("Player") {
            player.insert("DataVersion", Tag::Int(jint(self.version)));
            let result = pre120::upgrade_player(player);
            player.remove("DataVersion");
            if let Err(refusal) = result {
                self.refuse(format!("level.dat: the singleplayer player: {refusal}"));
            }
        }
        if let Err(refusal) = pre120::upgrade_level(data) {
            self.refuse(format!("level.dat: {refusal}"));
        }
        files::write_gzip_nbt(to, &level, false)
    }

    fn stage_player(&self, from: &Path, to: &Path, rel: &Path) -> io::Result<()> {
        let Ok(Some(mut root)) = files::read_gzip_nbt(from) else {
            self.refuse(format!("{}: damaged", rel.display()));
            return Ok(());
        };
        match pre120::upgrade_player(&mut root) {
            Ok(()) => files::write_gzip_nbt(to, &root, false),
            Err(refusal) => {
                self.refuse(format!("{}: {refusal}", rel.display()));
                Ok(())
            }
        }
    }

    fn stage_saved_data(&self, from: &Path, to: &Path, rel: &Path) -> io::Result<()> {
        let id = rel
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_owned();
        let structure_file = [
            names::dimension::OVERWORLD,
            names::dimension::THE_NETHER,
            names::dimension::THE_END,
        ]
        .iter()
        .flat_map(|d| LegacyStructures::files(d))
        .any(|(_, file)| *file == id);
        let root = match files::read_gzip_nbt(from) {
            Ok(Some(root))
                if !structure_file && matches!(root.get("data"), Some(Tag::Compound(_))) =>
            {
                root
            }
            // Files of other kinds and the legacy structure files stay as they are, and so do
            // files that are not gzip (`idcounts.dat` before 1.14, which Vanilla only moves).
            Ok(_) => {
                fs::copy(from, to)?;
                return Ok(());
            }
            Err(_) if !is_gzip(from)? => {
                fs::copy(from, to)?;
                return Ok(());
            }
            Err(_) => {
                self.refuse(format!("{}: damaged", rel.display()));
                return Ok(());
            }
        };
        let mut root = root;
        match pre120::upgrade_saved_data(&id, &mut root) {
            Ok(()) => files::write_gzip_nbt(to, &root, false),
            Err(refusal) => {
                self.refuse(format!("{}: {refusal}", rel.display()));
                Ok(())
            }
        }
    }

    /// Upgrades every record of one region file into its copy.
    fn upgrade_region(&self, task: &RegionTask) -> io::Result<()> {
        let name = task.src.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let parts: Vec<&str> = name.split('.').collect();
        let (Some(rx), Some(rz)) = (
            parts.get(1).and_then(|p| p.parse::<i32>().ok()),
            parts.get(2).and_then(|p| p.parse::<i32>().ok()),
        ) else {
            // Not a region file name Vanilla reads.
            fs::copy(&task.src, &task.dst)?;
            return Ok(());
        };
        let Some(mut input) = RegionFile::open_read_only(&task.src)? else {
            return Ok(());
        };
        let mut output = RegionFile::open(&task.dst, true)?
            .ok_or_else(|| io::Error::other(format!("{} not created", task.dst.display())))?;
        for i in 0..1024 {
            let pos = ChunkPos::new(rx * 32 + i % 32, rz * 32 + i / 32);
            if !input.contains(pos) {
                continue;
            }
            let at = || {
                format!(
                    "{} {:?} chunk [{}, {}]",
                    task.dimension, task.kind, pos.x, pos.z
                )
            };
            let (compression, raw) = match input.read(pos) {
                Ok(Some(record)) => record,
                Ok(None) => continue,
                Err(e) => {
                    self.refuse(format!("{}: unreadable: {e}", at()));
                    continue;
                }
            };
            let root = compression.decompress(&raw).and_then(|bytes| {
                hybrid_nbt::read::read_named(
                    &mut bytes.as_slice(),
                    &mut crate::compression::record_budget(&bytes)?,
                )
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e:?}")))
            });
            let mut root = match root {
                Ok(root) => root,
                Err(e) => {
                    self.refuse(format!("{}: damaged: {e}", at()));
                    continue;
                }
            };
            if let Err(refusal) = self.upgrade_record(task, pos, &mut root) {
                self.refuse(format!("{}: {refusal}", at()));
                continue;
            }
            let mut bytes = Vec::new();
            hybrid_nbt::write::write_named("", &root, &mut bytes)
                .map_err(|e| io::Error::other(format!("{}: {e:?}", at())))?;
            output.write(pos, compression, &compression.compress(&bytes)?)?;
        }
        output.sync()
    }

    /// Upgrades one record to 1.20 and checks what the server makes of it.
    fn upgrade_record(
        &self,
        task: &RegionTask,
        pos: ChunkPos,
        root: &mut Compound,
    ) -> Result<(), Refusal> {
        let version = match task.kind {
            Kind::Poi => root
                .get("DataVersion")
                .and_then(Tag::as_i64)
                .unwrap_or(1945),
            _ => data_version(root),
        };
        if version > i64::from(DATA_VERSION) {
            return Err(Refusal(format!(
                "data version {version} is newer than this server ({DATA_VERSION})"
            )));
        }
        match task.kind {
            Kind::Chunks => {
                if version < CHUNK_STRUCTURES_VERSION
                    && let Some(structures) = self.structures.get(&task.dimension)
                {
                    structures.apply(pos.x, pos.z, root);
                }
                let context = ChunkContext {
                    dimension: &task.dimension,
                    generator: self.generator(&task.dimension),
                    room: pre120::WORLD_ROOM,
                };
                pre120::upgrade_chunk(root, context)?;
                let mut current = root.clone();
                datafix::upgrade_chunk(&mut current, &task.dimension);
                check_chunk(&current)
            }
            Kind::Entities => {
                pre120::upgrade_entity_chunk(root)?;
                let mut current = root.clone();
                datafix::upgrade_entity_chunk(&mut current);
                check_entities(list(&current, "Entities"))
            }
            Kind::Poi => pre120::upgrade_poi_chunk(root),
        }
    }
}

/// The dimension key of a dimension folder of the old layout (`""`, `DIM-1`, `DIM1`,
/// `dimensions/<namespace>/<path>`).
fn dimension_key(dir: &Path) -> String {
    let parts: Vec<String> = dir
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    match parts.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => names::dimension::OVERWORLD.to_owned(),
        ["DIM-1"] => names::dimension::THE_NETHER.to_owned(),
        ["DIM1"] => names::dimension::THE_END.to_owned(),
        ["dimensions", namespace, ref path @ ..] => format!("{namespace}:{}", path.join("/")),
        _ => parts.join("/"),
    }
}

/// The generator type of every dimension, as Vanilla's world upgrade passes it to the chunk
/// fixers: from the world generation settings of 1.16 on, else from `generatorName`.
fn generators(data: &Compound) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(Tag::Compound(settings)) = data.get("WorldGenSettings")
        && let Some(Tag::Compound(dimensions)) = settings.get("dimensions")
    {
        for (key, dimension) in dimensions.iter() {
            let generator = dimension
                .as_compound()
                .and_then(|d| d.get("generator"))
                .and_then(Tag::as_compound)
                .and_then(|g| g.get("type"))
                .and_then(Tag::as_str);
            if let Some(generator) = generator {
                out.insert(
                    key.to_owned(),
                    hybrid_data::registry::qualify(generator).into_owned(),
                );
            }
        }
        return out;
    }
    let overworld = match data.get("generatorName").and_then(Tag::as_str) {
        Some(name) if name.eq_ignore_ascii_case("flat") => names::worldgen::chunk_generator::FLAT,
        Some(name) if name.eq_ignore_ascii_case("debug_all_block_states") => {
            names::worldgen::chunk_generator::DEBUG
        }
        _ => names::worldgen::chunk_generator::NOISE,
    };
    out.insert(names::dimension::OVERWORLD.to_owned(), overworld.to_owned());
    out
}

fn list<'a>(c: &'a Compound, key: &str) -> &'a [Tag] {
    match c.get(key) {
        Some(Tag::List(list)) => &list.0,
        _ => &[],
    }
}

/// The name of a block state, entity or block entity id (`id`, before 26.2 `Name`).
fn name_of<'a>(c: &'a Compound, key: &str) -> &'a str {
    c.get(key).and_then(Tag::as_str).unwrap_or("")
}

/// Refuses a chunk of the current version with blocks, block entities or entities this server
/// does not know: they would be lost (a modded world, or data no fix covers).
fn check_chunk(root: &Compound) -> Result<(), Refusal> {
    for section in list(root, "sections").iter().filter_map(Tag::as_compound) {
        let palette = section
            .get("block_states")
            .and_then(Tag::as_compound)
            .map_or(&[][..], |states| list(states, "palette"));
        for state in palette.iter().filter_map(Tag::as_compound) {
            let name = match name_of(state, "id") {
                "" => name_of(state, "Name"),
                name => name,
            };
            if BLOCK.id(name).is_none() {
                return Err(Refusal(format!("unknown block {name:?}")));
            }
        }
    }
    for block_entity in list(root, "block_entities")
        .iter()
        .filter_map(Tag::as_compound)
    {
        let id = name_of(block_entity, "id");
        // `DUMMY` marks a block entity a proto chunk creates from its block later.
        if id != "DUMMY" && BLOCK_ENTITY_TYPE.id(id).is_none() {
            return Err(Refusal(format!("unknown block entity {id:?}")));
        }
    }
    check_entities(list(root, "entities"))
}

/// Refuses entities (with their passengers) of types this server does not know.
fn check_entities(entities: &[Tag]) -> Result<(), Refusal> {
    for entity in entities.iter().filter_map(Tag::as_compound) {
        let id = name_of(entity, "id");
        if ENTITY_TYPE.id(id).is_none() {
            return Err(Refusal(format!("unknown entity {id:?}")));
        }
        check_entities(list(entity, "Passengers"))?;
    }
    Ok(())
}

/// A data version as an NBT int.
fn jint(version: i64) -> i32 {
    i32::try_from(version).unwrap_or(0)
}

/// Whether `path` starts like a gzip stream.
fn is_gzip(path: &Path) -> io::Result<bool> {
    let mut magic = [0u8; 2];
    let mut file = fs::File::open(path)?;
    match std::io::Read::read_exact(&mut file, &mut magic) {
        Ok(()) => Ok(magic == [0x1f, 0x8b]),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e),
    }
}
