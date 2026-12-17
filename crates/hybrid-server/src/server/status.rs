//! The status events the server sends every 20 ticks while an embedder listens
//! ([`crate::ServerEvent::Players`], [`crate::ServerEvent::Stats`]).

use super::Server;
use crate::events::ServerStats;

/// The ticks [`ServerStats`] covers.
const WINDOW: usize = 20;

impl Server {
    /// Sends the players (when they changed) and the stats. Reads the tick times the server
    /// records anyway; the worlds count their chunks and entities in their own threads.
    pub(super) fn tell_status(&mut self) {
        let players = self.global.roster.players.snapshot();
        let max = self.global.roster.players.max_players();
        let names = players.into_iter().map(|p| p.name).collect();
        self.players_seen.update(&self.events, names, max);
        let (window, ticks) = {
            let times = self
                .global
                .ticking
                .tick_times
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            (times.window(WINDOW), times.recent_millis(WINDOW))
        };
        let rate = f64::from(self.global.ticking.tick_rate().tick_rate());
        let mut stats = ServerStats {
            tps: window.map_or(0.0, |w| w.tps.min(rate)),
            mspt: window.map_or(0.0, |w| w.mean),
            mspt_max: window.map_or(0.0, |w| w.max),
            ticks,
            players: self.players_seen.online(),
            max_players: max,
            ..ServerStats::default()
        };
        let events = self.events.clone();
        self.gather_worlds(
            |w| {
                let level = w.level();
                (level.chunks.loaded(), level.entities.store.len())
            },
            move |counts| {
                for (chunks, entities) in counts {
                    stats.chunks += chunks;
                    stats.entities += entities;
                }
                events.emit(|| crate::ServerEvent::Stats(stats));
            },
        );
    }
}
