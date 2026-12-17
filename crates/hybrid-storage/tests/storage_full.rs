//! A full disk or quota (`ENOSPC`, made by the platform's fault injection): every write that
//! fails is kept in memory and still read, the files keep their last written version, one
//! event tells it, and once the disk takes writes again the kept writes land on their own and
//! a second event tells that. The fault setting is for the whole process, so this binary has
//! this one test.

#![allow(
    clippy::unwrap_used,
    clippy::disallowed_methods,
    reason = "a test: failures panic; the test starts the store's threads"
)]

use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hybrid_base::ChunkPos;
use hybrid_chunk::store::{DimensionId, RecordKey};
use hybrid_platform::fs::faults::fail_writes;
use hybrid_storage::blocking;
use hybrid_storage::player_data::{JsonFile, PlayerDataStore};
use hybrid_storage::writer::FileWriter;
use hybrid_storage::{
    Compression, IoPool, RegionStore, StorageEvent, StorageHealth, StoreSettings, WorldFormat,
};

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hybrid-full-{}", std::process::id()));
    let _ = hybrid_platform::fs::remove_dir_all(&dir);
    hybrid_platform::fs::create_dir_all(&dir).unwrap();
    dir
}

fn key(pos: ChunkPos) -> RecordKey {
    RecordKey::chunk(DimensionId(0), pos)
}

fn record(version: u8) -> Arc<[u8]> {
    let mut bytes = vec![version; 5000];
    bytes[0] = Compression::None.id();
    Arc::from(bytes)
}

fn get(store: &RegionStore, pos: ChunkPos) -> Option<Arc<[u8]>> {
    blocking::get(store, &[key(pos)]).pop().unwrap().unwrap()
}

#[test]
fn full_disk_loses_nothing_and_recovers() {
    let dir = temp_dir();
    let health = StorageHealth::default();
    let events = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&events);
    health.set_hook(Box::new(move |e| seen.lock().unwrap().push(e.clone())));
    let pool = IoPool::with_health(2, health.clone()).unwrap();
    let writer = FileWriter::start_with(health.clone()).unwrap();
    let players = PlayerDataStore::files(&dir).with_writer(writer.clone());
    let uuid = 0x1234_u128;
    let (old, new) = (ChunkPos::new(5, -3), ChunkPos::new(40, 7));

    for format in [WorldFormat::Anvil, WorldFormat::Hybrid] {
        let world = dir.join(format.name());
        let store = RegionStore::new(
            world.clone(),
            format,
            StoreSettings::default(),
            pool.clone(),
        );
        blocking::put(&store, vec![(key(old), record(1))]);
        blocking::commit(&store).unwrap();

        fail_writes(Some(io::ErrorKind::StorageFull));
        let results = blocking::put(&store, vec![(key(old), record(2)), (key(new), record(3))]);
        for result in results {
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::StorageFull);
        }
        players.update(uuid, |data| data.game_mode = 3);
        players.save_json(JsonFile::Stats, uuid, "{\"a\":1}".to_owned());
        writer.flush();

        // Kept: reads get the new versions.
        assert_eq!(get(&store, old), Some(record(2)), "{format:?}");
        assert_eq!(get(&store, new), Some(record(3)), "{format:?}");
        assert!(blocking::commit(&store).is_err());
        assert_eq!(players.load(uuid).unwrap().unwrap().game_mode, 3);
        assert_eq!(
            players.load_json(JsonFile::Stats, uuid).unwrap().as_deref(),
            Some("{\"a\":1}")
        );
        assert!(matches!(
            events.lock().unwrap().last(),
            Some(StorageEvent::Full { unwritten, .. }) if *unwritten > 0
        ));
        // The files are undamaged and hold the last written version (a stop now).
        let on_disk = RegionStore::new(
            world.clone(),
            format,
            StoreSettings::default(),
            pool.clone(),
        );
        assert_eq!(get(&on_disk, old), Some(record(1)), "{format:?}");
        assert_eq!(get(&on_disk, new), None, "{format:?}");
        let fresh = PlayerDataStore::files(&dir);
        assert_ne!(
            fresh.load(uuid).unwrap().map(|d| d.game_mode),
            Some(3),
            "{format:?}"
        );
        assert!(health.wait_written(Duration::from_millis(50)) > 0);

        // Space is back: the kept writes land without another save.
        fail_writes(None);
        assert_eq!(
            health.wait_written(Duration::from_secs(30)),
            0,
            "{format:?}"
        );
        assert_eq!(
            events.lock().unwrap().last(),
            Some(&StorageEvent::Recovered)
        );
        let on_disk = RegionStore::new(world, format, StoreSettings::default(), pool.clone());
        assert_eq!(get(&on_disk, old), Some(record(2)), "{format:?}");
        assert_eq!(get(&on_disk, new), Some(record(3)), "{format:?}");
        let fresh = PlayerDataStore::files(&dir);
        assert_eq!(fresh.load(uuid).unwrap().unwrap().game_mode, 3);
        assert_eq!(
            fresh.load_json(JsonFile::Stats, uuid).unwrap().as_deref(),
            Some("{\"a\":1}")
        );
        // The next round starts from a file without the player's change.
        players.update(uuid, |data| data.game_mode = 0);
        writer.flush();
    }
    assert_eq!(events.lock().unwrap().len(), 4);
    pool.shutdown();
    hybrid_platform::fs::remove_dir_all(dir).unwrap();
}
