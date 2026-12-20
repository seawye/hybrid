use crate::rules::Difficulty;
use crate::state::environment::Environment;
use hybrid_gamedata::spawn_data::{SpawnData, SpawnPotentials};

/// What spawner blocks read of the world's rules and sky this tick (the world sets it before
/// block entities tick).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpawnerEnv {
    /// Sky darkening, weather and the dimension's monster light rules.
    pub env: Environment,
    pub difficulty: Difficulty,
    /// `spawner_blocks_work`.
    pub spawner_blocks_work: bool,
    /// `spawn_mobs`.
    pub spawn_mobs: bool,
    /// `spawn_monsters`.
    pub spawn_monsters: bool,
}

/// `BaseSpawner` of a `SpawnerBlockEntity`.
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct MobSpawner {
    /// `spawnDelay`: ticks until the next attempt, `-1` to draw a new delay first.
    pub spawn_delay: i32,
    pub spawn_potentials: SpawnPotentials,
    pub next_spawn_data: Option<SpawnData>,
    pub min_spawn_delay: i32,
    pub max_spawn_delay: i32,
    pub spawn_count: i32,
    pub max_nearby_entities: i32,
    pub required_player_range: i32,
    pub spawn_range: i32,
}
