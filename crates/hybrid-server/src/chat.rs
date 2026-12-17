//! Chat and command requests of players, handled on their world thread after their packets
//! (Vanilla's `ServerGamePacketListenerImpl.handleChat` and friends, `PlayerList.broadcastChatMessage`).

use hybrid_game::player::{ChatMessage, ChatRequest, MessageBody, now_millis};
use hybrid_protocol::chat::{ChatSessionData, ChatTypeBound};
use hybrid_protocol::packets::play::clientbound::{PlayerInfoUpdate, info_action};
use hybrid_protocol::text::Component;
use hybrid_world::entity::EntityId;

use crate::commands::BookAt;
use crate::global::Global;
use crate::player_list::Uuid;

/// Handles the queued chat requests of a player in order. Players to kick are added to
/// `leaving`.
pub(crate) fn handle_requests(
    level: &mut hybrid_game::level::Level,
    global: &Global,
    frame: &std::sync::Arc<crate::frame::Frame>,
    id: EntityId,
    world: crate::world::WorldId,
    leaving: &mut Vec<(EntityId, Option<Box<Component>>)>,
) {
    let entities = &mut level.entities;
    let Some(uuid) = entities.store.get(id).map(|e| e.uuid()) else {
        return;
    };
    let requests = match entities.player_mut(id) {
        Some(player) => std::mem::take(&mut player.connection.chat.requests),
        None => return,
    };
    for request in requests {
        let kicked = match request {
            ChatRequest::Chat {
                message,
                timestamp,
                salt,
                signature,
                last_seen,
            } => {
                let body = MessageBody {
                    content: message,
                    timestamp,
                    salt,
                    last_seen,
                };
                chat(level, global, (id, world), uuid, signature, body)
            }
            ChatRequest::Session(data) => {
                session(global, uuid, data);
                None
            }
            ChatRequest::Admin(request) => {
                crate::commands::handle_admin(level, global, frame, id, world, request);
                None
            }
            ChatRequest::Command { command, signed } => crate::commands::run_player_command(
                level,
                &global.parts(),
                &**frame,
                id,
                world,
                &command,
                signed.as_ref(),
            ),
            ChatRequest::OpenBook(hand) => {
                crate::commands::resolve_book(
                    level,
                    &global.parts(),
                    &**frame,
                    id,
                    world,
                    BookAt::Hand(hand),
                );
                None
            }
            ChatRequest::ResolveLecternBook(pos) => {
                crate::commands::resolve_book(
                    level,
                    &global.parts(),
                    &**frame,
                    id,
                    world,
                    BookAt::Lectern(pos),
                );
                None
            }
            ChatRequest::ResolvePlacedLecternBook(pos) => {
                crate::commands::resolve_book(
                    level,
                    &global.parts(),
                    &**frame,
                    id,
                    world,
                    BookAt::PlacedLectern(pos),
                );
                None
            }
        };
        // The spam kicks; a plugin may keep the player.
        if let Some(reason) = kicked.and_then(|r| {
            crate::plugins::player_kick(&global.plugin.plugins, u32::from(world.0), uuid, r)
        }) {
            leaving.push((id, Some(Box::new(reason))));
            return;
        }
    }
}

/// `handleChat` after the last-seen update: unpack the message from the chain and broadcast it.
/// Returns a kick reason when the player spams.
fn chat(
    level: &mut hybrid_game::level::Level,
    global: &Global,
    (id, world): (EntityId, crate::world::WorldId),
    uuid: u128,
    signature: Option<hybrid_protocol::chat::MessageSignature>,
    body: MessageBody,
) -> Option<Component> {
    let player = level.entities.player_mut(id)?;
    let name = player.profile.name.clone();
    // Virtual connections (Bedrock players) cannot sign; their identity is vouched for.
    let enforce = global.roster.chat.enforce_secure && !player.connection.is_virtual;
    let unpacked = player
        .connection
        .chat
        .chain
        .unpack(uuid, signature, body, enforce);
    let message = match unpacked {
        Ok(message) => message,
        Err(e) => {
            decode_failure(player.connection.sink.as_ref(), &name, e);
            return None;
        }
    };
    // A message a plugin cancelled still counts towards the spam limit. The chat event's
    // handlers read the player's world like Paper's (on its owner, read-only).
    let hooks = crate::plugins::hooks_of_world(global, world);
    let mut view = hooks.view(hybrid_game::hooks::HookWorld::of(level));
    deliver(global, Some(&mut view), &name, uuid, message);
    let player = level.entities.player_mut(id)?;
    let spam = &mut player.connection.chat.chat_spam;
    spam.increment();
    (!spam.is_under_threshold() && global.roster.access.op_level(uuid).is_none())
        .then(|| Component::translatable("disconnect.spam", vec![]))
}

