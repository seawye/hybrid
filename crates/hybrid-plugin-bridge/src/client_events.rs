//! The plugins' say on connections and commands (`hybrid.events` 1.3): where a joining
//! player appears, closed connections, console and RCON commands, unknown commands.

use hybrid_data::names;
use std::borrow::Cow;

use hybrid_abi::events::event;
use hybrid_base::Vec3;
use hybrid_plugin_host::{GameEvent, GlobalWorlds, Location, NewText};
use hybrid_protocol::text::Component;

use super::player_events::{is_empty, new_component};
use crate::PluginFrame;
use crate::player_list::PlayerEntry;
use hybrid_server_state::WorldId;

/// Paper's `AsyncPlayerSpawnLocationEvent` and Spigot's `PlayerSpawnLocationEvent`
/// (`PLAYER_SPAWN_LOCATION`): where a joining player appears, its saved place or the world
/// spawn. A plugin's place in a loaded world goes into the arrival: the saved place of a known
/// player (changed in `saved`), the exact landing place of a new one (returned: dimension,
/// position, yaw and pitch).
pub fn spawn_location(
    global: &dyn PluginFrame,
    uuid: u128,
    name: &str,
    mut saved: Option<&mut hybrid_storage::player_data::PlayerData>,
) -> Option<(String, Vec3, (f32, f32))> {
    let host = &global.plugin().plugins;
    if !host.wants(event::PLAYER_SPAWN_LOCATION) {
        return None;
    }
    let (world, pos, yaw, pitch) = if let Some(s) = saved.as_deref() {
        let world = global
            .parts()
            .world
            .dimensions
            .world(&s.dimension)
            .unwrap_or(WorldId(0));
        (world, s.pos, s.rotation[0], s.rotation[1])
    } else {
        let spawn = global.parts().systems.game.spawn();
        (WorldId(0), [spawn.x, spawn.y, spawn.z], 0.0, 0.0)
    };
    let from = Location {
        world: u32::from(world.0),
        pos,
        yaw,
        pitch,
    };
    let mut ev = GameEvent {
        kind: event::PLAYER_SPAWN_LOCATION,
        entity: uuid,
        entity_type: names::entity_type::PLAYER,
        key: name,
        flags: u32::from(saved.is_none()),
        to: from,
        ..GameEvent::default()
    };
    host.game_event(None, &mut ev);
    let to = ev.to;
    if to == from || !to.pos.iter().all(|v| v.is_finite() && v.abs() < 3.0e7) {
        return None;
    }
    let world = u16::try_from(to.world).ok().map(WorldId)?;
    let dimension = global
        .parts()
        .world
        .dimensions
        .is_loaded(world)
        .then(|| global.parts().world.dimensions.name(world))
        .flatten()?;
    let (yaw, pitch) = (to.yaw, to.pitch.clamp(-90.0, 90.0));
    match &mut saved {
        Some(saved) => {
            dimension.clone_into(&mut saved.dimension);
            saved.pos = to.pos;
            saved.rotation = [yaw, pitch];
            None
        }
        None => Some((
            dimension.to_owned(),
            Vec3::new(to.pos[0], to.pos[1], to.pos[2]),
            (yaw, pitch),
        )),
    }
}

/// Paper's `PlayerConnectionCloseEvent` (`PLAYER_CONNECTION_CLOSE`): a player who joined is
/// gone from the player list. `worlds` are the worlds the caller has lent to the handlers.
pub fn connection_close(
    global: &dyn PluginFrame,
    entry: &PlayerEntry,
    worlds: Option<&mut dyn GlobalWorlds>,
) {
    let host = &global.plugin().plugins;
    if !host.wants(event::PLAYER_CONNECTION_CLOSE) {
        return;
    }
    let mut ev = GameEvent {
        kind: event::PLAYER_CONNECTION_CLOSE,
        entity: entry.uuid.0,
        entity_type: names::entity_type::PLAYER,
        key: &entry.name,
        text: &entry.ip,
        ..GameEvent::default()
    };
    match worlds {
        Some(worlds) => host.menu_event(worlds, &mut ev),
        None => host.game_event(None, &mut ev),
    };
}

