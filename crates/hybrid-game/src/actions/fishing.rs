use crate::entity_data::DataWriter;
use crate::state::Entities;
use crate::state::context::MissileTick;
use crate::state::mob::missile::MissileData;
use hybrid_nbt::Compound;
use hybrid_world::entity::EntityId;

pub(crate) trait FishingActions {
    fn fishing_encode(w: &mut DataWriter<'_>, d: &MissileData);
    fn fishing_forced_hit(ents: &mut Entities, bobber: EntityId, target: EntityId) -> bool;
    fn fishing_load(d: &mut MissileData, tag: &Compound);
    fn fishing_save(d: &MissileData, out: &mut Compound);
    fn fishing_tick(t: &mut MissileTick<'_, '_>);
}
