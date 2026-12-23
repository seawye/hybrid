//! What the commands do, with Vanilla's feedback (`net.minecraft.server.commands`).

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::Vec3;
use hybrid_command::coords::Coordinates;
use hybrid_command::error::CommandError;
use hybrid_command::values::GameMode as ArgGameMode;
use hybrid_config::GameMode;
use hybrid_game::entities::Entities;
use hybrid_game::level::Level;
use hybrid_game::player::{self, ChatMessage, display_name, game_mode_name, set_game_mode};
use hybrid_protocol::chat::ChatTypeBound;
use hybrid_protocol::packets::play::clientbound::{PlayerInfoUpdate, info_action};
use hybrid_protocol::text::{Arg, ClickEvent, Color, Component, HoverEvent, NamedColor};
use hybrid_world::entity::{EntityFlags, Rotation};

use super::select::Target;
use super::source::CommandSource;
use crate::Parts;
use crate::WorldId;
use crate::player_list::Uuid;

/// The protocol's game mode as the configuration's.
pub fn config_game_mode(mode: ArgGameMode) -> GameMode {
    match mode {
        ArgGameMode::Survival => GameMode::Survival,
        ArgGameMode::Creative => GameMode::Creative,
        ArgGameMode::Adventure => GameMode::Adventure,
        ArgGameMode::Spectator => GameMode::Spectator,
    }
}

/// `gameMode.<name>`.
pub fn mode_component(mode: GameMode) -> Component {
    Component::translatable(format!("gameMode.{}", game_mode_name(mode)), vec![])
}

/// The player entity of `uuid` in this world.
pub fn find_player(entities: &Entities, uuid: u128) -> Option<hybrid_world::entity::EntityId> {
    entities
        .all_players()
        .find_map(|(id, _)| (entities.store.get(id)?.uuid() == uuid).then_some(id))
}

/// The tab list part of a game mode change (`broadcastAll(UPDATE_GAME_MODE)`).
pub fn broadcast_game_mode(global: &Parts<'_>, uuid: u128, mode: GameMode) {
    global
        .roster
        .players
        .update_info(Uuid(uuid), |e| e.game_mode = mode);
    if let Some(entry) = global
        .roster
        .players
        .info_entries()
        .into_iter()
        .find(|e| e.uuid == uuid)
    {
        global.roster.players.broadcast_info(
            &PlayerInfoUpdate {
                actions: info_action::UPDATE_GAME_MODE,
                ..player::player_info_add([&entry])
            },
            None,
        );
    }
}

