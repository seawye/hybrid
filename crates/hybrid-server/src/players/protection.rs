//! Spawn protection of a world's players (`isUnderSpawnProtection`): the radius a plugin may
//! change at run time (`set_spawn_protection`).

use hybrid_data::names;
use std::sync::atomic::Ordering;

use hybrid_game::level::Level;

use super::{SpawnProtection, WorldPlayers};
use crate::global::Global;

impl WorldPlayers {
    /// Spawn protection of this world for this tick (`isUnderSpawnProtection`).
    pub(super) fn spawn_protection(&self, global: &Global, level: &Level) -> SpawnProtection {
        let spawn = crate::world::effective_spawn(level, self.level.spawn).0;
        let radius = global.world.spawn_protection.load(Ordering::Relaxed);
        SpawnProtection {
            active: self.level.dimension.as_str() == names::dimension::OVERWORLD
                && radius > 0
                && !global.roster.access.ops().is_empty(),
            x: hybrid_base::math::floor(spawn.x),
            z: hybrid_base::math::floor(spawn.z),
            radius,
        }
    }
}
