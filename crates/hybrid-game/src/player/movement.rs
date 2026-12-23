//! Player movement from the client, validated like Vanilla's `ServerGamePacketListenerImpl`
//! (`handleMovePlayer`, `handleAcceptTeleportPacket`, `teleport`, `tickPlayer`).
//!
//! A move is collided with the blocks like `player.move` and goes back when it ends too far
//! from the server's result ("moved wrongly") or enters a block
//! (`isEntityCollidingWithAnythingNew`), unless `movement.wrong-movement-check` is off.
//! A client that keeps its player in the air too long is kicked ([`super::floating`]). Not yet
//! ported: collisions with entities (boats, shulkers) in these checks.

use hybrid_data::names;
use hybrid_platform::time::{Duration, Instant};

use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_protocol::packets::play::clientbound::{PlayerPosition, PositionMoveRotation};
use hybrid_protocol::packets::play::serverbound::AcceptTeleportation;
use hybrid_protocol::text::Component;
use hybrid_protocol::types;

use super::sink::PacketSink;
use crate::survival::player::MoveCollision;

/// The player's `step_height` attribute default.
const PLAYER_STEP_HEIGHT: f32 = 0.6;
/// Ticks after which an unconfirmed teleport is sent again.
const TELEPORT_RESEND_TICKS: i32 = 20;
/// Ticks the server waits for `player_loaded` after joining before treating the client as loaded.
const CLIENT_LOADED_TIMEOUT: i32 = 60;

mod context;

pub use context::{FailedMove, MoveCheck, MoveContext};

pub use crate::state::player::movement::Body;

pub use crate::state::player::movement::{Kick, Movement};

impl Kick {
    /// Vanilla's `multiplayer.disconnect.invalid_player_movement`.
    pub fn invalid_movement() -> Kick {
        Kick(Box::new(Component::translatable(
            "multiplayer.disconnect.invalid_player_movement",
            vec![],
        )))
    }

    /// Vanilla's `multiplayer.disconnect.flying`.
    pub fn flying() -> Kick {
        Kick(Box::new(Component::translatable(
            "multiplayer.disconnect.flying",
            vec![],
        )))
    }

    /// Vanilla's `multiplayer.disconnect.invalid_vehicle_movement`.
    pub fn invalid_vehicle_movement() -> Kick {
        Kick(Box::new(Component::translatable(
            "multiplayer.disconnect.invalid_vehicle_movement",
            vec![],
        )))
    }
}

/// One `move_player_*` packet: position and rotation are present depending on its kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveRequest {
    /// New position (`move_player_pos`, `move_player_pos_rot`).
    pub pos: Option<Vec3>,
    /// New yaw and pitch (`move_player_rot`, `move_player_pos_rot`).
    pub rot: Option<(f32, f32)>,
    /// On ground.
    pub on_ground: bool,
    /// Horizontal collision.
    pub horizontal_collision: bool,
}

/// The most move packets of one batch the lag compensation counts, and its burst allowance.
const LAG_BURST_PACKETS: u32 = 20;
/// The longest move (squared, in blocks) whose collision [`Movement::collide_ahead`] works
/// out ahead; longer ones are rare and collide when they are handled.
const AHEAD_MAX_MOVE_SQR: f64 = 64.0 * 64.0;
/// How far (squared, in blocks) an accepted teleport puts a passenger back from its vehicle:
/// what one move may cross.
const PASSENGER_BACK_SQR: f64 = 100.0;
/// Real time per client tick.
const CLIENT_TICK: Duration = Duration::from_millis(50);

/// Ticks between two sends of the blocks below a player that stands on nothing
/// (`forceSendPlayerSupportBlocks`).
const SUPPORT_BLOCKS_INTERVAL: i32 = 200;

/// `Mth.wrapDegrees`.
pub fn wrap_degrees(angle: f32) -> f32 {
    let mut a = angle % 360.0;
    if a >= 180.0 {
        a -= 360.0;
    }
    if a < -180.0 {
        a += 360.0;
    }
    a
}

/// `Entity.absSnapRotationTo` (with `setXRot`'s clamp).
/// `PositionMoveRotation.calculateAbsolute` with `ROTATE_DELTA`: the motion turned by the
/// rotation change (`xRot`, then `yRot` of the differences in degrees).
pub fn rotate_delta(v: Vec3, diff_y_rot: f32, diff_x_rot: f32) -> Vec3 {
    let turn = |degrees: f32| {
        // `(float) Math.toRadians(degrees)`.
        #[allow(
            clippy::as_conversions,
            clippy::cast_possible_truncation,
            reason = "Java's primitive cast"
        )]
        let radians = f64::from(f64::from(degrees).to_radians() as f32);
        (
            f64::from(hybrid_base::math::cos(radians)),
            f64::from(hybrid_base::math::sin(radians)),
        )
    };
    let (cos, sin) = turn(diff_x_rot);
    let v = Vec3::new(v.x, v.y * cos + v.z * sin, v.z * cos - v.y * sin);
    let (cos, sin) = turn(diff_y_rot);
    Vec3::new(v.x * cos + v.z * sin, v.y, v.z * cos - v.x * sin)
}

pub(crate) fn snap_rotation(body: &mut Body, y_rot: f32, x_rot: f32) {
    if y_rot.is_finite() {
        body.y_rot = y_rot % 360.0;
    }
    if x_rot.is_finite() {
        body.x_rot = (x_rot.clamp(-90.0, 90.0) % 360.0).clamp(-90.0, 90.0);
    }
}

/// The id of the teleport after `last` (`++awaitingTeleport`, 0 at the highest).
pub(crate) fn next_teleport(last: i32) -> i32 {
    match last.wrapping_add(1) {
        i32::MAX => 0,
        id => id,
    }
}

fn contains_invalid_values(pos: Vec3, y_rot: f32, x_rot: f32) -> bool {
    pos.x.is_nan() || pos.y.is_nan() || pos.z.is_nan() || !y_rot.is_finite() || !x_rot.is_finite()
}

fn clamp_horizontal(v: f64) -> f64 {
    v.clamp(-3.0e7, 3.0e7)
}

fn clamp_vertical(v: f64) -> f64 {
    v.clamp(-2.0e7, 2.0e7)
}

impl Movement {
    /// The start of `handleMoveVehicle`: invalid values kick, the position is clamped to the
    /// world's limits and the rotation wrapped.
    pub fn vehicle_target(
        &mut self,
        p: &hybrid_protocol::packets::play::serverbound::MoveVehicle,
        ctx: MoveContext<'_>,
    ) -> Result<(Vec3, f32, f32), Kick> {
        let (pos, y_rot, x_rot) = (Vec3::new(p.x, p.y, p.z), p.y_rot, p.x_rot);
        if contains_invalid_values(pos, y_rot, x_rot) {
            return Err(Kick::invalid_vehicle_movement());
        }
        self.floating.flight_allowed = ctx.allow_flight;
        let pos = Vec3::new(
            clamp_horizontal(pos.x),
            clamp_vertical(pos.y),
            clamp_horizontal(pos.z),
        );
        Ok((pos, wrap_degrees(y_rot), wrap_degrees(x_rot)))
    }

