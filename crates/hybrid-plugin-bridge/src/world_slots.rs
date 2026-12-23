//! The plugin state of each loaded world: its slot (`docs/architecture/plugin-world-access.md`).
//!
//! A world's hooks ([`crate::WorldHooks`], kept by its level) own its [`WorldSlot`]: it lives
//! as long as the world is loaded and goes with it. [`WorldSlots`], in [`crate::PluginParts`],
//! finds the slot of a world by id for the hooks that do not come from the level
//! ([`crate::Hooks::of`]); a slot of an unloaded world (an older generation) is not found.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError, Weak};

use hybrid_game::hooks::Place;
use hybrid_game::level::OwnSpawn;
use hybrid_handover::Slot;
use hybrid_plugin_host::api::World;
use hybrid_plugin_host::api::write_behind::WriteBehind;
use hybrid_plugin_host::lockcheck::{CheckedMutex, CheckedRwLock};
use hybrid_server_state::WorldId;

use crate::handover::PluginWorlds;

/// The plugin state of one loaded world.
#[derive(Debug)]
pub struct WorldSlot {
    generation: u32,
    /// The writes plugins queued for the world's next apply point (W).
    pub writes: WriteBehind,
    /// The threads that wait for the world, lent to them at its safe points (H).
    pub handover: Slot<PluginWorlds>,
    /// Set while the world's apply points have work: the level checks it after each step
    /// ([`hybrid_game::level::Level::plugin_safe_point`]).
    due: Arc<AtomicBool>,
    /// Set while writes wait for the whole world (the next phase boundary): the world checks it
    /// at its phase boundaries ([`hybrid_game::level::Level::plugin_phase_due`]).
    phase: Arc<AtomicBool>,
    /// The world's own spawn, shared with its level ([`WorldSlot::share_spawn`]), for reads
    /// from threads its owner cannot lend the world to now.
    spawn: CheckedMutex<Option<OwnSpawn>>,
    /// The world's generator and build heights ([`WorldSlot::share_terrain`]), for searches
    /// on it from any thread.
    terrain: std::sync::OnceLock<PublishedTerrain>,
}

/// A world's generator (`None`: it has none) and build heights (lowest and highest y), which
/// threads search without the world ([`WorldSlot::published_terrain`]).
#[derive(Debug, Clone)]
pub struct PublishedTerrain {
    pub generation: Option<hybrid_game::level::Generation>,
    pub heights: (i32, i32),
}

impl WorldSlot {
    fn new(name: &str, generation: u32) -> WorldSlot {
        let due = Arc::new(AtomicBool::new(false));
        let handover = Slot::new(name);
        handover.raise(Arc::clone(&due));
        WorldSlot {
            generation,
            writes: WriteBehind::new(Arc::clone(&due)),
            handover,
            due,
            phase: Arc::new(AtomicBool::new(false)),
            spawn: CheckedMutex::new("world_slot.spawn", None),
            terrain: std::sync::OnceLock::new(),
        }
    }

    /// Shares the level's generator and build heights for [`WorldSlot::published_terrain`].
    pub fn share_terrain(&self, terrain: PublishedTerrain) {
        let _ = self.terrain.set(terrain);
    }

    /// The world's generator and build heights, once its level shared them.
    pub fn published_terrain(&self) -> Option<&PublishedTerrain> {
        self.terrain.get()
    }

    /// Shares the level's own spawn (`Level::own_spawn`) for [`WorldSlot::published_spawn`].
    pub fn share_spawn(&self, spawn: OwnSpawn) {
        *self.spawn.lock().unwrap_or_else(PoisonError::into_inner) = Some(spawn);
    }

    /// The world's own spawn now (`None`: the server's).
    pub fn published_spawn(&self) -> Option<Place> {
        self.spawn
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(OwnSpawn::get)
    }

    /// The flag the world's level checks at its apply points.
    pub fn due(&self) -> &Arc<AtomicBool> {
        &self.due
    }

    /// The flag the world checks at its phase boundaries.
    pub fn phase(&self) -> &Arc<AtomicBool> {
        &self.phase
    }

    /// An apply point of the world: `world` is the world, writable; `whole` when it is the
    /// whole world with its ports (a phase boundary), not only the level of a step; `held` an
    /// entity the step still holds out of the world (its writes wait). The queued writes
    /// apply, then the threads that wait for the world get it in turn, unless the step holds
    /// an entity out of it: they wait for the next apply point.
    pub fn safe_point(&self, world: &mut dyn World, whole: bool, held: Option<u128>) {
        // Phase boundaries also look for callers that need the whole world: a step's apply
        // point can serve only those its level can answer.
        let due = self.due.swap(false, Ordering::Relaxed);
        if !due
            && !(whole && (self.phase.swap(false, Ordering::Relaxed) || self.handover.pending()))
        {
            return;
        }
        self.writes.apply(world, whole, held);
        if held.is_none() {
            self.handover.serve(world, whole);
        } else if self.handover.pending() {
            self.due.store(true, Ordering::Relaxed);
        }
        // Writes and callers the step could not serve wait for the next phase boundary.
        if !whole && (self.writes.is_pending() || self.handover.pending()) {
            self.phase.store(true, Ordering::Relaxed);
        }
    }
}

/// The slots of the loaded worlds by world id.
#[derive(Debug, Default)]
pub struct WorldSlots(CheckedRwLock<Vec<Weak<WorldSlot>>>);

impl WorldSlots {
    /// The slot of the world `name` that is being loaded with this generation; its hooks own
    /// it.
    pub fn open(&self, world: WorldId, name: &str, generation: u32) -> Arc<WorldSlot> {
        let slot = Arc::new(WorldSlot::new(name, generation));
        let mut slots = self.0.write().unwrap_or_else(PoisonError::into_inner);
        let index = usize::from(world.0);
        if slots.len() <= index {
            slots.resize_with(index + 1, Weak::new);
        }
        slots[index] = Arc::downgrade(&slot);
        slot
    }

    /// The slot of a loaded world with this generation.
    pub fn get(&self, world: WorldId, generation: u32) -> Option<Arc<WorldSlot>> {
        let slots = self.0.read().unwrap_or_else(PoisonError::into_inner);
        slots
            .get(usize::from(world.0))?
            .upgrade()
            .filter(|s| s.generation == generation)
    }
}

/// The slot a [`crate::Hooks`] reaches: its world's hooks lend it, other hooks find it.
#[derive(Debug)]
pub(crate) enum SlotRef<'a> {
    /// Lent by the world's hooks.
    Borrowed(&'a WorldSlot),
    /// Found in [`WorldSlots`]; `None` for no loaded world.
    Found(Option<Arc<WorldSlot>>),
}

impl SlotRef<'_> {
    /// The slot.
    pub(crate) fn get(&self) -> Option<&WorldSlot> {
        match self {
            SlotRef::Borrowed(slot) => Some(slot),
            SlotRef::Found(slot) => slot.as_deref(),
        }
    }
}
