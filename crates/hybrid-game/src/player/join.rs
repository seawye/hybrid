//! The packets of joining and leaving (Vanilla's `PlayerList.placeNewPlayer`, `sendLevelInfo`
//! and `remove`).

use hybrid_base::Vec3;
use hybrid_config::GameMode as ConfigGameMode;
use hybrid_data::names;
use hybrid_protocol::chat::ChatSessionData;
use hybrid_protocol::packets::play::clientbound::{
    ChatSession, GameEvent, GameMode, InitializeBorder, Login, PlayerAbilities, PlayerInfoEntry,
    PlayerInfoRemove, PlayerInfoUpdate, SetDefaultSpawnPosition, SpawnInfo, TickingState,
    TickingStep, info_action,
};
use hybrid_protocol::text::{ClickEvent, Color, Component, HoverEvent, NamedColor};
use hybrid_protocol::types::{
    BlockPos, GameProfile, GlobalPos, Identifier, Property, RawBytes, Uuid,
};

use super::sink::PacketSink;
use super::{GameProfile as Profile, PlayerData};

/// Skin part bit of the hat layer (`PlayerModelPart.HAT`).
const HAT: u8 = 0x40;

/// What the join packets need to know about the server and the player's world.
#[derive(Clone, Debug)]
pub struct LevelInfo {
    /// All dimensions of the server.
    pub levels: Vec<Identifier>,
    /// The world's dimension.
    pub dimension: Identifier,
    /// Network id of the world's dimension type.
    pub dimension_type: i32,
    /// Superflat world.
    pub is_flat: bool,
    /// Sea level.
    pub sea_level: i32,
    /// The world's spawn point and yaw.
    pub spawn: (Vec3, f32),
    /// `max-players`.
    pub max_players: i32,
    /// The world's view distance.
    pub view_distance: i32,
    /// The world's simulation distance.
    pub simulation_distance: i32,
    /// `hardcore`.
    pub hardcore: bool,
    /// Online mode.
    pub online_mode: bool,
}

/// The protocol game mode.
pub fn game_mode(mode: ConfigGameMode) -> GameMode {
    match mode {
        ConfigGameMode::Survival => GameMode::Survival,
        ConfigGameMode::Creative => GameMode::Creative,
        ConfigGameMode::Adventure => GameMode::Adventure,
        ConfigGameMode::Spectator => GameMode::Spectator,
    }
}

/// `ClientboundPlayerAbilitiesPacket` of a player's abilities.
fn abilities(s: &crate::survival::player::Survival) -> PlayerAbilities {
    abilities_packet(&s.abilities, s.flying)
}

/// `ClientboundPlayerAbilitiesPacket` of abilities with the flying state.
pub fn abilities_packet(a: &crate::survival::player::Abilities, flying: bool) -> PlayerAbilities {
    let flags = u8::from(a.invulnerable)
        | u8::from(flying) << 1
        | u8::from(a.mayfly) << 2
        | u8::from(a.instabuild) << 3;
    PlayerAbilities {
        flags,
        flying_speed: a.flying_speed,
        walking_speed: a.walking_speed,
    }
}

/// `ServerPlayer.setGameMode`: changes the game mode and sends abilities, the game event and
/// abilities again; `broadcast_tab_list` runs where Vanilla broadcasts the tab list update.
/// `near_ground`: [`in_range_of_ground`] of the player. Returns `false` when the player already
/// is in that mode.
pub fn set_game_mode(
    player: &mut PlayerData,
    mode: ConfigGameMode,
    near_ground: bool,
    broadcast_tab_list: impl FnOnce(),
) -> bool {
    if player.game_mode == mode {
        return false;
    }
    player.game_mode_changed(mode);
    change_game_mode(
        &mut player.survival,
        player.connection.sink.as_ref(),
        mode,
        near_ground,
        broadcast_tab_list,
    );
    true
}

/// The abilities and packets of [`set_game_mode`].
pub(crate) fn change_game_mode(
    survival: &mut crate::survival::Survival,
    sink: &dyn PacketSink,
    mode: ConfigGameMode,
    near_ground: bool,
    broadcast_tab_list: impl FnOnce(),
) {
    // `updatePlayerAbilities`: creative keeps the flying state, unless the player is close
    // above the ground (`changeGameModeForPlayer`).
    survival.update_abilities(mode);
    if mode != ConfigGameMode::Spectator && near_ground {
        survival.flying = false;
    }
    if mode == ConfigGameMode::Creative {
        // `resetCurrentImpulseContext`.
        survival.impulse_impact = None;
        survival.impulse_grace = 0;
    }
    // `updateEffectVisibility`: spectators turn invisible, others back.
    survival.effects.mark_dirty();
    let packet = abilities(survival);
    sink.send(&packet);
    broadcast_tab_list();
    sink.send(&GameEvent {
        event: GameEvent::CHANGE_GAME_MODE,
        param: game_mode_id(mode),
    });
    sink.send(&packet);
}

