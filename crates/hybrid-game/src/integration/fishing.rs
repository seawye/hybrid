use crate::actions::{FishingActions, Game};
use crate::entity_data::DataWriter;
use crate::state::Entities;
use crate::state::context::MissileTick;
use crate::state::mob::missile::MissileData;
use hybrid_nbt::Compound;
use hybrid_world::entity::EntityId;

impl FishingActions for Game {
    #[inline(always)]
    fn fishing_encode(w: &mut DataWriter<'_>, d: &MissileData) {
        crate::fishing::encode(w, d);
    }
    #[inline(always)]
    fn fishing_forced_hit(ents: &mut Entities, bobber: EntityId, target: EntityId) -> bool {
        crate::fishing::forced_hit(ents, bobber, target)
    }
    #[inline(always)]
    fn fishing_load(d: &mut MissileData, tag: &Compound) {
        crate::fishing::load(d, tag);
    }
    #[inline(always)]
    fn fishing_save(d: &MissileData, out: &mut Compound) {
        crate::fishing::save(d, out);
    }
    #[inline(always)]
    fn fishing_tick(t: &mut MissileTick<'_, '_>) {
        crate::fishing::tick(t);
    }
}
