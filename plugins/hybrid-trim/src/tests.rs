//! The plan, the trim's progress, resuming and undo against an in-memory [`Store`] that
//! follows the server's rule: a chunk is removed only while it is not loaded and its records
//! are the ones the scan saw.

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use hybrid_plugin::abi::WorldHandle;
use hybrid_plugin::{Error, ErrorCode, Result};

use crate::jobs::{self, lock};
use crate::plan::{Keep, Plan, Pos, RunState, Settings, region_of, state};
use crate::store::{Area, Chunk, Facts, Folder, Removed, Restored, Store, StoredRun};
use crate::work::{self, Control, Pace};

const WORLD: WorldHandle = WorldHandle::NONE;

const SETTINGS: Settings = Settings {
    max_inhabited_ticks: 200,
    protect_radius: 1,
    spawn_radius: 0,
};

#[derive(Clone, Copy, Debug)]
struct Stored {
    stamp: u64,
    keep: Option<Keep>,
}

/// A trim's `run.json` and undo files.
type Run = (Vec<u8>, Vec<Vec<(Pos, Stored)>>);

#[derive(Default)]
struct World {
    chunks: BTreeMap<Pos, Stored>,
    loaded: HashSet<Pos>,
    places: Vec<Area>,
    runs: BTreeMap<String, Run>,
    /// `remove` answers `gone` from this call on.
    gone_from: Option<usize>,
    removes: usize,
    /// The last `keep_awake`.
    awake: Option<bool>,
}

#[derive(Default)]
struct Fake(Mutex<World>);

impl Fake {
    fn with(chunks: impl IntoIterator<Item = (Pos, Option<Keep>)>) -> Fake {
        let fake = Fake::default();
        for (pos, keep) in chunks {
            fake.put(pos, keep);
        }
        fake
    }

    /// Stores (or saves again) a chunk: its records change.
    fn put(&self, pos: Pos, keep: Option<Keep>) {
        let mut w = lock(&self.0);
        let stamp = w.chunks.get(&pos).map_or(1, |c| c.stamp + 1);
        w.chunks.insert(pos, Stored { stamp, keep });
    }

    fn has(&self, pos: Pos) -> bool {
        lock(&self.0).chunks.contains_key(&pos)
    }
}

fn missing() -> Error {
    Error::new(ErrorCode::NotFound, "no such trim")
}

impl Store for Fake {
    fn facts(&self, _: WorldHandle) -> Result<Facts> {
        Ok(Facts {
            format: 0,
            free_bytes: None,
            backups: false,
        })
    }

    fn generator(&self, _: WorldHandle) -> Result<String> {
        Ok(String::new())
    }

    fn dimension(&self, _: WorldHandle) -> Result<String> {
        Ok("minecraft:overworld".to_owned())
    }

    fn regions(&self, _: WorldHandle, folder: Folder) -> Result<Vec<Pos>> {
        if folder == Folder::Poi {
            return Ok(Vec::new());
        }
        let w = lock(&self.0);
        let mut regions: Vec<Pos> = w.chunks.keys().map(|&p| region_of(p)).collect();
        regions.sort_unstable();
        regions.dedup();
        Ok(regions)
    }

    fn scan_region(&self, _: WorldHandle, region: Pos, _: i64) -> Result<Vec<Chunk>> {
        let w = lock(&self.0);
        Ok(w.chunks
            .iter()
            .filter(|(p, _)| region_of(**p) == region)
            .map(|(&pos, c)| Chunk {
                pos,
                keep: c.keep,
                bytes: 4096,
                stamp: c.stamp,
            })
            .collect())
    }

    fn places(&self, _: WorldHandle, _: i32, _: i32) -> Result<Vec<Area>> {
        Ok(lock(&self.0).places.clone())
    }

    fn poi_places(&self, _: WorldHandle, _: Pos, _: i32) -> Result<Vec<Area>> {
        Ok(Vec::new())
    }

    fn run_create(&self, _: WorldHandle) -> Result<String> {
        let mut w = lock(&self.0);
        let id = format!("run-{}", w.runs.len());
        w.runs.insert(id.clone(), (b"{}".to_vec(), Vec::new()));
        Ok(id)
    }

