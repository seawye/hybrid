//! The play loop's state and its steps: the packets the bot answers, the tick's moves and the
//! latency probes.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use hybrid_protocol::codec::Encode;
use hybrid_protocol::ids;
use hybrid_protocol::packets::play::clientbound::{PlayerPosition, relative};
use hybrid_protocol::packets::play::serverbound::{
    AcceptTeleportation, Attack, ChunkBatchReceived, ClientCommand, ClientCommandAction,
    ClientTickEnd, DigAction, Hand, Interact, MoveFlags, MovePlayerPos, MovePlayerPosRot,
    PickItemFromEntity, PlayerActionPacket, PlayerLoaded, UseItemOn,
};
use hybrid_protocol::types::{BlockPos, LpVec3, Vec3};
use tokio::sync::{OwnedSemaphorePermit, watch};

use super::{
    ATTACK_EVERY, ATTACK_RANGE, Action, BUILD_EVERY, BotResult, Build, CHASE_RANGE, CLIMB_STEP,
    CheatState, Conn, DIG_TICKS, Ground, GroundArea, MAX_CLIMB, MAX_DROP, NEAR, Rng, SPREAD_SPEED,
    Seen, WALK_SPEED, body, climb, ground_at, lower, micros_since, nearest_mob, next, raise,
    tick_period, tracks_entities, turn_deadline,
};
use crate::{ChunkMap, Config, Metrics, Movement};

/// The parts of the bot the play loop uses besides its connection.
pub(super) struct BotRefs<'a> {
    /// The bot's index (`mix` picks its movement by it).
    pub(super) index: u64,
    pub(super) name: &'a str,
    pub(super) rng: &'a mut Rng,
    pub(super) config: &'a Config,
    pub(super) metrics: &'a Metrics,
    pub(super) movement: &'a mut watch::Receiver<Movement>,
    pub(super) say: &'a mut watch::Receiver<String>,
}

/// The state of the play loop (besides the position).
pub(super) struct PlayState {
    pub(super) started: Instant,
    pub(super) home: (f64, f64),
    /// The next server teleport sets home (after a respawn).
    pub(super) home_reset: bool,
    pub(super) yaw: f64,
    pub(super) movement: Movement,
    pub(super) next_turn: Option<tokio::time::Instant>,
    /// Spread: the point this bot flies to (picked when the mode starts).
    pub(super) goal: Option<(f64, f64)>,
    /// The chunks the bot has, with the time each arrived.
    pub(super) loaded: ChunkMap<Instant>,
    /// The ground of the chunks the random walk can reach.
    pub(super) ground: ChunkMap<Ground>,
    /// Full view: every chunk within the view distance (a circle) has arrived.
    pub(super) full_view: bool,
    pub(super) view: i32,
    /// Chunks that entered the view after the full view and did not arrive yet, with the time
    /// they entered.
    pub(super) wanted: ChunkMap<Instant>,
    /// The chunk the bot stood in when `wanted` was last updated.
    pub(super) wanted_center: Option<(i32, i32)>,
    pub(super) near_wait: crate::near::NearWait,
    pub(super) chat_every: Option<Duration>,
    pub(super) next_chat: tokio::time::Instant,
    /// Survival: entities in view.
    pub(super) seen: HashMap<i32, Seen>,
    /// Survival: the running building round.
    pub(super) build: Option<Build>,
    pub(super) ticks: u64,
    pub(super) next_build: u64,
    pub(super) next_attack: u64,
    pub(super) sequence: i32,
    /// The container id of the menu opened last (`!click`, `!close`).
    pub(super) screen: i32,
    pub(super) dead: bool,
    /// Cheat modes: their state, created at their first tick.
    pub(super) cheat: Option<CheatState>,
    /// Setbacks: teleports after the first one.
    pub(super) teleported: bool,
    /// The bot joins after a transfer.
    pub(super) transferred: bool,
    /// The pattern modes' state (zigzag, circle, glide, hop, ...).
    pub(super) pattern: super::pattern::Pattern,
    /// The voice listeners (`!voice`).
    pub(super) voice: crate::voice::Voice,
    /// The Axiom client mod (`!axiom`, `!noclip`).
    pub(super) axiom: crate::axiom::Axiom,
}

