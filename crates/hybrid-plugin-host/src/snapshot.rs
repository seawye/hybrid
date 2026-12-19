//! A ready-made [`ServerHost`] for servers that reach their game state only on their tick
//! thread.
//!
//! `[global]` functions are called from any thread, also from plugin threads such as the Open
//! Bukkit Layer's JVM. A server whose players and worlds live in tick-thread structures
//! publishes a [`Snapshot`] of them once per tick ([`GlobalSnapshot::publish`]); the snapshot
//! answers the reads (players, worlds, tick statistics) without touching the game. Writes
//! (messages, action bars, tab lists, kicks, teleports, names, broadcasts) wait in a queue: the server takes
//! them on its tick thread ([`GlobalSnapshot::take_writes`]) and applies them there, like the
//! world tasks of the scheduler ([`GlobalSnapshot::take_world_tasks`]). Every other `[global]`
//! function answers `UNSUPPORTED`; a server that offers more implements [`ServerHost`] on its
//! own type and hands the covered functions to an embedded `GlobalSnapshot`.
//!
//! Reads may be up to one tick old, and a queued write is seen by reads only after the server
//! applied it and published the next snapshot.
//!
//! A queued write is owned by the queue alone until [`GlobalSnapshot::take_writes`] moves it
//! out; it runs at most once and is never retried. A write cannot be cancelled after it was
//! queued, and none of them creates, moves or removes items.

use crate::lockcheck::CheckedMutex;
use std::collections::HashMap;
use std::sync::{Arc, PoisonError};

use arc_swap::ArcSwap;
use hybrid_abi::players::{
    PlayerInfo, PlayerPosition, PlayerSnapshot, position_flag, snapshot_flag,
};
use hybrid_abi::server::ServerStats;
use hybrid_abi::worlds::{WeatherInfo, WorldInfo};
use hybrid_abi::{Location, Str, Uuid, Vec3, WorldHandle, size_of, status};

use crate::api::{self, Caller, Error, Result};
use crate::{ServerHost, Text, WorldTask};

/// Most writes that may wait in the queue; more answer `LIMIT` until the server takes them.
pub const MAX_QUEUED_WRITES: usize = 65_536;

/// Server-wide state, published once per tick ([`GlobalSnapshot::publish`]).
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    /// The server's tick count.
    pub tick: u64,
    /// Average milliseconds per tick over the last 100 ticks.
    pub mspt: f64,
    /// Ticks per second over the last 100 ticks.
    pub tps: f64,
    /// The tick rate (20 unless changed).
    pub tick_rate: f64,
    /// The player limit.
    pub max_players: u32,
    /// The world players respawn in; `None` answers `UNSUPPORTED`.
    pub respawn_world: Option<WorldHandle>,
    /// The online players.
    pub players: Vec<SnapshotPlayer>,
    /// The worlds, loaded or not, in index order.
    pub worlds: Vec<SnapshotWorld>,
}

/// An online player in a [`Snapshot`].
#[derive(Clone, Debug)]
pub struct SnapshotPlayer {
    /// Its UUID.
    pub uuid: u128,
    /// Its name.
    pub name: String,
    /// Its world.
    pub world: WorldHandle,
    /// Its game mode, one of [`hybrid_abi::game_mode`].
    pub game_mode: u32,
    /// Its operator level, 0 for none.
    pub op_level: u32,
    /// Its latency in milliseconds.
    pub ping: i32,
    /// Its position (feet); `None` before it is in a world.
    pub pos: Option<Vec3>,
    /// Its eye position.
    pub eye: Vec3,
    /// Yaw in degrees.
    pub yaw: f32,
    /// Pitch in degrees.
    pub pitch: f32,
    /// Whether it is alive.
    pub alive: bool,
    /// Whether it is in spectator mode.
    pub spectator: bool,
}

