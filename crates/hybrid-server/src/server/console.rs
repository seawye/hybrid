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

    /// An RCON command (`DedicatedServer.runCommand`) or one of the control socket
    /// ([`crate::control`]): run like a console command, its feedback (also of what runs in
    /// other worlds) goes to `reply`.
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

    /// Runs `task` on the overworld now with the other worlds at hand, like Vanilla runs
    /// console input between the ticks with every level: in sequential mode directly, in
    /// parallel mode with the worlds their threads lend meanwhile (no world ticks in the
    /// global phases). Else (no overworld at hand) as a task of the overworld's thread without
    /// them. The task's command takes their levels only while it runs ([`LevelSource`]);
    /// meanwhile the plugin calls of its events reach each of them at once.
    ///
    /// [`LevelSource`]: crate::commands::LevelSource
    pub(super) fn run_on_overworld(
        &mut self,
        task: impl FnOnce(&mut ServerWorld, &dyn crate::commands::LevelSource) + Send + 'static,
    ) {
        let global = Arc::clone(&self.global);
        let mut task = Some(task);
        let mut run = |overworld: &mut ServerWorld, others: &crate::world::idle::IdleWorlds<'_>| {
            if let Some(task) = task.take() {
                crate::world::idle::with_registered(others, || {
                    task(overworld, &crate::world::LentOthers(others, &global));
                });
            }
        };
        match &mut self.worlds {
            Worlds::Sequential(worlds) => {
                // A plugin call into a level the command uses is refused at once, not posted
                // to an owner nobody is.
                let _owned = crate::plugins::own_worlds(&global, worlds.iter().flatten());
                if let Some((Some(overworld), rest)) = worlds.split_first_mut() {
                    let others = crate::world::idle::IdleWorlds::of(
                        std::iter::once(None).chain(rest.iter_mut().map(Option::as_mut)),
                    );
                    run(overworld, &others);
                    return;
                }
            }
            Worlds::Parallel(_) => {
                use hybrid_plugin_host::GlobalWorlds;
                let mut lent = lent::LentWorlds::new(self);
                lent.lend();
                if let Some((overworld, others)) = lent.overworld_and_others() {
                    run(overworld, &others);
                    return;
                }
            }
        }
        if let Some(task) = task {
            self.run_in_world(
                WorldId(0),
                Box::new(move |w: &mut ServerWorld| task(w, &crate::commands::NoOtherLevels)),
            );
        }
    }
}
