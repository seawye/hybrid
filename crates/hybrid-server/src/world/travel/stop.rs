//! What a world finishes before it stops (`MinecraftServer.stopServer`), so nothing that is on
//! its way is lost with the stop.

use hybrid_base::ChunkPos;

use crate::global::Global;
use crate::world::ServerWorld;

impl ServerWorld {
    /// Stops the world. With `save`, the travellers still waiting for the chunks of their
    /// destination are placed first (Vanilla teleports them in the tick they enter the portal),
    /// then the players leave like at a disconnect (`PlayerList.removeAll`: their crafting
    /// grid and cursor drop, they and their vehicle are saved) before the world saves.
    pub(crate) fn stop(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        save: bool,
    ) {
        if save {
            self.place_waiting_arrivals(global);
            let players: Vec<_> = self
                .level
                .entities
                .all_players()
                .map(|(id, _)| id)
                .collect();
            for id in players {
                self.players.leave(&mut self.level, global, frame, id, None);
            }
        }
        self.save(true, !save, true);
        if let Some(j) = global.world.level.writer().journal()
            && (!save || self.in_transit() || self.level().chunks.outstanding_writes())
        {
            j.abort();
        }
    }

    /// Loads the chunks the waiting travellers need now and places them.
    fn place_waiting_arrivals(&mut self, global: &Global) {
        let areas: Vec<(ChunkPos, i32)> = self
            .entity_arrivals
            .iter()
            .filter_map(|wait| wait.area)
            .chain(self.arrivals.iter().filter_map(|wait| wait.area))
            .map(|(center, radius, _)| (center, radius))
            .collect();
        for (center, radius) in areas {
            for x in center.x - radius..=center.x + radius {
                for z in center.z - radius..=center.z + radius {
                    self.level.load_chunk(ChunkPos::new(x, z));
                }
            }
        }
        self.place_arrivals(global, &std::sync::Arc::clone(&self.frame));
    }
}
