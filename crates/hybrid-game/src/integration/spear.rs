use crate::actions::{Game, SpearActions};
use crate::state::callback::Tick;
use crate::state::{Entities, MobData};
use hybrid_base::Vec3;
use hybrid_world::entity::EntityId;

impl SpearActions for Game {
    #[inline(always)]
    fn known_movement(ents: &Entities, id: EntityId) -> Vec3 {
        crate::spear::known_movement(ents, id)
    }
    #[inline(always)]
    fn known_speed(ents: &Entities, id: EntityId) -> Vec3 {
        crate::spear::known_speed(ents, id)
    }
    #[inline(always)]
    fn mob_holds_kinetic(m: &MobData) -> bool {
        crate::spear::mob_holds_kinetic(m)
    }
    #[inline(always)]
    fn mob_use_duration(m: &MobData) -> i32 {
        crate::spear::mob_use_duration(m)
    }
    #[inline(always)]
    fn spear_mob_use_tick(t: &mut Tick<'_, '_>, used: i32) {
        crate::spear::mob_use_tick(t, used);
    }
}