/// Answers one packet `action` of the server.
pub(super) async fn handle_action(
    st: &mut PlayState,
    bot: &mut BotRefs<'_>,
    conn: &mut Conn,
    pos: &mut Option<(f64, f64, f64)>,
    joined: bool,
    action: Action,
) -> BotResult<()> {
    match action {
        Action::KeepAlive(id) => {
            let mut b = body(ids::play::serverbound::KEEP_ALIVE);
            id.encode(&mut b);
            conn.queue_body(&b)?;
        }
        Action::Ping(id) => {
            let mut b = body(ids::play::serverbound::PONG);
            id.encode(&mut b);
            conn.queue_body(&b)?;
        }
        Action::Teleport(t) => teleport(st, bot, conn, pos, joined, &t)?,
        Action::BatchFinished => conn.queue(&ChunkBatchReceived {
            desired_chunks_per_tick: 64.0,
        })?,
        Action::Forget(cx, cz) => {
            if st
                .loaded
                .remove(&(cx, cz))
                .is_some_and(|at| at.elapsed() < crate::SHORT_LIVED)
            {
                bot.metrics
                    .chunks_short_lived
                    .fetch_add(1, Ordering::Relaxed);
            }
            st.ground.remove(&(cx, cz));
            bot.metrics.chunks_forgotten.fetch_add(1, Ordering::Relaxed);
        }
        Action::Chunk(cx, cz, heights) => {
            if let Some(heights) = heights
                && ground_area(st, bot).wants((cx, cz))
            {
                st.ground.insert((cx, cz), heights);
            }
            if let Some(since) = st.wanted.remove(&(cx, cz))
                && let Ok(mut v) = bot.metrics.chunk_ms.lock()
            {
                v.push(since.elapsed().as_secs_f64() * 1e3);
            }
            st.near_wait.arrived((cx, cz), &bot.metrics.near_chunk_ms);
            if joined && let Some((x, _, z)) = *pos {
                count_order(st, bot, (x, z), (cx, cz));
            }
            if st.loaded.insert((cx, cz), Instant::now()).is_some() {
                bot.metrics.chunks_duplicate.fetch_add(1, Ordering::Relaxed);
            }
            bot.metrics.chunks.fetch_add(1, Ordering::Relaxed);
        }
        Action::Pong(sent) => {
            let now = micros_since(st.started);
            let ms = now.saturating_sub(u64::try_from(sent).unwrap_or(0)) as f64 / 1e3;
            if let Ok(mut v) = bot.metrics.rtt_ms.lock() {
                v.push(ms);
            }
        }
        Action::Chat(kind, json, name) => {
            crate::control::log_text(bot.name, kind, &json, name.as_deref());
        }
        Action::Payload(channel, data) => {
            if let Some(channel) = channel.strip_prefix("axiom:") {
                return st.axiom.payload(bot.name, conn, channel, &data);
            }
            st.voice.payload(
                bot.name,
                (&bot.config.host, bot.config.port),
                conn,
                &channel,
                &data,
            )?;
        }
        Action::Pack(pack) => conn.pack(bot.config.log_chat.then_some(bot.name), pack, true)?,
        Action::Screen(id, title) => {
            st.screen = id;
            crate::control::log_text(bot.name, "st.screen", &title, None);
        }
        Action::Transfer(host, port) => {
            eprintln!("transfer {}: {host}:{port}", bot.name);
            return Err(format!("{}{host}:{port}", super::TRANSFERRED));
        }
        Action::Disconnect(reason, json) => {
            bot.metrics.kicks.fetch_add(1, Ordering::Relaxed);
            eprintln!("kick {}: {json}", bot.name);
            if bot.config.log_chat {
                crate::control::log_text(bot.name, "kick", &json, None);
            }
            return Err(format!("kicked: {reason}"));
        }
        Action::StartConfiguration => {
            // A proxy's server switch or a server restart that keeps the
            // players: the world comes anew.
            conn.queue(&hybrid_protocol::packets::play::serverbound::ConfigurationAcknowledged)?;
            conn.flush().await?;
            conn.configure(bot.config.log_chat.then_some(bot.name), None)
                .await?;
            eprintln!("reconfigured {}", bot.name);
            *pos = None;
            st.teleported = false;
            st.loaded.clear();
            st.ground.clear();
            st.seen.clear();
            st.wanted.clear();
            st.full_view = false;
        }
        Action::Entity(id, e) => {
            st.seen.insert(id, e);
        }
        Action::EntityMoved(id, d) => {
            if let Some(e) = st.seen.get_mut(&id) {
                (0..3).for_each(|i| e.pos[i] += d[i]);
            }
        }
        Action::EntityAt(id, pos) => {
            if let Some(e) = st.seen.get_mut(&id) {
                e.pos = pos;
            }
        }
        Action::EntitiesRemoved(ids) => {
            for id in ids {
                st.seen.remove(&id);
            }
        }
        Action::Health(health) => {
            if health <= 0.0 && !st.dead {
                st.dead = true;
                st.build = None;
                bot.metrics.deaths.fetch_add(1, Ordering::Relaxed);
                conn.queue(&ClientCommand {
                    action: ClientCommandAction::PerformRespawn,
                })?;
            } else if health > 0.0 {
                st.dead = false;
            }
        }
        Action::Respawned => {
            st.seen.clear();
            // The walk continues around the respawn point.
            st.home_reset = true;
        }
    }
    Ok(())
}

