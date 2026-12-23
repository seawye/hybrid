//! Riding (`Entity.startRiding`, `stopRiding`, `positionRider`, `getDismountLocationForPassenger`)
//! and the moves of player-steered vehicles (`handleMoveVehicle`, `handlePaddleBoat`).

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{Game, MinecartActions, PlayerActions, VehicleActions};

use hybrid_base::Vec3;
use hybrid_base::random::RandomSource;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::SetPassengers;
use hybrid_protocol::types::VarIntList;
use hybrid_world::entity::{EntityFlags, EntityId, Pose, Rotation, TickCursor};

use crate::advancements::trigger::{Event, TriggerKind};
use crate::mob::Kind;
use crate::output::Effect;
use crate::state::Entities;
use crate::state::context::Env;

mod dismount;
mod steer;
mod teleport;
use crate::state::entities::LeftBehind;
use dismount::{EnvBlocks, dismount_to, dismount_vehicle, removed_vehicle_spot};

pub use steer::{hold_vehicle, move_vehicle, paddle_boat};
pub use teleport::{send_teleport_transition, teleport_reaches_trackers, wire_vec};

/// `getVehicleAttachmentPoint` height of a passenger (`Avatar.DEFAULT_VEHICLE_ATTACHMENT`,
/// `ridingOffset`).
fn vehicle_attachment(ents: &Entities, passenger: EntityId, vehicle_width: f32) -> f64 {
    // The attachments scale with the dimensions (`EntityDimensions.scale`).
    if let Some(p) = ents.player(passenger) {
        let scale = crate::effect::attribute_map::scale_of(&p.survival.effects.modifiers);
        let y = hybrid_data::entity::ids::PLAYER.info().vehicle_attachment[1];
        return y * f64::from(scale as f32);
    }
    let Some(m) = ents.mob(passenger) else {
        return 0.0;
    };
    // `Spider`/`CaveSpider.getVehicleAttachmentPoint`: on a vehicle no wider than itself it
    // sits higher (times its scale).
    let own_width = ents.store.get(passenger).map_or(0.0, |e| e.dims().width);
    let spider = match m.kind {
        Kind::Spider => Some(0.3125),
        Kind::CaveSpider => Some(0.21875),
        _ => None,
    };
    if let Some(y) = spider
        && vehicle_width <= own_width
    {
        let scale = crate::effect::attribute_map::scale_of(&m.effects.modifiers);
        return y * scale;
    }
    let attachment = unscaled_vehicle_attachment(m);
    let scale = crate::effect::attribute_map::scale_of(&m.effects.modifiers);
    attachment * f64::from(scale as f32)
}

/// The y of the vehicle point of a mob's dimensions (`EntityAttachment.VEHICLE`, extracted):
/// a baby's own `BABY_DIMENSIONS`, else the type's at the age scale.
fn unscaled_vehicle_attachment(m: &crate::state::MobData) -> f64 {
    let info = m.kind.type_id().info();
    match (&info.baby, m.baby) {
        (Some(b), true) => b.vehicle_attachment[1],
        (None, true) => info.vehicle_attachment[1] * f64::from(age_scale(m)),
        _ => info.vehicle_attachment[1],
    }
}

/// `getAgeScale` (of the kinds without own `BABY_DIMENSIONS` and of camels).
fn age_scale(m: &crate::state::MobData) -> f32 {
    match m.kind {
        _ if !m.baby => 1.0,
        Kind::Camel | Kind::CamelHusk => 0.6,
        _ => 0.5,
    }
}

/// The passenger point `index` of a mob's dimensions (`dimensions.attachments()`, clamped like
/// `getClamped`), unrotated: the extracted points of a baby's own `BABY_DIMENSIONS`, else the
/// type's at the age scale, then at the `minecraft:scale` attribute. `height` is the box height
/// now: a fallback point (the top of the box) follows a box that changes with the mob's state.
pub(crate) fn mob_passenger_point(m: &crate::state::MobData, index: usize, height: f32) -> Vec3 {
    let info = m.kind.type_id().info();
    let attr = crate::effect::attribute_map::scale_of(&m.effects.modifiers);
    #[allow(
        clippy::cast_possible_truncation,
        reason = "Vanilla computes this value as a float"
    )]
    let attr = f64::from(attr as f32);
    // `AbstractChestedHorse.babyDimensions`: one point at the adult's height plus 1/32, 5/16
    // behind, at half size.
    if m.baby && matches!(m.kind, Kind::Donkey | Kind::Mule) {
        let p = Vec3::new(0.0, f64::from(info.height + 0.031_25), -0.3125) * 0.5;
        return p * attr;
    }
    let (list, factor, box_height) = match (&info.baby, m.baby) {
        (Some(b), true) => (b.passenger_attachments, 1.0, b.height),
        (None, true) => (
            info.passenger_attachments,
            f64::from(age_scale(m)),
            info.height,
        ),
        _ => (info.passenger_attachments, 1.0, info.height),
    };
    let Some(p) = list.get(index.min(list.len().saturating_sub(1))) else {
        return Vec3::new(0.0, f64::from(height), 0.0);
    };
    if list.len() == 1 && p[0] == 0.0 && p[2] == 0.0 && p[1] == f64::from(box_height) {
        return Vec3::new(0.0, f64::from(height), 0.0);
    }
    let p = Vec3::new(p[0], p[1], p[2]);
    let p = if factor == 1.0 { p } else { p * factor };
    if attr == 1.0 { p } else { p * attr }
}

/// `Vec3.yRot(-yRot * PI / 180)` of an attachment point (`EntityAttachments.transformPoint`).
fn turn_point(p: Vec3, y_rot: f32) -> Vec3 {
    if p.x == 0.0 && p.z == 0.0 {
        return p;
    }
    let angle = f64::from(-y_rot * (std::f32::consts::PI / 180.0));
    let cos = f64::from(hybrid_base::math::cos(angle));
    let sin = f64::from(hybrid_base::math::sin(angle));
    Vec3::new(p.x * cos + p.z * sin, p.y, p.z * cos - p.x * sin)
}