    fn runs(&self, _: WorldHandle) -> Result<Vec<StoredRun>> {
        Ok(lock(&self.0)
            .runs
            .keys()
            .map(|id| StoredRun {
                id: id.clone(),
                created: 0,
                bytes: 0,
            })
            .collect())
    }

    fn run_read(&self, _: WorldHandle, run: &str) -> Result<Vec<u8>> {
        lock(&self.0)
            .runs
            .get(run)
            .map(|r| r.0.clone())
            .ok_or_else(missing)
    }

    fn run_write(&self, _: WorldHandle, run: &str, json: &[u8]) -> Result<()> {
        let mut w = lock(&self.0);
        let r = w.runs.get_mut(run).ok_or_else(missing)?;
        r.0 = json.to_vec();
        Ok(())
    }

    fn run_remove(&self, _: WorldHandle, run: &str) -> Result<()> {
        lock(&self.0)
            .runs
            .remove(run)
            .map(|_| ())
            .ok_or_else(missing)
    }

    fn remove(
        &self,
        _: WorldHandle,
        run: &str,
        region: Pos,
        chunks: &[(Pos, u64)],
        _: i64,
    ) -> Result<Removed> {
        let mut w = lock(&self.0);
        w.removes += 1;
        if w.gone_from.is_some_and(|from| w.removes > from) {
            return Ok(Removed {
                gone: true,
                ..Removed::default()
            });
        }
        let mut batch = Vec::new();
        for &(pos, stamp) in chunks {
            assert_eq!(region_of(pos), region, "chunk outside its region");
            let Some(&c) = w.chunks.get(&pos) else {
                continue;
            };
            // The server's rule: unchanged since the scan, not loaded, the rules let it go.
            if (stamp != 0 && stamp != c.stamp) || w.loaded.contains(&pos) || c.keep.is_some() {
                continue;
            }
            w.chunks.remove(&pos);
            batch.push((pos, c));
        }
        let removed = batch.len() as u64;
        if !batch.is_empty() {
            w.runs.get_mut(run).ok_or_else(missing)?.1.push(batch);
        }
        Ok(Removed {
            removed,
            freed: removed * 4096,
            gone: false,
        })
    }

    fn undo_files(&self, _: WorldHandle, run: &str) -> Result<u32> {
        let w = lock(&self.0);
        let files = w.runs.get(run).ok_or_else(missing)?.1.len();
        Ok(u32::try_from(files).unwrap_or(u32::MAX))
    }

    fn restore(&self, _: WorldHandle, run: &str, index: u32) -> Result<Restored> {
        let mut w = lock(&self.0);
        let batch = w.runs.get(run).ok_or_else(missing)?.1[index as usize].clone();
        let mut done = Restored::default();
        for (pos, c) in batch {
            if w.chunks.contains_key(&pos) || w.loaded.contains(&pos) {
                done.present += 1;
            } else {
                w.chunks.insert(pos, c);
                done.restored += 1;
            }
        }
        Ok(done)
    }

    fn backup(&self, _: &str) -> Result<()> {
        Err(ErrorCode::Unsupported.into())
    }

    fn busy(&self) -> bool {
        false
    }

    fn keep_awake(&self, awake: bool) {
        lock(&self.0).awake = Some(awake);
    }
}

struct Always;

impl Pace for Always {
    fn proceed(&self, control: &Control) -> bool {
        !control.stopped()
    }
}

fn scan(store: &Fake) -> Plan {
    let control = Control::default();
    let protected = work::protections(store, WORLD, &SETTINGS, &control, &Always)
        .expect("protections")
        .expect("not stopped");
    work::scan(
        store,
        (WORLD, "minecraft:overworld"),
        &SETTINGS,
        &protected,
        &control,
        &Always,
    )
    .expect("scan")
    .expect("not stopped")
}

/// A new trim of `plan` in the undo store.
fn start(store: &Fake, plan: Plan) -> String {
    let run = store.run_create(WORLD).expect("create");
    let s = RunState {
        plan,
        settings: SETTINGS,
        format: "anvil".to_owned(),
        state: state::RUNNING.to_owned(),
        next: 0,
        removed: 0,
        freed: 0,
    };
    work::save(store, WORLD, &run, &s).expect("save");
    run
}

