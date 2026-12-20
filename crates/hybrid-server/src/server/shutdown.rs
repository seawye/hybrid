//! Vanilla's `stopServer`: saving everything when the server stops, and handing the players
//! to a new server process for a restart with `restart.keep-players`.

use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::Ordering;

use hybrid_protocol::text::style;

use super::{Server, WorldMsg, Worlds};
use crate::world::WorldId;

/// How long a stop waits for a full disk to take the unsaved records.
const STORAGE_WAIT: hybrid_platform::time::Duration =
    hybrid_platform::time::Duration::from_secs(30);

impl Server {
    /// Vanilla's `stopServer`: save everything with flush, stop the threads, release the world.
    #[cfg(test)]
    pub(super) fn shutdown(self) {
        let _ = self.shutdown_keeping(false);
    }

    /// [`Server::shutdown`]; a restart with `restart.keep-players` (with `may_keep`: not after
    /// a crash) detaches the players' connections instead of kicking them and returns them.
    pub(super) fn shutdown_keeping(
        mut self,
        may_keep: bool,
    ) -> Option<hybrid_net::handover::Package> {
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
        log::info!("Saving players");
        log::info!("Saving worlds");
        let level = &self.config.properties.level_name;
        let mut unsaved = Vec::new();
        match self.worlds {
            Worlds::Sequential(mut worlds) => {
                for world in worlds.iter_mut().flatten() {
                    log::info!("Saving chunks for level '{level}'/{}", world.dimension());
                    let (global, frame) = (&self.global, &self.frame);
                    if panic::catch_unwind(AssertUnwindSafe(|| world.stop(global, frame, true)))
                        .is_err()
                    {
                        unsaved.push(world.dimension().to_owned());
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
                    log::info!("Saving chunks for level '{level}'/{dimension}");
                    let _ = thread.sender.send(WorldMsg::Stop { save: true });
                }
                for (index, thread) in threads.into_iter().enumerate() {
                    if let Some(thread) = thread
                        && thread.handle.join().is_err()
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
        self.global.systems.game.save(&self.global.world.level.data);
        self.global.world.level.save();
        self.global.world.level.writer().flush();
        // A full disk: the kept records are retried every second for a while; what is still
        // unwritten then is lost, the files keep their last written version.
        let lost = self
            .global
            .world
            .level
            .writer()
            .health()
            .wait_written(STORAGE_WAIT);
        if lost > 0 {
            log::error!(
                "Storage did not take {lost} unsaved records before the stop: they are lost; \
                 the world keeps their last saved version"
            );
        }
        let writer = self.global.world.level.writer();
        if let Some(j) = writer.journal()
            && (j.in_transit()
                || self.crashed.is_some()
                || !unsaved.is_empty()
                || lost != 0
                || !writer.publish_now())
        {
            unsaved.push("joint player and world save".to_owned());
        }
        // After the last player save: a store a plugin provides answers until here.
        self.player_store.close();
        self.io.shutdown();
        if unsaved.is_empty() {
            log::info!(
                "{}",
                style::console(style::SUCCESS, "All dimensions are saved")
            );
        } else {
            log::error!("Not saved after a crash: {}", unsaved.join(", "));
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
        package
    }
}