/// Optional extended non-blocking state for [`SnapshotPlayer`] published alongside a
/// [`Snapshot`] (`GlobalSnapshot::publish_with_states`).
#[derive(Clone, Copy, Debug)]
pub struct SnapshotPlayerState {
    /// Entity network id (`prop::NETWORK_ID`).
    pub entity_id: i32,
    /// Client view distance in chunks (`2..=32`).
    pub client_view_distance: i32,
    /// Current health.
    pub health: f32,
    /// Maximum health.
    pub max_health: f32,
    /// Absorption hearts.
    pub absorption: f32,
    /// Food level (`0..=20`).
    pub food: i32,
    /// Food saturation.
    pub saturation: f32,
    /// Food exhaustion.
    pub exhaustion: f32,
    /// Experience level.
    pub xp_level: i32,
    /// Experience progress (`0..=1`).
    pub xp_progress: f32,
    /// Total experience points.
    pub xp_total: i32,
    /// Walking speed.
    pub walk_speed: f32,
    /// Flying speed.
    pub fly_speed: f32,
    /// Selected hotbar slot (`0..=8`).
    pub held_slot: i32,
    /// Whether the player is online.
    pub online: bool,
    /// Whether the player session is valid.
    pub valid: bool,
    /// Whether the player is sneaking.
    pub sneaking: bool,
    /// Whether the player is sprinting.
    pub sprinting: bool,
    /// Whether the player is gliding.
    pub gliding: bool,
    /// Whether the player is swimming.
    pub swimming: bool,
    /// Whether the player is currently flying.
    pub flying: bool,
    /// Whether the player may fly.
    pub may_fly: bool,
    /// Whether the player is on the ground.
    pub on_ground: bool,
}

impl Default for SnapshotPlayerState {
    fn default() -> Self {
        Self {
            entity_id: 0,
            client_view_distance: 10,
            health: 20.0,
            max_health: 20.0,
            absorption: 0.0,
            food: 20,
            saturation: 5.0,
            exhaustion: 0.0,
            xp_level: 0,
            xp_progress: 0.0,
            xp_total: 0,
            walk_speed: 0.1,
            fly_speed: 0.05,
            held_slot: 0,
            online: true,
            valid: true,
            sneaking: false,
            sprinting: false,
            gliding: false,
            swimming: false,
            flying: false,
            may_fly: false,
            on_ground: true,
        }
    }
}

/// A world in a [`Snapshot`].
#[derive(Clone, Debug)]
pub struct SnapshotWorld {
    /// Its handle.
    pub handle: WorldHandle,
    /// One of [`hybrid_abi::worlds::environment`].
    pub environment: u32,
    /// Flags from [`hybrid_abi::worlds::world_flag`].
    pub flags: u32,
    /// Its seed.
    pub seed: i64,
    /// Its dimension key, e.g. `minecraft:overworld`.
    pub dimension: String,
    /// Its folder name.
    pub folder: String,
    /// The folder of its chunks, relative to the server folder.
    pub dimension_dir: String,
    /// Its dimension type key.
    pub dimension_type: String,
    /// Lowest block Y.
    pub min_y: i32,
    /// Height in blocks.
    pub height: u32,
    /// Its day time in ticks.
    pub time: i64,
    /// Its weather; `None` answers `UNSUPPORTED`.
    pub weather: Option<WeatherInfo>,
    /// Its view distance in chunks.
    pub view_distance: i32,
    /// Its simulation distance in chunks.
    pub simulation_distance: i32,
}

/// An owned [`Text`], for writes that wait in the queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextBuf {
    /// Plain text.
    Plain(String),
    /// A JSON text component.
    Json(String),
}

impl TextBuf {
    /// The text as a borrowed [`Text`].
    pub fn as_text(&self) -> Text<'_> {
        match self {
            TextBuf::Plain(s) => Text::Plain(s),
            TextBuf::Json(s) => Text::Json(s),
        }
    }
}

impl From<Text<'_>> for TextBuf {
    fn from(text: Text<'_>) -> TextBuf {
        match text {
            Text::Plain(s) => TextBuf::Plain(s.to_owned()),
            Text::Json(s) => TextBuf::Json(s.to_owned()),
        }
    }
}

