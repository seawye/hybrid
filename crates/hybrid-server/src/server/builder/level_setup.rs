//! What the server's state starts with: the settings of `level.dat` and whether the worlds have
//! values of their own.

use super::StartEnv;

/// What `level.dat` gets from the server's settings.
pub(super) fn level_setup(
    env: StartEnv<'_>,
    worlds: &[crate::players::WorldPlayers],
    dimensions: &crate::dimensions::Dimensions,
    plugins: &hybrid_plugin_host::PluginHost,
) -> crate::level::LevelSetup {
    let config = env.config;
    // The layer alone changes nothing: only Java plugins expect values per world.
    let java_plugins = plugins
        .plugins()
        .iter()
        .any(|id| id == crate::plugins::OPENBUKKIT_ID)
        && !hybrid_plugin_host::loader::bukkit_jars(&env.dir.join("plugins")).is_empty();
    let values = crate::world_values::ValuesSetup {
        separate: config.server.worlds.separate_values.get(),
        separate_time: config.server.worlds.separate_time.get().unwrap_or(true),
        java_plugins,
        dimensions: dimensions
            .names()
            .filter(|d| *d != hybrid_data::names::dimension::OVERWORLD)
            .map(|d| env.layout.dimension_dir(env.dir, env.level_name, d))
            .collect(),
        server_dir: Some(env.dir.to_path_buf()),
    };
    crate::level::LevelSetup {
        level_name: env.level_name.to_owned(),
        game_type: crate::players::game_mode_id(config.properties.gamemode),
        hardcore: config.properties.hardcore,
        spawn: worlds
            .first()
            .map_or((hybrid_base::Vec3::ZERO, 0.0), |w| w.level.spawn),
        values,
    }
}

/// Writes the difficulty a world brought along from Paper to `server.properties`, which decides
/// it from the next start on.
pub(super) fn keep_moved_difficulty(
    dir: &std::path::Path,
    difficulty: hybrid_game::survival::Difficulty,
) {
    let name = crate::level::difficulty_name(difficulty);
    match hybrid_config::set_properties(dir, &[("difficulty", name.to_owned())]) {
        Ok(()) => log::info!(
            "The world comes with the difficulty {name}: server.properties has it now as well"
        ),
        Err(e) => log::error!("Cannot set difficulty={name} in server.properties: {e}"),
    }
}
