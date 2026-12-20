use hybrid_base::random::LegacyRandom;
use hybrid_world::entity::EntityId;

/// The kind data of a `lightning_bolt` (`LightningBolt`).
#[derive(Clone, Debug, hybrid_macros::CutTracked)]
pub struct LightningData {
    /// Ticks of the current flash left (`life`).
    pub life: i32,
    /// The seed of the bolt's shape on clients (`seed`).
    pub seed: i64,
    /// Flashes left after the current one.
    pub flashes: i32,
    /// Neither fire nor damage (the bolt of a skeleton trap).
    pub visual_only: bool,
    /// The entity's own random (`Entity.random`).
    pub random: LegacyRandom,
    /// `blocksSetOnFire`.
    pub blocks_set_on_fire: i32,
    /// `hitEntities`: every entity a flash struck.
    pub hit_entities: Vec<EntityId>,
    /// `cause`: the player whose Channeling summoned the bolt.
    pub cause: Option<EntityId>,
}

/// What a strike needs to know about the world besides the level.
#[derive(Clone, Copy, Debug)]
pub struct StrikeInput {
    /// The `spawn_mobs` game rule: strikes may be skeleton traps.
    pub spawn_mobs: bool,
    /// `getOverworldClockTime`: the overworld clock's ticks (local difficulty, moon phase).
    pub clock_time: i64,
}
