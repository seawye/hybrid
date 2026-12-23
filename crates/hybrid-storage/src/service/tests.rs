#![allow(
    clippy::disallowed_methods,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "test data: small values built for the test; tests start plain threads"
)]

use super::*;
use crate::blocking;
use crate::compression::Compression;
use hybrid_base::jcast;
use hybrid_chunk::store::{Completion, DimensionId};
use std::path::Path;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hybrid-{name}-{}", std::process::id()));
    let _ = hybrid_platform::fs::remove_dir_all(&dir);
    hybrid_platform::fs::create_dir_all(&dir).unwrap();
    dir
}

fn key(pos: ChunkPos) -> RecordKey {
    RecordKey::chunk(DimensionId(0), pos)
}

/// A record whose bytes depend on the chunk and a version.
fn record(pos: ChunkPos, version: u8) -> Arc<[u8]> {
    let tag = (pos.x as u8).wrapping_mul(31) ^ (pos.z as u8) ^ version.wrapping_mul(17);
    let mut bytes = vec![tag; 3000 + (jcast::index(pos.x) & 7) * 1000 + usize::from(version)];
    bytes[0] = Compression::None.id();
    Arc::from(bytes)
}

/// A get right after a put returns the new bytes, whether the write is still queued or
/// already on disk; a commit makes them durable.
#[test]
fn read_your_writes() {
    read_your_writes_in(WorldFormat::Anvil);
    read_your_writes_in(WorldFormat::Hybrid);
}

fn read_your_writes_in(format: WorldFormat) {
    let dir = temp_dir(&format!("store-ryw-{}", format.name()));
    let pool = IoPool::new(2).unwrap();
    let store = RegionStore::new(dir.clone(), format, StoreSettings::default(), pool.clone());
    let pos = ChunkPos::new(3, -7);
    for version in 0..200u8 {
        let (to, inbox) = CompletionTarget::channel();
        store.submit(
            Token(1),
            vec![StoreOp::Put {
                key: key(pos),
                meta: RecordMeta::default(),
                bytes: record(pos, version),
            }],
            Priority::Background,
            to.clone(),
        );
        store.submit(Token(2), vec![StoreOp::Get(key(pos))], Priority::Urgent, to);
        let mut got = None;
        for _ in 0..2 {
            if let Completion::Op {
                token: Token(2),
                result,
                ..
            } = inbox.recv().unwrap()
            {
                got = Some(result);
            }
        }
        match got {
            Some(StoreResult::Record(_, bytes)) => assert_eq!(bytes, record(pos, version)),
            other => panic!("version {version}: {other:?}"),
        }
    }
    assert!(store.stats().pending_hits > 0, "{:?}", store.stats());
    blocking::commit(&store).unwrap();
    let reopened = RegionStore::new(dir.clone(), format, StoreSettings::default(), pool.clone());
    assert_eq!(
        blocking::get(&reopened, &[key(pos)])
            .pop()
            .unwrap()
            .unwrap(),
        Some(record(pos, 199))
    );
    pool.shutdown();
    hybrid_platform::fs::remove_dir_all(dir).unwrap();
}

