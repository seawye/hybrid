//! The movement patterns of real players: zigzag, circling, back and forth, elytra glides,
//! hops (server teleports) and looking around ([`Movement`]'s pattern modes).

use std::f64::consts::TAU;
use std::time::{Duration, Instant};

use super::{NEAR, Rng, climb};
use crate::{ChunkMap, Metrics, Movement};

/// Zigzag: the angle left and right of the heading, in degrees.
const ZIGZAG_ANGLE: f64 = 45.0;
/// Circle: how far ahead on the circle the bot heads, in radians.
const CIRCLE_LEAD: f64 = 0.3;
/// Glide: the mean speed (elytra with rockets), how much a dive changes it (a share of the
/// mean) and the length of one dive and climb, in seconds.
const GLIDE_SPEED: f64 = 33.5;
const GLIDE_DIVE: f64 = 0.6;
const GLIDE_PERIOD: f64 = 20.0;
/// Glide and look: the fastest turn in degrees per second, and the most its rate changes per
/// tick.
const GLIDE_TURN: f64 = 30.0;
const LOOK_TURN: f64 = 120.0;
const TURN_JITTER: f64 = 2.0;
/// Look: the pitch swings by this many degrees up and down.
const LOOK_PITCH: f64 = 40.0;

/// The state of a pattern mode, from the tick it started.
pub(super) struct Pattern {
    since: Instant,
    /// The heading when the mode started: the axis of the zigzag and of back and forth.
    base_yaw: f64,
    /// Back and forth: 1 out, -1 back.
    dir: f64,
    /// Glide and look: the turn rate in degrees per second.
    turn_rate: f64,
    /// Glide: where in its dive this bot starts (bots dive at different times).
    dive_phase: f64,
    pitch: f64,
    /// Hop: the next jump.
    next_hop: Option<tokio::time::Instant>,
    /// Hop: the last jump, until every chunk of the view at the new position arrived.
    hop_at: Option<Instant>,
    /// Hop: which of the first chunk, the chunks near the bot and the whole view arrived.
    hop_done: [bool; 3],
    /// To: the bot is at its point; the time until then and its whole view went to `to_ms`.
    arrived: bool,
    reported: bool,
    /// Hop: the `/tp` command to send with this tick.
    command: Option<String>,
    /// Hop: the server's teleport answering the bot's `/tp` has not come yet.
    awaiting_teleport: bool,
    /// Worlds: the bot's last change of world took it into the Nether.
    in_nether: bool,
}

impl Pattern {
    pub(super) fn new(yaw: f64, movement: Movement, rng: &mut Rng) -> Self {
        let mut p = Pattern {
            since: Instant::now(),
            base_yaw: yaw,
            dir: 1.0,
            turn_rate: 0.0,
            dive_phase: 0.0,
            pitch: 0.0,
            next_hop: None,
            hop_at: None,
            hop_done: [false; 3],
            arrived: false,
            reported: false,
            command: None,
            awaiting_teleport: false,
            in_nether: false,
        };
        p.restart(yaw, movement, rng);
        p
    }

    /// A new mode starts with heading `yaw`.
    pub(super) fn restart(&mut self, yaw: f64, movement: Movement, rng: &mut Rng) {
        self.since = Instant::now();
        self.base_yaw = yaw;
        self.dir = 1.0;
        self.turn_rate = 0.0;
        self.dive_phase = rng.next_f64() * TAU;
        self.pitch = 0.0;
        self.hop_at = None;
        self.arrived = false;
        self.reported = false;
        self.command = None;
        self.awaiting_teleport = false;
        // The first hop of each bot at a random time within the interval: hops spread.
        self.next_hop = match movement {
            Movement::Hop { every, .. } | Movement::Worlds { every } => {
                Some(tokio::time::Instant::now() + Duration::from_secs_f64(every * rng.next_f64()))
            }
            _ => None,
        };
    }