/// The chunks whose ground the bot keeps: within the walk radius around home (the walk turns
/// back at the radius, so it reaches a bit beyond).
pub(super) fn ground_area(st: &PlayState, bot: &BotRefs<'_>) -> GroundArea {
    GroundArea {
        home: st.home,
        reach: bot.config.radius + 32.0,
    }
}

/// Counts chunk `arrived` as out of order when a chunk within [`crate::ORDER_NEAR`] of the bot
/// at `(x, z)` is missing and at least [`crate::ORDER_SLACK`] chunks nearer than it.
fn count_order(st: &PlayState, bot: &BotRefs<'_>, (x, z): (f64, f64), arrived: (i32, i32)) {
    let (bx, bz) = (x / 16.0, z / 16.0);
    let distance = |c: (i32, i32)| (f64::from(c.0) + 0.5 - bx).hypot(f64::from(c.1) + 0.5 - bz);
    let (cx, cz) = (bx.floor() as i32, bz.floor() as i32);
    let near = crate::ORDER_NEAR;
    let mut nearest_missing = f64::INFINITY;
    for dz in -near..=near {
        for dx in -near..=near {
            let c = (cx + dx, cz + dz);
            if c != arrived && !st.loaded.contains_key(&c) {
                nearest_missing = nearest_missing.min(distance(c));
            }
        }
    }
    if distance(arrived) - nearest_missing >= crate::ORDER_SLACK {
        bot.metrics
            .chunks_out_of_order
            .fetch_add(1, Ordering::Relaxed);
    }
}

/// A teleport by the server: accepted, counted as a setback after the first one; it sets home
/// at the first position and after a respawn.
#[inline]
fn teleport(
    st: &mut PlayState,
    bot: &BotRefs<'_>,
    conn: &mut Conn,
    pos: &mut Option<(f64, f64, f64)>,
    joined: bool,
    t: &PlayerPosition,
) -> BotResult<()> {
    // Relative teleports (`/tp ~ ~25 ~`) carry offsets; the bot's
    // pitch counts as 0.
    let rel = |bit: i32, current: f64, v: f64| {
        if t.relatives & bit != 0 {
            current + v
        } else {
            v
        }
    };
    let (cx, cy, cz) = pos.unwrap_or_default();
    let c = &t.change;
    let p = (
        rel(relative::X, cx, c.position.x),
        rel(relative::Y, cy, c.position.y),
        rel(relative::Z, cz, c.position.z),
    );
    conn.queue(&AcceptTeleportation {
        id: t.teleport_id,
        x: p.0,
        y: p.1,
        z: p.2,
        y_rot: rel(relative::Y_ROT, st.yaw, f64::from(c.y_rot)) as f32,
        x_rot: c.x_rot,
    })?;
    let own = st.cheat.as_mut().is_some_and(CheatState::teleported) || st.pattern.teleported();
    if st.teleported && !own {
        bot.metrics.setbacks.fetch_add(1, Ordering::Relaxed);
    }
    st.teleported = true;
    if pos.is_none() || st.home_reset {
        st.home = (p.0, p.2);
        st.home_reset = false;
    } else if joined && !own {
        bot.metrics.teleports.fetch_add(1, Ordering::Relaxed);
    }
    *pos = Some(p);
    Ok(())
}

