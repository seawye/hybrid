//! Way H of plugin world access for the plugin host ([`Handover`]): a thread that needs a
//! world it does not hold asks the world's slot ([`crate::world_slots::WorldSlot::handover`]),
//! and the world's owner lends the world at its next safe point
//! (`docs/architecture/plugin-world-access.md`).

use hybrid_handover::Refused;
use hybrid_plugin_host::api::{Subject, World};
use hybrid_plugin_host::{Handover, ServerHost};
use hybrid_server_state::WorldId;

use crate::Services;
use crate::world_slots::WorldSlot;

/// What a world's slot lends: the world as plugins reach it, whole or the view of a step.
#[derive(Debug)]
pub struct PluginWorlds;

impl hybrid_handover::Lend for PluginWorlds {
    type World<'a> = dyn World + 'a;
}

impl Services {
    /// The slot of the loaded world `index`.
    fn slot(&self, index: u32) -> Option<std::sync::Arc<WorldSlot>> {
        let frame = self.frame.upgrade()?;
        let id = WorldId(u16::try_from(index).ok()?);
        let generation = frame.parts().world.dimensions.generation(id)?;
        frame.plugin().worlds.get(id, generation)
    }
}

impl Handover for Services {
    fn with_world(
        &self,
        index: u32,
        whole: bool,
        f: &mut dyn FnMut(&mut dyn World, bool),
    ) -> Result<(), Refused> {
        let slot = self.slot(index).ok_or(Refused::Closed)?;
        if let Some(frame) = self.frame.upgrade() {
            // Sequential dimensions: a world that waits for its turn while this thread ticks
            // another one is this thread's to use at once, held whole for the call.
            let id = WorldId(u16::try_from(index).map_err(|_| Refused::Closed)?);
            let mut result = None;
            let idle = frame.with_idle_world(id, &mut |ports| {
                let mut world = crate::PluginWorld(ports, &*frame);
                slot.handover.hold(&mut world, true, || {
                    result = Some(slot.handover.call(whole, |w, lent_whole| f(w, lent_whole)));
                });
            });
            if idle {
                return result.unwrap_or(Err(Refused::Reentrant));
            }
            // A level a command of this thread left for another world (`execute in`): lent
            // whole without its ports, as to the commands it runs there.
            let left = frame.with_left_level(id, &mut |level| {
                let hooks = crate::Hooks::of_world(frame.plugin(), frame.parts().world, id);
                let mut lent = hybrid_game::hooks::LentLevel::with_entities(level);
                let mut view = hooks.lent_view(&mut lent);
                slot.handover.hold(&mut view, false, || {
                    result = Some(slot.handover.call(whole, |w, lent_whole| f(w, lent_whole)));
                });
            });
            if left {
                return result.unwrap_or(Err(Refused::Reentrant));
            }
        }
        slot.handover
            .call(whole, |world, lent_whole| f(world, lent_whole))
    }

    fn entity_world(&self, entity: u128) -> Option<u32> {
        // No index of all entities: the gate asks the worlds themselves in the handover that
        // makes the call.
        self.player_world(entity)
    }

    fn worlds(&self, out: &mut dyn FnMut(u32)) {
        if let Some(frame) = self.frame.upgrade() {
            for id in frame.parts().world.dimensions.worlds() {
                out(u32::from(id.0));
            }
        }
    }

    fn open(&self, world: &mut dyn World, f: &mut dyn FnMut()) {
        let frame = self.frame.upgrade();
        let mut f = || match &frame {
            // The worlds that wait for their turn while this thread ticks another one are
            // open with it (sequential dimensions, a console command's other worlds).
            Some(frame) => frame.open_idle_worlds(f),
            None => f(),
        };
        match self.slot(world.handle().index) {
            // A callback's view, as in `hold`: calls that need the whole world wait for the
            // owner's next point that has it.
            Some(slot) => slot.handover.open(world, false, f),
            None => f(),
        }
    }

