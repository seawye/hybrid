//! A world's part of a measurement (`/hybrid profile`, `/hybrid lag`): the profile it
//! keeps while one runs and hands to the server at the end.

use super::ServerWorld;
use crate::profiler::WorldProfile;

impl ServerWorld {
    /// A tick starts while a measurement runs (or right after one ended): the profile counts
    /// the tick and the level times its blocks; after the end the level's block times move to
    /// the profile, and the level stops timing.
    pub(super) fn begin_profile_tick(&mut self) {
        if !self.profiling {
            self.park_block_timings();
            return;
        }
        let loads = self.level.chunks.sync_loads();
        let relights = self.level.chunks.relights();
        let waste = self.level.chunks.waste();
        self.profile
            .get_or_insert_with(|| {
                let mut profile = WorldProfile::new((loads.count, loads.waited), relights);
                profile.waste_at_start = waste;
                Box::new(profile)
            })
            .begin_tick();
        if self.level.timings.is_none() {
            self.level.timings = Some(Box::default());
        }
    }

    /// The level's block times go to the profile.
    fn park_block_timings(&mut self) {
        if let Some(timings) = self.level.timings.take()
            && let Some(profile) = self.profile.as_deref_mut()
        {
            profile.blocks = *timings;
        }
    }

    /// Takes what this world measured for the last measurement, with its dimension name.
    pub(crate) fn take_profile(&mut self) -> Option<(String, WorldProfile)> {
        self.park_block_timings();
        let mut profile = *self.profile.take()?;
        if let Some(entities) = self.mobs.take_entity_profile() {
            profile.entities = entities;
        }
        let loads = self.level.chunks.sync_loads();
        let (count, waited) = profile.sync_loads_at_start;
        profile.sync_loads = (
            loads.count.saturating_sub(count),
            loads.waited.saturating_sub(waited),
        );
        profile.relights = self
            .level
            .chunks
            .relights()
            .since(profile.relights_at_start);
        profile.waste = self.level.chunks.waste().since(profile.waste_at_start);
        Some((self.dimension.clone(), profile))
    }
}
