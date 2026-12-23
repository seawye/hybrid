//! Load bot: many headless offline-mode clients in one process, one tokio task per bot.
//!
//! ```text
//! loadbot --host <host> --port <port> [--address <host>] [--join-rate <per s>] [--join-concurrency <n>]
//!         [--source-ips <n>] [--radius <blocks>] [--chat-interval <s>] [--chat-mix] [--view-distance <chunks>]
//!         [--prefix <name>] [--seed <n>] [--movement <spec>] [--check] [--first-join <s>]
//! ```
//!
//! Movement (`--movement`, see [`Movement::parse`]): `random` walks at walking speed within
//! the radius around the point where the mode started; `straight:<speed>[:<turn s>]` flies
//! straight in a random direction per bot at `<speed>` blocks per second (a number or a
//! preset: `walk`, `sprint`, `elytra`, `boat`), turning to a new random direction every
//! `<turn s>` seconds if given (a change from one straight mode to another keeps the direction); `spread:<radius>` flies at boat speed to a random point within
//! the radius around the point where the mode started and hovers there; `still` stands where
//! the server put the bot (e.g. after a `/tp`) and sends its position every 20 ticks like an idle
//! client; `survival` plays like a survival player near
//! the point where the mode started: it walks on the ground within the radius, every few
//! seconds places the block in its first hotbar slot next to it and breaks it again (give it
//! blocks, e.g. `/give @a dirt 64`), chases and attacks mobs near it and respawns after
//! death. Movement patterns of real players (flight at `<speed>`, a number or a preset):
//! `zigzag:<speed>:<s>` flies 45° left and right of a random heading in turns, switching every
//! `<s>` seconds; `circle:<speed>:<radius>` circles the point where the mode started;
//! `backforth:<speed>:<blocks>` flies out along a random heading and back over the same chunks
//! (they come from disk the second time); `glide` flies like an elytra: the heading drifts and
//! dives speed it up (13 to 54 blocks per second, 20 s a dive); `hop:<blocks>:<s>` sends
//! `/tp @s ~<dx> ~ ~<dz>` (`<blocks>` in a random direction) every `<s>` seconds, like a
//! teleport, an ender pearl or a nether portal, and hovers in between (the bots must be op);
//! `worlds:<s>` changes the world every `<s>` seconds, between the overworld and the Nether in
//! turns (`/execute in <dimension> run tp @s ~ ~ ~`, the load of portal travel; op too);
//! `to:<speed>:<dx>:<dz>` flies to the point `<dx>`, `<dz>` blocks from where the mode started
//! and hovers there (`to_ms`: from the start until it is there with its whole view);
//! `look` stands and turns its head all the time; `mix` gives each bot one of four: a random
//! walk, creative flight (21.6 blocks per second), a glide or a zigzag at boat speed (by its
//! index). Flight cruises at y = 300, above all overworld
//! terrain, with `on_ground` false: the server needs `allow-flight=true`. `--check` only
//! validates the arguments. `--first-join <s>` starts no load: one player tries to join a server
//! that is just starting until it is in the world, for at most `<s>` seconds (see
//! [`bot::first_join`]).
//!
//! Cheat modes (`cheat:<kind>`, for testing anti-cheat plugins) start where the bot stands:
//! `cheat:fly` rises 0.4 blocks per tick for 10 blocks and hovers there with `on_ground` false
//! (for a server with `allow-flight=false`); `cheat:speed` runs on the ground at three times
//! sprint speed back and forth along a line of 20 blocks; `cheat:reach` stands and every 10
//! ticks turns to and hits the nearest mob or player 3.6 to 5.8 blocks away; `cheat:killaura`
//! stands and hits every mob and player within 4.5 blocks every tick without turning;
//! `cheat:nofall` sends `/tp @s ~ ~25 ~` every 8 seconds (the bot must be op) and falls back
//! with Vanilla gravity while claiming `on_ground`; `cheat:timer` walks at walking speed per
//! movement packet but sends them every 33 ms instead of 50 ms.
//!
//! A transfer packet makes a bot join the address it names with a transfer handshake, like a
//! client; stderr notes the transfer and the time until the bot is back in the world.
//!
//! Control on stdin, one command per line: `target <n>` raises the number of bots to `n`
//! (bots join at the join rate), `movement <spec>` switches the movement of all bots,
//! `rate <joins per s> [<concurrent logins>]` changes the join rate (the concurrency can only
//! grow), `say <text>` makes every joined bot send `<text>` once (a chat message, or a command
//! when it starts with `/`; `@<name> <text>` only for that bot; `!dig <x> <y> <z>` starts
//! breaking that block, `!use <x> <y> <z> [face]` right-clicks it with the held item,
//! `!slot <0-8>` selects a hotbar slot), `quit` ends the process. With `--log-chat` every
//! received chat message, action bar, title, tab list header/footer and kick goes to stdout as
//! one JSON line `{"bot", "kind", "json"}` (the component as JSON; player chat also `name`), and
//! `say !view` prints what each bot sees of the per-player views (kind `view`, see [`views`];
//! `say !names` the names in other entities' data and the open container; `say !tablist` the
//! player list in the client's order; `say !voice svc`,
//! `!voice plasmo` and `!voice report` connect and read the bot's voice listeners, kind `voice`,
//! see [`voice`]; `say !axiom` makes the bot a client with the Axiom mod, `!fly` and `!unfly`
//! start and stop flying, `!noclip <dx> <dy> <dz> [blocks per tick]` moves it through blocks, kind
//! `axiom`, see [`axiom`]); the server's resource packs are answered like a client's and printed
//! with kind `pack` (`bot::pack`: the pack's URL may name the answers).
//! Every second one JSON line with the
//! metrics of that second goes to stdout (see [`Metrics::report`]). Driven by
//! `cargo xtask loadtest`.
#![forbid(unsafe_code)]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    reason = "a load-test client: positions and statistics need no exact conversions"
)]

