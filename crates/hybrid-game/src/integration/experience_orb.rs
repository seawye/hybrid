use crate::actions::{ExperienceOrbActions, Game};
use crate::physics::Blocks;
use crate::seeds::Seeds;
use crate::state::{Entities, Level};
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{Aabb, Vec3};
use hybrid_world::entity::{EntityId, NetworkIds};

impl ExperienceOrbActions for Game {
    #[inline(always)]
    fn award(level: &mut Level, pos: Vec3, amount: i32) {
        crate::experience_orb::award(level, pos, amount);
    }
    #[inline(always)]
    fn award_in<R: RandomSource>(
        seeds: &Seeds,
        entities: &mut Entities,
        level: Option<&Level>,
        network_ids: &NetworkIds,
        random: &mut R,
        pos: Vec3,
        direction: Vec3,
        amount: i32,
    ) {
        crate::experience_orb::award_in(
            seeds,
            entities,
            level,
            network_ids,
            random,
            pos,
            direction,
            amount,
        );
    }
    #[inline(always)]
    fn find_free_position(
        level: &dyn Blocks,
        allowed: &Aabb,
        preferred: Vec3,
        size: [f64; 3],
    ) -> Option<Vec3> {
        crate::experience_orb::find_free_position(level, allowed, preferred, size)
    }
    #[inline(always)]
    fn lava_current_scale(level: &Level) -> f64 {
        crate::experience_orb::lava_current_scale(level)
    }
    #[inline(always)]
    fn experience_orb_spawn(
        seeds: &Seeds,
        entities: &mut Entities,
        level: Option<&Level>,
        network_ids: &NetworkIds,
        pos: Vec3,
        direction: Vec3,
        value: i32,
    ) -> EntityId {
        crate::experience_orb::spawn(seeds, entities, level, network_ids, pos, direction, value)
    }
    #[inline(always)]
    fn touching_water(level: &Level, b: &Aabb) -> bool {
        crate::experience_orb::touching_water(level, b)
    }
    #[inline(always)]
    fn with_entity_random<R>(seeds: &Seeds, f: impl FnOnce(&mut LegacyRandom) -> R) -> R {
        crate::experience_orb::with_entity_random(seeds, f)
    }
}
