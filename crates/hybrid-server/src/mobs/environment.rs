//! The tick's environment of a world's mobs.

use hybrid_data::names;
use hybrid_game::level::{Level, LevelEnvironment};
use hybrid_game::mob::Environment;

use super::dimension_facts;
use crate::global::Global;
use crate::survival::WorldSurvival;

/// This tick's environment from the dimension type: its light rules, and the dimension values
/// of the environment attributes from its layers (the timelines at the clocks, the weather),
/// whose inputs the level keeps for the attributes read at a position.
pub(super) fn environment(
    global: &Global,
    dimension: &str,
    survival: &WorldSurvival,
    seed: i64,
    level: &mut Level,
) -> Environment {
    environment_with(global, dimension, survival, seed, level, None)
}

/// The environment of one world tick, kept for the next call with the same `key` (the world
/// tick) while the inputs stay the same: the world computes it before its mobs, which need
/// it again.
pub(super) type EnvMemo = Option<(u64, LevelEnvironment, Environment)>;

/// [`environment`] through `memo` for the tick `key`.
pub(super) fn environment_with(
    global: &Global,
    dimension: &str,
    survival: &WorldSurvival,
    seed: i64,
    level: &mut Level,
    memo: Option<(&mut EnvMemo, u64)>,
) -> Environment {
    let facts = dimension_facts(global, dimension);
    let (day, day_count) = {
        let clocks = global.world.level.clocks();
        let inputs = &mut level.attribute_inputs;
        inputs.set_clocks(clocks.clocks.iter().map(|c| c.total_ticks));
        let day = clocks.timeline(names::timeline::DAY).and_then(|t| {
            let c = clocks.clocks.get(t.clock)?;
            // `Timelines.OVERWORLD_DAY` period count (villagers' restock days).
            Some((
                t.current_ticks(c.total_ticks),
                t.period_count(c.total_ticks),
            ))
        });
        (day.map_or(6000, |d| d.0), day.map_or(0, |d| d.1))
    };
    let world = global.world.dimensions.world(dimension);
    let kind = world
        .and_then(|w| global.world.dimensions.kind(w))
        .unwrap_or(dimension);
    if level.attribute_inputs.dimension_type != kind {
        kind.clone_into(&mut level.attribute_inputs.dimension_type);
    }
    // `canHaveWeather`.
    let w = survival.weather;
    level.attribute_inputs.weather =
        (facts.has_sky_light && !facts.has_ceiling && dimension != names::dimension_type::THE_END)
            .then(|| (w.rain(), w.thunder()));
    if let Some((Some((tick, inputs, env)), key)) = memo.as_ref().map(|(m, k)| (&**m, *k))
        && *tick == key
        && *inputs == level.attribute_inputs
    {
        return *env;
    }
    let mut env = Environment {
        #[allow(
            clippy::cast_possible_truncation,
            reason = "Java's float to int cast of the sky light level"
        )]
        sky_darken: (15.0 - facts.sky_light_level) as i32,
        monsters_burn: false,
        turtle_egg_hatch_chance: 0.002,
        nether_portal_spawns_piglins: facts.nether_portal_spawns_piglins,
        ..Environment::default()
    };
    env.set_attributes(level.game_data(), &level.attribute_inputs);
    env.has_sky_light = facts.has_sky_light;
    env.has_fixed_time = facts.has_fixed_time;
    env.has_ceiling = facts.has_ceiling;
    env.ambient_light = facts.ambient_light;
    env.monster_block_light_limit = facts.monster_block_light_limit;
    env.monster_light_test = facts.monster_light_test;
    env.world_seed = seed;
    env.day_time = day;
    env.day_count = day_count;
    env.sea_level = level.climate().map_or(
        match dimension {
            names::dimension::THE_NETHER => 32,
            names::dimension::THE_END => 0,
            _ => 63,
        },
        |c| c.sea_level,
    );
    if let Some((memo, key)) = memo {
        match memo {
            Some((tick, inputs, kept)) => {
                *tick = key;
                inputs.clone_from(&level.attribute_inputs);
                *kept = env;
            }
            None => *memo = Some((key, level.attribute_inputs.clone(), env)),
        }
    }
    env
}
