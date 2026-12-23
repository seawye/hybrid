#![allow(clippy::disallowed_methods, reason = "tests start plain threads")]

use super::*;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn temp(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("hybrid-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

/// Every file below `dir` but `session.lock`, by relative path.
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(dir: &Path, prefix: &str, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = format!("{prefix}{name}");
            if entry.file_type().unwrap().is_dir() {
                walk(&entry.path(), &format!("{rel}/"), out);
            } else if name != "session.lock" {
                out.insert(rel, fs::read(entry.path()).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, "", &mut out);
    out
}

fn objects(dir: &Path) -> usize {
    fs::read_dir(dir.join(OBJECTS)).map_or(0, |d| {
        d.flatten()
            .map(|f| fs::read_dir(f.path()).unwrap().count())
            .sum()
    })
}

/// Sets the time of `path` an hour back, as for a file not written since long before a backup.
fn age(path: &Path) {
    let file = File::options().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(3600))
        .unwrap();
}

fn region(seed: u8, len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| u8::try_from(i % 251).unwrap() ^ seed)
        .collect()
}

#[test]
fn utc_dates() {
    assert_eq!(utc(0), (1970, 1, 1, 0, 0, 0));
    assert_eq!(utc(1_795_556_538), (2026, 11, 24, 21, 42, 18));
    assert_eq!(utc(951_782_400), (2000, 2, 29, 0, 0, 0));
}

#[test]
fn archive_names() {
    assert_eq!(
        archive_parts("world-2026-12-05_15-00-00.zip", "world"),
        Some(("2026-12-05_15-00-00", None))
    );
    assert_eq!(
        archive_parts("world-2026-12-05_15-00-00-a_b-c.zip", "world"),
        Some(("2026-12-05_15-00-00", Some("a_b-c")))
    );
    assert_eq!(
        archive_parts("world-2026-12-05_15-00-00-x.manifest", "world"),
        Some(("2026-12-05_15-00-00", Some("x")))
    );
    assert_eq!(archive_parts("world-2026-12-05_15-00-00.zip", "wor"), None);
    assert_eq!(archive_parts("world_nether-2026-12-05.zip", "world"), None);
    assert!(!valid_label(""));
    assert!(!valid_label("a b"));
    assert!(!valid_label(&"a".repeat(MAX_LABEL + 1)));
    assert!(valid_label("Before_Update-2"));
}

#[test]
fn zip_backup_archives_the_world_and_prunes() {
    let root = temp("backup-zip");
    let world = root.join("world");
    fs::create_dir_all(world.join("dimensions/minecraft/overworld/region")).unwrap();
    fs::write(world.join("level.dat"), b"level").unwrap();
    fs::write(world.join("session.lock"), b"lock").unwrap();
    fs::write(
        world.join("dimensions/minecraft/overworld/region/r.0.0.mca"),
        vec![1u8; 10_000],
    )
    .unwrap();
    let settings = BackupSettings {
        directory: root.join("backups"),
        keep: 2,
        compression_level: 1,
        format: Format::Zip,
    };
    for i in 0..3 {
        // Older archives of the same name, sorted before the new one.
        fs::create_dir_all(&settings.directory).unwrap();
        fs::write(
            settings
                .directory
                .join(format!("world-2000-01-0{i}_00-00-00.zip")),
            b"",
        )
        .unwrap();
    }
    // Named archives never count against `keep`.
    let kept = settings
        .directory
        .join("world-1999-01-01_00-00-00-keep_me.zip");
    fs::write(&kept, b"").unwrap();
    let sources = std::slice::from_ref(&world);
    let archive = create_backup("world", None, &root, sources, &settings).unwrap();
    let mut zip = zip::ZipArchive::new(File::open(&archive).unwrap()).unwrap();
    let mut names: Vec<_> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "world/dimensions/minecraft/overworld/region/r.0.0.mca",
            "world/level.dat"
        ]
    );
    let mut region = Vec::new();
    zip.by_name("world/dimensions/minecraft/overworld/region/r.0.0.mca")
        .unwrap()
        .read_to_end(&mut region)
        .unwrap();
    assert_eq!(region, vec![1u8; 10_000]);
    let left: Vec<_> = fs::read_dir(&settings.directory)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left.len(), 3, "{left:?}");
    assert!(left.contains(&archive.file_name().unwrap().to_owned()));
    assert!(kept.exists());
    let second = create_backup("world", Some("before-update"), &root, sources, &settings).unwrap();
    let file = second.file_name().unwrap().to_str().unwrap();
    assert_eq!(
        archive_parts(file, "world").unwrap().1,
        Some("before-update")
    );
    assert!(create_backup("world", Some("../x"), &root, &[], &settings).is_err());
    // A zip backup restores into a new folder like an incremental one.
    let copy = root.join("copy");
    restore(&archive, &copy, false).unwrap();
    assert_eq!(files(&copy.join("world")), files(&world));
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn incremental_backups_store_unchanged_files_once_and_restore() {
    let root = temp("backup-incremental");
    let world = root.join("world");
    let regions = world.join("dimensions/minecraft/overworld/region");
    fs::create_dir_all(&regions).unwrap();
    fs::create_dir_all(world.join("playerdata")).unwrap();
    fs::write(world.join("level.dat"), b"level 1").unwrap();
    fs::write(world.join("session.lock"), b"lock").unwrap();
    fs::write(world.join("playerdata/a.dat"), b"player a").unwrap();
    fs::write(regions.join("r.0.0.mca"), region(1, 300_000)).unwrap();
    fs::write(regions.join("r.1.0.mca"), region(2, 200_000)).unwrap();
    for f in ["level.dat", "playerdata/a.dat"] {
        age(&world.join(f));
    }
    age(&regions.join("r.0.0.mca"));
    age(&regions.join("r.1.0.mca"));
    let settings = BackupSettings {
        directory: root.join("backups"),
        keep: 0,
        compression_level: 3,
        format: Format::Incremental,
    };
    let sources = std::slice::from_ref(&world);
    let first_state = files(&world);
    let first = create_backup("world", None, &root, sources, &settings).unwrap();
    assert_eq!(objects(&settings.directory), 4);
    // One region changes, one file is new, one is gone; the rest stays.
    fs::write(regions.join("r.0.0.mca"), region(3, 300_000)).unwrap();
    fs::write(world.join("level.dat"), b"level 2").unwrap();
    fs::write(regions.join("r.0.1.mca"), region(4, 100_000)).unwrap();
    fs::remove_file(world.join("playerdata/a.dat")).unwrap();
    // The backups are a second apart, so the second gets its own name.
    std::thread::sleep(Duration::from_millis(1100));
    let second = create_backup("world", None, &root, sources, &settings).unwrap();
    // Three new objects; the unchanged region and the removed player stay stored once.
    assert_eq!(objects(&settings.directory), 7);
    let list = list(&settings.directory, "world");
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].path, second);
    assert_eq!(list[0].size, 300_000 + 7 + 100_000 + 200_000);
    assert!(
        list[0].added > 0 && list[0].added < list[1].added + list[0].size,
        "{list:?}"
    );
    assert_eq!(
        resolve(&settings.directory, "world", "latest")
            .unwrap()
            .path,
        second
    );
    assert_eq!(
        resolve(&settings.directory, "world", &list[1].stamp)
            .unwrap()
            .path,
        first
    );
    // Both are complete snapshots.
    restore(&first, &root.join("r1"), false).unwrap();
    assert_eq!(files(&root.join("r1/world")), first_state);
    let stats = restore(&second, &root.join("r2"), false).unwrap();
    assert_eq!(stats.files, 4);
    assert_eq!(files(&root.join("r2/world")), files(&world));
    assert!(restore(&second, &root.join("r2"), false).is_err());
    // Export: one zip with the same entries as a zip backup.
    let out = root.join("export.zip");
    export(&second, &out, 1).unwrap();
    let mut zip = zip::ZipArchive::new(File::open(&out).unwrap()).unwrap();
    assert_eq!(zip.len(), 4);
    let mut level = String::new();
    zip.by_name("world/level.dat")
        .unwrap()
        .read_to_string(&mut level)
        .unwrap();
    assert_eq!(level, "level 2");
    // Rotation deletes the first backup and the objects only it needed.
    let settings = BackupSettings {
        keep: 1,
        ..settings
    };
    std::thread::sleep(Duration::from_millis(1100));
    let third = create_backup("world", None, &root, sources, &settings).unwrap();
    assert!(!first.exists() && !second.exists() && third.exists());
    assert_eq!(objects(&settings.directory), 4);
    fs::remove_dir_all(root.join("r2")).unwrap();
    restore(&third, &root.join("r2"), false).unwrap();
    assert_eq!(files(&root.join("r2/world")), files(&world));
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn scheduled_restore_keeps_the_replaced_world() {
    let root = temp("backup-pending");
    let world = root.join("world");
    fs::create_dir_all(world.join("data")).unwrap();
    fs::write(world.join("level.dat"), b"old").unwrap();
    fs::write(world.join("session.lock"), b"lock").unwrap();
    let settings = BackupSettings {
        directory: root.join("backups"),
        keep: 3,
        compression_level: 1,
        format: Format::Incremental,
    };
    let backup = create_backup(
        "world",
        None,
        &root,
        std::slice::from_ref(&world),
        &settings,
    )
    .unwrap();
    let before = files(&world);
    fs::write(world.join("level.dat"), b"new").unwrap();
    fs::write(world.join("data/extra.dat"), b"extra").unwrap();
    assert_eq!(
        apply_pending(&root, "world", &settings)
            .unwrap()
            .map(|s| s.files),
        None
    );
    let file = backup.file_name().unwrap().to_string_lossy().into_owned();
    schedule(&root, &file).unwrap();
    assert_eq!(pending(&root), Some(file));
    std::thread::sleep(Duration::from_millis(1100));
    let stats = apply_pending(&root, "world", &settings).unwrap().unwrap();
    assert_eq!(files(&world), before);
    assert_eq!(fs::read(world.join("session.lock")).unwrap(), b"lock");
    assert_eq!(pending(&root), None);
    // The replaced world is a named backup now.
    let saved = stats.saved.unwrap();
    let copy = root.join("saved");
    restore(&saved, &copy, false).unwrap();
    assert_eq!(
        fs::read(copy.join("world/data/extra.dat")).unwrap(),
        b"extra"
    );
    assert!(cancel_pending(&root).is_ok_and(|was| !was));
    fs::remove_dir_all(&root).unwrap();
}

