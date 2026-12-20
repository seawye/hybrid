use std::sync::Mutex;

use hybrid_chunk::store::RecordMeta;
use hybrid_nbt::{Compound, List};

use super::*;
use crate::service::{IoPool, RegionStore, StoreSettings};
use crate::trim::WatchedStore;
use crate::{AnvilCodec, Compression, WorldFormat, blocking};

const RULES: Rules = Rules {
    max_inhabited_ticks: 200,
};

/// The chunks to remove of one region, with their stamps.
type RegionChunks = ((i32, i32), Vec<(ChunkPos, u64)>);

/// The chunk and entities records of a chunk.
type Records = (Arc<[u8]>, Option<Arc<[u8]>>);

struct World {
    dir: PathBuf,
    pool: IoPool,
    target: Target,
    /// The records written, by chunk: chunk and entities.
    records: FxHashMap<ChunkPos, Records>,
}

impl World {
    fn open(dir: &Path, format: WorldFormat) -> (IoPool, Target) {
        let golden = crate::chunk_nbt::tests::golden();
        let codec = AnvilCodec {
            codec: crate::chunk_nbt::tests::codec(&golden),
            compression: Compression::Deflate,
        };
        let pool = IoPool::new(2).unwrap();
        let store = RegionStore::new(
            dir.to_owned(),
            format,
            StoreSettings::default(),
            pool.clone(),
        );
        let (store, watch) = WatchedStore::wrap(Arc::new(store));
        let target = Target {
            store,
            watch,
            codec: Arc::new(codec),
            dimension: DimensionId(0),
            name: "minecraft:overworld".to_owned(),
            dir: dir.to_owned(),
        };
        (pool, target)
    }

    /// Two regions of chunks; every third one players stayed near; (3, 1) holds a named mob.
    fn new(name: &str) -> World {
        let dir =
            std::env::temp_dir().join(format!("hybrid-trim-{name}-{}", std::process::id()));
        let _ = hybrid_platform::fs::remove_dir_all(&dir);
        let (pool, target) = World::open(&dir, WorldFormat::Anvil);
        let golden = crate::chunk_nbt::tests::golden();
        let codec = AnvilCodec {
            codec: crate::chunk_nbt::tests::codec(&golden),
            compression: Compression::Deflate,
        };
        let mut records = FxHashMap::default();
        let mut ops = Vec::new();
        for (i, pos) in positions().into_iter().enumerate() {
            let mut root = golden[1].2.clone();
            root.insert("xPos", pos.x);
            root.insert("zPos", pos.z);
            root.insert("InhabitedTime", if i % 3 == 0 { 100_000_i64 } else { 40 });
            for key in ["block_entities", "block_ticks", "fluid_ticks"] {
                root.insert(key, List::new());
            }
            let (meta, chunk) = codec.write_root(&root, 12).unwrap();
            ops.push(StoreOp::Put {
                key: RecordKey::chunk(DimensionId(0), pos),
                meta,
                bytes: Arc::clone(&chunk),
            });
            let mut entities = None;
            if pos == ChunkPos::new(3, 1) {
                let mut mob = Compound::new();
                mob.insert("id", "minecraft:cow");
                mob.insert("Health", 10.0_f32);
                mob.insert("CustomName", "Bessie");
                let mut nbt = Vec::new();
                hybrid_nbt::write::write_network_compound(&mob, &mut nbt).unwrap();
                let root = crate::chunk_nbt::write_entities(pos, &[Arc::from(nbt)]).unwrap();
                let (meta, bytes) = codec.write_root(&root, RecordMeta::STATUS_UNKNOWN).unwrap();
                ops.push(StoreOp::Put {
                    key: RecordKey::entities(DimensionId(0), pos),
                    meta,
                    bytes: Arc::clone(&bytes),
                });
                entities = Some(bytes);
            }
            records.insert(pos, (chunk, entities));
        }
        blocking::run(&*target.store, ops);
        blocking::commit(&*target.store).unwrap();
        World {
            dir,
            pool,
            target,
            records,
        }
    }