/// `Camel.getPassengerAttachmentPoint`: the front seat (the driver) half a block ahead, a
/// second rider 0.7 behind (animals 0.2 further ahead), at the body anchor's height.
fn camel_passenger_point(
    m: &crate::state::MobData,
    index: usize,
    count: usize,
    animal: bool,
    height: f32,
    scale: f32,
    now: i64,
) -> Vec3 {
    use crate::mob::fam::mount::camel;
    let driver = index == 0;
    let mut offset = 0.5_f32;
    // `getBodyAnchorAnimationYOffset(driver, 0, dimensions, scale)`.
    let mut base = f64::from(height) - if m.baby { 0.093_75 } else { 0.375 };
    let sitting_difference = scale * 1.43;
    let vertical_drop = sitting_difference - scale * 0.2;
    let bottom = sitting_difference - vertical_drop;
    let transition = camel::in_pose_transition(m, now);
    let sitting = camel::is_sitting(m);
    if transition {
        let (duration, half, flex_offset) = match (sitting, driver) {
            (true, true) => (40.0_f32, 28.0_f32, 0.5_f32),
            (true, false) => (40.0, 28.0, 0.1),
            (false, true) => (52.0, 24.0, 0.6),
            (false, false) => (52.0, 32.0, 0.35),
        };
        #[allow(
            clippy::cast_precision_loss,
            reason = "Vanilla casts the pose time to float as well"
        )]
        let time = (camel::pose_time(m, now) as f32).clamp(0.0, duration);
        let first = time < half;
        let part = if first {
            time / half
        } else {
            (time - half) / (duration - half)
        };
        let flex = sitting_difference - flex_offset * vertical_drop;
        let lerp = |a: f32, b: f32| a + part * (b - a);
        base += f64::from(if sitting {
            if first {
                lerp(sitting_difference, flex)
            } else {
                lerp(flex, bottom)
            }
        } else if first {
            lerp(bottom - sitting_difference, bottom - flex)
        } else {
            lerp(bottom - flex, 0.0)
        });
    }
    if sitting && !transition {
        base += f64::from(bottom);
    }
    #[allow(
        clippy::cast_possible_truncation,
        reason = "Vanilla computes this value as a float"
    )]
    let y = f64::from(base as f32);
    if count > 1 {
        if !driver {
            offset = -0.7;
        }
        if animal {
            offset += 0.2;
        }
    }
    Vec3::new(0.0, y, f64::from(offset * scale))
}

/// Sends `set_passengers` of `vehicle` to the players that see it.
fn send_passengers(ents: &Entities, env: &mut Env<'_>, vehicle: EntityId) {
    let Some(packet) = set_passengers(ents, vehicle) else {
        return;
    };
    env.out.push(Effect::Tracking {
        entity: vehicle,
        with_self: ents.player(vehicle).is_some(),
        packet: SharedPacket::of(&packet),
    });
}

/// `ClientboundSetPassengersPacket(vehicle)`, also with no passengers.
fn set_passengers(ents: &Entities, vehicle: EntityId) -> Option<SetPassengers> {
    let v = ents.store.get(vehicle)?;
    Some(SetPassengers {
        vehicle: v.network_id().0,
        passengers: VarIntList(
            ents.passengers_of(vehicle)
                .iter()
                .filter_map(|&p| ents.store.get(p).map(|e| e.network_id().0))
                .collect(),
        ),
    })
}

/// The pairing packet of a vehicle with passengers.
pub fn passengers_packet(ents: &Entities, vehicle: EntityId) -> Option<SetPassengers> {
    let list = ents.passengers_of(vehicle);
    if list.is_empty() {
        return None;
    }
    Some(SetPassengers {
        vehicle: ents.store.get(vehicle)?.network_id().0,
        passengers: VarIntList(
            list.iter()
                .filter_map(|&p| ents.store.get(p).map(|e| e.network_id().0))
                .collect(),
        ),
    })
}

/// `canAddPassenger` of a vehicle.
pub(crate) fn can_add_passenger(ents: &Entities, vehicle: EntityId) -> bool {
    let count = ents.passengers_of(vehicle).len();
    // `Marker.canAddPassenger`.
    if ents
        .store
        .get(vehicle)
        .is_some_and(|e| e.kind() == hybrid_data::entity::ids::MARKER)
    {
        return false;
    }
    // `AbstractBoat.canAddPassenger`: not with its eyes in water.
    if let Some(b) = ents.boat(vehicle) {
        return count < b.kind.max_passengers() && !b.eye_in_water;
    }
    if let Some(m) = ents.mob(vehicle) {
        // `Strider.canAddPassenger`: not with its eyes in lava.
        if m.kind == Kind::Strider && m.fluids.eye_in_lava {
            return false;
        }
        return count < crate::mob::fam::max_passengers(m);
    }
    count == 0
}