/// `ServerPlayerGameMode.isInRangeOfGround`: the player collides with no block and stands less
/// than a block above one (`getAvailableSpaceBelow(1.0) < 1.0`). Entity colliders (boats,
/// shulkers) and the world border are not counted.
pub fn in_range_of_ground(level: &crate::state::Level, id: hybrid_world::entity::EntityId) -> bool {
    use crate::mob::physics;
    let Some(aabb) = level.entities.store.get(id).map(|e| e.aabb()) else {
        return false;
    };
    let mut boxes = Vec::new();
    if !physics::no_collision(level, &aabb, &mut boxes) {
        return false;
    }
    let mut below = aabb;
    below.max_y = aabb.min_y;
    below.min_y = aabb.min_y - 1.0;
    let mut colliders = Vec::new();
    physics::colliders(level, &below, &mut colliders);
    !colliders.is_empty() && -physics::collide_axis(&colliders, &aabb, 1, -1.0) < 1.0
}

/// `GameType.getId` as the game event parameter.
fn game_mode_id(mode: ConfigGameMode) -> f32 {
    match mode {
        ConfigGameMode::Survival => 0.0,
        ConfigGameMode::Creative => 1.0,
        ConfigGameMode::Adventure => 2.0,
        ConfigGameMode::Spectator => 3.0,
    }
}

/// `GameType.getName`, for `gameMode.<name>` translations.
pub fn game_mode_name(mode: ConfigGameMode) -> &'static str {
    match mode {
        ConfigGameMode::Survival => "survival",
        ConfigGameMode::Creative => "creative",
        ConfigGameMode::Adventure => "adventure",
        ConfigGameMode::Spectator => "spectator",
    }
}

/// The first packets of a joining player, up to its abilities.
pub fn send_login(
    sink: &dyn PacketSink,
    level: &LevelInfo,
    entity_id: i32,
    player: &PlayerData,
    enforces_secure_chat: bool,
    rules: &crate::rules::GameRules,
) {
    use crate::rules::Rule;
    sink.send_login(hybrid_protocol::frame::encode_body(&Login {
        entity_id,
        hardcore: level.hardcore,
        levels: level.levels.clone(),
        max_players: level.max_players,
        chunk_radius: level.view_distance,
        simulation_distance: level.simulation_distance,
        reduced_debug_info: rules.bool(Rule::REDUCED_DEBUG_INFO),
        show_death_screen: !rules.bool(Rule::IMMEDIATE_RESPAWN),
        do_limited_crafting: rules.bool(Rule::LIMITED_CRAFTING),
        spawn: spawn_info(level, player),
        online_mode: level.online_mode,
        enforces_secure_chat,
    }));
}

/// `createCommonSpawnInfo`.
pub fn spawn_info(level: &LevelInfo, player: &PlayerData) -> SpawnInfo {
    SpawnInfo {
        dimension_type: level.dimension_type,
        dimension: level.dimension.clone(),
        game_mode: game_mode(player.game_mode),
        previous_game_mode: player.previous_game_mode.map(game_mode),
        is_flat: level.is_flat,
        last_death_location: player.survival.last_death.as_ref().and_then(|(dim, pos)| {
            Some(GlobalPos {
                dimension: Identifier::new(dim).ok()?,
                pos: *pos,
            })
        }),
        portal_cooldown: player.survival.portal.cooldown,
        sea_level: level.sea_level,
    }
}

/// The player's abilities (`ClientboundPlayerAbilitiesPacket`).
pub fn send_abilities(sink: &dyn PacketSink, survival: &crate::survival::player::Survival) {
    sink.send(&abilities(survival));
}

/// What `sendLevelInfo` sends of the world border and the server's tick state.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelPackets {
    /// `ClientboundInitializeBorderPacket`.
    pub border: InitializeBorder,
    /// `ServerTickRateManager.updateJoiningPlayer`.
    pub ticking: TickingState,
    /// `ServerTickRateManager.updateJoiningPlayer`.
    pub step: TickingStep,
}

/// `sendLevelInfo`: world border, clocks, spawn point, the weather, the request to wait for
/// chunks and the tick state.
pub fn send_level_info(
    sink: &dyn PacketSink,
    level: &LevelInfo,
    state: &LevelPackets,
    time: &hybrid_protocol::packets::play::clientbound::SetTime,
    weather: &[GameEvent],
) {
    sink.send(&state.border);
    sink.send(time);
    send_spawn_position(sink, level);
    for event in weather {
        sink.send(event);
    }
    sink.send(&GameEvent {
        event: GameEvent::LEVEL_CHUNKS_LOAD_START,
        param: 0.0,
    });
    sink.send(&state.ticking);
    sink.send(&state.step);
}

/// `ClientboundSetDefaultSpawnPositionPacket` with the server's spawn (`getRespawnData`: in
/// the overworld, the first of the levels).
pub fn send_spawn_position(sink: &dyn PacketSink, level: &LevelInfo) {
    let (spawn, yaw) = level.spawn;
    sink.send(&SetDefaultSpawnPosition {
        pos: GlobalPos {
            dimension: level.levels.first().unwrap_or(&level.dimension).clone(),
            pos: BlockPos {
                x: hybrid_base::math::floor(spawn.x),
                y: hybrid_base::math::floor(spawn.y),
                z: hybrid_base::math::floor(spawn.z),
            },
        },
        yaw,
        pitch: 0.0,
    });
}

