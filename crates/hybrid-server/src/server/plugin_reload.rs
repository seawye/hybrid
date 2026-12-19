//! `hybrid plugins reload` on the server thread (#568): restarts the plugin that hosts the
//! Java plugins (it loads them anew in the background), then enables it in a later tick,
//! rebuilds the command tree without its old commands and answers who asked.

use std::sync::Arc;

use super::{Server, command_limits, lent};
use crate::commands::plugin_manager::{Reply, reload_summary};

/// The running reload: who to answer.
pub(super) struct Pending {
    reply: Reply,
    /// Whether the summary goes to the log as well (a player asked).
    log: bool,
}

impl Server {
    /// Starts reloading the plugins the plugin manager hosts; `reply` gets the summary.
    pub(crate) fn reload_hosted_plugins(&mut self, reply: Reply, log: bool) -> Result<(), String> {
        if self.plugin_reload.is_some() {
            return Err("a reload is running already".into());
        }
        self.hosted_jars_pinned()?;
        let global = Arc::clone(&self.global);
        let id = global
            .plugin
            .plugins
            .plugin_manager()
            .ok_or("no installed plugin hosts plugins that can be reloaded")?;
        log::info!("Reloading the plugins of {id}");
        global
            .plugin
            .plugins
            .restart(&id, &mut lent::LentWorlds::new(self))?;
        self.plugin_reload = Some(Pending { reply, log });
        Ok(())
    }

    /// `plugins.openbukkit.pins` before hosted plugins load from disk: refused when a jar in
    /// `plugins/` is not pinned (the log names it), as at the start.
    pub(crate) fn hosted_jars_pinned(&self) -> Result<(), String> {
        if crate::plugins::bukkit_jars_allowed(
            self.global.plugin.plugins.dir(),
            &self.config.server.openbukkit,
        ) {
            Ok(())
        } else {
            Err("a plugin jar is not in plugins.openbukkit.pins (see the server log)".into())
        }
    }

    /// Per tick after the plugins' global tasks: ends a reload whose loading is done, then
    /// adds the commands plugins registered late.
    pub(super) fn plugin_reload_tick(&mut self) {
        if self.plugin_reload.is_some() {
            let global = Arc::clone(&self.global);
            if let Some(done) = global
                .plugin
                .plugins
                .finish_restart(&mut lent::LentWorlds::new(self))
            {
                self.rebuild_commands();
                let lines = reload_summary(&done, &global.plugin.plugins.list());
                if let Some(pending) = self.plugin_reload.take() {
                    if pending.log {
                        for line in &lines {
                            log::info!("{}", global.edge.console_text(line));
                        }
                    }
                    (pending.reply)(&global, lines);
                }
            }
        }
        // A removed child plugin's commands leave the tree (`hosting.remove_child`).
        if self.global.plugin.plugins.take_commands_rebuild() {
            self.rebuild_commands();
        }
        self.add_late_plugin_commands();
    }

    /// Builds the command tree anew (the restarted plugin's old commands leave it) and sends
    /// it to every player.
    fn rebuild_commands(&self) {
        let mut commands =
            crate::commands::build_dispatcher(command_limits(&self.config), &self.config);
        crate::plugins::command_tree::register_with_host(
            &mut commands,
            &self.global.plugin.plugins.command_trees(),
            &self.global.plugin.plugins,
            hybrid_command_exec::syntax::CommandId::Plugin,
        );
        *self
            .global
            .systems
            .commands
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Arc::new(commands);
        for player in self.global.roster.players.snapshot() {
            crate::commands::permissions_changed(&self.global.parts(), &*self.frame, player.uuid.0);
        }
    }
}
