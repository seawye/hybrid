//! Worlds as the server sees them, their tick context and cross-world hand-offs.

use hybrid_data::names;
use hybrid_platform::time::{Duration, Instant};
use std::fmt;
use std::sync::Arc;

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_config::WorldRules;
use hybrid_game::entities::Entities;
use hybrid_game::level::Level;
use hybrid_world::chunks::{Chunks, FULL_LEVEL, MAX_FOCUS, PlayerArea, TicketId};
use hybrid_world::entity::EntityId;
use hybrid_world::tracking::{TrackerOutput, Viewer};

use crate::chunk_packets::ChunkPackets;
use crate::compute::Compute;
use crate::global::Global;
use crate::players::{FanOut, WorldPlayers};
use crate::world_updates::WorldUpdates;
use hybrid_game::level::Fork;
use tickets::{place_player_tickets, release_center};

/// `PrepareSpawnTask.PREPARE_CHUNK_RADIUS`: chunks around the spawn that are full before a
/// joining player is placed.
const PREPARE_CHUNK_RADIUS: u8 = 3;

/// `TicketType.PLAYER_SPAWN`'s timeout: a prepared spawn ticket goes this many ticks after
/// its connection ended.
const PREPARED_SPAWN_TIMEOUT: u64 = 20;

/// The spawn chunks of an admitted login, loading while the client configures
/// (`PrepareSpawnTask`): taken over by [`ServerWorld::join_player`].
struct PreparedSpawn {
    uuid: u128,
    ticket: TicketId,
    chunk: ChunkPos,
    /// Alive while the connection is.
    connection: std::sync::Weak<hybrid_net::ClientDetails>,
    /// The tick the connection was first seen closed.
    closed_at: Option<u64>,
}

pub(crate) mod overload;
/// How long before the next tick's deadline chunks stop going live between ticks
/// ([`ServerWorld::pump_chunks`]).
const BETWEEN_TICKS_MARGIN: Duration = Duration::from_millis(2);
/// Ticks a world other than the spawn world stays without players before it frees what it
/// can build again ([`crate::budget::MemoryPlan::release_empty_worlds`]), and again every
/// such interval while it stays empty.
const EMPTY_WORLD_RELEASE_TICKS: u64 = 60 * 20;

mod entity_phase;
mod entry;
mod fake_players;
pub(crate) mod idle;
mod initial_spawn;
mod joining;
mod joint_input;
pub(crate) use joint_input::{
    clear_shared_input, decide_shared_input, joint_classes, wait_for_joint_input,
};
mod lead;
mod night_skip;
mod portal_command;
mod profile;
mod raids;
mod recording;
mod refresh;
pub(crate) mod remote_kill;
mod save;
mod tickets;
mod track_events;
pub(crate) use track_events::{untrack_seen, untrack_viewers};
mod tracker_overload;
pub(crate) mod travel;
mod viewers;
use tracker_overload::Overload;

pub use hybrid_server_state::WorldId;

/// `Level.getWorldBorderAdjustedRespawnData`: a world spawn outside the world border moves to
/// the top of the border's centre column (`MOTION_BLOCKING`).
pub(crate) fn effective_spawn(
    level: &hybrid_game::level::Level,
    spawn: (hybrid_base::Vec3, f32),
) -> (hybrid_base::Vec3, f32) {
    let (pos, yaw) = spawn;
    let block = hybrid_base::BlockPos::containing(pos.x, pos.y, pos.z);
    if level.border.is_block_within_bounds(block) {
        return spawn;
    }
    let center =
        hybrid_base::BlockPos::containing(level.border.center_x(), 0.0, level.border.center_z());
    let y = hybrid_game::portal::height_at(
        level,
        hybrid_chunk::HeightmapKind::MotionBlocking,
        center.x,
        center.z,
    );
    (
        hybrid_base::Vec3::new(
            f64::from(center.x) + 0.5,
            f64::from(y),
            f64::from(center.z) + 0.5,
        ),
        yaw,
    )
}

/// Work that runs on a world's owner with exclusive access to it.
pub type WorldTask = Box<dyn FnOnce(&mut ServerWorld) + Send + 'static>;

