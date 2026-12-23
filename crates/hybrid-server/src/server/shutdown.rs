//! Vanilla's `stopServer`: saving everything when the server stops, and handing the players
//! to a new server process for a restart with `restart.keep-players`.

use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use hybrid_protocol::text::style;

use super::{Server, ServerMsg, WorldMsg, Worlds};
use crate::world::WorldId;

/// How long a stop waits for a full disk to take the unsaved records.
const STORAGE_WAIT: hybrid_platform::time::Duration =
    hybrid_platform::time::Duration::from_secs(if cfg!(test) { 2 } else { 30 });

/// How long it waits between two tries.
const RETRY: hybrid_platform::time::Duration = hybrid_platform::time::Duration::from_secs(5);

impl Server {
    /// Vanilla's `stopServer`: save everything with flush, stop the threads, release the world.
    #[cfg(test)]
    pub(super) fn shutdown(self) {
        let _ = self.shutdown_keeping(false);
    }

    /// [`Server::shutdown`] that also returns whether everything was saved: the worlds that
    /// crashed keep their last save. A restart with
    /// `restart.keep-players` (with `may_keep`: not after a crash) detaches the players'
    /// connections instead of kicking them and returns them.
    pub(super) fn shutdown_keeping(
        mut self,
        may_keep: bool,
    ) -> (Option<hybrid_net::handover::Package>, bool) {
        // Saving may take long; the watchdog must not kill the process now.
        self.watch.progress.store(0, Ordering::Relaxed);
        log::info!("{}", style::console(style::WARNING, "Stopping server"));
        self.events.emit(|| crate::ServerEvent::Stopping);
        self.frame.operator.pregen.save(self.frame.operator.dir());
        crate::operator::trim::stop(&self.frame);
        // As at `enable`: the worlds are lent to the plugins' `disable` (between ticks), and
        // go back to their threads before they stop.
        let global = std::sync::Arc::clone(&self.global);
        global
            .plugin
            .plugins
            .disable_all(&mut super::lent::LentWorlds::new(&mut self));
        let message = crate::operator::restart::kick_message(&self.frame).unwrap_or_else(|| {
            hybrid_protocol::text::Component::translatable(
                "multiplayer.disconnect.server_shutdown",
                vec![],
            )
        });
        let package = (may_keep && self.frame.operator.restart.keeps_players())
            .then(|| {
                self.net.as_ref().map(|n| {
                    // First: the Bedrock players' connections end with the Java ones, and they
                    // are sent back to reconnect instead.
                    let bedrock = n.bedrock.as_ref().and_then(|(f, _)| f.hand_over());
                    let mut package = n.network.hand_over(message.clone());
                    if let Some(sockets) = bedrock {
                        package.set_bedrock(sockets);
                    }
                    package
                })
            })
            .flatten();
        if let Some(package) = &package {
            log::info!(
                "Handing {} players to the new server process",
                package.players()
            );
        }
        // Handed-over and kicked by the network alike; Bedrock players still get the message.
        for player in self.global.roster.players.snapshot() {
            player.sink.kick(message.clone());
        }
        // After a panic of the tick loop.
        let all_crashed = self
            .loaded_worlds()
            .iter()
            .all(|id| self.crashed.contains(id));
        if !all_crashed {
            log::info!("Saving players");
            self.players_leave_all();
            log::info!("Saving worlds");
        }
        let level = &self.config.properties.level_name;
        let mut unsaved = Vec::new();
        match std::mem::replace(&mut self.worlds, Worlds::Sequential(Vec::new())) {
            Worlds::Sequential(mut worlds) => {
                for index in 0..worlds.len() {
                    let Some(dimension) = worlds[index].as_ref().map(|w| w.dimension().to_owned())
                    else {
                        continue;
                    };
                    let (global, frame) = (&self.global, &self.frame);
                    if all_crashed {
                        if let Some(world) = &mut worlds[index] {
                            world.abandon(global);
                        }
                        unsaved.push(dimension);
                        continue;
                    }
                    log::info!("Saving chunks for level '{level}'/{dimension}");
                    // Owning every world, as between ticks: the generator jobs its save waits
                    // for and its save events' reads of the other worlds are answered.
                    let stopped = panic::catch_unwind(AssertUnwindSafe(|| {
                        crate::world::idle::run_on(global, &mut worlds, index, |world| {
                            world.stop(global, frame);
                        })
                    }));
                    if stopped.is_err() {
                        unsaved.push(dimension);
                    }
                }
            }
            Worlds::Parallel(threads) => {
                for (index, thread) in threads.iter().enumerate() {
                    let Some(thread) = thread else {
                        continue;
                    };
                    let dimension = u16::try_from(index)
                        .ok()
                        .and_then(|i| self.global.world.dimensions.name(WorldId(i)))
                        .unwrap_or("?");
                    if !all_crashed {
                        log::info!("Saving chunks for level '{level}'/{dimension}");
                    }
                    let save = !all_crashed;
                    let _ = thread.sender.send(WorldMsg::Stop { save });
                }
                for (index, thread) in threads.into_iter().enumerate() {
                    if let Some(thread) = thread
                        && (thread.handle.join().is_err() || all_crashed)
                    {
                        let name = u16::try_from(index)
                            .ok()
                            .and_then(|i| self.global.world.dimensions.name(WorldId(i)));
                        unsaved.push(name.unwrap_or("?").to_owned());
                    }
                }
            }
        }
        // The running session ends once no world records into it any more.
        self.global.diagnostics.session.stop();
        self.global.systems.game.save(&self.global.world.level);
        self.global.world.level.save();
        self.global.world.level.writer().flush();
        let saved = self.end_saves(unsaved.is_empty());
        // After the last player save: a store a plugin provides answers until here.
        self.player_store.close();
        self.io.shutdown();
        if saved {
            log::info!(
                "{}",
                style::console(style::SUCCESS, "All dimensions are saved")
            );
        } else {
            // Not after the joint save: a world that crashed keeps all at the last one.
            let left = self.global.world.level.writer().health().unsaved();
            log::error!(
                "NOT EVERYTHING IS SAVED. What is missing below has its last saved version at \
                 the next start.{}{left}",
                if unsaved.is_empty() {
                    String::new()
                } else {
                    let journal = self.global.world.level.writer().journal().is_some();
                    format!(
                        " Not saved after a crash: {}{}",
                        unsaved.join(", "),
                        if journal {
                            ", and with it the last changes of all worlds and players"
                        } else {
                            ", and the players in it"
                        }
                    )
                }
            );
        }
        if let Some(backup) = self.backup.take()
            && !backup.is_finished()
        {
            log::info!("Waiting for the running backup to finish");
            self.frame.operator.backups.stop_upload();
            let _ = backup.join();
        }
        if let Some(net) = self.net.take() {
            net.shutdown();
        }
        self.compute.scheduler().shutdown();
        if let Some(watchdog) = self.watchdog.take() {
            watchdog.stop();
        }
        (package, saved)
    }