    /// The command a hop sends with this tick (the bot must be op).
    pub(super) fn take_command(&mut self) -> Option<String> {
        self.command.take()
    }

    /// The bot sends a `/tp` of its own (`say`): timed like a hop.
    pub(super) fn arm_teleport(&mut self) {
        self.awaiting_teleport = true;
        self.hop_at = Some(Instant::now());
        self.hop_done = [false; 3];
    }

    /// To: once the bot is at its point and every chunk within the view distance `view` of
    /// `center` (a circle) arrived, the time since the start of the mode in milliseconds.
    pub(super) fn arrival_complete(
        &mut self,
        loaded: &ChunkMap<Instant>,
        center: (i32, i32),
        view: i32,
    ) -> Option<f64> {
        if !self.arrived || self.reported {
            return None;
        }
        let whole = (-view..=view).all(|dz| {
            (-view..=view).all(|dx| {
                dx * dx + dz * dz > view * view
                    || loaded.contains_key(&(center.0 + dx, center.1 + dz))
            })
        });
        self.reported = whole;
        whole.then(|| self.since.elapsed().as_secs_f64() * 1e3)
    }

    /// A server teleport arrived: whether it answers a hop's `/tp` (no setback).
    pub(super) fn teleported(&mut self) -> bool {
        std::mem::take(&mut self.awaiting_teleport)
    }

    /// The pitch to send.
    pub(super) fn pitch(&self) -> f32 {
        self.pitch as f32
    }

    /// One tick of a pattern mode: turns `yaw`, hops, and returns the speed of this tick's move
    /// in blocks per tick; `None` for the other modes.
    pub(super) fn step(
        &mut self,
        movement: Movement,
        rng: &mut Rng,
        home: (f64, f64),
        yaw: &mut f64,
        (x, y, z): (&mut f64, &mut f64, &mut f64),
    ) -> Option<f64> {
        let seconds = self.since.elapsed().as_secs_f64();
        Some(match movement {
            Movement::Zigzag { speed, period } => {
                let left = ((seconds / period) as u64).is_multiple_of(2);
                *yaw = self.base_yaw + if left { ZIGZAG_ANGLE } else { -ZIGZAG_ANGLE };
                climb(y, speed / 20.0)
            }
            Movement::Circle { speed, radius } => {
                let around = (*z - home.1).atan2(*x - home.0) + CIRCLE_LEAD;
                let (tx, tz) = (
                    home.0 + radius * around.cos(),
                    home.1 + radius * around.sin(),
                );
                *yaw = (-(tx - *x)).atan2(tz - *z).to_degrees();
                climb(y, speed / 20.0)
            }
            Movement::BackForth { speed, length } => {
                let rad = self.base_yaw.to_radians();
                let along = (*x - home.0) * -rad.sin() + (*z - home.1) * rad.cos();
                if along >= length && self.dir > 0.0 || along <= 0.0 && self.dir < 0.0 {
                    self.dir = -self.dir;
                }
                *yaw = if self.dir > 0.0 {
                    self.base_yaw
                } else {
                    self.base_yaw + 180.0
                };
                climb(y, speed / 20.0)
            }
            Movement::Glide => {
                self.turn(rng, GLIDE_TURN, yaw);
                let dive = (TAU * seconds / GLIDE_PERIOD + self.dive_phase).sin();
                self.pitch = dive * 30.0;
                climb(y, GLIDE_SPEED * (1.0 + GLIDE_DIVE * dive) / 20.0)
            }
            Movement::Look => {
                self.turn(rng, LOOK_TURN, yaw);
                self.pitch = LOOK_PITCH * (TAU * seconds / 7.0 + self.dive_phase).sin();
                0.0
            }
            Movement::Hop { distance, every } => {
                if let Some(at) = self.next_hop
                    && tokio::time::Instant::now() >= at
                {
                    self.next_hop = Some(at + Duration::from_secs_f64(every));
                    let a = rng.next_f64() * TAU;
                    // A server teleport, as for `/tp`, a pearl or a portal: the server moves
                    // the player, the bot follows its position packet.
                    self.command = Some(format!(
                        "/tp @s ~{:.0} ~ ~{:.0}",
                        distance * a.cos(),
                        distance * a.sin()
                    ));
                    self.awaiting_teleport = true;
                    self.hop_at = Some(Instant::now());
                    self.hop_done = [false; 3];
                }
                climb(y, 0.0)
            }
            Movement::Worlds { every } => {
                if let Some(at) = self.next_hop
                    && tokio::time::Instant::now() >= at
                {
                    self.next_hop = Some(at + Duration::from_secs_f64(every));
                    self.in_nether = !self.in_nether;
                    let dimension = if self.in_nether {
                        "the_nether"
                    } else {
                        "overworld"
                    };
                    self.command =
                        Some(format!("/execute in minecraft:{dimension} run tp @s ~ ~ ~"));
                    self.awaiting_teleport = true;
                    self.hop_at = Some(Instant::now());
                    self.hop_done = [false; 3];
                }
                climb(y, 0.0)
            }
            Movement::To { speed, dx, dz } => {
                let (gx, gz) = (home.0 + dx, home.1 + dz);
                let left = (gx - *x).hypot(gz - *z);
                if left < 1e-6 {
                    self.arrived = true;
                    climb(y, 0.0)
                } else {
                    *yaw = (-(gx - *x)).atan2(gz - *z).to_degrees();
                    climb(y, (speed / 20.0).min(left))
                }
            }
            _ => return None,
        })
    }