fn trim(store: &Fake, run: &str, control: &Control, cancelled: bool) -> RunState {
    let protected = work::protections(store, WORLD, &SETTINGS, control, &Always)
        .expect("protections")
        .unwrap_or_default();
    work::trim(
        store,
        (WORLD, run),
        &protected,
        (control, &AtomicBool::new(cancelled)),
        &Always,
    )
    .expect("trim")
}

/// Chunks in two regions: (0..4, 0) and (40..44, 0).
fn two_regions() -> Fake {
    Fake::with((0..4).chain(40..44).map(|x| ((x, 0), None)))
}

#[test]
fn plans_round_trip_and_old_plans_load() {
    let store = two_regions();
    let plan = scan(&store);
    let s = RunState {
        plan: plan.clone(),
        settings: SETTINGS,
        format: "anvil".to_owned(),
        state: state::PAUSED.to_owned(),
        next: 1,
        removed: 3,
        freed: 99,
    };
    assert_eq!(RunState::from_json(&s.to_json()), Ok(s));
    // A plan of the server's own trims before: chunks without a fingerprint.
    let old = br#"{"dimension":"minecraft:overworld","scanned":5,"kept":{"spawn":2},
        "regions":[{"x":0,"z":0,"bytes":10,"chunks":[[1,2],[3,4]]}],"format":"anvil",
        "state":"running","next":0,"removed":0,"freed":0,"max_inhabited_ticks":200,
        "protect_radius":4,"spawn_radius":16}"#;
    let old = RunState::from_json(old).expect("old plan");
    assert_eq!(old.plan.regions[0].chunks, vec![((1, 2), 0), ((3, 4), 0)]);
    assert_eq!(old.plan.kept, vec![(Keep::Spawn, 2)]);
    assert_eq!(old.settings.protect_radius, 4);
}

#[test]
fn scans_name_protections_before_rules() {
    let store = Fake::with([
        ((0, 0), Some(Keep::Inhabited)),
        ((1, 0), None),
        ((5, 0), Some(Keep::BlockEntity)),
        ((9, 0), None),
    ]);
    lock(&store.0).places.push(Area {
        center: (0, 0),
        radius: 1,
        keep: Keep::Spawn,
    });
    let plan = scan(&store);
    assert_eq!(plan.scanned, 4);
    assert_eq!(plan.kept, vec![(Keep::BlockEntity, 1), (Keep::Spawn, 2)]);
    let chunks: Vec<Pos> = plan.regions[0].chunks.iter().map(|c| c.0).collect();
    assert_eq!(chunks, vec![(9, 0)]);
    // Nothing changed.
    assert_eq!(lock(&store.0).chunks.len(), 4);
}

#[test]
fn trim_and_undo_round_trip() {
    let store = two_regions();
    let run = start(&store, scan(&store));
    let s = trim(&store, &run, &Control::default(), false);
    assert_eq!((s.state.as_str(), s.removed, s.next), (state::DONE, 8, 2));
    assert!(lock(&store.0).chunks.is_empty());
    let done = work::undo(&store, (WORLD, &run), &Control::default(), &Always).expect("undo");
    assert_eq!((done.restored, done.present, done.stopped), (8, 0, false));
    assert_eq!(
        work::load(&store, WORLD, &run).expect("load").state,
        state::UNDONE
    );
    assert_eq!(lock(&store.0).chunks.len(), 8);
}

#[test]
fn chunks_loaded_or_changed_after_the_scan_stay() {
    let store = two_regions();
    let plan = scan(&store);
    // After the scan: one chunk saved again, one loaded, one now near a player's place.
    store.put((1, 0), None);
    lock(&store.0).loaded.insert((2, 0));
    lock(&store.0).places.push(Area {
        center: (41, 0),
        radius: 0,
        keep: Keep::Player,
    });
    let run = start(&store, plan);
    let s = trim(&store, &run, &Control::default(), false);
    assert_eq!(s.state, state::DONE);
    assert_eq!(s.removed, 5);
    for pos in [(1, 0), (2, 0), (41, 0)] {
        assert!(store.has(pos), "{pos:?} was removed");
    }
    // The plan keeps each chunk's fingerprint in run.json for a restart.
    let saved = work::load(&store, WORLD, &run).expect("load");
    assert!(
        saved
            .plan
            .regions
            .iter()
            .flat_map(|r| &r.chunks)
            .all(|c| c.1 != 0)
    );
}