    fn chunk(&self, pos: ChunkPos) -> Option<Arc<[u8]>> {
        let mut got = blocking::get(
            &*self.target.store,
            &[RecordKey::chunk(DimensionId(0), pos)],
        );
        got.pop().unwrap().unwrap()
    }

    fn trash(&self) -> PathBuf {
        self.dir.join("trash")
    }

    /// Every chunk is in the world with its bytes or in the undo store.
    fn check_nothing_lost(&self) {
        let mut trashed: FxHashMap<ChunkPos, Arc<[u8]>> = FxHashMap::default();
        for run in RunDir::list(&self.trash(), "minecraft:overworld") {
            for file in run.batches().unwrap() {
                for e in trash::read_batch(&file).unwrap() {
                    if e.stream == Stream::Chunk {
                        trashed.insert(e.pos, e.bytes);
                    }
                }
            }
        }
        for (pos, (bytes, _)) in &self.records {
            match self.chunk(*pos) {
                Some(now) => assert_eq!(&now, bytes, "{pos:?} changed"),
                None => assert_eq!(trashed.get(pos), Some(bytes), "{pos:?} lost"),
            }
        }
    }

    /// What a scan says about every stored chunk.
    fn scan(&self) -> Vec<Scanned> {
        region_files(&self.target.dir, "region")
            .into_iter()
            .flat_map(|region| scan_region(&self.target, RULES, region).unwrap())
            .collect()
    }

    /// The chunks to remove by region (what the rules let go, but `protected`), with stamps.
    fn plan(&self, protected: &[ChunkPos]) -> Vec<RegionChunks> {
        let mut out: Vec<RegionChunks> = Vec::new();
        for chunk in self.scan() {
            if chunk.keep.is_some() || protected.contains(&chunk.pos) {
                continue;
            }
            let region = (chunk.pos.x >> 5, chunk.pos.z >> 5);
            match out.last_mut() {
                Some((r, chunks)) if *r == region => chunks.push((chunk.pos, chunk.stamp)),
                _ => out.push((region, vec![(chunk.pos, chunk.stamp)])),
            }
        }
        out
    }

    fn start(&self) -> RunDir {
        let run = RunDir::create(&self.trash(), "minecraft:overworld").unwrap();
        run.write_meta(&serde_json::json!({"format": "anvil"}))
            .unwrap();
        run
    }

    /// Removes the planned chunks from region index `from` on: removed and freed, or `None`
    /// with the index of the region where the owner was gone.
    fn trim(
        &self,
        plan: &[RegionChunks],
        run: &RunDir,
        from: usize,
        guard: &dyn Guard,
    ) -> Result<(u64, u64), usize> {
        let (mut removed, mut freed) = (0, 0);
        for (i, (region, chunks)) in plan.iter().enumerate().skip(from) {
            let Some((r, f)) =
                remove_region(&self.target, RULES, (*region, chunks), run, guard).unwrap()
            else {
                return Err(i);
            };
            removed += r;
            freed += f;
        }
        Ok((removed, freed))
    }

    /// Puts back every undo file of `run`: restored and present.
    fn undo(&self, run: &RunDir) -> (u64, u64) {
        let (mut restored, mut present) = (0, 0);
        for file in run.batches().unwrap() {
            match restore_file(&self.target, &file, &Offline).unwrap() {
                FileRestored::Done {
                    restored: r,
                    present: p,
                } => {
                    restored += r;
                    present += p;
                }
                other => panic!("{other:?}"),
            }
        }
        blocking::commit(&*self.target.store).unwrap();
        (restored, present)
    }
}

/// Bytes of the region, entities and POI files of a dimension.
fn stored_bytes(dir: &Path) -> u64 {
    ["region", "entities", "poi"]
        .iter()
        .map(|folder| {
            hybrid_platform::fs::read_dir(dir.join(folder)).map_or(0, |entries| {
                entries
                    .filter_map(Result::ok)
                    .filter_map(|e| e.metadata().ok())
                    .filter(hybrid_platform::fs::Metadata::is_file)
                    .map(|m| m.len())
                    .sum::<u64>()
            })
        })
        .sum()
}

