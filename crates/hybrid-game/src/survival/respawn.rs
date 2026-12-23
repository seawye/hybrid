//! Where players respawn: at their bed or respawn anchor (`ServerPlayer.findRespawnAndUseSpawnBlock`),
//! at a forced respawn position, or scattered around the world spawn (`PlayerSpawnFinder`), and
//! where a new world's spawn is (`PlayerSpawnFinder.getSpawnPosInChunk`).

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{Game, MobActions, PortalActions};

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{Aabb, BlockPos, ChunkPos, Vec3};
use hybrid_chunk::HeightmapKind;
use hybrid_config::GameMode;
use hybrid_data::block::property::CHARGES;
use hybrid_data::block::{BlockState, ids};
use hybrid_world::entity::Dimensions;

use crate::block::bed;
use crate::state::Level;
use crate::survival::player::RespawnConfig;

fn player_dims() -> Dimensions {
    Dimensions::of(hybrid_data::entity::ids::PLAYER)
}

/// `RespawnPosAngle.calculateLookAtYaw`: the yaw from `position` towards the block.
fn look_at_yaw(position: Vec3, block: BlockPos) -> f32 {
    let look = Vec3::new(
        f64::from(block.x) + 0.5 - position.x,
        f64::from(block.y) - position.y,
        f64::from(block.z) + 0.5 - position.z,
    )
    .normalize();
    hybrid_base::math::wrap_degrees_f((Game::atan2_deg(look.z, look.x) - 90.0) as f32)
}

/// Loads the chunks within `radius` blocks of `pos` (Vanilla reads them, which loads them).
fn load_around(level: &mut Level, pos: BlockPos, radius: i32) {
    for cx in (pos.x - radius) >> 4..=(pos.x + radius) >> 4 {
        for cz in (pos.z - radius) >> 4..=(pos.z + radius) >> 4 {
            level.load_chunk(ChunkPos::new(cx, cz));
        }
    }
}

/// `ServerPlayer.findRespawnAndUseSpawnBlock(level, config, consumeSpawnBlock)`: the position,
/// yaw and pitch at a charged anchor (one charge used when `consume`), a bed that allows
/// setting the spawn here, or a free forced position; `None` when the block is gone.
pub fn find_respawn_and_use_spawn_block(
    level: &mut Level,
    config: &RespawnConfig,
    consume: bool,
) -> Option<(Vec3, f32, f32)> {
    load_around(level, config.pos, RESPAWN_RADIUS);
    let found = find_respawn(level, config);
    if consume && found.is_some() {
        use_anchor_charge(level, config);
    }
    found
}

/// Uses a charge of the anchor that gave the position of `config`: a charged one that is not
/// forced; beds and forced positions use nothing.
pub fn use_anchor_charge(level: &mut Level, config: &RespawnConfig) {
    let state = level.block(config.pos);
    let charges = state.get(CHARGES).unwrap_or(0);
    if !config.forced && state.block() == ids::RESPAWN_ANCHOR && charges > 0 {
        level.set_block_and_update(config.pos, state.set(CHARGES, charges - 1));
    }
}

/// Whether the position [`find_respawn`] found for `config` is at its bed, and whether at its
/// respawn anchor.
pub fn respawn_block(level: &Level, config: &RespawnConfig) -> (bool, bool) {
    let state = level.block(config.pos);
    (bed::is_bed(state), state.block() == ids::RESPAWN_ANCHOR)
}

/// The blocks around a respawn point its search reads (and loads).
const RESPAWN_RADIUS: i32 = 2;

/// Whether the chunks [`find_respawn`] reads around `pos` are loaded: then it reads them as
/// [`find_respawn_and_use_spawn_block`] does without loading any.
pub fn respawn_chunks_loaded(level: &Level, pos: BlockPos) -> bool {
    ((pos.x - RESPAWN_RADIUS) >> 4..=(pos.x + RESPAWN_RADIUS) >> 4).all(|cx| {
        ((pos.z - RESPAWN_RADIUS) >> 4..=(pos.z + RESPAWN_RADIUS) >> 4)
            .all(|cz| level.chunks.is_accessible(ChunkPos::new(cx, cz)))
    })
}

