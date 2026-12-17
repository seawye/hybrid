use crate::state::callback::Tick;
use crate::state::{Entities, MobData};
use hybrid_base::Vec3;
use hybrid_world::entity::EntityId;

pub(crate) trait SpearActions {
    fn known_movement(ents: &Entities, id: EntityId) -> Vec3;
    fn known_speed(ents: &Entities, id: EntityId) -> Vec3;
    fn mob_holds_kinetic(m: &MobData) -> bool;
    fn mob_use_duration(m: &MobData) -> i32;
    fn spear_mob_use_tick(t: &mut Tick<'_, '_>, used: i32);
}
