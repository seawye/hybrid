//! `performance.memory.release-when-empty`: what an empty server frees, and when; and
//! `performance.sleep`: when a paused empty server goes to sleep.

use super::Server;
use crate::global::Global;
use crate::world::ServerWorld;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// Ticks after an empty server released its memory until what that freed (also in jobs that
/// were still running) is handed back to the system.
const EMPTY_RELEASE_SETTLE_TICKS: u32 = 100;
/// Ticks after the start until a server nobody joined yet releases its memory the first time
/// (`performance.memory.release-when-empty`): the start's world generation is over by then.
pub(super) const START_RELEASE_TICKS: u64 = 40;
/// Empty ticks (paused ones too) after a server-list ping without a join during which an empty
/// server does not release its memory again: clients refresh the list every few minutes, and
/// every release would make the next ping read the advancements and build the spawn generator
/// again.
const HINT_HOLD_TICKS: u64 = 5 * 60 * 20;

impl Server {
    /// Hands idle compute-pool thread-local buffers back to the allocator after large bursts
    /// (e.g. chunk pregeneration finishing while no players are online).
    pub(crate) fn release_compute_memory(&self) {
        self.compute.release_memory();
    }

    /// A plugin's `Server.setPauseWhenEmptyTime`: `pause-when-empty-seconds` until restart.
    pub(crate) fn set_pause_when_empty(&mut self, seconds: i32) {
        self.config.properties.pause_when_empty_seconds = seconds;
    }

    /// A tick without worlds: while the server is paused (`joins`: players may still join) and
    /// while `hybrid plugins reload` runs, where worlds and joins wait until the hosted
    /// plugins are enabled again, so no player acts while their protection is off (like
    /// Paper, which does not tick during a reload). Console commands and global tasks run.
    pub(super) fn held_tick(&mut self, started: u64, joins: bool) {
        self.global_pre_phase();
        self.run_console_lines();
        self.input_and_plugin_tasks(false);
        // Scheduled tasks run while paused too (a nightly backup of an empty server).
        crate::operator::schedule::tick(self);
        self.tick_updates();
        if joins {
            // A restart scheduled while paused (an update of an empty server) still happens;
            // the empty ticks go on counting while the game time stands.
            crate::operator::restart::tick(self, self.empty_ticks);
            self.joins_this_tick = 0;
            self.accept_joins();
        }
        self.leave_held_tick(started);
    }

    /// Ends a tick that ran no world.
    pub(super) fn leave_held_tick(&mut self, started: u64) {
        let clock = self.global.ticking.clock;
        self.step_save_rounds();
        self.commit_transfers(false);
        if self.global.diagnostics.stats.profiler.is_active() {
            // A profile ends while paused too; the held ticks run no world.
            let spent = Duration::from_nanos(clock.now().saturating_sub(started));
            self.profile_tick(crate::profiler::ServerLaps {
                before: spent,
                worlds: Duration::ZERO,
                after: Duration::ZERO,
                total: spent,
            });
        }
        self.heartbeat.leave();
        self.budget.leave_tick(clock.now().saturating_sub(started));
        self.watch.progress.store(clock.now(), Ordering::Relaxed);
    }

    /// Worlds that do not tick still take their running save rounds (the save when the pause
    /// begins, autosave, `save-all`) from the time left in the tick, so what waits for a
    /// round (backups, exports, copies) goes on and the server thread never waits for the disk.
    fn step_save_rounds(&mut self) {
        let clock = self.global.ticking.clock;
        let left = Duration::from_nanos(self.next_tick.saturating_sub(clock.now()));
        for id in self.loaded_worlds() {
            self.run_in_world(
                id,
                Box::new(move |w: &mut ServerWorld| {
                    w.step_save_round(left, &hybrid_game::level::inline_fork);
                }),
            );
        }
    }

    /// Counts the ticks the server is empty, towards `pause-when-empty-seconds`. Plugins'
    /// chunk work (pregeneration) counts as activity; without plugins it never is.
    pub(super) fn count_empty_tick(&mut self) {
        let plugin_work = self
            .global
            .plugin
            .plugin_chunk_work
            .swap(false, Ordering::Relaxed);
        if self.global.roster.players.count() == 0
            && !self.global.ticking.tick_rate().is_sprinting()
            && !plugin_work
        {
            self.empty_ticks += 1;
        } else {
            self.empty_ticks = 0;
        }
    }