/// Changes the game mode of a player of this world; `broadcast` runs at Vanilla's point of the
/// tab list update.
fn apply_game_mode(
    level: &mut Level,
    (global, world): (&Parts<'_>, WorldId),
    frame: &dyn crate::CommandFrame,
    uuid: u128,
    mode: GameMode,
    broadcast: impl FnOnce(),
) -> bool {
    let Some(id) = find_player(&level.entities, uuid) else {
        return false;
    };
    let near_ground = mode != GameMode::Spectator && player::in_range_of_ground(level, id);
    let Some(player) = level.entities.player_mut(id) else {
        return false;
    };
    if !set_game_mode(player, mode, near_ground, broadcast) {
        return false;
    }
    // `setGameMode(SPECTATOR)`: `stopRiding` and `stopUsingItem` (the shoulders empty and the
    // camera resets in the next tick).
    let using = player.survival.using_item.is_some();
    if mode == GameMode::Spectator && (using || level.entities.vehicle_of(id).is_some()) {
        let dimension = global.world.dimensions.name_or_overworld(world).to_owned();
        frame.with_entities(level, &dimension, |_, ents, e, _| {
            hybrid_game::riding::stop_riding(ents, e, id);
            hybrid_game::player::using::stop_current(ents, e, id);
        });
    }
    true
}

/// [`apply_game_mode`] on the world of a player of another world, between its ticks.
fn apply_in_world(frame: &dyn crate::CommandFrame, target: &Target, mode: GameMode) {
    let (uuid, world) = (target.uuid, target.world);
    frame.run_in_world(world, move |w| {
        let frame = w.frame().arc();
        apply_game_mode(
            w.level_mut(),
            (&frame.parts(), world),
            &*frame,
            uuid,
            mode,
            || {},
        );
    });
}

/// `ServerPlayer.setGameMode` without feedback (`enforceGameTypeForPlayers`): whether the
/// mode changed. Players of other worlds change between ticks.
pub fn enforce_game_mode(
    level: &mut Level,
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    target: &Target,
    mode: GameMode,
) -> bool {
    if target.game_mode == mode {
        return false;
    }
    // A target of this level: its handlers read the player there.
    let at = target.entity.is_some().then_some((&*level, target.world));
    if !frame.game_mode_change(at, target.uuid, target.game_mode, mode) {
        return false;
    }
    apply_approved_game_mode(level, global, frame, target, mode)
}

/// Applies a change after the caller fired the cancellable event with its world access.
pub fn apply_approved_game_mode(
    level: &mut Level,
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    target: &Target,
    mode: GameMode,
) -> bool {
    if target.entity.is_some() {
        return apply_game_mode(
            level,
            (global, target.world),
            frame,
            target.uuid,
            mode,
            || {
                broadcast_game_mode(global, target.uuid, mode);
            },
        );
    }
    broadcast_game_mode(global, target.uuid, mode);
    apply_in_world(frame, target, mode);
    true
}

/// `GameModeCommand.setMode`.
pub fn game_mode(
    source: &CommandSource,
    level: &mut Level,
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    targets: Vec<Target>,
    mode: GameMode,
) -> i32 {
    let mut count = 0;
    for target in targets {
        if !enforce_game_mode(level, global, frame, &target, mode) {
            continue;
        }
        count += 1;
        if source.uuid() == Some(target.uuid) {
            source.send_success(
                global,
                Component::translatable(
                    "commands.gamemode.success.self",
                    vec![mode_component(mode)],
                ),
                true,
            );
        } else {
            // `GameModeCommand.logGamemodeChange`: the rule of the source's world.
            let feedback = global
                .world
                .values(source.world)
                .rules
                .bool(hybrid_game::survival::Rule::SEND_COMMAND_FEEDBACK);
            if feedback && let Some((sink, _)) = global.roster.players.connection(Uuid(target.uuid))
            {
                sink.send(&hybrid_protocol::packets::play::clientbound::SystemChat {
                    content: Component::translatable(
                        "gameMode.changed",
                        vec![mode_component(mode)],
                    ),
                    overlay: false,
                });
            }
            source.send_success(
                global,
                Component::translatable(
                    "commands.gamemode.success.other",
                    vec![
                        display_name(&target.name, target.uuid),
                        mode_component(mode),
                    ],
                ),
                true,
            );
        }
    }
    count
}

/// `Level.isInSpawnableBounds`.
pub fn in_spawnable_bounds(pos: Vec3) -> bool {
    let (x, y, z) = (pos.x.floor(), pos.y.floor(), pos.z.floor());
    (-30_000_000.0..30_000_000.0).contains(&x)
        && (-30_000_000.0..30_000_000.0).contains(&z)
        && (-20_000_000.0..20_000_000.0).contains(&y)
}

/// `Mth.wrapDegrees`.
fn wrap_degrees(v: f32) -> f32 {
    let w = v % 360.0;
    if w >= 180.0 {
        w - 360.0
    } else if w < -180.0 {
        w + 360.0
    } else {
        w
    }
}

/// `TeleportCommand.performTeleport` for an entity in this world. Players fire the plugins'
/// teleport event with `cause` (`hybrid_abi::events::teleport_cause`): cancelled, they stay; a
/// destination in another world sends them there.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn teleport_local(
    level: &mut hybrid_game::level::Level,
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    target: &Target,
    pos: Vec3,
    relatives: i32,
    y_rot: f32,
    x_rot: f32,
    cause: u32,
) -> Result<(), CommandError> {
    if !in_spawnable_bounds(pos) {
        return Err(CommandError::new(
            "commands.teleport.invalidPosition",
            vec![],
        ));
    }
    let Some(id) = target.entity else {
        return Ok(());
    };
    let Some(place) = teleport_destination(level, id, pos, y_rot, x_rot, cause) else {
        return Ok(());
    };
    let how = if cause == hybrid_abi::events::teleport_cause::PLUGIN {
        Teleport::Plugin
    } else {
        Teleport::Command
    };
    if let Some(world) = place.world {
        if let Some(world) = plugin_world(global, world) {
            move_to_world(
                global,
                frame,
                target,
                world,
                place.vec(),
                Some((place.yaw, place.pitch)),
                None,
            );
            return Ok(());
        }
        apply_teleport(level, id, pos, relatives, y_rot, x_rot, how);
    } else {
        let (pos, yaw, pitch) = (place.vec(), place.yaw, place.pitch);
        apply_teleport(level, id, pos, relatives, yaw, pitch, how);
    }
    Ok(())
}

fn teleport_destination(
    level: &Level,
    id: hybrid_world::entity::EntityId,
    pos: Vec3,
    yaw: f32,
    pitch: f32,
    cause: u32,
) -> Option<hybrid_game::hooks::Place> {
    use hybrid_game::hooks::{EventKind, HookWorld, Place};
    let to = Place::looking(pos, yaw, pitch);
    if level.entities.player(id).is_some()
        && let Some(hooks) = level.hooks_for(EventKind::PlayerTeleport)
    {
        return player::teleport_event(Some(&*hooks), HookWorld::of(level), id, cause, to);
    }
    Some(to)
}

/// A synchronous player move cannot accept a delayed world transfer. An unloaded destination
/// is fine, as for Paper's `Player.teleport`: the player's chunk tickets follow it there.
/// `relatives` as for [`teleport_entity`]; an event that moves the destination drops them.
/// `keep_vehicle`: a rider stays on its vehicle (`ServerGamePacketListenerImpl.teleport`).
pub fn teleport_local_player(
    level: &mut Level,
    id: hybrid_world::entity::EntityId,
    pos: Vec3,
    yaw: f32,
    pitch: f32,
    relatives: i32,
    keep_vehicle: bool,
) -> bool {
    if level.entities.player(id).is_none() {
        return false;
    }
    let cause = hybrid_abi::events::teleport_cause::PLUGIN;
    let Some(place) = teleport_destination(level, id, pos, yaw, pitch, cause) else {
        return false;
    };
    let relatives = if place == hybrid_game::hooks::Place::looking(pos, yaw, pitch) {
        relatives
    } else {
        0
    };
    let (pos, yaw, pitch) = (place.vec(), place.yaw, place.pitch);
    let how = Teleport::by_plugin(keep_vehicle);
    place.world.is_none()
        && in_spawnable_bounds(pos)
        && apply_teleport(level, id, pos, relatives, yaw, pitch, how)
}