/// [`find_respawn_and_use_spawn_block`] without using a charge, on the loaded chunks.
pub fn find_respawn(level: &Level, config: &RespawnConfig) -> Option<(Vec3, f32, f32)> {
    let pos = config.pos;
    let state = level.block(pos);
    let forced = config.forced;
    if state.block() == ids::RESPAWN_ANCHOR
        && (forced || state.get(CHARGES).unwrap_or(0) > 0)
        && bed::respawn_anchor_works(level, pos)
    {
        let stand = bed::anchor_stand_up_position(level, pos, player_dims());
        return stand.map(|p| (p, look_at_yaw(p, pos), 0.0));
    }
    if bed::is_bed(state)
        && bed::bed_rule(level, state, pos)
            .can_set_spawn
            .test(bed::is_dark_outside(level))
    {
        return bed::stand_up_position(
            level,
            pos,
            bed::facing(state),
            config.yaw,
            player_dims(),
            true,
        )
        .map(|p| (p, look_at_yaw(p, pos), 0.0));
    }
    if !forced {
        return None;
    }
    // `Block.isPossibleToRespawnInThis`: not solid and no liquid; banners, signs and
    // pressure plates always (they override it).
    let free = |s: BlockState| {
        use hybrid_data::block::BlockKind as K;
        matches!(
            s.block().info().kind,
            K::BannerBlock
                | K::WallBannerBlock
                | K::StandingSignBlock
                | K::WallSignBlock
                | K::CeilingHangingSignBlock
                | K::WallHangingSignBlock
                | K::PressurePlateBlock
                | K::WeightedPressurePlateBlock
        ) || (!crate::block_types::is_solid(s) && !crate::block::is_liquid(s))
    };
    (free(state) && free(level.block(pos.offset(0, 1, 0)))).then(|| {
        (
            Vec3::new(
                f64::from(pos.x) + 0.5,
                f64::from(pos.y) + 0.1,
                f64::from(pos.z) + 0.5,
            ),
            config.yaw,
            config.pitch,
        )
    })
}

/// `PlayerSpawnFinder.noCollisionNoLiquid`: a player fits at the block's bottom centre without
/// touching blocks or liquids.
fn no_collision_no_liquid(level: &Level, pos: BlockPos) -> bool {
    let dims = player_dims();
    let half = f64::from(dims.width) / 2.0;
    let (x, y, z) = (
        f64::from(pos.x) + 0.5,
        f64::from(pos.y),
        f64::from(pos.z) + 0.5,
    );
    let aabb = Aabb::new(
        x - half,
        y,
        z - half,
        x + half,
        y + f64::from(dims.height),
        z + half,
    );
    let mut scratch = Vec::new();
    if !crate::physics::no_collision(&level.view(), &aabb, &mut scratch) {
        return false;
    }
    let floor = |v: f64| hybrid_base::math::floor(v);
    for by in floor(aabb.min_y)..=floor(aabb.max_y - 1.0e-7) {
        for bz in floor(aabb.min_z)..=floor(aabb.max_z - 1.0e-7) {
            for bx in floor(aabb.min_x)..=floor(aabb.max_x - 1.0e-7) {
                if !level.fluid(BlockPos::new(bx, by, bz)).is_empty() {
                    return false;
                }
            }
        }
    }
    true
}

/// `Block.isFaceFull(collisionShape, UP)`.
fn top_face_full(state: BlockState) -> bool {
    if state.has(hybrid_data::block::flags::COLLISION_FULL_BLOCK) {
        return true;
    }
    state
        .collision_shape()
        .iter()
        .any(|b| b[4] >= 1.0 && b[0] <= 0.0 && b[3] >= 1.0 && b[2] <= 0.0 && b[5] >= 1.0)
}

/// `PlayerSpawnFinder.getLevelRespawnPos`: the block above the highest full top face of the
/// column, unless the column is under water or the top is a fluid.
fn level_respawn_pos(level: &Level, x: i32, z: i32, spawn_height: i32) -> Option<BlockPos> {
    // `ChunkAccess.getHeight`: the highest block of the heightmap, one below its first free one.
    let height = |kind| Game::height_at(level, kind, x, z) - 1;
    let top = if level.spawner_env.env.has_ceiling {
        spawn_height
    } else {
        height(HeightmapKind::MotionBlocking)
    };
    if top < level.min_y() {
        return None;
    }
    let surface = height(HeightmapKind::WorldSurface);
    if surface <= top && surface > height(HeightmapKind::OceanFloor) {
        return None;
    }
    let mut y = top + 1;
    while y >= level.min_y() {
        let pos = BlockPos::new(x, y, z);
        let state = level.block(pos);
        if !state.fluid_state().is_empty() {
            return None;
        }
        if top_face_full(state) {
            return Some(pos.offset(0, 1, 0));
        }
        y -= 1;
    }
    None
}