    /// `performance.memory.release-when-empty`: after that time without players (and again
    /// every such interval while the server stays empty; the first time soon after the start
    /// if nobody joined) the worlds free what they can build again, and a little later the
    /// allocator hands the freed memory back to the system.
    pub(super) fn release_memory_when_empty(&mut self) {
        if self.empty_ticks == 0 {
            self.memory_settle_ticks = 0;
            self.last_join_hint = None;
            self.budget.huge_pages().set_idle(false);
            return;
        }
        if self.memory_settle_ticks > 0 {
            self.memory_settle_ticks -= 1;
            if self.memory_settle_ticks == 0 {
                // On this thread: nobody is online to notice, and the workers stay untouched.
                self.budget.release_idle_memory();
            }
        }
        let Some(seconds) = self.config.server.memory.release_when_empty.get() else {
            return;
        };
        // Nobody joined since the start while the server was empty for every tick so far.
        let after_start =
            self.empty_ticks == START_RELEASE_TICKS && self.tick_count < self.empty_ticks;
        if !after_start && !self.empty_ticks.is_multiple_of(u64::from(seconds) * 20) {
            return;
        }
        // Before the release, so what it frees is not filled up to huge pages again; also while
        // pings hold the release back, as nothing a join needs depends on them.
        self.budget.huge_pages().set_idle(true);
        // Counted in empty ticks: the tick count stands while the server is paused, so a ping
        // just before the pause would hold the release back for the whole pause.
        if self
            .last_join_hint
            .is_some_and(|hint| self.empty_ticks.saturating_sub(hint) < HINT_HOLD_TICKS)
        {
            // Someone is watching the server list: keep what a join needs instead of building
            // it again after every ping.
            return;
        }
        log::debug!("Server empty: releasing memory");
        self.global.world.templates.trim();
        self.global.systems.game.release_advancements();
        self.compute.release_memory();
        let keep_generators = self.budget.keeps_rebuildable();
        for id in self.loaded_worlds() {
            self.run_in_world(
                id,
                Box::new(move |w: &mut ServerWorld| w.release_memory(keep_generators)),
            );
        }
        self.memory_settle_ticks = EMPTY_RELEASE_SETTLE_TICKS;
        self.generators_released = !keep_generators;
    }
}

/// How [`Server::run_or_sleep`] ended.
#[derive(Debug)]
pub enum Ended {
    /// The server stopped; the process exit code (0, or `restart.exit-code`, 1 after a crash).
    Exit(u8),
    /// The server went to sleep (`performance.sleep`): it stopped like `/stop` after saving
    /// everything, and its listening socket is still open.
    Sleep(hybrid_net::SleepHandover),
    /// The server stopped for a restart with `restart.keep-players`: the exit code if the
    /// players cannot be handed over, and the package for the new process
    /// ([`hybrid_net::handover::Package::exec`]).
    KeepPlayers(u8, hybrid_net::handover::Package),
}

/// The state of `performance.sleep`.
#[derive(Debug)]
pub(super) struct Sleep {
    /// The embedder can sleep (`ServerBuilder::sleep`) and the server listens.
    supported: bool,
    /// Ticks empty after which the paused server sleeps; `None` never.
    after: Option<u64>,
    /// Taken when the server decided to sleep.
    pub(super) handover: Option<hybrid_net::SleepHandover>,
}

impl Sleep {
    pub(super) fn new(supported: bool) -> Self {
        Self {
            supported,
            after: None,
            handover: None,
        }
    }

    /// Reads `performance.sleep.after` once the plugins are loaded and logs in one line
    /// whether and when the server sleeps, or why not.
    pub(super) fn prepare(&mut self, config: &hybrid_config::Config, global: &Global) {
        // An embedder that cannot sleep (tests, a server without a listener) logs nothing.
        if cfg!(unix) && !self.supported {
            return;
        }
        // WebAssembly (the browser's server) never sleeps: its page stops it instead.
        if cfg!(target_family = "wasm") {
            return;
        }
        let Some(seconds) = config.server.sleep.after.get() else {
            log::info!("Sleep mode: off (performance.sleep.after is disabled)");
            return;
        };
        let plugins = global.plugin.plugins.plugins_keeping_awake();
        if let Some(why) = blocker(config, &plugins) {
            log::info!("Sleep mode: off {why}");
        } else {
            log::info!("Sleep mode: after {} without players", duration(seconds));
            self.after = Some(u64::from(seconds) * 20);
        }
    }
}