fn settings_in(root: &Path, format: Format) -> BackupSettings {
    BackupSettings {
        directory: root.join("backups"),
        keep: 1,
        compression_level: 1,
        format,
    }
}

/// Flips a byte in the middle of `path`.
fn damage(path: &Path) {
    let mut bytes = fs::read(path).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    fs::write(path, bytes).unwrap();
}

#[test]
fn a_damaged_backup_changes_nothing() {
    for (format, missing) in [
        (Format::Incremental, false),
        (Format::Incremental, true),
        (Format::Zip, false),
    ] {
        let root = temp("backup-damaged");
        let world = root.join("world");
        fs::create_dir_all(world.join("data")).unwrap();
        fs::write(world.join("level.dat"), region(1, 50_000)).unwrap();
        let settings = settings_in(&root, format);
        let sources = std::slice::from_ref(&world);
        let backup = create_backup("world", None, &root, sources, &settings).unwrap();
        fs::write(world.join("level.dat"), b"new").unwrap();
        let before = files(&world);
        if format == Format::Zip {
            damage(&backup);
        } else {
            let hash = &store::read(&backup).unwrap().files[0].hash;
            let object = store::object_path(&settings.directory, hash).unwrap();
            if missing {
                fs::remove_file(object).unwrap();
            } else {
                damage(&object);
            }
        }
        let file = backup.file_name().unwrap().to_string_lossy().into_owned();
        schedule(&root, &file).unwrap();
        let error = apply_pending(&root, "world", &settings).unwrap_err();
        assert!(error.to_string().contains("Nothing was changed"), "{error}");
        assert_eq!(files(&world), before);
        assert_eq!(pending(&root), Some(file));
        assert_eq!(list(&settings.directory, "world").len(), 1);
        assert!(restore(&backup, &root, true).is_err());
        assert_eq!(files(&world), before);
        fs::remove_dir_all(&root).unwrap();
    }
}

