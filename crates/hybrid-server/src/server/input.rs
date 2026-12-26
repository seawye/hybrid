//! Lend idle worlds to player callbacks before the simulations run in parallel.
use super::{Global, GlobalWorlds, LentWorld, LentWorlds, ServerWorld, Worlds};
use crate::player_list::Uuid;
use crate::world::{TickContext, WorldId, WorldTask};
use hybrid_abi::{Status, status};
use hybrid_plugin_host::api::Subject;
use hybrid_plugin_host::{PlayerWorlds, with_player_worlds};
use std::sync::Arc;

pub(in crate::server) trait Slot {
    fn world(&mut self) -> Option<&mut ServerWorld>;

    /// Whether it has a world now.
    fn has(&self) -> bool;
}

impl Slot for Option<ServerWorld> {
    fn world(&mut self) -> Option<&mut ServerWorld> {
        self.as_mut()
    }

    fn has(&self) -> bool {
        self.is_some()
    }
}

impl Slot for Option<LentWorld> {
    fn world(&mut self) -> Option<&mut ServerWorld> {
        self.as_mut()?.world()
    }

    fn has(&self) -> bool {
        self.as_ref().is_some_and(|lent| lent.world.is_some())
    }
}

pub(in crate::server) struct Others<'a, S> {
    pub(in crate::server) before: &'a mut [S],
    pub(in crate::server) after: &'a mut [S],
    pub(in crate::server) global: &'a Global,
}

impl<S: Slot> PlayerWorlds for Others<'_, S> {
    fn visit(
        &mut self,
        subject: &Subject,
        write: bool,
        visitor: &mut dyn FnMut(&mut dyn hybrid_plugin_host::api::World, bool),
    ) {
        let mut found = None;
        for (i, slot) in self.before.iter_mut().chain(&mut *self.after).enumerate() {
            let Some(world) = slot.world() else { continue };
            if let Subject::Entity(id) = *subject
                && world.entities().player_by_uuid(id.to_u128()).is_some()
            {
                found = Some((i, true));
                break;
            }
            let frame = Arc::clone(world.frame());
            let whole = crate::plugins::PluginWorld(world, &*frame);
            if hybrid_plugin_host::api::Owned::owns(&whole, subject) {
                found = Some((i, false));
                break;
            }
        }
        let Some((at, player)) = found else { return };
        let fires = write || !player;
        let (mut target, mut others) = (None, Vec::new());
        for (i, slot) in self.before.iter_mut().chain(&mut *self.after).enumerate() {
            if i == at {
                target = slot.world();
            } else if fires {
                others.extend(slot.world());
            }
        }
        let Some(world) = target else { return };
        crate::plugins::hold_worlds(self.global, &mut others, false, &mut || {
            if player {
                let hooks = crate::plugins::hooks_of_world(self.global, world.id());
                visitor(&mut hooks.player_view(world.level_mut()), fires);
            } else {
                // Any other subject of a world this thread has whole now (the world, its other
                // entities, its blocks): the whole world answers, as a global callback's lent
                // world does.
                let frame = Arc::clone(world.frame());
                visitor(&mut crate::plugins::PluginWorld(world, &*frame), fires);
            }
        });
    }

    fn has(&self, index: u32) -> bool {
        let Ok(index) = usize::try_from(index) else {
            return false;
        };
        match index.checked_sub(self.before.len() + 1) {
            Some(after) => self.after.get(after).is_some_and(Slot::has),
            None => self.before.get(index).is_some_and(Slot::has),
        }
    }
}

pub(in crate::server) fn visit<S: Slot, R>(
    slots: &mut [S],
    index: usize,
    global: &Global,
    f: impl FnOnce(&mut ServerWorld) -> R,
) -> Option<R> {
    let (before, rest) = slots.split_at_mut_checked(index)?;
    let (slot, after) = rest.split_first_mut()?;
    let world = slot.world()?;
    Some(with_player_worlds(
        &mut Others {
            before,
            after,
            global,
        },
        || f(world),
    ))
}