/// `startRiding(vehicle, force)`: `passenger` gets on `vehicle`. Returns whether it did.
pub fn start_riding(
    ents: &mut Entities,
    env: &mut Env<'_>,
    passenger: EntityId,
    vehicle: EntityId,
    force: bool,
) -> bool {
    // `Piglin.startRiding`: a baby piglin gets on top of what rides a hoglin (at most two
    // above it).
    let mut vehicle = vehicle;
    if ents
        .mob(passenger)
        .is_some_and(|m| m.kind == Kind::Piglin && m.baby)
        && ents.mob(vehicle).is_some_and(|m| m.kind == Kind::Hoglin)
    {
        for _ in 0..2 {
            match ents.passengers_of(vehicle).first() {
                Some(&p) => vehicle = p,
                None => break,
            }
        }
    }
    if passenger == vehicle || ents.vehicle_of(passenger) == Some(vehicle) {
        return false;
    }
    // No loops: the vehicle must not already ride the passenger.
    let mut up = Some(vehicle);
    while let Some(v) = up {
        if v == passenger {
            return false;
        }
        up = ents.vehicle_of(v);
    }
    // `canRide`: not during the boarding cooldown; the wither, the warden and the dragon never
    // get on by themselves.
    let cannot_ride = ents.mob(passenger).is_some_and(|m| {
        m.boarding_cooldown > 0 || matches!(m.kind, Kind::Wither | Kind::Warden | Kind::EnderDragon)
    });
    if !force && (cannot_ride || !can_add_passenger(ents, vehicle)) {
        return false;
    }
    if !riding_event(
        ents,
        env.hook_world.level,
        crate::hooks::EventKind::VehicleEnter,
        passenger,
        vehicle,
    ) {
        return false;
    }
    if ents.vehicle_of(passenger).is_some() && stop_riding(ents, env, passenger).is_none() {
        return false;
    }
    // Either the enter listener or the previous vehicle's exit listener can discard a participant.
    if [passenger, vehicle]
        .into_iter()
        .any(|id| !ents.store.contains(id) || ents.store.detached(id))
    {
        return false;
    }
    let is_player = ents.player(passenger).is_some();
    let first = is_player && ents.player_goes_first(vehicle);
    let scale = ents
        .player(passenger)
        .map(|p| crate::effect::attribute_map::scale_of(&p.survival.effects.modifiers));
    if let Some(mut e) = ents.store.get_mut(passenger) {
        e.set_pose(Pose::Standing);
        if let Some(scale) = scale
            && e.as_ref().pose() == Pose::Standing
        {
            e.set_dims(crate::player_size::scaled_dimensions(Pose::Standing, scale));
        }
        e.set_flags(EntityFlags::PASSENGER, true);
    }
    let ghast = ents
        .mob(vehicle)
        .is_some_and(|m| m.kind == Kind::HappyGhast);
    if ghast {
        let first = ents.passengers_of(vehicle).is_empty();
        crate::mob::fam::mount::ghast::add_passenger(ents, env, vehicle, first);
    }
    ents.add_passenger(passenger, vehicle, first);
    // `AbstractHorse.addPassenger`: the passenger looks where the horse looked at the start
    // of its last tick (`absSnapRotationTo(getViewYRot(0), getViewXRot(0))`).
    let horse_view = ents.mob(vehicle).and_then(|m| {
        if crate::mob::fam::companion::is_horse(m.kind) {
            Some(crate::mob::fam::companion::st(m).view_rot_o)
        } else {
            crate::mob::fam::mount::camel::camel(m).map(|c| c.view_rot_o)
        }
    });
    if let Some([y, x]) = horse_view
        && let Some(mut p) = ents.store.get_mut(passenger)
    {
        // `absSnapRotationTo` leaves a mob's head yaw (a player's head follows its yaw).
        let y_head_rot = if is_player {
            y % 360.0
        } else {
            p.as_ref().rot().y_head_rot
        };
        p.set_rot(Rotation {
            y_rot: y % 360.0,
            x_rot: x.clamp(-90.0, 90.0) % 360.0,
            y_head_rot,
        });
    }
    if ghast {
        crate::mob::fam::mount::ghast::passenger_added(ents, vehicle);
    }
    if let Some(at) = ents.store.get(vehicle).map(|e| e.pos()) {
        let event = crate::game_events::events().entity_mount;
        crate::output::game_event(env.out, event, at, Some(passenger));
    }
    // `STARTED_RIDING` of every player riding the vehicle, directly or not
    // (`getIndirectPassengersStream`).
    let mut riders = vec![vehicle];
    let mut i = 0;
    while let Some(&v) = riders.get(i) {
        i += 1;
        riders.extend_from_slice(ents.passengers_of(v));
    }
    for &rider in riders.iter().skip(1) {
        if let Some(p) = ents.player_mut(rider) {
            p.advancements
                .trigger_player(crate::state::advancements::trigger::TriggerKind::STARTED_RIDING);
        }
    }
    if let Some(p) = ents.player_mut(passenger) {
        p.connection.movement.passenger = true;
    }
    // `Mob.startRiding`: a leashed mob drops its lead (where it stood).
    if ents.mob(passenger).is_some() {
        crate::mob::tame::drop_leash(ents, env, passenger, true);
    }
    // `ServerPlayer.startRiding` places the player at once (`positionRider`); other
    // passengers wait for their `rideTick`.
    if ents.player(passenger).is_some() {
        position_rider(env.data, ents, vehicle, passenger);
        // `connection.teleport(position, ZERO, 0, 0, Relative.ROTATION)`: the client takes
        // the seat before it learns that it rides.
        if let Some(seat) = ents.store.get(passenger).map(|e| e.pos()) {
            use hybrid_protocol::packets::play::clientbound::relative;
            Game::teleport_within_world(
                ents,
                passenger,
                seat,
                0.0,
                0.0,
                relative::Y_ROT | relative::X_ROT,
            );
        }
        // `sendActiveEffects` of a living vehicle, then the vehicle's passengers to the player
        // at once (before the tracking's).
        crate::effect::living::send_vehicle_effects(ents, passenger, vehicle, true);
        if let Some(p) = ents.player(passenger)
            && let Some(packet) = set_passengers(ents, vehicle)
        {
            p.connection.sink.send(&packet);
        }
    }
    send_passengers(ents, env, vehicle);
    // `Mob.startRiding`: a leashed mob drops its lead.
    if ents.mob(passenger).is_some() && ents.is_leashed(passenger) {
        crate::mob::tame::drop_leash(ents, env, passenger, true);
    }
    true
}

/// The level whose blocks plugins read during the events of a step with `env`.
fn event_level<'a>(env: &Env<'a>) -> Option<&'a crate::state::Level> {
    env.hook_world.level.or(env.level)
}

/// The plugins' `VEHICLE_ENTER` or `VEHICLE_EXIT` event ([`crate::hooks::EventKind`]) of
/// `passenger` and `vehicle`: whether it may. Without listeners one branch.
/// `level`: the level whose blocks plugins read meanwhile (its entities are `ents`).
fn riding_event(
    ents: &mut Entities,
    level: Option<&crate::state::Level>,
    kind: crate::hooks::EventKind,
    passenger: EntityId,
    vehicle: EntityId,
) -> bool {
    let Some(hooks) = ents.hooks_for(kind) else {
        return true;
    };
    let (Some(p), Some(v)) = (ents.store.get(passenger), ents.store.get(vehicle)) else {
        return true;
    };
    let mut ev = crate::hooks::Event {
        entity: p.uuid(),
        entity_type: p.kind().name().to_owned(),
        other: v.uuid(),
        other_type: v.kind().name().to_owned(),
        ..crate::hooks::Event::new(kind)
    };
    let exit = kind == crate::hooks::EventKind::VehicleExit;
    if exit {
        ents.leaving.push(passenger);
    }
    hooks.event_entities(level, ents, &mut ev);
    if exit {
        ents.leaving.pop();
    }
    !ev.cancelled
}

/// `stopRiding` of a player that lies down in a bed: the players near the vehicle see it get off.
/// The exit event cannot be cancelled here.
pub fn stop_riding_in_level(level: &mut crate::state::Level, passenger: EntityId) {
    let Some(vehicle) = level.entities.vehicle_of(passenger) else {
        return;
    };
    level.with_lent_entities(|level, ents| {
        stop_riding_lent(ents, level, passenger);
        remove_silently(ents, passenger);
    });
    let Some(packet) = set_passengers(&level.entities, vehicle) else {
        return;
    };
    // `ServerEntity.sendChanges`: to the players that track the vehicle.
    let with_self = level.entities.player(vehicle).is_some();
    level.tracking_effects.push(Effect::Tracking {
        entity: vehicle,
        with_self,
        packet: SharedPacket::of(&packet),
    });
}

/// `removePassenger`: the passenger may not get on a vehicle by itself for 60 ticks (players
/// reset it in `removeVehicle`; only mobs board by themselves).
pub fn passenger_removed(ents: &mut Entities, passenger: EntityId) {
    if let Some(mut e) = ents.store.get_mut(passenger) {
        e.set_flags(EntityFlags::PASSENGER, false);
    }
    if let Some(p) = ents.player_mut(passenger) {
        p.connection.movement.passenger = false;
    }
    if let Some(m) = ents.mob_mut(passenger) {
        m.boarding_cooldown = 60;
    }
}