impl Drop for World {
    fn drop(&mut self) {
        self.pool.shutdown();
        let _ = hybrid_platform::fs::remove_dir_all(&self.dir);
    }
}

fn positions() -> Vec<ChunkPos> {
    let mut out = Vec::new();
    for x in [0, 1, 2, 3, 33, 34, 35] {
        for z in 0..3 {
            out.push(ChunkPos::new(x, z));
        }
    }
    out
}

/// Every third chunk was inhabited, one holds a named mob, one is protected: the rest is
/// planned, removed, compacted away and put back by undo exactly as it was.
#[test]
fn trim_and_undo_round_trip() {
    let world = World::new("round-trip");
    let scanned = world.scan();
    assert_eq!(scanned.len(), positions().len());
    let kept = |why: Keep| scanned.iter().filter(|c| c.keep == Some(why)).count();
    assert_eq!(kept(Keep::Inhabited), 7);
    assert_eq!(kept(Keep::Entity), 1);
    assert!(scanned.iter().all(|c| c.stamp != 0 && c.bytes > 0));
    assert!(
        scanned
            .iter()
            .all(|c| c.inhabited_ticks == 40 || c.inhabited_ticks == 100_000)
    );
    let plan = world.plan(&[ChunkPos::new(34, 1)]);
    let mut planned: Vec<ChunkPos> = plan
        .iter()
        .flat_map(|(_, c)| c.iter().map(|&(pos, _)| pos))
        .collect();
    planned.sort_unstable();
    let mut expected: Vec<ChunkPos> = positions()
        .into_iter()
        .enumerate()
        .filter(|&(i, pos)| i % 3 != 0 && pos != ChunkPos::new(3, 1) && pos != ChunkPos::new(34, 1))
        .map(|(_, p)| p)
        .collect();
    expected.sort_unstable();
    assert_eq!(planned, expected);

    let before = stored_bytes(&world.dir);
    let run = world.start();
    let (removed, freed) = world.trim(&plan, &run, 0, &Offline).unwrap();
    assert_eq!(removed, expected.len() as u64);
    for pos in &expected {
        assert_eq!(world.chunk(*pos), None, "{pos:?}");
    }
    let after = stored_bytes(&world.dir);
    assert!(after < before, "{before} -> {after}");
    assert_eq!(freed, before - after);
    world.check_nothing_lost();

    // A chunk generated again meanwhile stays as it is.
    let regenerated = expected[0];
    blocking::put(
        &*world.target.store,
        vec![(
            RecordKey::chunk(DimensionId(0), regenerated),
            world.records[&expected[1]].0.clone(),
        )],
    );
    let (restored, present) = world.undo(&run);
    assert_eq!(restored, expected.len() as u64 - 1);
    assert_eq!(present, 1);
    for (pos, (bytes, _)) in &world.records {
        if *pos != regenerated {
            assert_eq!(world.chunk(*pos).as_ref(), Some(bytes), "{pos:?}");
        }
    }
}

/// Stops on the owner after half of a region's chunks were removed and before the rest, as a
/// crash there would: nothing is lost, a resumed run finishes, undo brings back everything.
struct CrashGuard {
    region: Mutex<usize>,
    crash_at: usize,
}

impl Guard for CrashGuard {
    fn on_owner(&self, candidates: Vec<ChunkPos>, change: Change) -> Option<Vec<ChunkPos>> {
        let mut region = self.region.lock().unwrap();
        *region += 1;
        if *region < self.crash_at {
            return Some(change(candidates));
        }
        let half = candidates[..candidates.len() / 2].to_vec();
        let _ = change(half);
        None
    }
}