/// One loaded world, owned by exactly one thread at a time: its world thread in parallel mode,
/// the server thread in sequential mode.
///
/// The game state is the [`Level`] (chunks, entities, simulation); the world adds the
/// players' connections, entity tracking and what is sent to clients.
pub struct ServerWorld {
    id: WorldId,
    /// Its game rules, weather, clocks and difficulty when each world has its own, for the
    /// save (the level has the values).
    own_values: Option<hybrid_server_state::world_values::OwnValues>,
    dimension: String,
    rules: Arc<WorldRules>,
    ticks: u64,
    level: Level,
    /// Where the level's command blocks find the other worlds' levels during the tick.
    lent: Arc<crate::commands::LentLevels>,
    /// The tracker's result of the last tick.
    entity_updates: TrackerOutput,
    /// Buffers of the batched sending of `entity_updates`.
    fan_out: FanOut,
    /// Overload protection of the tracker.
    overload: Overload,
    /// The overload regulator (`performance.overload`).
    regulator: overload::Regulator,
    /// The view distance under memory pressure (`performance.overload.memory-percent`).
    memory_relief: overload::MemoryRelief,
    /// The memory limit of the server in bytes (`performance.budget.memory`).
    memory_limit: Option<u64>,
    /// Ticks without players in this world with
    /// [`crate::budget::MemoryPlan::release_empty_worlds`], `None` without.
    empty_ticks: Option<u64>,
    /// The view distance of the world's settings, before memory pressure lowers it.
    rule_view_distance: u8,
    /// The simulation distance of the world's rules, before the regulator's relief.
    rule_simulation_distance: u8,
    viewers: Vec<Viewer>,
    /// Players the server moved for their client this tick (`ChunkMap.move`), for the
    /// tracker.
    moved_viewers: Vec<EntityId>,
    /// Until when chunks may go live and be sent between ticks: shortly before the next
    /// tick's deadline ([`ServerWorld::pump_chunks`]).
    between_until: Option<Instant>,
    /// Chunks that became ready to go live between ticks, and the players waiting for them.
    due_between: Vec<ChunkPos>,
    waiting_players: Vec<EntityId>,
    /// The chunks that may have become ready to be sent, handed to every player before it
    /// chooses chunks ([`hybrid_world::chunks::Chunks::take_ready_changes`]).
    ready_changes: hybrid_world::chunks::ReadyChanges,
    pub(crate) players: WorldPlayers,
    /// The server's handle and operator tools, for work on other worlds.
    frame: Arc<crate::frame::Frame>,
    packets: ChunkPackets,
    /// Sounds and crack progress of the player handlers.
    /// The counters of the world access rules at the last report ([`Self::report_rules`]).
    reported: RuleCounters,
    updates: WorldUpdates,
    /// The centre chunk of every player with tickets.
    player_tickets: FxHashMap<EntityId, ChunkPos>,
    /// Joins waiting for the chunks around their spawn (`PrepareSpawnTask`), with the ticket
    /// that loads them.
    spawn_waiting: Vec<(TicketId, ChunkPos, crate::players::Arrival)>,
    /// Spawn tickets of logins still configuring.
    spawn_prepared: Vec<PreparedSpawn>,
    /// The players' chunk ticket and simulation ticket at each centre chunk with the number
    /// of players there: equal tickets at one chunk give the same levels as one, so dense
    /// players crossing chunks do not recompute the levels of their whole view.
    center_tickets: FxHashMap<ChunkPos, (u32, TicketId, TicketId)>,
    /// Where the moving players' views head ([`Chunks::set_focus`]); reused per tick.
    focus: tickets::Focus,
    /// `performance.chunks.player-max-load-rate`.
    load_rates: tickets::LoadRates,
    /// The load tickets ahead of fast players in the circle shape.
    leads: lead::Leads,
    scratch: Vec<ChunkPos>,
    /// `performance.parallel-chunk-ticks`: the busy tiles' measured costs (empty while it is off).
    tile_costs: hybrid_game::level::TileCosts,
    /// Weather, lightning and the players' survival.
    pub(crate) survival: crate::survival::WorldSurvival,
    /// Mobs: their tick, the players' attacks and spawning.
    pub(crate) mobs: crate::mobs::WorldMobs,
    /// Loading and saving the entities of chunks.
    /// Player ids of the tick (block effects).
    player_scratch: Vec<hybrid_world::entity::EntityId>,
    /// The players' walks for [`ServerWorld::players_inside_blocks`] worked out ahead on the
    /// tick phase threads (by position in `player_scratch`; empty with one thread).
    plates_ahead: Vec<hybrid_game::block::PlatesAhead>,
    /// The dimension's saved data (`<dimension>/data/`: world border, chunk tickets, raids,
    /// ...); systems register here when they come.
    pub(crate) data: hybrid_storage::saved_data::SavedDataStore,
    pub(crate) extra_spawn: Option<Box<crate::worlds::ExtraSpawn>>,
    /// The saved chunk tickets of types Hybrid does not know, written back unchanged.
    kept_tickets: Vec<hybrid_nbt::Tag>,
    /// The portal tickets changed since the last save.
    tickets_dirty: bool,
    /// The generator is not built: not used yet, or [`ServerWorld::release_memory`] ran.
    memory_released: bool,
    /// Players and entities with passengers or a lead of this world about to leave it, waiting for
    /// their destination's chunks ([`travel::step`]).
    departures: Vec<travel::Departure>,
    /// The chunks departures of other worlds (and of this one) need here.
    travel_areas: Vec<travel::TravelArea>,
    /// Entities besides players arriving through portals, waiting for their destination.
    entity_arrivals: Vec<travel::EntityWaiting>,
    /// Players in End gateways waiting for the exit's chunks.
    gateway_waits: Vec<travel::GatewayWait>,
    /// Portal tickets with the tick they expire.
    portal_tickets: Vec<travel::PortalTicket>,
    /// Ender pearl tickets (load and simulation) by chunk with the tick they expire; placing
    /// one again only extends it.
    pearl_tickets: FxHashMap<ChunkPos, (u64, TicketId, TicketId)>,
    /// Arrived players whose command tree goes out in a later server tick's travel step, with
    /// that tick ([`Global::server_tick`]; Paper sends it from a task while plugins listen to
    /// it).
    deferred_trees: Vec<(u64, u128)>,
    /// What the players' tick asked of portals.
    portal_requests: crate::survival::PortalRequests,
    /// The chunk tickets plugins hold (not saved).
    pub(crate) plugin_tickets: crate::plugins::PluginTickets,
    /// The world's chunk pregeneration (`/hybrid pregen`).
    pub(crate) pregen: Option<Box<crate::operator::pregen::Run>>,
    /// The tick phase for the watchdog's hang report.
    pub(crate) phase: Arc<crate::watchdog::WorldPhase>,
    /// Time spent on input already handled while all worlds were idle.
    input_time: Option<Duration>,
    /// When the joint input phase started the world's input, between its two parts.
    input_started: Option<hybrid_platform::time::Instant>,
    /// The players' positions before this tick's packets, for `PLAYERS_MOVED`.
    moved_from: Option<Vec<(u128, [f64; 3])>>,
    /// A `/hybrid profile` runs this tick.
    profiling: bool,
    /// What this world measured for the running or last profile, until the server takes it.
    profile: Option<Box<crate::profiler::WorldProfile>>,
}

/// The time since the last lap belongs to `$phase` (measured only while a profile runs); the
/// watchdog sees the world past it.
macro_rules! lap {
    ($world:ident, $phase:ident) => {
        $world.phase.finished(crate::profiler::Phase::$phase);
        if $world.profiling
            && let Some(profile) = $world.profile.as_deref_mut()
        {
            profile.lap(crate::profiler::Phase::$phase);
        }
    };
}

mod tick_phases;

impl fmt::Debug for ServerWorld {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerWorld")
            .field("id", &self.id)
            .field("dimension", &self.dimension)
            .field("ticks", &self.ticks)
            .field("entities", &self.level.entities.store.len())
            .finish_non_exhaustive()
    }
}

impl ServerWorld {
    /// The server's handle and operator tools ([`crate::frame`]).
    pub(crate) fn frame(&self) -> &Arc<crate::frame::Frame> {
        &self.frame
    }

    /// The level to change, with the frame next to it.
    pub(crate) fn level_and_frame(&mut self) -> (&mut Level, &Arc<crate::frame::Frame>) {
        (&mut self.level, &self.frame)
    }

    /// Posts the game events of the players' moves (steps, swimming, landing) and those the
    /// survival logic produced.
    fn post_player_game_events(&mut self) {
        let mut pending = Vec::new();
        let mut actions = Vec::new();
        for (id, p) in self.level.entities.all_players_mut() {
            pending.extend(
                p.survival
                    .game_events
                    .drain(..)
                    .map(|(event, pos, affected)| (id, event, pos, affected)),
            );
            actions.extend(p.survival.world_actions.drain(..).map(|a| (id, a)));
        }
        // The players' contact with blocks: trampled farmland, redstone ore stepped on.
        for (id, action) in actions {
            match action {
                // `PowderSnowBlock.entityInside`: a burning player melts it only where it may
                // interact (`mayInteract`).
                hybrid_game::mob::WorldAction::DestroyBlock(pos, _)
                    if !self.level.may_interact(id, pos) => {}
                // A sculk catalyst at a player's death.
                hybrid_game::mob::WorldAction::Level(action) => action.apply(&mut self.level),
                other => {
                    other.apply_to_level(&mut self.level);
                }
            }
        }
        for (id, event, pos, affected) in pending {
            let context = hybrid_game::level::GameEventContext {
                source: Some(id),
                affected,
                owner: None,
            };
            self.level.game_event(event, pos, context);
        }
        self.post_survival_game_events();
    }