    /// How far (squared) a move of the steered `vehicle` from `now` to `target` leads, the longer
    /// of the ways from `now` and from where the tick's first move found it (Vanilla: the
    /// latter).
    pub(crate) fn vehicle_way(
        &mut self,
        vehicle: hybrid_world::entity::EntityId,
        now: Vec3,
        target: Vec3,
    ) -> f64 {
        let start = match self.vehicle_start {
            Some((v, start)) if v == vehicle => start,
            _ => {
                self.vehicle_start = Some((vehicle, now));
                now
            }
        };
        target
            .distance_to_sqr(start)
            .max(target.distance_to_sqr(now))
    }

    /// State for a player that just joined at `pos`.
    pub fn new(pos: Vec3) -> Movement {
        Movement {
            first_good: pos,
            last_good: pos,
            received_move_packets: 0,
            known_move_packets: 0,
            received_position_this_tick: false,
            dropped_position_ticks: 0,
            tick_count: 0,
            last_supported_blocks_send: 0,
            awaiting_teleport: 0,
            awaiting_position: None,
            awaiting_teleport_time: 0,
            changing_dimension: false,
            client_loaded_timeout: CLIENT_LOADED_TIMEOUT,
            waiting_for_respawn: false,
            load_event_timeout: CLIENT_LOADED_TIMEOUT,
            loaded_event: None,
            moves: Vec::new(),
            passenger: false,
            known_movement: Vec3::ZERO,
            vehicle_movement: None,
            vehicle_start: None,
            received_movement_this_tick: false,
            chunk_move: false,
            path: Vec::new(),
            stuck: Vec3::ZERO,
            lag_allowance: LAG_BURST_PACKETS,
            lag_clock: None,
            warnings: hybrid_base::log_limit::LogLimit::default(),
            floating: super::floating::Floating::default(),
        }
    }

    fn warn_moved_wrongly(&mut self) {
        let what = "Player moved wrongly!";
        self.warnings.warn(what, format_args!("{what}"));
    }

    /// A teleport waits for the client's confirmation (moves are ignored meanwhile).
    pub fn awaiting_teleport(&self) -> bool {
        self.awaiting_position.is_some()
    }

    /// The teleport the server waits for the client to accept: its id and target
    /// (`awaitingTeleport`, `awaitingPositionFromClient`).
    pub fn pending_teleport(&self) -> Option<(i32, Vec3)> {
        self.awaiting_position.map(|p| (self.awaiting_teleport, p))
    }

    /// The id of the last teleport (`awaitingTeleport`).
    pub(crate) fn last_teleport(&self) -> i32 {
        self.awaiting_teleport
    }

    /// `ServerPlayer.isChangingDimension`.
    pub fn is_changing_dimension(&self) -> bool {
        self.changing_dimension
    }

    /// `teleport(TeleportTransition)` into another dimension: the player is changing
    /// dimension until the client accepts a teleport. With `wait_for_client` (servers with
    /// Paper plugins) the client also has to load the new world again, as on Paper: until then,
    /// at most [`CLIENT_LOADED_TIMEOUT`] ticks, the player takes no damage and its moves and
    /// actions are ignored. Vanilla waits only after joining and respawning.
    pub fn start_changing_dimension(&mut self, wait_for_client: bool) {
        self.dropped_position_ticks = 0;
        self.changing_dimension = true;
        // Paper's `restartClientLoadTimerAfterRespawn` here: plugins hear of the client
        // loading the new world again, and the wait for a respawn ends. A player a plugin
        // healed after death (its respawn request is refused while alive) gets its inputs
        // back; without plugins only a dead player waits, and it sends none before respawning.
        self.load_event_timeout = CLIENT_LOADED_TIMEOUT;
        self.waiting_for_respawn = false;
        if wait_for_client {
            self.client_loaded_timeout = CLIENT_LOADED_TIMEOUT;
        }
    }

    /// The player is a new one (`PlayerList.respawn`): not changing dimension.
    pub fn clear_changing_dimension(&mut self) {
        self.changing_dimension = false;
    }

    /// `markClientUnloadedAfterDeath`: the client loads the world again after respawning.
    pub fn mark_client_unloaded(&mut self) {
        self.waiting_for_respawn = true;
    }

    /// `restartClientLoadTimerAfterRespawn`.
    pub fn restart_client_load_timer(&mut self) {
        self.waiting_for_respawn = false;
        self.client_loaded_timeout = CLIENT_LOADED_TIMEOUT;
        self.load_event_timeout = CLIENT_LOADED_TIMEOUT;
    }

    /// `hasClientLoaded`: `player_loaded` arrived or the timeout ran out.
    pub fn has_client_loaded(&self) -> bool {
        !self.waiting_for_respawn && self.client_loaded_timeout <= 0
    }

    /// `player_loaded`.
    pub fn mark_client_loaded(&mut self) {
        if self.load_event_timeout > 0 {
            self.loaded_event = Some(false);
        }
        self.client_loaded_timeout = 0;
        self.load_event_timeout = 0;
    }

    /// `tickClientLoadTimeout`, once per player tick.
    pub fn tick_client_load_timeout(&mut self) {
        if self.client_loaded_timeout > 0 {
            self.client_loaded_timeout = self.client_loaded_timeout.saturating_sub(1);
        }
        if self.load_event_timeout > 0 {
            self.load_event_timeout = self.load_event_timeout.saturating_sub(1);
            if self.load_event_timeout == 0 {
                self.loaded_event = Some(true);
            }
        }
    }

    /// Whether the client loaded its world (`Some(false)`) or the wait for it ended
    /// (`Some(true)`) since the last call.
    pub fn take_loaded_event(&mut self) -> Option<bool> {
        self.loaded_event.take()
    }

    /// `resetPosition`: the movement checks start from `pos` (after a server-side teleport).
    pub fn reset_position(&mut self, pos: Vec3) {
        self.first_good = pos;
        self.last_good = pos;
    }

    /// `Entity.move` takes the stuck multiplier ([`Self::stuck`]): the move it slows by it
    /// (a piston's move goes in full), and the caller stops the player's motion.
    pub fn take_stuck(&mut self) -> Option<Vec3> {
        (self.stuck.length_sqr() > 1.0e-7).then(|| std::mem::replace(&mut self.stuck, Vec3::ZERO))
    }

    /// `player.move(MoverType.PLAYER, delta)` in a cobweb (not with `noPhysics`): the move is
    /// slowed and the motion stops, so the server's own travel after it has none to fall with.
    fn stuck_move(&mut self, body: &mut Body, delta: Vec3, no_physics: bool) -> Vec3 {
        if no_physics {
            return delta;
        }
        match self.take_stuck() {
            Some(s) => {
                body.velocity = Vec3::ZERO;
                delta.multiply(s.x, s.y, s.z)
            }
            None => delta,
        }
    }