/// `stopRiding`: `passenger` gets off and is placed at the dismount location. Returns the
/// old vehicle; `None` also when a plugin cancelled it (`VEHICLE_EXIT`: it stays, its
/// client is corrected).
/// `LivingEntity.baseTick` with the eyes under water (no bubble column): a passenger of a
/// vehicle in `#dismounts_underwater` gets off.
pub fn dismount_underwater(ents: &mut Entities, env: &mut Env<'_>, passenger: EntityId) {
    if let Some(v) = ents.vehicle_of(passenger)
        && ents.store.get(v).is_some_and(|e| {
            crate::status::entity_in_tag(
                env.data,
                e.kind(),
                hybrid_data::tags::entity_type::DISMOUNTS_UNDERWATER,
            )
        })
    {
        stop_riding(ents, env, passenger);
    }
}

pub fn stop_riding(
    ents: &mut Entities,
    env: &mut Env<'_>,
    passenger: EntityId,
) -> Option<EntityId> {
    let vehicle = ents.vehicle_of(passenger)?;
    let allowed = riding_event(
        ents,
        event_level(env),
        crate::hooks::EventKind::VehicleExit,
        passenger,
        vehicle,
    );
    // Removing the vehicle already unlinked its passengers, even if the event was cancelled.
    if ents.vehicle_of(passenger).is_none() {
        return Some(vehicle);
    }
    if !allowed {
        // `removeVehicle` posts it also when the passenger was put back.
        post_dismount(ents, env, passenger, vehicle);
        send_passengers(ents, env, vehicle);
        return None;
    }
    dismount(ents, env, passenger)
}

/// [`stop_riding`] after its exit event.
fn dismount(ents: &mut Entities, env: &mut Env<'_>, passenger: EntityId) -> Option<EntityId> {
    let vehicle = ents.remove_passenger(passenger)?;
    passenger_removed(ents, passenger);
    if ents
        .mob(vehicle)
        .is_some_and(|m| m.kind == Kind::HappyGhast)
    {
        crate::mob::fam::mount::ghast::passenger_removed(ents, env, vehicle);
    }
    post_dismount(ents, env, passenger, vehicle);
    crate::effect::living::send_vehicle_effects(ents, passenger, vehicle, false);
    send_passengers(ents, env, vehicle);
    tell_off(ents, passenger, vehicle);
    crate::decoration::cushion::passenger_left(ents, env, vehicle);
    // `LivingEntity.stopRiding`: only living passengers are placed (`dismountVehicle`); the
    // others stay where they are.
    let blocks = EnvBlocks(env.blocks, env.border);
    if is_living(ents, passenger)
        && let Some(target) = dismount_vehicle(ents, &blocks, env.data, vehicle, passenger)
    {
        dismount_to(ents, env.hooks, event_level(env), passenger, target);
    }
    Some(vehicle)
}

/// `removeVehicle`'s `entity_dismount` at the vehicle.
fn post_dismount(ents: &mut Entities, env: &mut Env<'_>, passenger: EntityId, vehicle: EntityId) {
    let generic = crate::hooks::EventKind::GenericGameEvent;
    if ents.hooks_for(generic).is_some() {
        queue_dismount(ents, env.level, passenger, vehicle);
    } else if let Some(at) = ents.store.get(vehicle).map(|e| e.pos()) {
        let event = crate::game_events::events().entity_dismount;
        crate::output::game_event(env.out, event, at, Some(passenger));
    }
}

/// `ServerPlayer.removeVehicle`: a player learns at once that it is off `vehicle`, before the
/// dismount teleport. A client that still rides ignores the teleport's position
/// (`handleMovePlayer`), answers with its seat and stays in the vehicle.
fn tell_off(ents: &Entities, passenger: EntityId, vehicle: EntityId) {
    if let Some(p) = ents.player(passenger)
        && let Some(packet) = set_passengers(ents, vehicle)
    {
        p.connection.sink.send(&packet);
    }
}

fn is_living(ents: &Entities, id: EntityId) -> bool {
    ents.store.get(id).is_some_and(|e| e.kind().is_living())
}

/// `Entity.setRemoved` of `id`, about to leave the world for good: it gets off its vehicle, then
/// its passengers get off it. Every `entity_dismount` waits for
/// [`crate::level::Level::post_dismounts`]. An entity unloaded with its chunk stays on its
/// vehicle and never comes here.
pub fn leave_removed(ents: &mut Entities, level: Option<&crate::state::Level>, id: EntityId) {
    if ents.riding_is_empty() {
        return;
    }
    leave_vehicle(ents, level, id);
    eject_from_removed(ents, level, id, true);
}

/// `removeVehicle` of a passenger that is destroyed or about to teleport to another world: its
/// exit event fires with the blocks of `level`, cancelling it changes nothing, and it gets off
/// where it is.
fn leave_vehicle(ents: &mut Entities, level: Option<&crate::state::Level>, id: EntityId) {
    let Some(vehicle) = ents.vehicle_of(id) else {
        return;
    };
    // Removed by a handler of its own exit event: that event is this one.
    if !ents.leaving.contains(&id) {
        riding_event(
            ents,
            level,
            crate::hooks::EventKind::VehicleExit,
            id,
            vehicle,
        );
    }
    // The handler may have removed the vehicle or the passenger itself.
    if ents.vehicle_of(id) == Some(vehicle) {
        get_off(ents, level, id, vehicle, false);
    }
}

/// [`stop_riding`] with only the entities and the blocks of their `level` at hand: the game
/// event and the sounds wait for [`crate::level::Level::post_dismounts`], and the vehicle's
/// viewers are not told.
pub fn stop_riding_lent(ents: &mut Entities, level: &crate::state::Level, passenger: EntityId) {
    let Some(vehicle) = ents.vehicle_of(passenger) else {
        return;
    };
    let exit = crate::hooks::EventKind::VehicleExit;
    let allowed = riding_event(ents, Some(level), exit, passenger, vehicle);
    // The handler removed the vehicle or the passenger.
    if ents.vehicle_of(passenger) != Some(vehicle) {
        return;
    }
    if !allowed {
        queue_dismount(ents, Some(level), passenger, vehicle);
        return;
    }
    get_off(ents, Some(level), passenger, vehicle, false);
    if is_living(ents, passenger)
        && let Some(target) = dismount_vehicle(ents, level, level.game_data(), vehicle, passenger)
    {
        place(ents, Some(level), passenger, target);
    }
}

/// [`eject_passengers`] like [`stop_riding_lent`].
pub fn eject_passengers_lent(ents: &mut Entities, level: &crate::state::Level, vehicle: EntityId) {
    for p in ents.passengers_of(vehicle).to_vec().into_iter().rev() {
        if ents.vehicle_of(p) == Some(vehicle) {
            stop_riding_lent(ents, level, p);
        }
    }
}