/// A write a plugin queued; the server applies it on its tick thread. A write for a player
/// that left in the meantime is dropped.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum GlobalWrite {
    /// `players.send_message`.
    Message {
        /// The player.
        player: u128,
        /// The message.
        text: TextBuf,
    },
    /// `players.send_action_bar`.
    ActionBar {
        /// The player.
        player: u128,
        /// The text.
        text: TextBuf,
    },
    /// `players.set_tab_list`.
    TabList {
        /// The player.
        player: u128,
        /// The header.
        header: TextBuf,
        /// The footer.
        footer: TextBuf,
    },
    /// `players.kick`.
    Kick {
        /// The player.
        player: u128,
        /// The reason.
        reason: TextBuf,
    },
    /// `players.move_to`.
    MoveTo {
        /// The player.
        player: u128,
        /// Where to.
        to: Location,
    },
    /// `players.set_display_name`.
    DisplayName {
        /// The player.
        player: u128,
        /// The name.
        name: TextBuf,
    },
    /// `players.set_list_name`.
    ListName {
        /// The player.
        player: u128,
        /// The name in the player list.
        name: TextBuf,
    },
    /// `server.broadcast`.
    Broadcast {
        /// The message.
        message: TextBuf,
    },
    /// `server.set_motd`.
    Motd {
        /// The message of the day.
        motd: TextBuf,
    },
    /// [`ServerHost::plugin_disabled`]: drop what the server holds for the plugin.
    PluginDisabled {
        /// The plugin's id.
        plugin: String,
    },
    /// [`ServerHost::shutdown`]: save and stop the server.
    Shutdown {
        /// Why.
        reason: String,
    },
}

/// A published snapshot with its lookups.
#[derive(Debug, Default)]
struct Published {
    snapshot: Snapshot,
    /// Player index by UUID.
    by_uuid: HashMap<u128, usize>,
    /// Player index by lower-case name.
    by_name: HashMap<String, usize>,
    /// Optional extended per-player state by UUID.
    states: HashMap<u128, SnapshotPlayerState>,
}

impl Published {
    fn player(&self, uuid: Uuid) -> Result<&SnapshotPlayer> {
        self.by_uuid
            .get(&uuid.to_u128())
            .and_then(|&i| self.snapshot.players.get(i))
            .ok_or_else(|| Error::not_found("the player is not online"))
    }

    fn world(&self, handle: WorldHandle) -> Result<&SnapshotWorld> {
        self.snapshot
            .worlds
            .iter()
            .find(|w| w.handle.index == handle.index && w.handle.generation == handle.generation)
            .ok_or_else(|| Error::not_found("no such world"))
    }
}

/// [`ServerHost`] from a per-tick [`Snapshot`] and a write queue (see the module docs).
#[derive(Default)]
pub struct GlobalSnapshot {
    state: ArcSwap<Published>,
    writes: CheckedMutex<Vec<GlobalWrite>>,
    tasks: CheckedMutex<Vec<(u32, WorldTask)>>,
}

impl std::fmt::Debug for GlobalSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GlobalSnapshot")
            .field("tick", &self.state.load().snapshot.tick)
            .finish_non_exhaustive()
    }
}

impl GlobalSnapshot {
    /// An empty snapshot: no players, no worlds.
    pub fn new() -> GlobalSnapshot {
        GlobalSnapshot::default()
    }

    /// Replaces the state plugins read; call it on the tick thread once per tick, after
    /// applying the writes of [`Self::take_writes`].
    pub fn publish(&self, snapshot: Snapshot) {
        self.publish_with_states(snapshot, HashMap::new());
    }

    /// Replaces the state plugins read with extended per-player fields; call it on the tick
    /// thread once per tick, after applying the writes of [`Self::take_writes`].
    pub fn publish_with_states(
        &self,
        snapshot: Snapshot,
        states: HashMap<u128, SnapshotPlayerState>,
    ) {
        let mut by_uuid = HashMap::with_capacity(snapshot.players.len());
        let mut by_name = HashMap::with_capacity(snapshot.players.len());
        for (i, p) in snapshot.players.iter().enumerate() {
            by_uuid.insert(p.uuid, i);
            by_name.insert(p.name.to_ascii_lowercase(), i);
        }
        self.state.store(Arc::new(Published {
            snapshot,
            by_uuid,
            by_name,
            states,
        }));
    }

