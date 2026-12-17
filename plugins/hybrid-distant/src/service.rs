//! The players with the Distant Horizons mod, their requests and the worker threads that
//! answer them.
//!
//! Messages arrive on the server's threads and only queue work: the terrain is read from
//! captured chunks (a loaded chunk as it is, any other as saved; never generated or loaded) on
//! the plugin's own threads, a bounded number of sections at a time, each player limited to
//! its requests in flight and its bandwidth. Players without the mod cost nothing: nothing
//! happens until a client speaks on the channel, and the world's changes are only noted once
//! one did.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hybrid_plugin::ChunkCapture;
use hybrid_plugin::prelude::*;

use crate::chunk::{Chunk, Skip};
use crate::lod::{Height, Lod};
use crate::wire::{self, CHANNEL, Incoming, Refused, Section, SessionConfig, exception};

/// The most changed sections remembered for clients that ask whether theirs is current;
/// beyond it the record starts over (and every such client gets its sections again once).
const MAX_CHANGED: usize = 1 << 16;
/// The most changed sections rebuilt in one update round.
const UPDATES_PER_ROUND: usize = 16;
/// Times a level key is looked for again while the player's position is not published, and
/// the ticks between them (the client takes its own key after one second).
const LEVEL_INIT_TRIES: u32 = 8;
const LEVEL_INIT_DELAY: u64 = 2;
/// How long a worker waits for a player's bandwidth before it looks again.
const BANDWIDTH_WAIT: Duration = Duration::from_millis(50);

/// The plugin's limits, from `config.toml`.
#[derive(Clone, Debug)]
pub struct Settings {
    /// The server's side of the session settings.
    pub session: SessionConfig,
    /// Sections built at once (worker threads).
    pub threads: usize,
    /// Sections waiting to be built, over all players.
    pub queue: usize,
    /// Seconds between rounds that push changed terrain.
    pub update_interval: Duration,
    /// Logs every message to and from the clients' mod (to find why a client gets nothing).
    pub debug: bool,
}

/// A world as one client knows it, by the level key it was told.
#[derive(Clone, Debug)]
struct Level {
    world: World,
    key: String,
    height: Height,
}

/// A player whose client spoke on the channel.
#[derive(Debug)]
struct Peer {
    /// The mod's session ended (the client closed it, or it speaks another protocol).
    closed: bool,
    /// The settings in force, once the client sent its own.
    config: Option<SessionConfig>,
    /// Its levels by key.
    levels: HashMap<String, Level>,
    /// Its requests queued or being built (sync requests separately).
    in_flight: u32,
    sync_in_flight: u32,
    /// Bytes it may still get now (bandwidth limit); refilled over time.
    allowance: f64,
    refilled: Instant,
}

impl Peer {
    fn new() -> Peer {
        Peer {
            closed: false,
            config: None,
            levels: HashMap::new(),
            in_flight: 0,
            sync_in_flight: 0,
            allowance: 0.0,
            refilled: Instant::now(),
        }
    }

    /// Bytes per second it may get; `None` without a limit.
    fn rate(&self) -> Option<f64> {
        match self.config.map_or(0, |c| c.bandwidth) {
            0 => None,
            kb => Some(f64::from(kb) * 1000.0),
        }
    }

    /// Whether it may get more now (refilling its allowance first).
    fn may_send(&mut self, now: Instant) -> bool {
        let Some(rate) = self.rate() else {
            return true;
        };
        let elapsed = now.saturating_duration_since(self.refilled).as_secs_f64();
        self.allowance = (self.allowance + elapsed * rate).min(rate);
        self.refilled = now;
        self.allowance > 0.0
    }

    fn sent(&mut self, bytes: usize) {
        if self.rate().is_some() {
            self.allowance -= f64::from(u32::try_from(bytes).unwrap_or(u32::MAX));
        }
    }
}

/// A section to build.
#[derive(Debug)]
struct Job {
    player: u128,
    request: i32,
    sync: bool,
    level: Level,
    section: Section,
}

/// A block-detail section of a world.
type Place = (World, i32, i32);