/// After the packets of a read: the join once the position and a chunk are there, the full
/// view.
#[inline]
pub(super) fn after_read(
    st: &mut PlayState,
    bot: &BotRefs<'_>,
    conn: &mut Conn,
    pos: Option<(f64, f64, f64)>,
    joined: &mut bool,
    permit: &mut Option<OwnedSemaphorePermit>,
) -> BotResult<()> {
    // In the world once the position and a first chunk are there, in either
    // order (Paper may send chunks before the position).
    if !*joined && pos.is_some() && !st.loaded.is_empty() {
        *joined = true;
        permit.take();
        let ms = st.started.elapsed().as_secs_f64() * 1e3;
        if st.transferred {
            eprintln!("rejoined {} {ms:.0} ms after the transfer", bot.name);
        }
        if let Ok(mut v) = bot.metrics.join_ms.lock() {
            v.push(ms);
        }
        bot.metrics.joined.fetch_add(1, Ordering::Relaxed);
        bot.metrics.online.fetch_add(1, Ordering::Relaxed);
        conn.queue(&PlayerLoaded)?;
    }
    if *joined && let Some((x, _, z)) = pos {
        let center = ((x / 16.0).floor() as i32, (z / 16.0).floor() as i32);
        st.pattern
            .hop_arrived(&st.loaded, center, st.view, bot.metrics);
    }
    if *joined
        && !st.full_view
        && let Some((x, _, z)) = pos
    {
        let (cx, cz) = ((x / 16.0).floor() as i32, (z / 16.0).floor() as i32);
        st.full_view = (-st.view..=st.view).all(|dz| {
            (-st.view..=st.view).all(|dx| {
                dx * dx + dz * dz > st.view * st.view || st.loaded.contains_key(&(cx + dx, cz + dz))
            })
        });
        if st.full_view
            && let Ok(mut v) = bot.metrics.full_view_ms.lock()
        {
            v.push(st.started.elapsed().as_secs_f64() * 1e3);
        }
    }
    Ok(())
}

/// Ticks between two position updates of an idle client.
const POSITION_REMINDER_TICKS: u64 = 20;