    /// The game events of the delivered survival effects (`ServerLevel.gameEvent`) and of the
    /// dismounts that waited for the level.
    fn post_survival_game_events(&mut self) {
        self.level.post_dismounts();
        for (event, pos, context) in std::mem::take(&mut self.survival.game_events) {
            self.level.game_event(event, pos, context);
        }
    }

    #[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
    pub(crate) fn new(
        id: WorldId,
        dimension: String,
        rules: Arc<WorldRules>,
        players: WorldPlayers,
        mut level: Level,
        mut survival: crate::survival::WorldSurvival,
        mut mobs: crate::mobs::WorldMobs,
        data: hybrid_storage::saved_data::SavedDataStore,
        dragon_fight: bool,
        frame: Arc<crate::frame::Frame>,
    ) -> ServerWorld {
        // `dimensionType().hasEnderDragonFight()`.
        if dragon_fight {
            mobs.init_dragon_fight(&data, &mut level);
        }
        mobs.init_raids(&data, &mut level);
        // `MinecraftServer.customSpawners`: the wandering trader spawner of the overworld.
        if dimension == names::dimension_type::OVERWORLD {
            mobs.init_trader_spawner(&data, &level.seeds);
        }
        if let Some(climate) = survival.climate() {
            level.set_climate(Arc::clone(climate));
        }
        survival.invulnerable_heal_exhaustion = level.settings.invulnerable_heal_exhaustion;
        level
            .entities
            .set_entity_callbacks(entry::PairAtOnce::of(&*survival.tracker));
        let load_rates = tickets::LoadRates::new(&rules);
        let mut packets = ChunkPackets::default();
        packets.set_anti_xray(&rules.anti_xray, &dimension);
        packets.set_rules(&rules.chunks);
        let rule_simulation_distance =
            u8::try_from(level.chunks.settings().simulation_distance).unwrap_or(10);
        let rule_view_distance = u8::try_from(level.chunks.settings().view_distance).unwrap_or(10);
        ServerWorld {
            id,
            own_values: None,
            dimension,
            rules,
            ticks: 0,
            level,
            lent: Arc::default(),
            entity_updates: TrackerOutput::default(),
            fan_out: FanOut::default(),
            overload: Overload::default(),
            regulator: overload::Regulator::default(),
            memory_relief: overload::MemoryRelief::default(),
            memory_limit: None,
            empty_ticks: None,
            rule_view_distance,
            rule_simulation_distance,
            viewers: Vec::new(),
            moved_viewers: Vec::new(),
            between_until: None,
            due_between: Vec::new(),
            ready_changes: hybrid_world::chunks::ReadyChanges::default(),
            waiting_players: Vec::new(),
            players,
            frame,
            packets,
            updates: WorldUpdates::default(),
            player_tickets: FxHashMap::default(),
            spawn_waiting: Vec::new(),
            spawn_prepared: Vec::new(),
            focus: tickets::Focus::default(),
            load_rates,
            leads: lead::Leads::default(),
            center_tickets: FxHashMap::default(),
            reported: RuleCounters::default(),
            scratch: Vec::new(),
            tile_costs: hybrid_game::level::TileCosts::default(),
            survival,
            mobs,
            player_scratch: Vec::new(),
            plates_ahead: Vec::new(),
            data,
            extra_spawn: None,
            kept_tickets: Vec::new(),
            tickets_dirty: false,
            memory_released: true,
            departures: Vec::new(),
            travel_areas: Vec::new(),
            entity_arrivals: Vec::new(),
            gateway_waits: Vec::new(),
            portal_tickets: Vec::new(),
            pearl_tickets: FxHashMap::default(),
            deferred_trees: Vec::new(),
            portal_requests: crate::survival::PortalRequests::default(),
            plugin_tickets: crate::plugins::PluginTickets::default(),
            pregen: None,
            phase: Arc::default(),
            input_time: None,
            input_started: None,
            moved_from: None,
            profiling: false,
            profile: None,
        }
    }

    /// The chunks of this world.
    pub fn chunks(&self) -> &Chunks {
        &self.level.chunks
    }

    /// The chunks of this world, mutably (tickets, blocks).
    pub fn chunks_mut(&mut self) -> &mut Chunks {
        &mut self.level.chunks
    }

    /// The game state of this world.
    pub fn level(&self) -> &Level {
        &self.level
    }

    /// Heap bytes of the world's cached chunk packets (`/hybrid memory`).
    pub(crate) fn chunk_packet_bytes(&self) -> usize {
        self.packets.memory_bytes()
    }

    /// Sets where this world lends the other worlds' levels to its command blocks.
    pub(crate) fn set_lent_levels(&mut self, lent: Arc<crate::commands::LentLevels>) {
        self.lent = lent;
    }

    /// The custom spawners (phantoms, patrols, cats, wandering traders) as before their first
    /// tick (parity scenarios after their warm-up ticks, #373).
    pub fn fresh_custom_spawners(&mut self) {
        self.mobs.fresh_custom_spawners();
    }

    /// The dragon fight's player scan as after its first tick (parity scenarios after their
    /// warm-up ticks, like `ScenarioRecorder.freshDragonFights`).
    pub fn fresh_dragon_fight(&mut self) {
        self.mobs.fresh_dragon_fight();
    }

    /// The game state of this world, mutably (block changes go through [`Level::set_block`]).
    pub fn level_mut(&mut self) -> &mut Level {
        &mut self.level
    }

    /// The level with the survival and mob systems, for plugin calls that run game code
    /// between ticks (an explosion's damage).
    pub(crate) fn level_systems(
        &mut self,
    ) -> (
        &mut Level,
        &mut crate::survival::WorldSurvival,
        &mut crate::mobs::WorldMobs,
    ) {
        (&mut self.level, &mut self.survival, &mut self.mobs)
    }

    /// Keeps every player's view loaded and the chunks in its simulation distance ticking:
    /// one load ticket and one simulation ticket at each centre chunk, shared by the players
    /// there, moved with a player that was alone, removed when the last one is gone.
    /// `ChunkMap.skipPlayer`: without `spectators_generate_chunks`, spectators hold no tickets
    /// (they see what others keep loaded).
    fn update_player_tickets(&mut self, spectators_generate_chunks: bool) {
        let chunks = &mut self.level.chunks;
        // Full chunks reach this far around the tickets.
        let radius = chunks.player_full_radius();
        for (id, player) in self.level.entities.all_players() {
            // `ChunkMap.move`: the tickets stay where the player entered the world or the
            // server took its last client move (`updatePlayerStatus`, `move`).
            let to = self.load_rates.target(
                id,
                self.player_tickets.get(&id).copied(),
                player.chunk_view.center,
                radius,
                player.connection.movement.chunk_move,
            );
            place_player_tickets(
                chunks,
                &mut self.center_tickets,
                &mut self.player_tickets,
                id,
                player,
                spectators_generate_chunks,
                to,
            );
        }
        // Moving views order the chunk work ahead of them first.
        self.focus.update(chunks, &self.level.entities);
        let entities = &self.level.entities;
        let centers = &mut self.center_tickets;
        self.player_tickets.retain(|&id, &mut center| {
            let alive = entities.player(id).is_some();
            if !alive {
                chunks.remove_spawn_player(center);
                release_center(chunks, centers, center);
            }
            alive
        });
        self.load_rates.retain(|id| entities.player(id).is_some());
        if matches!(chunks.settings().player_area, PlayerArea::Circle { .. })
            && self.leads.update(chunks, &self.player_tickets, self.ticks)
        {
            self.update_urgent_spawns();
        }
    }