/// Bukkit's `ServerCommandEvent` and `RemoteServerCommandEvent` (`SERVER_COMMAND`): the
/// command line that runs, `None` when a plugin cancelled it. `address` and `answer` are the
/// RCON client's address and the id of its answer.
pub fn server_command<'a>(
    global: &dyn PluginFrame,
    sender: u32,
    (address, answer): (&str, u64),
    command: &'a str,
) -> Option<Cow<'a, str>> {
    let ev = GameEvent {
        kind: event::SERVER_COMMAND,
        cause: sender,
        key: address,
        value: answer.cast_signed(),
        ..GameEvent::default()
    };
    fire_server_command(global, None, ev, command)
}

/// Paper's `ServerCommandEvent` of a command block or command block minecart
/// (`BaseCommandBlock.performCommand`; `BLOCK_COMMAND`) in `world`, whose level the handlers
/// read: `pos` the block's corner or the minecart's position, `minecart` its UUID (0 for a
/// block). The command line that runs, `None` when a plugin cancelled it.
pub fn block_command<'a>(
    global: &dyn PluginFrame,
    world: (&mut dyn hybrid_plugin_host::api::World, WorldId),
    (pos, minecart): ([f64; 3], u128),
    command: &'a str,
) -> Option<Cow<'a, str>> {
    let (view, id) = world;
    let ev = GameEvent {
        kind: event::BLOCK_COMMAND,
        entity: minecart,
        to: Location {
            world: u32::from(id.0),
            pos,
            yaw: 0.0,
            pitch: 0.0,
        },
        ..GameEvent::default()
    };
    fire_server_command(global, Some(view), ev, command)
}

fn fire_server_command<'a: 'b, 'b>(
    global: &dyn PluginFrame,
    world: Option<&mut dyn hybrid_plugin_host::api::World>,
    mut ev: GameEvent<'b>,
    command: &'a str,
) -> Option<Cow<'a, str>> {
    let host = &global.plugin().plugins;
    if !host.wants(ev.kind) {
        return Some(Cow::Borrowed(command));
    }
    ev.text = command;
    host.game_event(world, &mut ev);
    if ev.cancelled {
        return None;
    }
    Some(match ev.text_out {
        Some(NewText::Plain(s) | NewText::Json(s)) => {
            Cow::Owned(s.trim().trim_start_matches('/').to_owned())
        }
        None => Cow::Borrowed(command),
    })
}

pub use hybrid_command_exec::UnknownCommand as UnknownCommandMessage;

/// Bukkit's `UnknownCommandEvent` (`UNKNOWN_COMMAND`) for a command no command of the tree
/// matched, with Vanilla's error `message`; `world` is the command's world for the handlers.
pub fn unknown_command(
    global: &dyn PluginFrame,
    world: Option<&mut dyn hybrid_plugin_host::api::World>,
    player: Option<u128>,
    command: &str,
    message: &Component,
) -> UnknownCommandMessage {
    let host = &global.plugin().plugins;
    if !host.wants(event::UNKNOWN_COMMAND) {
        return UnknownCommandMessage::Vanilla;
    }
    let json = message.to_json_string();
    let mut ev = GameEvent {
        kind: event::UNKNOWN_COMMAND,
        entity: player.unwrap_or(0),
        entity_type: names::entity_type::PLAYER,
        key: command,
        text: &json,
        ..GameEvent::default()
    };
    host.game_event(world, &mut ev);
    match ev.text_out {
        None => UnknownCommandMessage::Vanilla,
        Some(text) if is_empty(&text) => UnknownCommandMessage::Hidden,
        Some(text) => UnknownCommandMessage::Plugin(Box::new(new_component(&text))),
    }
}
