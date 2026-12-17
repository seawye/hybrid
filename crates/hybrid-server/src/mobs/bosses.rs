//! A world's bosses: the dragon fight's saved state and the boss bars plugins read and
//! change (`Boss.getBossBar`).

use hybrid_game::boss_bar::BossBar;
use hybrid_game::mob;
use hybrid_world::entity::EntityId;

use super::WorldMobs;

impl WorldMobs {
    /// Delivers dragon events queued outside the entity tick (such as `/kill` on the dragon
    /// before the tick starts), so the fight's block changes and drops happen before chunk
    /// ticks and `ServerChunkCache.tick` broadcast changes.
    pub(crate) fn flush_dragon_events(
        &mut self,
        level: &mut hybrid_game::level::Level,
        survival: &mut crate::survival::WorldSurvival,
        global: &crate::global::Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
    ) {
        let pending = std::mem::take(&mut level.output().dragon_events);
        if !pending.is_empty() {
            self.cx.dragon_events.extend(pending);
            self.apply_actions(level, survival, global, frame, dimension);
            survival.deliver(level, global, frame);
        }
    }

    /// Hands the fight's changed state to its saved data.
    pub(super) fn store_fight(&mut self) {
        if let (Some(fight), Some(data)) = (&mut self.fight, &self.fight_data)
            && fight.take_dirty()
        {
            *data
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(fight.save());
        }
    }

    /// The boss bar an entity has now: the fight's for its dragon, else a wither's once it
    /// ticked.
    pub(crate) fn boss_bar(&self, id: EntityId, uuid: u128) -> Option<&BossBar> {
        if let Some(fight) = &self.fight
            && fight.dragon_uuid == Some(uuid)
        {
            return Some(fight.bar());
        }
        self.cx.boss_bars.get(&id)
    }

    /// The boss bar of an entity for plugins: the fight's for its dragon, else a wither's
    /// (`seed` from `wither::bar_seed`, made as its first tick makes it).
    pub(crate) fn boss_bar_mut(
        &mut self,
        id: EntityId,
        uuid: u128,
        seed: Option<(u128, i32)>,
    ) -> Option<&mut BossBar> {
        if let Some(fight) = &mut self.fight
            && fight.dragon_uuid == Some(uuid)
        {
            return Some(fight.bar_mut());
        }
        seed.map(|seed| mob::plugin_bar(&mut self.cx, id, seed))
    }
}

impl WorldMobs {
    /// The world's dragon fight, for plugins (Bukkit's `DragonBattle`).
    pub(crate) fn fight(&self) -> Option<&hybrid_game::mob::DragonFight> {
        self.fight.as_ref()
    }

    /// Runs a plugin's change on the world's dragon fight with the level (the fight is taken
    /// out of the world meanwhile); `None` without a fight.
    pub(crate) fn with_fight<R>(
        world: &mut crate::world::ServerWorld,
        f: impl FnOnce(&mut hybrid_game::mob::DragonFight, &mut hybrid_game::level::Level) -> R,
    ) -> Option<R> {
        let mut fight = world.mobs.fight.take()?;
        let r = f(&mut fight, world.level_mut());
        world.mobs.fight = Some(fight);
        Some(r)
    }
}
