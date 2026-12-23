//! The packets of the operator screens (Vanilla's `ServerGamePacketListenerImpl`
//! `handleChangeDifficulty`, `handleLockDifficulty`, `handleChangeGameMode`,
//! `handleSetGameRule`, `sendGameRuleValues`, `handleBlockEntityTagQuery`,
//! `handleEntityTagQuery` and `handleTeleportToEntityPacket`). Every request checks the
//! sender's permission like Vanilla does: client checks count for nothing.

use hybrid_command::reader::StringReader;
use hybrid_config::GameMode;
use hybrid_game::level::Level;
use hybrid_game::player::AdminRequest;
use hybrid_game::survival::{RULES, Rule, RuleType};
use hybrid_nbt::Tag;
use hybrid_protocol::packets::play::clientbound::{GameRuleValues, SystemChat, TagQuery};
use hybrid_protocol::packets::play::serverbound::GameRuleEntry;
use hybrid_protocol::text::{Arg, Component};
use hybrid_protocol::types::{Identifier, Nbt};
use hybrid_world::entity::EntityId;

use hybrid_command_exec::world_sync;

use super::{permission_level, player_source, select};
use crate::global::Global;
use crate::world::WorldId;

/// `Permissions.COMMANDS_GAMEMASTER`.
const GAMEMASTER: u8 = 2;

/// Handles one operator screen request of the player `id` of this world.
pub(crate) fn handle(
    level: &mut Level,
    global: &Global,
    frame: &std::sync::Arc<crate::frame::Frame>,
    id: EntityId,
    world: WorldId,
    request: AdminRequest,
) {
    let Some(entity) = level.entities.store.get(id) else {
        return;
    };
    let uuid = entity.uuid();
    let Some(player) = level.entities.player(id) else {
        return;
    };
    let name = player.profile.name.clone();
    let game_mode = player.game_mode;
    let sink = std::sync::Arc::clone(&player.connection.sink);
    let parts = global.parts();
    let gamemaster = permission_level(&parts, uuid) >= GAMEMASTER;
    match request {
        AdminRequest::ChangeDifficulty(raw) => {
            // `Difficulty.STREAM_CODEC`: out-of-range ids wrap.
            let difficulty = hybrid_game::survival::Difficulty::from_id(raw.rem_euclid(4));
            if !gamemaster {
                log::warn!(
                    "Player {name} tried to change difficulty to {} without required permissions",
                    difficulty_display(difficulty)
                );
            } else if !global.world.level.difficulty_locked() {
                // `MinecraftServer.setDifficulty(difficulty, false)`.
                global.world.level.set_difficulty(&level.values, difficulty);
                world_sync::broadcast_difficulty(&parts, world);
            }
        }
        AdminRequest::LockDifficulty(locked) => {
            if gamemaster {
                global.world.level.set_difficulty_locked(locked);
                // Locked for the whole server; each player gets its world's difficulty with it.
                for of in global.world.dimensions.worlds() {
                    let packet = crate::survival::change_difficulty(&global.world, of);
                    global.roster.players.broadcast_in(&packet, |w| w == of);
                }
            }
        }
        AdminRequest::ChangeGameMode(raw) => {
            // `GameType.STREAM_CODEC`: out-of-range ids are survival.
            let mode = crate::players::game_mode_by_id(raw).unwrap_or(GameMode::Survival);
            if !gamemaster {
                log::warn!(
                    "Player {name} tried to change game mode to {} without required permissions",
                    short_mode_name(mode)
                );
                return;
            }
            // `GameModeCommand.setGameMode(player, mode)` with the player's own source.
            let (Some(source), Some(target)) = (
                player_source(&level.entities, &parts, &**frame, id, world),
                select::local(&level.entities, world, id),
            ) else {
                return;
            };
            super::exec::game_mode(&source, level, &parts, &**frame, vec![target], mode);
        }
        AdminRequest::SetGameRules(entries) => {
            if !gamemaster {
                log::warn!(
                    "Player {name} tried to set game rule values without required permissions"
                );
                return;
            }
            for (key, value) in entries {
                // Only `minecraft:` keys name a registered rule.
                let rule = key.strip_prefix("minecraft:").and_then(Rule::by_name);
                let Some(rule) = rule else {
                    log::warn!(
                        "Received request to set unknown game rule: ResourceKey[minecraft:game_rule / {key}]"
                    );
                    continue;
                };
                // `GameRule.deserialize`: values that do not parse are ignored.
                let Some(value) = deserialize(rule, &value) else {
                    continue;
                };
                level.values.rules.set(rule, value);
                super::survival::on_game_rule_changed(&parts, &**frame, world, rule, value);
                broadcast_to_operators(global, rule, value);
            }
        }
        AdminRequest::RequestGameRuleValues => {
            if !gamemaster {
                log::warn!(
                    "Player {name} tried to request game rule values without required permissions"
                );
                return;
            }
            let rules = &level.values.rules;
            let values = RULES
                .iter()
                .enumerate()
                .map(|(i, info)| GameRuleEntry {
                    rule: Identifier::vanilla(info.name),
                    value: Rule(i).serialize(rules.get(Rule(i))),
                })
                .collect();
            sink.send(&GameRuleValues { values });
        }
        AdminRequest::BlockEntityTagQuery {
            transaction_id,
            pos,
        } => {
            if !gamemaster {
                return;
            }
            // `saveWithoutMetadata`: without `id`, `x`, `y` and `z`. Unloaded chunks are not
            // loaded for a client's query; they answer like a block without block entity.
            let tag = level.block_entity_nbt(pos).map(|mut c| {
                for key in ["id", "x", "y", "z"] {
                    c.remove(key);
                }
                Tag::Compound(c)
            });
            sink.send(&TagQuery {
                transaction_id,
                tag: Nbt(tag),
            });
        }
        AdminRequest::EntityTagQuery {
            transaction_id,
            entity_id,
        } => {
            if !gamemaster {
                return;
            }
            let Some(nbt) = level
                .entities
                .by_network_id(entity_id)
                .and_then(|e| super::data::entity_nbt(level.game_data(), &level.entities, e))
            else {
                return;
            };
            sink.send(&TagQuery {
                transaction_id,
                tag: Nbt(Some(Tag::Compound(nbt))),
            });
        }
        AdminRequest::DebugSubscriptions(mask) => {
            global
                .roster
                .players
                .set_debug_subscriptions(crate::player_list::Uuid(uuid), mask);
        }
        AdminRequest::CustomClick { id, payload } => {
            custom_click(level, global, world, uuid, &id, &payload);
        }
        AdminRequest::PluginMessage { channel, data } => {
            plugin_message(level, global, world, uuid, &channel, &data);
        }
        AdminRequest::CookieResponse { key, value } => cookie_response(frame, uuid, key, value),
        AdminRequest::TeleportToEntity(to) => {
            if game_mode != GameMode::Spectator {
                return;
            }
            // `teleportTo(..., resetCamera = true)`.
            hybrid_game::player::set_camera(&mut level.entities, id, None, true);
            teleport_to_entity(level, global, frame, id, world, to);
        }
    }
}

