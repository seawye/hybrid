//! What a new extra world does before it ticks: its spawn, then the chunks of its saved tickets.

use super::{ServerWorld, StartError, prepare_levels};
use crate::global::Global;

/// What a built extra world still does before it ticks: a new world searches its spawn
/// (`MinecraftServer.setInitialSpawn`) and writes it to `level.dat` (and Paper's
/// `level_overrides.dat` in a dimension folder), then the chunks of the
/// saved tickets load (`prepareLevels`).
pub(super) struct WorldPrep {
    pub(super) folder: crate::worlds::WorldFolder,
    /// The spawn its `level.dat` holds; a plugin may have set another since.
    pub(super) saved_spawn: Option<hybrid_game::hooks::Place>,
    pub(super) spawn: Option<NewSpawn>,
}

/// The spawn search of a new extra world.
pub(super) struct NewSpawn {
    /// The flat layers' height (`getSpawnHeight`).
    pub(super) flat_height: Option<i32>,
    /// Whether a plugin generates it (the search starts at chunk 0, 0).
    pub(super) plugin_generator: bool,
    /// Whether its dimension type has a ceiling (`hasCeiling`, a Nether's).
    pub(super) has_ceiling: bool,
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

    /// Runs on the opening thread, which owns the world meanwhile: nobody else can lend it
    /// yet, so the calls of its generator threads on it are declined while the spawn search and
    /// the saved tickets wait for their chunks, instead of waiting for an owner that never comes
    /// ([`hybrid_handover::Refused::Generator`]).
    pub(super) fn run(self, global: &Global, world: &mut ServerWorld) -> Result<(), StartError> {
        let _owned = crate::plugins::own_worlds(global, std::iter::once(&*world));
        let mut saved = self.saved_spawn;
        if let Some(new) = self.spawn {
            let (pos, yaw) = match new.fixed {
                Some(([x, y, z], yaw)) => (hybrid_base::BlockPos::containing(x, y, z), yaw),
                None => (
                    world.search_dimension_spawn(
                        new.has_ceiling,
                        new.flat_height,
                        new.plugin_generator,
                    ),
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
            world
                .level()
                .own_spawn
                .set(Some(hybrid_server_state::level::spawn_place(&spawn)));
            let folder = &self.folder.path;
            self.folder
                .write(|| {
                    if let Some(defaults) = &new.paper_defaults {
                        crate::worlds::write_level_overrides(folder, defaults, &spawn)?;
                    }
                    data.spawn = Some(spawn);
                    data.initialized = true;
                    data.add_brand("hybrid", true);
                    data.write(folder)
                })
                .map_err(|e| StartError::io(folder, &e))?;
            saved = world.level().own_spawn.get();
        }
        self.folder
            .settle(&world.data.writes, global.world.level.writer(), true);
        world.extra_spawn = saved.map(|submitted| {
            Box::new(crate::worlds::ExtraSpawn {
                folder: self.folder,
                submitted,
            })
        });
        prepare_levels(std::slice::from_mut(world));
        Ok(())
    }
}
