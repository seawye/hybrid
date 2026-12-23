//! The plugins' say on player events the server decides: join and leave messages, kicks,
//! game mode changes and logins.

use hybrid_data::names;
use hybrid_plugin_host::{NewText, PluginHost, Text};
use hybrid_protocol::text::Component;

use super::component;
use crate::PluginFrame;

/// A join or leave message after the plugins: `fire` gets it as JSON and returns a plugin's
/// replacement; an empty replacement shows none.
pub fn player_message(
    global: &dyn PluginFrame,
    message: Component,
    fire: impl FnOnce(&str) -> Option<NewText>,
) -> Option<Component> {
    let wanted = global
        .plugin()
        .plugins
        .wants(hybrid_abi::events::event::PLAYER_JOIN)
        || global
            .plugin()
            .plugins
            .wants(hybrid_abi::events::event::PLAYER_LEAVE);
    if !wanted {
        return Some(message);
    }
    match fire(&message.to_json_string()) {
        None => Some(message),
        Some(text) if is_empty(&text) => None,
        Some(text) => Some(new_component(&text)),
    }
}

/// Whether a plugin's replacement text is empty (shows nothing).
pub fn is_empty(text: &NewText) -> bool {
    match text {
        NewText::Plain(s) => s.is_empty(),
        NewText::Json(s) => matches!(s.trim(), "" | "\"\""),
    }
}

/// A plugin's replacement text as a component.
pub fn new_component(text: &NewText) -> Component {
    match text {
        NewText::Plain(s) => component(Text::Plain(s)),
        NewText::Json(s) => component(Text::Json(s)),
    }
}

/// Bukkit's `PlayerKickEvent` for a kick the server decided (`/kick`, a plugin, idling,
/// spam; not protocol errors and shutdown) of `player` in `world`: `None` when a plugin
/// cancelled it, else the reason, maybe replaced.
pub fn player_kick(
    host: &PluginHost,
    world: u32,
    player: u128,
    reason: Component,
) -> Option<Component> {
    if !host.wants(hybrid_abi::events::event::PLAYER_KICK) {
        return Some(reason);
    }
    let text = reason.to_json_string();
    let mut event = hybrid_plugin_host::GameEvent {
        kind: hybrid_abi::events::event::PLAYER_KICK,
        world,
        entity: player,
        entity_type: names::entity_type::PLAYER,
        text: &text,
        ..hybrid_plugin_host::GameEvent::default()
    };
    host.game_event(None, &mut event);
    if event.cancelled {
        return None;
    }
    Some(event.text_out.map_or(reason, |t| new_component(&t)))
}

/// The game mode as plugins number it.
pub fn plugin_game_mode(mode: hybrid_config::GameMode) -> u32 {
    use hybrid_abi::game_mode;
    match mode {
        hybrid_config::GameMode::Survival => game_mode::SURVIVAL,
        hybrid_config::GameMode::Creative => game_mode::CREATIVE,
        hybrid_config::GameMode::Adventure => game_mode::ADVENTURE,
        hybrid_config::GameMode::Spectator => game_mode::SPECTATOR,
    }
}

/// Asks the plugins whether a player's game mode may change; `true` when nobody objects.
pub fn game_mode_change(
    global: &dyn PluginFrame,
    world: Option<&mut dyn hybrid_plugin_host::api::World>,
    player: u128,
    from: hybrid_config::GameMode,
    to: hybrid_config::GameMode,
) -> bool {
    !global
        .plugin()
        .plugins
        .wants(hybrid_abi::events::event::PLAYER_GAME_MODE_CHANGE)
        || global.plugin().plugins.game_mode_change(
            world,
            player,
            plugin_game_mode(from),
            plugin_game_mode(to),
        )
}

/// The `host:port` a logging-in client connected to and the same as its handshake sent it,
/// empty when unknown.
pub fn virtual_host(check: &hybrid_net::LoginCheck) -> (String, String) {
    let connection = check.connection.upgrade();
    let text = |host: Option<&str>| host.unwrap_or_default().to_owned();
    connection.map_or_else(Default::default, |c| {
        (text(c.virtual_host()), text(c.handshake_host()))
    })
}

/// The plugins' say on a login the server refused with `refusal` (or let in): the refusal
/// that stands, `None` to let the player in.
pub fn login(
    global: &dyn PluginFrame,
    (player, name): (u128, &str),
    address: (&str, &str, &str),
    reason: u32,
    refusal: Option<Component>,
) -> Option<Component> {
    let message = refusal
        .as_ref()
        .map(Component::to_json_string)
        .unwrap_or_default();
    let Some(outcome) = global
        .plugin()
        .plugins
        .player_login(player, name, address, reason, &message)
    else {
        return refusal;
    };
    if !outcome.refused {
        return None;
    }
    match outcome.message {
        Some(text) => Some(new_component(&text)),
        None => {
            Some(refusal.unwrap_or_else(|| {
                Component::translatable("multiplayer.disconnect.generic", vec![])
            }))
        }
    }
}
