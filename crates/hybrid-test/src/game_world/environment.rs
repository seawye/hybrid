//! The scenario world's environment and environment attribute inputs.

use hybrid_game::level::Level;
use hybrid_game::mob::Environment;
use hybrid_game::survival::LevelWeather;

use super::sea_level;
use crate::scenario::WorldSpec;

/// The overworld's environment at `day` ticks of its clock in `weather`; sets the level's
/// attribute inputs (the scenario world has one clock, which all overworld timelines follow).
pub(super) fn environment(
    spec: &WorldSpec,
    day: i64,
    weather: LevelWeather,
    level: &mut Level,
) -> Environment {
    let inputs = &mut level.attribute_inputs;
    if inputs.dimension_type.is_empty() {
        "minecraft:overworld".clone_into(&mut inputs.dimension_type);
    }
    inputs.set_clocks(std::iter::repeat_n(day, 8));
    inputs.weather = Some((weather.rain(), weather.thunder()));
    let mut env = Environment {
        sea_level: sea_level(spec),
        day_time: day,
        has_sky_light: true,
        ..Environment::default()
    };
    env.set_attributes(level.game_data(), &level.attribute_inputs);
    env
}
