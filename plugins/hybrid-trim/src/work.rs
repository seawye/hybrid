//! The work of a scan, trim or undo on a job's thread, region by region through the server's
//! [`Store`]: the protected chunks, the plan, the removal with the progress saved after each
//! region, putting the chunks back. Nothing here touches a file of the world.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use hybrid_plugin::abi::WorldHandle;
use hybrid_plugin::{Error, Result};

use crate::plan::{Keep, Plan, Protected, RegionPlan, RunState, Settings, region_of, state};
use crate::store::{Folder, Store};

/// How a job goes on: stopped and paused from outside, progress for status lines.
#[derive(Debug, Default)]
pub(crate) struct Control {
    /// Ends the job after the region in progress.
    pub(crate) stop: AtomicBool,
    /// Holds it after the region in progress.
    pub(crate) paused: AtomicBool,
    /// Regions (undo files) done.
    pub(crate) regions_done: AtomicU64,
    /// Regions (undo files) in total.
    pub(crate) regions_total: AtomicU64,
    /// Chunks looked at.
    pub(crate) chunks_seen: AtomicU64,
    /// Chunks removed (put back by an undo).
    pub(crate) removed: AtomicU64,
    /// Bytes the region files shrank by.
    pub(crate) freed: AtomicU64,
}

impl Control {
    /// Whether it should end.
    pub(crate) fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// When a job may go on with its next region.
pub(crate) trait Pace {
    /// Blocks while the job is paused (or the server busy); `false`: end now.
    fn proceed(&self, control: &Control) -> bool;
}

/// The chunks that stay whatever they hold; `None` if it was stopped.
///
/// # Errors
/// When the server cannot read the world.
pub(crate) fn protections(
    store: &dyn Store,
    world: WorldHandle,
    settings: &Settings,
    control: &Control,
    pace: &dyn Pace,
) -> Result<Option<Protected>> {
    let mut protected = Protected::default();
    for area in store.places(world, settings.protect_radius, settings.spawn_radius)? {
        protected.add(area.center, area.radius, area.keep);
    }
    for region in store.regions(world, Folder::Poi)? {
        if !pace.proceed(control) {
            return Ok(None);
        }
        for area in store.poi_places(world, region, settings.protect_radius)? {
            protected.add(area.center, area.radius, area.keep);
        }
    }
    Ok(Some(protected))
}

/// Finds the chunks to trim without changing anything; `None` when it was stopped.
///
/// # Errors
/// When the server cannot read the world.
pub(crate) fn scan(
    store: &dyn Store,
    (world, dimension): (WorldHandle, &str),
    settings: &Settings,
    protected: &Protected,
    control: &Control,
    pace: &dyn Pace,
) -> Result<Option<Plan>> {
    let regions = store.regions(world, Folder::Region)?;
    control
        .regions_total
        .store(regions.len() as u64, Ordering::Relaxed);
    control.regions_done.store(0, Ordering::Relaxed);
    let mut kept: std::collections::HashMap<Keep, u64> = std::collections::HashMap::new();
    let mut plan = Plan {
        dimension: dimension.to_owned(),
        ..Plan::default()
    };
    for region in regions {
        if !pace.proceed(control) {
            return Ok(None);
        }
        let mut found = RegionPlan {
            region,
            chunks: Vec::new(),
            bytes: 0,
        };
        for chunk in store.scan_region(world, region, settings.max_inhabited_ticks)? {
            plan.scanned += 1;
            control.chunks_seen.fetch_add(1, Ordering::Relaxed);
            // Protections first: they name why a chunk stays even when the rules keep it too.
            if let Some(why) = protected.get(chunk.pos).or(chunk.keep) {
                *kept.entry(why).or_default() += 1;
            } else {
                found.chunks.push((chunk.pos, chunk.stamp));
                found.bytes += chunk.bytes;
            }
        }
        if !found.chunks.is_empty() {
            plan.regions.push(found);
        }
        control.regions_done.fetch_add(1, Ordering::Relaxed);
    }
    plan.kept = Keep::ALL
        .into_iter()
        .filter_map(|k| kept.get(&k).map(|&n| (k, n)))
        .collect();
    Ok(Some(plan))
}

/// Writes a trim's state into its `run.json`.
///
/// # Errors
/// When the server cannot write it.
pub(crate) fn save(store: &dyn Store, world: WorldHandle, run: &str, s: &RunState) -> Result<()> {
    store.run_write(world, run, &s.to_json())
}

/// A trim's state from its `run.json`.
///
/// # Errors
/// When it cannot be read or is no trim's.
pub(crate) fn load(store: &dyn Store, world: WorldHandle, run: &str) -> Result<RunState> {
    RunState::from_json(&store.run_read(world, run)?).map_err(Error::msg)
}

/// Runs a confirmed trim to its end (or until it is stopped), saving its progress after each
/// region; the run's state at the end. Chunks the fresh `protected` keeps are left out; the
/// server removes only chunks whose records still match the scan.
///
/// # Errors
/// When the server cannot read the world or write the undo store; nothing of the region in
/// progress was removed then.
pub(crate) fn trim(
    store: &dyn Store,
    (world, run): (WorldHandle, &str),
    protected: &Protected,
    (control, cancelled): (&Control, &AtomicBool),
    pace: &dyn Pace,
) -> Result<RunState> {
    let mut s = load(store, world, run)?;
    control.removed.store(s.removed, Ordering::Relaxed);
    control.freed.store(s.freed, Ordering::Relaxed);
    control
        .regions_total
        .store(s.plan.regions.len() as u64, Ordering::Relaxed);
    control
        .regions_done
        .store(s.next.min(s.plan.regions.len()) as u64, Ordering::Relaxed);
    let mut stopped = false;
    let regions = s.plan.regions.clone();
    for (index, region) in regions.iter().enumerate().skip(s.next) {
        if !pace.proceed(control) {
            stopped = true;
            break;
        }
        let chunks: Vec<_> = region
            .chunks
            .iter()
            .copied()
            .filter(|&(pos, _)| region_of(pos) == region.region && protected.get(pos).is_none())
            .collect();
        let done = if chunks.is_empty() {
            crate::store::Removed::default()
        } else {
            store.remove(
                world,
                run,
                region.region,
                &chunks,
                s.settings.max_inhabited_ticks,
            )?
        };
        if done.gone {
            stopped = true;
            break;
        }
        s.next = index + 1;
        s.removed += done.removed;
        s.freed += done.freed;
        control.removed.fetch_add(done.removed, Ordering::Relaxed);
        control.freed.fetch_add(done.freed, Ordering::Relaxed);
        control.regions_done.fetch_add(1, Ordering::Relaxed);
        if let Err(e) = save(store, world, run, &s) {
            hybrid_plugin::warn!("Trim: cannot save the progress of trim {run}: {e}");
        }
    }
    s.state = String::from(if !stopped {
        state::DONE
    } else if cancelled.load(Ordering::Relaxed) {
        state::CANCELLED
    } else if control.paused.load(Ordering::Relaxed) {
        state::PAUSED
    } else {
        // The server stops (or the world unloaded): it goes on with the next start.
        state::RUNNING
    });
    save(store, world, run, &s)?;
    Ok(s)
}

/// What [`undo`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Undone {
    /// Chunks put back.
    pub(crate) restored: u64,
    /// Chunks left as they are: generated again, loaded or near players.
    pub(crate) present: u64,
    /// Undo files that are damaged and were skipped.
    pub(crate) damaged: u64,
    /// Whether it ended early.
    pub(crate) stopped: bool,
}

