use crate::item::ItemStack;

/// The block entity of a vault.
#[derive(Clone, Debug, PartialEq)]
pub struct Vault {
    // `VaultConfig`.
    pub loot_table: String,
    pub activation_range: f64,
    pub deactivation_range: f64,
    pub key_item: ItemStack,
    pub override_loot_table_to_display: Option<String>,
    // `VaultServerData`.
    /// `rewardedPlayers`, oldest first.
    pub rewarded_players: Vec<u128>,
    pub state_updating_resumes_at: i64,
    pub items_to_eject: Vec<ItemStack>,
    pub total_ejections_needed: i32,
    pub last_insert_fail: i64,
    pub(crate) server_dirty: bool,
    // `VaultSharedData`.
    pub display_item: ItemStack,
    pub connected_players: Vec<u128>,
    pub connected_particles_range: f64,
    pub(crate) shared_dirty: bool,
}
