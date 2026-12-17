use hybrid_base::hash::FxHashMap;
use hybrid_base::{BlockPos, SectionPos};
use hybrid_world::entity::EntityId;

/// A registered game event listener.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listener {
    /// The listener of the block entity at `pos` (`BlockPositionSource`).
    Block {
        /// Position of the block entity.
        pos: BlockPos,
        /// `getListenerRadius()`.
        radius: i32,
    },
    /// The listener of an entity (`DynamicGameEventListener` with an `EntityPositionSource` at
    /// the eyes: the vibration listeners of wardens and allays, the allay's jukebox listener),
    /// registered in the section its position was in when it last moved there.
    Entity {
        /// The entity.
        id: EntityId,
        /// The section it is registered in.
        section: SectionPos,
        /// `getListenerRadius()`.
        radius: i32,
        /// Which of the entity's listeners it is.
        kind: EntityListener,
    },
}

/// The game event listeners an entity can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityListener {
    /// `VibrationSystem.Listener`.
    Vibration,
    /// `Allay.JukeboxListener`.
    Jukebox,
}

/// The game event listeners of a level, per section (`LevelChunk.gameEventListenerRegistry
/// Sections`).
#[derive(Debug, Default)]
pub struct GameEventListeners {
    pub(crate) sections: FxHashMap<SectionPos, Vec<Listener>>,
    pub(crate) scratch: Vec<Listener>,
}