    /// The writes queued since the last call, oldest first. Call it on the tick thread outside
    /// of every plugin call and apply them in this order.
    pub fn take_writes(&self) -> Vec<GlobalWrite> {
        std::mem::take(&mut *self.writes.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The world tasks queued since the last call, each with its world's index, oldest first.
    /// Run each with its world lent, between the world's ticks; drop those of a world that is
    /// gone without running them.
    pub fn take_world_tasks(&self) -> Vec<(u32, WorldTask)> {
        std::mem::take(&mut *self.tasks.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn queue(&self, write: GlobalWrite) -> Result<()> {
        let mut writes = self.writes.lock().unwrap_or_else(PoisonError::into_inner);
        if writes.len() >= MAX_QUEUED_WRITES {
            return Err(Error::new(status::LIMIT, "too many queued writes"));
        }
        writes.push(write);
        Ok(())
    }

    /// Queues a write for an online player.
    fn queue_for(&self, player: Uuid, write: impl FnOnce(u128) -> GlobalWrite) -> Result<()> {
        let uuid = self.state.load().player(player)?.uuid;
        self.queue(write(uuid))
    }
}

impl api::PlayersGlobal for GlobalSnapshot {
    fn online(&self, _: &Caller<'_>, out: &mut dyn FnMut(&Uuid)) -> Result<()> {
        for p in &self.state.load().snapshot.players {
            out(&Uuid::from_u128(p.uuid));
        }
        Ok(())
    }

    fn find(&self, _: &Caller<'_>, name: &str) -> Result<Uuid> {
        let state = self.state.load();
        state
            .by_name
            .get(&name.to_ascii_lowercase())
            .and_then(|&i| state.snapshot.players.get(i))
            .map(|p| Uuid::from_u128(p.uuid))
            .ok_or_else(|| Error::not_found("no online player has that name"))
    }

    fn name(&self, _: &Caller<'_>, player: Uuid) -> Result<String> {
        Ok(self.state.load().player(player)?.name.clone())
    }

    fn info(&self, _: &Caller<'_>, player: Uuid) -> Result<PlayerInfo> {
        let state = self.state.load();
        let p = state.player(player)?;
        Ok(PlayerInfo {
            size: size_of::<PlayerInfo>(),
            world: p.world,
            game_mode: p.game_mode,
            op_level: p.op_level,
            ping: p.ping,
        })
    }

    fn position(&self, _: &Caller<'_>, player: Uuid) -> Result<PlayerPosition> {
        let state = self.state.load();
        position(state.player(player)?)
            .ok_or_else(|| Error::not_found("the player is not in a world"))
    }

    fn positions(&self, _: &Caller<'_>, out: &mut dyn FnMut(&PlayerPosition)) -> Result<()> {
        for p in &self.state.load().snapshot.players {
            if let Some(position) = position(p) {
                out(&position);
            }
        }
        Ok(())
    }

    fn snapshot(&self, _: &Caller<'_>, player: Uuid) -> Result<PlayerSnapshot> {
        let state = self.state.load();
        let p = state.player(player)?;
        Ok(player_snapshot(p, state.states.get(&p.uuid)))
    }

    fn snapshots(&self, _: &Caller<'_>, out: &mut dyn FnMut(&PlayerSnapshot)) -> Result<()> {
        let state = self.state.load();
        for p in &state.snapshot.players {
            out(&player_snapshot(p, state.states.get(&p.uuid)));
        }
        Ok(())
    }

    fn send_message(&self, _: &Caller<'_>, player: Uuid, message: Text<'_>) -> Result<()> {
        self.queue_for(player, |player| GlobalWrite::Message {
            player,
            text: message.into(),
        })
    }

    fn send_action_bar(&self, _: &Caller<'_>, player: Uuid, text: Text<'_>) -> Result<()> {
        self.queue_for(player, |player| GlobalWrite::ActionBar {
            player,
            text: text.into(),
        })
    }

    fn set_tab_list(
        &self,
        _: &Caller<'_>,
        player: Uuid,
        header: Text<'_>,
        footer: Text<'_>,
    ) -> Result<()> {
        self.queue_for(player, |player| GlobalWrite::TabList {
            player,
            header: header.into(),
            footer: footer.into(),
        })
    }

    fn kick(&self, _: &Caller<'_>, player: Uuid, reason: Text<'_>) -> Result<()> {
        self.queue_for(player, |player| GlobalWrite::Kick {
            player,
            reason: reason.into(),
        })
    }

    fn move_to(&self, _: &Caller<'_>, player: Uuid, to: &Location) -> Result<()> {
        self.state.load().world(to.world)?;
        let to = *to;
        self.queue_for(player, |player| GlobalWrite::MoveTo { player, to })
    }

    fn set_display_name(&self, _: &Caller<'_>, player: Uuid, name: Text<'_>) -> Result<()> {
        self.queue_for(player, |player| GlobalWrite::DisplayName {
            player,
            name: name.into(),
        })
    }

    fn set_list_name(&self, _: &Caller<'_>, player: Uuid, name: Text<'_>) -> Result<()> {
        self.queue_for(player, |player| GlobalWrite::ListName {
            player,
            name: name.into(),
        })
    }
}

/// A player's position record; `None` before it is in a world.
fn position(p: &SnapshotPlayer) -> Option<PlayerPosition> {
    Some(PlayerPosition {
        size: size_of::<PlayerPosition>(),
        player: Uuid::from_u128(p.uuid),
        world: p.world,
        pos: p.pos?,
        eye: p.eye,
        yaw: p.yaw,
        pitch: p.pitch,
        flags: if p.alive { position_flag::ALIVE } else { 0 }
            | if p.spectator {
                position_flag::SPECTATOR
            } else {
                0
            },
    })
}

fn player_snapshot(p: &SnapshotPlayer, extra: Option<&SnapshotPlayerState>) -> PlayerSnapshot {
    let d = extra.copied().unwrap_or_else(|| SnapshotPlayerState {
        health: if p.alive { 20.0 } else { 0.0 },
        ..SnapshotPlayerState::default()
    });
    let mut flags = 0u32;
    if d.online {
        flags |= snapshot_flag::ONLINE;
    }
    if d.valid {
        flags |= snapshot_flag::VALID;
    }
    if p.alive {
        flags |= snapshot_flag::ALIVE;
    }
    if p.spectator {
        flags |= snapshot_flag::SPECTATOR;
    }
    if d.sneaking {
        flags |= snapshot_flag::SNEAKING;
    }
    if d.sprinting {
        flags |= snapshot_flag::SPRINTING;
    }
    if d.gliding {
        flags |= snapshot_flag::GLIDING;
    }
    if d.swimming {
        flags |= snapshot_flag::SWIMMING;
    }
    if d.flying {
        flags |= snapshot_flag::FLYING;
    }
    if d.may_fly {
        flags |= snapshot_flag::MAY_FLY;
    }
    if d.on_ground {
        flags |= snapshot_flag::ON_GROUND;
    }
    PlayerSnapshot {
        size: size_of::<PlayerSnapshot>(),
        flags,
        player: Uuid::from_u128(p.uuid),
        world: p.world,
        entity_id: d.entity_id,
        game_mode: p.game_mode,
        op_level: p.op_level,
        ping: p.ping,
        client_view_distance: d.client_view_distance,
        pos: p.pos.unwrap_or(Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }),
        eye: p.eye,
        yaw: p.yaw,
        pitch: p.pitch,
        health: d.health,
        max_health: d.max_health,
        absorption: d.absorption,
        food: d.food,
        saturation: d.saturation,
        exhaustion: d.exhaustion,
        xp_level: d.xp_level,
        xp_progress: d.xp_progress,
        xp_total: d.xp_total,
        walk_speed: d.walk_speed,
        fly_speed: d.fly_speed,
        held_slot: d.held_slot,
    }
}

impl api::ServerGlobal for GlobalSnapshot {
    fn stats(&self, _: &Caller<'_>) -> Result<ServerStats> {
        let s = &self.state.load().snapshot;
        Ok(ServerStats {
            size: size_of::<ServerStats>(),
            tick: s.tick,
            mspt: s.mspt,
            tps: s.tps,
            tick_rate: s.tick_rate,
            online: u32::try_from(s.players.len()).unwrap_or(u32::MAX),
            max_players: s.max_players,
        })
    }

    fn broadcast(&self, _: &Caller<'_>, message: Text<'_>) -> Result<()> {
        self.queue(GlobalWrite::Broadcast {
            message: message.into(),
        })
    }

    fn set_motd(&self, _: &Caller<'_>, motd: Text<'_>) -> Result<()> {
        self.queue(GlobalWrite::Motd { motd: motd.into() })
    }

    fn respawn_world(&self, _: &Caller<'_>) -> Result<WorldHandle> {
        self.state
            .load()
            .snapshot
            .respawn_world
            .ok_or_else(Error::unsupported)
    }
}

impl api::WorldsGlobal for GlobalSnapshot {
    fn list(&self, _: &Caller<'_>, out: &mut dyn FnMut(&WorldHandle)) -> Result<()> {
        for w in &self.state.load().snapshot.worlds {
            out(&w.handle);
        }
        Ok(())
    }

    fn info(
        &self,
        _: &Caller<'_>,
        world: WorldHandle,
        out: &mut dyn FnMut(&WorldInfo),
    ) -> Result<()> {
        let state = self.state.load();
        let w = state.world(world)?;
        out(&WorldInfo {
            size: size_of::<WorldInfo>(),
            world: w.handle,
            environment: w.environment,
            flags: w.flags,
            seed: w.seed,
            dimension: Str::new(&w.dimension),
            folder: Str::new(&w.folder),
            min_y: w.min_y,
            height: w.height,
            dimension_type: Str::new(&w.dimension_type),
            dimension_dir: Str::new(&w.dimension_dir),
        });
        Ok(())
    }

    fn find(&self, _: &Caller<'_>, name: &str) -> Result<WorldHandle> {
        self.state
            .load()
            .snapshot
            .worlds
            .iter()
            .find(|w| w.dimension == name || w.folder == name)
            .map(|w| w.handle)
            .ok_or_else(|| Error::not_found("no such world"))
    }

    fn time(&self, _: &Caller<'_>, world: WorldHandle) -> Result<i64> {
        Ok(self.state.load().world(world)?.time)
    }

    fn weather(&self, _: &Caller<'_>, world: WorldHandle) -> Result<WeatherInfo> {
        self.state
            .load()
            .world(world)?
            .weather
            .ok_or_else(Error::unsupported)
    }

    fn view_distance(&self, _: &Caller<'_>, world: WorldHandle) -> Result<i32> {
        Ok(self.state.load().world(world)?.view_distance)
    }

    fn simulation_distance(&self, _: &Caller<'_>, world: WorldHandle) -> Result<i32> {
        Ok(self.state.load().world(world)?.simulation_distance)
    }
}

impl api::WorldHandles for GlobalSnapshot {
    fn current_handle(&self, index: u32) -> Option<WorldHandle> {
        self.state
            .load()
            .snapshot
            .worlds
            .iter()
            .find(|w| w.handle.index == index)
            .map(|w| w.handle)
    }
}

// Areas a snapshot does not cover: every function answers `UNSUPPORTED`.
impl api::AdvancementsGlobal for GlobalSnapshot {}
impl api::BedrockGlobal for GlobalSnapshot {}
impl api::BlocksGlobal for GlobalSnapshot {}
impl api::BossBarsGlobal for GlobalSnapshot {}
impl api::ChunksGlobal for GlobalSnapshot {}
impl api::ClientGlobal for GlobalSnapshot {}
impl api::EntitiesGlobal for GlobalSnapshot {}
impl api::StructuresGlobal for GlobalSnapshot {}
impl api::CommandsGlobal for GlobalSnapshot {}
impl api::DataGlobal for GlobalSnapshot {}
impl api::HostingGlobal for GlobalSnapshot {}
impl api::InventoriesGlobal for GlobalSnapshot {}
impl api::MenuStorageGlobal for GlobalSnapshot {}
impl api::ItemsGlobal for GlobalSnapshot {}
impl api::MapsGlobal for GlobalSnapshot {}
impl api::NetworkGlobal for GlobalSnapshot {}
impl api::RecipesGlobal for GlobalSnapshot {}
impl api::SchedulerGlobal for GlobalSnapshot {}
impl api::ScoreboardGlobal for GlobalSnapshot {}
impl api::TrimGlobal for GlobalSnapshot {}

impl ServerHost for GlobalSnapshot {
    fn spawn_background(&self, job: Box<dyn FnOnce() + Send>) {
        if let Err(e) = hybrid_platform::thread::named("plugin-background".to_owned()).spawn(job) {
            log::error!("A plugin's background job could not start a thread: {e}");
        }
    }

    fn shutdown(&self, reason: &str) {
        // The stop must not be lost to the limit.
        self.writes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(GlobalWrite::Shutdown {
                reason: reason.to_owned(),
            });
    }

    fn run_on_world(&self, world: u32, task: WorldTask) -> bool {
        let known = self
            .state
            .load()
            .snapshot
            .worlds
            .iter()
            .any(|w| w.handle.index == world);
        if known {
            self.tasks
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((world, task));
        }
        known
    }

    fn plugin_disabled(&self, plugin: &str) {
        // Like the stop, never dropped at the limit.
        self.writes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(GlobalWrite::PluginDisabled {
                plugin: plugin.to_owned(),
            });
    }

    fn is_operator(&self, player: u128) -> bool {
        self.state
            .load()
            .player(Uuid::from_u128(player))
            .is_ok_and(|p| p.op_level > 0)
    }

    fn player_world(&self, player: u128) -> Option<u32> {
        self.state
            .load()
            .player(Uuid::from_u128(player))
            .ok()
            .map(|p| p.world.index)
    }
}
