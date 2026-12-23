use crate::state::context::Env;
use crate::state::{Entities, Level, MobData};
use hybrid_base::Vec3;
use hybrid_world::entity::EntityId;

pub(crate) trait RidingActions {
    fn can_add_passenger(ents: &Entities, vehicle: EntityId) -> bool;
    fn riding_controls(ents: &Entities, player: EntityId, vehicle: EntityId) -> bool;
    fn dismount_underwater(ents: &mut Entities, env: &mut Env<'_>, passenger: EntityId);
    fn eject_passengers(ents: &mut Entities, env: &mut Env<'_>, vehicle: EntityId);
    fn eject_passengers_lent(ents: &mut Entities, level: &Level, vehicle: EntityId);
    fn leave_removed(ents: &mut Entities, level: Option<&Level>, id: EntityId);
    fn mob_passenger_point(m: &MobData, index: usize, height: f32) -> Vec3;
    fn passenger_removed(ents: &mut Entities, passenger: EntityId);
    fn remove_silently(ents: &mut Entities, passenger: EntityId);
    fn start_riding(
        ents: &mut Entities,
        env: &mut Env<'_>,
        passenger: EntityId,
        vehicle: EntityId,
        force: bool,
    ) -> bool;
    fn stop_riding(ents: &mut Entities, env: &mut Env<'_>, passenger: EntityId)
    -> Option<EntityId>;
    fn stop_riding_in_level(level: &mut Level, passenger: EntityId);
    fn stop_riding_lent(ents: &mut Entities, level: &Level, passenger: EntityId);
}