    /// `ServerChunkCache.move` outside a client move (a player the server placed itself): the
    /// player's chunk view and its tickets follow its position at once, so the chunk work
    /// before the next tick already loads around it.
    pub fn move_player(&mut self, id: EntityId) {
        let Some(pos) = self.level.entities.store.get(id).map(|e| e.pos()) else {
            return;
        };
        let view_distance = self.players.view_distance();
        let Some(player) = self.level.entities.player_mut(id) else {
            return;
        };
        let view = hybrid_game::player::ChunkView {
            center: ChunkPos::new(
                hybrid_base::math::floor(pos.x) >> 4,
                hybrid_base::math::floor(pos.z) >> 4,
            ),
            view_distance: hybrid_game::player::effective_view_distance(
                &player.client,
                view_distance,
            ),
        };
        if view != player.chunk_view {
            player.chunk_view = view;
            player.connection.chunks.update_view(
                view.center,
                view.view_distance,
                player.connection.sink.as_ref(),
            );
        }
        let spectators_generate_chunks = tickets::spectators_generate_chunks(&self.level);
        let Some(player) = self.level.entities.player(id) else {
            return;
        };
        place_player_tickets(
            &mut self.level.chunks,
            &mut self.center_tickets,
            &mut self.player_tickets,
            id,
            player,
            spectators_generate_chunks,
            Some(player.chunk_view.center),
        );
    }

    /// The players tracking `entity` (`ServerEntity.seenBy`, see
    /// [`crate::players::trackers_of`]).
    pub(crate) fn seen_by(
        &self,
        entity: hybrid_world::entity::EntityId,
    ) -> &[hybrid_world::entity::EntityId] {
        crate::players::trackers_of(&self.level.entities, entity)
    }

    /// The entities of this world.
    pub fn entities(&self) -> &Entities {
        &self.level.entities
    }

    /// The entities of this world, mutably.
    pub fn entities_mut(&mut self) -> &mut Entities {
        &mut self.level.entities
    }

    /// What the entity tracker produced at the end of the last tick: encode each message
    /// once and send it to its viewers ([`TrackerOutput::fan_out`]).
    pub fn entity_updates(&self) -> &TrackerOutput {
        &self.entity_updates
    }

    /// Takes a player that joined the server into this world once the chunks within
    /// [`PREPARE_CHUNK_RADIUS`] of its spawn position are full (`PrepareSpawnTask`: a
    /// `player_spawn` ticket loads them and the player is placed when they are ready, so it
    /// never stands above chunks that are not there).
    pub(crate) fn join_player(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        arrival: crate::players::Arrival,
    ) {
        let mut arrival = arrival;
        // Saved in a former fork (which no longer loads): it lands at this world's spawn.
        if let Some(saved) = arrival.saved.as_mut()
            && frame.operator.retired.was_fork(&saved.dimension)
        {
            let (spawn, yaw) = effective_spawn(&self.level, self.players.level.spawn);
            log::info!(
                "{} was in the former fork {}: joins at the spawn of {}",
                arrival.profile.name,
                saved.dimension,
                self.dimension()
            );
            self.dimension().clone_into(&mut saved.dimension);
            saved.pos = [spawn.x, spawn.y, spawn.z];
            saved.rotation = [yaw, 0.0];
        }
        // Where it will stand: its saved position, else where a plugin or the harness puts a
        // new player, else the world spawn.
        let at = arrival.saved.as_ref().map(|saved| saved.pos).or_else(|| {
            arrival
                .spawn_at
                .as_ref()
                .map(|at| [at.pos.x, at.pos.y, at.pos.z])
        });
        let chunk = self.spawn_chunk(at);
        let prepared = self
            .spawn_prepared
            .iter()
            .position(|p| p.uuid == arrival.uuid)
            .map(|i| self.spawn_prepared.swap_remove(i));
        let ticket = match prepared {
            Some(p) if p.chunk == chunk => p.ticket,
            other => {
                let ticket = self
                    .level
                    .chunks
                    .add_ticket(chunk, FULL_LEVEL - PREPARE_CHUNK_RADIUS);
                if let Some(p) = other {
                    self.level.chunks.remove_ticket(p.ticket);
                }
                ticket
            }
        };
        self.spawn_waiting.push((ticket, chunk, arrival));
        self.update_urgent_spawns();
        if !global
            .plugin
            .plugins
            .wants(hybrid_abi::events::event::PLAYER_JOIN)
        {
            self.place_ready_spawns(global, frame);
        }
    }

    /// This world's id.
    pub fn id(&self) -> WorldId {
        self.id
    }

    /// Lets finished chunk jobs wake this world between ticks: `wake` must queue a
    /// [`ServerWorld::pump_chunks`] task for the world's owner.
    pub(crate) fn set_chunk_waker(&mut self, wake: hybrid_world::chunks::Waker) {
        self.level.chunks.set_waker(wake);
    }

    /// Applies finished chunk jobs and starts the next generation steps between ticks
    /// ([`hybrid_world::chunks::Chunks::pump`]). Chunks a player waits for that are ready
    /// to go live then go live and are sent at once instead of with the next tick, while the
    /// time before the next tick allows.
    pub(crate) fn pump_chunks(&mut self) {
        let started = (self.profiling && self.profile.is_some()).then(hybrid_platform::time::now);
        self.pump_and_send();
        if let Some(started) = started
            && let Some(profile) = self.profile.as_deref_mut()
        {
            profile.add(
                crate::profiler::Phase::ChunksBetweenTicks,
                started.elapsed(),
            );
        }
    }