/// A plugin's teleport of an entity besides players within its world (`Entity.teleport`): it
/// gets off its vehicle, what rides it comes along (`calculatePassengerTransition`), and the
/// motion of all of them ends except for what `relatives` keep. The position is absolute also
/// along relative axes. `keep_vehicle` as for [`teleport_local_player`].
pub fn teleport_entity(
    level: &mut Level,
    id: hybrid_world::entity::EntityId,
    pos: Vec3,
    y_rot: f32,
    x_rot: f32,
    relatives: i32,
    keep_vehicle: bool,
) -> bool {
    // CraftEntity.teleport0 rejects a dying mob before dismounting or moving riders.
    if level.entities.mob(id).is_some_and(|mob| !mob.is_alive()) {
        return false;
    }
    let how = Teleport::by_plugin(keep_vehicle);
    teleport_stack(level, id, pos, relatives, y_rot, x_rot, how)
}

fn teleport_stack(
    level: &mut Level,
    id: hybrid_world::entity::EntityId,
    pos: Vec3,
    relatives: i32,
    y_rot: f32,
    x_rot: f32,
    how: Teleport,
) -> bool {
    let data = level.game_data_arc().cloned();
    for p in level.entities.passengers_of(id).to_vec() {
        let store = &level.entities.store;
        let (Some(vehicle), Some(rider)) = (store.get(id), store.get(p)) else {
            continue;
        };
        let (from, turned) = (vehicle.pos(), vehicle.rot());
        // Paper's calculatePassengerTransition samples the angles before positionRider
        // (which can turn a mob on a boat), but uses the freshly seated position.
        let rot = rider.rot();
        hybrid_game::riding::position_rider(data.as_deref(), &mut level.entities, id, p);
        let Some(rider) = level.entities.store.get(p) else {
            continue;
        };
        let at = rider.pos();
        teleport_stack(
            level,
            p,
            Vec3::new(
                pos.x + (at.x - from.x),
                pos.y + (at.y - from.y),
                pos.z + (at.z - from.z),
            ),
            relatives,
            y_rot + (rot.y_rot - turned.y_rot),
            x_rot + (rot.x_rot - turned.x_rot),
            Teleport::Passenger,
        );
    }
    apply_teleport(level, id, pos, relatives, y_rot, x_rot, how)
}

/// Which teleport [`apply_teleport`] is part of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Teleport {
    /// `TeleportCommand.performTeleport`: the target stands on the ground, a mob stops walking.
    Command,
    /// `Entity.teleport` alone.
    Plugin,
    /// `ServerGamePacketListenerImpl.teleport` alone: a rider stays on its vehicle.
    Position,
    /// `Entity.teleport` along with the vehicle (`transition.asPassenger`): it stays on it.
    Passenger,
}

impl Teleport {
    fn by_plugin(keep_vehicle: bool) -> Teleport {
        if keep_vehicle {
            Teleport::Position
        } else {
            Teleport::Plugin
        }
    }
}

