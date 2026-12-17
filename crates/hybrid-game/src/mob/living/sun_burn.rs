//! When undead mobs burn in daylight.

use hybrid_base::BlockPos;
use hybrid_base::random::RandomSource;

use crate::mob::Tick;
use hybrid_gamedata::environment::attr;

/// `Mob.isSunBurnTick`.
pub fn is_sun_burn_tick(t: &mut Tick<'_, '_>) -> bool {
    let burn = t
        .level
        .bool_attribute_at(attr::MONSTERS_BURN, t.pos(), t.cx.env.monsters_burn);
    if !burn || !t.cx.env.has_sky_light {
        return false;
    }
    let br = t.light_magic_value();
    let p = t.pos();
    let rounded = BlockPos::containing(p.x, t.eye_y(), p.z);
    let rain = (t.env.raining_at)(t.block_pos())
        || (t.env.raining_at)(BlockPos::containing(p.x, t.aabb().max_y, p.z));
    // `isInNonBurnableBlock`: water, rain or powder snow (this tick or the last).
    let m = t.mob_ref();
    let wet = m.fluids.in_water() || rain || m.in_powder_snow || m.was_in_powder_snow;
    // The roll is only drawn in bright light.
    br > 0.5
        && t.mob().random.next_float() * 30.0 < (br - 0.4) * 2.0
        && !wet
        && crate::mob::can_see_sky(t.level, rounded)
}
