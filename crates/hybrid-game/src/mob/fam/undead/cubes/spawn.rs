//! Where slimes spawn (`Slime.checkSlimeSpawnRules`).

use hybrid_base::BlockPos;
use hybrid_base::random::{LegacyRandom, RandomSource};

use crate::level::attributes::center;
use crate::mob::fam::SpawnReason;
use crate::mob::{Environment, Kind};
use crate::state::Level;
use hybrid_gamedata::environment::attr;

/// `WorldgenRandom.seedSlimeChunk(x, z, seed, 987234911).nextInt(10) == 0`.
#[allow(
    clippy::decimal_bitwise_operands,
    clippy::many_single_char_names,
    reason = "Vanilla's seed formula with its decimal salt and its terms"
)]
pub fn is_slime_chunk(x: i32, z: i32, seed: i64) -> bool {
    let a = i64::from(x.wrapping_mul(x).wrapping_mul(4_987_142));
    let b = i64::from(x.wrapping_mul(5_947_611));
    let c = i64::from(z.wrapping_mul(z)).wrapping_mul(4_392_871);
    let d = i64::from(z.wrapping_mul(389_711));
    let s = seed
        .wrapping_add(a)
        .wrapping_add(b)
        .wrapping_add(c)
        .wrapping_add(d)
        ^ 987_234_911;
    LegacyRandom::new(s).next_int_bounded(10) == 0
}

pub fn check_spawn_rules(
    kind: Kind,
    level: &Level,
    env: &Environment,
    pos: BlockPos,
    random: &mut LegacyRandom,
    reason: SpawnReason,
) -> bool {
    use super::super::zombies::{biome_is, is_spawner, mob_rules};
    match kind {
        Kind::Slime => {
            if is_spawner(reason) {
                return mob_rules(kind, level, pos, reason);
            }
            if biome_is(
                level,
                pos,
                hybrid_data::tags::biome::ALLOWS_SURFACE_SLIME_SPAWNS,
            ) && pos.y > 50
                && pos.y < 70
                && random.next_float()
                    < level.float_attribute_at(
                        attr::SURFACE_SLIME_SPAWN_CHANCE,
                        center(pos),
                        env.surface_slime_chance,
                    )
                && crate::mob::max_local_raw_brightness(level, env, pos)
                    <= random.next_int_bounded(8)
            {
                return mob_rules(kind, level, pos, reason);
            }
            let slime_chunk = is_slime_chunk(pos.x >> 4, pos.z >> 4, env.world_seed);
            if random.next_int_bounded(10) == 0 && slime_chunk && pos.y < 40 {
                return mob_rules(kind, level, pos, reason);
            }
            false
        }
        // `checkMagmaCubeSpawnRules` and `checkSulfurCubeSpawnRules`.
        _ => true,
    }
}