/// Puts the chunks of trim `run` back where the world holds none now; marks it undone when
/// every file was handled.
///
/// # Errors
/// When the run cannot be read, the world's format changed or the server fails.
pub(crate) fn undo(
    store: &dyn Store,
    (world, run): (WorldHandle, &str),
    control: &Control,
    pace: &dyn Pace,
) -> Result<Undone> {
    let mut s = load(store, world, run)?;
    let files = store.undo_files(world, run)?;
    control
        .regions_total
        .store(u64::from(files), Ordering::Relaxed);
    control.regions_done.store(0, Ordering::Relaxed);
    let mut total = Undone::default();
    for index in 0..files {
        if !pace.proceed(control) {
            total.stopped = true;
            break;
        }
        let done = store.restore(world, run, index)?;
        if done.gone {
            total.stopped = true;
            break;
        }
        if done.damaged {
            hybrid_plugin::error!(
                "Trim undo: undo file {index} of trim {run} is damaged; its chunks cannot be put back"
            );
            total.damaged += 1;
        }
        total.restored += done.restored;
        total.present += done.present;
        control.removed.fetch_add(done.restored, Ordering::Relaxed);
        control.regions_done.fetch_add(1, Ordering::Relaxed);
    }
    if !total.stopped {
        state::UNDONE.clone_into(&mut s.state);
        save(store, world, run, &s)?;
    }
    Ok(total)
}