/// One tick: the view's wanted chunks, a new movement mode, the move and the chat.
pub(super) async fn tick_moves(
    st: &mut PlayState,
    bot: &mut BotRefs<'_>,
    conn: &mut Conn,
    pos: &mut Option<(f64, f64, f64)>,
    tick: &mut tokio::time::Interval,
) -> BotResult<()> {
    st.ticks += 1;
    let Some((x, y, z)) = pos.as_mut() else {
        return Ok(());
    };
    let center = ((*x / 16.0).floor() as i32, (*z / 16.0).floor() as i32);
    update_wanted(st, bot, center);
    st.near_wait
        .moved(center, &st.loaded, &bot.metrics.near_chunk_ms);
    st.pattern
        .hop_arrived(&st.loaded, center, st.view, bot.metrics);
    movement_changed(st, bot, tick, (*x, *z));
    let speed = speed(st, bot, conn, (&mut *x, &mut *y, &mut *z))?;
    if let Some(ms) = st.pattern.arrival_complete(&st.loaded, center, st.view)
        && let Ok(mut v) = bot.metrics.to_ms.lock()
    {
        v.push(ms);
    }
    if bot.say.has_changed().unwrap_or(false) {
        let text = bot.say.borrow_and_update().clone();
        if let Some(text) = crate::control::addressed(bot.name, &text) {
            if text == "!view" {
                conn.view.print(bot.name);
            } else if text == "!skins" {
                conn.view.print_skins(bot.name);
            } else if text == "!tablist" {
                conn.view.print_tab_list(bot.name);
            } else if text == "!players" {
                conn.view.print_players(bot.name);
            } else if text == "!names" {
                conn.view.print_names(bot.name);
            } else if let Some(what) = text.strip_prefix("!voice ") {
                st.voice.command(what.trim(), bot.name, conn)?;
            } else if let Some(what) = text.strip_prefix("!axiom") {
                st.axiom.command(what.trim(), bot.name, conn)?;
            } else if text == "!fly" || text == "!unfly" {
                st.axiom.fly(text == "!fly", conn)?;
            } else if let Some(way) = text.strip_prefix("!noclip ") {
                st.axiom.no_clip(way);
            } else if text == "!pickentity" {
                // A middle click on the nearest mob the bot sees.
                if let Some((id, ..)) = nearest_mob(&st.seen, (*x, *y, *z)) {
                    conn.queue(&PickItemFromEntity {
                        id,
                        include_data: false,
                    })?;
                }
            } else if text == "!attackmob" {
                // A left click on the nearest mob the bot sees.
                if let Some((entity_id, ..)) = nearest_mob(&st.seen, (*x, *y, *z)) {
                    conn.queue(&Attack { entity_id })?;
                }
            } else if let Some(rest) = text.strip_prefix("!interactmob") {
                // A right click on the nearest mob the bot sees; `sneak` as a sneaking player.
                if let Some((entity_id, ..)) = nearest_mob(&st.seen, (*x, *y, *z)) {
                    conn.queue(&Interact {
                        entity_id,
                        hand: Hand::MainHand,
                        location: LpVec3(Vec3 {
                            x: 0.0,
                            y: 0.5,
                            z: 0.0,
                        }),
                        using_secondary_action: rest.trim() == "sneak",
                    })?;
                }
            } else {
                if text.starts_with("/tp ") {
                    st.pattern.arm_teleport();
                }
                crate::control::say(conn, text, &mut st.sequence, st.screen)?;
            }
        }
    }
    if let Movement::Cheat(kind) = st.movement {
        let here = (*x, *y, *z);
        st.cheat
            .get_or_insert_with(|| CheatState::new(here, st.yaw))
            .tick(kind, conn, &st.seen, &st.ground, (x, y, z))?;
        conn.queue(&ClientTickEnd)?;
        conn.flush().await?;
        return Ok(());
    }
    if st.axiom.step(conn, (&mut *x, &mut *y, &mut *z))? {
        conn.queue(&ClientTickEnd)?;
        conn.flush().await?;
        return Ok(());
    }
    if st.movement == Movement::Still {
        // An idle Vanilla client still sends its position every 20 ticks (the position reminder
        // of `LocalPlayer.sendPosition`); the server checks on that move which entities the
        // player sees, so idle bots near each other get paired as real players do.
        if st.ticks.is_multiple_of(POSITION_REMINDER_TICKS) {
            conn.queue(&MovePlayerPos {
                x: *x,
                y: *y,
                z: *z,
                flags: MoveFlags {
                    on_ground: true,
                    horizontal_collision: false,
                },
            })?;
        }
        conn.queue(&ClientTickEnd)?;
        conn.flush().await?;
        return Ok(());
    }
    if let Some(command) = st.pattern.take_command() {
        crate::control::say(conn, &command, &mut st.sequence, st.screen)?;
    }
    let rad = st.yaw.to_radians();
    step_position(st, bot, (x, y, z), speed, rad);
    conn.queue(&MovePlayerPosRot {
        x: *x,
        y: *y,
        z: *z,
        y_rot: (st.yaw.rem_euclid(360.0)) as f32,
        x_rot: st.pattern.pitch(),
        flags: MoveFlags {
            on_ground: matches!(st.movement, Movement::Random | Movement::Survival),
            horizontal_collision: false,
        },
    })?;
    conn.queue(&ClientTickEnd)?;
    if let Some(every) = st.chat_every
        && tokio::time::Instant::now() >= st.next_chat
    {
        st.next_chat += every;
        let n = bot.rng.next_u64() % 1000;
        match n % 3 {
            // `--chat-mix`: a command and a plugin message besides the chat messages.
            1 if bot.config.chat_mix => {
                crate::control::say(conn, "/list", &mut st.sequence, st.screen)?;
            }
            2 if bot.config.chat_mix => {
                crate::control::say(conn, "!payload bench:ping 01", &mut st.sequence, st.screen)?;
            }
            _ => conn.queue_body(&crate::control::chat_body(&format!(
                "hello from {} #{n}",
                bot.name
            )))?,
        }
    }
    conn.flush().await?;
    Ok(())
}