mod axiom;
mod bot;
mod control;
mod near;
mod views;
mod voice;

use std::collections::HashMap;
use std::io::BufRead;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::{Semaphore, watch};

/// A map keyed by chunk position, with a cheap hash: SipHash was a noticeable share of the
/// bots' CPU time at thousands of bots, and the keys come from the benchmarked server, not from
/// an attacker.
pub type ChunkMap<V> = HashMap<(i32, i32), V, std::hash::BuildHasherDefault<ChunkHasher>>;

/// The hasher of [`ChunkMap`]: multiply and rotate per word, like the compiler's own maps.
#[derive(Debug, Default, Clone, Copy)]
pub struct ChunkHasher(u64);

impl ChunkHasher {
    const K: u64 = 0xf135_7aea_2e62_a9c5;

    fn add(&mut self, word: u64) {
        self.0 = self.0.wrapping_add(word).wrapping_mul(Self::K);
    }
}

impl std::hash::Hasher for ChunkHasher {
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.add(u64::from(*b));
        }
    }

    fn write_i32(&mut self, i: i32) {
        self.add(u64::from(i as u32));
    }

    fn finish(&self) -> u64 {
        self.0.rotate_left(26)
    }
}

/// Bot settings shared by all bots.
#[derive(Debug, Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
    /// The server address the bots name in their handshake (a relay routes by it); empty =
    /// `host`.
    pub address: String,
    /// Bot joins started per second.
    pub join_rate: f64,
    /// Bots logging in at the same time (servers limit pending connections per address).
    pub join_concurrency: usize,
    /// Local addresses the bots spread over against a loopback host (0 = the system's
    /// choice): players come from many addresses, the server limits pending logins per address.
    pub source_ips: u32,
    /// Bots walk within this many blocks around their spawn point.
    pub radius: f64,
    /// Seconds between chat messages of one bot; 0 turns chat off.
    pub chat_interval: f64,
    /// Every chat turn sends a chat message, `/list` or a plugin message on `bench:ping`
    /// (`--chat-mix`), in random turns.
    pub chat_mix: bool,
    /// View distance the bots send in their client information.
    pub view_distance: i8,
    pub prefix: String,
    pub seed: u64,
    /// Movement of the bots until a `movement` command changes it.
    pub movement: Movement,
    /// Print received chat, titles, tab list and kicks (`--log-chat`).
    pub log_chat: bool,
}