    /// The movement part of `tickPlayer`, once per tick before the player's packets of the
    /// next tick are handled.
    pub fn tick(&mut self, body: &Body) {
        self.reset_position(body.pos);
        self.vehicle_start = None;
        // The player's tick walked them (`applyEffectsFromBlocks`).
        self.path.clear();
        self.tick_count = self.tick_count.wrapping_add(1);
        self.known_move_packets = self.received_move_packets;
        self.warnings.flush();
        // TODO(milestone 3): the "floating too long" kick needs `noBlocksAround`, i.e. block
        // collision.
    }

    /// `client_tick_end`.
    pub fn client_tick_end(&mut self) {
        if !self.received_movement_this_tick {
            self.known_movement = Vec3::ZERO;
        }
        self.received_movement_this_tick = false;
        self.received_position_this_tick = false;
    }

    /// A packet listener can keep rejecting positions beyond the sent terrain without
    /// correcting a spectator. Bring the client back into its view before it flies on.
    pub(super) fn sync_filtered_flight(
        &mut self,
        free_flight: bool,
        body: &mut Body,
        sink: &dyn PacketSink,
    ) {
        if !free_flight
            || self.passenger
            || self.changing_dimension
            || self.awaiting_teleport()
            || !self.has_client_loaded()
        {
            self.dropped_position_ticks = 0;
        } else if self.dropped_position_ticks >= 3 {
            self.teleport(body, body.pos, body.y_rot, body.x_rot, sink);
        }
    }

    /// `ServerGamePacketListenerImpl.teleport` to an absolute position and rotation.
    pub fn teleport(
        &mut self,
        body: &mut Body,
        pos: Vec3,
        y_rot: f32,
        x_rot: f32,
        sink: &dyn PacketSink,
    ) {
        self.teleport_relative(body, pos, y_rot, x_rot, 0, sink);
    }

    /// `ServerGamePacketListenerImpl.teleport` with [`relative`] bits: each flagged
    /// coordinate or angle of `pos`, `y_rot` and `x_rot` is an offset from the current value.
    /// The client gets the values as they are; the server applies them
    /// (`PositionMoveRotation.calculateAbsolute`). The velocity is cleared except for the
    /// relative delta components, which keep the client's last movement (`getKnownMovement`,
    /// not the server's own motion of the player).
    ///
    /// [`relative`]: hybrid_protocol::packets::play::clientbound::relative
    pub fn teleport_relative(
        &mut self,
        body: &mut Body,
        pos: Vec3,
        y_rot: f32,
        x_rot: f32,
        relatives: i32,
        sink: &dyn PacketSink,
    ) {
        use hybrid_protocol::packets::play::clientbound::relative;
        // An absolute value is added to an offset of 0 as well, which turns -0.0 into 0.0.
        let rel = |flag: i32, current: f64, value: f64| {
            (if relatives & flag != 0 { current } else { 0.0 }) + value
        };
        let rel_f = |flag: i32, current: f32, value: f32| {
            (if relatives & flag != 0 { current } else { 0.0 }) + value
        };
        // `teleportSetPosition`: `clearMovementThisTick`.
        self.path.clear();
        self.awaiting_teleport_time = self.tick_count;
        self.awaiting_teleport = next_teleport(self.awaiting_teleport);
        let current = body.pos;
        body.pos = Vec3::new(
            rel(relative::X, current.x, pos.x),
            rel(relative::Y, current.y, pos.y),
            rel(relative::Z, current.z, pos.z),
        );
        let (abs_y, abs_x) = (
            rel_f(relative::Y_ROT, body.y_rot, y_rot),
            rel_f(relative::X_ROT, body.x_rot, x_rot),
        );
        // `PositionMoveRotation.of(player)`: the current motion is the known movement.
        let known = self.known_movement;
        let velocity = if relatives & relative::ROTATE_DELTA != 0 {
            rotate_delta(
                known,
                body.y_rot - abs_y,
                body.x_rot - abs_x.clamp(-90.0, 90.0),
            )
        } else {
            known
        };
        body.velocity = Vec3::new(
            rel(relative::DELTA_X, velocity.x, 0.0),
            rel(relative::DELTA_Y, velocity.y, 0.0),
            rel(relative::DELTA_Z, velocity.z, 0.0),
        );
        snap_rotation(body, abs_y, abs_x);
        self.dropped_position_ticks = 0;
        self.awaiting_position = Some(body.pos);
        sink.send(&PlayerPosition {
            teleport_id: self.awaiting_teleport,
            change: PositionMoveRotation {
                position: types::Vec3 {
                    x: pos.x,
                    y: pos.y,
                    z: pos.z,
                },
                delta: types::Vec3::default(),
                y_rot,
                x_rot,
            },
            relatives,
        });
    }

    /// `updateAwaitingTeleport`: `true` while a teleport is unconfirmed (it is sent again
    /// after 20 ticks).
    pub(super) fn update_awaiting_teleport(
        &mut self,
        body: &mut Body,
        sink: &dyn PacketSink,
    ) -> bool {
        if let Some(awaited) = self.awaiting_position {
            let pos = self.teleport_spot(body, awaited);
            if self.tick_count.wrapping_sub(self.awaiting_teleport_time) > TELEPORT_RESEND_TICKS {
                self.awaiting_teleport_time = self.tick_count;
                let (y_rot, x_rot) = (body.y_rot, body.x_rot);
                self.teleport(body, pos, y_rot, x_rot, sink);
            }
            true
        } else {
            self.awaiting_teleport_time = self.tick_count;
            false
        }
    }

    /// `handleAcceptTeleportPacket`.
    pub fn accept_teleport(
        &mut self,
        packet: &AcceptTeleportation,
        body: &mut Body,
        ctx: MoveContext<'_>,
        sink: &dyn PacketSink,
    ) -> Result<(), Kick> {
        if packet.id != self.awaiting_teleport {
            return Ok(());
        }
        let reached = Vec3::new(packet.x, packet.y, packet.z);
        let Some(target) = self.awaiting_position else {
            return Err(Kick::invalid_movement());
        };
        if contains_invalid_values(reached, packet.y_rot, packet.x_rot) {
            return Err(Kick::invalid_movement());
        }
        // `hasChangedDimension`.
        self.changing_dimension = false;
        self.dropped_position_ticks = 0;
        self.awaiting_position = None;
        let spot = self.teleport_spot(body, target);
        body.pos = Vec3::new(clamp_horizontal(spot.x), spot.y, clamp_horizontal(spot.z));
        self.last_good = spot;
        if self.passenger {
            // `handlePlayerPositionChange` only turns a passenger.
            self.turn_passenger(body, packet.y_rot, packet.x_rot);
            return Ok(());
        }
        self.position_change(
            reached,
            packet.y_rot,
            packet.x_rot,
            false,
            false,
            Some(target),
            body,
            ctx,
            sink,
        );
        Ok(())
    }