/// Takes `passenger` off whatever it rides although a plugin cancelled that.
pub fn remove_silently(ents: &mut Entities, passenger: EntityId) {
    if ents.remove_passenger(passenger).is_some() {
        passenger_removed(ents, passenger);
    }
}

/// `getPassengers().forEach(Entity::stopRiding)` of the removed `vehicle`. A passenger whose
/// exit event is running stays where it is, as on Paper: its `stopRiding` finds the vehicle no
/// longer valid, and the step that fired the event finds it off already. Not `destroyed` but
/// unloaded with its player, like its passengers: no game event.
pub fn eject_from_removed(
    ents: &mut Entities,
    level: Option<&crate::state::Level>,
    vehicle: EntityId,
    destroyed: bool,
) {
    let riding = |ents: &Entities, p| ents.vehicle_of(p) == Some(vehicle);
    for p in ents.passengers_of(vehicle).to_vec() {
        if ents.leaving.contains(&p) || !riding(ents, p) {
            continue;
        }
        let allowed = riding_event(
            ents,
            level,
            crate::hooks::EventKind::VehicleExit,
            p,
            vehicle,
        );
        // Else the handler removed the vehicle or the passenger itself.
        if riding(ents, p) {
            detach(ents, p, vehicle, true);
            if destroyed {
                queue_dismount(ents, level, p, vehicle);
            }
            told(ents, p, vehicle);
            // Cancelled, Paper finds it off next tick, where it is.
            if allowed && is_living(ents, p) {
                let blocks = level.map(|l| l as &dyn crate::mob::physics::Blocks);
                if let Some(target) = removed_vehicle_spot(ents, blocks, vehicle, p) {
                    place(ents, level, p, target);
                }
            }
        }
    }
    for p in ents.passengers_of(vehicle).to_vec() {
        if destroyed {
            queue_dismount(ents, level, p, vehicle);
        }
        ents.remove_passenger(p);
        passenger_removed(ents, p);
    }
}

/// `passenger` is off `vehicle` (`removed`: which is being removed), with only the entities at
/// hand: the other players learn it from the removal of one of the two.
fn get_off(
    ents: &mut Entities,
    level: Option<&crate::state::Level>,
    passenger: EntityId,
    vehicle: EntityId,
    removed: bool,
) {
    detach(ents, passenger, vehicle, removed);
    queue_dismount(ents, level, passenger, vehicle);
    told(ents, passenger, vehicle);
}

/// [`get_off`] up to its game event.
fn detach(ents: &mut Entities, passenger: EntityId, vehicle: EntityId, removed: bool) {
    ents.remove_passenger(passenger);
    passenger_removed(ents, passenger);
    let sound = crate::mob::fam::mount::ghast::passenger_left(ents, vehicle)
        .or_else(|| crate::decoration::cushion::get_up_sound(ents, vehicle).filter(|_| !removed));
    if let (Some(sound), Some(v)) = (sound, ents.store.get(vehicle)) {
        ents.left_behind.push(LeftBehind::Sound {
            sound: crate::decoration::hanging::sound_id(sound),
            at: v.pos(),
        });
    }
}

/// `ServerPlayer.removeVehicle`: what a player that got off learns.
fn told(ents: &mut Entities, passenger: EntityId, vehicle: EntityId) {
    crate::effect::living::send_vehicle_effects(ents, passenger, vehicle, false);
    tell_off(ents, passenger, vehicle);
}

/// `removeVehicle`'s `entity_dismount` at the vehicle, for when the level is at hand again.
fn queue_dismount(
    ents: &mut Entities,
    level: Option<&crate::state::Level>,
    passenger: EntityId,
    vehicle: EntityId,
) {
    if let (Some(p), Some(v)) = (ents.store.get(passenger), ents.store.get(vehicle)) {
        let (uuid, at) = (p.uuid(), v.pos());
        let event = crate::game_events::events().entity_dismount;
        // The plugins hear it now, before what the passenger does next.
        let radius = match level {
            Some(level) => match level.game_event_radius(Some(ents), event, at, uuid) {
                Some(radius) => Some(radius),
                None => return,
            },
            None => None,
        };
        ents.left_behind.push(LeftBehind::Event {
            event,
            source: passenger,
            uuid,
            at,
            radius,
        });
    }
}

/// [`dismount_to`] with the hooks of the entities.
fn place(
    ents: &mut Entities,
    level: Option<&crate::state::Level>,
    passenger: EntityId,
    target: Vec3,
) {
    match ents.hooks_for(crate::hooks::EventKind::PlayerTeleport) {
        Some(hooks) => dismount_to(ents, &*hooks, level, passenger, target),
        None => dismount_to(ents, &crate::hooks::NoHooks, level, passenger, target),
    }
}

/// `ejectPassengers` (a rail or a sinking boat ejects): each [`stop_riding`].
pub fn eject_passengers(ents: &mut Entities, env: &mut Env<'_>, vehicle: EntityId) {
    for p in ents.passengers_of(vehicle).to_vec().into_iter().rev() {
        // Else the handler of another passenger's exit took it off.
        if ents.vehicle_of(p) == Some(vehicle) {
            stop_riding(ents, env, p);
        }
    }
}

/// [`eject_passengers`] of a `vehicle` about to leave for another world: the exit events cannot
/// be cancelled, for its passengers travel each on their own.
pub fn eject_travellers(ents: &mut Entities, env: &mut Env<'_>, vehicle: EntityId) {
    for p in ents.passengers_of(vehicle).to_vec().into_iter().rev() {
        if ents.vehicle_of(p) == Some(vehicle) {
            let exit = crate::hooks::EventKind::VehicleExit;
            riding_event(ents, event_level(env), exit, p, vehicle);
        }
        if ents.vehicle_of(p) == Some(vehicle) {
            dismount(ents, env, p);
        }
    }
}

/// `instanceof Animal`: the entity types whose class extends `Animal` (not villagers, golems,
/// fish, bats, allays or armor stands).
fn is_animal(kind: hybrid_data::entity::EntityTypeId) -> bool {
    matches!(
        kind.name().strip_prefix("minecraft:").unwrap_or(""),
        "armadillo"
            | "axolotl"
            | "bee"
            | "camel"
            | "camel_husk"
            | "cat"
            | "chicken"
            | "cow"
            | "donkey"
            | "fox"
            | "frog"
            | "goat"
            | "happy_ghast"
            | "hoglin"
            | "horse"
            | "llama"
            | "mooshroom"
            | "mule"
            | "nautilus"
            | "ocelot"
            | "panda"
            | "parrot"
            | "pig"
            | "polar_bear"
            | "rabbit"
            | "sheep"
            | "skeleton_horse"
            | "sniffer"
            | "strider"
            | "trader_llama"
            | "turtle"
            | "wolf"
            | "zombie_horse"
            | "zombie_nautilus"
    )
}