/// How the bots move once they are in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Movement {
    /// Random walk at walking speed within the radius around the point where it started.
    Random,
    /// Straight flight at `speed` blocks per second in a random direction per bot; a new
    /// random direction every `turn` seconds (0 = never).
    Straight { speed: f64, turn: f64 },
    /// Flight to a random point within `radius` blocks, then hovering there.
    Spread { radius: f64 },
    /// No movement; like an idle client it sends its position every 20 ticks.
    Still,
    /// Flight at `speed`, 45° left and right of a random heading in turns of `period` seconds.
    Zigzag { speed: f64, period: f64 },
    /// Flight at `speed` around the point where the mode started, `radius` blocks away.
    Circle { speed: f64, radius: f64 },
    /// Flight at `speed` out along a random heading for `length` blocks and back, in turns.
    BackForth { speed: f64, length: f64 },
    /// Elytra flight: a drifting heading, dives that speed it up.
    Glide,
    /// A `/tp` of `distance` blocks in a random direction every `every` seconds; hovering in
    /// between.
    Hop { distance: f64, every: f64 },
    /// A change of world every `every` seconds, between the overworld and the Nether in turns,
    /// at the same coordinates; hovering in between.
    Worlds { every: f64 },
    /// Flight at `speed` to the point `dx`, `dz` blocks from where the mode started, then
    /// hovering there.
    To { speed: f64, dx: f64, dz: f64 },
    /// Standing and looking around.
    Look,
    /// Per bot one of a random walk, creative flight, a glide and a zigzag at boat speed
    /// ([`Movement::for_bot`]).
    Mix,
    /// Walking on the ground within the radius, building, breaking and fighting mobs.
    Survival,
    /// A typical cheat, for testing anti-cheat plugins.
    Cheat(Cheat),
}

/// The cheats of `cheat:<kind>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cheat {
    /// Rising 10 blocks and hovering, never on the ground.
    Fly,
    /// Three times sprint speed on the ground.
    Speed,
    /// Hits at 3.6 to 5.8 blocks.
    Reach,
    /// Hits everything within 4.5 blocks every tick.
    Killaura,
    /// Falls 25 blocks claiming to be on the ground.
    Nofall,
    /// Movement packets 1.5 times as often.
    Timer,
}

impl Cheat {
    const NAMES: [(&str, Cheat); 6] = [
        ("fly", Cheat::Fly),
        ("speed", Cheat::Speed),
        ("reach", Cheat::Reach),
        ("killaura", Cheat::Killaura),
        ("nofall", Cheat::Nofall),
        ("timer", Cheat::Timer),
    ];
}

impl Movement {
    /// Speed presets in blocks per second: walking, sprinting, elytra with rockets and a boat
    /// on blue ice.
    const PRESETS: [(&str, f64); 4] = [
        ("walk", 4.317),
        ("sprint", 5.612),
        ("elytra", 33.5),
        ("boat", 72.7),
    ];
    /// Highest speed: 100 blocks per tick. Above 150 blocks per second (7.5 per tick plus the
    /// climb) a move exceeds Vanilla's "moved too quickly" limit of 10 blocks per movement
    /// packet: the server needs the game rule `player_movement_check` off (like a speed mod's player).
    const MAX_SPEED: f64 = 2000.0;
    /// Longest hop: far below the protocol's coordinate limits.
    const MAX_HOP: f64 = 100_000.0;

    /// Creative flight speed (sprinting): `mix`'s flyers.
    const CREATIVE_FLIGHT: f64 = 21.6;
    /// `mix`'s zigzag: boat speed, turns every 10 s.
    const MIX_ZIGZAG: Movement = Movement::Zigzag {
        speed: 72.7,
        period: 10.0,
    };