impl LentWorlds<'_> {
    pub(super) fn visit_world<R>(
        &mut self,
        index: usize,
        f: impl FnOnce(&mut ServerWorld) -> R,
    ) -> Option<R> {
        match &mut self.server.worlds {
            Worlds::Sequential(worlds) => visit(worlds, index, &self.global, f),
            Worlds::Parallel(_) => visit(&mut self.lent, index, &self.global, f),
        }
    }

    /// [`Self::visit_world`] with the server's frame, borrowed instead of shared anew: plugin
    /// calls on one world come here once per call.
    pub(super) fn visit_world_framed<R>(
        &mut self,
        index: usize,
        f: impl FnOnce(&mut ServerWorld, &crate::frame::Frame) -> R,
    ) -> Option<R> {
        let frame = &*self.server.frame;
        match &mut self.server.worlds {
            Worlds::Sequential(worlds) => visit(worlds, index, &self.global, |w| f(w, frame)),
            Worlds::Parallel(_) => visit(&mut self.lent, index, &self.global, |w| f(w, frame)),
        }
    }

    /// The joint input phase: world by world, the joins and the chat messages and commands
    /// ahead of the other packets, then the other packets; after each part the server runs the
    /// plugin events the world queued, with every world lent ([`LentWorlds::run_joint`]).
    /// Only the first `worlds` worlds: the others handle their input as they tick.
    pub(in crate::server) fn input(
        &mut self,
        outboxes: &mut [Vec<(WorldId, WorldTask)>],
        worlds: usize,
    ) {
        self.lend();
        for (index, outbox) in outboxes.iter_mut().enumerate().take(worlds) {
            self.input_part(index, outbox, ServerWorld::shared_input_ahead);
            self.run_joint(index);
            self.input_part(index, outbox, ServerWorld::shared_input_rest);
            self.run_joint(index);
        }
    }

    /// One part of world `index`'s input in the joint input phase.
    fn input_part(
        &mut self,
        index: usize,
        outbox: &mut Vec<(WorldId, WorldTask)>,
        part: fn(&mut ServerWorld, &mut TickContext<'_>),
    ) {
        let global = Arc::clone(&self.global);
        let frame = Arc::clone(&self.server.frame);
        let compute = self.server.compute.clone();
        let tick = self.server.tick_count;
        let deadline = self.server.next_tick;
        let packet_time = global.world.level.game_time();
        let running = global.ticking.tick_rate().runs_normally();
        self.visit_world(index, |world| {
            let mut ctx = TickContext::new(
                world.id(),
                tick,
                packet_time,
                running,
                deadline,
                &compute,
                &global,
                &frame,
                outbox,
            );
            part(world, &mut ctx);
        });
    }

    fn mode_target(&mut self, uuid: u128) -> Option<hybrid_command_exec::select::Target> {
        let index = self.global.roster.players.world_of(Uuid(uuid))?.index();
        let world = self.world(index)?;
        let id = world.entities().player_by_uuid(uuid)?;
        world.entities().player(id)?;
        hybrid_command_exec::local_target(world.entities(), world.id(), id)
    }

    pub(super) fn set_mode(&mut self, uuid: u128, value: &hybrid_abi::Value) -> Result<(), Status> {
        use hybrid_abi::value_tag;
        let to = match value.tag {
            value_tag::INT | value_tag::BOOL => i32::try_from(value.i).ok(),
            value_tag::FLOAT => (0..=3).find(|&v| f64::from(v) == value.f),
            _ => None,
        }
        .and_then(crate::players::game_mode_by_id)
        .ok_or(status::INVALID_ARGUMENT)?;
        let from = self.mode_target(uuid).ok_or(status::NOT_FOUND)?.game_mode;
        if from == to {
            return Ok(());
        }
        let host = self.global.plugin.plugins.clone();
        if !host.global_mode_change(
            self,
            uuid,
            crate::plugins::plugin_game_mode(from),
            crate::plugins::plugin_game_mode(to),
        ) {
            return Err(status::ERROR);
        }
        let target = self.mode_target(uuid).ok_or(status::NOT_FOUND)?;
        if target.game_mode == to {
            return Ok(());
        }
        if target.game_mode != from {
            return Err(status::ERROR);
        }
        let global = Arc::clone(&self.global);
        let world = self.world(target.world.index()).ok_or(status::NOT_FOUND)?;
        let (level, frame) = world.level_and_frame();
        hybrid_command_exec::exec::apply_approved_game_mode(
            level,
            &global.parts(),
            &**frame,
            &target,
            to,
        )
        .then_some(())
        .ok_or(status::ERROR)
    }
}
