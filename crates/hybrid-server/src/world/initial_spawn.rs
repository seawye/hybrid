//! The spawn search of a new world (`MinecraftServer.setInitialSpawn`).

use super::ServerWorld;

impl ServerWorld {
    /// `MinecraftServer.setInitialSpawn`'s search on this (the overworld's) level: the
    /// generator's origin chunk, then the first chunk with a respawn column in a spiral of
    /// 11 × 11 chunks around it. `flat_height` is the flat layers' height. The chunks it
    /// generates are decorated in Vanilla's order in every profile, so the spawn and the
    /// terrain around it are Vanilla's (#554). A world of a plugin generator searches from the
    /// column the plugin chooses, else from chunk 0, 0, as Bukkit's `CustomChunkGenerator`
    /// keeps `ChunkGenerator.getOrigin`.
    pub(crate) fn search_initial_spawn(
        &mut self,
        flat_height: Option<i32>,
        plugin_generator: bool,
    ) -> hybrid_base::BlockPos {
        let ordered = self.level.chunks.set_vanilla_feature_order(true);
        let spawn = self.spiral_spawn_search(flat_height, plugin_generator);
        self.level.chunks.set_vanilla_feature_order(ordered);
        spawn
    }

    /// [`ServerWorld::search_initial_spawn`] of a world before its first tick (the Nether, the
    /// End, a new extra world): the dimension type's ceiling (`hasCeiling`) decides where a
    /// column's search starts, below a Nether's bedrock roof (`getSpawnHeight`).
    pub(crate) fn search_dimension_spawn(
        &mut self,
        has_ceiling: bool,
        flat_height: Option<i32>,
        plugin_generator: bool,
    ) -> hybrid_base::BlockPos {
        self.level.spawner_env.env.has_ceiling = has_ceiling;
        self.search_initial_spawn(flat_height, plugin_generator)
    }

    /// The search of [`ServerWorld::search_initial_spawn`].
    fn spiral_spawn_search(
        &mut self,
        flat_height: Option<i32>,
        plugin_generator: bool,
    ) -> hybrid_base::BlockPos {
        let level = &mut self.level;
        let plugin_origin = plugin_generator
            .then(|| level.chunks.generator_spawn_origin())
            .flatten();
        let (origin, (x, z)) = match (plugin_origin, level.generation.as_ref()) {
            (Some(pos), _) => (pos.chunk(), (pos.x, pos.z)),
            (None, Some(g)) if !plugin_generator => {
                let origin = g.terrain().origin();
                (origin, (origin.min_block_x() + 8, origin.min_block_z() + 8))
            }
            _ => (hybrid_base::ChunkPos::new(0, 0), (8, 8)),
        };
        let min_y = level.min_y();
        let mut height =
            flat_height.map_or(64, |layers| min_y + layers.min(level.max_y() - min_y + 1));
        if height < min_y {
            level.load_chunk(origin);
            height = hybrid_game::portal::height_at(
                level,
                hybrid_chunk::HeightmapKind::WorldSurface,
                x,
                z,
            );
        }
        let mut spawn = hybrid_base::BlockPos::new(x, height, z);
        let (mut dx, mut dz, mut step_x, mut step_z) = (0, 0, 0, -1);
        for _ in 0..121 {
            if (-5..=5).contains(&dx) && (-5..=5).contains(&dz) {
                let chunk = hybrid_base::ChunkPos::new(origin.x + dx, origin.z + dz);
                if let Some(pos) = hybrid_game::survival::spawn_pos_in_chunk(level, chunk, height) {
                    spawn = pos;
                    break;
                }
            }
            if dx == dz || (dx < 0 && dx == -dz) || (dx > 0 && dx == 1 - dz) {
                let old = step_x;
                step_x = -step_z;
                step_z = old;
            }
            dx += step_x;
            dz += step_z;
        }
        spawn
    }
}