    /// The movement of bot `index`: [`Movement::Mix`] gives each bot one of its four, the
    /// others are the same for every bot.
    #[must_use]
    pub fn for_bot(self, index: u64) -> Movement {
        match (self, index % 4) {
            (Movement::Mix, 0) => Movement::Random,
            (Movement::Mix, 1) => Movement::Straight {
                speed: Self::CREATIVE_FLIGHT,
                turn: 0.0,
            },
            (Movement::Mix, 2) => Movement::Glide,
            (Movement::Mix, _) => Self::MIX_ZIGZAG,
            (other, _) => other,
        }
    }

    /// Whether the bots fly at cruise altitude and wait where their chunks end.
    pub fn flies(self) -> bool {
        matches!(
            self,
            Movement::Straight { .. }
                | Movement::Spread { .. }
                | Movement::Zigzag { .. }
                | Movement::Circle { .. }
                | Movement::BackForth { .. }
                | Movement::Glide
                | Movement::To { .. }
        )
    }

    /// A speed: a preset name or blocks per second up to [`Self::MAX_SPEED`].
    fn speed(text: &str) -> Option<f64> {
        Self::PRESETS
            .iter()
            .find(|(name, _)| *name == text)
            .map(|(_, v)| *v)
            .or_else(|| text.parse().ok())
            .filter(|v: &f64| *v > 0.0 && *v <= Self::MAX_SPEED)
    }

    /// `random`, `still`, `survival`, `spread:<radius>`, `straight:<speed or preset>[:<turn s>]`,
    /// `zigzag:<speed>:<s>`, `circle:<speed>:<radius>`, `backforth:<speed>:<blocks>`, `glide`,
    /// `hop:<blocks>:<s>`, `to:<speed>:<dx>:<dz>`, `look`, `mix` or
    /// `cheat:<fly|speed|reach|killaura|nofall|timer>`.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let bad = || {
            format!(
                "movement {spec:?}: expected random, still, survival, spread:<radius>, \
                 straight:<blocks per s|walk|sprint|elytra|boat>[:<turn s>] with a speed up to {}, \
                 zigzag:<speed>:<s>, circle:<speed>:<radius>, backforth:<speed>:<blocks>, glide, \
                 hop:<blocks>:<s>, to:<speed>:<dx>:<dz>, look, mix or \
                 cheat:<fly|speed|reach|killaura|nofall|timer>",
                Self::MAX_SPEED
            )
        };
        let positive = |text: &str| {
            text.parse()
                .ok()
                .filter(|v: &f64| *v > 0.0 && v.is_finite())
                .ok_or_else(bad)
        };
        let parts: Vec<&str> = spec.split(':').collect();
        match parts.as_slice() {
            ["random"] => Ok(Self::Random),
            ["still"] => Ok(Self::Still),
            ["glide"] => Ok(Self::Glide),
            ["look"] => Ok(Self::Look),
            ["mix"] => Ok(Self::Mix),
            ["zigzag", speed, period] => Ok(Self::Zigzag {
                speed: Self::speed(speed).ok_or_else(bad)?,
                period: positive(period)?,
            }),
            ["circle", speed, radius] => Ok(Self::Circle {
                speed: Self::speed(speed).ok_or_else(bad)?,
                radius: positive(radius)?,
            }),
            ["backforth", speed, length] => Ok(Self::BackForth {
                speed: Self::speed(speed).ok_or_else(bad)?,
                length: positive(length)?,
            }),
            ["worlds", every] => Ok(Self::Worlds {
                every: positive(every)?,
            }),
            ["hop", distance, every] => Ok(Self::Hop {
                distance: positive(distance)?.min(Self::MAX_HOP),
                every: positive(every)?,
            }),
            ["to", speed, dx, dz] => {
                let offset = |text: &str| {
                    text.parse()
                        .ok()
                        .filter(|v: &f64| v.is_finite() && v.abs() <= Self::MAX_HOP)
                        .ok_or_else(bad)
                };
                Ok(Self::To {
                    speed: Self::speed(speed).ok_or_else(bad)?,
                    dx: offset(dx)?,
                    dz: offset(dz)?,
                })
            }
            ["survival"] => Ok(Self::Survival),
            ["cheat", kind] => Cheat::NAMES
                .iter()
                .find(|(name, _)| name == kind)
                .map(|(_, c)| Self::Cheat(*c))
                .ok_or_else(bad),
            ["spread", radius] => radius
                .parse()
                .ok()
                .filter(|r: &f64| *r > 0.0 && r.is_finite())
                .map(|radius| Self::Spread { radius })
                .ok_or_else(bad),
            ["straight", speed, turn @ ..] if turn.len() <= 1 => {
                let speed = Self::speed(speed).ok_or_else(bad)?;
                let turn = match turn.first() {
                    Some(t) => t.parse().ok().filter(|t: &f64| *t >= 0.0).ok_or_else(bad)?,
                    None => 0.0,
                };
                Ok(Self::Straight { speed, turn })
            }
            _ => Err(bad()),
        }
    }
}

