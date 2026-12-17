use crate::physics::Blocks;
use crate::seeds::Seeds;
use crate::state::{Entities, Level};
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{Aabb, Vec3};
use hybrid_world::entity::{EntityId, NetworkIds};

pub(crate) trait ExperienceOrbActions {
    fn award(level: &mut Level, pos: Vec3, amount: i32);
    #[allow(
        clippy::too_many_arguments,
        reason = "mirror the split borrows of world state in the gameplay function"
    )]
    fn award_in<R: RandomSource>(
        seeds: &Seeds,
        entities: &mut Entities,
        level: Option<&Level>,
        network_ids: &NetworkIds,
        random: &mut R,
        pos: Vec3,
        direction: Vec3,
        amount: i32,
    );
    fn find_free_position(
        level: &dyn Blocks,
        allowed: &Aabb,
        preferred: Vec3,
        size: [f64; 3],
    ) -> Option<Vec3>;
    fn lava_current_scale(level: &Level) -> f64;
    fn experience_orb_spawn(
        seeds: &Seeds,
        entities: &mut Entities,
        level: Option<&Level>,
        network_ids: &NetworkIds,
        pos: Vec3,
        direction: Vec3,
        value: i32,
    ) -> EntityId;
    fn touching_water(level: &Level, b: &Aabb) -> bool;
    fn with_entity_random<R>(seeds: &Seeds, f: impl FnOnce(&mut LegacyRandom) -> R) -> R;
}