fn apply_teleport(
    level: &mut Level,
    id: hybrid_world::entity::EntityId,
    pos: Vec3,
    relatives: i32,
    y_rot: f32,
    x_rot: f32,
    how: Teleport,
) -> bool {
    use hybrid_protocol::packets::play::clientbound::relative;
    // `ServerPlayer.teleportTo`: a sleeper leaves its bed first.
    hybrid_game::survival::stop_sleep_in_bed(level, id, true, true, &hybrid_game::hooks::NoHooks);
    if matches!(how, Teleport::Command | Teleport::Plugin)
        && level.entities.vehicle_of(id).is_some()
    {
        hybrid_game::riding::stop_riding_in_level(level, id);
    }
    let known = hybrid_game::spear::known_movement(&level.entities, id);
    let entities = &mut level.entities;
    let Some(entity) = entities.store.get(id) else {
        return false;
    };
    let current = entity.pos();
    let rot = entity.rot();
    let flags = entity.flags();
    let rel = |flag: i32, cur: f64, v: f64| if relatives & flag != 0 { v - cur } else { v };
    let wire = Vec3::new(
        rel(relative::X, current.x, pos.x),
        rel(relative::Y, current.y, pos.y),
        rel(relative::Z, current.z, pos.z),
    );
    let y = if relatives & relative::Y_ROT != 0 {
        y_rot - rot.y_rot
    } else {
        y_rot
    };
    let x = if relatives & relative::X_ROT != 0 {
        x_rot - rot.x_rot
    } else {
        x_rot
    };
    // Only the command wraps them (`TeleportCommand.performTeleport`); `Entity.setXRot` limits
    // the pitch.
    let (y, x) = if how == Teleport::Command {
        (wrap_degrees(y), wrap_degrees(x))
    } else if relatives & relative::X_ROT != 0 || entities.player(id).is_none() {
        (y, x)
    } else {
        (y, (x % 360.0).clamp(-90.0, 90.0))
    };
    let mut body = hybrid_game::player::Body {
        pos: current,
        velocity: entity.velocity(),
        y_rot: rot.y_rot,
        x_rot: rot.x_rot,
        on_ground: flags.contains(EntityFlags::ON_GROUND),
        horizontal_collision: false,
        fall_flying: flags.contains(EntityFlags::FALL_FLYING),
    };
    let Some(player) = entities.player_mut(id) else {
        // `Entity.teleportTo` in the same level, then `performTeleport`'s motion and ground.
        let y_rot = if relatives & relative::Y_ROT != 0 {
            rot.y_rot + y
        } else {
            y
        };
        let x_rot = if relatives & relative::X_ROT != 0 {
            rot.x_rot + x
        } else {
            x
        };
        // PositionMoveRotation.calculateAbsolute clamps before setXRot and ROTATE_DELTA.
        let x_rot = x_rot.clamp(-90.0, 90.0);
        if let Some(mut entity) = entities.store.get_mut(id) {
            entity.set_pos(pos);
            entity.set_rot(Rotation {
                y_rot,
                x_rot,
                y_head_rot: y_rot,
            });
            // `teleportSetPosition`: `setOldPosAndRot`.
            entity.set_old_pos();
            // `PositionMoveRotation.calculateAbsolute`: the motion stays along relative axes.
            let v = if relatives & relative::ROTATE_DELTA != 0 {
                let (turn_y, turn_x) = (rot.y_rot - y_rot, rot.x_rot - x_rot);
                hybrid_game::player::rotate_delta(known, turn_y, turn_x)
            } else {
                known
            };
            let kept = |axis: i32, v: f64| if relatives & axis != 0 { v } else { 0.0 };
            let mut v = Vec3::new(
                kept(relative::DELTA_X, v.x),
                kept(relative::DELTA_Y, v.y),
                kept(relative::DELTA_Z, v.z),
            );
            if how == Teleport::Command && !flags.contains(EntityFlags::FALL_FLYING) {
                v.y = 0.0;
            }
            entity.set_velocity(v);
        }
        if how == Teleport::Passenger {
            return true;
        }
        if how == Teleport::Command
            && let Some(mob) = entities.mob_mut(id)
        {
            mob.nav.stop();
        }
        if how == Teleport::Command && !flags.contains(EntityFlags::FALL_FLYING) {
            hybrid_game::mob::set_on_ground(level, id);
        }
        hybrid_game::riding::send_teleport_transition(
            level,
            id,
            hybrid_protocol::packets::play::clientbound::PositionMoveRotation {
                position: hybrid_game::riding::wire_vec(wire),
                delta: hybrid_game::riding::wire_vec(Vec3::ZERO),
                y_rot: y,
                x_rot: x,
            },
            relatives,
            current,
            flags.contains(EntityFlags::ON_GROUND),
        );
        return true;
    };
    let sink = std::sync::Arc::clone(&player.connection.sink);
    player
        .connection
        .movement
        .teleport_relative(&mut body, wire, y, x, relatives, sink.as_ref());
    // `ServerPlayer.teleport` resets the movement checks to the new position.
    player.connection.movement.reset_position(body.pos);
    player.connection.movement.floating.reset_ticks();
    player.survival.teleported();
    if let Some(mut entity) = entities.store.get_mut(id) {
        entity.set_pos(body.pos);
        entity.set_rot(Rotation {
            y_rot: body.y_rot,
            x_rot: body.x_rot,
            y_head_rot: body.y_rot,
        });
        // `teleportSetPosition`: `setOldPosAndRot`.
        entity.set_old_pos();
        let mut v = body.velocity;
        if how == Teleport::Command && !body.fall_flying {
            v.y = 0.0;
        }
        entity.set_velocity(v);
    }
    if how == Teleport::Command && !body.fall_flying {
        hybrid_game::mob::set_on_ground(level, id);
    }
    true
}

/// `%f` of `String.format(Locale.ROOT, ...)`.
fn format_double(v: f64) -> String {
    format!("{v:.6}")
}

/// Where `tp` sends its targets.
#[derive(Debug)]
pub enum Destination {
    /// Another entity (its position and rotation).
    Entity(Target),
    /// Coordinates with an optional rotation (`[y_rot, x_rot]` as unresolved coordinates).
    Position {
        coordinates: Coordinates,
        rotation: Option<Coordinates>,
    },
}

/// `Coordinates.getPosition`: world coordinates relative to the source, local ones along its
/// view (`LocalCoordinates`).
pub fn resolve_position(source: &CommandSource, coordinates: &Coordinates) -> Vec3 {
    match coordinates {
        Coordinates::World([x, y, z]) => Vec3::new(
            x.get(source.pos.x),
            y.get(source.pos.y),
            z.get(source.pos.z),
        ),
        Coordinates::Local([left, up, forwards]) => {
            use hybrid_base::math::{cos, sin};
            let (y_rot, x_rot) = source.rot;
            let deg = (std::f64::consts::PI / 180.0) as f32;
            let yaw = f64::from((y_rot + 90.0) * deg);
            let pitch = f64::from(-x_rot * deg);
            let pitch_up = f64::from((-x_rot + 90.0) * deg);
            let (y_cos, y_sin) = (cos(yaw), sin(yaw));
            let (x_cos, x_sin) = (cos(pitch), sin(pitch));
            let (x_cos_up, x_sin_up) = (cos(pitch_up), sin(pitch_up));
            let forward = Vec3::new(
                f64::from(y_cos * x_cos),
                f64::from(x_sin),
                f64::from(y_sin * x_cos),
            );
            let upv = Vec3::new(
                f64::from(y_cos * x_cos_up),
                f64::from(x_sin_up),
                f64::from(y_sin * x_cos_up),
            );
            let leftv = Vec3::new(
                forward.y * upv.z - forward.z * upv.y,
                forward.z * upv.x - forward.x * upv.z,
                forward.x * upv.y - forward.y * upv.x,
            );
            let leftv = Vec3::new(-leftv.x, -leftv.y, -leftv.z);
            let origin = source.anchor_pos();
            Vec3::new(
                origin.x + (forward.x * forwards + upv.x * up + leftv.x * left),
                origin.y + (forward.y * forwards + upv.y * up + leftv.y * left),
                origin.z + (forward.z * forwards + upv.z * up + leftv.z * left),
            )
        }
    }
}