/// A chunk forgotten this soon after it arrived counts as short-lived.
pub const SHORT_LIVED: Duration = Duration::from_secs(1);
/// The chunks around a bot (a square, in each direction) a far chunk must not overtake.
pub const ORDER_NEAR: i32 = 3;
/// How many chunks farther than the nearest missing one an arriving chunk must be to count as
/// out of order.
pub const ORDER_SLACK: f64 = 2.0;

/// Counters shared by all bots; the reporter turns them into one JSON line per second.
#[derive(Debug, Default)]
pub struct Metrics {
    pub online: AtomicU64,
    pub joined: AtomicU64,
    pub failed: AtomicU64,
    pub disconnected: AtomicU64,
    /// Chunks received (`level_chunk_with_light`) and released (`forget_level_chunk`).
    pub chunks: AtomicU64,
    pub chunks_forgotten: AtomicU64,
    /// Server teleports after the join (rubber-banding of rejected moves).
    pub teleports: AtomicU64,
    /// All modes: server teleports after the first one (with those after a respawn), except
    /// the one answering a nofall bot's own `/tp`; and disconnects by the server in play.
    pub setbacks: AtomicU64,
    pub kicks: AtomicU64,
    /// Survival bots: attacks on mobs (and reach and killaura bots: their hits), blocks placed
    /// and broken, deaths.
    pub attacks: AtomicU64,
    pub placed: AtomicU64,
    pub broken: AtomicU64,
    pub deaths: AtomicU64,
    /// Chunks around the bots checked every probe interval, and how many of them were
    /// missing (holes near the players).
    pub near_checked: AtomicU64,
    pub near_missing: AtomicU64,
    /// The same for every chunk within the view distance (a circle): a probe interval in
    /// which `view_missing` did not grow means every bot had its whole view.
    pub view_checked: AtomicU64,
    pub view_missing: AtomicU64,
    pub bytes_in: AtomicU64,
    pub bytes_out: AtomicU64,
    pub packets_in: AtomicU64,
    pub packets_out: AtomicU64,
    /// Join latencies (connect to first chunk) in milliseconds since the last report.
    pub join_ms: Mutex<Vec<f64>>,
    /// Times from connect until every chunk within the view distance arrived, in
    /// milliseconds since the last report.
    pub full_view_ms: Mutex<Vec<f64>>,
    /// Times from a chunk entering a bot's view (its position moved into the view distance)
    /// until it arrived, in milliseconds since the last report; after the bot had its full
    /// view once. Only chunks that arrived: a wait that ended unsent would only measure how
    /// long the chunk stayed in view.
    pub chunk_ms: Mutex<Vec<f64>>,
    /// The same for the chunks within 6 of a bot (a square): from entering it until arrived,
    /// 0 for a chunk that was there already.
    pub near_chunk_ms: Mutex<Vec<f64>>,
    /// Chunks that entered a bot's view after its full view (the chunks `chunk_ms` waits
    /// for), and those of them that left the view again before they arrived.
    pub view_entered: AtomicU64,
    pub view_missed: AtomicU64,
    /// Straight and spread flight: the horizontal distance flown (cm), the ticks with a move,
    /// and those of them the bot waited because the next position's chunk had not arrived.
    pub flown_cm: AtomicU64,
    pub flight_ticks: AtomicU64,
    pub stalled_ticks: AtomicU64,
    /// Chunks that arrived while the bot had them already (no forget in between): sent twice.
    pub chunks_duplicate: AtomicU64,
    /// Chunks forgotten less than [`SHORT_LIVED`] after they arrived: sent too late to be of
    /// use, the view had moved on.
    pub chunks_short_lived: AtomicU64,
    /// Chunks that arrived while a chunk within [`ORDER_NEAR`] of the bot was missing and at
    /// least [`ORDER_SLACK`] chunks nearer than them: a far chunk before a near one it needed.
    pub chunks_out_of_order: AtomicU64,
    /// Times from a hop (`hop`, or a `/tp` sent with `say`) until every chunk within 2 of the
    /// bot arrived, in milliseconds since the last report.
    pub hop_ms: Mutex<Vec<f64>>,
    /// The same until the first chunk within the view distance of the new position arrived,
    /// and until every chunk within it (a circle) arrived.
    pub hop_first_ms: Mutex<Vec<f64>>,
    pub hop_view_ms: Mutex<Vec<f64>>,
    /// `to`: times from the start of the mode until the bot was at its point with every chunk
    /// within the view distance, in milliseconds since the last report.
    pub to_ms: Mutex<Vec<f64>>,
    /// Round trips of `ping_request` in milliseconds since the last report.
    pub rtt_ms: Mutex<Vec<f64>>,
    /// Failure and disconnect reasons since the last report.
    pub errors: Mutex<HashMap<String, u64>>,
}

