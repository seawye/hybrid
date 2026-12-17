//! `NaturalSpawner.isRightDistanceToPlayerAndSpawnPoint`.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// `isRightDistanceToPlayerAndSpawnPoint`.
pub(super) fn right_distance(
    level: &Level,
    input: &SpawnInput<'_>,
    chunk: ChunkPos,
    pos: BlockPos,
    nearest: f64,
    flags: &SpawnFlags,
    ticking: &mut TickingMemo,
) -> bool {
    if nearest <= 576.0 {
        return false;
    }
    if let Some(spawn) = input.spawn_point {
        let c = Vec3::new(
            f64::from(pos.x) + 0.5,
            f64::from(pos.y),
            f64::from(pos.z) + 0.5,
        );
        let s = Vec3::new(
            f64::from(spawn.x) + 0.5,
            f64::from(spawn.y) + 0.5,
            f64::from(spawn.z) + 0.5,
        );
        if c.distance_to_sqr(s) < 24.0 * 24.0 {
            return false;
        }
    }
    let c = pos.chunk();
    c == chunk
        || flags
            .get(c)
            .unwrap_or_else(|| ticking.get(c, || can_spawn_entities_in_chunk(level, c)))
}