#[test]
fn an_interrupted_restore_is_marked_and_done_again() {
    let root = temp("backup-interrupted");
    let world = root.join("world");
    fs::create_dir_all(&world).unwrap();
    fs::write(world.join("level.dat"), b"old").unwrap();
    let settings = settings_in(&root, Format::Incremental);
    let sources = std::slice::from_ref(&world);
    let backup = create_backup("world", None, &root, sources, &settings).unwrap();
    let file = backup.file_name().unwrap().to_string_lossy().into_owned();
    schedule(&root, &file).unwrap();
    let mark = world.join(UNFINISHED_RESTORE);
    fs::write(&mark, &file).unwrap();
    fs::remove_file(world.join("level.dat")).unwrap();
    apply_pending(&root, "world", &settings).unwrap().unwrap();
    assert!(!mark.exists());
    assert_eq!(fs::read(world.join("level.dat")).unwrap(), b"old");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_scheduled_backup_is_not_rotated_away() {
    let root = temp("backup-scheduled");
    let world = root.join("world");
    fs::create_dir_all(&world).unwrap();
    fs::write(world.join("level.dat"), b"old").unwrap();
    let settings = settings_in(&root, Format::Incremental);
    let sources = std::slice::from_ref(&world);
    let first = create_backup("world", None, &root, sources, &settings).unwrap();
    let old = settings
        .directory
        .join("world-2000-01-01_00-00-00.manifest");
    fs::rename(first, &old).unwrap();
    schedule(&root, "world-2000-01-01_00-00-00.manifest").unwrap();
    fs::write(world.join("level.dat"), b"new").unwrap();
    create_backup("world", None, &root, sources, &settings).unwrap();
    assert!(old.exists());
    apply_pending(&root, "world", &settings).unwrap().unwrap();
    assert_eq!(fs::read(world.join("level.dat")).unwrap(), b"old");
    // Not scheduled any more: the next backup rotates it away.
    create_backup("world", None, &root, sources, &settings).unwrap();
    assert!(!old.exists());
    fs::remove_dir_all(&root).unwrap();
}

/// Dimensions of two data packs with the same last name go back to their own places.
#[test]
fn folders_with_the_same_name_do_not_mix() {
    for format in [Format::Incremental, Format::Zip] {
        let root = temp("backup-same-name");
        let dirs = ["world", "world_a/caves", "world_b/caves"].map(|d| root.join(d));
        for (i, dir) in (0u8..).zip(&dirs) {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("r.0.0.mca"), region(i, 9000)).unwrap();
        }
        // Another folder with that name is no part of the backup.
        fs::create_dir_all(root.join("caves")).unwrap();
        fs::write(root.join("caves/mine.txt"), b"mine").unwrap();
        let settings = settings_in(&root, format);
        let backup = create_backup("world", None, &root, &dirs, &settings).unwrap();
        for dir in &dirs {
            fs::write(dir.join("r.0.0.mca"), b"changed").unwrap();
        }
        let zip = if format == Format::Incremental {
            let zip = root.join("backups/exported.zip");
            export(&backup, &zip, 1).unwrap();
            zip
        } else {
            backup.clone()
        };
        restore(&backup, &root, true).unwrap();
        let copy = root.join("copy");
        restore(&zip, &copy, false).unwrap();
        for (i, dir) in (0u8..).zip(&dirs) {
            assert_eq!(fs::read(dir.join("r.0.0.mca")).unwrap(), region(i, 9000));
            let copied = copy.join(dir.strip_prefix(&root).unwrap());
            assert_eq!(fs::read(copied.join("r.0.0.mca")).unwrap(), region(i, 9000));
        }
        assert_eq!(fs::read(root.join("caves/mine.txt")).unwrap(), b"mine");
        fs::remove_dir_all(&root).unwrap();
    }
}

