//! One bot: login, configuration and the play loop (random walk, straight flight, spread,
//! standing still, survival play or a cheat, chat, latency probes).
//!
//! Incoming packets are framed and counted; only the few a client must answer are decoded.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use hybrid_data::entity::ENTITY_TYPES;
use hybrid_protocol::Decode;
use hybrid_protocol::codec::{Reader, write_str, write_varint};
use hybrid_protocol::frame::{FrameDecoder, FrameEncoder, RawFrame};
use hybrid_protocol::ids;
use hybrid_protocol::packets::common::ClientInfo;
use hybrid_protocol::packets::configuration::serverbound as csb;
use hybrid_protocol::packets::handshake::{Intent, Intention};
use hybrid_protocol::packets::login::{
    CookieResponse, CustomQueryAnswer, Hello, LoginAcknowledged,
};
use hybrid_protocol::packets::play::clientbound::{
    AddEntity, CustomPayload, DisguisedChat, EntityPositionSync, MoveEntityPos, MoveEntityPosRot,
    OpenScreen, PlayerChat, PlayerPosition, PositionPath, RemoveEntities, SetActionBarText,
    SetTitleText, SystemChat, TabList, TeleportEntity, VecDelta,
};
use hybrid_protocol::packets::play::serverbound::{Attack, MoveFlags, MovePlayerPosRot, Punch};
use hybrid_protocol::sets::{ClientboundConfiguration, ClientboundLogin};
use hybrid_protocol::text::Component;
use hybrid_protocol::types::{BlockPos, Uuid};
use tokio::net::TcpStream;
use tokio::sync::{OwnedSemaphorePermit, watch};

use crate::{Cheat, ChunkMap, Config, Metrics, Movement};

pub mod first_join;
mod io;
mod pack;
mod pattern;
mod play;

use io::{GroundArea, IdSet, Inflater};
use pack::Pack;
use play::{BotRefs, PlayState};

/// Walking speed in blocks per tick (Vanilla's 4.317 blocks per second).
const WALK_SPEED: f64 = 4.317 / 20.0;
/// Sprinting speed in blocks per tick (Vanilla's 5.612 blocks per second).
const SPRINT_SPEED: f64 = 5.612 / 20.0;
/// Cruise altitude of straight flight: above the highest overworld terrain, so no move
/// collides with blocks.
const FLIGHT_Y: f64 = 300.0;
/// Climb or descent towards the cruise altitude in blocks per tick.
const CLIMB_SPEED: f64 = 5.0;
/// Seconds between latency probes (`ping_request`).
const PROBE_INTERVAL: Duration = Duration::from_secs(5);
/// Chunks around the bot that count as "near" for the holes metric: a square of
/// (2 * NEAR + 1)² chunks.
const NEAR: i32 = 2;
/// Speed of the flight to the spread point in blocks per second (boat on blue ice).
const SPREAD_SPEED: f64 = 72.7;
/// Id of the `MOTION_BLOCKING` heightmap in `level_chunk_with_light`.
const MOTION_BLOCKING: i32 = 4;
/// Lowest block y of the overworld, the base of the heightmap values (load tests run there).
const MIN_Y: f64 = -64.0;
/// Half the width of a player's bounding box.
const HALF_WIDTH: f64 = 0.3;
/// Survival: ticks between two building rounds (place a block, break it again).
const BUILD_EVERY: u64 = 200;
/// Survival: ticks a bot digs before it finishes breaking (dirt by hand takes 15).
const DIG_TICKS: u64 = 24;
/// Survival: mobs within this many blocks are chased, within `ATTACK_RANGE` hit.
const CHASE_RANGE: f64 = 16.0;
const ATTACK_RANGE: f64 = 2.5;
/// Survival: ticks between two hits (a sword's attack cooldown is 12.5).
const ATTACK_EVERY: u64 = 13;
/// Survival: higher ground than this is a wall, a drop deeper than `MAX_DROP` a cliff; steps
/// up are climbed by `CLIMB_STEP` per tick.
const MAX_CLIMB: f64 = 1.25;
const MAX_DROP: f64 = 3.0;
const CLIMB_STEP: f64 = 0.42;
/// Height of a standing player's eyes above its feet.
const EYE_HEIGHT: f64 = 1.62;
/// Fly cheat: the climb per tick, its height and the hover's sideways drift per tick.
const FLY_RISE: f64 = 0.4;
const FLY_HEIGHT: f64 = 10.0;
const HOVER_DRIFT: f64 = 0.01;
/// Speed cheat: its factor on sprinting; speed and timer cheats: the length of their line.
const SPEED_FACTOR: f64 = 3.0;
const LINE: f64 = 20.0;
/// Reach cheat: ticks between two hits, and the range of its targets (eye to the target's
/// middle).
const REACH_EVERY: u64 = 10;
const REACH_MIN: f64 = 3.6;
const REACH_MAX: f64 = 5.8;
/// Killaura cheat: everything within this many blocks (eye to middle) is hit every tick.
const AURA_RANGE: f64 = 4.5;
/// Nofall cheat: ticks between two `/tp` commands (the first comes 20 ticks after the mode
/// started), and Vanilla's gravity and vertical drag per tick.
const NOFALL_EVERY: u64 = 160;
const NOFALL_FIRST: u64 = 20;
const GRAVITY: f64 = 0.08;
const DRAG: f64 = 0.98;
/// Time between two ticks; the timer cheat's runs 1.5 times as fast.
const TICK: Duration = Duration::from_millis(50);
const TIMER_TICK: Duration = Duration::from_millis(33);

