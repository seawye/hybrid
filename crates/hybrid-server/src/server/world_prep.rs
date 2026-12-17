//! What a new extra world does before it ticks: its spawn, then the chunks of its saved tickets.

use super::{ServerWorld, StartError, prepare_levels};

/// What a built extra world still does before it ticks: a new world searches its spawn
/// (`MinecraftServer.setInitialSpawn`) and writes it to `level.dat` (and Paper's
/// `level_overrides.dat` in a dimension folder), then the chunks of the
/// saved tickets load (`prepareLevels`).
pub(super) struct WorldPrep {
    pub(super) folder: crate::worlds::WorldFolder,
    pub(super) spawn: Option<NewSpawn>,
}

/// The spawn search of a new extra world.
pub(super) struct NewSpawn {
    /// The flat layers' height (`getSpawnHeight`).
    pub(super) flat_height: Option<i32>,
    /// Whether a plugin generates it (the search starts at chunk 0, 0).
    pub(super) plugin_generator: bool,
    /// The dimension key the spawn is stored for.
    pub(super) key: String,
    /// Its `level.dat`, written with the spawn into `folder`.
    pub(super) level_data: hybrid_storage::level_dat::LevelData,
    /// The spawn its creator gave (position, yaw): taken instead of the search, which
    /// generates chunks (Bukkit's `getFixedSpawnLocation`, #700).
    pub(super) fixed: Option<([f64; 3], f32)>,
    /// A world in a dimension folder: its spawn also goes into Paper's `level_overrides.dat`,
    /// with these entries where the file has none.
    pub(super) paper_defaults: Option<hybrid_nbt::Compound>,
}

impl WorldPrep {
    /// Whether preparing `world` loads chunks.
    pub(super) fn has_work(&self, world: &ServerWorld) -> bool {
        self.spawn.as_ref().is_some_and(|s| s.fixed.is_none()) || world.has_saved_tickets()
    }

    pub(super) fn run(self, world: &mut ServerWorld) -> Result<(), StartError> {
        if let Some(new) = self.spawn {
            let (pos, yaw) = match new.fixed {
                Some(([x, y, z], yaw)) => (hybrid_base::BlockPos::containing(x, y, z), yaw),
                None => (
                    world.search_initial_spawn(new.flat_height, new.plugin_generator),
                    0.0,
                ),
            };
            world.players.level.spawn = (
                hybrid_base::Vec3::new(
                    f64::from(pos.x) + 0.5,
                    f64::from(pos.y),
                    f64::from(pos.z) + 0.5,
                ),
                yaw,
            );
            let mut data = new.level_data;
            let spawn = hybrid_storage::level_dat::Spawn {
                dimension: new.key,
                pos: [pos.x, pos.y, pos.z],
                yaw,
                pitch: 0.0,
            };
            world.level_mut().own_spawn = Some(hybrid_server_state::level::spawn_place(&spawn));
            if let Some(defaults) = &new.paper_defaults {
                crate::worlds::write_level_overrides(&self.folder.path, defaults, &spawn)
                    .map_err(|e| StartError::io(&self.folder.path, &e))?;
            }
            data.spawn = Some(spawn);
            data.initialized = true;
            data.add_brand("hybrid", true);
            data.write(&self.folder.path)
                .map_err(|e| StartError::io(&self.folder.path, &e))?;
        }
        world.extra_spawn = world.level().own_spawn.map(|submitted| {
            Box::new(crate::worlds::ExtraSpawn {
                folder: self.folder,
                submitted,
            })
        });
        prepare_levels(std::slice::from_mut(world));
        Ok(())
    }
}