    /// [`ServerWorld::pump_chunks`] without its time measurement.
    fn pump_and_send(&mut self) {
        self.level.chunks.pump();
        self.level.chunks.take_due(&mut self.due_between);
        let pregen = self.pregen.is_some();
        let requests = !self.plugin_tickets.requests.is_empty();
        if self.due_between.is_empty() && !pregen && !requests {
            return;
        }
        if self
            .between_until
            .is_none_or(|until| hybrid_platform::time::now() >= until)
        {
            // The next tick takes them.
            self.due_between.clear();
            return;
        }
        let entities = &self.level.entities;
        let waiting = &mut self.waiting_players;
        let run = self.pregen.as_deref();
        let plugin_requests = &self.plugin_tickets.requests;
        self.due_between.retain(|&pos| {
            // A pregeneration's or plugin request's chunk goes live now, so its ticket goes to
            // the next chunk.
            let mut wanted = run.is_some_and(|run| run.wants(pos)) || plugin_requests.wants(pos);
            for (id, player) in entities.all_players() {
                if player.connection.chunks.is_pending(pos) {
                    wanted = true;
                    if !waiting.contains(&id) {
                        waiting.push(id);
                    }
                }
            }
            wanted
        });
        if !self.due_between.is_empty() && self.level.promote_between_ticks(&self.due_between) {
            // Every player hears of the chunks that may have become ready, not only those
            // sent to now: the changes are taken once.
            self.level
                .chunks
                .take_ready_changes(&mut self.ready_changes);
            for (_, player) in self.level.entities.all_players_mut() {
                player.connection.chunks.note_ready(&self.ready_changes);
            }
            let source = self
                .packets
                .source(&self.level.chunks, &self.level.block_entities);
            for &id in &self.waiting_players {
                if let Some(player) = self.level.entities.player_mut(id) {
                    let connection = &mut player.connection;
                    connection
                        .chunks
                        .send_ready_chunks(&source, connection.sink.as_ref());
                    connection.sink.flush();
                }
            }
            self.packets.mark_sent(&mut self.level.chunks);
        }
        if pregen || requests {
            let promoted = std::mem::take(&mut self.due_between);
            let mut changed = pregen && crate::operator::pregen::between_ticks(self, &promoted);
            if requests {
                let frame = Arc::clone(&self.frame);
                changed |= crate::plugins::between_ticks(self, &*frame, &promoted);
            }
            if changed {
                // The moved tickets take effect and their first steps start now.
                self.level.apply_tickets_between_ticks();
                self.level.chunks.pump();
            }
            self.due_between = promoted;
        }
        self.due_between.clear();
        self.waiting_players.clear();
    }

    /// The dimension key, e.g. `minecraft:overworld`.
    pub fn dimension(&self) -> &str {
        &self.dimension
    }

    /// The rules of this world. Hot paths read plain fields.
    pub fn rules(&self) -> &WorldRules {
        &self.rules
    }

    /// Ticks this world has run.
    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    /// Swaps the rules; called between ticks after a config reload.
    pub(crate) fn set_rules(&mut self, rules: Arc<WorldRules>, max_chained_property: i32) {
        let mut settings = self.level.settings.clone();
        crate::world_setup::apply_simulation_rules(&mut settings, &rules, max_chained_property);
        self.survival.invulnerable_heal_exhaustion = settings.invulnerable_heal_exhaustion;
        self.level.set_settings(settings);
        self.level.chunks.set_max_relights(
            usize::try_from(rules.simulation.max_relights_per_tick).unwrap_or(usize::MAX),
        );
        self.mobs.set_rules(&rules);
        self.packets
            .set_anti_xray(&rules.anti_xray, &self.dimension);
        self.packets.set_rules(&rules.chunks);
        self.load_rates.set_rules(&rules);
        let area = PlayerArea::of(&rules.chunks);
        if self.level.chunks.settings().player_area != area {
            self.level.chunks.set_player_area(area);
            self.replace_load_tickets();
        }
        self.rules = rules;
    }

    /// One world tick in Vanilla's order (architecture 3.3, `ServerLevel.tick`): the players'
    /// packets (Vanilla handles them between ticks), game time, scheduled block and fluid
    /// ticks, the chunk source (player tickets, loading, generation, post-processing of new
    /// chunks, random ticks, unloading), block events, the entities in tick order, then what
    /// clients see: light and block changes, events, chunk sending, entity tracking and the
    /// connection tick.
    pub(crate) fn tick(&mut self, ctx: &mut TickContext<'_>) {
        let (started, input) = if let Some(elapsed) = self.input_time.take() {
            if self.profiling
                && let Some(profile) = self.profile.as_deref_mut()
            {
                profile.resume();
            }
            (hybrid_platform::time::now(), elapsed)
        } else {
            self.phase.start();
            let started = self.tick_network_in(ctx);
            self.tick_actions(ctx);
            self.plugin_phase_end(ctx);
            (started, Duration::ZERO)
        };
        self.tick_level_state(ctx);
        self.plugin_phase_end(ctx);
        self.tick_chunk_source(ctx);
        self.plugin_phase_end(ctx);
        // The packets of chunks that just became ready are encoded on the workers meanwhile.
        self.packets.preencode(
            self.level
                .entities
                .all_players()
                .map(|(_, player)| &player.connection.chunks),
            &self.level.chunks,
            &self.level.block_entities,
            ctx.compute,
        );
        self.tick_entity_phase(ctx);
        self.plugin_phase_end(ctx);
        self.level.chunks.end_tick();
        let (light, ready) = self.updates.light_and_ready();
        self.level.chunks.take_light_changes(light);
        // Masked blocks revealed by the tick's changes go out with this tick's broadcast.
        self.packets
            .invalidate(&mut self.level.chunks, light, ready);
        for pos in &self.level.output().block_entity_updates {
            self.packets.invalidate_chunk(pos.chunk());
        }
        self.packets.recompress(ctx.compute);
        self.updates
            .broadcast(&mut self.level, ctx.global, ctx.frame, self.id);
        lap!(self, Chunks);
        // No phase boundary until the chunks are sent: the waiting threads get the world here.
        self.serve_plugin_calls(ctx.global, None);
        self.players
            .tick_progress(&mut self.level, ctx.global, ctx.frame, self.id, ctx.compute);
        // Entities added or removed since `ChunkMap.tick` pair at once (`addEntity`).
        self.pair_entities(ctx.compute, ctx.global, ctx.frame);
        // `ChunkMap.sendEntityChanges`: what the entities did this tick.
        self.send_entity_changes(ctx.compute, ctx.global);
        lap!(self, Tracking);
        self.serve_plugin_calls(ctx.global, None);
        // `sendNextChunks` runs after `ChunkMap.tick`: entities in the chunks sent now are
        // still pending for this tick's tracking and become visible from the next one.
        self.level
            .chunks
            .take_ready_changes(&mut self.ready_changes);
        WorldPlayers::send_chunks(
            &mut self.level.entities,
            &mut self.packets,
            &self.ready_changes,
            (&self.level.chunks, &self.level.block_entities),
            ctx.compute,
        );
        self.packets.mark_sent(&mut self.level.chunks);
        lap!(self, ChunkSending);
        self.tick_player_ticks(ctx);
        self.plugin_phase_end(ctx);
        self.players
            .set_waypoint_interval(self.rules.crowd.waypoint_interval);
        self.close_connections(ctx.global, ctx.frame);
        self.players.tick_connections(
            &mut self.level,
            ctx.tick,
            ctx.global,
            ctx.frame,
            self.id,
            ctx.compute,
        );
        self.mark_departing(false);
        self.plugin_phase_end(ctx);
        crate::scoreboard::flush(&ctx.global.parts());
        self.pair_entities(ctx.compute, ctx.global, ctx.frame);
        self.check_tracked();
        // Joins whose spawn chunks became full this tick are placed now (Vanilla: between ticks).
        self.expire_prepared_spawns(ctx.tick);
        if !ctx
            .global
            .plugin
            .plugins
            .wants(hybrid_abi::events::event::PLAYER_JOIN)
        {
            self.place_ready_spawns(ctx.global, ctx.frame);
        }
        self.publish_player_values(ctx);
        // One write per connection and tick.
        for (_, player) in self.level.entities.all_players() {
            player.connection.sink.flush();
        }
        lap!(self, NetworkOut);
        let tick_millis = (input + started.elapsed()).as_secs_f64() * 1000.0;
        self.overload
            .update(tick_millis, &self.rules.tracking, &self.dimension);
        if let Some(change) = self.regulator.update(
            tick_millis,
            &self.rules.overload,
            self.rule_simulation_distance,
            overload::Limited {
                paths: self.rules.mobs.path_nodes_per_tick > 0,
                loads: true,
            },
        ) {
            self.apply_relief(&change, ctx.global);
        }
        self.update_memory(ctx.tick);
        self.report_rules();
        // Save rounds take only the time left in the tick (#47).
        let left = ctx.deadline.saturating_sub(ctx.global.ticking.clock.now());
        let fork = |n: usize, job: &(dyn Fn(usize) + Sync)| ctx.compute.for_each(n, job);
        self.step_save_round(Duration::from_nanos(left), &fork);
        lap!(self, Saving);
        self.phase.end();
        let left = ctx.deadline.saturating_sub(ctx.global.ticking.clock.now());
        self.between_until = Duration::from_nanos(left)
            .checked_sub(BETWEEN_TICKS_MARGIN)
            .map(|rest| hybrid_platform::time::now() + rest);
    }

