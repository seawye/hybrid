//! The parts of the server-wide state that have no logic of their own here: who is online
//! ([`Roster`]), the game state all worlds share ([`WorldState`]) and the tick rate
//! ([`Ticking`]). Each names the one owner that changes it; everything else reads it.

use std::sync::Arc;

use hybrid_game::player::ChatSettings;
use hybrid_world::entity::NetworkIds;

use crate::access::Access;
use crate::clock::Clock;
use crate::player_list::PlayerList;

/// Who is online and may join, and how they chat. Owner: login and the player handling.
#[derive(Debug)]
pub struct Roster {
    /// Online players.
    pub players: PlayerList,
    /// Operators and whitelist.
    pub access: Access,
    /// Network entity ids of all worlds.
    pub network_ids: Arc<NetworkIds>,
    /// Secure chat and spam settings.
    pub chat: ChatSettings,
    /// Network ids of the chat types.
    pub chat_types: ChatTypes,
    /// Whether names belong to Minecraft accounts: `online-mode`, or a proxy whose players
    /// are checked (`proxy.online-mode`).
    pub online_mode: bool,
    /// Account names in commands of players without operator rights.
    pub lookups: hybrid_net::profiles::PlayerLookup,
    /// `force-gamemode`.
    pub force_game_mode: bool,
}

/// The game state all worlds share. Owner: the level and world handling.
#[derive(Debug)]
pub struct WorldState {
    /// Game time, the main world's clocks, game rules and weather, the survival registries.
    pub level: crate::level::LevelState,
    /// The dimensions; a world's index here is its [`WorldId`](crate::WorldId).
    pub dimensions: crate::dimensions::Dimensions,
    /// The world seed (`/seed`).
    pub seed: i64,
    /// Entries of data-driven registries commands refer to (timelines, world clocks,
    /// enchantments).
    pub registries: std::collections::BTreeMap<String, Vec<String>>,
    /// `storage.extra-data`: where the Nether's and End's own spawn is kept.
    pub extra_data: hybrid_config::ExtraData,
    /// Tool rules, loot tables and item data of the block and item handlers: this server's
    /// current game data (replaced by reloads), [`WorldState::game`].
    pub game_data: GameSlot,
    /// `ClientboundUpdateRecipesPacket` of the loaded recipes, encoded once.
    pub recipes_packet: std::sync::RwLock<Arc<hybrid_protocol::SharedPacket>>,
    /// `StructureTemplateManager`: the structure templates of `generated/` and the data packs.
    pub templates: Arc<hybrid_worldgen::template::StructureTemplateManager>,
    /// `spawn-protection` radius in blocks.
    pub spawn_protection: std::sync::atomic::AtomicI32,
    /// `allow-flight`: nobody is kicked for floating too long.
    pub allow_flight: bool,
}

/// The server clock and the tick rate. Owner: the tick loop.
#[derive(Debug)]
pub struct Ticking {
    /// The monotonic server clock.
    pub clock: Clock,
    /// `/tick`'s state; the server loop reads it once per tick.
    pub tick_rate: std::sync::Mutex<crate::tick_rate::TickRateManager>,
    /// The durations of the last ticks (`/tick query`, `/hybrid tps`).
    pub tick_times: std::sync::Mutex<crate::tick_rate::TickTimes>,
}

impl WorldState {
    /// The current game data (loot tables, recipes, tags), replaced by `/reload`.
    pub fn game(&self) -> Arc<hybrid_gamedata::GameData> {
        Arc::clone(
            &self
                .game_data
                .data
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    /// The game rules, weather, clocks and difficulty of `world`: its own, or the ones all
    /// worlds share. The world's own tick reads them from its level
    /// ([`Level::values`](hybrid_game::level::Level::values)).
    pub fn values(&self, world: crate::WorldId) -> &Arc<hybrid_game::level::WorldValues> {
        self.dimensions
            .own_values(world)
            .unwrap_or_else(|| self.level.values())
    }

    /// Replaces the game data after a reload; each world hands it to its level at the start
    /// of its next tick.
    pub fn set_game(&self, game: Arc<hybrid_gamedata::GameData>) {
        *self
            .game_data
            .data
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = game;
    }
}

impl Ticking {
    /// The tick rate state, locked for one read or change.
    pub fn tick_rate(&self) -> std::sync::MutexGuard<'_, crate::tick_rate::TickRateManager> {
        self.tick_rate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The tick state packets (`ClientboundTickingStatePacket.from`,
    /// `ClientboundTickingStepPacket.from`).
    pub fn packets(
        &self,
    ) -> (
        hybrid_protocol::packets::play::clientbound::TickingState,
        hybrid_protocol::packets::play::clientbound::TickingStep,
    ) {
        use hybrid_protocol::packets::play::clientbound::{TickingState, TickingStep};
        let rate = self.tick_rate();
        (
            TickingState {
                tick_rate: rate.tick_rate(),
                is_frozen: rate.is_frozen(),
            },
            TickingStep {
                tick_steps: i32::try_from(rate.frozen_ticks_to_run()).unwrap_or(i32::MAX),
            },
        )
    }
}

/// Network ids of the chat types in the `minecraft:chat_type` registry the clients received.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChatTypes {
    /// `minecraft:chat`.
    pub chat: i32,
    /// `minecraft:say_command`.
    pub say_command: i32,
    /// `minecraft:msg_command_incoming`.
    pub msg_incoming: i32,
    /// `minecraft:msg_command_outgoing`.
    pub msg_outgoing: i32,
    /// `minecraft:emote_command`.
    pub emote_command: i32,
    /// `minecraft:team_msg_command_incoming`.
    pub team_msg_incoming: i32,
    /// `minecraft:team_msg_command_outgoing`.
    pub team_msg_outgoing: i32,
    /// The raw chat type the server adds outside the `vanilla` profile
    /// ([`RAW_CHAT_TYPE`](hybrid_protocol::chat::RAW_CHAT_TYPE)), for plugin-formatted chat
    /// lines.
    pub raw: Option<i32>,
}

/// A server's game data as [`WorldState::game`] hands it out. The game crate gets it
/// explicitly: each level holds the current data ([`Level::game_data`]), the code that runs
/// outside a level passes it on as an argument.
///
/// [`Level::game_data`]: hybrid_game::level::Level::game_data
#[derive(Debug)]
pub struct GameSlot {
    data: std::sync::RwLock<Arc<hybrid_gamedata::GameData>>,
}

impl GameSlot {
    /// The slot of a server's game data.
    pub fn new(game: Arc<hybrid_gamedata::GameData>) -> Self {
        Self {
            data: std::sync::RwLock::new(game),
        }
    }
}