    /// Where the teleport to `target` puts the player: there, but a passenger its vehicle took
    /// more than [`PASSENGER_BACK_SQR`] away since stays with the vehicle, which places it again
    /// in the next tick anyway. (Vanilla puts it back over any distance.)
    fn teleport_spot(&self, body: &Body, target: Vec3) -> Vec3 {
        if self.passenger && body.pos.distance_to_sqr(target) > PASSENGER_BACK_SQR {
            body.pos
        } else {
            target
        }
    }

    /// `handlePlayerPositionChange` of a passenger.
    fn turn_passenger(&mut self, body: &mut Body, y_rot: f32, x_rot: f32) {
        snap_rotation(body, wrap_degrees(y_rot), wrap_degrees(x_rot));
        self.chunk_move = true;
    }

    /// `handleMovePlayer`. Errors close the connection.
    pub fn handle_move(
        &mut self,
        request: MoveRequest,
        body: &mut Body,
        ctx: MoveContext<'_>,
        sink: &dyn PacketSink,
    ) -> Result<(), Kick> {
        let pos = request.pos.unwrap_or(Vec3::ZERO);
        let (req_y, req_x) = request.rot.unwrap_or((0.0, 0.0));
        if contains_invalid_values(pos, req_y, req_x) {
            return Err(Kick::invalid_movement());
        }
        if request.pos.is_some() {
            if self.received_position_this_tick {
                return Err(Kick::invalid_movement());
            }
            self.dropped_position_ticks = 0;
            self.received_position_this_tick = true;
        }
        if self.tick_count == 0 {
            self.reset_position(body.pos);
        }
        if !self.has_client_loaded() {
            return Ok(());
        }
        let (y_rot, x_rot) = request.rot.unwrap_or((body.y_rot, body.x_rot));
        if self.update_awaiting_teleport(body, sink) {
            snap_rotation(body, wrap_degrees(y_rot), wrap_degrees(x_rot));
        } else if self.passenger {
            self.turn_passenger(body, y_rot, x_rot);
        } else {
            self.position_change(
                request.pos.unwrap_or(body.pos),
                y_rot,
                x_rot,
                request.on_ground,
                request.horizontal_collision,
                None,
                body,
                ctx,
                sink,
            );
        }
        Ok(())
    }

    /// Counts a move packet against the moves the client can send in real time
    /// (`movement.too-fast-lag-compensation`): one per 50 ms, with a burst of up to
    /// [`LAG_BURST_PACKETS`]. True while the client stays within them.
    fn spend_lag_allowance(&mut self, now: Instant) -> bool {
        let clock = *self.lag_clock.get_or_insert(now);
        let ticks = now
            .saturating_duration_since(clock)
            .as_millis()
            .checked_div(CLIENT_TICK.as_millis())
            .unwrap_or(0);
        let earned = u32::try_from(ticks).unwrap_or(u32::MAX);
        if earned > 0 {
            self.lag_allowance = self
                .lag_allowance
                .saturating_add(earned)
                .min(LAG_BURST_PACKETS);
            self.lag_clock = Some(
                clock
                    .checked_add(CLIENT_TICK.saturating_mul(earned))
                    .unwrap_or(now),
            );
        }
        let Some(left) = self.lag_allowance.checked_sub(1) else {
            return false;
        };
        self.lag_allowance = left;
        true
    }

    /// `movement.unsent-chunk-check`: the move from `from` to `target` leads into a chunk the
    /// client has no terrain of. Not for spectators, nor when the player does not move.
    pub(super) fn lacks_terrain(ctx: MoveContext<'_>, from: Vec3, target: Vec3) -> bool {
        use hybrid_base::math::floor;
        ctx.rules.unsent_chunk_check
            && !ctx.no_physics
            && target != from
            && ctx.chunks.is_some_and(|chunks| {
                chunks.lacks_terrain(hybrid_base::ChunkPos::new(
                    floor(target.x) >> 4,
                    floor(target.z) >> 4,
                ))
            })
    }

    /// `shouldCheckPlayerMovement`: not for an exempt player (`isSingleplayerOwner`), not
    /// while changing dimension, then the `player_movement_check` and `elytra_movement_check`
    /// game rules.
    fn should_check_movement(&self, ctx: MoveContext<'_>, fall_flying: bool) -> bool {
        !ctx.too_fast_exempt
            && !self.changing_dimension
            && ctx.movement_check
            && (!fall_flying || ctx.elytra_movement_check)
    }

    /// Distance-squared speed limit per move packet: Vanilla's `100.0` (`300.0` for elytra),
    /// scaled quadratically when a plugin raises `abilities.flying_speed` above Vanilla's `0.05`
    /// (e.g. `/flyspeed 5..10`).
    fn speed_limit(ctx: MoveContext<'_>, fall_flying: bool) -> f32 {
        let base: f32 = if fall_flying { 300.0 } else { 100.0 };
        if ctx.fly_speed > 0.05 && ctx.fly_speed.is_finite() {
            let scale = (ctx.fly_speed / 0.05).clamp(1.0, 20.0);
            base * scale * scale
        } else {
            base
        }
    }

    /// The speed check subtracts the current velocity. When a batch crosses its distance
    /// limit, earlier jumps and collisions must have run before checking the next move.
    pub(super) fn needs_move_effects(
        &self,
        packet: &hybrid_protocol::sets::ServerboundPlay,
        ctx: MoveContext<'_>,
        fall_flying: bool,
    ) -> bool {
        use hybrid_protocol::sets::ServerboundPlay;
        if self.moves.is_empty()
            || !ctx.runs_normally
            || !self.should_check_movement(ctx, fall_flying)
        {
            return false;
        }
        let target = match packet {
            ServerboundPlay::MovePlayerPos(p) => Vec3::new(p.x, p.y, p.z),
            ServerboundPlay::MovePlayerPosRot(p) => Vec3::new(p.x, p.y, p.z),
            _ => return false,
        };
        let limit = f64::from(Self::speed_limit(ctx, fall_flying));
        target.distance_to_sqr(self.first_good) > limit
            && self.last_good.distance_to_sqr(self.first_good) <= limit
    }