/// A write that fails (disk full, read-only, here a file where the folder must be) is
/// answered as failed but kept: reads get it, it stays out of the backlog, and a later
/// commit writes it once the disk takes it again (#167).
#[test]
fn failed_writes_are_kept_and_retried() {
    for format in [WorldFormat::Anvil, WorldFormat::Hybrid] {
        let dir = temp_dir(&format!("store-failed-{}", format.name()));
        hybrid_platform::fs::write(dir.join("region"), b"in the way").unwrap();
        let pool = IoPool::new(2).unwrap();
        let store = RegionStore::new(dir.clone(), format, StoreSettings::default(), pool.clone());
        let pos = ChunkPos::new(-40, 17);
        let (to, inbox) = CompletionTarget::channel();
        store.submit(
            Token(1),
            vec![StoreOp::Put {
                key: key(pos),
                meta: RecordMeta::default(),
                bytes: record(pos, 1),
            }],
            Priority::Background,
            to,
        );
        match inbox.recv().unwrap() {
            Completion::Op {
                result: StoreResult::Failed(_),
                ..
            } => {}
            other => panic!("{format:?}: {other:?}"),
        }
        assert_eq!(store.backlog(), 0);
        assert_eq!(
            blocking::get(&store, &[key(pos)]).pop().unwrap().unwrap(),
            Some(record(pos, 1))
        );
        assert!(blocking::commit(&store).is_err());
        // The disk takes writes again: the next commit writes the kept record.
        hybrid_platform::fs::remove_file(dir.join("region")).unwrap();
        blocking::commit(&store).unwrap();
        let reopened =
            RegionStore::new(dir.clone(), format, StoreSettings::default(), pool.clone());
        assert_eq!(
            blocking::get(&reopened, &[key(pos)])
                .pop()
                .unwrap()
                .unwrap(),
            Some(record(pos, 1))
        );
        pool.shutdown();
        hybrid_platform::fs::remove_dir_all(dir).unwrap();
    }
}

/// Writes that fail on the disk itself (run under a file size limit, `ulimit -f 512` with
/// `SIGXFSZ` ignored, and `HYBRID_FSIZE_LIMITED` set; skipped otherwise): region files
/// cannot grow, writes fail midway, every record stays readable from memory, and a new
/// store finds the last version that was written of every chunk undamaged (#167).
#[test]
fn writes_failing_on_the_disk_damage_nothing() {
    if std::env::var_os("HYBRID_FSIZE_LIMITED").is_none() {
        return;
    }
    for format in [WorldFormat::Anvil, WorldFormat::Hybrid] {
        let dir = temp_dir(&format!("store-fsize-{}", format.name()));
        let pool = IoPool::new(2).unwrap();
        let store = RegionStore::new(dir.clone(), format, StoreSettings::default(), pool.clone());
        let mut latest: FxHashMap<ChunkPos, u8> = FxHashMap::default();
        let mut written: FxHashMap<ChunkPos, u8> = FxHashMap::default();
        let mut failures = 0;
        for i in 0..600 {
            let pos = ChunkPos::new(i % 24, (i / 24) % 8);
            let version = (i / 24) as u8;
            let result = blocking::put(&store, vec![(key(pos), record(pos, version))]).pop();
            latest.insert(pos, version);
            match result.unwrap() {
                Ok(()) => {
                    written.insert(pos, version);
                }
                Err(e) => {
                    assert_eq!(e.kind(), io::ErrorKind::FileTooLarge, "{format:?}: {e}");
                    failures += 1;
                }
            }
            if i % 16 == 15 {
                let _ = blocking::commit(&store);
            }
        }
        assert!(failures > 0, "{format:?}: no write failed");
        for (&pos, &version) in &latest {
            assert_eq!(
                blocking::get(&store, &[key(pos)]).pop().unwrap().unwrap(),
                Some(record(pos, version)),
                "{format:?} {pos:?} from memory"
            );
        }
        assert!(blocking::commit(&store).is_err());
        let reopened =
            RegionStore::new(dir.clone(), format, StoreSettings::default(), pool.clone());
        for (&pos, &version) in &written {
            assert_eq!(
                blocking::get(&reopened, &[key(pos)])
                    .pop()
                    .unwrap()
                    .unwrap(),
                Some(record(pos, version)),
                "{format:?} {pos:?} on disk"
            );
        }
        pool.shutdown();
        hybrid_platform::fs::remove_dir_all(&dir).unwrap();
    }
}