/// `PlayerSpawnFinder.getSpawnPosInChunk`: the first column of the chunk with a respawn
/// position (`x`, then `z`).
pub fn spawn_pos_in_chunk(
    level: &mut Level,
    chunk: ChunkPos,
    spawn_height: i32,
) -> Option<BlockPos> {
    level.load_chunk(chunk);
    for x in chunk.min_block_x()..chunk.min_block_x() + 16 {
        for z in chunk.min_block_z()..chunk.min_block_z() + 16 {
            if let Some(pos) = level_respawn_pos(level, x, z, spawn_height) {
                return Some(pos);
            }
        }
    }
    None
}

/// `PlayerSpawnFinder.fixupSpawnHeight`: up out of blocks, then down onto the ground.
fn fixup_spawn_height(level: &Level, spawn: BlockPos) -> Vec3 {
    let mut pos = spawn;
    while !no_collision_no_liquid(level, pos) && pos.y < level.max_y() {
        pos = pos.offset(0, 1, 0);
    }
    pos = pos.offset(0, -1, 0);
    while no_collision_no_liquid(level, pos) && pos.y > level.min_y() {
        pos = pos.offset(0, -1, 0);
    }
    pos = pos.offset(0, 1, 0);
    Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y),
        f64::from(pos.z) + 0.5,
    )
}

/// How far (in chunks) from the suggestion the spawn search loads chunks it needs; candidates
/// further out (respawn radii above 32) are only tried where their chunk is loaded.
const SEARCH_LOAD_CHUNKS: i32 = 2;