/// Why the server never sleeps, for the startup log; `None` when it may. `plugins` are the
/// loaded plugins that keep it awake ([`hybrid_plugin_host::PluginHost::plugins_keeping_awake`]).
fn blocker(config: &hybrid_config::Config, plugins: &[String]) -> Option<String> {
    let p = &config.properties;
    if !cfg!(unix) {
        Some("(it needs Linux or another Unix system)".to_owned())
    } else if p.pause_when_empty_seconds <= 0 {
        // An unpaused empty server ticks on (Vanilla): sleeping would stop its game time.
        Some("because pause-when-empty-seconds is 0 (the empty server keeps ticking)".to_owned())
    } else if p.enable_rcon || p.enable_query {
        Some("while RCON or Query is on".to_owned())
    } else if config.server.bedrock.enabled {
        Some("while the Bedrock frontend is on".to_owned())
    } else if !plugins.is_empty() && !config.server.sleep.with_plugins {
        Some(format!(
            "while plugins are loaded ({}); performance.sleep.with-plugins lets it sleep \
             with them",
            plugins.join(", ")
        ))
    } else {
        None
    }
}

/// `seconds` for the log: "30 min", "2 h", "90 s".
fn duration(seconds: u32) -> String {
    if seconds.is_multiple_of(3600) {
        format!("{} h", seconds / 3600)
    } else if seconds.is_multiple_of(60) {
        format!("{} min", seconds / 60)
    } else {
        format!("{seconds} s")
    }
}

impl Server {
    /// `performance.sleep.after`: a paused server (empty for `pause_ticks` and more) that was
    /// empty long enough stops like `/stop` and keeps its listener for the sleep.
    pub(super) fn sleep_when_paused(&mut self, pause_ticks: u64) {
        let Some(after) = self.sleep.after else {
            return;
        };
        // Checked once a second from the due tick on: a running backup or pregeneration job
        // holds the sleep back until it ended.
        if self.empty_ticks < pause_ticks.max(after) || !self.empty_ticks.is_multiple_of(20) {
            return;
        }
        // Asleep there is no connection to the relay: the tunnel (#673) keeps the server awake.
        // A scheduled restart would be lost in the sleep: it runs first. A plugin's running
        // job (`lifecycle.keep_awake`) holds the sleep back like a backup.
        if self.tunnel().is_some()
            || self.frame.operator.restart.plan().is_some()
            || self.global.plugin.plugins.holds_awake()
            // Only memory holds what is not written yet.
            || self.global.world.level.writer().health().unwritten() > 0
        {
            return;
        }
        if self
            .backup
            .as_ref()
            .is_some_and(|backup| !backup.is_finished())
            || self
                .frame
                .operator
                .pregen
                .list()
                .iter()
                .any(|job| !job.paused.load(Ordering::Relaxed))
        {
            return;
        }
        let mut handover = match self.net.as_ref().map(|net| net.network.sleep_handover()) {
            Some(Ok(handover)) => handover,
            Some(Err(e)) => {
                log::warn!("Cannot go to sleep: {e}");
                self.sleep.after = None;
                return;
            }
            None => return,
        };
        let schedule = std::sync::Arc::clone(&self.config.schedule);
        if !schedule.tasks.is_empty() {
            handover.wake_at = self
                .frame
                .operator
                .schedule
                .wake_at(&schedule, self.frame.operator.dir());
        }
        log::info!(
            "Server empty for {} seconds, going to sleep until a player joins{}",
            self.empty_ticks / 20,
            if handover.wake_at.is_some() {
                " or a scheduled task wakes it"
            } else {
                ""
            }
        );
        self.sleep.handover = Some(handover);
        self.running = false;
    }
}

#[cfg(test)]
#[path = "sleep_tests.rs"]
mod sleep_tests;

#[cfg(test)]
#[path = "pause_tests.rs"]
mod pause_tests;

#[cfg(test)]
#[path = "pregen_tests.rs"]
mod pregen_tests;