/// Bukkit's `Player.chat` by a plugin: `text` as an unsigned message of the player
/// (`PlayerChatMessage.unsigned`), delivered like the player's own; `world` is the player's
/// world, lent by the calling plugin's owner.
pub(crate) fn plugin_chat(
    global: &Global,
    world: &mut dyn hybrid_plugin_host::api::World,
    name: &str,
    uuid: u128,
    text: &str,
) {
    deliver(
        global,
        Some(world),
        name,
        uuid,
        ChatMessage::unsigned(uuid, text.to_owned()),
    );
}

/// The chat event (with the player's world for its handlers to read), then the broadcast of a
/// player's message; `false` when a plugin cancelled it.
fn deliver(
    global: &Global,
    world: Option<&mut dyn hybrid_plugin_host::api::World>,
    name: &str,
    uuid: u128,
    mut message: ChatMessage,
) -> bool {
    // Bukkit's `AsyncPlayerChatEvent`: cancelled, nobody sees the message; a new text is
    // shown as its unsigned content (`PlayerChatMessage.withUnsignedContent`), the signature
    // stays. A whole line (a plugin's chat format) goes with the raw chat type, like Paper.
    let (mut chat_type, mut log_key) = (global.roster.chat_types.chat, "chat.type.text");
    if global
        .plugin
        .plugins
        .wants(hybrid_abi::events::event::PLAYER_CHAT)
    {
        let decision = global.plugin.plugins.player_chat(
            world,
            uuid,
            name,
            &message.decorated_content().plain(),
        );
        if decision.cancelled {
            return false;
        }
        if let Some(text) = decision.text {
            let text = crate::plugins::new_component(&text);
            if decision.line {
                let Some(raw) = global.roster.chat_types.raw else {
                    // The `vanilla` profile has no raw chat type: the line as a system message.
                    log::info!("{}", global.edge.console_text(&text));
                    global.roster.players.broadcast_system(text, false, None);
                    return true;
                };
                (chat_type, log_key) = (raw, "%s");
            }
            message.unsigned_content = Some(text);
        }
    }
    let chat_type = ChatTypeBound {
        chat_type,
        name: chat_name(global, name, uuid),
        target_name: None,
    };
    broadcast_chat(global, &message, &chat_type, log_key);
    true
}

/// The name a player's chat messages bind: a plugin's (Bukkit's display name, without the
/// team's format) or `getDisplayName`.
pub(crate) fn chat_name(global: &Global, name: &str, uuid: u128) -> Component {
    global
        .roster
        .players
        .chat_name(crate::player_list::Uuid(uuid))
        .unwrap_or_else(|| crate::scoreboard::display_name(&global.parts(), name, uuid))
}

pub(crate) use crate::commands::decode_failure;

/// `PlayerList.broadcastChatMessage`: logs the message like Vanilla and sends it to everyone.
/// `log_key` is the chat type's translation key for the log line.
pub(crate) fn broadcast_chat(
    global: &Global,
    message: &ChatMessage,
    chat_type: &ChatTypeBound,
    log_key: &str,
) {
    let content = global.edge.console_text(&message.decorated_content());
    let line = decorate_for_log(
        log_key,
        &chat_type.name.plain(),
        chat_type.target_name.as_ref().map(Component::plain),
        &content,
    );
    if message.is_trusted(now_millis()) {
        log::info!("{line}");
    } else {
        log::info!("[Not Secure] {line}");
    }
    global.roster.players.broadcast_chat(
        message,
        chat_type,
        global.roster.chat.max_pending_messages,
    );
}

/// The English text of a chat type decoration, for the server log (`ChatType.Bound.decorate`
/// rendered with `en_us`).
fn decorate_for_log(key: &str, sender: &str, target: Option<String>, content: &str) -> String {
    let target = target.unwrap_or_default();
    match key {
        "chat.type.announcement" => format!("[{sender}] {content}"),
        "chat.type.emote" => format!("* {sender} {content}"),
        "commands.message.display.incoming" => {
            format!("{sender} whispers to you: {content}")
        }
        "commands.message.display.outgoing" => format!("You whisper to {target}: {content}"),
        "%s" => content.to_owned(),
        _ => format!("<{sender}> {content}"),
    }
}

/// `resetPlayerChatState`: the session goes into the player's tab list entry and to everyone.
fn session(global: &Global, uuid: u128, data: ChatSessionData) {
    global
        .roster
        .players
        .update_info(Uuid(uuid), |e| e.chat_session = Some(data));
    if let Some(entry) = global
        .roster
        .players
        .info_entries()
        .into_iter()
        .find(|e| e.uuid == uuid)
    {
        let update = PlayerInfoUpdate {
            actions: info_action::INITIALIZE_CHAT,
            ..hybrid_game::player::player_info_add([&entry])
        };
        global.roster.players.broadcast_info(&update, None);
    }
}