/// `positionRider` of every passenger of `vehicle`.
pub fn position_riders_of(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    vehicle: EntityId,
) {
    position_riders(data, ents, vehicle, None);
}

/// `vehicle.positionRider(passenger)` of one passenger (`Entity.rideTick`).
pub fn position_rider(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    vehicle: EntityId,
    passenger: EntityId,
) {
    position_riders(data, ents, vehicle, Some(passenger));
}

/// `positionRider` of the passengers of `vehicle` (only `only` when given).
fn position_riders(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    vehicle: EntityId,
    only: Option<EntityId>,
) {
    let list: Vec<EntityId> = ents.passengers_of(vehicle).to_vec();
    let Some(v) = ents.store.get(vehicle) else {
        return;
    };
    let vpos = v.pos();
    let y_rot = v.rot().y_rot;
    let height = v.dims().height;
    let v_width = v.dims().width;
    let count = list.len();
    let now = ents.game_time;
    // `AbstractHorse.positionRider`: living passengers turn their body with the horse.
    let horse_body_rot = ents
        .mob(vehicle)
        .and_then(|m| m.kind.is_abstract_horse().then_some(m.y_body_rot));
    let boat = ents
        .boat(vehicle)
        .map(|b| (b.delta_rotation, b.kind.max_passengers()));
    for (i, &p) in list.iter().enumerate() {
        if only.is_some_and(|o| o != p) {
            continue;
        }
        let attach = if let Some(b) = ents.boat(vehicle) {
            let animal = ents.store.get(p).is_some_and(|e| is_animal(e.kind()));
            Game::passenger_offset(b, y_rot, count, i, animal)
        } else if ents.minecart(vehicle).is_some() {
            Vec3::new(0.0, Game::passenger_height(ents, p), 0.0)
        } else if let Some(m) = ents.mob(vehicle) {
            // `getScale() * getAgeScale()`.
            let attr = crate::effect::attribute_map::scale_of(&m.effects.modifiers);
            let scale = attr as f32 * age_scale(m);
            if matches!(m.kind, Kind::Camel | Kind::CamelHusk) {
                let animal = ents.store.get(p).is_some_and(|e| is_animal(e.kind()));
                let point = camel_passenger_point(m, i, count, animal, height, scale, now);
                turn_point(point, y_rot)
            } else if let Some(size) = crate::mob::fam::undead::cubes::cube_size(m) {
                // `AbstractCubeMob.getPassengerAttachmentPoint`.
                Vec3::new(
                    0.0,
                    f64::from(height) - 0.015_625 * f64::from(size) * f64::from(scale),
                    0.0,
                )
            } else {
                let base = turn_point(mob_passenger_point(m, i, height), y_rot);
                if crate::mob::fam::companion::is_horse(m.kind) {
                    base + crate::mob::fam::companion::horse::rearing_offset(m, y_rot, scale)
                } else {
                    base
                }
            }
        } else {
            Vec3::new(0.0, f64::from(height), 0.0)
        };
        let target = vpos + attach - Vec3::new(0.0, vehicle_attachment(ents, p, v_width), 0.0);
        if let Some(mut e) = ents.store.get_mut(p) {
            e.set_pos(target);
        }
        if let Some((delta, max)) = boat {
            boat_turn_mob(data, ents, p, y_rot, delta, count == max);
        }
        if let Some(rot) = horse_body_rot {
            if let Some(m) = ents.mob_mut(p) {
                m.y_body_rot = rot;
            } else if let Some(pl) = ents.player_mut(p) {
                pl.survival.y_body_rot = rot;
            }
        }
    }
}

/// `AbstractBoat.positionRider` for a mob passenger (players turn on their client): unless it
/// is in `#can_turn_in_boats` it turns with the boat (`deltaRotation`), then `clampRotation`
/// faces its body and yaw where the boat looks (an animal in a full boat sideways, by the
/// parity of its id) and `clampHeadRotationToBody`.
fn boat_turn_mob(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    p: EntityId,
    boat_y_rot: f32,
    delta: f32,
    full: bool,
) {
    let Some(e) = ents.store.get(p) else {
        return;
    };
    let kind = e.kind();
    if ents.mob(p).is_none()
        || crate::status::entity_in_tag(
            data,
            kind,
            hybrid_data::tags::entity_type::CAN_TURN_IN_BOATS,
        )
    {
        return;
    }
    let body = if full && is_animal(kind) {
        boat_y_rot
            + if e.network_id().0 % 2 == 0 {
                90.0
            } else {
                270.0
            }
    } else {
        boat_y_rot
    };
    let mut rot = e.rot();
    let Some(m) = ents.mob_mut(p) else {
        return;
    };
    // `setYRot(yRot + deltaRotation)`, `setYHeadRot(yHeadRot + deltaRotation)`.
    rot.y_head_rot += delta;
    m.y_body_rot = body;
    rot.y_rot = body;
    let limit = crate::mob::kinds::max_head_y_rot(m);
    let d = hybrid_base::math::wrap_degrees_f(body - rot.y_head_rot);
    rot.y_head_rot = rot.y_head_rot + d - d.clamp(-limit, limit);
    if let Some(mut e) = ents.store.get_mut(p) {
        e.set_rot(rot);
    }
}

/// Places the passengers of every vehicle after the vehicles moved (`rideTick`): from the
/// lowest vehicle up (`tickPassenger` places a passenger before its own passengers), so a
/// stack of riders sits on where its vehicles are now.
pub fn position_all_riders(data: Option<&hybrid_gamedata::GameData>, ents: &mut Entities) {
    if ents.riding_is_empty() {
        return;
    }
    let vehicles = ents.vehicles();
    let mut stack: Vec<EntityId> = vehicles
        .iter()
        .rev()
        .copied()
        .filter(|&v| ents.vehicle_of(v).is_none())
        .collect();
    while let Some(v) = stack.pop() {
        position_riders_of(data, ents, v);
        stack.extend(ents.passengers_of(v).iter().rev().copied());
    }
}

/// What the entity tick walk asks the world loop to do next ([`TickWalk::next`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Walk {
    /// Tick this entity: on its own (`tickNonPassenger`) or as a passenger (`rideTick`, its
    /// vehicle places it right after).
    Tick { id: EntityId, passenger: bool },
    /// `stopRiding` of this entity, then go on.
    StopRiding(EntityId),
    /// A player with the sneak key down gets off (`Player.rideTick`'s `wantsToStopRiding`).
    SneakOff(EntityId),
    /// The unit of the last root (it and its passengers) is through.
    UnitEnd,
}