/// `Coordinates.getRotation` as (`y_rot`, `x_rot`); local rotations are zero.
pub fn resolve_rotation(source: &CommandSource, rotation: &Coordinates) -> (f32, f32) {
    match rotation {
        Coordinates::World([x, y, _]) => (
            y.get(f64::from(source.rot.0)) as f32,
            x.get(f64::from(source.rot.1)) as f32,
        ),
        Coordinates::Local(_) => (0.0, 0.0),
    }
}

/// `TeleportCommand.getRelatives`.
fn relatives(coordinates: &Coordinates, rotation: Option<&Coordinates>) -> i32 {
    use hybrid_protocol::packets::play::clientbound::relative;
    let mut bits = 0;
    if let Coordinates::World([x, y, z]) = coordinates {
        for (c, pos, delta) in [
            (x, relative::X, relative::DELTA_X),
            (y, relative::Y, relative::DELTA_Y),
            (z, relative::Z, relative::DELTA_Z),
        ] {
            if c.relative {
                bits |= pos | delta;
            }
        }
    }
    match rotation {
        None => bits |= relative::Y_ROT | relative::X_ROT,
        Some(Coordinates::World([x_rot, y_rot, _])) => {
            if y_rot.relative {
                bits |= relative::Y_ROT;
            }
            if x_rot.relative {
                bits |= relative::X_ROT;
            }
        }
        Some(Coordinates::Local(_)) => {}
    }
    bits
}

/// `TeleportCommand.teleportToEntity` / `teleportToPos`. The destination is in the source's
/// world, or the destination entity's. Targets in another world move there on their world's
/// thread (players travel like through a portal); a destination entity of another world is
/// looked up on its thread, and the feedback follows from there.
pub fn teleport(
    source: &CommandSource,
    env: &mut super::Env<'_>,
    targets: Vec<Target>,
    destination: &Destination,
) -> Result<i32, CommandError> {
    let global = env.global;
    let count = i32::try_from(targets.len()).unwrap_or(i32::MAX);
    match &destination {
        Destination::Entity(to) => {
            // Like Vanilla's feedback supplier: a silent source never builds the message.
            let message = (!source.silent).then(|| match targets.as_slice() {
                [one] => Component::translatable(
                    "commands.teleport.success.entity.single",
                    vec![one.display(global), to.display(global)],
                ),
                _ => Component::translatable_args(
                    "commands.teleport.success.entity.multiple",
                    vec![Arg::Int(count), Arg::from(to.display(global))],
                ),
            });
            let Some((pos, y_rot, x_rot)) = to.place else {
                // The destination is in another world: its place is read there.
                teleport_to_remote(env, source, targets, to, message);
                return Ok(count);
            };
            for target in &targets {
                if target.entity.is_some() {
                    teleport_local(
                        env.level,
                        global,
                        env.frame,
                        target,
                        pos,
                        0,
                        y_rot,
                        x_rot,
                        hybrid_abi::events::teleport_cause::COMMAND,
                    )?;
                } else {
                    if !in_spawnable_bounds(pos) {
                        return Err(CommandError::new(
                            "commands.teleport.invalidPosition",
                            vec![],
                        ));
                    }
                    let world = env.world;
                    if !move_now(env, target, world, pos, Some((y_rot, x_rot))) {
                        move_to_world(
                            global,
                            env.frame,
                            target,
                            world,
                            pos,
                            Some((y_rot, x_rot)),
                            Some(hybrid_abi::events::teleport_cause::COMMAND),
                        );
                    }
                }
            }
            if let Some(message) = message {
                source.send_success(global, message, true);
            }
        }
        Destination::Position {
            coordinates,
            rotation,
        } => {
            let pos = resolve_position(source, coordinates);
            let rot = rotation.as_ref().map(|r| match r {
                Coordinates::World([x, y, _]) => (
                    y.get(f64::from(source.rot.0)) as f32,
                    x.get(f64::from(source.rot.1)) as f32,
                ),
                Coordinates::Local(_) => source.rot,
            });
            let bits = relatives(coordinates, rotation.as_ref());
            for target in &targets {
                if target.entity.is_none() {
                    if !in_spawnable_bounds(pos) {
                        return Err(CommandError::new(
                            "commands.teleport.invalidPosition",
                            vec![],
                        ));
                    }
                    if !move_now(env, target, source.world, pos, rot) {
                        move_to_world(
                            global,
                            env.frame,
                            target,
                            source.world,
                            pos,
                            rot,
                            Some(hybrid_abi::events::teleport_cause::COMMAND),
                        );
                    }
                    continue;
                }
                let (y_rot, x_rot) = match rot {
                    Some(r) => r,
                    None => target.place.map_or((0.0, 0.0), |(_, y, x)| (y, x)),
                };
                teleport_local(
                    env.level,
                    global,
                    env.frame,
                    target,
                    pos,
                    bits,
                    y_rot,
                    x_rot,
                    hybrid_abi::events::teleport_cause::COMMAND,
                )?;
            }
            if source.silent {
                return Ok(count);
            }
            let coords = [pos.x, pos.y, pos.z].map(|v| Arg::String(format_double(v)));
            let message = if let [one] = targets.as_slice() {
                let mut args = vec![Arg::from(one.display(global))];
                args.extend(coords);
                Component::translatable_args("commands.teleport.success.location.single", args)
            } else {
                let mut args = vec![Arg::Int(count)];
                args.extend(coords);
                Component::translatable_args("commands.teleport.success.location.multiple", args)
            };
            source.send_success(global, message, true);
        }
    }
    Ok(count)
}

