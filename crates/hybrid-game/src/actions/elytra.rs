use crate::item::EquipmentSlot;
use crate::state::PlayerData;
use crate::state::context::Env;
use hybrid_base::Vec3;
use hybrid_world::entity::{Dimensions, EntityFlags, EntityMut, Pose};

pub(crate) trait ElytraActions {
    fn count_fall_fly_ticks(entity: &EntityMut<'_>, player: &mut PlayerData);
    fn desired_pose(flags: EntityFlags, spin_attack: bool, flying: bool) -> Pose;
    fn fall_flying_movement(movement: Vec3, x_rot: f32, y_rot: f32, gravity: f64) -> Vec3;
    fn fly_into_wall_damage(last_speed: f64, new_speed: f64) -> Option<f32>;
    fn hurt_slot(
        entity: &mut EntityMut<'_>,
        player: &mut PlayerData,
        env: &mut Env<'_>,
        slot: EquipmentSlot,
    );
    fn may_stop_gliding(
        entity: &mut EntityMut<'_>,
        player: &mut PlayerData,
        env: &mut Env<'_>,
    ) -> bool;
    fn update_fall_flying(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>);
    fn update_player_pose(
        entity: &mut EntityMut<'_>,
        spin_attack: bool,
        flying: bool,
        exempt: bool,
        scale: f64,
        fits: &mut dyn FnMut(Vec3, Dimensions) -> bool,
    );
}