#[derive(Debug)]
struct State {
    stop: bool,
    players: HashMap<u128, Peer>,
    jobs: VecDeque<Job>,
    /// Sections changed since the last update round.
    touched: HashSet<Place>,
    /// When sections last changed (milliseconds), since `known_since`.
    changed: HashMap<Place, i64>,
    /// Changes before it are unknown.
    known_since: i64,
    next_buffer: i32,
    next_update: Instant,
}

/// What a worker does next.
enum Work {
    Job(Job),
    Update(Vec<Place>),
}

/// The shared state of the plugin's handlers and workers.
#[derive(Debug)]
pub struct Service {
    settings: Settings,
    /// Whether any client spoke on the channel: until then the world's changes are not noted.
    tracking: AtomicBool,
    state: Mutex<State>,
    wake: Condvar,
}

/// Milliseconds since the Unix epoch.
fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// The level key of a world: a hash of its seed (another world gets another key, so clients
/// keep its terrain apart) and its dimension, in the characters the client takes.
fn level_key(seed: i64, dimension: &str) -> String {
    use sha2::Digest as _;
    let hash = sha2::Sha256::digest(seed.to_le_bytes());
    let mut key = String::with_capacity(96);
    for b in hash.iter().take(8) {
        let _ = write!(key, "{b:02x}");
    }
    key.push('@');
    let (namespace, path) = dimension
        .split_once(':')
        .unwrap_or(("minecraft", dimension));
    let clean = |s: &str| -> String {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .take(64)
            .collect()
    };
    key.push_str(&clean(namespace));
    key.push(':');
    key.push_str(&clean(path));
    key
}

fn send(player: u128, message: &[u8]) {
    // A player who just left is no error.
    let _ = Player::new(Uuid::from_u128(player)).plugin_message(CHANNEL, message);
}

impl Service {
    pub fn new(settings: Settings) -> Service {
        Service {
            settings,
            tracking: AtomicBool::new(false),
            state: Mutex::new(State {
                stop: false,
                players: HashMap::new(),
                jobs: VecDeque::new(),
                touched: HashSet::new(),
                changed: HashMap::new(),
                known_since: 0,
                next_buffer: 0,
                next_update: Instant::now(),
            }),
            wake: Condvar::new(),
        }
    }

    pub fn threads(&self) -> usize {
        self.settings.threads
    }

