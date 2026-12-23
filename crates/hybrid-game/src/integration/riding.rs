use crate::actions::{Game, RidingActions};
use crate::state::context::Env;
use crate::state::{Entities, Level, MobData};
use hybrid_base::Vec3;
use hybrid_world::entity::EntityId;

impl RidingActions for Game {
    #[inline(always)]
    fn can_add_passenger(ents: &Entities, vehicle: EntityId) -> bool {
        crate::riding::can_add_passenger(ents, vehicle)
    }
    #[inline(always)]
    fn riding_controls(ents: &Entities, player: EntityId, vehicle: EntityId) -> bool {
        crate::riding::controls(ents, player, vehicle)
    }
    #[inline(always)]
    fn dismount_underwater(ents: &mut Entities, env: &mut Env<'_>, passenger: EntityId) {
        crate::riding::dismount_underwater(ents, env, passenger);
    }
    #[inline(always)]
    fn eject_passengers(ents: &mut Entities, env: &mut Env<'_>, vehicle: EntityId) {
        crate::riding::eject_passengers(ents, env, vehicle);
    }
    #[inline(always)]
    fn eject_passengers_lent(ents: &mut Entities, level: &Level, vehicle: EntityId) {
        crate::riding::eject_passengers_lent(ents, level, vehicle);
    }
    #[inline(always)]
    fn leave_removed(ents: &mut Entities, level: Option<&Level>, id: EntityId) {
        crate::riding::leave_removed(ents, level, id);
    }
    #[inline(always)]
    fn mob_passenger_point(m: &MobData, index: usize, height: f32) -> Vec3 {
        crate::riding::mob_passenger_point(m, index, height)
    }
    #[inline(always)]
    fn passenger_removed(ents: &mut Entities, passenger: EntityId) {
        crate::riding::passenger_removed(ents, passenger);
    }
    #[inline(always)]
    fn remove_silently(ents: &mut Entities, passenger: EntityId) {
        crate::riding::remove_silently(ents, passenger);
    }
    #[inline(always)]
    fn start_riding(
        ents: &mut Entities,
        env: &mut Env<'_>,
        passenger: EntityId,
        vehicle: EntityId,
        force: bool,
    ) -> bool {
        crate::riding::start_riding(ents, env, passenger, vehicle, force)
    }
    #[inline(always)]
    fn stop_riding(
        ents: &mut Entities,
        env: &mut Env<'_>,
        passenger: EntityId,
    ) -> Option<EntityId> {
        crate::riding::stop_riding(ents, env, passenger)
    }
    #[inline(always)]
    fn stop_riding_in_level(level: &mut Level, passenger: EntityId) {
        crate::riding::stop_riding_in_level(level, passenger);
    }
    #[inline(always)]
    fn stop_riding_lent(ents: &mut Entities, level: &Level, passenger: EntityId) {
        crate::riding::stop_riding_lent(ents, level, passenger);
    }
}