    /// [`Self::write_the_rest`], then answers the saves that still wait. Whether every world
    /// (`complete`: none is missing) and player is saved.
    fn end_saves(&mut self, complete: bool) -> bool {
        let complete = complete && self.crashed.is_empty();
        let saved = self.write_the_rest(complete) && complete;
        self.waiting_saves.answer(saved);
        saved
    }

    /// The end of the last save: publishes the worlds and players (`complete`: every world
    /// saved) and waits for a while until storage took everything, trying again every second.
    /// Returns whether it did; what is missing is in the storage health.
    fn write_the_rest(&self, complete: bool) -> bool {
        let writer = self.global.world.level.writer();
        let health = writer.health();
        health.stop();
        self.tell_unsaved();
        let joint = match writer.journal() {
            None => false,
            Some(j) if complete && self.crashed.is_empty() && !j.in_transit() => true,
            Some(_) => {
                log::error!(
                    "The state of a player or world is missing: all of them keep the last common \
                     save"
                );
                health.wait_written(STORAGE_WAIT);
                return false;
            }
        };
        let deadline = hybrid_platform::time::now() + STORAGE_WAIT;
        loop {
            let published = !joint || writer.publish_now();
            let left = deadline.saturating_duration_since(hybrid_platform::time::now());
            if published && health.unwritten() == 0 {
                return true;
            }
            if left.is_zero() || !health.worth_waiting() {
                return false;
            }
            health.wait_written(left.min(RETRY));
        }
    }

    /// `PlayerList.removeAll` before any world saves: the players of every world leave
    /// ([`crate::world::ServerWorld::leave_all`]), then the requests their leaves sent to other
    /// worlds run (the ender pearls a player owns in another world go to its data from there).
    /// In parallel mode those requests are queued on the world threads ahead of their `Stop`;
    /// in sequential mode they come through the server's channel and run here.
    fn players_leave_all(&mut self) {
        let (global, frame) = (Arc::clone(&self.global), Arc::clone(&self.frame));
        match &mut self.worlds {
            Worlds::Sequential(_) => self.sequential_leave_all(),
            Worlds::Parallel(threads) => {
                let (done, finished) = std::sync::mpsc::channel::<()>();
                let mut sent = 0;
                for thread in threads.iter().flatten() {
                    let (global, frame, done) =
                        (Arc::clone(&global), Arc::clone(&frame), done.clone());
                    let task: crate::world::WorldTask = Box::new(move |world| {
                        world.leave_all(&global, &frame);
                        let _ = done.send(());
                    });
                    if thread.sender.send(WorldMsg::Task(task)).is_ok() {
                        sent += 1;
                    }
                }
                drop(done);
                // Every leave has sent its requests before the `Stop` messages go out. A world
                // that crashed drops its task, and with it its sender, so this cannot hang.
                for _ in 0..sent {
                    if finished.recv().is_err() {
                        break;
                    }
                }
            }
        }
    }

    /// [`Server::players_leave_all`] in sequential mode. The queued world tasks run like
    /// between ticks; one of them may bring a traveller into a world that has already been
    /// left (a portal arrival), so the worlds are left again until no task comes (a few
    /// rounds at most: a task queued anew every round would otherwise keep the stop going).
    fn sequential_leave_all(&mut self) {
        const ROUNDS: usize = 4;
        let (global, frame) = (Arc::clone(&self.global), Arc::clone(&self.frame));
        for _ in 0..ROUNDS {
            if let Worlds::Sequential(worlds) = &mut self.worlds {
                for index in 0..worlds.len() {
                    // A world that panics here is saved (or reported unsaved) by its stop.
                    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
                        crate::world::idle::run_on(&global, worlds, index, |world| {
                            world.leave_all(&global, &frame);
                        });
                    }));
                }
            }
            // Only the world tasks are wanted now; the rest would be dropped by the stop.
            let queued: Vec<_> = std::iter::from_fn(|| self.receiver.try_recv().ok()).collect();
            let mut ran = false;
            for msg in queued {
                if let ServerMsg::WorldTask(id, task) = msg {
                    ran = true;
                    let _ = panic::catch_unwind(AssertUnwindSafe(|| self.run_in_world(id, task)));
                }
            }
            if !ran {
                break;
            }
        }
    }
}