    fn published(&self, subject: &Subject, visitor: &mut dyn FnMut(&mut dyn World)) {
        let Subject::World(world) = *subject else {
            return;
        };
        let Some(frame) = self.frame.upgrade() else {
            return;
        };
        let parts = frame.parts();
        let current = u16::try_from(world.index)
            .ok()
            .and_then(|id| parts.world.dimensions.generation(WorldId(id)));
        if current != Some(world.generation) {
            return;
        }
        let Some(slot) = self.slot(world.index) else {
            return;
        };
        // `Level::own_spawn`, else the server's (`block_spawn::spawn`).
        let spawn = slot
            .published_spawn()
            .or_else(|| parts.world.level.spawn_reader().read());
        let terrain = slot.published_terrain().cloned();
        let tags = terrain.as_ref().map(|_| parts.systems.game.tags());
        crate::last_tick::visit_world(world, spawn, terrain.zip(tags), visitor);
    }

    fn building(&self, subject: &Subject, visitor: &mut dyn FnMut(&mut dyn World)) {
        let Subject::World(world) = *subject else {
            return;
        };
        let Some(frame) = self.frame.upgrade() else {
            return;
        };
        let dimensions = &frame.parts().world.dimensions;
        let Some(id) = u16::try_from(world.index).ok().map(WorldId) else {
            return;
        };
        if dimensions.generation(id) != Some(world.generation) {
            return;
        }
        if let Some(spawn) = dimensions.building_spawn(id) {
            crate::last_tick::visit_world(world, Some(spawn), None, visitor);
        }
    }

    fn published_player(&self, subject: &Subject, visitor: &mut dyn FnMut(&mut dyn World)) {
        if let Some(frame) = self.frame.upgrade() {
            crate::last_tick::visit_published(&frame.parts().roster.players, subject, visitor);
        }
    }

    fn hold(&self, world: &mut dyn World, f: &mut dyn FnMut()) {
        self.hold_worlds(world, false, f);
    }

    fn hold_for_generators(&self, world: &mut dyn World, f: &mut dyn FnMut()) {
        self.hold_worlds(world, true, f);
    }
}

impl Services {
    /// Runs `f` while this thread holds `world` and the worlds that wait with it for the
    /// threads that wait for them, with `generators` only for generator code.
    fn hold_worlds(&self, world: &mut dyn World, generators: bool, f: &mut dyn FnMut()) {
        let frame = self.frame.upgrade();
        let index = world.handle().index;
        let mut f = || match &frame {
            // The worlds that wait for their turn while this thread ticks another one wait
            // with it (sequential dimensions), also those its callback opened.
            Some(frame) => frame.hold_idle_worlds(generators, &mut || {
                let mut opened = Vec::new();
                self.worlds(&mut |i| {
                    if i != index
                        && let Some(slot) = self.slot(i)
                        && slot.handover.opened_here()
                    {
                        opened.push(slot);
                    }
                });
                hold_opened(&opened, generators, f);
            }),
            None => f(),
        };
        match self.slot(index) {
            // A callback's view, lent as the view of a step: calls that need the whole world
            // wait for the owner's next point that has it.
            Some(slot) => hold_slot(&slot, world, false, generators, &mut f),
            None => f(),
        }
    }
}

/// Runs `f` while this thread holds `world` for `slot`.
fn hold_slot(
    slot: &WorldSlot,
    world: &mut dyn World,
    whole: bool,
    generators: bool,
    f: &mut dyn FnMut(),
) {
    if generators {
        slot.handover.hold_for_generators(world, whole, f);
    } else {
        slot.handover.hold(world, whole, f);
    }
}

/// Runs `f` while this thread holds the worlds of `slots`, which it opened and reaches only
/// through their slots now ([`hybrid_handover::Slot::opened_here`]): the waits inside `f`
/// lend them to the threads that wait for them (H).
fn hold_opened(slots: &[std::sync::Arc<WorldSlot>], generators: bool, f: &mut dyn FnMut()) {
    let Some((first, rest)) = slots.split_first() else {
        return f();
    };
    let held = first.handover.call(true, |world, whole| {
        hold_slot(first, world, whole, generators, &mut || {
            hold_opened(rest, generators, f);
        });
    });
    if held.is_err() {
        hold_opened(rest, generators, f);
    }
}