#[test]
fn killed_during_a_trim() {
    let world = World::new("crash");
    let plan = world.plan(&[]);
    assert_eq!(plan.len(), 2);
    for crash_at in [1, 2] {
        let run = world.start();
        let guard = CrashGuard {
            region: Mutex::new(0),
            crash_at,
        };
        let stopped = world.trim(&plan, &run, 0, &guard).unwrap_err();
        assert_eq!(stopped, crash_at - 1);
        world.check_nothing_lost();
        // A resumed trim redoes the region it was in, with the stamps of its scan: the
        // chunks removed before the crash are gone (their stamp differs), the rest goes.
        world.trim(&plan, &run, stopped, &Offline).unwrap();
        world.check_nothing_lost();
        for runs in RunDir::list(&world.trash(), "minecraft:overworld")
            .iter()
            .rev()
        {
            world.undo(runs);
        }
        for (pos, (bytes, _)) in &world.records {
            assert_eq!(world.chunk(*pos).as_ref(), Some(bytes), "{pos:?}");
        }
        for run in RunDir::list(&world.trash(), "minecraft:overworld") {
            run.remove().unwrap();
        }
    }
}

/// The world saves a chunk while the trim works on its region: that chunk stays with the
/// new bytes.
struct SavingGuard {
    store: Arc<dyn ChunkStore>,
    saved: Arc<[u8]>,
}

impl Guard for SavingGuard {
    fn on_owner(&self, candidates: Vec<ChunkPos>, change: Change) -> Option<Vec<ChunkPos>> {
        let first = candidates[0];
        blocking::put(
            &*self.store,
            vec![(
                RecordKey::chunk(DimensionId(0), first),
                Arc::clone(&self.saved),
            )],
        );
        Some(change(candidates))
    }
}

#[test]
fn chunks_saved_meanwhile_stay() {
    let world = World::new("saved");
    let plan = world.plan(&[]);
    let run = world.start();
    let saved = world.records[&ChunkPos::new(0, 0)].0.clone();
    let guard = SavingGuard {
        store: Arc::clone(&world.target.store),
        saved: Arc::clone(&saved),
    };
    let (removed, _) = world.trim(&plan, &run, 0, &guard).unwrap();
    let firsts: Vec<ChunkPos> = plan.iter().map(|(_, c)| c[0].0).collect();
    let planned: usize = plan.iter().map(|(_, c)| c.len()).sum();
    assert_eq!(removed, (planned - firsts.len()) as u64);
    for pos in firsts {
        assert_eq!(world.chunk(pos), Some(Arc::clone(&saved)), "{pos:?}");
    }
}

/// The owner says a chunk is loaded (or has a player near): it stays.
struct LoadedGuard(ChunkPos);

impl Guard for LoadedGuard {
    fn on_owner(&self, candidates: Vec<ChunkPos>, change: Change) -> Option<Vec<ChunkPos>> {
        Some(change(
            candidates.into_iter().filter(|&p| p != self.0).collect(),
        ))
    }
}

/// A chunk loaded or changed after the scan is never removed: one the world saved again since
/// the scan (other bytes, still barely visited) keeps its new records, one the owner reports
/// as loaded stays as it is; the others go. Without a stamp (a plan from before stamps) the
/// changed chunk is judged again and goes.
#[test]
fn chunks_loaded_or_changed_after_the_scan_stay() {
    let world = World::new("after-scan");
    let plan = world.plan(&[]);
    let (_, chunks) = &plan[0];
    let changed = chunks[0].0;
    let loaded = chunks[1].0;
    // Saved again: players passed by once more, still barely.
    let golden = crate::chunk_nbt::tests::golden();
    let codec = AnvilCodec {
        codec: crate::chunk_nbt::tests::codec(&golden),
        compression: Compression::Deflate,
    };
    let mut root = golden[1].2.clone();
    root.insert("xPos", changed.x);
    root.insert("zPos", changed.z);
    root.insert("InhabitedTime", 41_i64);
    for key in ["block_entities", "block_ticks", "fluid_ticks"] {
        root.insert(key, List::new());
    }
    let (meta, resaved) = codec.write_root(&root, 12).unwrap();
    blocking::run(
        &*world.target.store,
        vec![StoreOp::Put {
            key: RecordKey::chunk(DimensionId(0), changed),
            meta,
            bytes: Arc::clone(&resaved),
        }],
    );
    blocking::commit(&*world.target.store).unwrap();
    let run = world.start();
    let (removed, _) = world
        .trim(&plan[..1], &run, 0, &LoadedGuard(loaded))
        .unwrap();
    assert_eq!(removed, chunks.len() as u64 - 2);
    assert_eq!(world.chunk(changed), Some(Arc::clone(&resaved)));
    assert_eq!(world.chunk(loaded), Some(world.records[&loaded].0.clone()));
    for &(pos, _) in &chunks[2..] {
        assert_eq!(world.chunk(pos), None, "{pos:?}");
    }

    let unstamped: Vec<(ChunkPos, u64)> = vec![(changed, 0)];
    let run = world.start();
    let (removed, _) = world
        .trim(&[(plan[0].0, unstamped)], &run, 0, &Offline)
        .unwrap();
    assert_eq!(removed, 1);
    assert_eq!(world.chunk(changed), None);
}