/// `tp` to an entity of another world: its place is looked up on that world's thread, the
/// targets move there and the feedback (`message`) follows from there.
fn teleport_to_remote(
    env: &mut super::Env<'_>,
    source: &CommandSource,
    targets: Vec<Target>,
    to: &Target,
    message: Option<Component>,
) {
    let (uuid, world, source) = (to.uuid, to.world, source.clone());
    super::entities_cmd::on_level(env, world, move |level, global, frame, _| {
        let Some(place) = super::select::find_uuid(&level.entities, uuid)
            .and_then(|id| level.entities.store.get(id))
            .map(|e| (e.pos(), e.rot()))
        else {
            source.send_failure(
                global,
                Component::translatable("commands.teleport.invalidPosition", vec![]),
            );
            return;
        };
        let (pos, rot) = place;
        if !in_spawnable_bounds(pos) {
            source.send_failure(
                global,
                Component::translatable("commands.teleport.invalidPosition", vec![]),
            );
            return;
        }
        for target in &targets {
            move_to_world(
                global,
                frame,
                target,
                world,
                pos,
                Some((rot.y_rot, rot.x_rot)),
                Some(hybrid_abi::events::teleport_cause::COMMAND),
            );
        }
        if let Some(message) = message {
            source.send_success(global, message, true);
        }
    });
}

/// Moves a target of another world than the command's to `world` at once
/// (`Entity.teleportTo(level, ...)`), when it is not a player and both levels are at hand:
/// whether it did.
fn move_now(
    env: &mut super::Env<'_>,
    target: &Target,
    world: WorldId,
    pos: Vec3,
    rotation: Option<(f32, f32)>,
) -> bool {
    // The destination must take the entity once it left its world: a level in use now (the
    // command runs inside a plugin call on it) moves it on the destination's thread instead.
    if target.is_player() || target.world == world || env.level_of(world).is_none() {
        return false;
    }
    let frame = env.frame;
    let Some(mut level) = env.level_of(target.world) else {
        return false;
    };
    let Some(id) = super::select::find_uuid(&level.entities, target.uuid) else {
        return true;
    };
    let Some(rot) = level.entities.store.get(id).map(|e| e.rot()) else {
        return true;
    };
    let (y_rot, x_rot) = rotation.unwrap_or((rot.y_rot, rot.x_rot));
    let nbt = frame.take_entity(
        &mut level,
        id,
        pos,
        hybrid_base::math::wrap_degrees_f(y_rot),
        hybrid_base::math::wrap_degrees_f(x_rot),
    );
    // The level the entity left is lent again before the one it arrives in fires its events.
    drop(level);
    let Some(nbt) = nbt else {
        return true;
    };
    match env.level_of(world) {
        Some(mut level) => frame.load_moved(&mut level, nbt),
        // Never lost: should the destination be in use after all, it takes the entity on its
        // thread.
        None => {
            frame.run_in_world(world, move |w| {
                let frame = w.frame().arc();
                frame.load_moved(w.level_mut(), nbt);
            });
        }
    }
    true
}

/// Moves a target of another world than the command's to `world` on the target's world
/// thread (`Entity.teleportTo(level, ...)`). A player fires the plugins' teleport event with
/// `cause` there (`None`: it already did).
pub fn move_to_world(
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    target: &Target,
    world: WorldId,
    pos: Vec3,
    rotation: Option<(f32, f32)>,
    cause: Option<u32>,
) {
    let dims = global.world.dimensions.clone();
    let generation = dims.generation(world);
    let uuid = target.uuid;
    frame.run_in_world(target.world, move |w| {
        if dims.is_loaded(world) && dims.generation(world) == generation {
            w.teleport_to_world(uuid, world, pos, rotation, cause);
        }
    });
}

/// The world of a plugin's world index, if there is one.
pub fn plugin_world(global: &crate::Parts<'_>, index: u32) -> Option<WorldId> {
    u16::try_from(index)
        .ok()
        .map(WorldId)
        .filter(|&w| global.world.dimensions.is_loaded(w))
}

/// `ComponentUtils.formatList` with `, ` in gray.
pub fn format_list(items: Vec<Component>) -> Component {
    let mut items = items.into_iter();
    let Some(first) = items.next() else {
        return Component::empty();
    };
    let mut rest = items.peekable();
    if rest.peek().is_none() {
        return first;
    }
    let mut out = Component::empty().append(first);
    for item in rest {
        out = out
            .append(Component::text(", ").color(Color::Named(NamedColor::Gray)))
            .append(item);
    }
    out
}

/// `ListPlayersCommand`; a player gets those it may see, as on Paper.
pub fn list(source: &CommandSource, global: &Parts<'_>, uuids: bool) -> i32 {
    let players = match source.uuid() {
        Some(viewer) => global.roster.players.visible_to(Uuid(viewer)),
        None => global.roster.players.snapshot(),
    };
    let names: Vec<Component> = players
        .iter()
        .map(|p| {
            if uuids {
                Component::translatable_args(
                    "commands.list.nameAndId",
                    vec![Arg::String(p.name.clone()), Arg::String(p.uuid.to_string())],
                )
            } else {
                display_name(&p.name, p.uuid.0)
            }
        })
        .collect();
    let count = i32::try_from(players.len()).unwrap_or(i32::MAX);
    let max = i32::try_from(global.roster.players.max_players()).unwrap_or(i32::MAX);
    source.send_success(
        global,
        Component::translatable_args(
            "commands.list.players",
            vec![
                Arg::Int(count),
                Arg::Int(max),
                Arg::from(format_list(names)),
            ],
        ),
        false,
    );
    count
}

