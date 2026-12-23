//! The structure searches of a world that run beside its tick ([`crate::map::search`]).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_gamedata::loot::ExplorationMap;
use hybrid_world::entity::EntityId;
use hybrid_worldgen::structure::LevelHeight;

use super::generation::Generation;
use super::structure_refs::StructureReferences;
use crate::state::map::MapData;

/// Whose loot, trade or goal needs the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asker {
    /// The container there.
    Block(BlockPos),
    /// The merchant or dolphin.
    Entity(EntityId),
}

/// What is searched.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Want {
    /// The structure and the preview of an exploration map; `skip_known` skips structures
    /// other maps lead to.
    Map {
        request: ExplorationMap,
        skip_known: bool,
    },
    /// The nearest structure of these.
    Nearest {
        names: &'static [&'static str],
        radius: i32,
    },
}

/// A search and who needs it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Question {
    pub(crate) asker: Asker,
    pub(crate) want: Want,
    /// Where it starts.
    pub(crate) at: BlockPos,
}

/// A structure start a search came to, and whether no map led to it then. The search changes no
/// references: who uses the answer references the free ones, if all are still as they were.
#[derive(Clone, Debug)]
pub(crate) struct Claim {
    pub(crate) chunk: ChunkPos,
    pub(crate) structure: Box<str>,
    pub(crate) free: bool,
}

/// What a search found.
#[derive(Clone, Debug, Default)]
pub(crate) struct Answer {
    pub(crate) claims: Vec<Claim>,
    pub(crate) found: Option<BlockPos>,
    /// The drawn map, if one was wanted and a structure found.
    pub(crate) map: Option<MapData>,
}

/// What the search reads of its world.
#[derive(Clone, Debug)]
pub(crate) struct Place {
    pub(crate) generation: Generation,
    pub(crate) refs: Arc<StructureReferences>,
    pub(crate) height: LevelHeight,
    pub(crate) sea_level: i32,
}

/// How far a search is.
#[derive(Debug)]
pub(crate) enum Progress {
    Queued(Box<Place>),
    Running,
    Done(Box<Answer>),
    /// It panicked or no thread could start: the tick searches itself.
    Failed,
}

#[derive(Debug)]
pub(crate) struct Entry {
    pub(crate) id: u64,
    pub(crate) question: Question,
    pub(crate) progress: Progress,
}

/// The searches and their thread, which ends when none is queued.
#[derive(Debug, Default)]
pub(crate) struct Searches {
    pub(crate) entries: Vec<Entry>,
    pub(crate) next_id: u64,
    pub(crate) running: bool,
    /// How many ended.
    pub(crate) ended: u64,
}

/// The searches of a level.
#[derive(Debug, Default)]
pub(crate) struct LevelSearches {
    pub(crate) shared: Arc<Mutex<Searches>>,
    /// Containers a hopper or comparator read whose loot waits for a search.
    pub(crate) waiting: Vec<BlockPos>,
    /// [`Searches::ended`] when `waiting` was last looked at.
    pub(crate) seen: u64,
}

pub(crate) fn lock(searches: &Mutex<Searches>) -> MutexGuard<'_, Searches> {
    searches.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The world is gone: what still waits is not searched.
impl Drop for LevelSearches {
    fn drop(&mut self) {
        lock(&self.shared).entries.clear();
    }
}
