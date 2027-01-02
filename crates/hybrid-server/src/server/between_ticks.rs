//! Work dispatched by the server while it waits for the next tick.
use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::{Server, ServerMsg, Uuid, lent};

impl Server {
    /// Coalesce command bursts per connection until the server starts draining them.
    pub(super) fn wake_for_commands(&self, arrival: &crate::players::Arrival) {
        let sender = self.sender.clone();
        let uuid = Uuid(arrival.uuid);
        let pending = Arc::new(std::sync::atomic::AtomicBool::new(false));
        arrival.inbound.on_command(move || {
            if !pending.swap(true, Ordering::AcqRel) {
                let _ = sender.send(ServerMsg::Command(uuid, Arc::clone(&pending)));
            }
        });
    }

    /// Handles a message outside the world phase.
    pub(super) fn dispatch(&mut self, msg: ServerMsg) {
        match msg {
            ServerMsg::Stop => self.running = false,
            ServerMsg::Console(_) | ServerMsg::Global(_) => self.global_queue.push_back(msg),
            ServerMsg::WorldTask(id, task) => self.run_in_world(id, task),
            ServerMsg::WorldCrashed(id) => self.world_crashed(id),
            ServerMsg::WorldTicked(id, _) => {
                log::warn!("Unexpected tick completion of world {}", id.0);
            }
            ServerMsg::Arrivals => self.accept_joins(),
            ServerMsg::PluginTasks => self.run_plugin_tasks_between_ticks(),
            ServerMsg::Command(uuid, pending) => {
                pending.store(false, Ordering::Release);
                self.command_between_ticks(uuid);
            }
        }
    }

    /// Runs the plugin tasks waiting to run between ticks, with every world lent to the
    /// exclusive ones; nothing when none wait.
    pub(super) fn run_plugin_tasks_between_ticks(&mut self) {
        if !self.global.plugin.plugins.between_ticks_pending() {
            return;
        }
        let global = Arc::clone(&self.global);
        let mut worlds = lent::LentWorlds::new(self);
        global.plugin.plugins.run_between_ticks(&mut worlds);
        global.roster.players.flush();
    }

    fn command_between_ticks(&mut self, uuid: Uuid) {
        use hybrid_plugin_host::GlobalWorlds;
        // The session recorder drains input on the source world before travel.
        // An early command can move a player before the recorder captures the
        // command, leaving the replay in the previous dimension.
        if self.plugin_reload.is_some() || self.global.diagnostics.session.is_on() {
            return;
        }
        let global = Arc::clone(&self.global);
        let Some(world) = global.roster.players.world_of(uuid) else {
            return;
        };
        {
            let mut worlds = lent::LentWorlds::new(self);
            worlds.lend();
            worlds.command_input(world.index(), uuid.0);
        }
        global.roster.players.flush();
        self.run_plugin_tasks_between_ticks();
    }
}
