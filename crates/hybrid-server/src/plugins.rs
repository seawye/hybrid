//! The plugin bridge ([`hybrid_plugin_bridge`]) as the server uses it: the game hooks of a
//! world built from the server's shared state. The bridge reaches the server through its
//! frame ([`crate::frame::Frame`], `frame/plugins.rs`).

pub(crate) use hybrid_plugin_bridge::*;

use std::sync::Arc;

use crate::global::Global;
use crate::world::{ServerWorld, WorldId, WorldTask};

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

/// The plugin slot of a loaded world; `None` without plugins.
pub(crate) fn world_slot(global: &Global, world: WorldId) -> Option<Arc<world_slots::WorldSlot>> {
    let generation = global.world.dimensions.generation(world)?;
    global.plugin.worlds.get(world, generation)
}

/// Sets how the owner of `world` learns between its ticks that threads wait for the world
/// (H): `queue` puts a task on the owner, which lends the world whole.
pub(crate) fn wake_owner_with(
    global: &Arc<Global>,
    world: WorldId,
    queue: impl Fn(WorldTask) + Send + Sync + 'static,
) {
    let Some(slot) = world_slot(global, world) else {
        return;
    };
    let global = Arc::downgrade(global);
    slot.handover.wake_with(move || {
        let global = global.clone();
        queue(Box::new(move |w: &mut ServerWorld| {
            if let Some(global) = global.upgrade() {
                w.serve_plugin_calls(&global, None);
            }
        }));
    });
}

/// Marks this thread as the owner of `worlds` until the guards drop ([`hybrid_handover::Slot::own`]).
pub(crate) fn own_worlds<'a>(
    global: &Global,
    worlds: impl Iterator<Item = &'a ServerWorld>,
) -> Vec<hybrid_handover::Owned> {
    worlds
        .filter_map(|w| world_slot(global, w.id()))
        .map(|slot| slot.handover.own())
        .collect()
}

/// Runs `f` while this thread holds `world` whole and does not use it otherwise: the plugin
/// calls of the events `f` fires elsewhere reach it at once, and the waits inside `f` lend it
/// to the threads that wait for it (H).
pub(crate) fn holding<R>(global: &Global, world: &mut ServerWorld, f: impl FnOnce() -> R) -> R {
    let Some(slot) = world_slot(global, world.id()) else {
        return f();
    };
    let frame = Arc::clone(world.frame());
    slot.handover
        .hold(&mut PluginWorld(world, &*frame), true, f)
}

/// Runs `f`, a plugin callback at a safe point, with `worlds` open
/// ([`hybrid_handover::Slot::open`]): while the plugin runs its own code outside host calls,
/// a thread that waits for one of them takes it for its call.
pub(crate) fn open_worlds(global: &Global, worlds: &mut [&mut ServerWorld], f: &mut dyn FnMut()) {
    let Some((first, rest)) = worlds.split_first_mut() else {
        return f();
    };
    match world_slot(global, first.id()) {
        Some(slot) => {
            let frame = Arc::clone(first.frame());
            let world: &mut ServerWorld = first;
            slot.handover
                .open(&mut PluginWorld(world, &*frame), true, || {
                    open_worlds(global, rest, f);
                });
        }
        None => open_worlds(global, rest, f),
    }
}

/// Runs `f` while this thread holds `worlds` whole: the waits inside `f` lend them to the
/// threads that wait for them (H), with `generators` only to generator code
/// ([`hybrid_handover::Slot::hold_for_generators`]).
pub(crate) fn hold_worlds(
    global: &Global,
    worlds: &mut [&mut ServerWorld],
    generators: bool,
    f: &mut dyn FnMut(),
) {
    let Some((first, rest)) = worlds.split_first_mut() else {
        return f();
    };
    match world_slot(global, first.id()) {
        Some(slot) => {
            let frame = Arc::clone(first.frame());
            let world: &mut ServerWorld = first;
            let mut world = PluginWorld(world, &*frame);
            let rest = || hold_worlds(global, rest, generators, f);
            if generators {
                slot.handover.hold_for_generators(&mut world, true, rest);
            } else {
                slot.handover.hold(&mut world, true, rest);
            }
        }
        None => hold_worlds(global, rest, generators, f),
    }
}