    /// `ctx` with no "moved wrongly" check while changing dimension (`isChangingDimension`).
    fn while_changing_dimension<'c>(&self, ctx: MoveContext<'c>) -> MoveContext<'c> {
        MoveContext {
            no_wrong_move_check: ctx.no_wrong_move_check || self.changing_dimension,
            ..ctx
        }
    }

    /// Counts a move packet; whether its move, `excess` (squared) longer than the player's
    /// velocity, is too long for the packets since the last tick ("moved too quickly").
    fn too_quickly(&mut self, excess: f64, fall_flying: bool, ctx: MoveContext<'_>) -> bool {
        self.received_move_packets = self.received_move_packets.wrapping_add(1);
        let mut delta_packets = self
            .received_move_packets
            .wrapping_sub(self.known_move_packets);
        let real_time = ctx.rules.too_fast_lag_compensation
            && self.spend_lag_allowance(hybrid_platform::time::now());
        if delta_packets > 5 && !(real_time && delta_packets <= LAG_BURST_PACKETS.cast_signed()) {
            log::debug!(
                "Player is sending move packets too frequently ({delta_packets} packets since last tick)"
            );
            delta_packets = 1;
        }
        let meters_per_tick = Self::speed_limit(ctx, fall_flying);
        let limit = meters_per_tick * f32::from(i16::try_from(delta_packets).unwrap_or(1));
        self.should_check_movement(ctx, fall_flying) && excess > f64::from(limit)
    }

    /// `handlePlayerPositionChange` without vehicles. `accepted`: the target of the teleport
    /// the client accepts with this move, which starts there; the "moved too quickly" check
    /// then counts the longer of the ways from there and from where the tick began (Vanilla:
    /// the latter).
    #[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
    fn position_change(
        &mut self,
        requested: Vec3,
        requested_y_rot: f32,
        requested_x_rot: f32,
        on_ground: bool,
        horizontal_collision: bool,
        accepted: Option<Vec3>,
        body: &mut Body,
        ctx: MoveContext<'_>,
        sink: &dyn PacketSink,
    ) {
        let ctx = self.while_changing_dimension(ctx);
        let target = Vec3::new(
            clamp_horizontal(requested.x),
            clamp_vertical(requested.y),
            clamp_horizontal(requested.z),
        );
        let y_rot = wrap_degrees(requested_y_rot);
        let x_rot = wrap_degrees(requested_x_rot);
        let moved = target.distance_to_sqr(self.first_good);
        if ctx.sleeping {
            // A sleeping player stays in its bed; a client far from it goes back there.
            if moved > 1.0 {
                let pos = body.pos;
                self.teleport(body, pos, y_rot, x_rot, sink);
            }
            return;
        }
        let moved = accepted.map_or(moved, |from| moved.max(target.distance_to_sqr(from)));
        let expected = body.velocity.length_sqr();
        let start = (body.pos, body.y_rot, body.x_rot);
        let ask = |check| match ctx.fail_move {
            Some(ask) => ask(FailedMove {
                check,
                from: start,
                to: (target, y_rot, x_rot),
            }),
            None => (false, true),
        };
        if ctx.runs_normally && self.too_quickly(moved - expected, body.fall_flying, ctx) {
            let (allowed, warn) = ask(MoveCheck::TooQuickly);
            if !allowed {
                if warn {
                    let d = Vec3::new(
                        target.x - self.first_good.x,
                        target.y - self.first_good.y,
                        target.z - self.first_good.z,
                    );
                    let what = "Player moved too quickly!";
                    self.warnings
                        .warn(what, format_args!("{what} {},{},{}", d.x, d.y, d.z));
                }
                let (pos, y, x) = (body.pos, body.y_rot, body.x_rot);
                self.teleport(body, pos, y, x, sink);
                return;
            }
        }
        if Self::lacks_terrain(ctx, body.pos, target) && !ask(MoveCheck::UnloadedChunk).0 {
            log::debug!("Player held: it moved into a chunk it was not sent yet");
            let pos = body.pos;
            self.teleport(body, pos, y_rot, x_rot, sink);
            return;
        }
        let from = body.pos;
        let was_on_ground = body.on_ground;
        let delta = Vec3::new(
            target.x - self.last_good.x,
            target.y - self.last_good.y,
            target.z - self.last_good.z,
        );
        let moved_upwards = delta.y > 0.0;
        // `oyDist`: the reported height change, before a stuck block slows the move.
        let reported_dy = delta.y;
        let stands_on_something = self.floating.player_below;
        let stuck = !ctx.no_physics && self.stuck.length_sqr() > 1.0e-7;
        let delta = self.stuck_move(body, delta, ctx.no_physics);
        let (outcome, moved_to, hit, delta) = self.collision_outcome(body, target, delta, ctx);
        if on_ground && !stands_on_something {
            // After `player.move`: the box where it took the player (`noPhysics`: all of it).
            let at = moved_to.unwrap_or(if ctx.no_physics { target } else { from });
            self.force_send_support_blocks(at, ctx, sink);
        }
        // Paper asks about the wrong move first; only one that goes through is checked for new
        // collisions, and a wrong one that does not is asked about a second time as clipped.
        let mut allowed = true;
        if outcome.wrong {
            let warn;
            (allowed, warn) = ask(MoveCheck::Wrongly);
            if !allowed && warn {
                self.warn_moved_wrongly();
            }
        }
        if !allowed || outcome.clips {
            allowed = ask(MoveCheck::Clipped).0;
        }
        if let Some(to) = moved_to {
            // `Entity.move(MoverType.PLAYER, delta)` records its way.
            crate::survival::inside::record(
                &mut self.path,
                crate::survival::inside::Movement {
                    from,
                    to,
                    original: Some(delta),
                },
            );
        }
        if !allowed {
            let (y, x, jump_y_rot) = (y_rot, x_rot, body.y_rot);
            self.teleport(body, from, y, x, sink);
            self.moves.push(crate::survival::player::MoveRecord {
                from,
                to: from,
                was_on_ground,
                on_ground,
                moved_upwards,
                accepted: false,
                sprinting: false,
                y_rot: jump_y_rot,
                known_movement: self.known_movement,
                stuck,
                collision: hit,
            });
            return;
        }
        let jump_y_rot = body.y_rot;
        body.pos = target;
        snap_rotation(body, y_rot, x_rot);
        // `clientIsFloating`: its `oyDist` is the reported move, kept before the move (and
        // the stuck speed) changes it, so a falling player never floats.
        self.floating.player = reported_dy >= -0.03125
            && !stands_on_something
            && !ctx.allow_flight
            && !ctx.may_fly
            && !body.fall_flying
            && ctx.blocks.is_some_and(|blocks| {
                super::floating::no_blocks_around(blocks, ctx.dims.bounding_box(body.pos))
            });
        body.on_ground = on_ground;
        body.horizontal_collision = horizontal_collision;
        self.last_good = body.pos;
        let known_movement = self.known_movement;
        // `handlePlayerKnownMovement`.
        self.known_movement = Vec3::new(
            body.pos.x - from.x,
            body.pos.y - from.y,
            body.pos.z - from.z,
        );
        self.received_movement_this_tick = true;
        self.chunk_move = true;
        self.moves.push(crate::survival::player::MoveRecord {
            from,
            to: body.pos,
            was_on_ground,
            on_ground,
            moved_upwards,
            accepted: true,
            sprinting: false,
            y_rot: jump_y_rot,
            stuck,
            collision: hit,
            known_movement,
        });
    }

    /// `forceSendPlayerSupportBlocks`: a client on the ground where the server's last move of
    /// the player collided with nothing below gets the blocks under the corners of its box
    /// again, at most once per [`SUPPORT_BLOCKS_INTERVAL`] ticks.
    fn force_send_support_blocks(&mut self, at: Vec3, ctx: MoveContext<'_>, sink: &dyn PacketSink) {
        use hybrid_base::math::floor;
        if self.tick_count
            < self
                .last_supported_blocks_send
                .wrapping_add(SUPPORT_BLOCKS_INTERVAL)
        {
            return;
        }
        self.last_supported_blocks_send = self.tick_count;
        log::debug!("Player standing on air - force-sending blocks below");
        let Some(resend) = ctx.resend_block else {
            return;
        };
        let bb = ctx.dims.bounding_box(at);
        let y = floor(bb.min_y - f64::from(1.0e-5_f32));
        let mut sent: [Option<BlockPos>; 4] = [None; 4];
        let corners = [
            (bb.min_x, bb.min_z),
            (bb.max_x, bb.min_z),
            (bb.min_x, bb.max_z),
            (bb.max_x, bb.max_z),
        ];
        for (slot, (x, z)) in corners.into_iter().enumerate() {
            let pos = BlockPos::new(floor(x), y, floor(z));
            if sent.contains(&Some(pos)) {
                continue;
            }
            if let Some(s) = sent.get_mut(slot) {
                *s = Some(pos);
            }
            resend(pos, sink);
        }
    }

    /// The collision part of `handlePlayerPositionChange`: `player.move` by `delta` from the
    /// current position, then the move to `target` passes unless it ends more than 0.25
    /// blocks horizontally from the collided position ("moved wrongly", not for creative
    /// players) from a free box, or enters a block. A rejected move leaves the player where
    /// the collision put it, with its `onGround`. With the answer comes where `Entity.move`
    /// took the player, if it moved it (the move as asked for where nothing checks it).
    fn collision_outcome(
        &mut self,
        body: &mut Body,
        target: Vec3,
        delta: Vec3,
        ctx: MoveContext<'_>,
    ) -> (Outcome, Option<Vec3>, Option<MoveCollision>, Vec3) {
        // `movedVertically`: only then does `Entity.move` set `verticalCollisionBelow`
        // (`noPhysics` always clears it); a move nothing collides collides with nothing.
        let moved_vertically = delta.y.abs() > 0.0;
        if ctx.no_physics {
            self.floating.player_below = false;
            return (Outcome::default(), None, None, delta);
        }
        let Some(blocks) = ctx.blocks else {
            self.floating.player_below &= !moved_vertically;
            return (Outcome::default(), Some(target), None, delta);
        };
        if !ctx.rules.wrong_movement_check {
            self.floating.player_below &= !moved_vertically;
            return (Outcome::default(), Some(target), None, delta);
        }
        let input = CollideInput {
            pos: body.pos,
            on_ground: body.on_ground,
            target,
            delta,
            dims: ctx.dims,
            no_wrong_move_check: ctx.no_wrong_move_check,
            edge_fall: ctx.staying_on_surface.then_some(ctx.fall_distance),
            fast_fall: ctx.fall_distance > 2.5,
        };
        // `getEntityCollisions` of the move, `noCollision` and `isEntityCollidingWithAnythingNew`:
        // with entities to collide with, the move collides anew (the answers worked out ahead
        // only know the blocks).
        let mut solids = Vec::new();
        if let Some(find) = ctx.solids {
            let old_box = ctx.dims.bounding_box(body.pos);
            let new_box = ctx.dims.bounding_box(target);
            let moved = old_box.expand_towards(delta.x, delta.y, delta.z);
            let area = Aabb::new(
                moved.min_x.min(new_box.min_x),
                moved.min_y.min(new_box.min_y),
                moved.min_z.min(new_box.min_z),
                moved.max_x.max(new_box.max_x),
                moved.max_y.max(new_box.max_y),
                moved.max_z.max(new_box.max_z),
            )
            .inflate(1.0e-6, 1.0e-6, 1.0e-6);
            find(&area, &mut solids);
        }
        let answer = if solids.is_empty() {
            ctx.ahead
                .and_then(|ahead| ahead.answer(&input, blocks))
                .unwrap_or_else(|| input.collide(blocks, &[]))
        } else {
            input.collide(blocks, &solids)
        };
        if let Some(on_ground) = answer.on_ground {
            body.on_ground = on_ground;
        }
        if moved_vertically {
            self.floating.player_below = answer.below;
        }
        // `movedVertically`: only then does `Entity.move` set the ground state either.
        let collision = MoveCollision {
            to: answer.moved_to.unwrap_or(body.pos),
            movement: answer.movement,
            vertical: moved_vertically,
            below: answer.below,
            delta: answer.delta,
        };
        (
            answer.outcome,
            answer.moved_to,
            Some(collision),
            answer.delta,
        )
    }

    /// Works out the collisions of the moves in `packets` ahead, read-only and on any
    /// thread, as [`Movement::handle_move`] would ask for them if every move passes. The
    /// answers go to `out`; [`MoveContext::ahead`] hands them to the handling, which takes an
    /// answer only for exactly its inputs while the blocks keep the same
    /// [`physics::Stamp`] and collides anew otherwise, so the outcome is the same either way.
    ///
    /// [`physics::Stamp`]: crate::mob::physics::Stamp
    pub fn collide_ahead<'p>(
        &self,
        packets: impl IntoIterator<Item = &'p hybrid_protocol::sets::ServerboundPlay>,
        body: &Body,
        ctx: MoveContext<'_>,
        out: &mut MovesAhead,
    ) {
        use hybrid_protocol::sets::ServerboundPlay;
        let ctx = self.while_changing_dimension(ctx);
        out.stamp = None;
        out.len = 0;
        let Some(blocks) = ctx.blocks else {
            return;
        };
        if ctx.no_physics
            || ctx.sleeping
            || !ctx.rules.wrong_movement_check
            || !self.has_client_loaded()
            || self.awaiting_teleport()
            || self.passenger
        {
            return;
        }
        let Some(stamp) = blocks.stamp() else {
            return;
        };
        out.stamp = Some(stamp);
        let (mut pos, mut on_ground) = (body.pos, body.on_ground);
        let mut last_good = if self.tick_count == 0 {
            body.pos
        } else {
            self.last_good
        };
        for packet in packets {
            let (requested, flags) = match packet {
                ServerboundPlay::MovePlayerPos(p) => (Some(Vec3::new(p.x, p.y, p.z)), p.flags),
                ServerboundPlay::MovePlayerPosRot(p) => (Some(Vec3::new(p.x, p.y, p.z)), p.flags),
                ServerboundPlay::MovePlayerRot(p) => (None, p.flags),
                ServerboundPlay::MovePlayerStatusOnly(p) => (None, p.flags),
                ServerboundPlay::AcceptTeleportation(_) => break,
                _ => continue,
            };
            let Some(slot) = out.moves.get_mut(usize::from(out.len)) else {
                break;
            };
            let requested = requested.unwrap_or(pos);
            let target = Vec3::new(
                clamp_horizontal(requested.x),
                clamp_vertical(requested.y),
                clamp_horizontal(requested.z),
            );
            let delta = Vec3::new(
                target.x - last_good.x,
                target.y - last_good.y,
                target.z - last_good.z,
            );
            // Far moves and moves into chunks the client lacks are left to the handling,
            // which rejects them before any collision (or collides them itself).
            if delta.length_sqr() > AHEAD_MAX_MOVE_SQR || Self::lacks_terrain(ctx, pos, target) {
                break;
            }
            let input = CollideInput {
                pos,
                on_ground,
                target,
                delta,
                dims: ctx.dims,
                no_wrong_move_check: ctx.no_wrong_move_check,
                edge_fall: ctx.staying_on_surface.then_some(ctx.fall_distance),
                fast_fall: ctx.fall_distance > 2.5,
            };
            let answer = input.collide(blocks, &[]);
            *slot = (input, answer);
            out.len = out.len.saturating_add(1);
            if !answer.outcome.allowed() {
                // The player goes back; the moves after wait for the teleport.
                break;
            }
            pos = Vec3::new(
                clamp_horizontal(target.x),
                target.y,
                clamp_horizontal(target.z),
            );
            on_ground = flags.on_ground;
            last_good = pos;
        }
    }
}

