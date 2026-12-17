//! The operator screen and plugin requests a connection hands to the server.

use hybrid_base::BlockPos;

/// The packets of the operator screens, handled by the server in packet order with the chat
/// requests (Vanilla's `ServerGamePacketListenerImpl.handleChangeDifficulty` and friends).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdminRequest {
    /// `change_difficulty` with the raw difficulty id.
    ChangeDifficulty(i32),
    /// `lock_difficulty`.
    LockDifficulty(bool),
    /// `change_game_mode` (F3+F4) with the raw game mode id.
    ChangeGameMode(i32),
    /// `set_game_rule`: rule keys and serialized values.
    SetGameRules(Vec<(String, String)>),
    /// `client_command` `REQUEST_GAMERULE_VALUES`.
    RequestGameRuleValues,
    /// `block_entity_tag_query` (F3+I on a block).
    BlockEntityTagQuery { transaction_id: i32, pos: BlockPos },
    /// `entity_tag_query` (F3+I on an entity).
    EntityTagQuery { transaction_id: i32, entity_id: i32 },
    /// `teleport_to_entity`: the spectator menu teleport to the entity with this UUID.
    TeleportToEntity(u128),
    /// `debug_subscription_request`: the requested `debug_subscription` ids as a bit mask.
    DebugSubscriptions(u32),
    /// `custom_click_action` from a dialog, for plugins: the action's id and its payload
    /// (network NBT, empty without one).
    CustomClick {
        /// The action's id.
        id: String,
        /// The payload.
        payload: Vec<u8>,
    },
    /// `cookie_response`: the client's answer to a cookie request (`None` without the cookie).
    /// Plugins asked for it, else the server kicks like Vanilla's `handleCookieResponse`.
    CookieResponse {
        /// The cookie's key.
        key: String,
        /// Its value.
        value: Option<Vec<u8>>,
    },
    /// `custom_payload` on a channel outside the `minecraft` namespace, for plugins.
    PluginMessage {
        /// The channel.
        channel: String,
        /// The payload.
        data: Vec<u8>,
    },
}
