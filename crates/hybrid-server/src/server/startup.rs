//! The step from the start to the first tick: the chunks of the saved tickets
//! (`prepareLevels`) and what came in meanwhile.

use hybrid_data::names;
use hybrid_platform::fs::{self, File};
use hybrid_platform::time::Duration;
use std::io::Write;
use std::path::Path;

use super::{Server, StartError};
use crate::world::ServerWorld;

impl Server {
    /// What came in while the server started (console input, RCON commands) is taken before
    /// the first tick, so it runs in the first tick like Vanilla's console input (a `tick
    /// freeze` then stops the game from the second tick on).
    pub(super) fn take_startup_messages(&mut self) {
        while let Ok(msg) = self.receiver.try_recv() {
            self.dispatch(msg);
        }
    }
}

/// The Nether's and End's own spawn of a world that has none yet (Paper's
/// `setInitialSpawn` of each dimension: its level overrides are not initialised), then
/// [`prepare_levels`]. The searches of the dimensions run at once.
pub(super) fn prepare_dimensions(worlds: &mut [ServerWorld], global: &crate::global::Global) {
    std::thread::scope(|scope| {
        let mut searches = Vec::new();
        for world in worlds.iter_mut() {
            let id = world.id();
            // A world without its generator (#763) cannot search: it keeps the default spawn.
            if id == crate::world::WorldId(0)
                || world.level().own_spawn.get().is_some()
                || global.world.dimensions.folder(id).is_some()
                || world.level().chunks.generator_failed()
            {
                continue;
            }
            let dimension = global.world.dimensions.name_or_overworld(id).to_owned();
            let has_ceiling = global
                .world
                .dimensions
                .facts(id)
                .is_some_and(|f| f.has_ceiling);
            let keys = global.world.extra_data;
            searches.push(scope.spawn(move || {
                let _owned = crate::plugins::own_worlds(global, std::iter::once(&*world));
                let pos = world.search_dimension_spawn(has_ceiling, None, false);
                let spawn = crate::plugins::block_spawn::init_own_spawn(
                    &world.data,
                    keys,
                    dimension.clone(),
                    pos,
                );
                world
                    .level()
                    .own_spawn
                    .set(Some(hybrid_server_state::level::spawn_place(&spawn)));
                (dimension, pos)
            }));
        }
        // Logged by the server thread, in the order of the worlds.
        for search in searches {
            match search.join() {
                Ok((dimension, pos)) => {
                    log::info!("Spawn of {dimension}: {}, {}, {}", pos.x, pos.y, pos.z);
                }
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
    });
    let _owned = crate::plugins::own_worlds(global, worlds.iter());
    prepare_levels(worlds);
}

/// `MinecraftServer.prepareLevels`: the chunks of the saved tickets (forced chunks, portal
/// tickets) become full before the first tick, so forced chunks tick from the first tick on.
pub(super) fn prepare_levels(worlds: &mut [ServerWorld]) {
    let mut waiting: Vec<&mut ServerWorld> = worlds
        .iter_mut()
        .filter(|w| w.has_saved_tickets())
        .collect();
    if waiting.is_empty() {
        return;
    }
    let started = hybrid_platform::time::now();
    let mut next_report = started + Duration::from_secs(5);
    loop {
        let pending: usize = waiting.iter_mut().map(|w| w.prepare_step()).sum();
        if pending == 0 {
            break;
        }
        if hybrid_platform::time::now() >= next_report {
            log::info!("Loading the chunks of the saved chunk tickets: {pending} left");
            next_report += Duration::from_secs(5);
        }
        // An owner's wait (the callers own the worlds): it declines the calls of the generators
        // it waits for and lends what this thread holds. One per pause, so a long start reports
        // no slow wait.
        hybrid_handover::PollingWait::new(hybrid_handover::Wait::ChunkLoad).serve();
        hybrid_platform::thread::sleep(Duration::from_millis(5));
    }
    log::info!(
        "Finished processing saved chunk tickets in {} ms",
        started.elapsed().as_millis()
    );
}

/// Opens the tick log named by `HYBRID_TICK_LOG` (relative to the working directory), if set.
pub(super) fn open_tick_log() -> Option<std::io::BufWriter<hybrid_platform::fs::File>> {
    let path = hybrid_platform::env::var_os("HYBRID_TICK_LOG")?;
    match hybrid_platform::fs::File::create(&path) {
        Ok(file) => Some(std::io::BufWriter::new(file)),
        Err(e) => {
            log::warn!(
                "Cannot create the tick log {}: {e}",
                std::path::Path::new(&path).display()
            );
            None
        }
    }
}

/// `MinecraftServer.setInitialSpawn` of a new world: the generator's origin chunk (the noise
/// spawn search), then the first chunk with a respawn column in a spiral of 11 × 11 chunks
/// around it. `flat_height` is the flat generator's layer height (`getSpawnHeight`);
/// `plugin_generator` whether a plugin generates the overworld.
pub(super) fn initial_spawn(
    worlds: &mut [ServerWorld],
    global: &crate::global::Global,
    flat_height: Option<i32>,
    plugin_generator: bool,
) {
    let Some(world) = worlds.first_mut() else {
        return;
    };
    // Nobody else can lend the world yet: its generator threads' calls on it are declined.
    let _owned = crate::plugins::own_worlds(global, std::iter::once(&*world));
    let spawn = world.search_initial_spawn(flat_height, plugin_generator);
    log::info!(
        "Spawn of the new world: {}, {}, {}",
        spawn.x,
        spawn.y,
        spawn.z
    );
    global
        .world
        .level
        .set_spawn(hybrid_storage::level_dat::Spawn {
            dimension: names::dimension::OVERWORLD.to_owned(),
            pos: [spawn.x, spawn.y, spawn.z],
            yaw: 0.0,
            pitch: 0.0,
        });
    let at = hybrid_base::Vec3::new(
        f64::from(spawn.x) + 0.5,
        f64::from(spawn.y),
        f64::from(spawn.z) + 0.5,
    );
    global.systems.game.set_spawn(at);
    for world in worlds.iter_mut() {
        world.players.level.spawn = (at, 0.0);
    }
}

/// The locked `session.lock` of a world folder; the folder is free as soon as this is dropped.
pub(crate) struct WorldLock(pub(super) File);

impl Drop for WorldLock {
    fn drop(&mut self) {
        // Explicitly: a child process that is just starting still has a copy of the open file.
        if let Err(e) = fs::unlock(&self.0) {
            log::warn!("Cannot unlock a world folder: {e}");
        }
    }
}

/// Locks the world folder for this process (`session.lock`, like Vanilla): a second server on
/// the same folder fails to start instead of corrupting it. A folder with symbolic links is
/// refused first, as nothing may be written through them.
pub(crate) fn lock_world(level_dir: &Path) -> Result<WorldLock, StartError> {
    hybrid_storage::files::refuse_links(level_dir)
        .map_err(|e| StartError::Io(format!("world \"{}\": {e}", level_dir.display())))?;
    fs::create_dir_all(level_dir).map_err(|e| StartError::io(level_dir, &e))?;
    let path = level_dir.join("session.lock");
    let mut file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| StartError::io(&path, &e))?;
    match fs::try_lock(&file) {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => return Err(StartError::WorldInUse(path)),
        Err(fs::TryLockError::Error(e)) => return Err(StartError::io(&path, &e)),
    }
    // Vanilla writes a snowman into the lock file.
    file.set_len(0)
        .and_then(|()| file.write_all("\u{2603}".as_bytes()))
        .map_err(|e| StartError::io(&path, &e))?;
    Ok(WorldLock(file))
}