/// The collision answers of one player's moves of a tick, worked out ahead
/// ([`Movement::collide_ahead`]). Fixed size: further moves collide when they are handled.
#[derive(Clone, Copy, Debug, Default)]
pub struct MovesAhead {
    stamp: Option<crate::mob::physics::Stamp>,
    len: u8,
    moves: [(CollideInput, Collided); 2],
}

impl MovesAhead {
    /// The answer for exactly `input`, if the blocks still have the stamp it was worked out
    /// with.
    fn answer(
        &self,
        input: &CollideInput,
        blocks: &dyn crate::mob::physics::Blocks,
    ) -> Option<Collided> {
        let moves = self.moves.get(..usize::from(self.len))?;
        let (_, answer) = moves.iter().find(|(i, _)| i.same(input))?;
        (self.stamp.is_some() && self.stamp == blocks.stamp()).then_some(*answer)
    }
}

/// Everything the collision of a move reads besides the blocks.
#[derive(Clone, Copy, Debug)]
struct CollideInput {
    pos: Vec3,
    on_ground: bool,
    target: Vec3,
    delta: Vec3,
    dims: hybrid_world::entity::Dimensions,
    no_wrong_move_check: bool,
    /// The fall distance of a player whose moves back off from edges; `None`: they do not.
    edge_fall: Option<f64>,
    /// `fallDistance > 2.5`: powder snow collides with its falling shape.
    fast_fall: bool,
}