    /// `applyEffectsFromBlocks` after the players' moves: pressure plates, tripwire and other
    /// blocks they stand in react (`Entity.checkInsideBlocks`).
    /// With several threads and enough players their walks are worked out ahead in parallel
    /// first; each player takes its walk only while the blocks are unchanged and walks anew
    /// otherwise, so the outcome is the same as with one thread.
    fn players_inside_blocks(&mut self, compute: &Compute) {
        use hybrid_game::block;
        self.player_scratch.clear();
        self.player_scratch
            .extend(self.level.entities.all_players().map(|(id, _)| id));
        let ahead = crate::players::works_ahead(compute, self.player_scratch.len());
        if ahead {
            self.plates_ahead
                .resize_with(self.player_scratch.len(), Default::default);
            let (level, ids) = (&self.level, &self.player_scratch);
            compute.parts(
                &mut self.plates_ahead[..ids.len()],
                crate::players::AHEAD_PART,
                |offset, part| {
                    for (out, &id) in part.iter_mut().zip(&ids[offset..]) {
                        block::plates_ahead(level, id, out);
                    }
                },
            );
        } else if !self.plates_ahead.is_empty() {
            self.plates_ahead = Vec::new();
        }
        for (i, &id) in self.player_scratch.iter().enumerate() {
            let ahead = self.plates_ahead.get(i).filter(|_| ahead);
            block::check_inside_blocks(&mut self.level, id, ahead);
        }
    }

    /// Starts the once-a-minute report of the world access rules ([`ServerWorld::report_rules`])
    /// when the world starts ticking: the loads before it (the spawn search, `prepareLevels`)
    /// waited for no tick, like Vanilla's spawn preparation before "Done".
    pub(crate) fn start_reports(&mut self) {
        let before = self.level.chunks.sync_loads();
        if before.count > 0 {
            log::debug!(
                "{}: prepared with {} chunk loads in {} ms before ticking",
                self.dimension,
                before.count,
                before.waited.as_millis()
            );
        }
        self.reported.sync_loads = before;
    }

    /// The synchronous loads so far and how many of them the next report counts.
    #[cfg(test)]
    pub(crate) fn sync_loads_to_report(&self) -> (u64, u64) {
        let count = self.level.chunks.sync_loads().count;
        (count, count - self.reported.sync_loads.count)
    }

    /// Whether this world is prepared on its own thread while the others tick
    /// ([`hybrid_world::chunks::Chunks::set_off_tick`]).
    pub(crate) fn set_off_tick(&mut self, off_tick: bool) {
        self.level.chunks.set_off_tick(off_tick);
    }

    /// Once a minute: how often the two world access rules applied
    /// (`docs/architecture/world-access.md`), at debug level: Paper reports neither, its
    /// overload only as "Can't keep up!" (the counts stay in `/soul profile`).
    fn report_rules(&mut self) {
        const EVERY: u64 = 20 * 60;
        if self.ticks == self.reported.at || !self.ticks.is_multiple_of(EVERY) {
            return;
        }
        let now = RuleCounters {
            at: self.ticks,
            sync_loads: self.level.chunks.sync_loads(),
            deferred_actions: self.mobs.deferred_actions(),
        };
        let loads = now.sync_loads.count - self.reported.sync_loads.count;
        if loads > 0 {
            let waited = now
                .sync_loads
                .waited
                .saturating_sub(self.reported.sync_loads.waited);
            log::debug!(
                "{}: {loads} synchronous chunk loads blocked the tick for {} ms in the last minute",
                self.dimension,
                waited.as_millis()
            );
        }
        log::debug!(
            "{}: {} entity world changes applied after their tick in the last minute",
            self.dimension,
            now.deferred_actions - self.reported.deferred_actions
        );
        self.reported = now;
    }

    /// The memory steps of a tick: the view distance under memory pressure
    /// (`performance.overload.memory-percent`) and the release of an empty world
    /// ([`crate::budget::MemoryPlan::release_empty_worlds`]).
    fn update_memory(&mut self, tick: u64) {
        let occupied = self.level.entities.player_count() > 0;
        if let Some(empty) = self.empty_ticks.filter(|_| self.id != WorldId(0)) {
            let empty = if occupied { 0 } else { empty + 1 };
            self.empty_ticks = Some(empty);
            if empty > 0 && empty.is_multiple_of(EMPTY_WORLD_RELEASE_TICKS) {
                log::debug!("{}: empty, releasing memory", self.dimension);
                self.release_memory(false);
            }
        }
        let starting = self.memory_relief.starting();
        if let Some(distance) = self.memory_relief.update(
            tick,
            &self.rules.overload,
            self.memory_limit,
            self.rule_view_distance,
            occupied,
            crate::budget::held_memory,
        ) {
            if starting {
                log::info!(
                    "{}: little memory, view distance {distance} to start with and more while \
                     memory allows (performance.overload.memory-percent)",
                    self.dimension
                );
                self.set_view_distance(distance);
            } else {
                self.apply_memory_relief(distance);
            }
        }
    }

    /// The memory limit the view distance follows (`performance.overload.memory-percent`) and
    /// what the tier changes for a world ([`crate::budget::MemoryPlan`]).
    pub(crate) fn set_memory_limit(
        &mut self,
        limit: Option<u64>,
        plan: &crate::budget::MemoryPlan,
    ) {
        self.memory_limit = limit;
        self.memory_relief
            .configure(plan.relief_starts_low, plan.relief_calm_margin);
        self.empty_ticks = plan.release_empty_worlds.then_some(0);
    }