#[test]
fn an_interrupted_trim_goes_on_where_it_stopped() {
    let store = two_regions();
    let run = start(&store, scan(&store));
    // The server stops during the second region: nothing of it is removed.
    lock(&store.0).gone_from = Some(1);
    let s = trim(&store, &run, &Control::default(), false);
    assert_eq!(
        (s.state.as_str(), s.next, s.removed),
        (state::RUNNING, 1, 4)
    );
    assert_eq!(lock(&store.0).chunks.len(), 4);
    // The next start goes on with the second region.
    lock(&store.0).gone_from = None;
    let s = trim(&store, &run, &Control::default(), false);
    assert_eq!((s.state.as_str(), s.next, s.removed), (state::DONE, 2, 8));
    assert!(lock(&store.0).chunks.is_empty());
}

#[test]
fn stopped_trims_are_paused_or_cancelled() {
    let store = two_regions();
    let run = start(&store, scan(&store));
    let control = Control::default();
    control.stop.store(true, Ordering::Relaxed);
    control.paused.store(true, Ordering::Relaxed);
    let s = trim(&store, &run, &control, false);
    assert_eq!((s.state.as_str(), s.removed), (state::PAUSED, 0));
    let s = trim(&store, &run, &control, true);
    assert_eq!(s.state, state::CANCELLED);
    assert!(s.finished());
    assert_eq!(lock(&store.0).chunks.len(), 8);
}

#[test]
fn only_finished_old_trims_expire() {
    let store = two_regions();
    let run = start(&store, scan(&store));
    let stored = |created| StoredRun {
        id: run.clone(),
        created,
        bytes: 0,
    };
    assert!(!jobs::expired(&store, WORLD, &stored(10), 100), "running");
    trim(&store, &run, &Control::default(), false);
    assert!(jobs::expired(&store, WORLD, &stored(10), 100));
    assert!(!jobs::expired(&store, WORLD, &stored(200), 100), "too new");
}

#[test]
fn settings_come_from_the_configuration() {
    let shared = Arc::new(jobs::Shared::new(
        Arc::new(two_regions()),
        crate::settings::TrimConfig::default(),
    ));
    assert_eq!(shared.settings(None).max_inhabited_ticks, 200);
    assert_eq!(shared.settings(Some(3)).max_inhabited_ticks, 60);
    assert!(shared.list().is_empty());
    assert_eq!(shared.cancel(None), 0);
}

#[test]
fn running_jobs_hold_the_server_awake() {
    check_sleep(jobs::Kind::Trim, false);
    check_sleep(jobs::Kind::Undo, true);
}

fn check_sleep(kind: jobs::Kind, awake_when_paused: bool) {
    let store = Arc::new(two_regions());
    let shared = Arc::new(jobs::Shared::new(
        Arc::clone(&store) as Arc<dyn Store>,
        crate::settings::TrimConfig::default(),
    ));
    let awake = || lock(&store.0).awake;
    let job = jobs::new_job(
        &shared,
        (WORLD, "minecraft:overworld"),
        kind,
        0,
        jobs::Source::Log,
    )
    .expect("a new job");
    let (done, wait) = std::sync::mpsc::channel::<()>();
    assert!(jobs::spawn(&shared, &job, move |_, _| {
        let _ = wait.recv();
    }));
    assert_eq!(awake(), Some(true), "a running job holds the server awake");
    shared.set_paused(None, true);
    assert_eq!(awake(), Some(awake_when_paused), "paused {kind:?}");
    shared.set_paused(None, false);
    assert_eq!(awake(), Some(true));
    done.send(()).unwrap();
    jobs::stop(&shared);
    assert!(shared.list().is_empty());
    assert_eq!(awake(), Some(false), "an ended job lets it sleep");
}