impl Metrics {
    /// Records a failed join or a disconnect.
    pub fn error(&self, reason: String) {
        let mut reason = reason;
        reason.truncate(120);
        if let Ok(mut errors) = self.errors.lock() {
            *errors.entry(reason).or_insert(0) += 1;
        }
    }

    /// One report: cumulative counters, the samples since the last report and the CPU time
    /// of this process (clock ticks), so a saturated bot host can be detected.
    fn report(&self, start: Instant, target: u64) -> serde_json::Value {
        let take = |v: &Mutex<Vec<f64>>| {
            v.lock()
                .map(|mut v| std::mem::take(&mut *v))
                .unwrap_or_default()
        };
        let errors = self
            .errors
            .lock()
            .map(|mut e| std::mem::take(&mut *e))
            .unwrap_or_default();
        let load = |c: &AtomicU64| c.load(Ordering::Relaxed);
        let mut report = serde_json::json!({
            "t": start.elapsed().as_secs_f64(),
            "target": target,
            "online": load(&self.online),
            "joined": load(&self.joined),
            "failed": load(&self.failed),
            "disconnected": load(&self.disconnected),
            "chunks": load(&self.chunks),
            "chunks_forgotten": load(&self.chunks_forgotten),
            "teleports": load(&self.teleports),
            "setbacks": load(&self.setbacks),
            "kicks": load(&self.kicks),
            "attacks": load(&self.attacks),
            "placed": load(&self.placed),
            "broken": load(&self.broken),
            "deaths": load(&self.deaths),
            "near_checked": load(&self.near_checked),
            "near_missing": load(&self.near_missing),
            "view_checked": load(&self.view_checked),
            "view_missing": load(&self.view_missing),
            "view_entered": load(&self.view_entered),
            "view_missed": load(&self.view_missed),
            "flown_cm": load(&self.flown_cm),
            "flight_ticks": load(&self.flight_ticks),
            "stalled_ticks": load(&self.stalled_ticks),
            "chunks_duplicate": load(&self.chunks_duplicate),
            "chunks_short_lived": load(&self.chunks_short_lived),
            "chunks_out_of_order": load(&self.chunks_out_of_order),
            "bytes_in": load(&self.bytes_in),
            "bytes_out": load(&self.bytes_out),
            "packets_in": load(&self.packets_in),
            "packets_out": load(&self.packets_out),
            "cpu_ticks": process_cpu_ticks(),
            "cpus": std::thread::available_parallelism().map_or(0, std::num::NonZero::get),
            "join_ms": take(&self.join_ms),
            "full_view_ms": take(&self.full_view_ms),
            "chunk_ms": take(&self.chunk_ms),
            "near_chunk_ms": take(&self.near_chunk_ms),
            "hop_ms": take(&self.hop_ms),
            "rtt_ms": take(&self.rtt_ms),
            "errors": errors,
        });
        // Apart from the rest: one more key would exceed `json!`'s recursion limit.
        report["hop_first_ms"] = take(&self.hop_first_ms).into();
        report["hop_view_ms"] = take(&self.hop_view_ms).into();
        report["to_ms"] = take(&self.to_ms).into();
        report
    }
}