    /// Applies a view distance memory pressure chose: logs it and sets it.
    fn apply_memory_relief(&mut self, distance: u8) {
        if i32::from(distance) < self.level.chunks.settings().view_distance {
            log::warn!(
                "{}: memory is short, view distance {distance} (performance.overload.memory-percent)",
                self.dimension
            );
        } else {
            log::info!("{}: view distance {distance} again", self.dimension);
        }
        self.set_view_distance(distance);
    }

    /// Changes the view distance at runtime (`PlayerList.setViewDistance`): the players' load
    /// tickets move to the new level, their views follow in the next tick and the clients
    /// learn it.
    fn set_view_distance(&mut self, distance: u8) {
        let chunks = &mut self.level.chunks;
        if chunks.settings().view_distance == i32::from(distance) {
            return;
        }
        chunks.set_view_distance(i32::from(distance));
        self.replace_load_tickets();
        self.players.set_view_distance(i32::from(distance));
        let packet = hybrid_protocol::packets::play::clientbound::SetChunkCacheRadius {
            radius: i32::from(distance),
        };
        for (_, player) in self.level.entities.all_players() {
            player.connection.sink.send(&packet);
        }
    }

    /// Gives every player centre a new load ticket after its level or shape changed.
    fn replace_load_tickets(&mut self) {
        let chunks = &mut self.level.chunks;
        let arrivals = self.leads.clear(chunks);
        for (center, entry) in &mut self.center_tickets {
            // The new ticket first: chunks in both areas stay loaded.
            let ticket = chunks.add_player_ticket(*center);
            chunks.remove_ticket(entry.1);
            entry.1 = ticket;
        }
        if arrivals {
            self.update_urgent_spawns();
        }
    }

    /// Changes the simulation distance at runtime (`PlayerList.setSimulationDistance`): the
    /// players' simulation tickets move to the new level and the clients learn it.
    fn set_simulation_distance(&mut self, distance: u8) {
        let chunks = &mut self.level.chunks;
        if chunks.settings().simulation_distance == i32::from(distance) {
            return;
        }
        chunks.set_simulation_distance(i32::from(distance));
        if matches!(chunks.settings().player_area, PlayerArea::Circle { .. }) {
            // The circle's load ticket keeps the new simulation distance's square full.
            self.replace_load_tickets();
        }
        let chunks = &mut self.level.chunks;
        let level = chunks.player_simulation_level();
        for (center, entry) in &mut self.center_tickets {
            // The new ticket first: chunks in both distances keep ticking.
            let ticket = chunks.add_simulation_ticket(*center, level);
            chunks.remove_simulation_ticket(entry.2);
            entry.2 = ticket;
        }
        self.players.level.simulation_distance = i32::from(distance);
        let packet = hybrid_protocol::packets::play::clientbound::SetSimulationDistance {
            distance: i32::from(distance),
        };
        for (_, player) in self.level.entities.all_players() {
            player.connection.sink.send(&packet);
        }
    }

    /// Builds the generator ahead, off the tick, if it is not built (yet or again).
    pub(crate) fn prepare_generator(&mut self) {
        if std::mem::take(&mut self.memory_released) {
            self.level.chunks.prepare_generator();
        }
    }

    /// Frees what this world can build again (`release-when-empty`), the generator unless kept.
    pub(crate) fn release_memory(&mut self, keep_generator: bool) {
        self.level.chunks.release_memory(keep_generator);
        self.packets.release_memory();
        self.level.entities.shrink_to_fit();
        self.survival.tracker.release_memory();
        self.entity_updates.release_memory();
        self.memory_released = !keep_generator;
    }

    /// Runs `then` with the result of this world's save round.
    pub(crate) fn when_saved(&mut self, then: hybrid_world::chunks::SavedCallback) {
        self.level.chunks.when_saved(then);
    }

    /// Whether the world has saved tickets to load before the first tick.
    pub(crate) fn has_saved_tickets(&self) -> bool {
        !self.level.forced.is_empty() || !self.portal_tickets.is_empty()
    }

    /// One step of `prepareLevels` for the saved tickets: runs the chunk system without a game
    /// tick and returns how many ticketed chunks are not full yet.
    pub(crate) fn prepare_step(&mut self) -> usize {
        self.level.prepare_chunk_runtime();
        self.level.chunks.pending_full()
    }

    /// Takes the journal cut's record round, then the running save round's chunks, for at
    /// most `budget`: after the world tick's work, or alone in a tick that runs no world.
    /// The record round's records are worked out on `fork`'s threads.
    pub(crate) fn step_save_round(&mut self, budget: Duration, fork: &Fork<'_>) {
        let started = hybrid_platform::time::now();
        self.level.step_record_round(budget, fork);
        self.level
            .chunks
            .autosave_step(budget.saturating_sub(started.elapsed()));
    }

    pub(crate) fn in_transit(&self) -> bool {
        !self.entity_arrivals.is_empty()
    }

    /// All world-save callbacks ran before the cut. Only refresh persistence state here.
    pub(crate) fn capture_group(&mut self, global: &Global) -> bool {
        let ready = self.prepare_group(global, &hybrid_game::level::inline_fork);
        if ready {
            self.level.chunks.capture_group();
        }
        ready
    }

    /// [`ServerWorld::capture_group`] whose chunk records are encoded in the background
    /// ([`hybrid_world::chunks::Chunks::begin_group`]); `false` if nothing was captured,
    /// as no point in time exists for this world now.
    /// The block entities and entities are serialized on `compute`'s threads.
    pub(crate) fn begin_group(&mut self, global: &Global, compute: &Compute) -> bool {
        let fork = |n: usize, job: &(dyn Fn(usize) + Sync)| compute.for_each(n, job);
        let ready = self.prepare_group(global, &fork);
        if ready {
            self.level.chunks.begin_group(&fork);
        }
        ready
    }

    /// The players' checkpoints and the live state written into the chunks of a joint cut.
    fn prepare_group(&mut self, global: &Global, fork: &Fork<'_>) -> bool {
        for (id, _) in self.level.entities.all_players() {
            // One player that cannot be saved does not keep the others from it.
            self.players.checkpoint(&self.level, global, id);
        }
        self.level.save_cut(fork);
        // Pending chunks keep their disk entities. Wait for the normal load before
        // committing, or a stack moved into such a chunk would be missing. Not for one that
        // cannot be read, nor for ever: that would cost every other change.
        if global
            .world
            .level
            .writer()
            .journal()
            .is_some_and(|j| j.overdue())
        {
            return true;
        }
        let store = &self.level.entities.store;
        let sections = store.sections();
        if sections.chunks().any(|(x, z)| {
            let pos = hybrid_base::ChunkPos::new(x, z);
            !self.level.entities_loaded(pos)
                && !self.level.chunks.blocked_by_refusal(pos)
                && sections.in_chunk(x, z).any(|id| {
                    store
                        .get(id)
                        .is_some_and(|e| e.kind() != hybrid_data::entity::ids::PLAYER)
                })
        }) {
            return false;
        }
        true
    }