/// The ground of one chunk: the `MOTION_BLOCKING` heights by `x + 16 * z`, as block y above
/// [`MIN_Y`].
type Ground = Box<[u16; 256]>;

pub(crate) type BotResult<T> = Result<T, String>;

/// Runs one bot until it is disconnected; records the outcome in `metrics`.
pub async fn run(
    index: u64,
    config: Arc<Config>,
    metrics: Arc<Metrics>,
    movement: watch::Receiver<Movement>,
    mut say: watch::Receiver<String>,
    permit: OwnedSemaphorePermit,
) {
    // Only what is said after the bot started.
    say.mark_unchanged();
    let mut bot = Bot {
        index,
        movement,
        say,
        name: format!("{}{index:05}", config.prefix),
        rng: Rng::new(config.seed ^ index.wrapping_mul(0x9E37_79B9_7F4A_7C15)),
        config,
        metrics,
        conn: None,
        transfer: None,
    };
    let mut joined = false;
    let mut permit = Some(permit);
    let mut result = bot.play(&mut joined, &mut permit).await;
    // A transfer: the bot joins the address it names, like a client.
    while let Err(e) = &result
        && let Some((host, port)) = e
            .strip_prefix(TRANSFERRED)
            .and_then(|to| to.rsplit_once(':'))
    {
        bot.transfer = Some((host.to_owned(), port.parse().unwrap_or(25565)));
        if std::mem::take(&mut joined) {
            bot.metrics.online.fetch_sub(1, Ordering::Relaxed);
        }
        result = bot.play(&mut joined, &mut permit).await;
    }
    let reason = match result {
        Ok(()) => "closed".to_owned(),
        Err(e) => e,
    };
    if joined {
        bot.metrics.online.fetch_sub(1, Ordering::Relaxed);
        bot.metrics.disconnected.fetch_add(1, Ordering::Relaxed);
    } else {
        bot.metrics.failed.fetch_add(1, Ordering::Relaxed);
    }
    bot.metrics.error(reason);
}

/// Connects to the loopback address `host` from the local address `127.0.0.(2 + k)`.
async fn connect_from(host: std::net::Ipv4Addr, port: u16, k: u64) -> std::io::Result<TcpStream> {
    let k = u32::try_from(k).unwrap_or(0) + 2;
    let source = std::net::Ipv4Addr::from(0x7F00_0000 | k);
    let socket = tokio::net::TcpSocket::new_v4()?;
    socket.bind((source, 0).into())?;
    socket.connect((host, port).into()).await
}

struct Bot {
    index: u64,
    movement: watch::Receiver<Movement>,
    /// Text to send once (`say` on stdin): a chat message or, with a leading `/`, a command.
    say: watch::Receiver<String>,
    name: String,
    rng: Rng,
    config: Arc<Config>,
    metrics: Arc<Metrics>,
    conn: Option<Conn>,
    /// The address of the last transfer: the bot joins it with a transfer handshake.
    transfer: Option<(String, u16)>,
}

/// How [`Bot::play`] ends on a transfer: the error is this and `host:port`.
pub(crate) const TRANSFERRED: &str = "transferred to ";

/// What the play loop does with an incoming packet.
enum Action {
    KeepAlive(i64),
    Ping(i32),
    Teleport(PlayerPosition),
    BatchFinished,
    Chunk(i32, i32, Option<Ground>),
    Forget(i32, i32),
    Pong(i64),
    /// A disconnect by the server: the reason's plain text and its JSON form.
    Disconnect(String, String),
    StartConfiguration,
    /// An entity appeared.
    Entity(i32, Seen),
    EntityMoved(i32, [f64; 3]),
    EntityAt(i32, [f64; 3]),
    EntitiesRemoved(Vec<i32>),
    Health(f32),
    Respawned,
    /// Text the player sees (`--log-chat`): kind, component JSON, sender name JSON.
    Chat(&'static str, String, Option<String>),
    /// A menu opened (`--log-chat`): its container id and title JSON.
    Screen(i32, String),
    /// The server sends the player to another address.
    Transfer(String, i32),
    /// A plugin message (`--log-chat`): channel and data.
    Payload(String, Vec<u8>),
    /// A server resource pack (`--log-chat`).
    Pack(Pack),
}

/// A survival bot's building round: place a block next to it, then dig it away.
#[derive(Debug, Clone, Copy)]
struct Build {
    /// The block the bot placed and digs (its column's ground rose by one).
    pos: BlockPos,
    /// Tick of the placement; digging starts 2 ticks later and ends `DIG_TICKS` after that.
    at: u64,
}

/// An entity a survival, reach or killaura bot sees.
struct Seen {
    pos: [f64; 3],
    /// Living, but no player.
    mob: bool,
    /// Another player.
    player: bool,
    /// Height of its box (0 for unknown types).
    height: f64,
}

/// The nofall cheat's fall: from its `/tp` up until it is back on the ground.
#[derive(Debug, Clone, Copy)]
enum Fall {
    Idle,
    /// The `/tp` is sent, the server's teleport not there yet; the y to fall back to.
    Requested(f64),
    /// Falling to `ground` at vertical velocity `v` (blocks per tick).
    Falling {
        ground: f64,
        v: f64,
    },
}

/// A cheat mode's state, from the tick the mode started.
struct CheatState {
    /// Where the mode started: the base of the fly cheat's climb, one end of the line of the
    /// speed and timer cheats.
    start: (f64, f64, f64),
    /// The bot's heading when the mode started: the direction of the line and the fixed
    /// rotation of the other cheats.
    heading: f64,
    /// The rotation sent (the reach cheat looks at its targets).
    yaw: f64,
    pitch: f64,
    /// Speed and timer: 1 away from the start along the heading, -1 back.
    dir: f64,
    fall: Fall,
    /// Ticks since the mode started.
    ticks: u64,
}

impl Bot {
    /// Connects to the server. Against a loopback IPv4 host each bot uses one of
    /// `source_ips` local addresses (`127.0.0.2` ...), as players come from many addresses:
    /// the server's per-address limit of pending logins then does not cap the join rate.
    async fn connect(&self) -> BotResult<TcpStream> {
        let config = &self.config;
        if let Some((host, port)) = &self.transfer {
            return TcpStream::connect((host.as_str(), *port))
                .await
                .map_err(|e| format!("connect to the transfer {host}: {e}"));
        }
        let host = config.host.parse::<std::net::Ipv4Addr>().ok();
        let stream = match host.filter(|h| h.is_loopback() && config.source_ips > 0) {
            Some(host) => {
                let n = u64::from(config.source_ips);
                connect_from(host, config.port, self.index % n).await
            }
            None => TcpStream::connect((config.host.as_str(), config.port)).await,
        };
        stream.map_err(|e| format!("connect: {e}"))
    }

