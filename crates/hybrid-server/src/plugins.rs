//! The plugin bridge ([`hybrid_plugin_bridge`]) as the server uses it: the game hooks of a
//! world built from the server's shared state. The bridge reaches the server through its
//! frame ([`crate::frame::Frame`], `frame/plugins.rs`).

pub(crate) use hybrid_plugin_bridge::*;

use std::sync::Arc;

use crate::global::Global;
use crate::world::WorldId;

/// Priority of plugin background jobs in the compute pool (after urgent world work).
const BACKGROUND_PRIORITY: u32 = 1 << 20;

/// The services plugins call, on `frame`, with their background jobs in `compute`.
pub(crate) fn services(
    frame: &Arc<crate::frame::Frame>,
    compute: &crate::compute::Compute,
    config: &hybrid_config::Config,
    dir: &std::path::Path,
    player_store: &hybrid_storage::player_data::PlayerDataStore,
) -> Services {
    let compute = compute.clone();
    Services::new(
        &(Arc::clone(frame) as Arc<dyn PluginFrame>),
        Arc::new(move |job| compute.spawn_plugin(BACKGROUND_PRIORITY, job)),
        config,
        crate::server::VANILLA_DIMENSIONS[0],
        dir,
        player_store,
    )
}

/// The game hooks of the world with this dimension key.
pub(crate) fn hooks<'a>(global: &'a Global, dimension: &str) -> Hooks<'a> {
    Hooks::of(&global.plugin, &global.world, dimension)
}

/// The game hooks of a world by its id.
pub(crate) fn hooks_of_world(global: &Global, world: WorldId) -> Hooks<'_> {
    Hooks::of_world(&global.plugin, &global.world, world)
}

/// The game hooks a level keeps, of the world `world`.
pub(crate) fn world_hooks(global: &Global, world: WorldId) -> WorldHooks {
    WorldHooks::new(&global.plugin, &global.world, world)
}

/// Fires a game event of `world` from outside its tick ([`hybrid_plugin_bridge::fire_detached`]).
pub(crate) fn fire_detached(
    global: &Global,
    world: WorldId,
    event: &mut hybrid_game::hooks::Event,
) {
    hybrid_plugin_bridge::fire_detached(&global.plugin, &global.world, world, event);
}
