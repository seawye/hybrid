//! Conversion ownership. Only a verified source/target pair can retire an original.
//! Hash external chunks with the header that references them.

use super::{
    Codecs, ConvertSettings, ConvertStats, Job, STREAMS, WorldFormat, convert_file, pos_of,
    region_files,
};
use crate::files;

use hybrid_platform::fs;
use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::Mutex,
};

pub(super) fn journal_path(level_dir: &Path) -> PathBuf {
    level_dir.join("hybrid").join("convert")
}

pub(super) struct Journal {
    pub(super) to: WorldFormat,
    pub(super) committed: bool,
    pub(super) verified: HashMap<PathBuf, (String, String)>,
}

pub(super) fn conflict(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!(
            "{}: cannot establish conversion ownership; preserve both copies and restore a verified backup",
            path.display()
        ),
    )
}

pub(super) fn read_journal(level: &Path) -> io::Result<Option<Journal>> {
    let path = journal_path(level);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut lines = text.lines();
    let to = match lines.next() {
        Some("to=hybrid" | "to=hybrid") => WorldFormat::Hybrid,
        Some("to=anvil") => WorldFormat::Anvil,
        _ => return Err(conflict(&path)),
    };
    let mut journal = Journal {
        to,
        committed: false,
        verified: HashMap::new(),
    };
    if !text.ends_with('\n') {
        return Err(conflict(&path));
    }
    for line in lines {
        if journal.committed {
            return Err(conflict(&path));
        }
        if line == "committed" {
            journal.committed = true;
            continue;
        }
        let (target, source_hash, target_hash): (PathBuf, String, String) =
            serde_json::from_str(line).map_err(|_| conflict(&path))?;
        if journal
            .verified
            .insert(target, (source_hash, target_hash))
            .is_some()
        {
            return Err(conflict(&path));
        }
    }
    Ok(Some(journal))
}

pub(super) fn append_journal(file: &Mutex<fs::File>, line: &str) -> io::Result<()> {
    use std::io::Write;
    let file = file
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    (&*file).write_all(format!("{line}\n").as_bytes())?;
    file.sync_all()
}

fn digest(path: &Path) -> io::Result<String> {
    crate::backup::hash_reader(&mut fs::File::open(path)?, &mut vec![0; 65536])
}

fn external(path: &Path, region: (i32, i32)) -> io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    if path.extension().is_none_or(|e| e != "mca") {
        return Ok(paths);
    }
    let file = fs::File::open(path)?;
    if file.metadata()?.len() == 0 {
        return Ok(paths);
    }
    let mut offsets = [0; 4096];
    fs::read_exact_at(&file, &mut offsets, 0)?;
    for (slot, word) in offsets.as_chunks::<4>().0.iter().enumerate() {
        let offset = u32::from_be_bytes(*word);
        if offset == 0 {
            continue;
        }
        let mut id = [0];
        fs::read_exact_at(&file, &mut id, u64::from(offset >> 8) * 4096 + 4)?;
        if id[0] & 128 != 0 {
            let pos = pos_of(region, slot);
            paths.push(path.with_file_name(format!("c.{}.{}.mcc", pos.x, pos.z)));
        }
    }
    Ok(paths)
}

pub(super) fn stamp(path: &Path, region: (i32, i32)) -> io::Result<String> {
    let mut hash = digest(path)?;
    for side in external(path, region)? {
        hash.push_str(&digest(&side)?);
    }
    Ok(hash)
}

pub(super) fn staged(
    job: &Job,
    codecs: &Codecs,
    from: WorldFormat,
    to: WorldFormat,
    settings: &ConvertSettings,
    file: &Mutex<fs::File>,
    root: &Path,
) -> io::Result<ConvertStats> {
    let source = stamp(&job.source, job.region)?;
    let dir = files::with_suffix(&job.target, ".convert.tmp");
    fs::create_dir(&dir)?;
    let staged = Job {
        target: dir.join(
            job.target
                .file_name()
                .ok_or_else(|| conflict(&job.target))?,
        ),
        ..job.clone()
    };
    let result = (|| {
        let stats = convert_file(&staged, codecs, from, to, settings)?;
        let target = stamp(&staged.target, job.region)?;
        for path in external(&staged.target, job.region)? {
            fs::hard_link(
                &path,
                job.target
                    .with_file_name(path.file_name().ok_or_else(|| conflict(&path))?),
            )?;
        }
        fs::hard_link(&staged.target, &job.target)?;
        files::sync_parent(&job.target)?;
        let relative = job
            .target
            .strip_prefix(root)
            .map_err(|_| conflict(&job.target))?;
        append_journal(file, &serde_json::to_string(&(relative, source, target))?)?;
        Ok(stats)
    })();
    let _ = fs::remove_dir_all(dir);
    result
}

/// Recheck *all* pairs before touching the first original. After a crash an
/// already retired source is fine only while its verified target is still there.
pub(super) fn originals(
    root: &Path,
    level: &Path,
    dirs: &[PathBuf],
    to: WorldFormat,
) -> io::Result<Vec<PathBuf>> {
    let mut journal = read_journal(level)?.ok_or_else(|| conflict(level))?;
    if !journal.committed || journal.to != to {
        return Err(conflict(level));
    }
    let mut originals = Vec::new();
    let from = to.other();
    for dir in dirs {
        for (_, folder) in STREAMS {
            let dir = dir.join(folder);
            for (source, _) in region_files(&dir, from)? {
                let target = source.with_extension(to.extension());
                let relative = target.strip_prefix(root).map_err(|_| conflict(&source))?;
                if !journal.verified.contains_key(relative) {
                    return Err(conflict(&source));
                }
            }
            for (target, region) in region_files(&dir, to)? {
                let relative = target.strip_prefix(root).map_err(|_| conflict(&target))?;
                let Some((before, after)) = journal.verified.remove(relative) else {
                    continue;
                };
                if stamp(&target, region)? != after {
                    return Err(conflict(&target));
                }
                let source = target.with_extension(from.extension());
                if source.try_exists()? {
                    if stamp(&source, region)? != before {
                        return Err(conflict(&source));
                    }
                    let side = external(&source, region)?;
                    originals.push(source);
                    originals.extend(side);
                }
            }
        }
    }
    if !journal.verified.is_empty() {
        return Err(conflict(level));
    }
    Ok(originals)
}
