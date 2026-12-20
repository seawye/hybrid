use crate::item::ItemStack;
use hybrid_gamedata::spawn_data::SpawnData;
use hybrid_gamedata::trial_spawner::TrialConfig;
use hybrid_nbt::Compound;
use hybrid_world::entity::EntityId;

/// A `Holder<TrialSpawnerConfig>`: a registry id or an inline configuration.
#[derive(Clone, Debug, PartialEq)]
pub enum ConfigRef {
    Named(String),
    Inline(Box<TrialConfig>, Compound),
}

/// The block entity of a trial spawner: `TrialSpawner.FullConfig` and `TrialSpawnerStateData`.
#[derive(Clone, Debug, PartialEq)]
pub struct TrialSpawner {
    pub normal_config: ConfigRef,
    pub ominous_config: ConfigRef,
    pub target_cooldown_length: i32,
    pub required_player_range: i32,
    /// `detectedPlayers` (UUIDs), in detection order.
    pub detected_players: Vec<u128>,
    /// `currentMobs`: UUIDs with the entity once it was found.
    pub current_mobs: Vec<(u128, Option<EntityId>)>,
    pub cooldown_ends_at: i64,
    pub next_mob_spawns_at: i64,
    pub total_mobs_spawned: i32,
    pub next_spawn_data: Option<SpawnData>,
    pub ejecting_loot_table: Option<String>,
    /// `displayEntity != null`.
    pub(crate) display: bool,
    /// `isOminous`, from the block state.
    pub(crate) ominous: bool,
    /// `dispensing`: the items to drop when ominous with their weights, rolled once (not
    /// saved).
    pub(crate) dispensing: Option<Vec<(ItemStack, i32)>>,
}
pub(crate) mod ominous {
    use crate::item::ItemStack;

    /// `OminousItemSpawner`: drops its item (or shoots it down when it is a projectile) once its
    /// tick count reaches `spawn_item_after_ticks`, then dies.
    #[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
    pub struct OminousItemSpawner {
        pub item: crate::state::cut::Tracked<ItemStack>,
        pub spawn_item_after_ticks: i64,
        /// `tickCount`.
        pub tick_count: i32,
    }
}