#[derive(Clone, Copy, Debug)]
enum Step {
    /// An entity of the tick order.
    Root(EntityId),
    /// A root whose vehicle is gone: it ticks on its own after `stopRiding`.
    Alone(EntityId),
    /// `tickPassenger(vehicle, id)`.
    Passenger { id: EntityId, vehicle: EntityId },
    /// After the passenger's tick: `getVehicle().positionRider(this)`, from `before` for the
    /// riding statistics of a player.
    Position { id: EntityId, before: Vec3 },
    /// `for (Entity passenger : entity.getPassengers())`: the list after the entity ticked.
    Passengers(EntityId),
}

/// `ServerLevel`'s entity walk: `entityTickList.forEach` over the tick order skips the
/// passengers of a vehicle that is there (one whose vehicle is gone gets off and ticks on its
/// own); after each entity its passengers tick (`tickPassenger`, recursively: the leave
/// check, only players and entities of the tick list, `rideTick`, then `positionRider`).
/// So an entity that boards a vehicle later in the list ticks twice in that tick.
/// The steps live in one reused stack.
#[derive(Debug, Default)]
pub struct TickWalk {
    stack: Vec<Step>,
    /// A root's unit started and has not ended.
    in_unit: bool,
}

impl TickWalk {
    /// The next thing to do, `None` when the walk is through.
    pub fn next(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        ents: &mut Entities,
        cursor: &mut TickCursor,
    ) -> Option<Walk> {
        let walk = self.step(game_data, ents, cursor);
        if walk.is_some() {
            self.in_unit = true;
            return walk;
        }
        // `Walk::UnitEnd` after every unit, the last one included.
        std::mem::take(&mut self.in_unit).then_some(Walk::UnitEnd)
    }

    /// The entity just handed out left this world in its tick (`handlePortal`'s
    /// `teleportCrossDimension` ejects its passengers there): they do not ride it here any
    /// more, so their ride ticks of this walk fall away.
    pub fn left_world(&mut self, vehicle: EntityId) {
        if matches!(self.stack.last(), Some(Step::Passengers(v)) if *v == vehicle) {
            self.stack.pop();
        }
    }

    /// The next tick or `stopRiding` of the walk; `None` at the end of a unit (and of the
    /// walk).
    fn step(
        &mut self,
        data: Option<&hybrid_gamedata::GameData>,
        ents: &mut Entities,
        cursor: &mut TickCursor,
    ) -> Option<Walk> {
        loop {
            let step = match self.stack.pop() {
                Some(s) => s,
                None if self.in_unit => return None,
                None => Step::Root(ents.store.next_to_tick(cursor)?),
            };
            match step {
                Step::Root(id) => {
                    // While nobody rides there is no lookup (the entity may still take a
                    // passenger in its tick).
                    if !ents.riding_is_empty()
                        && let Some(v) = ents.vehicle_of(id)
                    {
                        if ents.store.contains(v) {
                            continue;
                        }
                        self.stack.push(Step::Alone(id));
                        return Some(Walk::StopRiding(id));
                    }
                    self.stack.push(Step::Passengers(id));
                    crate::mob::activation::prefetch_ahead(ents, id);
                    return Some(Walk::Tick {
                        id,
                        passenger: false,
                    });
                }
                Step::Alone(id) => {
                    self.stack.push(Step::Passengers(id));
                    return Some(Walk::Tick {
                        id,
                        passenger: false,
                    });
                }
                Step::Passenger { id, vehicle } => {
                    if !ents.store.contains(id) {
                        continue;
                    }
                    if ents.vehicle_of(id) != Some(vehicle) {
                        if ents.vehicle_of(id).is_some() {
                            return Some(Walk::StopRiding(id));
                        }
                        continue;
                    }
                    let player = ents.player(id);
                    if player.is_none() && !ents.store.is_ticking(id) {
                        continue;
                    }
                    // `Player.rideTick`: `wantsToStopRiding` (`isShiftKeyDown`: the last
                    // input packet or the interact packet's secondary action) gets off
                    // instead; the key stays down until a packet lets go of it.
                    if player.is_some()
                        && ents
                            .store
                            .get(id)
                            .is_some_and(|e| e.flags().contains(EntityFlags::CROUCHING))
                    {
                        self.stack.push(Step::Passengers(id));
                        return Some(Walk::SneakOff(id));
                    }
                    let before = ents.store.get(id).map_or(Vec3::ZERO, |e| e.pos());
                    // `Entity.rideTick`: no motion of its own before the tick, for every
                    // kind of passenger (a player's hurt packet sends this motion).
                    if let Some(mut e) = ents.store.get_mut(id) {
                        e.set_velocity(Vec3::ZERO);
                    }
                    self.stack.push(Step::Passengers(id));
                    self.stack.push(Step::Position { id, before });
                    return Some(Walk::Tick {
                        id,
                        passenger: true,
                    });
                }
                Step::Position { id, before } => {
                    if let Some(v) = ents.vehicle_of(id) {
                        position_rider(data, ents, v, id);
                        if ents.player(id).is_some() {
                            riding_statistics(ents, id, v, before);
                        }
                    }
                }
                Step::Passengers(v) => {
                    if ents.riding_is_empty() {
                        continue;
                    }
                    self.stack.extend(
                        ents.passengers_of(v)
                            .iter()
                            .rev()
                            .map(|&id| Step::Passenger { id, vehicle: v }),
                    );
                }
            }
        }
    }
}

/// `ServerPlayer.checkRidingStatistics` of a player that rode `vehicle` from `before`.
fn riding_statistics(ents: &mut Entities, id: EntityId, vehicle: EntityId, before: Vec3) {
    let Some(after) = ents.store.get(id).map(|e| e.pos()) else {
        return;
    };
    let (dx, dy, dz) = (after.x - before.x, after.y - before.y, after.z - before.z);
    // `didNotMove`.
    if dx == 0.0 && dy == 0.0 && dz == 0.0 {
        return;
    }
    if let Some(stat) = riding_stat(ents, vehicle)
        && let Some(p) = ents.player_mut(id)
    {
        // `Math.round((float)Math.sqrt(...) * 100.0F)`.
        #[allow(clippy::as_conversions, reason = "Java's primitive cast")]
        let cm = (((dx * dx + dy * dy + dz * dz).sqrt() as f32) * 100.0).round() as i32;
        p.stats.award(stat, cm);
    }
}