/// User plus system time of this process in clock ticks, from `/proc/self/stat`.
fn process_cpu_ticks() -> u64 {
    let Ok(stat) = std::fs::read_to_string("/proc/self/stat") else {
        return 0;
    };
    // Fields after the command name (which may contain spaces): state is field 3, utime 14.
    let rest = stat.rsplit_once(") ").map_or("", |(_, r)| r);
    let fields: Vec<&str> = rest.split_whitespace().collect();
    let field = |i: usize| {
        fields
            .get(i)
            .and_then(|f| f.parse::<u64>().ok())
            .unwrap_or(0)
    };
    field(11) + field(12)
}

/// What the command line asks for.
enum Mode {
    /// Load bots, controlled on stdin.
    Bots,
    /// `--check`: only read the arguments.
    Check,
    /// `--first-join`: join a starting server once, for at most this long.
    FirstJoin(Duration),
}

fn parse_args() -> Result<(Config, Mode), String> {
    let mut config = Config {
        host: "127.0.0.1".into(),
        port: 25565,
        address: String::new(),
        join_rate: 20.0,
        join_concurrency: 32,
        source_ips: 64,
        radius: 48.0,
        chat_interval: 0.0,
        chat_mix: false,
        view_distance: 10,
        prefix: "bot".into(),
        seed: 1,
        movement: Movement::Random,
        log_chat: false,
    };
    let mut mode = Mode::Bots;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{arg} needs a value"));
        let bad = |e: &dyn std::fmt::Display| format!("{arg}: {e}");
        match arg.as_str() {
            "--host" => config.host.clone_from(value()?),
            "--port" => config.port = value()?.parse().map_err(|e| bad(&e))?,
            "--address" => config.address.clone_from(value()?),
            "--join-rate" => config.join_rate = value()?.parse().map_err(|e| bad(&e))?,
            "--join-concurrency" => {
                config.join_concurrency = value()?.parse().map_err(|e| bad(&e))?;
            }
            "--source-ips" => config.source_ips = value()?.parse().map_err(|e| bad(&e))?,
            "--radius" => config.radius = value()?.parse().map_err(|e| bad(&e))?,
            "--chat-interval" => config.chat_interval = value()?.parse().map_err(|e| bad(&e))?,
            "--view-distance" => config.view_distance = value()?.parse().map_err(|e| bad(&e))?,
            "--prefix" => config.prefix.clone_from(value()?),
            "--seed" => config.seed = value()?.parse().map_err(|e| bad(&e))?,
            "--movement" => config.movement = Movement::parse(value()?)?,
            "--log-chat" => config.log_chat = true,
            "--chat-mix" => config.chat_mix = true,
            "--check" => mode = Mode::Check,
            "--first-join" => {
                let limit = value()?.parse().map_err(|e| bad(&e))?;
                mode = Mode::FirstJoin(Duration::from_secs(limit));
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    let rate_ok = config.join_rate > 0.0;
    if config.prefix.len() > 10 || !rate_ok || config.join_concurrency == 0 {
        return Err("--prefix must be at most 10 characters, --join-rate and \
                    --join-concurrency positive"
            .into());
    }
    Ok((config, mode))
}

fn main() {
    let (config, mode) = match parse_args() {
        Ok((_, Mode::Check)) => return,
        Ok((c, mode)) => (Arc::new(c), mode),
        Err(e) => {
            eprintln!("loadbot: {e}");
            std::process::exit(2);
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("loadbot: cannot start the runtime: {e}");
            std::process::exit(1);
        }
    };
    if let Mode::FirstJoin(limit) = mode {
        // The caller starts the server once this line is there.
        println!("trying");
        println!("{}", runtime.block_on(bot::first_join::run(&config, limit)));
        return;
    }
    let metrics = Arc::new(Metrics::default());
    let (target_tx, target_rx) = watch::channel(0u64);
    let (movement_tx, movement_rx) = watch::channel(config.movement);
    let (rate_tx, rate_rx) = watch::channel((config.join_rate, config.join_concurrency));
    let (say_tx, say_rx) = watch::channel(String::new());
    let start = Instant::now();

    runtime.spawn(spawner(
        Arc::clone(&config),
        Arc::clone(&metrics),
        target_rx.clone(),
        movement_rx,
        rate_rx,
        say_rx,
    ));
    let reporter_metrics = Arc::clone(&metrics);
    runtime.spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        loop {
            interval.tick().await;
            let target = *target_rx.borrow();
            println!("{}", reporter_metrics.report(start, target));
        }
    });

    // Control commands on stdin; the runtime keeps running on its own threads.
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if let Some(text) = line.strip_prefix("say ") {
            let _ = say_tx.send(text.to_owned());
            continue;
        }
        match line.split_whitespace().collect::<Vec<_>>().as_slice() {
            ["target", n] => match n.parse::<u64>() {
                Ok(n) => {
                    let _ = target_tx.send(n);
                }
                Err(e) => eprintln!("loadbot: target: {e}"),
            },
            ["movement", spec] => match Movement::parse(spec) {
                Ok(m) => {
                    let _ = movement_tx.send(m);
                }
                Err(e) => eprintln!("loadbot: {e}"),
            },
            ["rate", rate, concurrency @ ..] if concurrency.len() <= 1 => {
                let rate = rate.parse::<f64>().ok().filter(|r| *r > 0.0);
                let concurrency = match concurrency.first() {
                    Some(c) => c.parse::<usize>().ok().filter(|c| *c > 0),
                    None => Some(rate_tx.borrow().1),
                };
                match (rate, concurrency) {
                    (Some(r), Some(c)) => {
                        let _ = rate_tx.send((r, c));
                    }
                    _ => eprintln!("loadbot: rate: expected <joins per s> [<logins>]"),
                }
            }
            ["quit"] => break,
            [] => {}
            _ => eprintln!("loadbot: unknown command {line:?}"),
        }
    }
    println!("{}", metrics.report(start, *target_tx.borrow()));
    runtime.shutdown_timeout(Duration::from_secs(1));
}

