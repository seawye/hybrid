//! What the plugin host needs from the server beyond the plugin API.

use hybrid_plugin_host::{ServerHost, WorldTask};

use super::{Services, chunk_state};

impl ServerHost for Services {
    /// Plugin code: on the plugin threads ([`Services::new`]).
    fn spawn_background(&self, job: Box<dyn FnOnce() + Send>) {
        (self.spawn_background)(job);
    }

    fn shutdown(&self, reason: &str) {
        log::error!("Stopping the server: {reason}");
        if let Some(frame) = self.frame.upgrade() {
            frame.stop();
        }
    }

    fn run_on_world(&self, world: u32, task: WorldTask) -> bool {
        self.batches.run(&self.frame, world, task)
    }

    fn plugin_disabled(&self, plugin: &str) {
        if let (Some(global), Some(frame)) = (self.frame.upgrade(), self.frame.upgrade()) {
            chunk_state::plugin_disabled(&*global, &frame, plugin);
            crate::client_views::plugin_disabled(&*global, plugin);
            super::permission_grants::plugin_disabled(&*global, plugin);
            super::structures::plugin_disabled(self, plugin);
            self.stacks.drafts.plugin_disabled(plugin);
            if global
                .parts()
                .systems
                .packs
                .plugin_recipes
                .remove_namespace(plugin)
            {
                global.recipes_changed();
            }
        }
    }

    fn request_chunk(
        &self,
        r: hybrid_plugin_host::ChunkRequest<'_>,
    ) -> Result<(), hybrid_abi::Status> {
        let frame = self
            .frame
            .upgrade()
            .ok_or(hybrid_abi::status::WRONG_PHASE)?;
        let at = (r.x, r.z);
        super::chunk_requests::queue(&frame, r.world, r.plugin, at, r.generate, r.token)
    }

    fn is_operator(&self, player: u128) -> bool {
        self.frame
            .upgrade()
            .is_some_and(|g| g.parts().roster.access.op_level(player).is_some())
    }

    fn player_world(&self, player: u128) -> Option<u32> {
        let global = self.frame.upgrade()?;
        let players = global.parts().roster.players.snapshot();
        players
            .iter()
            .find(|p| p.uuid.0 == player)
            .map(|p| u32::from(p.world.0))
    }
}