    /// Drifts the turn rate (at most `max` degrees per second) and turns `yaw` by it.
    fn turn(&mut self, rng: &mut Rng, max: f64, yaw: &mut f64) {
        self.turn_rate = (self.turn_rate + rng.range(-TURN_JITTER, TURN_JITTER) * max / GLIDE_TURN)
            .clamp(-max, max);
        *yaw += self.turn_rate / 20.0;
    }

    /// After a hop, once the server moved the bot: the times since the hop until the first
    /// chunk within the view distance `view` of `center` arrived (`hop_first_ms`), every chunk
    /// within [`NEAR`] (`hop_ms`) and every chunk within the view distance, a circle
    /// (`hop_view_ms`).
    pub(super) fn hop_arrived(
        &mut self,
        loaded: &ChunkMap<Instant>,
        center: (i32, i32),
        view: i32,
        metrics: &Metrics,
    ) {
        let Some(at) = self.hop_at else {
            return;
        };
        if self.awaiting_teleport {
            return;
        }
        let in_view = |dx: i32, dz: i32| dx * dx + dz * dz <= view * view;
        let has = |dx: i32, dz: i32| loaded.contains_key(&(center.0 + dx, center.1 + dz));
        let range = || (-view..=view).flat_map(|dz| (-view..=view).map(move |dx| (dx, dz)));
        let now = [
            self.hop_done[0] || range().any(|(dx, dz)| in_view(dx, dz) && has(dx, dz)),
            self.hop_done[1] || (-NEAR..=NEAR).all(|dz| (-NEAR..=NEAR).all(|dx| has(dx, dz))),
            self.hop_done[2] || range().all(|(dx, dz)| !in_view(dx, dz) || has(dx, dz)),
        ];
        let ms = at.elapsed().as_secs_f64() * 1e3;
        for (i, samples) in [&metrics.hop_first_ms, &metrics.hop_ms, &metrics.hop_view_ms]
            .into_iter()
            .enumerate()
        {
            if now[i] && !self.hop_done[i] {
                self.hop_done[i] = true;
                if let Ok(mut v) = samples.lock() {
                    v.push(ms);
                }
            }
        }
        if self.hop_done.iter().all(|d| *d) {
            self.hop_at = None;
        }
    }
}
