use hybrid_base::hash::FxHashMap;
use hybrid_world::entity::EntityId;

/// Who rides what (`Entity.vehicle`, `Entity.passengers`).
#[derive(Debug, Default)]
pub struct Riding {
    pub(crate) vehicle: FxHashMap<EntityId, EntityId>,
    pub(crate) passengers: FxHashMap<EntityId, Vec<EntityId>>,
}
