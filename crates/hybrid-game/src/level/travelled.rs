//! Entities arriving from another world.

use super::Level;
use hybrid_nbt::Compound;
use hybrid_world::entity::EntityId;

impl Level {
    /// `teleportCrossDimension` into this level of an entity saved in another one, without its
    /// passengers: `EntityType.create` (a new entity: its random takes the next entity seed)
    /// and `restoreFrom` the stored data. Returns the new entity.
    pub fn load_travelled_entity(&mut self, nbt: Compound) -> Option<EntityId> {
        let uuid = nbt.get_uuid("UUID")?;
        self.next_entity_seed = Some(crate::seeds::new_entity_seed(&self.seeds));
        let loaded = self.load_entity(nbt);
        self.next_entity_seed = None;
        if !loaded {
            return None;
        }
        self.entities.store.last_with_uuid(uuid)
    }

    /// `addDuringTeleport` of an entity [`Self::load_travelled_entity`] just loaded. Coming from
    /// another world is no spawn: no plugin is asked, so none can cancel it and lose the entity,
    /// and it keeps the spawn reason and origin it was loaded with.
    pub fn travelled(&mut self, id: EntityId) {
        self.entities.pair_added(id);
    }
}