    pub(crate) fn occupied(&self) -> bool {
        self.level.entities.all_players().next().is_some()
            || !self.plugin_tickets.requests.is_empty()
            || !self.spawn_waiting.is_empty()
            || !self.spawn_prepared.is_empty()
            || !self.travel_areas.is_empty()
            || !self.entity_arrivals.is_empty()
            || !self.gateway_waits.is_empty()
    }
}

/// What a world tick gets besides its world.
pub struct TickContext<'a> {
    /// The world being ticked.
    pub world: WorldId,
    /// The server tick count.
    pub tick: u64,
    /// The game time when the server tick began, before the overworld advances it: the
    /// players' packets of every world run on it, as Vanilla handles them between ticks. The
    /// other worlds' levels already run on the advanced time while the overworld ticks.
    pub packet_time: i64,
    /// Whether game elements run this tick (`false` while frozen).
    pub runs_normally: bool,
    /// When the tick should end (clock nanoseconds); autosave uses the time left.
    pub deadline: u64,
    /// The compute pool for parallel phases.
    pub compute: &'a Compute,
    /// Server-wide state.
    pub global: &'a Global,
    /// The server's handle and operator tools.
    pub frame: &'a std::sync::Arc<crate::frame::Frame>,
    /// The other worlds, when they are accessible right now (sequential mode).
    others: Option<&'a idle::IdleWorlds<'a>>,
    /// Cross-world work that runs after the world phase.
    outbox: &'a mut Vec<(WorldId, WorldTask)>,
}

impl fmt::Debug for TickContext<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TickContext")
            .field("world", &self.world)
            .field("tick", &self.tick)
            .field("immediate", &self.others.is_some())
            .finish_non_exhaustive()
    }
}

impl<'a> TickContext<'a> {
    #[allow(
        clippy::too_many_arguments,
        reason = "the tick's parameters as the server sends them"
    )]
    pub(crate) fn new(
        world: WorldId,
        tick: u64,
        packet_time: i64,
        runs_normally: bool,
        deadline: u64,
        compute: &'a Compute,
        global: &'a Global,
        frame: &'a std::sync::Arc<crate::frame::Frame>,
        outbox: &'a mut Vec<(WorldId, WorldTask)>,
    ) -> Self {
        TickContext {
            world,
            tick,
            packet_time,
            runs_normally,
            deadline,
            compute,
            global,
            frame,
            others: None,
            outbox,
        }
    }

    /// The game time the worlds run on once the overworld advanced it this tick (`tickTime`
    /// while the game runs normally), whether or not it got there yet.
    pub(crate) fn level_time(&self) -> i64 {
        self.packet_time + i64::from(self.runs_normally)
    }

    /// Gives the context direct access to the other worlds (sequential mode), which plugin
    /// calls of this thread reach as well, one use at a time.
    pub(crate) fn with_others(mut self, others: &'a idle::IdleWorlds<'a>) -> Self {
        self.others = Some(others);
        self
    }

    /// Runs `f` with the levels of the other worlds by world index, each lent for one access
    /// at a time, when they are at hand (sequential mode); with none otherwise. They run on
    /// the overworld's time (`DerivedLevelData`), also those that tick after this one.
    pub(crate) fn with_other_levels<R>(
        &self,
        f: impl FnOnce(hybrid_command_exec::OtherLevels<'_>) -> R,
    ) -> R {
        match self.others {
            Some(others) => f(hybrid_command_exec::OtherLevels::new(&LentOthers(
                others,
                self.global,
            ))),
            None => f(hybrid_command_exec::OtherLevels::none()),
        }
    }

    /// The other worlds' levels lent to this world's command blocks while `f` runs, one
    /// command at a time ([`hybrid_command_exec::LentLevels`]).
    pub(crate) fn lend_other_levels<R>(
        &self,
        lent: &hybrid_command_exec::LentLevels,
        f: impl FnOnce() -> R,
    ) -> R {
        match self.others {
            Some(others) => lent.with(&LentOthers(others, self.global), f),
            None => f(),
        }
    }

    /// Runs `f` on each other world when they are at hand (sequential mode).
    pub(crate) fn each_other_world(&self, f: impl FnMut(&mut ServerWorld)) {
        if let Some(others) = self.others {
            others.each(f);
        }
    }

    /// Runs `op` on another world after the world phase of this tick, in both modes: for what
    /// Vanilla does after every level ticked (the players' connection tick).
    pub fn after_world_phase(
        &mut self,
        target: WorldId,
        op: impl FnOnce(&mut ServerWorld) + Send + 'static,
    ) {
        self.outbox.push((target, Box::new(op)));
    }

    /// Runs `op` on another world: immediately when that world is accessible (sequential
    /// mode, exact Vanilla order), otherwise after the world phase of this tick, before the
    /// target's next tick (parallel mode). This is the one hand-off primitive: entities and
    /// players changing worlds are moved by such an operation into the target's inbox.
    pub fn in_world(
        &mut self,
        target: WorldId,
        op: impl FnOnce(&mut ServerWorld) + Send + 'static,
    ) {
        let mut op = Some(op);
        if let Some(others) = self.others {
            let time = self.global.world.level.game_time();
            others.with(target.index(), |world| {
                // All worlds read the overworld's time (`DerivedLevelData`): a world that
                // ticks after this one this tick already runs on it.
                world.level.set_game_time(time);
                if let Some(op) = op.take() {
                    op(world);
                }
            });
        }
        if let Some(op) = op {
            self.outbox.push((target, Box::new(op)));
        }
    }
}

/// The other worlds' levels as commands, command blocks and the console reach them: each lent
/// for one access at a time, on the overworld's time.
pub(crate) struct LentOthers<'i, 'a>(pub(crate) &'i idle::IdleWorlds<'a>, pub(crate) &'i Global);

impl hybrid_command_exec::LevelSource for LentOthers<'_, '_> {
    fn with_levels(&self, f: &mut dyn FnMut(hybrid_command_exec::OtherLevels<'_>)) {
        f(hybrid_command_exec::OtherLevels::new(self));
    }
}

impl hybrid_command_exec::LevelSlots for LentOthers<'_, '_> {
    fn has(&self, index: usize) -> bool {
        self.0.has(index)
    }

    fn level(&self, index: usize) -> Option<std::cell::RefMut<'_, Level>> {
        self.0.level(index, self.1.world.level.game_time())
    }

    fn world_count(&self) -> usize {
        self.0.len()
    }
}

/// The counters of the world access rules (`docs/architecture/world-access.md`).
#[derive(Clone, Copy, Debug, Default)]
struct RuleCounters {
    /// The world tick of the counters.
    at: u64,
    sync_loads: hybrid_world::chunks::SyncLoads,
    deferred_actions: u64,
}