/// Compaction keeps every record of a file and its format readable; the own format too.
#[test]
fn compaction_keeps_the_records() {
    let dir = std::env::temp_dir().join(format!("hybrid-trim-compact-{}", std::process::id()));
    let _ = hybrid_platform::fs::remove_dir_all(&dir);
    for format in [WorldFormat::Anvil, WorldFormat::Hybrid] {
        let (pool, target) = World::open(&dir.join(format.name()), format);
        let records: Vec<(RecordKey, Arc<[u8]>)> = (0..64_u8)
            .map(|i| {
                let mut bytes = vec![i; 5000 + usize::from(i) * 37];
                bytes[0] = Compression::None.id();
                let pos = ChunkPos::new(i32::from(i % 32), i32::from(i / 32));
                (RecordKey::chunk(DimensionId(0), pos), Arc::from(bytes))
            })
            .collect();
        blocking::put(&*target.store, records.clone());
        let deleted: Vec<StoreOp> = records
            .iter()
            .step_by(2)
            .map(|(k, _)| StoreOp::Delete(*k))
            .collect();
        blocking::run(&*target.store, deleted);
        blocking::commit(&*target.store).unwrap();
        let (before, after) = target
            .store
            .compact(Stream::Chunk, (0, 0))
            .unwrap()
            .unwrap();
        assert!(after < before, "{format:?}: {before} -> {after}");
        let keys: Vec<RecordKey> = records.iter().map(|(k, _)| *k).collect();
        for (i, (got, (_, bytes))) in blocking::get(&*target.store, &keys)
            .into_iter()
            .zip(&records)
            .enumerate()
        {
            let got = got.unwrap();
            if i % 2 == 0 {
                assert_eq!(got, None);
            } else {
                assert_eq!(got.as_ref(), Some(bytes), "{format:?} {i}");
            }
        }
        // Writes go on into the new file; a store opened later sees them.
        blocking::put(&*target.store, vec![records[0].clone()]);
        blocking::commit(&*target.store).unwrap();
        pool.shutdown();
        let (pool, target) = World::open(&dir.join(format.name()), format);
        let got = blocking::get(&*target.store, &[records[0].0, records[1].0]);
        assert_eq!(got[0].as_ref().unwrap().as_ref(), Some(&records[0].1));
        assert_eq!(got[1].as_ref().unwrap().as_ref(), Some(&records[1].1));
        // A file that holds nothing goes.
        let all: Vec<StoreOp> = records.iter().map(|(k, _)| StoreOp::Delete(*k)).collect();
        blocking::run(&*target.store, all);
        let (_, after) = target
            .store
            .compact(Stream::Chunk, (0, 0))
            .unwrap()
            .unwrap();
        assert_eq!(after, 0);
        assert!(
            !dir.join(format.name())
                .join("region")
                .join(format!("r.0.0.{}", format.extension()))
                .exists()
        );
        pool.shutdown();
    }
    let _ = hybrid_platform::fs::remove_dir_all(&dir);
}
