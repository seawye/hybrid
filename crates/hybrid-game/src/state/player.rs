use crate::state::player::connection::Connection;
use hybrid_base::ChunkPos;
use hybrid_config::GameMode;
use hybrid_protocol::packets::common::ChatVisibility;

use crate::state::profile::GameProfile;
/// Which hand is the main hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MainHand {
    /// Left.
    Left,
    /// Right.
    #[default]
    Right,
}

/// What the client reported in `client_information`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientInformation {
    /// Language, e.g. `en_us`.
    pub language: String,
    /// Requested view distance in chunks.
    pub view_distance: u8,
    /// Displayed skin parts (`DATA_PLAYER_MODE_CUSTOMISATION`).
    pub model_customisation: u8,
    /// Main hand (`DATA_PLAYER_MAIN_HAND`).
    pub main_hand: MainHand,
    /// Whether the player may be listed in the server list sample.
    pub allows_listing: bool,
    /// Which chat the player wants to see.
    pub chat_visibility: ChatVisibility,
    /// Whether chat colors are shown.
    pub chat_colors: bool,
    /// Whether text filtering is on.
    pub text_filtering: bool,
    /// Which particles the client shows.
    pub particle_status: hybrid_protocol::packets::common::ParticleStatus,
}

/// The chunks a player has loaded on its client (`ChunkTrackingView`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkView {
    /// Centre chunk.
    pub center: ChunkPos,
    /// Effective view distance in chunks (client's request clamped to the server's).
    pub view_distance: i32,
}

/// The kind data of a player entity (`Dense<PlayerData>`).
#[derive(Debug)]
pub struct PlayerData {
    /// Profile with name and skin.
    pub profile: GameProfile,
    /// Game mode.
    pub game_mode: GameMode,
    /// `previousPlayerGameType`: the game mode before the last change.
    pub previous_game_mode: Option<GameMode>,
    /// Client settings.
    pub client: ClientInformation,
    /// Loaded chunks on the client.
    pub chunk_view: ChunkView,
    /// The connection to the client.
    pub connection: Connection,
    /// Inventory and inventory menu.
    pub inventory: crate::state::inventory::PlayerInventory,
    /// The equipment other players last saw (`detectEquipmentUpdates`), in
    /// [`encode::EQUIPMENT_SLOTS`] order.
    pub last_equipment: [crate::item::ItemStack; 6],
    /// Health, food, air, fire, experience and the combat tracker.
    pub survival: crate::state::survival::player::Survival,
    /// `ServerPlayer.postEffects` (`/posteffect`), saved as `post_effects`.
    pub post_effects: Vec<String>,
    /// Statistics (`ServerStatsCounter`).
    pub stats: crate::stats::StatsCounter,
    /// Advancement progress (`PlayerAdvancements`).
    pub advancements: crate::state::advancements::progress::PlayerAdvancements,
    /// The recipes the player knows (`ServerRecipeBook`).
    pub recipe_book: crate::recipe::book::PlayerRecipeBook,
}
pub(crate) mod admin;
pub(crate) mod chat;
pub(crate) mod chunk_floor;
pub(crate) mod chunks;
pub(crate) mod connection;
pub(crate) mod facts;
pub(crate) mod floating;
pub(crate) mod movement;
pub(crate) mod play;