/// `SeedCommand`.
pub fn seed(source: &CommandSource, global: &Parts<'_>, seed: i64) -> i32 {
    let text = seed.to_string();
    let copy = Component::text(text.as_str())
        .color(Color::Named(NamedColor::Green))
        .click(ClickEvent::CopyToClipboard(text.clone()))
        .hover(HoverEvent::ShowText(Component::translatable(
            "chat.copy.click",
            vec![],
        )))
        .insertion(text.as_str());
    let bracketed = Component::translatable("chat.square_brackets", vec![copy]);
    source.send_success(
        global,
        Component::translatable("commands.seed.success", vec![bracketed]),
        false,
    );
    i32::try_from(seed & i64::from(i32::MAX)).unwrap_or(0)
}

/// `TimeCommand.wrapTime`.
fn wrap_time(ticks: i64) -> i32 {
    i32::try_from(ticks % i64::from(i32::MAX)).unwrap_or(0)
}

/// `time query gametime`.
pub fn time_gametime(source: &CommandSource, global: &Parts<'_>, game_time: i64) -> i32 {
    source.send_success(
        global,
        Component::translatable_args("commands.time.query.gametime", vec![Arg::Long(game_time)]),
        false,
    );
    wrap_time(game_time)
}

/// `say`: broadcast as `say_command`.
pub fn say(source: &CommandSource, global: &Parts<'_>, message: &ChatMessage) {
    let chat_type = ChatTypeBound {
        chat_type: global.roster.chat_types.say_command,
        name: source.chat_name(global),
        target_name: None,
    };
    source
        .frame
        .broadcast_chat(message, &chat_type, "chat.type.announcement");
}

/// `msg`/`tell`/`w`: the outgoing message to the sender, the incoming one to each target.
pub fn msg(
    source: &CommandSource,
    global: &Parts<'_>,
    targets: &[Target],
    message: &ChatMessage,
) -> i32 {
    let sender = source.chat_name(global);
    let incoming = ChatTypeBound {
        chat_type: global.roster.chat_types.msg_incoming,
        name: sender.clone(),
        target_name: None,
    };
    let max = global.roster.chat.max_pending_messages;
    for target in targets {
        let outgoing = ChatTypeBound {
            chat_type: global.roster.chat_types.msg_outgoing,
            name: sender.clone(),
            target_name: Some(
                global
                    .roster
                    .players
                    .chat_name(Uuid(target.uuid))
                    .unwrap_or_else(|| display_name(&target.name, target.uuid)),
            ),
        };
        let to_sender = source.uuid().is_some_and(|u| {
            global
                .roster
                .players
                .send_chat(Uuid(u), message, &outgoing, max)
        });
        if !to_sender {
            log::info!(
                "You whisper to {}: {}",
                target.name,
                message.decorated_content().plain()
            );
        }
        global
            .roster
            .players
            .send_chat(Uuid(target.uuid), message, &incoming, max);
    }
    i32::try_from(targets.len()).unwrap_or(i32::MAX)
}

/// `KickCommand`.
pub fn kick(
    source: &CommandSource,
    global: &Parts<'_>,
    targets: &[Target],
    reason: &Component,
) -> i32 {
    for target in targets {
        if let Some((sink, _)) = global.roster.players.connection(Uuid(target.uuid)) {
            match source
                .frame
                .player_kick(target.world, target.uuid, reason.clone())
            {
                Some(reason) => sink.kick(reason),
                // A plugin kept the player (Bukkit's cancelled `PlayerKickEvent`).
                None => continue,
            }
        }
        source.send_success(
            global,
            Component::translatable(
                "commands.kick.success",
                vec![display_name(&target.name, target.uuid), reason.clone()],
            ),
            true,
        );
    }
    i32::try_from(targets.len()).unwrap_or(i32::MAX)
}

/// The `entity_event` that tells a client its permission level (`sendPlayerPermissionLevel`).
pub fn permission_event(
    entity_id: i32,
    level: u8,
) -> hybrid_protocol::packets::play::clientbound::EntityEvent {
    hybrid_protocol::packets::play::clientbound::EntityEvent {
        entity_id,
        event: 24i8.saturating_add(i8::try_from(level.min(4)).unwrap_or(0)),
    }
}

/// A player profile named by a `game_profile` argument.
#[derive(Clone, Debug)]
pub struct Profile {
    pub uuid: u128,
    pub name: String,
}

/// `OpCommand.opPlayers`.
pub fn op(
    source: &CommandSource,
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    profiles: &[Profile],
) -> Result<i32, CommandError> {
    let mut count = 0;
    for p in profiles {
        if global.roster.access.op(p.uuid, &p.name) {
            count += 1;
            super::permissions_changed(global, frame, p.uuid);
            source.send_success(
                global,
                Component::translatable_args(
                    "commands.op.success",
                    vec![Arg::String(p.name.clone())],
                ),
                true,
            );
        }
    }
    if count == 0 {
        return Err(CommandError::new("commands.op.failed", vec![]));
    }
    Ok(count)
}