/// A minimal S3 server: stores PUT bodies, multipart uploads and deletes by path.
type Bucket = Arc<Mutex<BTreeMap<String, Vec<u8>>>>;

fn mock_s3() -> (String, Bucket) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let store = Arc::new(Mutex::new(BTreeMap::new()));
    let shared = Arc::clone(&store);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let store = Arc::clone(&shared);
            std::thread::spawn(move || {
                let stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut out = stream;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        return;
                    }
                    let mut parts = line.split(' ');
                    let method = parts.next().unwrap().to_owned();
                    let target = parts.next().unwrap().to_owned();
                    let (mut len, mut signed) = (0usize, false);
                    loop {
                        let mut header = String::new();
                        reader.read_line(&mut header).unwrap();
                        let header = header.trim_end();
                        if header.is_empty() {
                            break;
                        }
                        let (k, v) = header.split_once(':').unwrap();
                        match k.to_ascii_lowercase().as_str() {
                            "content-length" => len = v.trim().parse().unwrap(),
                            "transfer-encoding" => panic!("S3 needs a length"),
                            "authorization" => {
                                signed = v.trim().starts_with("AWS4-HMAC-SHA256 Credential=AK/");
                            }
                            _ => {}
                        }
                    }
                    let mut body = vec![0; len];
                    reader.read_exact(&mut body).unwrap();
                    assert!(signed, "unsigned {method} {target}");
                    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
                    let mut answer = String::new();
                    let mut store = store.lock().unwrap();
                    match (method.as_str(), query) {
                        ("POST", "uploads=") => {
                            answer = "<InitiateMultipartUploadResult><UploadId>u1</UploadId>\
                                      </InitiateMultipartUploadResult>"
                                .to_owned();
                        }
                        ("PUT", q) if q.starts_with("partNumber=") => {
                            let n: u32 = q[11..q.find('&').unwrap()].parse().unwrap();
                            store.insert(format!("{path}#part{n:05}"), body);
                        }
                        ("POST", _) => {
                            let parts: Vec<String> = store
                                .keys()
                                .filter(|k| k.starts_with(&format!("{path}#part")))
                                .cloned()
                                .collect();
                            let mut whole = Vec::new();
                            for p in parts {
                                whole.extend(store.remove(&p).unwrap());
                            }
                            store.insert(path.to_owned(), whole);
                        }
                        ("PUT", _) => {
                            store.insert(path.to_owned(), body);
                        }
                        ("DELETE", _) => {
                            store.remove(path);
                        }
                        _ => panic!("unexpected {method} {target}"),
                    }
                    drop(store);
                    write!(
                        out,
                        "HTTP/1.1 200 OK\r\nETag: \"e\"\r\nContent-Length: {}\r\n\r\n{answer}",
                        answer.len()
                    )
                    .unwrap();
                }
            });
        }
    });
    (format!("http://127.0.0.1:{port}"), store)
}