/// The chunks that entered the view around `center` and did not arrive yet; those that left
/// it unsent count as missed.
#[inline]
fn update_wanted(st: &mut PlayState, bot: &BotRefs<'_>, center: (i32, i32)) {
    if st.full_view && st.wanted_center != Some(center) {
        let inside = |c: (i32, i32), p: (i32, i32)| {
            let (dx, dz) = (p.0 - c.0, p.1 - c.1);
            dx * dx + dz * dz <= st.view * st.view
        };
        // Chunks that left the view unsent were missed.
        let now = Instant::now();
        let before = st.wanted.len();
        st.wanted.retain(|&p, _| inside(center, p));
        bot.metrics
            .view_missed
            .fetch_add((before - st.wanted.len()) as u64, Ordering::Relaxed);
        let before = st.wanted.len();
        for dz in -st.view..=st.view {
            for dx in -st.view..=st.view {
                let p = (center.0 + dx, center.1 + dz);
                if inside(center, p)
                    && !st.loaded.contains_key(&p)
                    && st.wanted_center.is_none_or(|old| !inside(old, p))
                {
                    st.wanted.entry(p).or_insert(now);
                }
            }
        }
        bot.metrics
            .view_entered
            .fetch_add((st.wanted.len() - before) as u64, Ordering::Relaxed);
        st.wanted_center = Some(center);
    }
}

/// A new movement mode: home at `(x, z)`, a new heading, the tick period.
#[inline]
fn movement_changed(
    st: &mut PlayState,
    bot: &mut BotRefs<'_>,
    tick: &mut tokio::time::Interval,
    (x, z): (f64, f64),
) {
    if bot.movement.has_changed().unwrap_or(false) {
        let was_flying = st.movement.flies();
        st.movement = bot.movement.borrow_and_update().for_bot(bot.index);
        st.next_turn = turn_deadline(st.movement);
        st.home = (x, z);
        // Flight after flight keeps its direction, so it goes on into new terrain whatever
        // other random draws came before (#442).
        if !(was_flying && st.movement.flies()) {
            st.yaw = bot.rng.next_f64() * 360.0;
        }
        st.pattern.restart(st.yaw, st.movement, bot.rng);
        st.goal = None;
        st.cheat = None;
        if !tracks_entities(st.movement) && !bot.config.log_chat {
            st.seen.clear();
        }
        if tick.period() != tick_period(st.movement) {
            *tick = tokio::time::interval(tick_period(st.movement));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        }
    }
}

/// The speed of this tick's move (and the heading, the survival actions).
#[inline]
fn speed(
    st: &mut PlayState,
    bot: &mut BotRefs<'_>,
    conn: &mut Conn,
    (x, y, z): (&mut f64, &mut f64, &mut f64),
) -> BotResult<f64> {
    if let Some(speed) = st
        .pattern
        .step(st.movement, bot.rng, st.home, &mut st.yaw, (x, y, z))
    {
        return Ok(speed);
    }
    Ok(match st.movement {
        Movement::Still | Movement::Cheat(_) => 0.0,
        Movement::Spread { radius } => {
            let (gx, gz) = *st.goal.get_or_insert_with(|| {
                // Uniform in the disk around the point where the mode started.
                let r = radius * bot.rng.next_f64().sqrt();
                let a = bot.rng.next_f64() * std::f64::consts::TAU;
                (*x + r * a.cos(), *z + r * a.sin())
            });
            let (dx, dz) = (gx - *x, gz - *z);
            let left = (dx * dx + dz * dz).sqrt();
            st.yaw = (-dx).atan2(dz).to_degrees();
            climb(y, (SPREAD_SPEED / 20.0).min(left))
        }
        Movement::Survival => survival_speed(st, bot, conn, (x, y, z))?,
        Movement::Random => {
            // Drift the heading, turn back home outside the radius.
            let (dx, dz) = (*x - st.home.0, *z - st.home.1);
            if dx * dx + dz * dz > bot.config.radius * bot.config.radius {
                st.yaw = (-dx).atan2(dz).to_degrees() + 180.0 + bot.rng.range(-30.0, 30.0);
            } else {
                st.yaw += bot.rng.range(-15.0, 15.0);
            }
            WALK_SPEED
        }
        Movement::Zigzag { .. }
        | Movement::Circle { .. }
        | Movement::BackForth { .. }
        | Movement::Glide
        | Movement::Hop { .. }
        | Movement::Worlds { .. }
        | Movement::To { .. }
        | Movement::Look
        | Movement::Mix => 0.0,
        Movement::Straight { speed, turn } => {
            if let Some(at) = st.next_turn
                && tokio::time::Instant::now() >= at
            {
                st.next_turn = Some(at + Duration::from_secs_f64(turn));
                st.yaw = bot.rng.next_f64() * 360.0;
            }
            climb(y, speed / 20.0)
        }
    })
}

