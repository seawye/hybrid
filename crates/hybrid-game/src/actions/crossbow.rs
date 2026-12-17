use crate::item::{EquipmentSlot, ItemStack};
use crate::state::MobData;
use crate::state::callback::Tick;
use crate::state::crossbow::UseFlags;
use hybrid_gamedata::GameData;
use hybrid_gamedata::enchant::FloatRandom;
use hybrid_world::entity::EntityId;

pub(crate) trait CrossbowActions {
    fn charge_duration(
        data: Option<&GameData>,
        crossbow: &ItemStack,
        random: &mut dyn FloatRandom,
    ) -> i32;
    fn cos_from_sin(sin: f32, angle: f32) -> f32;
    fn mob_hand(m: &MobData) -> EquipmentSlot;
    fn mob_shoot(t: &mut Tick<'_, '_>, target: Option<EntityId>, power: f32);
    fn crossbow_mob_use_tick(t: &mut Tick<'_, '_>, flags: &mut UseFlags, used: i32);
}