#[test]
fn remote_mirrors_the_backup_folder() {
    let root = temp("backup-remote");
    let world = root.join("world");
    fs::create_dir_all(&world).unwrap();
    fs::write(world.join("level.dat"), b"level").unwrap();
    fs::write(world.join("r.0.0.mca"), region(5, 50_000)).unwrap();
    let settings = BackupSettings {
        directory: root.join("backups"),
        keep: 1,
        compression_level: 0,
        format: Format::Incremental,
    };
    let (endpoint, bucket) = mock_s3();
    let remote = remote::Remote {
        endpoint,
        bucket: "b".to_owned(),
        prefix: "srv/".to_owned(),
        region: "us-east-1".to_owned(),
        path_style: true,
        access_key: "AK".to_owned(),
        secret_key: "SK".to_owned(),
    };
    let stop = AtomicBool::new(false);
    let first = create_backup(
        "world",
        None,
        &root,
        std::slice::from_ref(&world),
        &settings,
    )
    .unwrap();
    // Parts of 10 kB: the region goes up in five parts.
    let stats = remote::sync_parts(&settings.directory, &remote, &stop, 10_000).unwrap();
    assert_eq!(stats.uploaded, 3);
    let keys: Vec<String> = bucket.lock().unwrap().keys().cloned().collect();
    let manifest = format!("/b/srv/{}", first.file_name().unwrap().to_string_lossy());
    assert!(keys.contains(&manifest), "{keys:?}");
    let region_hash = store::read(&first)
        .unwrap()
        .files
        .into_iter()
        .find(|f| f.path == "world/r.0.0.mca")
        .unwrap()
        .hash;
    let region_key = format!("/b/srv/objects/{}/{region_hash}", &region_hash[..2]);
    assert_eq!(bucket.lock().unwrap()[&region_key], region(5, 50_000));
    // Nothing new: nothing is sent.
    let again = remote::sync_parts(&settings.directory, &remote, &stop, 10_000).unwrap();
    assert_eq!(again, remote::SyncStats::default());
    // The next backup replaces the first (keep = 1); the remote follows.
    fs::write(world.join("level.dat"), b"level 2").unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    create_backup(
        "world",
        None,
        &root,
        std::slice::from_ref(&world),
        &settings,
    )
    .unwrap();
    let stats = remote::sync_parts(&settings.directory, &remote, &stop, 10_000).unwrap();
    assert_eq!((stats.uploaded, stats.deleted), (2, 2));
    let keys: Vec<String> = bucket.lock().unwrap().keys().cloned().collect();
    assert_eq!(keys.len(), 3, "{keys:?}");
    assert!(!keys.contains(&manifest));
    assert!(keys.contains(&region_key));
    fs::remove_dir_all(&root).unwrap();
}
