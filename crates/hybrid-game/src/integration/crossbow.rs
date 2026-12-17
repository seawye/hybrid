use crate::actions::{CrossbowActions, Game};
use crate::item::{EquipmentSlot, ItemStack};
use crate::state::MobData;
use crate::state::callback::Tick;
use crate::state::crossbow::UseFlags;
use hybrid_gamedata::GameData;
use hybrid_gamedata::enchant::FloatRandom;
use hybrid_world::entity::EntityId;

impl CrossbowActions for Game {
    #[inline(always)]
    fn charge_duration(
        data: Option<&GameData>,
        crossbow: &ItemStack,
        random: &mut dyn FloatRandom,
    ) -> i32 {
        crate::crossbow::charge_duration(data, crossbow, random)
    }
    #[inline(always)]
    fn cos_from_sin(sin: f32, angle: f32) -> f32 {
        crate::crossbow::cos_from_sin(sin, angle)
    }
    #[inline(always)]
    fn mob_hand(m: &MobData) -> EquipmentSlot {
        crate::crossbow::mob_hand(m)
    }
    #[inline(always)]
    fn mob_shoot(t: &mut Tick<'_, '_>, target: Option<EntityId>, power: f32) {
        crate::crossbow::mob_shoot(t, target, power);
    }
    #[inline(always)]
    fn crossbow_mob_use_tick(t: &mut Tick<'_, '_>, flags: &mut UseFlags, used: i32) {
        crate::crossbow::mob_use_tick(t, flags, used);
    }
}