/// The answer of the player `uuid`'s client to a cookie request, for the plugin that asked on
/// the global owner; an answer nobody asked for kicks (`handleCookieResponse`).
fn cookie_response(
    frame: &std::sync::Arc<crate::frame::Frame>,
    uuid: u128,
    key: String,
    value: Option<Vec<u8>>,
) {
    let Some(handle) = frame.handle.get() else {
        return;
    };
    handle.run_global(move |server| {
        let global = server.global();
        if global
            .plugin
            .plugins
            .cookie_response(uuid, &key, value.as_deref())
        {
            return;
        }
        if let Some((sink, _)) = global
            .roster
            .players
            .connection(crate::player_list::Uuid(uuid))
        {
            sink.kick(Component::translatable(
                "multiplayer.disconnect.unexpected_query_response",
                vec![],
            ));
        }
    });
}

/// A plugin message of the player `uuid`, for the plugins. Their handlers read the player's
/// world like Paper's (on its owner, read-only), and other worlds' players where the server
/// lends them.
fn plugin_message(
    level: &Level,
    global: &Global,
    world: WorldId,
    uuid: u128,
    channel: &str,
    data: &[u8],
) {
    let plugins = &global.plugin.plugins;
    if !plugins.wants_channel(channel) {
        return;
    }
    let hooks = crate::plugins::hooks_of_world(global, world);
    let mut view = hooks.view(hybrid_game::hooks::HookWorld::of(level));
    plugins.plugin_message(
        hybrid_plugin_host::EventWorlds::Own(Some(&mut view)),
        uuid,
        channel,
        data,
    );
}

