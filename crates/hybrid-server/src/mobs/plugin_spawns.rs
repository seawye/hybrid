//! What plugins change of a world's natural spawning (Bukkit's `setSpawnLimit`,
//! `setTicksPerSpawns` and `setSpawnFlags`, not saved) and the world's bonus chest setting
//! (`hasBonusChest`). Without a change the configured caps and intervals apply unchanged.

use hybrid_game::mob::{self, SpawnLimits};

use super::WorldMobs;

/// A world's spawning as plugins changed it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PluginSpawns {
    /// Mob caps by category (`None`: the configured one).
    caps: [Option<i32>; 7],
    /// Ticks between spawn rounds by category (`Some(0)`: none; `None`: the configured ones).
    intervals: [Option<u32>; 7],
    /// Bits of `hybrid_abi::worlds::spawn_flag`.
    flags: u32,
    /// `world_gen_settings.dat`'s `bonus_chest`.
    pub(crate) bonus_chest: bool,
}

/// Both kinds of mobs spawn.
const ALL: u32 =
    hybrid_abi::worlds::spawn_flag::MONSTERS | hybrid_abi::worlds::spawn_flag::ANIMALS;

impl Default for PluginSpawns {
    fn default() -> Self {
        PluginSpawns {
            caps: [None; 7],
            intervals: [None; 7],
            flags: ALL,
            bonus_chest: false,
        }
    }
}

impl PluginSpawns {
    /// The caps with the plugins' changes.
    pub(super) fn limits(&self, mut base: SpawnLimits) -> SpawnLimits {
        for (cap, own) in base.caps.iter_mut().zip(self.caps) {
            if let Some(own) = own {
                *cap = own;
            }
        }
        base
    }

    /// The categories whose spawn round is at `game_time` ([`spawn::due_categories`]) with
    /// the plugins' intervals and spawn flags.
    pub(super) fn due(&self, intervals: [u16; 7], game_time: i64) -> [bool; 7] {
        let mut due = mob::due_categories(intervals, game_time);
        for (i, d) in due.iter_mut().enumerate() {
            match self.intervals[i] {
                Some(0) => *d = false,
                Some(n) => *d = n <= 1 || game_time.rem_euclid(i64::from(n)) == 0,
                None => {}
            }
            let flag = if i == mob::Category::Monster.index() {
                hybrid_abi::worlds::spawn_flag::MONSTERS
            } else {
                hybrid_abi::worlds::spawn_flag::ANIMALS
            };
            *d &= self.flags & flag != 0;
        }
        due
    }
}

impl WorldMobs {
    /// The mob cap of a category (by `spawn::Category::index`).
    pub(crate) fn spawn_limit(&self, category: usize) -> Option<i32> {
        let configured = *self.limits.caps.get(category)?;
        Some(self.plugin.caps[category].unwrap_or(configured))
    }

    /// Sets a plugin's mob cap of a category; `None` goes back to the configured one.
    pub(crate) fn set_spawn_limit(&mut self, category: usize, limit: Option<i32>) -> bool {
        self.plugin
            .caps
            .get_mut(category)
            .map(|c| *c = limit)
            .is_some()
    }

    /// The ticks between spawn rounds of a category (0: off).
    pub(crate) fn ticks_per_spawn(&self, category: usize) -> Option<u32> {
        let configured = u32::from(*self.rule_spawn_intervals.get(category)?);
        Some(self.plugin.intervals[category].unwrap_or(configured))
    }

    /// Sets a plugin's ticks between spawn rounds; `None` goes back to the configured ones.
    pub(crate) fn set_ticks_per_spawn(&mut self, category: usize, ticks: Option<u32>) -> bool {
        self.plugin
            .intervals
            .get_mut(category)
            .map(|c| *c = ticks)
            .is_some()
    }

    /// The `spawn_flag` bits.
    pub(crate) fn spawn_flags(&self) -> u32 {
        self.plugin.flags
    }

    /// Sets the `spawn_flag` bits.
    pub(crate) fn set_spawn_flags(&mut self, flags: u32) {
        self.plugin.flags = flags & ALL;
    }

    /// The world's `max-tnt-per-tick` (`None`: no limit).
    pub(crate) fn max_tnt_per_tick(&self) -> Option<u32> {
        self.rule_settings.max_tnt_per_tick
    }

    /// Sets the world's `max-tnt-per-tick` until the next config reload (Spigot's
    /// `maxTntTicksPerTick`, written by plugins); it applies from the next tick.
    pub(crate) fn set_max_tnt_per_tick(&mut self, limit: Option<u32>) {
        self.rule_settings.max_tnt_per_tick = limit;
        self.settings.max_tnt_per_tick = limit;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_intervals_and_flags_pick_the_due_categories() {
        let mut p = PluginSpawns::default();
        let vanilla = [1, 400, 1, 1, 1, 1, 1];
        assert_eq!(p.due(vanilla, 7), mob::due_categories(vanilla, 7));
        p.intervals[2] = Some(0);
        p.intervals[1] = Some(7);
        let due = p.due(vanilla, 7);
        assert!(due[1] && !due[2] && due[0]);
        p.flags = hybrid_abi::worlds::spawn_flag::ANIMALS;
        let due = p.due(vanilla, 7);
        assert!(!due[0] && due[1] && due[3]);
        p.flags = 0;
        assert_eq!(p.due(vanilla, 7), [false; 7]);
    }
}