impl Default for CollideInput {
    fn default() -> Self {
        CollideInput {
            pos: Vec3::ZERO,
            on_ground: false,
            target: Vec3::ZERO,
            delta: Vec3::ZERO,
            dims: hybrid_world::entity::Dimensions {
                width: 0.0,
                height: 0.0,
            },
            no_wrong_move_check: false,
            edge_fall: None,
            fast_fall: false,
        }
    }
}

/// Which checks a move fails after its collision.
#[derive(Clone, Copy, Debug, Default)]
struct Outcome {
    /// "Moved wrongly": it did not get where the client says, from a place free of blocks.
    wrong: bool,
    /// It ends in something the player was not in before.
    clips: bool,
}

impl Outcome {
    fn allowed(self) -> bool {
        !self.wrong && !self.clips
    }
}

/// The answer of [`CollideInput::collide`].
#[derive(Clone, Copy, Debug, Default)]
struct Collided {
    outcome: Outcome,
    /// Where `Entity.move` took the player, if it moved it.
    moved_to: Option<Vec3>,
    /// The player's `onGround` after a rejected vertical move.
    on_ground: Option<bool>,
    /// `verticalCollisionBelow` of the move.
    below: bool,
    /// The collided movement.
    movement: Vec3,
    /// The motion `Entity.move` collided ([`super::edge::back_off`] may have cut it).
    delta: Vec3,
}

impl CollideInput {
    /// Bit for bit the same inputs.
    fn same(&self, other: &CollideInput) -> bool {
        let bits = |v: Vec3| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()];
        bits(self.pos) == bits(other.pos)
            && bits(self.target) == bits(other.target)
            && bits(self.delta) == bits(other.delta)
            && self.on_ground == other.on_ground
            && self.dims.width.to_bits() == other.dims.width.to_bits()
            && self.dims.height.to_bits() == other.dims.height.to_bits()
            && self.no_wrong_move_check == other.no_wrong_move_check
            && self.edge_fall.map(f64::to_bits) == other.edge_fall.map(f64::to_bits)
            && self.fast_fall == other.fast_fall
    }

    /// `player.move` by `delta` from `pos`, then the "moved wrongly" and
    /// `isEntityCollidingWithAnythingNew` checks of the move to `target`.
    /// `solids`: the boxes of the entities the player collides with around the move.
    fn collide(&self, blocks: &dyn crate::mob::physics::Blocks, solids: &[Aabb]) -> Collided {
        use crate::mob::physics;
        let (pos, target) = (self.pos, self.target);
        let old_box = self.dims.bounding_box(pos);
        // `maybeBackOffFromEdge` before the collision; the move goes on with its motion.
        let delta = match self.edge_fall {
            Some(fall_distance) => {
                let edge = super::edge::Edge {
                    on_ground: self.on_ground,
                    fall_distance,
                    max_step: PLAYER_STEP_HEIGHT,
                };
                super::edge::back_off(blocks, solids, old_box, self.delta, edge)
            }
            None => self.delta,
        };
        let mut scratch = Vec::new();
        // `PowderSnowBlock.getCollisionShape`: the falling shape after a fall of more than 2.5.
        let snow = if self.fast_fall {
            physics::SnowCollision::Falling
        } else {
            physics::SnowCollision::None
        };
        // `Entity.move(MoverType.PLAYER, delta)`: the entities around
        // `box.expandTowards(movement)`.
        // The player's own collision context (`CollisionContext.of(player)`): scaffolding
        // beside it lets it through.
        let movement = if solids.is_empty() {
            physics::collide_in_context(
                blocks,
                old_box,
                delta,
                PLAYER_STEP_HEIGHT,
                self.on_ground,
                &mut scratch,
                false,
                snow,
                true,
            )
        } else {
            let area = old_box
                .expand_towards(delta.x, delta.y, delta.z)
                .inflate(1.0e-7, 1.0e-7, 1.0e-7);
            let near: Vec<Aabb> = solids
                .iter()
                .copied()
                .filter(|b| b.intersects(&area))
                .collect();
            physics::collide_with_entities(
                blocks,
                old_box,
                delta,
                PLAYER_STEP_HEIGHT,
                self.on_ground,
                &mut scratch,
                false,
                snow,
                true,
                &near,
            )
        };
        let length = movement.length_sqr();
        let moved = length > 1.0e-7 || delta.length_sqr() - length < 1.0e-7;
        let moved_to = if moved {
            Vec3::new(pos.x + movement.x, pos.y + movement.y, pos.z + movement.z)
        } else {
            pos
        };
        // The vertical difference never counts (`yDist > -0.5 || yDist < 0.5`).
        let (dx, dz) = (target.x - moved_to.x, target.z - moved_to.z);
        let fail = dx * dx + dz * dz > 0.0625 && !self.no_wrong_move_check;
        let new_box = self.dims.bounding_box(target);
        // `noCollision(player, oldAABB)` also finds the entities touching the box.
        let old_free = || {
            let touching = old_box.inflate(1.0e-7, 1.0e-7, 1.0e-7);
            physics::no_collision(blocks, &old_box, &mut Vec::new())
                && !solids.iter().any(|b| b.intersects(&touching))
        };
        // `isEntityCollidingWithAnythingNew`: an entity box in the new box (deflated by
        // `1.0E-5F`) that does not already overlap the old one (deflated the same way).
        let new_entity = || {
            let d = f64::from(1.0e-5_f32);
            let old = old_box.inflate(-d, -d, -d);
            let new = new_box.inflate(-d, -d, -d).inflate(1.0e-7, 1.0e-7, 1.0e-7);
            solids
                .iter()
                .any(|b| b.intersects(&new) && !b.intersects(&old))
        };
        let outcome = Outcome {
            wrong: fail && old_free(),
            clips: new_entity() || physics::collides_with_anything_new(blocks, &old_box, &new_box),
        };
        Collided {
            outcome,
            moved_to: moved.then_some(moved_to),
            // `setOnGroundWithMovement(verticalCollisionBelow, ...)` of the move.
            on_ground: (!outcome.allowed() && delta.y.abs() > 0.0)
                .then_some(delta.y != movement.y && delta.y < 0.0),
            // The same; the collision only shortens a move.
            below: delta.y < 0.0 && movement.y > delta.y,
            movement,
            delta,
        }
    }
}

