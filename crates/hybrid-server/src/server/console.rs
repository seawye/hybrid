//! The server's command entry points: the console, RCON and the control socket. Commands run
//! on the overworld between the ticks.

use std::sync::Arc;

use super::{Server, Worlds, lent};
use crate::commands::RconReply;
use crate::world::{ServerWorld, WorldId};

impl Server {
    /// Vanilla's `handleConsoleInputs` in `tickConnection`: the console commands after the
    /// levels ticked, before the player list, also those that came in during the world phase.
    pub(super) fn run_console_lines(&mut self) {
        for msg in std::mem::take(&mut self.global_queue) {
            match msg {
                super::ServerMsg::Console(line) => self.console_lines.push_back(line),
                other => self.global_queue.push_back(other),
            }
        }
        while let Some(line) = self.console_lines.pop_front() {
            self.run_console_command(&line);
        }
    }

    /// A console command: `hybrid plugin reload <id>` here, everything else (also
    /// `hybrid reload config`) through the command tree on the overworld.
    pub(crate) fn run_console_command(&mut self, line: &str) {
        let command = crate::commands::command_text(line);
        if let Some(id) = command.strip_prefix("hybrid plugin reload ") {
            match self.global.plugin.plugins.reload(id.trim()) {
                Ok(()) => {}
                Err(e) => log::warn!("Reloading plugin {} failed: {e}", id.trim()),
            }
            return;
        }
        let global = Arc::clone(&self.global);
        let line = line.to_owned();
        self.run_on_overworld(move |w, others| {
            crate::commands::run_console_command(w, others, &global.parts(), &line);
        });
    }

    /// An RCON command (`DedicatedServer.runCommand`): run like a console command, its
    /// feedback (also of what runs in other worlds) goes to `reply`.
    pub(crate) fn run_rcon_command(&mut self, line: String, address: String, reply: RconReply) {
        let out = crate::commands::RconOutput::new(address);
        self.run_remote_command(line, out, reply);
    }

    /// An RCON command or one of the control socket ([`crate::control`]): its feedback goes to
    /// `reply`.
    pub(crate) fn run_remote_command(
        &mut self,
        line: String,
        out: crate::commands::RconOutput,
        reply: RconReply,
    ) {
        let global = Arc::clone(&self.global);
        self.run_on_overworld(move |w, others| {
            crate::commands::run_rcon_command(w, others, &global.parts(), &line, out, reply);
        });
    }

    /// Runs `task` on the overworld now with the other worlds' levels at hand, like Vanilla
    /// runs console input between the ticks with every level: in sequential mode directly, in
    /// parallel mode with the worlds their threads lend meanwhile (no world ticks in the
    /// global phases). Else (no overworld at hand) as a task of the overworld's thread without
    /// them.
    pub(super) fn run_on_overworld(
        &mut self,
        task: impl FnOnce(&mut ServerWorld, crate::commands::OtherLevels<'_>) + Send + 'static,
    ) {
        match &mut self.worlds {
            Worlds::Sequential(worlds) => {
                if let Some((Some(overworld), rest)) = worlds.split_first_mut() {
                    let others = std::iter::once(None)
                        .chain(
                            rest.iter_mut()
                                .map(|w| w.as_mut().map(ServerWorld::level_mut)),
                        )
                        .collect();
                    task(overworld, others);
                    return;
                }
            }
            Worlds::Parallel(_) => {
                use hybrid_plugin_host::GlobalWorlds;
                let mut lent = lent::LentWorlds::new(self);
                lent.lend();
                if let Some((overworld, others)) = lent.overworld_and_others() {
                    task(overworld, others);
                    return;
                }
            }
        }
        self.run_in_world(
            WorldId(0),
            Box::new(move |w: &mut ServerWorld| task(w, Vec::new())),
        );
    }
}
