//! Starting the raids of players with Bad Omen.

use hybrid_game::level::attributes_center as center;
use hybrid_gamedata::environment::{Discrete, attr};

use super::ServerWorld;
use crate::global::Global;

impl ServerWorld {
    /// `Raids.tick`'s start of pending raids, where `CAN_START_RAID` allows it at the raid's
    /// position.
    pub(super) fn start_pending_raids(&mut self, global: &Global) {
        let pending = self
            .level
            .entities
            .all_players()
            .any(|(_, p)| p.survival.raid_omen.start_raid.is_some());
        if !pending {
            return;
        }
        let constant = crate::mobs::dimension_facts(global, &self.dimension).can_start_raid;
        let mut ents = std::mem::take(&mut self.level.entities);
        let level = &self.level;
        let can_start = |pos: hybrid_base::BlockPos| match level
            .attribute_at(attr::CAN_START_RAID, center(pos))
        {
            Some(Discrete::Bool(b)) => b,
            _ => constant,
        };
        hybrid_game::raid::start_pending_raids(
            &self.level.seeds,
            &mut ents,
            global
                .world
                .level
                .rules()
                .bool(hybrid_game::survival::Rule::RAIDS),
            &can_start,
            global.world.level.difficulty(),
        );
        self.level.entities = ents;
    }
}