/// The speed of a survival bot: dead and building bots stand, others chase mobs, build or
/// walk.
#[inline]
fn survival_speed(
    st: &mut PlayState,
    bot: &mut BotRefs<'_>,
    conn: &mut Conn,
    (x, y, z): (&mut f64, &mut f64, &mut f64),
) -> BotResult<f64> {
    // Dead bots wait for the respawn; building and fighting bots
    // stand.
    let mut speed = WALK_SPEED;
    if st.dead {
        speed = 0.0;
    } else if let Some(b) = st.build {
        speed = 0.0;
        let dig = BlockPos {
            x: b.pos.x,
            y: b.pos.y,
            z: b.pos.z,
        };
        if st.ticks == b.at + 2 {
            conn.queue(&PlayerActionPacket {
                action: DigAction::StartDestroyBlock,
                pos: dig,
                direction: 1,
                sequence: next(&mut st.sequence),
            })?;
        } else if st.ticks >= b.at + 2 + DIG_TICKS {
            conn.queue(&PlayerActionPacket {
                action: DigAction::StopDestroyBlock,
                pos: dig,
                direction: 1,
                sequence: next(&mut st.sequence),
            })?;
            lower(&mut st.ground, b.pos);
            bot.metrics.broken.fetch_add(1, Ordering::Relaxed);
            st.build = None;
        }
    } else if let Some((id, d, ex, ez)) = nearest_mob(&st.seen, (*x, *y, *z))
        && d < CHASE_RANGE
        && (ex - st.home.0).hypot(ez - st.home.1) < bot.config.radius + CHASE_RANGE
    {
        st.yaw = (-(ex - *x)).atan2(ez - *z).to_degrees();
        if d < ATTACK_RANGE {
            speed = 0.0;
            if st.ticks >= st.next_attack {
                st.next_attack = st.ticks + ATTACK_EVERY;
                conn.queue(&Attack { entity_id: id })?;
                bot.metrics.attacks.fetch_add(1, Ordering::Relaxed);
            }
        }
    } else if st.ticks >= st.next_build {
        st.next_build = st.ticks + BUILD_EVERY;
        // The column two blocks ahead: out of the bot's box, in reach.
        let rad = st.yaw.to_radians();
        let bx = (*x - rad.sin() * 2.0).floor() as i32;
        let bz = (*z + rad.cos() * 2.0).floor() as i32;
        if let Some(top) = raise(&mut st.ground, bx, bz) {
            speed = 0.0;
            conn.queue(&UseItemOn {
                hand: Hand::MainHand,
                pos: BlockPos {
                    x: bx,
                    y: top - 1,
                    z: bz,
                },
                face: 1,
                cursor_x: 0.5,
                cursor_y: 1.0,
                cursor_z: 0.5,
                inside: false,
                world_border_hit: false,
                sequence: next(&mut st.sequence),
            })?;
            bot.metrics.placed.fetch_add(1, Ordering::Relaxed);
            st.build = Some(Build {
                pos: BlockPos {
                    x: bx,
                    y: top,
                    z: bz,
                },
                at: st.ticks,
            });
        }
    } else {
        // Drift the heading, turn back home outside the radius.
        let (dx, dz) = (*x - st.home.0, *z - st.home.1);
        if dx * dx + dz * dz > bot.config.radius * bot.config.radius {
            st.yaw = (-dx).atan2(dz).to_degrees() + 180.0 + bot.rng.range(-30.0, 30.0);
        } else {
            st.yaw += bot.rng.range(-15.0, 15.0);
        }
    }
    Ok(speed)
}

