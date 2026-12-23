use crate::actions::{ElytraActions, Game};
use crate::item::EquipmentSlot;
use crate::state::PlayerData;
use crate::state::context::Env;
use hybrid_base::Vec3;
use hybrid_world::entity::{Dimensions, EntityFlags, EntityMut, Pose};

impl ElytraActions for Game {
    #[inline(always)]
    fn count_fall_fly_ticks(entity: &EntityMut<'_>, player: &mut PlayerData) {
        crate::elytra::count_fall_fly_ticks(entity, player);
    }
    #[inline(always)]
    fn desired_pose(flags: EntityFlags, spin_attack: bool, flying: bool) -> Pose {
        crate::elytra::desired_pose(flags, spin_attack, flying)
    }
    #[inline(always)]
    fn fall_flying_movement(movement: Vec3, x_rot: f32, y_rot: f32, gravity: f64) -> Vec3 {
        crate::elytra::fall_flying_movement(movement, x_rot, y_rot, gravity)
    }
    #[inline(always)]
    fn fly_into_wall_damage(last_speed: f64, new_speed: f64) -> Option<f32> {
        crate::elytra::fly_into_wall_damage(last_speed, new_speed)
    }
    #[inline(always)]
    fn hurt_slot(
        entity: &mut EntityMut<'_>,
        player: &mut PlayerData,
        env: &mut Env<'_>,
        slot: EquipmentSlot,
    ) {
        crate::elytra::hurt_slot(entity, player, env, slot);
    }
    #[inline(always)]
    fn may_stop_gliding(
        entity: &mut EntityMut<'_>,
        player: &mut PlayerData,
        env: &mut Env<'_>,
    ) -> bool {
        crate::elytra::may_stop_gliding(entity, player, env)
    }
    #[inline(always)]
    fn update_fall_flying(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>) {
        crate::elytra::update_fall_flying(entity, player, env);
    }
    #[inline(always)]
    fn update_player_pose(
        entity: &mut EntityMut<'_>,
        spin_attack: bool,
        flying: bool,
        exempt: bool,
        scale: f64,
        fits: &mut dyn FnMut(Vec3, Dimensions) -> bool,
    ) {
        crate::elytra::update_player_pose(entity, spin_attack, flying, exempt, scale, fits);
    }
}