/// `PlayerSpawnFinder.findSpawn(level, suggestion)` with the `respawn_radius` rule: a random
/// free column within the radius (clamped to the world border); with the server's default
/// game mode (`default_mode`) spectator the suggestion as it is, adventure or when no column
/// is free the suggestion on the ground.
pub fn find_spawn(
    level: &mut Level,
    suggestion: BlockPos,
    respawn_radius: i32,
    default_mode: Option<GameMode>,
) -> Vec3 {
    load_around(level, suggestion, 0);
    match default_mode {
        Some(GameMode::Spectator) => {
            return Vec3::new(
                f64::from(suggestion.x) + 0.5,
                f64::from(suggestion.y),
                f64::from(suggestion.z) + 0.5,
            );
        }
        Some(GameMode::Adventure) => return fixup_spawn_height(level, suggestion),
        _ => {}
    }
    let mut radius = respawn_radius.max(0);
    let to_border = hybrid_base::math::floor(
        level
            .border
            .distance_to_border(f64::from(suggestion.x), f64::from(suggestion.z)),
    );
    if to_border < radius {
        radius = to_border;
    }
    if to_border <= 1 {
        radius = 1;
    }
    let side = i64::from(radius) * 2 + 1;
    let count = i32::try_from((side * side).min(1024)).unwrap_or(1024);
    let coprime = if count <= 16 { count - 1 } else { 17 };
    // PlayerSpawnFinder's independent random, seeded in parity runs like ParityHooks.spawnRandom.
    let seed = level.seeds.parity_spawn_seed().unwrap_or_else(|| {
        hybrid_platform::time::wall()
            .duration_since(hybrid_platform::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as i64)
    });
    let offset = LegacyRandom::new(seed).next_int_bounded(count);
    let width = radius * 2 + 1;
    let center = suggestion.chunk();
    for index in 0..count {
        let value = (offset + coprime * index) % count;
        let x = suggestion.x + value % width - radius;
        let z = suggestion.z + value / width - radius;
        let chunk = BlockPos::new(x, 0, z).chunk();
        if (chunk.x - center.x).abs() <= SEARCH_LOAD_CHUNKS
            && (chunk.z - center.z).abs() <= SEARCH_LOAD_CHUNKS
        {
            level.load_chunk(chunk);
        } else if !level.is_loaded(BlockPos::new(x, level.min_y(), z)) {
            continue;
        }
        if let Some(pos) = level_respawn_pos(level, x, z, 64)
            && no_collision_no_liquid(level, pos)
        {
            return Vec3::new(
                f64::from(pos.x) + 0.5,
                f64::from(pos.y),
                f64::from(pos.z) + 0.5,
            );
        }
    }
    fixup_spawn_height(level, suggestion)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_chunk::slots::{ChunkGenerator, ChunkStatus, FlatGenerator, Neighbours};

    /// The flat world (grass at Y -61) with an oak canopy over columns 0..=2, 0..=2 two blocks
    /// above the grass (`-60`, `-59` free, as under a tree at the world spawn), and column
    /// 5, 5 topped by stone at 63 and a poppy at 64. It fills the heightmaps Vanilla keeps (the
    /// test block facts know no motion blocking blocks).
    struct CanopyGenerator(FlatGenerator);

    impl ChunkGenerator for CanopyGenerator {
        fn new_chunk(&self, pos: ChunkPos) -> hybrid_chunk::ProtoChunk {
            let mut chunk = self.0.new_chunk(pos);
            let first_free = |chunk: &mut hybrid_chunk::ProtoChunk, x: u32, z: u32, y: i32| {
                for kind in [HeightmapKind::MotionBlocking, HeightmapKind::OceanFloor] {
                    if let Some(map) = chunk.chunk.heightmaps_mut().get_mut(kind) {
                        map.set(x, z, (y + 64).cast_unsigned());
                    }
                }
            };
            for x in 0..16 {
                for z in 0..16 {
                    first_free(&mut chunk, x, z, -60);
                }
            }
            if pos != ChunkPos::new(0, 0) {
                return chunk;
            }
            for x in 0..=2 {
                for z in 0..=2 {
                    for y in -58..=-57 {
                        chunk
                            .chunk
                            .set_block(x, y, z, ids::OAK_LEAVES.default_state().0);
                    }
                    first_free(&mut chunk, x, z, -56);
                }
            }
            chunk
                .chunk
                .set_block(5, 63, 5, ids::STONE.default_state().0);
            chunk
                .chunk
                .set_block(5, 64, 5, ids::POPPY.default_state().0);
            first_free(&mut chunk, 5, 5, 64);
            chunk
        }

        fn generate(
            &self,
            status: ChunkStatus,
            targets: &mut [hybrid_chunk::ProtoChunk],
            n: &mut Neighbours<'_>,
        ) {
            self.0.generate(status, targets, n);
        }
    }

    fn canopy_level() -> Level {
        crate::level::tests::level_with(crate::block::Behaviours::vanilla(), |info| {
            std::sync::Arc::new(CanopyGenerator(FlatGenerator::classic(info)))
        })
    }

    /// `PlayerSpawnFinder`: a column's respawn position is above its highest full top face of
    /// `MOTION_BLOCKING` (leaves count), so Vanilla puts the player on the canopy; only
    /// adventure mode's `fixupSpawnHeight` keeps the free space under it, spectator mode the
    /// suggestion as it is.
    #[test]
    fn spawn_under_a_canopy_lands_like_vanilla() {
        let mut level = canopy_level();
        let under = BlockPos::new(1, -60, 1);
        let on_top = Vec3::new(1.5, -56.0, 1.5);
        assert_eq!(find_spawn(&mut level, under, 0, None), on_top);
        assert_eq!(
            find_spawn(&mut level, under, 0, Some(GameMode::Survival)),
            on_top
        );
        assert_eq!(
            find_spawn(&mut level, under, 0, Some(GameMode::Adventure)),
            Vec3::new(1.5, -60.0, 1.5)
        );
        let in_leaves = BlockPos::new(1, -58, 1);
        assert_eq!(
            find_spawn(&mut level, in_leaves, 0, Some(GameMode::Spectator)),
            Vec3::new(1.5, -58.0, 1.5)
        );
    }

    /// `getLevelRespawnPos` in a dimension with a ceiling compares `ChunkAccess.getHeight`
    /// (the highest block, not the first free one) with the spawn height: a column whose
    /// highest block is a flower at the spawn height above a lower floor has no position.
    #[test]
    fn ceiling_column_topped_at_spawn_height_has_no_position() {
        let mut level = canopy_level();
        level.spawner_env.env.has_ceiling = true;
        assert_eq!(level_respawn_pos(&level, 5, 5, 64), None);
        assert_eq!(
            level_respawn_pos(&level, 8, 8, 64),
            Some(BlockPos::new(8, -60, 8))
        );
    }
}