/// A destination a plugin set: position and rotation when they are finite, the position
/// clamped like a client's move (`clampHorizontal`, `clampVertical`).
pub fn checked_place(place: &crate::hooks::Place) -> Option<(Vec3, f32, f32)> {
    let [x, y, z] = place.pos;
    if !(x.is_finite()
        && y.is_finite()
        && z.is_finite()
        && place.yaw.is_finite()
        && place.pitch.is_finite())
    {
        return None;
    }
    Some((
        Vec3::new(clamp_horizontal(x), clamp_vertical(y), clamp_horizontal(z)),
        wrap_degrees(place.yaw),
        place.pitch.clamp(-90.0, 90.0),
    ))
}

/// Bukkit's `PlayerTeleportEvent` (`crate::hooks::EventKind::PlayerTeleport`) of the player
/// `id` going to `to`, `cause` from `crate::hooks::codes::teleport_cause`: `None` when a plugin
/// cancelled it, else the destination: a handler's checked and clamped ([`checked_place`];
/// `world` set for another world, which only callers that can move players between worlds
/// honour). Without hooks or a listener `to` comes back at once. Handlers read `world` (the
/// player's world: its blocks too where the site lends its level, as Paper's handlers may).
pub fn teleport_event(
    hooks: Option<&dyn crate::hooks::GameHooks>,
    world: crate::hooks::HookWorld<'_>,
    id: hybrid_world::entity::EntityId,
    cause: u32,
    to: crate::hooks::Place,
) -> Option<crate::hooks::Place> {
    let kind = crate::hooks::EventKind::PlayerTeleport;
    let Some(hooks) = hooks.filter(|h| h.wants(kind)) else {
        return Some(to);
    };
    let Some(entity) = world
        .entities
        .or(world.level.map(|l| &*l.entities))
        .and_then(|ents| ents.store.get(id))
    else {
        return Some(to);
    };
    let rot = entity.rot();
    let mut ev = crate::hooks::Event {
        entity: entity.uuid(),
        entity_type: names::entity_type::PLAYER.to_owned(),
        cause,
        from: crate::hooks::Place::looking(entity.pos(), rot.y_rot, rot.x_rot),
        to,
        ..crate::hooks::Event::new(kind)
    };
    hooks.event(world, &mut ev);
    if ev.cancelled {
        return None;
    }
    if ev.to == to {
        return Some(to);
    }
    Some(match checked_place(&ev.to) {
        Some((pos, yaw, pitch)) => crate::hooks::Place {
            world: ev.to.world,
            pos: [pos.x, pos.y, pos.z],
            yaw,
            pitch,
        },
        None => to,
    })
}

/// `ServerPlayer.teleport` within its world (`teleportSameDimension`, `connection.teleport`):
/// the player goes to `pos` with the rotation and the [`relative`] bits of the transition, and
/// its client follows. Returns the new position.
///
/// [`relative`]: hybrid_protocol::packets::play::clientbound::relative
pub fn teleport_within_world(
    ents: &mut crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    pos: Vec3,
    y_rot: f32,
    x_rot: f32,
    relatives: i32,
) -> Option<Vec3> {
    use hybrid_world::entity::EntityFlags;
    let entity = ents.store.get(id)?;
    let rot = entity.rot();
    let flags = entity.flags();
    let mut body = Body {
        pos: entity.pos(),
        velocity: entity.velocity(),
        y_rot: rot.y_rot,
        x_rot: rot.x_rot,
        on_ground: flags.contains(EntityFlags::ON_GROUND),
        horizontal_collision: false,
        fall_flying: flags.contains(EntityFlags::FALL_FLYING),
    };
    let player = ents.player_mut(id)?;
    let sink = std::sync::Arc::clone(&player.connection.sink);
    player.connection.movement.teleport_relative(
        &mut body,
        pos,
        y_rot,
        x_rot,
        relatives,
        sink.as_ref(),
    );
    player.connection.movement.reset_position(body.pos);
    player.survival.teleported();
    if let Some(mut entity) = ents.store.get_mut(id) {
        entity.set_pos(body.pos);
        entity.set_velocity(body.velocity);
        entity.set_old_pos();
        // `teleportSetPosition`: `setYRot`, `setYHeadRot` and `setXRot` of the absolute
        // rotation (a relative 0 turns -0.0 into 0.0, a plugin's turn applies).
        entity.set_rot(hybrid_world::entity::Rotation {
            y_rot: body.y_rot,
            x_rot: body.x_rot,
            y_head_rot: body.y_rot,
        });
    }
    Some(body.pos)
}

#[cfg(test)]
#[path = "movement_tests.rs"]
mod tests;