/// Starts bots until the target count is reached, at the join rate and with at most
/// `join_concurrency` bots logging in at once.
async fn spawner(
    config: Arc<Config>,
    metrics: Arc<Metrics>,
    mut target: watch::Receiver<u64>,
    movement: watch::Receiver<Movement>,
    mut rate: watch::Receiver<(f64, usize)>,
    say: watch::Receiver<String>,
) {
    let mut concurrency = config.join_concurrency;
    let pending = Arc::new(Semaphore::new(concurrency));
    let new_interval = |per_s: f64| {
        let mut i = tokio::time::interval(Duration::from_secs_f64(1.0 / per_s));
        i.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        i
    };
    let mut interval = new_interval(config.join_rate);
    let mut started = 0u64;
    loop {
        while started >= *target.borrow() {
            if target.changed().await.is_err() {
                return;
            }
        }
        if rate.has_changed().unwrap_or(false) {
            let (per_s, logins) = *rate.borrow_and_update();
            interval = new_interval(per_s);
            if logins > concurrency {
                pending.add_permits(logins - concurrency);
                concurrency = logins;
            }
        }
        interval.tick().await;
        let Ok(permit) = Arc::clone(&pending).acquire_owned().await else {
            return;
        };
        let index = started;
        started += 1;
        tokio::spawn(bot::run(
            index,
            Arc::clone(&config),
            Arc::clone(&metrics),
            movement.clone(),
            say.clone(),
            permit,
        ));
    }
}