/// One tab list entry of an online player.
#[derive(Clone, Debug)]
pub struct InfoEntry {
    /// UUID.
    pub uuid: u128,
    /// Name and skin.
    pub profile: Profile,
    /// Game mode.
    pub game_mode: ConfigGameMode,
    /// Latency in milliseconds.
    pub latency: u32,
    /// Displayed skin parts.
    pub model_customisation: u8,
    /// The player's chat session, once it sent one.
    pub chat_session: Option<ChatSessionData>,
    /// The name the tab list shows instead of the profile's (`getTabListDisplayName`).
    pub display_name: Option<Component>,
    /// `getTabListOrder`: higher first.
    pub list_order: i32,
}

/// `ClientboundPlayerInfoUpdatePacket.createPlayerInitializing`.
pub fn player_info_add<'a>(players: impl IntoIterator<Item = &'a InfoEntry>) -> PlayerInfoUpdate {
    #[allow(
        clippy::wildcard_imports,
        reason = "the flag constants of this module, named like in Vanilla"
    )]
    use info_action::*;
    PlayerInfoUpdate {
        actions: ADD_PLAYER
            | INITIALIZE_CHAT
            | UPDATE_GAME_MODE
            | UPDATE_LISTED
            | UPDATE_LATENCY
            | UPDATE_DISPLAY_NAME
            | UPDATE_LIST_ORDER
            | UPDATE_HAT,
        entries: players
            .into_iter()
            .map(|p| PlayerInfoEntry {
                id: Uuid(p.uuid),
                profile: Some(GameProfile {
                    id: Uuid(p.uuid),
                    name: p.profile.name.clone(),
                    properties: p
                        .profile
                        .properties
                        .iter()
                        .map(|q| Property {
                            name: q.name.clone(),
                            value: q.value.clone(),
                            signature: q.signature.clone(),
                        })
                        .collect(),
                }),
                chat_session: p.chat_session.as_ref().map(|s| ChatSession {
                    session_id: s.session_id,
                    expires_at: s.expires_at,
                    public_key: RawBytes(s.public_key.clone()),
                    key_signature: RawBytes(s.key_signature.clone()),
                }),
                game_mode: game_mode(p.game_mode),
                listed: true,
                latency: i32::try_from(p.latency).unwrap_or(i32::MAX),
                display_name: p.display_name.clone(),
                list_order: p.list_order,
                show_hat: p.model_customisation & HAT != 0,
            })
            .collect(),
    }
}

/// `ClientboundPlayerInfoRemovePacket`.
pub fn player_info_remove(uuid: u128) -> PlayerInfoRemove {
    PlayerInfoRemove {
        ids: vec![Uuid(uuid)],
    }
}

/// `Player.getDisplayName()` of a player without team: the name, a click that suggests
/// `/tell <name> `, the entity as hover and the name as insertion.
pub fn display_name(name: &str, uuid: u128) -> Component {
    team_display_name(None, name, uuid)
}

/// `Player.getDisplayName()`: `PlayerTeam.formatNameForTeam` of the name, decorated by
/// `decorateDisplayNameComponent`.
pub fn team_display_name(
    team: Option<&crate::scoreboard::Team>,
    name: &str,
    uuid: u128,
) -> Component {
    match team {
        Some(team) => team.format_name(Component::text(name)),
        None => Component::text(name),
    }
    .click(ClickEvent::SuggestCommand(format!("/tell {name} ")))
    .hover(HoverEvent::ShowEntity {
        id: names::entity_type::PLAYER.into(),
        uuid,
        name: Some(Component::text(name)),
    })
    .insertion(name)
}

fn yellow_message(key: &str, display: Component) -> Component {
    Component::translatable(key, vec![display]).color(Color::Named(NamedColor::Yellow))
}

/// `multiplayer.player.joined`.
pub fn joined_message(display: Component) -> Component {
    yellow_message("multiplayer.player.joined", display)
}

/// `multiplayer.player.left`.
pub fn left_message(display: Component) -> Component {
    yellow_message("multiplayer.player.left", display)
}

#[cfg(test)]
mod tests {
    use hybrid_protocol::packets::play::clientbound::SystemChat;

    /// The join and leave messages encode byte-exact like Vanilla (captured when Bob
    /// joined and was kicked).
    #[test]
    fn join_and_leave_messages_match_vanilla() {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../hybrid-protocol/tests/vectors/text/"
        );
        let bob = 0xfaa5dca3_c3d4_354b_ae1b_dde9e5a14b3b;
        for (file, message) in [
            (
                "joined.bin",
                super::joined_message(super::display_name("Bob", bob)),
            ),
            (
                "left.bin",
                super::left_message(super::display_name("Bob", bob)),
            ),
        ] {
            let vanilla = hybrid_platform::fs::read(format!("{dir}{file}")).unwrap();
            let body = hybrid_protocol::frame::encode_body(&SystemChat {
                content: message,
                overlay: false,
            });
            assert_eq!(body, vanilla, "{file}");
        }
    }
}