/// Moves by `speed` along the heading `rad`: walkers turn at walls and climb steps, flyers wait
/// at the edge of their chunks.
#[inline]
fn step_position(
    st: &mut PlayState,
    bot: &mut BotRefs<'_>,
    (x, y, z): (&mut f64, &mut f64, &mut f64),
    speed: f64,
    rad: f64,
) {
    let (old_x, old_z) = (*x, *z);
    *x -= rad.sin() * speed;
    *z += rad.cos() * speed;
    if matches!(st.movement, Movement::Random | Movement::Survival)
        && let Some(new) = ground_at(&st.ground, *x, *z)
        && (new > *y + MAX_CLIMB || new < *y - MAX_DROP || new > *y + 1e-6)
    {
        // Walls and cliffs turn the bot around; a step up is climbed first,
        // straight up, then walked onto. A walker that jumped onto tree tops or
        // dropped off cliffs in one move would be set back by every server
        // ("moved too quickly"), and Vanilla logs each setback on its main thread.
        *x = old_x;
        *z = old_z;
        if new > *y + MAX_CLIMB || new < *y - MAX_DROP {
            st.yaw += 180.0 + bot.rng.range(-45.0, 45.0);
        } else {
            *y = new.min(*y + CLIMB_STEP);
        }
    } else if st.movement.flies() && speed > 0.0 {
        // Like the game client, which does not move in chunks it does not
        // have: the bot waits at the edge of its chunks.
        let chunk = ((*x / 16.0).floor() as i32, (*z / 16.0).floor() as i32);
        if st.loaded.contains_key(&chunk) {
            let cm = (*x - old_x).hypot(*z - old_z) * 100.0;
            bot.metrics.flown_cm.fetch_add(cm as u64, Ordering::Relaxed);
        } else {
            *x = old_x;
            *z = old_z;
            bot.metrics.stalled_ticks.fetch_add(1, Ordering::Relaxed);
        }
        bot.metrics.flight_ticks.fetch_add(1, Ordering::Relaxed);
    } else if matches!(st.movement, Movement::Random | Movement::Survival)
        && let Some(new) = ground_at(&st.ground, *x, *z)
    {
        // Up at once; down only once the box left the higher ground, as
        // the server moves along y first, at the old position.
        *y = match ground_at(&st.ground, old_x, old_z) {
            Some(old) if new < *y => new.max(old.min(*y)),
            _ => new,
        };
    }
}

/// A latency probe and the count of missing chunks near the bot and in its view.
#[inline]
pub(super) fn probe(
    st: &PlayState,
    bot: &BotRefs<'_>,
    conn: &mut Conn,
    pos: Option<(f64, f64, f64)>,
) -> BotResult<()> {
    if let Some((x, _, z)) = pos {
        let (cx, cz) = ((x / 16.0).floor() as i32, (z / 16.0).floor() as i32);
        let mut missing = 0;
        for dz in -NEAR..=NEAR {
            for dx in -NEAR..=NEAR {
                missing += u64::from(!st.loaded.contains_key(&(cx + dx, cz + dz)));
            }
        }
        bot.metrics
            .near_missing
            .fetch_add(missing, Ordering::Relaxed);
        bot.metrics
            .near_checked
            .fetch_add(((2 * NEAR + 1) * (2 * NEAR + 1)) as u64, Ordering::Relaxed);
        let (mut checked, mut missing) = (0, 0);
        for dz in -st.view..=st.view {
            for dx in -st.view..=st.view {
                if dx * dx + dz * dz <= st.view * st.view {
                    checked += 1;
                    missing += u64::from(!st.loaded.contains_key(&(cx + dx, cz + dz)));
                }
            }
        }
        bot.metrics
            .view_missing
            .fetch_add(missing, Ordering::Relaxed);
        bot.metrics
            .view_checked
            .fetch_add(checked, Ordering::Relaxed);
    }
    let mut b = body(ids::play::serverbound::PING_REQUEST);
    i64::try_from(micros_since(st.started))
        .unwrap_or(i64::MAX)
        .encode(&mut b);
    conn.queue_body(&b)?;
    Ok(())
}