/// The distance statistic of riding `vehicle`.
fn riding_stat(ents: &Entities, vehicle: EntityId) -> Option<crate::stats::Stat> {
    use crate::stats::custom;
    if ents.minecart(vehicle).is_some() {
        return Some(custom::MINECART_ONE_CM);
    }
    if ents.boat(vehicle).is_some() {
        return Some(custom::BOAT_ONE_CM);
    }
    Some(match ents.mob(vehicle)?.kind {
        Kind::Pig => custom::PIG_ONE_CM,
        Kind::Horse
        | Kind::Donkey
        | Kind::Mule
        | Kind::SkeletonHorse
        | Kind::ZombieHorse
        | Kind::Llama
        | Kind::TraderLlama
        | Kind::Camel
        | Kind::CamelHusk => custom::HORSE_ONE_CM,
        Kind::Strider => custom::STRIDER_ONE_CM,
        Kind::HappyGhast => custom::HAPPY_GHAST_ONE_CM,
        Kind::Nautilus | Kind::ZombieNautilus => custom::NAUTILUS_ONE_CM,
        _ => return None,
    })
}

/// Whether `player` controls `vehicle` (the first passenger of a boat or a saddled pig).
pub fn controls(ents: &Entities, player: EntityId, vehicle: EntityId) -> bool {
    if ents.passengers_of(vehicle).first() != Some(&player) {
        return false;
    }
    if ents.boat(vehicle).is_some() {
        return true;
    }
    if crate::mob::fam::rider_controls(ents, player, vehicle) {
        return true;
    }
    ents.mob(vehicle).is_some_and(|m| {
        (m.kind == Kind::Pig
            && crate::mob::equipment::is_saddled(m)
            && holds_carrot_on_a_stick(ents, player))
            || (m.kind == Kind::Strider
                && !m
                    .equipment
                    .get(crate::item::EquipmentSlot::Saddle)
                    .is_empty()
                && holds_item(
                    ents,
                    player,
                    hybrid_data::item::ids::WARPED_FUNGUS_ON_A_STICK.0,
                ))
            || (m.kind.family() != crate::mob::Family::Classic
                && crate::mob::fam::rider_controls_mob(m))
    })
}

/// Whether a player holds `item` in either hand.
fn holds_item(ents: &Entities, player: EntityId, item: u16) -> bool {
    let Some(p) = ents.player(player) else {
        return false;
    };
    [
        crate::item::EquipmentSlot::MainHand,
        crate::item::EquipmentSlot::OffHand,
    ]
    .iter()
    .any(|&s| p.inventory.equipment(s).item == item)
}

/// `Pig.getControllingPassenger`: the player holds a carrot on a stick in either hand.
fn holds_carrot_on_a_stick(ents: &Entities, player: EntityId) -> bool {
    let Some(p) = ents.player(player) else {
        return false;
    };
    let id = hybrid_data::item::ids::CARROT_ON_A_STICK.0;
    [
        crate::item::EquipmentSlot::MainHand,
        crate::item::EquipmentSlot::OffHand,
    ]
    .iter()
    .any(|&s| p.inventory.equipment(s).item == id)
}

/// `FoodOnAStickItem.use`: the pig (carrot on a stick) or strider (warped fungus on a stick)
/// the player steers gets a boost; the stick loses 7 (carrot) or 1 (fungus) durability and
/// turns into a fishing rod when it breaks.
pub fn boost(
    ents: &mut Entities,
    env: &mut Env<'_>,
    player: EntityId,
    stack: &mut crate::item::ItemStack,
    creative: bool,
    hand: hybrid_protocol::packets::play::serverbound::Hand,
) -> bool {
    let Some(vehicle) = ents.vehicle_of(player) else {
        return false;
    };
    if !controls(ents, player, vehicle) {
        return false;
    }
    let Some(m) = ents.mob_mut(vehicle) else {
        return false;
    };
    // `vehicle.is(canInteractWith)` and `consumeItemDamage`.
    let fungus = stack.item == hybrid_data::item::ids::WARPED_FUNGUS_ON_A_STICK.0;
    let wanted = if fungus { Kind::Strider } else { Kind::Pig };
    if m.kind != wanted || m.boosting {
        return false;
    }
    let cost = if fungus { 1 } else { 7 };
    m.boosting = true;
    m.boost_time = 0;
    // 26.4 `nextIntBetweenInclusive(140, 700)`.
    m.boost_total = m.random.next_int_bounded(561) + 140;
    if let Some(mut e) = ents.store.get_mut(vehicle) {
        e.mark_data_dirty();
    }
    if creative {
        return true;
    }
    let owner = crate::gameplay_events::ItemOwner::of(ents, env.hooks, env.hook_world, player);
    let n = crate::durability::change_by(env.data, stack, cost, false, env.random, owner);
    if n == 0 {
        return true;
    }
    let d = crate::item::damage(stack) + n;
    if n > 0
        && let Some(p) = ents.player_mut(player)
    {
        // `applyDamage`: `ITEM_DURABILITY_CHANGED`, and `ITEM_BROKEN` when it breaks.
        p.advancements
            .trigger_with(TriggerKind::ITEM_DURABILITY_CHANGED, || {
                Event::ItemDurabilityChanged(stack.clone(), d)
            });
        if d >= crate::item::max_damage(stack) {
            p.stats.award(
                crate::stats::Stat::of(crate::stats::StatType::Broken, stack.item),
                1,
            );
        }
    }
    let broke = d >= crate::item::max_damage(stack);
    let before = crate::gameplay_events::before_break(env.hooks, stack);
    crate::gameplay_events::broke_in(ents, env.hooks, env.hook_world, player, before, broke);
    if broke {
        // `onEquippedItemBroken`.
        let slot = match hand {
            hybrid_protocol::packets::play::serverbound::Hand::MainHand => {
                crate::item::EquipmentSlot::MainHand
            }
            hybrid_protocol::packets::play::serverbound::Hand::OffHand => {
                crate::item::EquipmentSlot::OffHand
            }
        };
        crate::durability::broken_in_env(ents, env, player, slot);
        // `hurtAndConvertOnBreak(cost, FISHING_ROD)`: the components stay, the damage resets.
        let mut rod = stack.clone();
        rod.item = hybrid_data::item::ids::FISHING_ROD.0;
        rod.count = 1;
        crate::item::set_damage(&mut rod, 0);
        *stack = rod;
    } else {
        crate::item::set_damage(stack, d);
    }
    true
}

/// `player_command` `START_RIDING_JUMP`: the jump of a mount the player steers
/// (`getControlledVehicle`, `PlayerRideableJumping.handleStartJump`).
pub fn riding_jump(ents: &mut Entities, env: &mut Env<'_>, player: EntityId, strength: i32) {
    let Some(vehicle) = ents.vehicle_of(player) else {
        return;
    };
    if strength > 0 && controls(ents, player, vehicle) {
        crate::mob::fam::rider_jump(ents, env, vehicle, strength);
    }
}
