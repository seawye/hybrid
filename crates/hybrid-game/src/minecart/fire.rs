//! The fire of boats and minecarts (`Entity.remainingFireTicks`): what the blocks on their way
//! do to it (`applyEffectsFromBlocks`) and a boat's burning (`Entity.baseTick`).

use hybrid_base::Vec3;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_data::names;
use hybrid_protocol::packets::play::clientbound::SoundSource;

use crate::state::Level;
use crate::state::context::Env;

/// A burning block on the way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Ignite {
    /// `BaseFireBlock.fireIgnite`.
    Fire,
    /// `lavaIgnite`.
    Lava,
}

/// `BaseFireBlock.fireIgnite` and `lavaIgnite` (`igniteForTicks`): a negative count rises
/// toward 0 in fire; else at least 8 seconds in fire, 15 in lava.
pub(crate) fn ignite(fire_ticks: &mut i32, by: Ignite) {
    match by {
        Ignite::Fire => {
            if *fire_ticks < 0 {
                *fire_ticks += 1;
            }
            if *fire_ticks >= 0 {
                *fire_ticks = (*fire_ticks).max(160);
            }
        }
        Ignite::Lava => *fire_ticks = (*fire_ticks).max(300),
    }
}

/// The fire part at the end of `applyEffectsFromBlocks`, `previous` being the count before the
/// way: water on the way and rain put it out (`clearFire`); a vehicle not burning and not
/// ignited on the way has no count left (`-getFireImmuneTicks()`). Whether it went out
/// (`playEntityOnFireExtinguishedSound`).
pub(crate) fn settle(fire_ticks: &mut i32, previous: i32, water: bool, rain: bool) -> bool {
    if water || rain {
        *fire_ticks = (*fire_ticks).min(0);
    }
    if *fire_ticks <= 0 && *fire_ticks <= previous {
        *fire_ticks = 0;
    }
    previous > 0 && *fire_ticks <= 0
}

/// `Entity.baseTick`'s fire on a boat: one fire damage every second outside lava, then a tick
/// less. Whether it hurts now.
pub(crate) fn burn(fire_ticks: &mut i32, in_lava: bool) -> bool {
    if *fire_ticks <= 0 {
        return false;
    }
    let hurt = *fire_ticks % 20 == 0 && !in_lava;
    *fire_ticks -= 1;
    hurt
}

/// `Entity.isInRain`: rain falls on the block at `pos` or the one at the top of the box.
pub(crate) fn in_rain(level: &Level, pos: Vec3, top: f64) -> bool {
    use hybrid_base::math::floor;
    let feet = hybrid_base::BlockPos::new(floor(pos.x), floor(pos.y), floor(pos.z));
    level.is_raining_at(feet)
        || level.is_raining_at(hybrid_base::BlockPos::new(feet.x, floor(top), feet.z))
}

/// `playEntityOnFireExtinguishedSound`, its pitch from the vehicle's own random.
pub(crate) fn extinguished_sound(env: &mut Env<'_>, random: &mut LegacyRandom, pos: Vec3) {
    let pitch = 1.6 + (random.next_float() - random.next_float()) * 0.4;
    crate::output::play_sound(
        env.out,
        None,
        pos,
        names::sound_event::ENTITY_GENERIC_EXTINGUISH_FIRE,
        SoundSource::Neutral,
        0.7,
        pitch,
        crate::output::sound_seed(env.seeds),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fire_follows_entity_rules() {
        let mut t = -3;
        ignite(&mut t, Ignite::Fire);
        assert_eq!(t, -2);
        let mut t = 0;
        ignite(&mut t, Ignite::Fire);
        assert_eq!(t, 160);
        ignite(&mut t, Ignite::Lava);
        assert_eq!(t, 300);
        // Water puts it out; a count set below 0 without fire is gone after the way.
        assert!(settle(&mut t, 300, true, false));
        assert_eq!(t, 0);
        let mut t = -50;
        assert!(!settle(&mut t, -50, false, false));
        assert_eq!(t, 0);
        // Burning on: kept, and a boat hurts every 20th tick outside lava.
        let mut t = 40;
        assert!(!settle(&mut t, 40, false, false));
        assert!(burn(&mut t, false));
        assert_eq!(t, 39);
        let mut t = 40;
        assert!(!burn(&mut t, true));
    }
}
