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
use hybrid_plugin_host::EventWorlds;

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
        let kicked = handle_request(level, global, frame, (id, world), uuid, request);
        // The spam kicks; a plugin may keep the player.
        if let Some(reason) = kicked.and_then(|r| {
            crate::plugins::player_kick(&global.plugin.plugins, u32::from(world.0), uuid, r)
        }) {
            leaving.push((id, Some(Box::new(reason))));
            return;
        }
    }
}

/// One chat request of the player `id` of `world`; a kick reason when it spams.
fn handle_request(
    level: &mut hybrid_game::level::Level,
    global: &Global,
    frame: &std::sync::Arc<crate::frame::Frame>,
    (id, world): (EntityId, crate::world::WorldId),
    uuid: u128,
    request: ChatRequest,
) -> Option<Component> {
    match request {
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
    let (name, message) = unpack(level, global, id, uuid, signature, body)?;
    // A message a plugin cancelled still counts towards the spam limit. The chat event's
    // handlers read the player's world like Paper's (on its owner, read-only).
    let hooks = crate::plugins::hooks_of_world(global, world);
    let mut view = hooks.view(hybrid_game::hooks::HookWorld::of(level));
    deliver(
        global,
        EventWorlds::Own(Some(&mut view)),
        &name,
        uuid,
        message,
    );
    chat_spam(level, global, id, uuid)
}

/// The player's name and its message unpacked from its chain; `None` when it does not decode
/// (the player was told).
fn unpack(
    level: &mut hybrid_game::level::Level,
    global: &Global,
    id: EntityId,
    uuid: u128,
    signature: Option<hybrid_protocol::chat::MessageSignature>,
    body: MessageBody,
) -> Option<(String, ChatMessage)> {
    let player = level.entities.player_mut(id)?;
    let name = player.profile.name.clone();
    // Virtual connections (Bedrock players) cannot sign; their identity is vouched for.
    let enforce = global.roster.chat.enforce_secure && !player.connection.is_virtual;
    let unpacked = player
        .connection
        .chat
        .chain
        .unpack(uuid, signature, body, enforce);
    match unpacked {
        Ok(message) => Some((name, message)),
        Err(e) => {
            decode_failure(player.connection.sink.as_ref(), &name, e);
            None
        }
    }
}

/// A delivered chat message counts towards the player's spam limit: the kick reason once it
/// spams.
pub(crate) fn chat_spam(
    level: &mut hybrid_game::level::Level,
    global: &Global,
    id: EntityId,
    uuid: u128,
) -> Option<Component> {
    let player = level.entities.player_mut(id)?;
    let spam = &mut player.connection.chat.chat_spam;
    spam.increment();
    (!spam.is_under_threshold() && global.roster.access.op_level(uuid).is_none())
        .then(|| Component::translatable("disconnect.spam", vec![]))
}

/// What the server does with a player's chat request in the joint input phase.
pub(crate) enum JointRequest {
    /// Handled in the player's world; a kick reason when it spams.
    Done(Option<Component>),
    /// A chat message whose event and broadcast run with every world lent
    /// ([`deliver`]), then [`chat_spam`].
    Chat { name: String, message: ChatMessage },
    /// A command whose event runs with every world lent, then in the player's world.
    Command(hybrid_command_exec::ReadyCommand),
    /// A plugin message for the plugins, with every world lent.
    PluginMessage { channel: String, data: Vec<u8> },
}

/// Takes the next chat request of the player `id` of `world` in the joint input phase: handled
/// here unless a plugin listens to its event. `None` when none is left.
pub(crate) fn next_joint_request(
    level: &mut hybrid_game::level::Level,
    global: &Global,
    frame: &std::sync::Arc<crate::frame::Frame>,
    (id, world): (EntityId, crate::world::WorldId),
) -> Option<JointRequest> {
    use hybrid_abi::events::event;
    let uuid = level.entities.store.get(id)?.uuid();
    let requests = &mut level.entities.player_mut(id)?.connection.chat.requests;
    if requests.is_empty() {
        return None;
    }
    let request = requests.remove(0);
    let plugins = &global.plugin.plugins;
    Some(match request {
        ChatRequest::Chat {
            message,
            timestamp,
            salt,
            signature,
            last_seen,
        } if plugins.wants(event::PLAYER_CHAT) => {
            let body = MessageBody {
                content: message,
                timestamp,
                salt,
                last_seen,
            };
            match unpack(level, global, id, uuid, signature, body) {
                Some((name, message)) => JointRequest::Chat { name, message },
                None => JointRequest::Done(None),
            }
        }
        ChatRequest::Command { command, signed } if plugins.wants(event::PLAYER_COMMAND) => {
            match hybrid_command_exec::prepare_player_command(
                level,
                &global.parts(),
                &**frame,
                id,
                world,
                &command,
                signed.as_ref(),
            ) {
                Ok(ready) => JointRequest::Command(ready),
                Err(kick) => JointRequest::Done(kick.map(|k| *k)),
            }
        }
        ChatRequest::Admin(hybrid_game::player::AdminRequest::PluginMessage { channel, data })
            if plugins.wants_channel(&channel) =>
        {
            JointRequest::PluginMessage { channel, data }
        }
        request => JointRequest::Done(handle_request(
            level,
            global,
            frame,
            (id, world),
            uuid,
            request,
        )),
    })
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
        EventWorlds::Own(Some(world)),
        name,
        uuid,
        ChatMessage::unsigned(uuid, text.to_owned()),
    );
}

