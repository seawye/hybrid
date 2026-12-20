use crate::state::Entities;
use crate::state::game_event::Listener;
use hybrid_base::hash::FxHashMap;
use hybrid_protocol::SharedPacket;
use hybrid_world::entity::EntityId;
use hybrid_world::tracking::EntityUpdate;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The world's side of the seam, installed with [`Entities::set_entity_callbacks`].
pub trait EntityCallbacks: Send + Sync {
    /// `ChunkMap.addEntity` for the entity `id` that just entered `entities`: the players it
    /// is paired with at once and its spawn packets; `None` if no player sees it.
    fn entered(&self, entities: &Entities, id: EntityId) -> Option<Pairing>;

    /// The players tracking `id` right now (`ChunkMap.getPlayersWatching`), or empty if none.
    fn viewers(&self, _entities: &Entities, _id: EntityId) -> Vec<EntityId> {
        Vec::new()
    }
}

/// The players an entity is paired with when it enters, and what they get.
#[derive(Clone, Debug)]
pub struct Pairing {
    /// The players.
    pub viewers: Vec<EntityId>,
    /// The tracker's spawn update the packets were made of (its later updates start there).
    pub spawn: EntityUpdate,
    /// The spawn packets (`add_entity` and the pairing data).
    pub packets: Vec<Arc<SharedPacket>>,
    /// Its `remove_entities`.
    pub remove: Arc<SharedPacket>,
}

/// An entity paired at entry that the tracker has not taken over yet.
#[derive(Debug)]
pub(crate) struct Pending {
    pub(crate) pairing: Pairing,
    /// Whether its viewers got the spawn packets.
    pub(crate) sent: AtomicBool,
}

/// What [`Entities`] keeps for the seam.
#[derive(Default)]
pub(crate) struct Membership {
    pub(crate) callbacks: Option<Arc<dyn EntityCallbacks>>,
    pub(crate) pending: FxHashMap<EntityId, Pending>,
    /// Entities paired at entry that left before the tracker took them over, in the order
    /// they left: their viewers get the spawn (unless they have it) and the removal with the
    /// world's next delivery.
    pub(crate) ghosts: Vec<(EntityId, Pending)>,
    /// While the entity phase walks ([`Entities::pause_pairing`]): nothing pairs at entry.
    pub(crate) paused: bool,
    /// Game event listener registrations of entered entities: (registration to drop, one
    /// to add).
    pub(crate) listeners: Vec<(Option<Listener>, Listener)>,
    /// Whether a plugin cancelled a block interaction, requiring an inventory resync.
    pub(crate) plugin_denied: bool,
}

impl Entities {
    /// The players tracking `id` right now, according to the installed [`EntityCallbacks`].
    pub fn viewers(&self, id: EntityId) -> Vec<EntityId> {
        self.membership
            .callbacks
            .as_ref()
            .map_or_else(Vec::new, |cb| cb.viewers(self, id))
    }
}