/// A process killed while it saves (`HYBRID_KILL_TEST=<dir>`; skipped otherwise): with
/// `HYBRID_KILL_MODE=write` it saves and commits until it is killed (`kill -9`), with
/// `check` every chunk in the files must be one complete version (#167).
#[test]
fn killed_while_saving() {
    let Some(root) = std::env::var_os("HYBRID_KILL_TEST").map(PathBuf::from) else {
        return;
    };
    let write = std::env::var("HYBRID_KILL_MODE").as_deref() == Ok("write");
    for format in [WorldFormat::Anvil, WorldFormat::Hybrid] {
        let dir = root.join(format.name());
        let pool = IoPool::new(2).unwrap();
        let store = RegionStore::new(dir.clone(), format, StoreSettings::default(), pool.clone());
        let positions: Vec<ChunkPos> = (0..256)
            .map(|i| ChunkPos::new(i % 40 - 20, i / 40 - 3))
            .collect();
        if write {
            std::thread::spawn(move || {
                for version in (0..200u8).cycle() {
                    let ops = positions
                        .iter()
                        .map(|&pos| (key(pos), record(pos, version)))
                        .collect();
                    let _ = blocking::put(&store, ops);
                    if version % 3 == 0 {
                        let _ = blocking::commit(&store);
                    }
                }
            });
            continue;
        }
        let mut found = 0;
        for (pos, got) in positions.iter().zip(blocking::get(
            &store,
            &positions.iter().map(|&p| key(p)).collect::<Vec<_>>(),
        )) {
            let Some(bytes) = got.unwrap() else {
                continue;
            };
            found += 1;
            let version = bytes.len() - 3000 - (jcast::index(pos.x) & 7) * 1000;
            assert_eq!(bytes, record(*pos, version as u8), "{format:?} {pos:?}");
        }
        assert!(found > 0, "{format:?}: nothing was saved");
        pool.shutdown();
    }
    if write {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}

/// A damaged index cannot be replaced by an empty region.
#[test]
fn damaged_own_files_stay_in_place() {
    let dir = temp_dir("store-damaged-vwr");
    hybrid_platform::fs::create_dir_all(dir.join("region")).unwrap();
    let path = dir.join("region").join("r.0.0.vwr");
    hybrid_platform::fs::write(&path, vec![7u8; 100_000]).unwrap();
    let pool = IoPool::new(1).unwrap();
    let store = RegionStore::new(
        dir.clone(),
        WorldFormat::Hybrid,
        StoreSettings::default(),
        pool.clone(),
    );
    let pos = ChunkPos::new(2, 3);
    assert!(blocking::get(&store, &[key(pos)]).pop().unwrap().is_err());
    assert!(
        blocking::put(&store, vec![(key(pos), record(pos, 1))])
            .pop()
            .unwrap()
            .is_err()
    );
    assert!(blocking::commit(&store).is_err());
    assert_eq!(
        hybrid_platform::fs::read(&path).unwrap(),
        vec![7u8; 100_000]
    );
    pool.shutdown();
    hybrid_platform::fs::remove_dir_all(dir).unwrap();
}

/// A write that never reached the header (a crash between the record and its header
/// entry) leaves the old record readable: replaced sectors are not reused before a sync.
#[test]
fn crash_keeps_the_old_record() {
    let dir = temp_dir("store-crash");
    let path = dir.join("r.0.0.mca");
    let pos = ChunkPos::new(5, 9);
    let mut region = RegionFile::open(&path, true).unwrap().unwrap();
    region.write_record(pos, &record(pos, 1)).unwrap();
    region.sync().unwrap();
    let header = hybrid_platform::fs::read(&path).unwrap()[..8192].to_vec();
    // Two more versions before the next sync: neither may land on the synced sectors.
    region.write_record(pos, &record(pos, 2)).unwrap();
    region.write_record(pos, &record(pos, 3)).unwrap();
    drop(region);
    // The crash: the new header entry is lost, the records were written.
    let mut file = hybrid_platform::fs::read(&path).unwrap();
    file[..8192].copy_from_slice(&header);
    hybrid_platform::fs::write(&path, &file).unwrap();
    let region = RegionFile::open(&path, false).unwrap().unwrap();
    assert_eq!(
        region.read_record(pos).unwrap().as_deref(),
        Some(&record(pos, 1)[..])
    );
    hybrid_platform::fs::remove_dir_all(dir).unwrap();
}

/// Many threads writing into far more region files than stay open, then reading them back
/// from many threads and from a fresh store: every chunk is intact (#50).
#[test]
fn many_threads_many_regions() {
    many_threads_many_regions_in(WorldFormat::Anvil);
    many_threads_many_regions_in(WorldFormat::Hybrid);
}

/// Own-format chunks with many biomes (and unused biome palette entries) written from many
/// threads into more regions than stay open, committed, and read back by a fresh store:
/// every chunk decodes to what was saved (#142, #133).
#[test]
fn own_format_chunks_reload_from_many_threads() {
    use crate::chunk_nbt::tests::{codec, golden};
    use crate::own_codec::tests::with_unused_biomes;
    use crate::own_codec::{DEFAULT_LEVEL, OwnCodec};

    let chunks = golden();
    let anvil = codec(&chunks);
    let own = OwnCodec::new(anvil.info(), DEFAULT_LEVEL);
    let biomes = anvil.info().biomes.len();
    let base: Vec<_> = chunks
        .iter()
        .map(|(pos, bytes, _)| anvil.read_bytes(*pos, bytes).unwrap().value)
        .collect();
    let (regions, per_region, threads) = (12, 6, 8);
    let pos = |n: i32| ChunkPos::new((n % regions - 6) * 32 + n / regions * 5, n % 3 * 32 - 40);
    let chunk_at = |n: i32| {
        let mut chunk = base[jcast::index(n) % base.len()].clone();
        chunk.pos = pos(n);
        for entity in &mut chunk.block_entities {
            entity.pos = crate::chunk_nbt::in_chunk(chunk.pos, entity.pos);
        }
        with_unused_biomes(&mut chunk, biomes, jcast::index(n));
        chunk
    };
    let count = regions * per_region;
    let dir = temp_dir("store-own-biomes");
    let pool = IoPool::new(4).unwrap();
    let settings = StoreSettings {
        max_open_files: 4,
        ..StoreSettings::default()
    };
    let store = RegionStore::new(dir.clone(), WorldFormat::Hybrid, settings, pool.clone());
    std::thread::scope(|scope| {
        for t in 0..threads {
            let (store, own) = (&store, &own);
            scope.spawn(move || {
                for n in (t..count).step_by(jcast::index(threads)) {
                    let chunk = chunk_at(n);
                    let results = blocking::save(store, own, DimensionId(0), &[&chunk]);
                    assert!(results.iter().all(Result::is_ok), "{results:?}");
                }
            });
        }
    });
    blocking::commit(&store).unwrap();
    let fresh = RegionStore::new(dir.clone(), WorldFormat::Hybrid, settings, pool.clone());
    let positions: Vec<ChunkPos> = (0..count).map(pos).collect();
    for (n, got) in (0..count).zip(blocking::load(&fresh, &own, DimensionId(0), &positions)) {
        let back = got.unwrap().expect("a saved chunk");
        assert_eq!(
            own.encode_raw(&back).1,
            own.encode_raw(&chunk_at(n)).1,
            "{n}"
        );
    }
    pool.shutdown();
    hybrid_platform::fs::remove_dir_all(dir).unwrap();
}

fn many_threads_many_regions_in(format: WorldFormat) {
    let dir = temp_dir(&format!("store-many-{}", format.name()));
    let pool = IoPool::new(4).unwrap();
    let settings = StoreSettings {
        max_open_files: 4,
        read_cache: 1 << 20,
        ..StoreSettings::default()
    };
    let store = RegionStore::new(dir.clone(), format, settings, pool.clone());
    let (files, threads, per_file) = (64, 16, 24);
    let pos = |file: i32, i: i32| ChunkPos::new((file % 8 - 4) * 32 + i, (file / 8 - 4) * 32 + i);
    std::thread::scope(|scope| {
        for t in 0..threads {
            let store = &store;
            scope.spawn(move || {
                // Each file gets chunks from several threads, interleaved with other files;
                // every chunk is written twice, the second version must win.
                for version in 0..2 {
                    for i in 0..per_file {
                        let records = (0..files)
                            .filter(|f| (f + i) % threads == t)
                            .map(|file| (key(pos(file, i)), record(pos(file, i), version)))
                            .collect();
                        let results = blocking::put(store, records);
                        assert!(results.iter().all(Result::is_ok), "{results:?}");
                    }
                }
            });
        }
    });
    let check = |store: &RegionStore| {
        std::thread::scope(|scope| {
            for t in 0..threads {
                scope.spawn(move || {
                    let keys: Vec<RecordKey> = (0..files)
                        .flat_map(|file| (0..per_file).map(move |i| pos(file, i)))
                        .filter(|p| (p.x + p.z).rem_euclid(threads) == t)
                        .map(key)
                        .collect();
                    for (key, got) in keys.iter().zip(blocking::get(store, &keys)) {
                        assert_eq!(
                            got.unwrap().as_deref(),
                            Some(&record(key.pos, 1)[..]),
                            "chunk {:?}",
                            key.pos
                        );
                    }
                });
            }
        });
    };
    check(&store);
    blocking::commit(&store).unwrap();
    assert!(store.open_files() <= 64, "{}", store.open_files());
    check(&RegionStore::new(
        dir.clone(),
        format,
        settings,
        pool.clone(),
    ));
    pool.shutdown();
    hybrid_platform::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn joint_recovery_repeats_targets_after_interrupted_replay() {
    use crate::{
        player_data::{MenuReturn, PlayerDataStore, PlayerFiles, PlayerRecordStore},
        writer::FileWriter,
    };
    use hybrid_nbt::{Compound, Tag};
    use hybrid_platform::fs;
    for format in [WorldFormat::Anvil, WorldFormat::Hybrid] {
        let base = temp_dir(&format!("joint-{}", format.name()));
        let level = base.join("world");
        let dir = level.join("dimensions/minecraft/overworld");
        let pool = IoPool::new(1).unwrap();
        let mut writer = FileWriter::start().unwrap();
        writer.enable_journal(&base, &level);
        let mut store =
            RegionStore::new(dir.clone(), format, StoreSettings::default(), pool.clone());
        store.staging =
            crate::journal::Staging::new(store.clone(), &writer, &dir, "minecraft:overworld")
                .unwrap();
        let files = PlayerFiles::journaled(&level, writer.journal().unwrap().clone());
        let players = PlayerDataStore::new(Arc::new(files.clone())).with_writer(writer.clone());
        let pos = ChunkPos::new(6, 0);
        let key = RecordKey::entities(DimensionId(0), pos);
        let logs = |n| Compound::new().with("Inventory", n).with("unknown", 77);
        let disk = PlayerFiles::new(&level);
        files.write_data(1, &logs(1)).unwrap();
        let put = StoreOp::Put {
            key,
            meta: RecordMeta::default(),
            bytes: record(pos, 5),
        };
        assert!(matches!(
            blocking::run(&store, vec![put]).first(),
            Some(StoreResult::Done)
        ));
        assert!(writer.publish_now());
        let journal = writer.journal().unwrap();
        let moving = journal.travelling(0, 1);
        assert!(journal.independent(2).is_ok());
        assert!(journal.in_transit());
        assert_eq!(
            journal.independent(1).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert!(journal.take_request());
        drop(moving);
        assert!(!journal.in_transit());
        assert!(journal.independent(0).is_err());
        assert!(writer.publish_now());
        assert!(journal.independent(0).is_ok());
        assert!(journal.independent(1).is_ok());
        assert_eq!(disk.read_data(1).unwrap(), Some(logs(1)));
        let before = logs(6);
        let restore = || {
            players.return_to_live(
                1,
                9,
                Some(|d: &mut crate::player_data::PlayerData| {
                    d.other.insert("Inventory", 7);
                }),
                before.clone(),
            )
        };
        assert_eq!(restore().unwrap_err().kind(), io::ErrorKind::WouldBlock);
        assert!(writer.journal().unwrap().take_request());
        files.write_data(1, &before).unwrap();
        blocking::run(&store, vec![StoreOp::Delete(key)]);
        blocking::commit(&store).unwrap();
        assert_eq!(disk.read_data(1).unwrap(), Some(logs(1)));
        assert_eq!(files.read_data(1).unwrap(), Some(logs(6)));
        assert_eq!(blocking::get(&store, &[key])[0].as_ref().unwrap(), &None);
        // Interrupt after the region delete, before replacing the player. A second
        // process must also leave the journal intact if replay fails at that point.
        let player = level
            .join("players/data")
            .join(format!("{}.dat", crate::player_data::uuid_string(1)));
        let old = player.with_extension("before");
        fs::rename(&player, &old).unwrap();
        fs::create_dir(&player).unwrap();
        assert!(!writer.publish_now());
        drop(store);
        pool.shutdown();
        let wal = level.join("hybrid/transfer.redo");
        assert!(wal.exists());
        assert!(crate::journal::recover(&base, &level).is_err());
        assert!(wal.exists());
        let sealed = fs::read(&wal).unwrap();
        let mut damaged = sealed.clone();
        damaged[0] ^= 1;
        fs::write(&wal, damaged).unwrap();
        assert_eq!(
            crate::journal::recover(&base, &level).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        fs::write(&wal, &sealed[..sealed.len() - 1]).unwrap();
        assert_eq!(
            crate::journal::recover(&base, &level).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        fs::write(&wal, sealed).unwrap();
        fs::remove_dir(&player).unwrap();
        fs::rename(old, &player).unwrap();
        crate::journal::recover(&base, &level).unwrap();
        crate::journal::recover(&base, &level).unwrap();
        assert!(!wal.exists());
        assert_eq!(disk.read_data(1).unwrap(), Some(logs(6)));
        let pool = IoPool::new(1).unwrap();
        let store = RegionStore::new(dir, format, StoreSettings::default(), pool.clone());
        assert_eq!(blocking::get(&store, &[key])[0].as_ref().unwrap(), &None);
        pool.shutdown();
        let mut writer = FileWriter::start().unwrap();
        writer.enable_journal(&base, &level);
        let players = PlayerDataStore::new(Arc::new(PlayerFiles::journaled(
            &level,
            writer.journal().unwrap().clone(),
        )))
        .with_writer(writer);
        for expected in [MenuReturn::Committed, MenuReturn::AlreadyCommitted] {
            let result = players
                .return_to_live(
                    1,
                    9,
                    Some(|d: &mut crate::player_data::PlayerData| {
                        d.other.insert("Inventory", 7);
                    }),
                    before.clone(),
                )
                .unwrap();
            assert_eq!(result, expected);
        }
        let data = disk.read_data(1).unwrap().unwrap();
        assert_eq!(data.get("Inventory"), Some(&Tag::Int(7)));
        assert_eq!(data.get("unknown"), Some(&Tag::Int(77)));
        let mut writer = FileWriter::start().unwrap();
        writer.enable_journal(&base, &level);
        let files = PlayerFiles::journaled(&level, writer.journal().unwrap().clone());
        files.write_data(2, &logs(3)).unwrap();
        files
            .write_data(3, &logs(4).with("Dimension", "minecraft:the_end"))
            .unwrap();
        writer
            .publish_local(0, "minecraft:overworld".into())
            .unwrap();
        assert_eq!(disk.read_data(2).unwrap(), Some(logs(3)));
        assert_eq!(disk.read_data(3).unwrap(), None);
        assert!(writer.publish_now());
        assert!(disk.read_data(3).unwrap().is_some());
        fs::remove_dir_all(&base).unwrap();
    }
}

/// A journal changes worlds outside its own world folder only if this server folder wrote it.
#[test]
fn a_foreign_journal_does_not_touch_other_worlds() {
    use crate::{journal, writer::FileWriter};
    use hybrid_platform::fs;
    let format = WorldFormat::Hybrid;
    let pos = ChunkPos::new(0, 0);
    // A server with a journal that waits: the region of its extra world cannot be written.
    let home = temp_dir("journal-home");
    let other = Path::new("other/dimensions/minecraft/other");
    let pool = IoPool::new(1).unwrap();
    let open = |dir: PathBuf| RegionStore::new(dir, format, StoreSettings::default(), pool.clone());
    let blocked = home.join(other).join("region/r.0.0.vwr");
    fs::create_dir_all(&blocked).unwrap();
    fs::write(home.join("other/session.lock"), "").unwrap();
    let mut writer = FileWriter::start().unwrap();
    writer.enable_journal(&home, &home.join("world"));
    let mut store = open(home.join(other));
    store.staging =
        journal::Staging::new(store.clone(), &writer, &home.join(other), "minecraft:other")
            .unwrap();
    blocking::put(&store, vec![(key(pos), record(pos, 9))]);
    assert!(!writer.publish_now());
    let redo = "world/hybrid/transfer.redo";
    assert!(home.join(redo).exists());

    // Its world folder in another server folder that has a world of that name.
    let away = temp_dir("journal-away");
    fs::create_dir_all(away.join("world/hybrid")).unwrap();
    for file in ["transfer.redo", "server-id"] {
        let file = Path::new("world/hybrid").join(file);
        fs::copy(home.join(&file), away.join(&file)).unwrap();
    }
    fs::create_dir_all(away.join(other)).unwrap();
    fs::write(away.join("other/session.lock"), "").unwrap();
    let theirs = open(away.join(other));
    blocking::put(&theirs, vec![(key(pos), record(pos, 1))]);
    blocking::commit(&theirs).unwrap();
    let version = |base: &Path| {
        let store = open(base.join(other));
        let stored = blocking::get(&store, &[key(pos)]).pop().unwrap().unwrap();
        (0..20).find(|&n| stored.as_ref() == Some(&record(pos, n)))
    };
    let error = journal::recover(&away, &away.join("world")).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert!(error.to_string().contains("other"), "{error}");
    assert_eq!(version(&away), Some(1));
    // The owner can say that it belongs here.
    fs::copy(
        away.join(".hybrid-server-id"),
        away.join("world/hybrid/server-id"),
    )
    .unwrap();
    journal::recover(&away, &away.join("world")).unwrap();
    assert_eq!(version(&away), Some(9));

    // At home it is finished as before.
    fs::remove_dir(&blocked).unwrap();
    journal::recover(&home, &home.join("world")).unwrap();
    assert_eq!(version(&home), Some(9));
    pool.shutdown();
    for dir in [home, away] {
        fs::remove_dir_all(&dir).unwrap();
    }
}

/// A file that cannot be written holds back its own records only: the others are published, also
/// later ones, its newest record waits in the journal, and recovery or the next group writes it.
#[test]
fn a_failed_file_does_not_hold_back_other_records() {
    use crate::{
        player_data::{PlayerFiles, PlayerRecordStore, uuid_string},
        writer::FileWriter,
    };
    use hybrid_nbt::Compound;
    use hybrid_platform::fs;
    for format in [WorldFormat::Anvil, WorldFormat::Hybrid] {
        let base = temp_dir(&format!("failed-file-{}", format.name()));
        let level = base.join("world");
        let dir = level.join("dimensions/minecraft/overworld");
        let pool = IoPool::new(1).unwrap();
        let mut writer = FileWriter::start().unwrap();
        writer.enable_journal(&base, &level);
        let mut store =
            RegionStore::new(dir.clone(), format, StoreSettings::default(), pool.clone());
        store.staging =
            crate::journal::Staging::new(store.clone(), &writer, &dir, "minecraft:overworld")
                .unwrap();
        let files = PlayerFiles::journaled(&level, writer.journal().unwrap().clone());
        let disk = PlayerFiles::new(&level);
        let state = |n: i32| Compound::new().with("n", n);
        let path = |id| {
            level
                .join("players/data")
                .join(format!("{}.dat", uuid_string(id)))
        };
        // Player 1 and the region of `bad` cannot be written.
        let (bad, good) = (ChunkPos::new(0, 0), ChunkPos::new(40, 0));
        let region = dir.join(format!("region/r.0.0.{}", format.extension()));
        fs::create_dir_all(path(1)).unwrap();
        fs::create_dir_all(&region).unwrap();
        let save = |n: i32| {
            for id in [1, 2] {
                files.write_data(id, &state(n)).unwrap();
            }
            let n = u8::try_from(n).unwrap();
            let puts = [bad, good].map(|pos| (key(pos), record(pos, n)));
            for result in blocking::put(&store, puts.to_vec()) {
                result.unwrap();
            }
        };
        let on_disk = |pos: ChunkPos| {
            let store =
                RegionStore::new(dir.clone(), format, StoreSettings::default(), pool.clone());
            blocking::get(&store, &[key(pos)]).pop().unwrap()
        };
        for n in [1, 2] {
            save(n);
            assert!(!writer.publish_now(), "{format:?}");
            assert_eq!(disk.read_data(2).unwrap(), Some(state(n)), "{format:?}");
            let version = u8::try_from(n).unwrap();
            assert_eq!(on_disk(good).unwrap(), Some(record(good, version)));
            // Served from the journal, also after it was rewritten.
            assert_eq!(files.read_data(1).unwrap(), Some(state(n)), "{format:?}");
            assert_eq!(
                blocking::get(&store, &[key(bad)]).pop().unwrap().unwrap(),
                Some(record(bad, version))
            );
            assert!(writer.health().unsaved().contains("transfer.redo"));
        }
        // A crash now: the journal holds the newest state of exactly what is missing.
        let copy = base.join("copy");
        let copied = copy.join("world");
        fs::create_dir_all(copied.join("hybrid")).unwrap();
        let redo = "hybrid/transfer.redo";
        fs::copy(level.join(redo), copied.join(redo)).unwrap();
        crate::journal::recover(&copy, &copied).unwrap();
        let recovered = PlayerFiles::new(&copied);
        assert_eq!(recovered.read_data(1).unwrap(), Some(state(2)));
        assert_eq!(recovered.read_data(2).unwrap(), None);

        fs::remove_dir(path(1)).unwrap();
        fs::remove_dir(&region).unwrap();
        assert!(writer.publish_now(), "{format:?}");
        assert_eq!(writer.health().unwritten(), 0, "{format:?}");
        assert!(!level.join(redo).exists());
        assert_eq!(disk.read_data(1).unwrap(), Some(state(2)), "{format:?}");
        assert_eq!(on_disk(bad).unwrap(), Some(record(bad, 2)), "{format:?}");
        drop(store);
        pool.shutdown();
        fs::remove_dir_all(&base).unwrap();
    }
}

/// A small file that cannot be written keeps no group back.
#[test]
fn a_failed_small_file_does_not_hold_back_a_group() {
    use crate::{
        player_data::{PlayerFiles, PlayerRecordStore},
        writer::FileWriter,
    };
    use hybrid_nbt::Compound;
    let base = temp_dir("failed-small-file");
    let level = base.join("world");
    let mut writer = FileWriter::start().unwrap();
    writer.enable_journal(&base, &level);
    let owner = writer.clone();
    writer.submit(move || {
        let _ = owner.write_or_keep("statistics", || Err(io::Error::other("no")));
    });
    let files = PlayerFiles::journaled(&level, writer.journal().unwrap().clone());
    let state = Compound::new().with("n", 1);
    files.write_data(1, &state).unwrap();
    assert!(writer.publish_now());
    let disk = PlayerFiles::new(&level);
    assert_eq!(disk.read_data(1).unwrap(), Some(state));
    assert!(writer.health().unsaved().contains("statistics"));
    drop(writer);
    hybrid_platform::fs::remove_dir_all(&base).unwrap();
}