/// The chat event (with the worlds its handlers use), then the broadcast of a player's message;
/// `false` when a plugin cancelled it.
pub(crate) fn deliver(
    global: &Global,
    world: EventWorlds<'_>,
    name: &str,
    uuid: u128,
    mut message: ChatMessage,
) -> bool {
    // Bukkit's `AsyncPlayerChatEvent`: cancelled, nobody sees the message; a new text is
    // shown as its unsigned content (`PlayerChatMessage.withUnsignedContent`), the signature
    // stays. A whole line (a plugin's chat format) goes with the raw chat type, like Paper;
    // so do the lines of a renderer (Paper's `ChatRenderer`), one per viewer.
    let (mut chat_type, mut log_key) = (global.roster.chat_types.chat, "chat.type.text");
    let (mut audience, mut renderer) = (None, None);
    let plugins = &global.plugin.plugins;
    if plugins.wants(hybrid_abi::events::event::PLAYER_CHAT) {
        let recipients: Vec<u128> = global.roster.players.uuids().iter().map(|u| u.0).collect();
        let decision = plugins.player_chat(
            world,
            uuid,
            name,
            &message.decorated_content().plain(),
            &recipients,
        );
        if decision.cancelled {
            return false;
        }
        (audience, renderer) = (decision.recipients, decision.renderer);
        if let Some(text) = decision.text {
            let text = crate::plugins::new_component(&text);
            if decision.line && renderer.is_none() {
                let Some(raw) = global.roster.chat_types.raw else {
                    // The `vanilla` profile has no raw chat type: the line as a system message.
                    log::info!("{}", global.edge.console_text(&text));
                    match &audience {
                        None => global.roster.players.broadcast_system(text, false, None),
                        Some(to) => {
                            for viewer in to {
                                global
                                    .roster
                                    .players
                                    .send_system(Uuid(*viewer), text.clone());
                            }
                        }
                    }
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
    match (renderer, audience) {
        (Some(renderer), audience) => {
            let to = audience
                .unwrap_or_else(|| global.roster.players.uuids().iter().map(|u| u.0).collect());
            render_chat(global, &renderer, (name, uuid), (&message, &chat_type), &to);
        }
        (None, None) => broadcast_chat(global, &message, &chat_type, log_key),
        (None, Some(to)) => {
            log_chat(global, &message, &chat_type, log_key);
            let max = global.roster.chat.max_pending_messages;
            for viewer in to {
                global
                    .roster
                    .players
                    .send_chat(Uuid(viewer), &message, &chat_type, max);
            }
        }
    }
    true
}

/// A chat message whose lines a plugin's renderer makes, one per viewer and one for the log:
/// a line goes as the message's unsigned content with the raw chat type (the signature stays),
/// a viewer without one gets the message as it is.
fn render_chat(
    global: &Global,
    renderer: &hybrid_plugin_host::ChatRenderer,
    (name, uuid): (&str, u128),
    (message, chat_type): (&ChatMessage, &ChatTypeBound),
    to: &[u128],
) {
    let plugins = &global.plugin.plugins;
    let (message_json, display_name) = (
        message.decorated_content().to_json_string(),
        chat_type.name.to_json_string(),
    );
    let line = |viewer| hybrid_plugin_host::ChatLine {
        viewer,
        player: uuid,
        name,
        display_name: &display_name,
        message: &message_json,
    };
    match plugins.render_chat(renderer, &line(None)) {
        Some(text) => {
            let text = global
                .edge
                .console_text(&crate::plugins::new_component(&text));
            if message.is_trusted(now_millis()) {
                log::info!("{text}");
            } else {
                log::info!("[Not Secure] {text}");
            }
        }
        None => log_chat(global, message, chat_type, "chat.type.text"),
    }
    let max = global.roster.chat.max_pending_messages;
    let players = &global.roster.players;
    for &viewer in to {
        let Some(text) = plugins.render_chat(renderer, &line(Some(viewer))) else {
            players.send_chat(Uuid(viewer), message, chat_type, max);
            continue;
        };
        let text = crate::plugins::new_component(&text);
        let Some(raw) = global.roster.chat_types.raw else {
            // The `vanilla` profile has no raw chat type: the line as a system message.
            players.send_system(Uuid(viewer), text);
            continue;
        };
        let mut rendered = message.clone();
        rendered.unsigned_content = Some(text);
        let bound = ChatTypeBound {
            chat_type: raw,
            name: chat_type.name.clone(),
            target_name: None,
        };
        players.send_chat(Uuid(viewer), &rendered, &bound, max);
    }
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
    log_chat(global, message, chat_type, log_key);
    global.roster.players.broadcast_chat(
        message,
        chat_type,
        global.roster.chat.max_pending_messages,
    );
}

/// The server log line of a chat message, as `broadcastChatMessage` logs it.
fn log_chat(global: &Global, message: &ChatMessage, chat_type: &ChatTypeBound, log_key: &str) {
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