/// `DeOpCommand.deopPlayers`.
pub fn deop(
    source: &CommandSource,
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    profiles: &[Profile],
) -> Result<i32, CommandError> {
    let mut count = 0;
    for p in profiles {
        if global.roster.access.deop(p.uuid) {
            count += 1;
            super::permissions_changed(global, frame, p.uuid);
            source.send_success(
                global,
                Component::translatable_args(
                    "commands.deop.success",
                    vec![Arg::String(p.name.clone())],
                ),
                true,
            );
        }
    }
    if count == 0 {
        return Err(CommandError::new("commands.deop.failed", vec![]));
    }
    Ok(count)
}

/// `PlayerList.kickUnlistedPlayers` when `enforce-whitelist` is on.
pub fn kick_unlisted(global: &Parts<'_>) {
    if !global.roster.access.enforce_whitelist() || !global.roster.access.whitelist_enabled() {
        return;
    }
    for p in global.roster.players.snapshot() {
        if !global.roster.access.is_whitelisted(p.uuid.0) {
            p.sink.kick(Component::translatable(
                "multiplayer.disconnect.not_whitelisted",
                vec![],
            ));
        }
    }
}

/// `whitelist on|off`.
pub fn whitelist_switch(
    source: &CommandSource,
    global: &Parts<'_>,
    on: bool,
) -> Result<i32, CommandError> {
    if global.roster.access.whitelist_enabled() == on {
        let key = if on {
            "commands.whitelist.alreadyOn"
        } else {
            "commands.whitelist.alreadyOff"
        };
        return Err(CommandError::new(key, vec![]));
    }
    global.roster.access.set_whitelist_enabled(on);
    let key = if on {
        "commands.whitelist.enabled"
    } else {
        "commands.whitelist.disabled"
    };
    source.send_success(global, Component::translatable(key, vec![]), true);
    if on {
        kick_unlisted(global);
    }
    Ok(1)
}

/// `whitelist list`.
pub fn whitelist_list(source: &CommandSource, global: &Parts<'_>) -> i32 {
    let names = global.roster.access.whitelisted_names();
    if names.is_empty() {
        source.send_success(
            global,
            Component::translatable("commands.whitelist.none", vec![]),
            false,
        );
    } else {
        source.send_success(
            global,
            Component::translatable_args(
                "commands.whitelist.list",
                vec![
                    Arg::Int(i32::try_from(names.len()).unwrap_or(i32::MAX)),
                    Arg::String(names.join(", ")),
                ],
            ),
            false,
        );
    }
    i32::try_from(names.len()).unwrap_or(i32::MAX)
}

/// `whitelist add|remove`.
pub fn whitelist_change(
    source: &CommandSource,
    global: &Parts<'_>,
    profiles: &[Profile],
    add: bool,
) -> Result<i32, CommandError> {
    let mut count = 0;
    for p in profiles {
        let changed = if add {
            global.roster.access.whitelist_add(p.uuid, &p.name)
        } else {
            global.roster.access.whitelist_remove(p.uuid)
        };
        if changed {
            count += 1;
            let key = if add {
                "commands.whitelist.add.success"
            } else {
                "commands.whitelist.remove.success"
            };
            source.send_success(
                global,
                Component::translatable_args(key, vec![Arg::String(p.name.clone())]),
                true,
            );
        }
    }
    if count == 0 {
        let key = if add {
            "commands.whitelist.add.failed"
        } else {
            "commands.whitelist.remove.failed"
        };
        return Err(CommandError::new(key, vec![]));
    }
    if !add {
        kick_unlisted(global);
    }
    Ok(count)
}

/// `whitelist reload`.
pub fn whitelist_reload(source: &CommandSource, global: &Parts<'_>) -> i32 {
    global.roster.access.reload();
    source.send_success(
        global,
        Component::translatable("commands.whitelist.reloaded", vec![]),
        true,
    );
    kick_unlisted(global);
    1
}

/// `SaveAllCommand`: saves everything, chunks also after `/save-off`. The return value
/// reports acceptance; the source gets the result after the writes finish.
pub fn save_all(
    source: &CommandSource,
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    flush: bool,
) -> i32 {
    source.send_success(
        global,
        Component::translatable("commands.save.saving", vec![]),
        false,
    );
    let reply = source.clone();
    let then = move |saved| {
        if saved {
            reply.send_success(
                &reply.global(),
                Component::translatable("commands.save.success", vec![]),
                true,
            );
        } else {
            reply.send_failure(
                &reply.global(),
                Component::translatable("commands.save.failed", vec![]),
            );
        }
    };
    if frame.save_all(flush, Box::new(then)) {
        1
    } else {
        source.send_failure(
            global,
            Component::translatable("commands.save.failed", vec![]),
        );
        0
    }
}

/// `SaveOnCommand` and `SaveOffCommand`.
pub fn save_switch(
    source: &CommandSource,
    global: &Parts<'_>,
    on: bool,
) -> Result<i32, CommandError> {
    if global
        .world
        .level
        .auto_save
        .swap(on, std::sync::atomic::Ordering::Relaxed)
        == on
    {
        let key = if on {
            "commands.save.alreadyOn"
        } else {
            "commands.save.alreadyOff"
        };
        return Err(CommandError::new(key, vec![]));
    }
    let key = if on {
        "commands.save.enabled"
    } else {
        "commands.save.disabled"
    };
    source.send_success(global, Component::translatable(key, vec![]), true);
    Ok(1)
}

pub fn stop(source: &CommandSource, global: &Parts<'_>, frame: &dyn crate::CommandFrame) -> i32 {
    source.send_success(
        global,
        Component::translatable("commands.stop.stopping", vec![]),
        true,
    );
    frame.stop();
    1
}