    async fn play(
        &mut self,
        joined: &mut bool,
        permit: &mut Option<OwnedSemaphorePermit>,
    ) -> BotResult<()> {
        let started = Instant::now();
        let stream = self.connect().await?;
        stream
            .set_nodelay(true)
            .map_err(|e| format!("nodelay: {e}"))?;
        let conn = self
            .conn
            .insert(Conn::new(stream, Arc::clone(&self.metrics)));
        conn.login(&self.name, &self.config, self.transfer.as_ref())
            .await?;

        // Play: answer what must be answered, walk once the first chunk is there.
        let mut pos: Option<(f64, f64, f64)> = None;
        let home = (0.0, 0.0);
        // The next server teleport sets home (after a respawn).
        let home_reset = false;
        let yaw: f64 = self.rng.next_f64() * 360.0;
        let movement = self.movement.borrow_and_update().for_bot(self.index);
        let next_turn = turn_deadline(movement);
        // Spread: the point this bot flies to (picked when the mode starts).
        let goal: Option<(f64, f64)> = None;
        let loaded: ChunkMap<Instant> = ChunkMap::default();
        // The ground of the chunks the random walk can reach: bots walk on the terrain
        // instead of into it, which the server would answer with a setback.
        let ground: ChunkMap<Ground> = ChunkMap::default();
        // Full view: every chunk within the view distance (a circle) has arrived.
        let full_view = false;
        let view = i32::from(self.config.view_distance.max(1));
        // Chunks that entered the view after the full view and did not arrive yet, with the
        // time they entered; the chunk the bot stood in when they were last updated.
        let wanted: ChunkMap<Instant> = ChunkMap::default();
        let wanted_center: Option<(i32, i32)> = None;
        let near_wait = crate::near::NearWait::default();
        let mut tick = tokio::time::interval_at(
            tokio::time::Instant::now() + Duration::from_millis(self.rng.next_u64() % 50),
            tick_period(movement),
        );
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut probe = tokio::time::interval(PROBE_INTERVAL);
        let chat_every = (self.config.chat_interval > 0.0)
            .then(|| Duration::from_secs_f64(self.config.chat_interval));
        let next_chat = tokio::time::Instant::now()
            + chat_every.map_or(Duration::ZERO, |d| d.mul_f64(self.rng.next_f64()));
        let mut actions = Vec::new();
        // Survival: entities in view, the running building round, tick counters.
        let seen: HashMap<i32, Seen> = HashMap::new();
        let build: Option<Build> = None;
        let ticks: u64 = 0;
        let next_build: u64 = BUILD_EVERY / 2 + self.rng.next_u64() % BUILD_EVERY;
        let next_attack: u64 = 0;
        let sequence: i32 = 0;
        // The container id of the menu opened last (`!click`, `!close`).
        let screen: i32 = 0;
        let dead = false;
        // Cheat modes: their state, created at their first tick.
        let cheat: Option<CheatState> = None;
        // Setbacks: teleports after the first one.
        let teleported = false;
        let mut st = PlayState {
            started,
            home,
            home_reset,
            yaw,
            movement,
            next_turn,
            goal,
            loaded,
            ground,
            full_view,
            view,
            wanted,
            wanted_center,
            near_wait,
            chat_every,
            next_chat,
            seen,
            build,
            ticks,
            next_build,
            next_attack,
            sequence,
            screen,
            dead,
            cheat,
            teleported,
            transferred: self.transfer.is_some(),
            voice: crate::voice::Voice::default(),
            axiom: crate::axiom::Axiom::default(),
            pattern: pattern::Pattern::new(yaw, movement, &mut self.rng),
        };
        let mut bot = BotRefs {
            index: self.index,
            name: &self.name,
            rng: &mut self.rng,
            config: &self.config,
            metrics: &self.metrics,
            movement: &mut self.movement,
            say: &mut self.say,
        };
        loop {
            tokio::select! {
                ready = conn.stream.readable() => {
                    ready.map_err(|e| format!("read: {e}"))?;
                    conn.fill()?;
                    // A teleport in this read may set home before its chunks are handled:
                    // until home is known, the ground of every chunk is read.
                    conn.inflater.ground = if pos.is_none() || st.home_reset {
                        GroundArea::EVERYWHERE
                    } else {
                        play::ground_area(&st, &bot)
                    };
                    // Scripted bots (`--log-chat`) track entities for `!pickentity`.
                    let entities = tracks_entities(st.movement) || bot.config.log_chat;
                    conn.drain_play(&mut actions, entities, bot.config.log_chat)?;
                    for action in actions.drain(..) {
                        play::handle_action(&mut st, &mut bot, conn, &mut pos, *joined, action).await?;
                    }
                    play::after_read(&mut st, &bot, conn, pos, joined, permit)?;
                    conn.flush().await?;
                }
                _ = tick.tick(), if *joined => {
                    play::tick_moves(&mut st, &mut bot, conn, &mut pos, &mut tick).await?;
                }
                _ = probe.tick(), if *joined => {
                    play::probe(&st, &bot, conn, pos)?;
                    conn.flush().await?;
                }
            }
        }
    }
}

/// The next block action sequence number.
pub(crate) fn next(sequence: &mut i32) -> i32 {
    *sequence = sequence.wrapping_add(1);
    *sequence
}

/// The nearest mob: id, distance and horizontal position.
fn nearest_mob(
    seen: &HashMap<i32, Seen>,
    (x, y, z): (f64, f64, f64),
) -> Option<(i32, f64, f64, f64)> {
    seen.iter()
        .filter(|(_, e)| e.mob)
        .map(|(&id, e)| {
            let d =
                ((e.pos[0] - x).powi(2) + (e.pos[1] - y).powi(2) + (e.pos[2] - z).powi(2)).sqrt();
            (id, d, e.pos[0], e.pos[2])
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Mobs and other players with their distance from `eye` to the middle of their box.
fn targets(seen: &HashMap<i32, Seen>, eye: [f64; 3]) -> impl Iterator<Item = (i32, f64, [f64; 3])> {
    seen.iter()
        .filter(|(_, e)| e.mob || e.player)
        .map(move |(&id, e)| {
            let middle = [e.pos[0], e.pos[1] + e.height / 2.0, e.pos[2]];
            let d = ((middle[0] - eye[0]).powi(2)
                + (middle[1] - eye[1]).powi(2)
                + (middle[2] - eye[2]).powi(2))
            .sqrt();
            (id, d, middle)
        })
}

/// Whether the bots of a mode track the entities around them.
fn tracks_entities(movement: Movement) -> bool {
    matches!(
        movement,
        Movement::Survival | Movement::Cheat(Cheat::Reach | Cheat::Killaura)
    )
}

/// Time between two ticks of a mode.
fn tick_period(movement: Movement) -> Duration {
    if movement == Movement::Cheat(Cheat::Timer) {
        TIMER_TICK
    } else {
        TICK
    }
}

impl CheatState {
    fn new(start: (f64, f64, f64), heading: f64) -> Self {
        Self {
            start,
            heading,
            yaw: heading,
            pitch: 0.0,
            dir: 1.0,
            fall: Fall::Idle,
            ticks: 0,
        }
    }

    /// A server teleport arrived: whether it answers the nofall cheat's `/tp` (then the fall
    /// starts).
    fn teleported(&mut self) -> bool {
        let Fall::Requested(ground) = self.fall else {
            return false;
        };
        self.fall = Fall::Falling { ground, v: 0.0 };
        true
    }

    /// One tick of cheat `kind`: moves the bot at `x`, `y`, `z` and queues its movement packet
    /// and hits.
    fn tick(
        &mut self,
        kind: Cheat,
        conn: &mut Conn,
        seen: &HashMap<i32, Seen>,
        ground: &ChunkMap<Ground>,
        (x, y, z): (&mut f64, &mut f64, &mut f64),
    ) -> BotResult<()> {
        self.ticks += 1;
        let eye = [*x, *y + EYE_HEIGHT, *z];
        let mut hits = Vec::new();
        let on_ground = match kind {
            Cheat::Fly => {
                let top = self.start.1 + FLY_HEIGHT;
                if *y < top {
                    *y = (*y + FLY_RISE).min(top);
                }
                *x += if self.ticks.is_multiple_of(2) {
                    HOVER_DRIFT
                } else {
                    -HOVER_DRIFT
                };
                false
            }
            Cheat::Speed | Cheat::Timer => {
                let speed = if kind == Cheat::Speed {
                    SPEED_FACTOR * SPRINT_SPEED
                } else {
                    WALK_SPEED
                };
                self.walk_line(speed, ground, (x, y, z));
                true
            }
            Cheat::Reach => {
                if self.ticks.is_multiple_of(REACH_EVERY)
                    && let Some((id, _, middle)) = targets(seen, eye)
                        .filter(|(_, d, _)| (REACH_MIN..=REACH_MAX).contains(d))
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                {
                    let (dx, dy, dz) = (middle[0] - eye[0], middle[1] - eye[1], middle[2] - eye[2]);
                    self.yaw = (-dx).atan2(dz).to_degrees();
                    self.pitch = -dy.atan2(dx.hypot(dz)).to_degrees();
                    hits.push(id);
                }
                true
            }
            Cheat::Killaura => {
                hits.extend(
                    targets(seen, eye)
                        .filter(|(_, d, _)| *d <= AURA_RANGE)
                        .map(|(id, _, _)| id),
                );
                true
            }
            Cheat::Nofall => {
                match self.fall {
                    Fall::Falling { ground, v } => {
                        // Vanilla's order: the velocity of this tick, then the move.
                        let v = (v - GRAVITY) * DRAG;
                        let floor = ground.min(*y);
                        *y = (*y + v).max(floor);
                        self.fall = if *y <= floor {
                            Fall::Idle
                        } else {
                            Fall::Falling { ground, v }
                        };
                    }
                    _ if self.ticks % NOFALL_EVERY == NOFALL_FIRST => {
                        let mut b = body(ids::play::serverbound::CHAT_COMMAND);
                        write_str(&mut b, "tp @s ~ ~25 ~");
                        conn.queue_body(&b)?;
                        self.fall = Fall::Requested(*y);
                    }
                    _ => {}
                }
                true
            }
        };
        conn.queue(&MovePlayerPosRot {
            x: *x,
            y: *y,
            z: *z,
            y_rot: self.yaw.rem_euclid(360.0) as f32,
            x_rot: self.pitch as f32,
            flags: MoveFlags {
                on_ground,
                horizontal_collision: false,
            },
        })?;
        for id in hits {
            conn.queue(&Attack { entity_id: id })?;
            conn.queue(&Punch)?;
            conn.metrics.attacks.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }

    /// Speed and timer: `speed` blocks along the line from the start, back at its ends, on
    /// the known ground (at the same y where the ground is not known); walls and cliffs turn
    /// the bot back early.
    fn walk_line(
        &mut self,
        speed: f64,
        ground: &ChunkMap<Ground>,
        (x, y, z): (&mut f64, &mut f64, &mut f64),
    ) {
        let rad = self.heading.to_radians();
        let (dx, dz) = (-rad.sin(), rad.cos());
        let along = (*x - self.start.0) * dx + (*z - self.start.2) * dz;
        if along >= LINE && self.dir > 0.0 || along <= 0.0 && self.dir < 0.0 {
            self.dir = -self.dir;
        }
        self.yaw = if self.dir > 0.0 {
            self.heading
        } else {
            self.heading + 180.0
        };
        let (old_x, old_z) = (*x, *z);
        *x += dx * speed * self.dir;
        *z += dz * speed * self.dir;
        let Some(new) = ground_at(ground, *x, *z) else {
            return;
        };
        if new > *y + MAX_CLIMB || new < *y - MAX_DROP {
            *x = old_x;
            *z = old_z;
            self.dir = -self.dir;
        } else {
            // Like the random walk: up at once, down once the box left the higher ground.
            *y = match ground_at(ground, old_x, old_z) {
                Some(old) if new < *y => new.max(old.min(*y)),
                _ => new,
            };
        }
    }
}

/// Raises the known ground of block column `x`, `z` by one (a block placed on top); returns
/// the y of the new block, `None` if the chunk is not known.
fn raise(ground: &mut ChunkMap<Ground>, x: i32, z: i32) -> Option<i32> {
    let heights = ground.get_mut(&(x >> 4, z >> 4))?;
    let h = &mut heights[((x & 15) + 16 * (z & 15)) as usize];
    let top = MIN_Y as i32 + i32::from(*h);
    *h += 1;
    Some(top)
}

/// Lowers the known ground of the column of `pos` back to below `pos` (the block was broken).
fn lower(ground: &mut ChunkMap<Ground>, pos: BlockPos) {
    if let Some(heights) = ground.get_mut(&(pos.x >> 4, pos.z >> 4)) {
        let h = u16::try_from(pos.y - MIN_Y as i32).unwrap_or(0);
        let cell = &mut heights[((pos.x & 15) + 16 * (pos.z & 15)) as usize];
        *cell = (*cell).min(h);
    }
}

/// Sum of the steps of a `move_entity_pos(_rot)` delta in blocks.
fn delta_blocks(delta: &VecDelta) -> [f64; 3] {
    let steps: &[[i16; 3]] = match delta {
        VecDelta::Linear(d) | VecDelta::OneStep(_, d, _) => std::slice::from_ref(d),
        VecDelta::Stepped(s, _) => {
            return s.iter().fold([0.0; 3], |mut a, (_, d)| {
                (0..3).for_each(|i| a[i] += f64::from(d[i]) / 4096.0);
                a
            });
        }
    };
    let d = steps[0];
    [
        f64::from(d[0]) / 4096.0,
        f64::from(d[1]) / 4096.0,
        f64::from(d[2]) / 4096.0,
    ]
}

/// The highest ground under a player's box at `x`, `z` (`None`: a chunk is not known).
fn ground_at(ground: &ChunkMap<Ground>, x: f64, z: f64) -> Option<f64> {
    let mut top = 0u16;
    for (dx, dz) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
        let bx = (x + dx * HALF_WIDTH).floor() as i32;
        let bz = (z + dz * HALF_WIDTH).floor() as i32;
        let heights = ground.get(&(bx >> 4, bz >> 4))?;
        top = top.max(heights[((bx & 15) + 16 * (bz & 15)) as usize]);
    }
    Some(MIN_Y + f64::from(top))
}

/// Reads the `MOTION_BLOCKING` heightmap from the rest of `level_chunk_with_light` after the
/// position (`None` if it is missing or malformed).
fn read_ground(r: &mut Reader<'_>) -> Option<Ground> {
    let mut found = None;
    for _ in 0..r.varint().ok()? {
        let kind = r.varint().ok()?;
        let longs = usize::try_from(r.varint().ok()?).ok()?;
        if kind != MOTION_BLOCKING {
            for _ in 0..longs {
                r.i64().ok()?;
            }
            continue;
        }
        // Values do not span longs (`SimpleBitStorage`).
        let per_long = 256usize.div_ceil(longs.max(1));
        let bits = 64 / per_long;
        let mask = (1u64 << bits) - 1;
        let mut heights = Box::new([0u16; 256]);
        for l in 0..longs {
            let v = r.i64().ok()? as u64;
            for k in 0..per_long {
                if let Some(h) = heights.get_mut(l * per_long + k) {
                    *h = ((v >> (k * bits)) & mask) as u16;
                }
            }
        }
        found = Some(heights);
    }
    found
}

/// Moves `y` towards the cruise altitude; returns the horizontal speed: none while climbing,
/// so bots rise straight up out of the terrain instead of flying through hills (which servers
/// that check movement reject).
fn climb(y: &mut f64, speed: f64) -> f64 {
    let step = (FLIGHT_Y - *y).clamp(-CLIMB_SPEED, CLIMB_SPEED);
    *y += step;
    if step.abs() < CLIMB_SPEED { speed } else { 0.0 }
}

/// When straight flight turns next (`None`: never).
fn turn_deadline(movement: Movement) -> Option<tokio::time::Instant> {
    match movement {
        Movement::Straight { turn, .. } if turn > 0.0 => {
            Some(tokio::time::Instant::now() + Duration::from_secs_f64(turn))
        }
        _ => None,
    }
}

/// A packet body starting with its id.
pub(crate) fn body(id: i32) -> Vec<u8> {
    let mut b = Vec::with_capacity(16);
    write_varint(&mut b, id);
    b
}

fn micros_since(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX)
}

/// The connection with framing, compression and byte counters.
pub(crate) struct Conn {
    stream: TcpStream,
    decoder: FrameDecoder,
    encoder: FrameEncoder,
    out: Vec<u8>,
    inflater: Inflater,
    metrics: Arc<Metrics>,
    /// What the player sees of the per-player views (`--log-chat`).
    pub(crate) view: crate::views::ClientView,
    /// Resource pack answers for the play state ([`pack`]).
    later: Vec<(Uuid, hybrid_protocol::packets::common::ResourcePackAction)>,
}

impl Conn {
    /// Handshake, login (offline mode) and configuration; ends in the play state.
    async fn login(
        &mut self,
        name: &str,
        config: &Config,
        transfer: Option<&(String, u16)>,
    ) -> BotResult<()> {
        let (host, port, intent) = match transfer {
            Some((host, port)) => (host.clone(), *port, Intent::Transfer),
            None if config.address.is_empty() => (config.host.clone(), config.port, Intent::Login),
            None => (config.address.clone(), config.port, Intent::Login),
        };
        self.queue(&Intention {
            protocol_version: hybrid_protocol::PROTOCOL_VERSION,
            host,
            port,
            intent,
        })?;
        self.queue(&Hello {
            name: name.into(),
            profile_id: Uuid::offline(name),
        })?;
        self.flush().await?;
        let mut threshold = None;
        loop {
            let frame = self.next_frame().await?;
            match ClientboundLogin::decode(&frame).map_err(|e| format!("login: {e}"))? {
                ClientboundLogin::SetupCompression(c) => threshold = Some(c.threshold),
                ClientboundLogin::LoginFinished(f) => {
                    self.queue(&LoginAcknowledged)?;
                    self.flush().await?;
                    if f.options & hybrid_protocol::packets::login::options::COMPRESSION != 0 {
                        let t = threshold.unwrap_or(0);
                        self.encoder.set_compression(t);
                        self.decoder.set_compression(t);
                    }
                    break;
                }
                ClientboundLogin::LoginDisconnect(d) => {
                    return Err(format!("login refused: {}", d.reason.0.plain()));
                }
                ClientboundLogin::KeyRequest(_) | ClientboundLogin::ApplyOptions(_) => {
                    return Err("server is in online mode".into());
                }
                ClientboundLogin::CustomQuery(q) => self.queue(&CustomQueryAnswer {
                    transaction_id: q.transaction_id,
                    payload: None,
                })?,
                ClientboundLogin::CookieRequest(c) => self.queue(&CookieResponse {
                    key: c.key,
                    payload: None,
                })?,
            }
            self.flush().await?;
        }

        self.configure(config.log_chat.then_some(name), Some(config.view_distance))
            .await
    }

    /// The configuration phase; ends in the play state.
    ///
    /// `client_information` (with `view_distance`; none when the server reconfigures) goes out
    /// with the answer to the server's first configuration packet: a server that handles `login_acknowledged` off its network thread (Spigot) turns
    /// compression on only then, and reads an earlier compressed frame as an uncompressed one.
    ///
    /// `log`: the bot's name with `--log-chat`.
    async fn configure(&mut self, log: Option<&str>, view_distance: Option<i8>) -> BotResult<()> {
        use ids::configuration::clientbound as id;
        let mut inform = view_distance;
        loop {
            let frame = self.next_frame().await?;
            if let Some(view_distance) = inform.take() {
                self.queue(&csb::ClientInformation(ClientInfo {
                    view_distance,
                    ..ClientInfo::default()
                }))?;
                self.flush().await?;
            }
            let packet_id = Reader::new(&frame)
                .varint()
                .map_err(|e| format!("id: {e}"))?;
            // Registries, tags and the rest are only counted.
            if !matches!(
                packet_id,
                id::SELECT_KNOWN_PACKS
                    | id::KEEP_ALIVE
                    | id::PING
                    | id::CODE_OF_CONDUCT
                    | id::DISCONNECT
                    | id::FINISH_CONFIGURATION
                    | id::COOKIE_REQUEST
                    | id::RESOURCE_PACK_PUSH
                    | id::RESOURCE_PACK_POP
            ) {
                continue;
            }
            match ClientboundConfiguration::decode(&frame)
                .map_err(|e| format!("configuration: {e}"))?
            {
                ClientboundConfiguration::SelectKnownPacks(p) => {
                    self.queue(&csb::SelectKnownPacks { packs: p.packs })?;
                }
                ClientboundConfiguration::KeepAlive(k) => {
                    self.queue(&csb::KeepAlive { id: k.id })?;
                }
                ClientboundConfiguration::Ping(p) => self.queue(&csb::Pong { id: p.id })?,
                ClientboundConfiguration::CodeOfConduct(_) => {
                    self.queue(&csb::AcceptCodeOfConduct)?;
                }
                ClientboundConfiguration::CookieRequest(c) => self.queue(&csb::CookieResponse {
                    key: c.key,
                    payload: None,
                })?,
                ClientboundConfiguration::ResourcePackPush(p) => self.pack(log, p.into(), false)?,
                ClientboundConfiguration::ResourcePackPop(p) => self.pack(log, p.into(), false)?,
                ClientboundConfiguration::Disconnect(d) => {
                    return Err(format!("configuration refused: {}", d.reason.plain()));
                }
                ClientboundConfiguration::FinishConfiguration(_) => {
                    self.queue(&csb::FinishConfiguration)?;
                    self.later_packs()?;
                    self.flush().await?;
                    return Ok(());
                }
                _ => {}
            }
            self.flush().await?;
        }
    }

    /// Decodes the buffered play packets into actions; the rest is only counted. Entity
    /// packets only with `entities` (survival, reach and killaura bots).
    fn drain_play(
        &mut self,
        actions: &mut Vec<Action>,
        entities: bool,
        chat: bool,
    ) -> BotResult<()> {
        // Counted once per call: the shared counter costs more than decoding at these rates.
        let mut packets = 0u64;
        let drained = self.drain_frames(actions, entities, chat, &mut packets);
        self.metrics
            .packets_in
            .fetch_add(packets, Ordering::Relaxed);
        drained.map_err(|e| format!("play: {e}"))
    }

    fn drain_frames(
        &mut self,
        actions: &mut Vec<Action>,
        entities: bool,
        chat: bool,
        packets: &mut u64,
    ) -> Result<(), hybrid_protocol::Error> {
        use ids::play::clientbound as id;
        let read = if entities { &READ_ENTITIES } else { &READ };
        loop {
            if !chat {
                *packets += self.skip_unread(read);
            }
            let frame = match self.decoder.next_raw()? {
                None => break,
                Some(RawFrame::Packet(packet)) => packet,
                Some(RawFrame::Compressed { zlib, data_len, .. }) => {
                    self.inflater.packet(zlib, data_len)?
                }
            };
            *packets += 1;
            let mut r = Reader::new(frame);
            let packet_id = r.varint()?;
            if chat {
                self.view.packet(packet_id, frame);
            }
            let action = match packet_id {
                id::KEEP_ALIVE => Action::KeepAlive(r.i64()?),
                id::PING => Action::Ping(r.i32()?),
                id::PONG_RESPONSE => Action::Pong(r.i64()?),
                id::PLAYER_POSITION => Action::Teleport(PlayerPosition::decode(&mut r)?),
                id::CHUNK_BATCH_FINISHED => Action::BatchFinished,
                id::LEVEL_CHUNK_WITH_LIGHT => {
                    let (x, z) = (r.i32()?, r.i32()?);
                    Action::Chunk(x, z, read_ground(&mut r))
                }
                id::FORGET_LEVEL_CHUNK => {
                    // `ChunkPos` as one long: x in the low, z in the high 32 bits.
                    let packed = r.i64()?;
                    Action::Forget(packed as i32, (packed >> 32) as i32)
                }
                id::START_CONFIGURATION => Action::StartConfiguration,
                id::TRANSFER => {
                    let t = hybrid_protocol::packets::play::clientbound::Transfer::decode(&mut r)?;
                    Action::Transfer(t.host, t.port)
                }
                id::SET_HEALTH => Action::Health(r.f32()?),
                id::RESPAWN => Action::Respawned,
                id::ADD_ENTITY if entities => {
                    let e = AddEntity::decode(&mut r)?;
                    // Living: types with attributes; mobs are those except players.
                    let t = usize::try_from(e.entity_type)
                        .ok()
                        .and_then(|t| ENTITY_TYPES.get(t));
                    let living = t.is_some_and(|t| !t.attributes.is_empty());
                    let player = t.is_some_and(|t| t.name == "minecraft:player");
                    let p = e.position;
                    Action::Entity(
                        e.entity_id,
                        Seen {
                            pos: [p.x, p.y, p.z],
                            mob: living && !player,
                            player,
                            height: t.map_or(0.0, |t| f64::from(t.height)),
                        },
                    )
                }
                id::MOVE_ENTITY_POS if entities => {
                    let m = MoveEntityPos::decode(&mut r)?;
                    Action::EntityMoved(m.entity_id, delta_blocks(&m.delta))
                }
                id::MOVE_ENTITY_POS_ROT if entities => {
                    let m = MoveEntityPosRot::decode(&mut r)?;
                    Action::EntityMoved(m.entity_id, delta_blocks(&m.delta))
                }
                id::ENTITY_POSITION_SYNC if entities => {
                    let s = EntityPositionSync::decode(&mut r)?;
                    let p = match s.path {
                        PositionPath::Linear(p) | PositionPath::OneStep(p, ..) => p,
                        PositionPath::Stepped(steps, _) => match steps.last() {
                            Some((p, _)) => *p,
                            None => continue,
                        },
                    };
                    Action::EntityAt(s.entity_id, [p.x, p.y, p.z])
                }
                id::TELEPORT_ENTITY if entities => {
                    let t = TeleportEntity::decode(&mut r)?;
                    // Relative teleports are rare; the next sync corrects them.
                    if t.relatives & 0b111 != 0 {
                        continue;
                    }
                    let p = t.change.position;
                    Action::EntityAt(t.entity_id, [p.x, p.y, p.z])
                }
                id::SYSTEM_CHAT if chat => {
                    let m = SystemChat::decode(&mut r)?;
                    let kind = if m.overlay { "actionbar" } else { "system" };
                    Action::Chat(kind, m.content.to_json_string(), None)
                }
                id::PLAYER_CHAT if chat => {
                    let m = PlayerChat::decode(&mut r)?;
                    let text = m
                        .unsigned_content
                        .unwrap_or_else(|| Component::text(m.content));
                    let name = m.chat_type.name.to_json_string();
                    Action::Chat("player", text.to_json_string(), Some(name))
                }
                id::DISGUISED_CHAT if chat => {
                    let m = DisguisedChat::decode(&mut r)?;
                    let name = m.chat_type.name.to_json_string();
                    Action::Chat("player", m.message.to_json_string(), Some(name))
                }
                id::CUSTOM_PAYLOAD if chat => {
                    let p = CustomPayload::decode(&mut r)?;
                    Action::Payload(p.channel.to_string(), p.data.0)
                }
                id::RESOURCE_PACK_PUSH if chat => {
                    use hybrid_protocol::packets::play::clientbound::ResourcePackPush;
                    Action::Pack(ResourcePackPush::decode(&mut r)?.into())
                }
                id::RESOURCE_PACK_POP if chat => {
                    use hybrid_protocol::packets::play::clientbound::ResourcePackPop;
                    Action::Pack(ResourcePackPop::decode(&mut r)?.into())
                }
                id::OPEN_SCREEN if chat => {
                    let o = OpenScreen::decode(&mut r)?;
                    Action::Screen(o.container_id, o.title.to_json_string())
                }
                id::SET_ACTION_BAR_TEXT if chat => Action::Chat(
                    "actionbar",
                    SetActionBarText::decode(&mut r)?.text.to_json_string(),
                    None,
                ),
                id::SET_TITLE_TEXT if chat => Action::Chat(
                    "title",
                    SetTitleText::decode(&mut r)?.text.to_json_string(),
                    None,
                ),
                id::TAB_LIST if chat => {
                    let t = TabList::decode(&mut r)?;
                    let footer = t.footer.to_json_string();
                    Action::Chat("tablist", t.header.to_json_string(), Some(footer))
                }
                id::REMOVE_ENTITIES if entities => {
                    Action::EntitiesRemoved(RemoveEntities::decode(&mut r)?.ids.0)
                }
                id::DISCONNECT => {
                    match hybrid_protocol::packets::play::clientbound::Disconnect::decode(&mut r) {
                        Ok(d) => Action::Disconnect(d.reason.plain(), d.reason.to_json_string()),
                        Err(_) => Action::Disconnect("?".to_owned(), "?".to_owned()),
                    }
                }
                _ => continue,
            };
            actions.push(action);
        }
        Ok(())
    }
}

/// The play packets [`Conn::drain_frames`] reads without `entities` and `chat` (its match arms
/// without a condition); the others are skipped unread ([`Conn::skip_unread`]).
const READ_IDS: [i32; 12] = {
    use ids::play::clientbound as id;
    [
        id::KEEP_ALIVE,
        id::PING,
        id::PONG_RESPONSE,
        id::PLAYER_POSITION,
        id::CHUNK_BATCH_FINISHED,
        id::LEVEL_CHUNK_WITH_LIGHT,
        id::FORGET_LEVEL_CHUNK,
        id::START_CONFIGURATION,
        id::SET_HEALTH,
        id::RESPAWN,
        id::DISCONNECT,
        id::TRANSFER,
    ]
};
const READ: IdSet = IdSet::of(&READ_IDS);
/// [`READ_IDS`] and the entity packets read with `entities`.
const READ_ENTITIES: IdSet = {
    use ids::play::clientbound as id;
    let mut all = [0; 18];
    let mut i = 0;
    while i < READ_IDS.len() {
        all[i] = READ_IDS[i];
        i += 1;
    }
    let entity = [
        id::ADD_ENTITY,
        id::MOVE_ENTITY_POS,
        id::MOVE_ENTITY_POS_ROT,
        id::ENTITY_POSITION_SYNC,
        id::TELEPORT_ENTITY,
        id::REMOVE_ENTITIES,
    ];
    let mut j = 0;
    while j < entity.len() {
        all[i + j] = entity[j];
        j += 1;
    }
    IdSet::of(&all)
};

/// SplitMix64: deterministic per bot, so runs are comparable.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, min: f64, max: f64) -> f64 {
        min + self.next_f64() * (max - min)
    }
}
