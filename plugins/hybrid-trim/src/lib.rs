//! The trim plugin: removes chunks players only passed by to save disk space (`/trim`), with
//! an undo store. They are generated again, the same, when someone comes back.
//!
//! `start` scans a world on a thread of its own and shows what it would remove, what it keeps
//! and why; nothing changes before `confirm`. A confirmed trim runs on its own thread region by
//! region, waits while the ticks are slow, and asks the server to remove the chunks
//! ([`store`]): the server writes them into the undo store (`trim/` in the server folder) first
//! and removes them on the world's owner only where they are not loaded, no player is near and
//! their records are still the ones the scan saw. `undo` puts the chunks back, `purge` and
//! `keep-days` delete the undo store. The first trim of a world waits for a named backup when
//! backups are set up. A trim survives restarts in its `run.json` and goes on with the next
//! start; one runs per world.

mod commands;
mod jobs;
mod plan;
mod settings;
mod store;
mod text;
mod work;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use hybrid_plugin::Owner;
use hybrid_plugin::prelude::*;
use hybrid_plugin::scheduler;
use hybrid_plugin::{Concurrent, ConcurrentPlugin};

use crate::jobs::Shared;

/// Server ticks between two progress reports (log and starter).
const REPORT_TICKS: u64 = 600;

/// Server ticks between two deletions of expired undo stores (a day).
const EXPIRE_TICKS: u64 = 20 * 60 * 60 * 24;

struct TrimPlugin {
    shared: Arc<Shared>,
}

impl ConcurrentPlugin for TrimPlugin {
    fn load(load: &mut Load<Self, Concurrent>) -> Result<Self> {
        let config = load.config(include_str!("../config.toml"))?;
        let settings = settings::resolve(config);
        let shared = Arc::new(Shared::new(Arc::new(store::Server), settings));
        load.command(commands::tree())?;
        Ok(TrimPlugin { shared })
    }

    fn enable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        store::Server::check();
        jobs::expire(&self.shared);
        jobs::resume(&self.shared);
        let shared = Arc::clone(&self.shared);
        scheduler::every(Owner::Background, REPORT_TICKS, REPORT_TICKS, move |_| {
            jobs::report(&shared);
            Ok(())
        })?;
        let shared = Arc::clone(&self.shared);
        scheduler::every(Owner::Background, EXPIRE_TICKS, EXPIRE_TICKS, move |_| {
            jobs::expire(&shared);
            Ok(())
        })?;
        Ok(())
    }

    fn disable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        jobs::stop(&self.shared);
        Ok(())
    }
}

hybrid_plugin::export_plugin!(concurrent TrimPlugin);