/// `handleTeleportToEntityPacket`: a spectator moves to the entity with the UUID `to`, in
/// whatever world it is (`teleportTo(level, x, y, z, {}, yRot, xRot, true)`).
fn teleport_to_entity(
    level: &mut Level,
    global: &Global,
    frame: &std::sync::Arc<crate::frame::Frame>,
    id: EntityId,
    world: WorldId,
    to: u128,
) {
    let Some(target) = select::local(&level.entities, world, id) else {
        return;
    };
    if let Some(place) = select::find_uuid(&level.entities, to)
        .and_then(|e| level.entities.store.get(e))
        .map(|e| (e.pos(), e.rot()))
    {
        let (pos, rot) = place;
        let _ = super::exec::teleport_local(
            level,
            &global.parts(),
            &**frame,
            &target,
            pos,
            0,
            rot.y_rot,
            rot.x_rot,
            hybrid_abi::events::teleport_cause::SPECTATE,
        );
        return;
    }
    // UUIDs are unique: at most one other world has the entity.
    for index in global.world.dimensions.worlds().map(|w| w.0) {
        let other = WorldId(index);
        if other == world {
            continue;
        }
        let (Some(global_arc), target) = (global.arc(), target.clone()) else {
            return;
        };
        frame.run_in_world(other, move |w| {
            let Some((pos, rot)) = select::find_uuid(w.entities(), to)
                .and_then(|e| w.entities().store.get(e))
                .map(|e| (e.pos(), e.rot()))
            else {
                return;
            };
            super::exec::move_to_world(
                &global_arc.parts(),
                &*std::sync::Arc::clone(w.frame()),
                &target,
                other,
                pos,
                Some((rot.y_rot, rot.x_rot)),
                Some(hybrid_abi::events::teleport_cause::SPECTATE),
            );
        });
    }
}

/// `GameRule.deserialize` with the rule's Brigadier argument: `true`/`false`, or an integer
/// in the rule's bounds, without trailing characters.
fn deserialize(rule: Rule, value: &str) -> Option<i32> {
    let mut reader = StringReader::new(value);
    let parsed = match rule.info().kind {
        RuleType::Bool => i32::from(reader.read_boolean().ok()?),
        RuleType::Int { min, max } => {
            let v = reader.read_int().ok()?;
            if v < min || v > max {
                return None;
            }
            v
        }
    };
    (!reader.can_read()).then_some(parsed)
}

/// `broadcastGameRuleChangeToOperators`: `commands.gamerule.set` to every operator online.
fn broadcast_to_operators(global: &Global, rule: Rule, value: i32) {
    let message = Component::translatable_args(
        "commands.gamerule.set",
        vec![
            Arg::String(rule.info().name.to_owned()),
            Arg::String(rule.serialize(value)),
        ],
    );
    for entry in global.roster.players.snapshot() {
        if global.roster.access.op_level(entry.uuid.0).is_none() {
            continue;
        }
        let accepts = entry
            .inbox
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .accepts_system(false);
        if accepts {
            entry.sink.send(&SystemChat {
                content: message.clone(),
                overlay: false,
            });
        }
    }
}

/// `Difficulty.getDisplayName` in English, for the log.
fn difficulty_display(d: hybrid_game::survival::Difficulty) -> &'static str {
    use hybrid_game::survival::Difficulty;
    match d {
        Difficulty::Peaceful => "Peaceful",
        Difficulty::Easy => "Easy",
        Difficulty::Normal => "Normal",
        Difficulty::Hard => "Hard",
    }
}

/// `GameType.getShortDisplayName` in English, for the log.
fn short_mode_name(mode: GameMode) -> &'static str {
    match mode {
        GameMode::Survival => "Survival",
        GameMode::Creative => "Creative",
        GameMode::Adventure => "Adventure",
        GameMode::Spectator => "Spectator",
    }
}

/// A dialog's custom action to the plugins, its payload as SNBT; their handlers read the
/// player's world like a plugin message's.
fn custom_click(
    level: &Level,
    global: &Global,
    world: WorldId,
    uuid: u128,
    id: &str,
    payload: &[u8],
) {
    let plugins = &global.plugin.plugins;
    let callback = id.starts_with(hybrid_plugin_host::CLICK_CALLBACK_PREFIX);
    if !callback && !plugins.wants_custom_click() {
        return;
    }
    let payload =
        hybrid_nbt::read::read_network(&mut &payload[..], &mut hybrid_nbt::Budget::network())
            .ok()
            .flatten()
            .map(|tag| hybrid_nbt::snbt::to_string(&tag))
            .unwrap_or_default();
    let hooks = crate::plugins::hooks_of_world(global, world);
    let mut view = hooks.view(hybrid_game::hooks::HookWorld::of(level));
    // A plugin's click callback (`players.click_callback`) instead of the event.
    if !plugins.click_callback(Some(&mut view), uuid, id, &payload) {
        plugins.player_custom_click(Some(&mut view), uuid, id, &payload);
    }
}