    /// With `debug` on: what happened with a player's mod.
    fn log(&self, player: u128, what: impl FnOnce() -> String) {
        if self.settings.debug {
            let name = Player::new(Uuid::from_u128(player))
                .name()
                .unwrap_or_else(|_| format!("{player:032x}"));
            hybrid_plugin::info!("distant terrain, {name}: {}", what());
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A message from a client on the channel.
    pub fn message(self: &Arc<Self>, player: u128, data: &[u8]) {
        let message = wire::decode(data);
        self.log(player, || format!("got {message:?} ({} bytes)", data.len()));
        let mut state = self.state();
        if !self.tracking.swap(true, Ordering::Relaxed) {
            state.known_since = now_millis();
        }
        let peer = state.players.entry(player).or_insert_with(Peer::new);
        if peer.closed {
            return;
        }
        match message {
            Err(Refused::Version(version)) => {
                peer.closed = true;
                let reason = format!(
                    "This server serves distant terrain for the Distant Horizons protocol {} \
                     (the mod's 3.4 releases); the mod here speaks protocol {version}.",
                    wire::PROTOCOL
                );
                send(player, &wire::close(&reason));
            }
            Err(Refused::Malformed) => {}
            Ok(Incoming::Close) => {
                peer.closed = true;
                state.jobs.retain(|j| j.player != player);
            }
            Ok(Incoming::SessionConfig(client)) => {
                let config = self.settings.session.combine(&client);
                peer.config = Some(config);
                self.log(player, || format!("sent the session settings {config:?}"));
                send(player, &wire::session_config(&config));
            }
            Ok(Incoming::RequestLevelInit { dimension }) => {
                drop(state);
                self.init_level(player, dimension, LEVEL_INIT_TRIES);
            }
            Ok(Incoming::Cancel { request }) => {
                if let Some(i) = state
                    .jobs
                    .iter()
                    .position(|j| j.player == player && j.request == request)
                    && let Some(job) = state.jobs.remove(i)
                {
                    finished(&mut state, &job);
                }
            }
            Ok(Incoming::Request {
                request,
                level,
                section,
                since,
            }) => self.request(&mut state, player, request, &level, section, since),
        }
    }

    /// Tells a client the level key of the world it is in. Right after a join or a change of
    /// worlds the player's position is not published yet: it tries again a few ticks later.
    fn init_level(self: &Arc<Self>, player: u128, dimension: String, tries: u32) {
        if let Some(level) = level_of(player, &dimension) {
            let mut state = self.state();
            if let Some(peer) = state.players.get_mut(&player).filter(|p| !p.closed) {
                self.log(player, || {
                    format!("sent level key {} for {dimension}", level.key)
                });
                send(
                    player,
                    &wire::level_init(&dimension, &level.key, now_millis()),
                );
                peer.levels.insert(level.key.clone(), level);
            }
        } else if tries > 0 {
            self.log(player, || {
                format!("no position yet for {dimension}, asking again")
            });
            let this = Arc::clone(self);
            let _ = scheduler::run_on(Owner::Global, LEVEL_INIT_DELAY, move |_ctx| {
                this.init_level(player, dimension, tries - 1);
                Ok(())
            });
        }
    }

    /// Checks a request and queues it, or answers at once.
    fn request(
        &self,
        state: &mut State,
        player: u128,
        request: i32,
        level: &str,
        section: Section,
        since: Option<i64>,
    ) {
        let answer = |kind: i32, text: &str| {
            self.log(player, || {
                format!("request {request} for {section:?}: exception {kind} ({text})")
            });
            send(player, &wire::exception(request, kind, text));
        };
        let Some(peer) = state.players.get_mut(&player) else {
            return;
        };
        let (Some(config), Some(level)) = (peer.config, peer.levels.get(level).cloned()) else {
            return answer(exception::OUT_OF_RANGE, "unknown level");
        };
        if section.detail != wire::BLOCK_DETAIL {
            return answer(exception::REQUIRES_SPLITTING, "only block detail is served");
        }
        let position = Player::new(Uuid::from_u128(player)).position();
        let distance = match since {
            Some(_) => config.sync_distance,
            None => config.max_request_distance,
        };
        let in_range = position.is_ok_and(|p| {
            World(p.world) == level.world
                && section.distance(p.pos.x, p.pos.z) <= i64::from(distance) * 16
        });
        if !in_range {
            return answer(exception::OUT_OF_RANGE, "out of range");
        }
        let (flight, limit) = match since {
            Some(_) if !config.sync => return answer(exception::REJECTED, "sync is off"),
            Some(_) => (&mut peer.sync_in_flight, config.sync_rate),
            None if config.plan == wire::plan::DISABLED => {
                return answer(exception::REJECTED, "distant terrain is off");
            }
            None => (&mut peer.in_flight, config.request_rate),
        };
        if *flight >= limit.unsigned_abs() || state.jobs.len() >= self.settings.queue {
            return answer(exception::RATE_LIMITED, "busy");
        }
        if let Some(since) = since {
            let place = (level.world, section.x, section.z);
            let newer = since < state.known_since
                || state.changed.get(&place).is_some_and(|&at| at > since);
            if !newer {
                self.log(player, || {
                    format!("request {request}: {section:?} is up to date")
                });
                return send(player, &wire::response(request, None));
            }
        }
        *flight += 1;
        state.jobs.push_back(Job {
            player,
            request,
            sync: since.is_some(),
            level,
            section,
        });
        self.wake.notify_one();
    }

    /// A player left: its state and queued work go.
    pub fn leave(&self, player: u128) {
        let mut state = self.state();
        state.players.remove(&player);
        state.jobs.retain(|j| j.player != player);
    }

    /// Blocks of a chunk changed (or will in a moment): its section is pushed again and
    /// counts as changed for clients that ask.
    pub fn touch(&self, world: World, cx: i32, cz: i32) {
        if !self.tracking.load(Ordering::Relaxed) {
            return;
        }
        let section = Section::of_chunk(cx, cz);
        let place = (world, section.x, section.z);
        let mut state = self.state();
        if state.changed.len() >= MAX_CHANGED && !state.changed.contains_key(&place) {
            state.changed.clear();
            state.known_since = now_millis();
        }
        state.changed.insert(place, now_millis());
        if state.touched.is_empty() {
            state.next_update = Instant::now() + self.settings.update_interval;
            self.wake.notify_one();
        }
        state.touched.insert(place);
    }

    /// Stops the workers (they finish the section they build).
    pub fn stop(&self) {
        self.state().stop = true;
        self.wake.notify_all();
    }

    /// A worker: builds sections until [`Service::stop`].
    pub fn work(&self) {
        while let Some(work) = self.next() {
            match work {
                Work::Job(job) => self.answer(&job),
                Work::Update(places) => {
                    for place in places {
                        self.update(place);
                    }
                }
            }
        }
    }

    /// Waits for the next work; `None` once stopped.
    fn next(&self) -> Option<Work> {
        let mut state = self.state();
        loop {
            if state.stop {
                return None;
            }
            let now = Instant::now();
            let State { jobs, players, .. } = &mut *state;
            let ready = jobs.iter().position(|j| {
                players
                    .get_mut(&j.player)
                    .is_none_or(|peer| peer.may_send(now))
            });
            if let Some(job) = ready.and_then(|i| state.jobs.remove(i)) {
                return Some(Work::Job(job));
            }
            if !state.touched.is_empty() && now >= state.next_update {
                state.next_update = now + self.settings.update_interval;
                let places: Vec<Place> = state
                    .touched
                    .iter()
                    .take(UPDATES_PER_ROUND)
                    .copied()
                    .collect();
                for place in &places {
                    state.touched.remove(place);
                }
                return Some(Work::Update(places));
            }
            let wait = if !state.jobs.is_empty() {
                Some(BANDWIDTH_WAIT)
            } else if state.touched.is_empty() {
                None
            } else {
                Some(state.next_update.saturating_duration_since(now))
            };
            state = match wait {
                Some(wait) => {
                    self.wake
                        .wait_timeout(state, wait)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
                None => self
                    .wake
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner),
            };
        }
    }

    /// Builds a requested section and sends it.
    fn answer(&self, job: &Job) {
        let built = build(&job.level, job.section);
        self.log(job.player, || {
            let result = match &built {
                Ok((Some(data), outcome)) => format!("{} bytes, chunks {outcome:?}", data.len()),
                Ok((None, outcome)) => format!("nothing generated, chunks {outcome:?}"),
                Err(e) => format!("failed: {e}"),
            };
            format!("request {} for {:?}: {result}", job.request, job.section)
        });
        let built = built.map(|(data, _)| data);
        let mut state = self.state();
        finished(&mut state, job);
        let open = state.players.get(&job.player).is_some_and(|p| !p.closed);
        if !open {
            return;
        }
        match built {
            Ok(Some(data)) => {
                let buffer = next_buffer(&mut state);
                if let Some(peer) = state.players.get_mut(&job.player) {
                    peer.sent(data.len());
                }
                drop(state);
                stream(
                    job.player,
                    buffer,
                    &data,
                    &wire::response(job.request, Some(buffer)),
                );
            }
            Ok(None) if job.sync => send(job.player, &wire::response(job.request, None)),
            Ok(None) => send(
                job.player,
                &wire::exception(job.request, exception::REJECTED, "not generated"),
            ),
            Err(e) => {
                hybrid_plugin::warn!("distant terrain of a section failed: {e}");
                send(
                    job.player,
                    &wire::exception(job.request, exception::REJECTED, "failed"),
                );
            }
        }
    }

    /// Pushes a changed section to the players near it.
    fn update(&self, (world, x, z): Place) {
        let section = Section {
            detail: wire::BLOCK_DETAIL,
            x,
            z,
        };
        let positions = Player::positions().unwrap_or_default();
        let targets: Vec<(u128, Level)> = {
            let state = self.state();
            positions
                .iter()
                .filter(|p| World(p.world) == world)
                .filter_map(|p| {
                    let player = p.player.to_u128();
                    let peer = state.players.get(&player).filter(|peer| !peer.closed)?;
                    let config = peer.config.filter(|c| c.updates)?;
                    let near = section.distance(p.pos.x, p.pos.z)
                        <= i64::from(config.update_distance) * 16;
                    let level = peer.levels.values().find(|l| l.world == world)?;
                    near.then(|| (player, level.clone()))
                })
                .collect()
        };
        let Some((_, level)) = targets.first() else {
            return;
        };
        let data = match build(level, section).map(|(data, _)| data) {
            Ok(Some(data)) => data,
            Ok(None) => return,
            Err(e) => {
                hybrid_plugin::warn!("distant terrain of a changed section failed: {e}");
                return;
            }
        };
        for (player, level) in &targets {
            self.log(*player, || format!("pushed the changed {section:?}"));
            let buffer = {
                let mut state = self.state();
                if let Some(peer) = state.players.get_mut(player) {
                    peer.sent(data.len());
                }
                next_buffer(&mut state)
            };
            stream(
                *player,
                buffer,
                &data,
                &wire::partial_update(&level.key, buffer),
            );
        }
    }
}

/// A job left the queue or was built: the player may ask for more.
fn finished(state: &mut State, job: &Job) {
    if let Some(peer) = state.players.get_mut(&job.player) {
        let flight = if job.sync {
            &mut peer.sync_in_flight
        } else {
            &mut peer.in_flight
        };
        *flight = flight.saturating_sub(1);
    }
}

fn next_buffer(state: &mut State) -> i32 {
    state.next_buffer = state.next_buffer.wrapping_add(1);
    state.next_buffer
}

/// Sends encoded terrain in slices, then the message that uses it.
fn stream(player: u128, buffer: i32, data: &[u8], then: &[u8]) {
    for split in wire::splits(buffer, data) {
        send(player, &split);
    }
    send(player, then);
}

/// The level of the world a player is in, for the dimension its client named.
fn level_of(player: u128, dimension: &str) -> Option<Level> {
    let world = World(Player::new(Uuid::from_u128(player)).position().ok()?.world);
    let mut level = None;
    world
        .info(|info| {
            let max_y =
                i32::try_from(info.height).map_or(info.min_y, |h| info.min_y.saturating_add(h));
            level = Some(Level {
                world,
                key: level_key(info.seed, dimension),
                height: Height {
                    min_y: info.min_y,
                    max_y,
                },
            });
        })
        .ok()?;
    level
}

/// How the chunks of a built section turned out (for the debug log).
#[derive(Debug, Default)]
struct Outcome {
    added: u8,
    /// Not stored, or not readable: the first error.
    missing: u8,
    error: Option<String>,
    not_full: u8,
    broken: u8,
}

/// Builds a block-detail section from the chunks the world has (loaded or saved); `None`
/// when none of them was generated.
fn build(level: &Level, section: Section) -> Result<(Option<Vec<u8>>, Outcome)> {
    let positions = Lod::chunk_positions(section);
    let captures = level.world.capture_chunks(&positions)?;
    let mut lod = Lod::new(section, level.height);
    let mut outcome = Outcome::default();
    for capture in captures {
        add(&mut lod, capture, &mut outcome);
    }
    if lod.is_empty() {
        return Ok((None, outcome));
    }
    lod.encode(now_millis())
        .map(|data| (Some(data), outcome))
        .map_err(|e| Error::new(hybrid_plugin::ErrorCode::Other, e.to_string()))
}

/// Adds a captured chunk; one never generated, not fully generated or unreadable stays out.
fn add(lod: &mut Lod, capture: ChunkCapture, outcome: &mut Outcome) {
    let nbt = match capture.nbt() {
        Ok(nbt) => nbt,
        Err(e) => {
            outcome.missing += 1;
            outcome.error.get_or_insert_with(|| e.to_string());
            return;
        }
    };
    match Chunk::decode(&nbt, lod.names()) {
        Ok(chunk) => {
            outcome.added += 1;
            lod.add(&chunk);
        }
        Err(Skip::NotFull) => outcome.not_full += 1,
        Err(Skip::Broken) => {
            outcome.broken += 1;
            hybrid_plugin::debug!("distant terrain: a chunk did not decode");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_keys_are_what_the_client_takes() {
        let key = level_key(42, "minecraft:overworld");
        let (prefix, rest) = key.split_once('@').unwrap_or_default();
        assert_eq!(prefix.len(), 16);
        assert_eq!(rest, "minecraft:overworld");
        assert_eq!(&level_key(42, "my:dims/sky.v2")[17..], "my:dims_sky_v2");
        assert_ne!(level_key(43, "minecraft:overworld"), key);
    }
}
