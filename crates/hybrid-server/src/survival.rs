//! Survival in a world: weather and game time, the players' survival tick, their moves, death
//! and respawn, lightning, and the delivery of what the survival logic sends to other players.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_data::names;
use std::sync::Arc;

use hybrid_base::hash::FxHashMap;
use hybrid_base::random::LegacyRandom;
use hybrid_base::{BlockPos, ChunkPos, Vec3};
use hybrid_chunk::HeightmapKind;
use hybrid_data::block::BlockState;
use hybrid_game::block::Climate;
use hybrid_game::entities::Entities;
use hybrid_game::level::{Level, WorldValues};
use hybrid_game::survival::{
    self, BlockAccess, Difficulty, Effect, Env, LevelWeather, Rule, WeatherPacket,
};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::compress::Codec;
use hybrid_protocol::frame::encode_frame;

use hybrid_protocol::packets::play::clientbound::{ClockUpdate, GameEvent, SetTime};
use hybrid_protocol::tap::BatchMark;
use hybrid_protocol::text::Component;
use hybrid_world::chunks::Chunks;
use hybrid_world::entity::EntityId;

use crate::compute::Compute;
use crate::global::Global;
use crate::level::LevelState;

mod deliver;
mod kills;
mod player_ticks;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use deliver::*;
pub(crate) use hybrid_command_exec::world_sync::{
    self, broadcast_time, change_difficulty, clock_update, full_time_sync, thunder_bits,
    weather_code,
};
pub(crate) use player_ticks::PortalRequests;

/// Block access of a world's loaded chunks.
pub(crate) struct WorldBlocks<'a>(pub(crate) &'a Chunks);

impl BlockAccess for WorldBlocks<'_> {
    #[inline]
    fn block_state(&self, pos: BlockPos) -> Option<BlockState> {
        self.0.block(pos).map(BlockState)
    }

    #[inline]
    fn stamp(&self) -> Option<u64> {
        Some(self.0.change_epoch())
    }

    fn block_states_in(&self, min: BlockPos, max: BlockPos, f: &mut dyn FnMut(Option<BlockState>)) {
        self.0.blocks_in(min, max, |state| f(state.map(BlockState)));
    }
}

/// The survival state of one world.
pub(crate) struct WorldSurvival {
    pub(crate) weather: LevelWeather,
    /// `canHaveWeather` ([`crate::dimensions::Dimensions::can_have_weather`]).
    can_have_weather: bool,
    /// Its ticks move the weather timers: in a world with its own weather or of the default
    /// world (Vanilla). Extra worlds that share it only follow, so it does not run faster with
    /// each of them.
    moves_weather: bool,
    /// The overworld advances the game time.
    ticks_time: bool,
    /// The game time this world's tick runs on, while it ticks after the overworld advanced it
    /// ([`crate::world::TickContext::level_time`]): with the worlds ticking in parallel the
    /// shared time may not be advanced yet when this world reads it. `None`: the shared time.
    pub(crate) tick_time: Option<i64>,
    pub(crate) effects: Vec<Effect>,
    /// How many of [`Self::effects`] are settled ([`Self::settle`]).
    settled: usize,
    /// Game events of the delivered effects, posted by the world (`ServerWorld`) to its
    /// listeners.
    pub(crate) game_events: Vec<PendingGameEvent>,
    weather_out: Vec<WeatherPacket>,
    /// The world's biomes for `isRainingAt`, shared with the level.
    climate: Option<Arc<Climate>>,
    pub(crate) min_y: i32,
    /// Paper's void damage of the world (a copy of the level's, set with it).
    pub(crate) void_damage: hybrid_game::level::VoidDamage,
    /// The level's `invulnerable_heal_exhaustion` (a copy, set with the world's rules).
    pub(crate) invulnerable_heal_exhaustion: bool,
    /// `logicalHeight` of the dimension type.
    pub(crate) logical_height: i32,
    /// The world's entity tracker (its `seen_by` are the receivers of tracking effects).
    pub(crate) tracker: Box<dyn hybrid_world::tracking::EntityTracker>,
    /// Tracking range of players in blocks.
    player_range: i32,
    /// Player rows by chunk, rebuilt when effects are delivered.
    grid: FxHashMap<ChunkPos, Vec<u32>>,
    /// The players by row while effects are delivered.
    receivers: Vec<Receiver>,
    scratch: Vec<EntityId>,
    /// Dead players whose trackers got Paper's untrack event at the death
    /// ([`crate::world::untrack_viewers`]): the tracker's later removal of them fires none.
    pub(crate) untracked_dead: Vec<EntityId>,
    /// The players of a tick (reused).
    ticking: Vec<EntityId>,
    /// What the players' ticks ask of the blocks, worked out ahead on the tick phase threads
    /// (by player row; empty with one thread).
    ahead: Vec<hybrid_game::survival::PlayerAhead>,
    /// The delivered packets per receiver.
    outgoing: Outgoing,
    /// Tracking effects of entities the tracker has not paired yet (added since it ran):
    /// delivered once it paired them ([`WorldSurvival::deliver_later`]).
    later: Vec<Effect>,
    /// The compute pool for the parallel delivery to crowds (set by the world's tick).
    pub(crate) compute: Option<Compute>,
    /// What holds a player's place while plugins see the world from its tick (kept while
    /// plugins listen to damage events).
    lend_spares: Option<survival::LendSpares>,
    /// The world's dimension key (the plugins' hooks and the advancement checks of a kill,
    /// [`kills::award_now`]).
    dimension: String,
}

/// Receivers from which effects are delivered in parallel parts (fewer: on the tick thread).
const PARALLEL_RECEIVERS: usize = 256;
/// Pairs (effect, receiver) from which a delivery runs in parallel parts: below, splitting
/// costs more than it saves.
const PARALLEL_PAIRS: usize = 128 * 1024;
/// Receivers per part of a parallel delivery at least.
const RECEIVERS_PER_PART: usize = 128;

/// Whom a packet effect of a parallel delivery reaches (see [`WorldSurvival::deliver`]).
#[derive(Clone, Copy, Debug)]
enum Reach {
    /// The players tracking an entity (and the entity itself): the sorted rows
    /// `rows[start..end]` of the delivery.
    Tracking { start: usize, end: usize },
    /// The players within `range` of `pos` but `except`.
    Nearby {
        pos: Vec3,
        range: f64,
        except: Option<EntityId>,
    },
    /// The player in `row`.
    Row(u32),
}

/// A player as a receiver of delivered effects.
#[derive(Clone, Copy, Debug)]
struct Receiver {
    /// Its view (`entity` is the player).
    view: hybrid_world::tracking::Viewer,
    /// Its position; `None` if it has no entity.
    pos: Option<Vec3>,
}

/// The packets of one delivery, queued per receiver as one batch: each packet is framed
/// (and compressed) once and its frame copied to the batches of its receivers, so a crowd
/// costs one queue entry per receiver instead of one per packet and receiver.
#[derive(Debug, Default)]
struct Outgoing {
    threshold: Option<usize>,
    codec: Codec,
    /// The frame of the packet being delivered (empty: it could not be framed).
    frame: Vec<u8>,
    /// Frames by player row.
    batches: Vec<Vec<u8>>,
    /// The frames of a parallel delivery.
    arena: Vec<u8>,
    /// Rows with frames, in the order they got their first one.
    rows: Vec<u32>,
}

impl Outgoing {
    /// Starts a delivery to the players of `entities`.
    fn begin(&mut self, entities: &Entities) {
        self.threshold = entities
            .all_players()
            .next()
            .and_then(|(_, player)| player.connection.sink.frame_threshold());
        if self.batches.len() < entities.player_count() {
            self.batches.resize_with(entities.player_count(), Vec::new);
        }
    }

    /// Frames the packet that the next [`Outgoing::send`] calls deliver.
    fn packet(&mut self, packet: &SharedPacket) {
        self.frame.clear();
        if encode_frame(
            packet.body(),
            self.threshold,
            &mut self.codec,
            &mut self.frame,
        )
        .is_err()
        {
            self.frame.clear();
        }
    }

    /// Queues the current packet for the player `id`.
    fn send(&mut self, entities: &Entities, id: EntityId, packet: &Arc<SharedPacket>) {
        if let Some(row) = entities.player_row(id) {
            self.send_row(entities, row, packet);
        }
    }

    /// Queues the current packet for the player in `row`.
    fn send_row(&mut self, entities: &Entities, row: u32, packet: &Arc<SharedPacket>) {
        match self.batches.get_mut(row as usize) {
            Some(batch) if !self.frame.is_empty() => {
                if batch.is_empty() {
                    self.rows.push(row);
                }
                batch.extend_from_slice(&self.frame);
            }
            _ => {
                // Not framed: queue it on its own after what is batched for the player.
                self.flush_row(entities, row);
                if let Some(player) = entities.player_at_row(row) {
                    player.connection.sink.send_shared(packet);
                }
            }
        }
    }

    fn flush_row(&mut self, entities: &Entities, row: u32) {
        let Some(batch) = self.batches.get_mut(row as usize) else {
            return;
        };
        if batch.is_empty() {
            return;
        }
        let frames = std::mem::take(batch);
        if let Some(player) = entities.player_at_row(row) {
            player
                .connection
                .sink
                .send_batch(frames, self.threshold, BatchMark::UNKNOWN);
        }
        self.rows.retain(|&r| r != row);
    }

    /// Queues the batches: before anything else is sent to the players and at the end.
    fn flush(&mut self, entities: &Entities) {
        for row in self.rows.drain(..) {
            let Some(batch) = self.batches.get_mut(row as usize) else {
                continue;
            };
            let frames = std::mem::take(batch);
            if let Some(player) = entities.player_at_row(row) {
                player
                    .connection
                    .sink
                    .send_batch(frames, self.threshold, BatchMark::UNKNOWN);
            }
        }
    }
}

/// `Level.isRainingAt` without the sky light test (the heightmap test covers it outside of
/// caves and under transparent blocks).
pub(crate) fn raining_at(
    chunks: &Chunks,
    climate: Option<&Climate>,
    weather: &LevelWeather,
    pos: BlockPos,
) -> bool {
    if !weather.is_raining() {
        return false;
    }
    let Some(chunk) = chunks.chunk(pos.chunk()) else {
        return false;
    };
    let Some(heights) = chunk.chunk.heightmaps().get(HeightmapKind::MotionBlocking) else {
        return false;
    };
    let top = heights.get((pos.x & 15) as u32, (pos.z & 15) as u32) as i32 + chunk.chunk.min_y();
    if top > pos.y {
        return false;
    }
    let Some(climate) = climate else {
        return true;
    };
    let biome = hybrid_game::level::stored_biome(&chunk.chunk, pos);
    let data = climate.biomes.get(biome);
    data.has_precipitation && data.warm_enough_to_rain(pos.x, pos.y, pos.z, climate.sea_level)
}

fn chunk_of(pos: Vec3) -> ChunkPos {
    ChunkPos::new(
        hybrid_base::math::floor(pos.x) >> 4,
        hybrid_base::math::floor(pos.z) >> 4,
    )
}

/// `Difficulty` of `server.properties`.
pub(crate) fn difficulty(d: hybrid_config::Difficulty) -> Difficulty {
    match d {
        hybrid_config::Difficulty::Peaceful => Difficulty::Peaceful,
        hybrid_config::Difficulty::Easy => Difficulty::Easy,
        hybrid_config::Difficulty::Normal => Difficulty::Normal,
        hybrid_config::Difficulty::Hard => Difficulty::Hard,
    }
}

/// `forceGameTimeSynchronization`: the game time without clocks.
pub(crate) fn game_time_sync(game_time: i64) -> SetTime {
    SetTime {
        game_time,
        clocks: Vec::<ClockUpdate>::new(),
    }
}

impl WorldSurvival {
    /// The levels at full rain and thunder of the shared weather (`setRainLevel`,
    /// `setThunderLevel`), as the parity harness starts a scenario.
    #[cfg(feature = "test-support")]
    pub(crate) fn set_full_weather(&mut self, values: &WorldValues) {
        if self.can_have_weather {
            let w = LevelWeather::prepare(&values.weather());
            self.weather = LevelWeather {
                o_rain_level: w.rain_level,
                o_thunder_level: w.thunder_level,
                ..w
            };
        }
    }

    pub(crate) fn new(
        dimension: &str,
        (can_have_weather, moves_weather): (bool, bool),
        values: &WorldValues,
        (min_y, _height): (i32, u32),
        logical_height: i32,
        tracker: Box<dyn hybrid_world::tracking::EntityTracker>,
        climate: Option<Climate>,
    ) -> WorldSurvival {
        let overworld = dimension == names::dimension::OVERWORLD;
        WorldSurvival {
            weather: if can_have_weather {
                LevelWeather::prepare(&values.weather())
            } else {
                LevelWeather::default()
            },
            can_have_weather,
            moves_weather,
            ticks_time: overworld,
            dimension: dimension.to_owned(),
            tick_time: None,
            effects: Vec::new(),
            settled: 0,
            game_events: Vec::new(),
            weather_out: Vec::new(),
            climate: climate.map(Arc::new),
            min_y,
            void_damage: hybrid_game::level::VoidDamage::default(),
            invulnerable_heal_exhaustion: true,
            logical_height,
            player_range: tracker.range(hybrid_data::entity::ids::PLAYER).max(0),
            tracker,
            grid: FxHashMap::default(),
            receivers: Vec::new(),
            scratch: Vec::new(),
            untracked_dead: Vec::new(),
            ticking: Vec::new(),
            ahead: Vec::new(),
            outgoing: Outgoing::default(),
            later: Vec::new(),
            compute: None,
            lend_spares: None,
        }
    }

    /// The world's biomes, shared with the level.
    pub(crate) fn climate(&self) -> Option<&Arc<Climate>> {
        self.climate.as_ref()
    }

    /// The weather packets for a player entering this world.
    pub(crate) fn join_weather(&self) -> Vec<GameEvent> {
        self.weather.join_packets()
    }

    /// `advanceWeatherCycle` and `tickTime`, at the start of the world tick when it runs.
    /// Every world that can have weather advances its timers with its own level random; those
    /// of the default world share theirs in Vanilla (and advance them in its level order when
    /// the dimensions tick one after another).
    pub(crate) fn tick_level(
        &mut self,
        world: &mut hybrid_game::level::Level,
        global: &Global,
        dimension: &str,
    ) {
        let values = Arc::clone(&world.values);
        let (entities, _, random) = world.entity_parts();
        let advance = self.moves_weather && values.rules.bool(Rule::ADVANCE_WEATHER);
        self.weather_out.clear();
        if self.can_have_weather {
            if advance
                && global
                    .plugin
                    .plugins
                    .wants(hybrid_abi::events::event::WEATHER_CHANGE)
            {
                weather_change_event(global, &values, dimension, random);
                let mut data = values.weather();
                self.weather
                    .advance(Some(&mut data), false, random, &mut self.weather_out);
            } else {
                let mut data = values.weather();
                self.weather
                    .advance(Some(&mut data), advance, random, &mut self.weather_out);
            }
        } else {
            self.weather
                .advance(None, advance, random, &mut self.weather_out);
        }
        let own_weather = if self.weather_out.is_empty() {
            None
        } else {
            global.roster.players.own_weather_players()
        };
        for packet in self.weather_out.drain(..) {
            match packet {
                WeatherPacket::World(event) => {
                    let shared = SharedPacket::of(&event);
                    for (id, p) in entities.all_players() {
                        if let Some(own) = &own_weather
                            && entities
                                .store
                                .get(id)
                                .is_some_and(|e| own.contains(&crate::player_list::Uuid(e.uuid())))
                        {
                            continue;
                        }
                        p.connection.sink.send_shared(&shared);
                    }
                }
                WeatherPacket::All(event) => {
                    let world = global.world.dimensions.world(dimension).unwrap_or_default();
                    global.roster.players.broadcast_weather(
                        &event,
                        world_sync::sharing(&global.world, world, WorldValues::same_weather),
                    );
                }
            }
        }
        if self.ticks_time {
            global
                .world
                .level
                .game_time
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// The survival `Env` over this world's state; `random` is the level random
    /// ([`hybrid_game::level::Level::lend_random`] while the level is borrowed).
    #[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
    pub(crate) fn env<'a>(
        &'a mut self,
        data: Option<&'a hybrid_gamedata::GameData>,
        seeds: &'a hybrid_game::seeds::Seeds,
        random: &'a mut LegacyRandom,
        level: &'a LevelState,
        values: &'a WorldValues,
        blocks: &'a dyn BlockAccess,
        raining_at: &'a dyn Fn(BlockPos) -> bool,
        dimension: &'a str,
        enter_gateway: &'a mut dyn FnMut(BlockPos) -> bool,
        hooks: &'a dyn hybrid_game::hooks::GameHooks,
        display_name: &'a dyn Fn(&str, u128) -> Component,
        entity_team: &'a dyn Fn(&str) -> Option<hybrid_game::scoreboard::TeamFacts>,
    ) -> Env<'a> {
        Env {
            types: &level.damage_types,
            data,
            level: None,
            seeds,
            facts: &level.block_facts,
            blocks,
            rules: &values.rules,
            difficulty: values.difficulty(),
            game_time: self.tick_time.unwrap_or_else(|| level.game_time()),
            min_y: self.min_y,
            logical_height: self.logical_height,
            dimension,
            raining_at,
            border: None,
            void_damage: self.void_damage,
            invulnerable_heal_exhaustion: self.invulnerable_heal_exhaustion,
            enter_gateway,
            random,
            out: &mut self.effects,
            hooks,
            hook_world: hybrid_game::hooks::HookWorld::NONE,
            display_name,
            entity_team,
            ahead: &[],
            lend: None,
        }
    }

    /// The accepted moves of every player: jump exhaustion, fall damage and movement
    /// exhaustion (`handleMovePlayer`).
    pub(crate) fn moves(
        &mut self,
        world: &mut hybrid_game::level::Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
    ) {
        let mut ids = std::mem::take(&mut self.ticking);
        ids.clear();
        ids.extend(
            world
                .entities
                .all_players()
                .filter(|(_, d)| !d.connection.movement.moves.is_empty())
                .map(|(id, _)| id),
        );
        if ids.is_empty() {
            // Nobody moved (a world without players): nothing to lend.
            self.ticking = ids;
            self.deliver(world, global, frame);
            return;
        }
        let level = &global.world.level;
        let values = std::sync::Arc::clone(&world.values);
        let mut random = world.lend_random();
        // The entities are lent to the moves: the plugins' damage events (fall damage) see
        // the world.
        let mut ents = std::mem::take(&mut world.entities);
        let mut gone = false;
        {
            let world: &hybrid_game::level::Level = world;
            let chunks = &world.chunks;
            let blocks = WorldBlocks(chunks);
            let (weather, climate) = (self.weather, self.climate.clone());
            let raining = |pos| raining_at(chunks, climate.as_deref(), &weather, pos);
            let mut no_gateway = |_| false;
            let hooks = crate::plugins::hooks(global, dimension);
            let names =
                |name: &str, uuid| crate::scoreboard::display_name(&global.parts(), name, uuid);
            let teams = |holder: &str| crate::scoreboard::entity_team(&global.parts(), holder);
            let mut spares = self.lend_spares.take();
            let mut lend = survival::PlayerLend::new(
                world.game_data(),
                Some(world),
                &mut ents,
                &hooks,
                &mut spares,
            );
            {
                let mut env = self.env(
                    world.game_data(),
                    &world.seeds,
                    &mut random,
                    level,
                    &values,
                    &blocks,
                    &raining,
                    dimension,
                    &mut no_gateway,
                    &hooks,
                    &names,
                    &teams,
                );
                env.level = Some(world);
                env.lend = Some(&mut lend);
                // The moves run on their packets' time (the level's, see
                // `TickContext::packet_time`).
                env.game_time = world.game_time();
                for &id in &ids {
                    gone |= survival::with_player(&mut env, id, survival::apply_moves).is_none();
                }
            }
            self.lend_spares = spares;
        }
        if gone {
            let (store, kinds) = ents.split_kinds();
            for (id, data) in kinds.players.iter_mut() {
                if !store.contains(id) {
                    data.connection.movement.moves.clear();
                }
            }
        }
        self.ticking = ids;
        world.entities = ents;
        world.restore_random(random);
        self.deliver(world, global, frame);
    }

    /// Kills a player (`/kill`) and delivers the effects at once.
    pub(crate) fn kill(
        world: &mut Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
        id: EntityId,
    ) -> bool {
        Self::on_player(
            world,
            global,
            frame,
            dimension,
            id,
            // `/kill`: `hurtServer(genericKill, Float.MAX_VALUE)`.
            |uuid| {
                let source = hybrid_game::survival::DamageSource::of(
                    global.world.level.damage_types.generic_kill,
                );
                survival::PlayerHurt::new(
                    uuid,
                    source,
                    f32::MAX,
                    (None, None),
                    hybrid_game::survival::SourceNames::default(),
                )
            },
        )
    }

    /// A plugin's `setHealth(0)` of a player: `die(generic)` at once, without a hurt.
    pub(crate) fn die(
        world: &mut Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
        id: EntityId,
    ) -> bool {
        let generic = global.world.level.damage_types.generic;
        let source = hybrid_game::survival::DamageSource::of(generic);
        if let Some(p) = world.entities.player_mut(id) {
            if p.survival.is_dead_or_dying() {
                return false;
            }
            p.survival.health = 0.0;
        }
        Self::on_player(world, global, frame, dimension, id, |uuid| {
            survival::PlayerHurt::die(uuid, source)
        })
    }

    /// Hurts a player (`/damage`, `hurtServer`) and delivers the effects at once.
    pub(crate) fn hurt(
        world: &mut Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
        id: EntityId,
        source: hybrid_game::survival::DamageSource,
        amount: f32,
    ) -> bool {
        let uuid_of = |id: Option<EntityId>| {
            id.and_then(|i| world.entities.store.get(i))
                .map(|e| e.uuid())
        };
        // The causing and direct entities for the plugins' damage and death events.
        let attackers = if global
            .plugin
            .plugins
            .wants(hybrid_abi::events::event::ENTITY_DAMAGE)
            || global
                .plugin
                .plugins
                .wants(hybrid_abi::events::event::PLAYER_DEATH)
        {
            (uuid_of(source.cause), uuid_of(source.direct))
        } else {
            (None, None)
        };
        Self::on_player(world, global, frame, dimension, id, |uuid| {
            let names = hybrid_game::survival::SourceNames::default();
            survival::PlayerHurt::new(uuid, source, amount, attackers, names)
        })
    }

    /// Runs `f` on the entities of a level with a survival environment and a mob context
    /// outside the tick (commands acting on any entity); delivers the effects, applies the
    /// world changes that need only the level and removes the discarded entities.
    pub(crate) fn with_entities<R>(
        level: &mut hybrid_game::level::Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
        f: impl FnOnce(
            &hybrid_game::level::Level,
            &mut Entities,
            &mut Env<'_>,
            &mut hybrid_game::mob::MobContext,
        ) -> R,
    ) -> R {
        let state = &global.world.level;
        let values = std::sync::Arc::clone(&level.values);
        // The level random, as in the world's tick (`level.random` of Vanilla).
        let mut random = level.lend_random();
        // The level's context and effect list, kept with their capacity between uses.
        let mut session = level.lend_session();
        let hybrid_game::level::EntitySession { cx, out } = &mut *session;
        let mut ents = level.lend_entities();
        let r = {
            let level: &hybrid_game::level::Level = level;
            let blocks = WorldBlocks(&level.chunks);
            let raining = |_| false;
            let mut no_gateway = |_| false;
            // The hooks the level keeps, else those of its dimension.
            let fallback;
            let hooks: &dyn hybrid_game::hooks::GameHooks = if let Some(hooks) = level.hooks() {
                &**hooks
            } else {
                fallback = crate::plugins::hooks(global, dimension);
                &fallback
            };
            let names =
                |name: &str, uuid| crate::scoreboard::display_name(&global.parts(), name, uuid);
            let teams = |holder: &str| crate::scoreboard::entity_team(&global.parts(), holder);
            let mut env = Env {
                data: level.game_data(),
                level: Some(level),
                seeds: &level.seeds,
                hooks,
                // The entities are lent to `f`: plugins read only the level's blocks here
                // (a command's dismount: the exit event and the teleport).
                hook_world: hybrid_game::hooks::HookWorld {
                    level: Some(level),
                    entities: None,
                    player: None,
                    attributes: None,
                    held: None,
                },
                display_name: &names,
                entity_team: &teams,
                types: &state.damage_types,
                facts: &state.block_facts,
                blocks: &blocks,
                rules: &values.rules,
                // The level's own (the server's, kept in sync every tick).
                difficulty: level.settings.difficulty,
                // The level's time, not the shared one another world may be advancing.
                game_time: level.game_time(),
                min_y: level.min_y(),
                logical_height: global.world.dimensions.logical_height_of(dimension),
                dimension,
                raining_at: &raining,
                border: None,
                void_damage: level.settings.void_damage,
                invulnerable_heal_exhaustion: level.settings.invulnerable_heal_exhaustion,
                enter_gateway: &mut no_gateway,
                random: &mut random,
                out,
                ahead: &[],
                lend: None,
            };
            f(level, &mut ents, &mut env, cx)
        };
        level.return_entities(ents);
        level.restore_random(random);
        for action in cx.actions.drain(..) {
            use hybrid_game::mob::WorldAction;
            match action {
                // The entities an explosion hurts take the damage in the world's next tick.
                WorldAction::Explode(_) | WorldAction::ExplodeWith { .. } => {
                    action.explode(level, &values.rules);
                }
                WorldAction::Level(action) => action.apply(level),
                WorldAction::ConvertTeam { from, to, leave } => {
                    crate::scoreboard::convert_team(&global.parts(), from, to, leave);
                }
                other => {
                    let applied = other.apply_to_level(level);
                    debug_assert!(applied, "world action dropped outside the tick: {other:?}");
                }
            }
        }
        // With the causes the hurt gave (an armor stand's kill: `DEATH`).
        level.despawn_removed(cx);
        // The End fight is the world's: it takes these before its next tick.
        level.output().dragon_events.append(&mut cx.dragon_events);
        // Most uses that only look (the filters of a hit) leave no effect.
        if !out.is_empty() {
            // To the trackers with the world's next delivery.
            level.tracking_effects.extend(out.extract_if(.., |e| {
                matches!(
                    e,
                    Effect::Tracking { .. } | Effect::Damage { .. } | Effect::TrackingAt { .. }
                )
            }));
            kills::award_now(level, global, frame, dimension, out);
            let seeds = level.seeds.clone();
            let deliver = |level: &mut Level, part: &[Effect]| {
                if part.iter().all(|e| matches!(e, Effect::GameEvent { .. })) {
                    return;
                }
                let mut random = level.lend_random();
                level.with_spawn_world(|entities, level, network_ids| {
                    deliver_simple(
                        &seeds,
                        part,
                        entities,
                        level,
                        network_ids,
                        &mut random,
                        global,
                        frame,
                    );
                });
                level.restore_random(random);
            };
            kills::spawn_with_deaths(level, global, frame, dimension, out, deliver);
            for effect in out.iter() {
                if let Effect::GameEvent {
                    event,
                    pos,
                    context,
                } = effect
                {
                    level.game_event(*event, *pos, *context);
                }
            }
        }
        level.post_dismounts();
        level.return_session(session);
        r
    }

    /// Hurts a player outside the tick. Lend the level alongside the entities so damage
    /// and death handlers can read the world's current view and simulation distances.
    fn on_player(
        world: &mut Level,
        global: &Global,
        frame: &Arc<crate::frame::Frame>,
        dimension: &str,
        id: EntityId,
        hurt: impl FnOnce(u128) -> survival::PlayerHurt,
    ) -> bool {
        let Some(uuid) = world.entities.store.get(id).map(|e| e.uuid()) else {
            return false;
        };
        let mut hurt = hurt(uuid);
        let mut random = world.lend_random();
        let level = &global.world.level;
        let values = std::sync::Arc::clone(&world.values);
        let mut out = Vec::new();
        let raining = |_| false;
        let mut no_gateway = |_| false;
        let fallback;
        let installed = world.hooks().cloned();
        let hooks: &dyn hybrid_game::hooks::GameHooks = if let Some(hooks) = &installed {
            &**hooks
        } else {
            fallback = crate::plugins::hooks(global, dimension);
            &fallback
        };
        let names = |name: &str, uuid| crate::scoreboard::display_name(&global.parts(), name, uuid);
        let teams = |holder: &str| crate::scoreboard::entity_team(&global.parts(), holder);
        let game = global.world.game();
        let mut spares = None;
        let mut named = false;
        let done = loop {
            let mut entities = std::mem::take(&mut world.entities);
            let blocks = WorldBlocks(&world.chunks);
            let mut env = Env {
                data: Some(&*game),
                level: Some(world),
                seeds: &world.seeds,
                hooks,
                hook_world: hybrid_game::hooks::HookWorld::NONE,
                display_name: &names,
                entity_team: &teams,
                types: &level.damage_types,
                facts: &level.block_facts,
                blocks: &blocks,
                rules: &values.rules,
                difficulty: values.difficulty(),
                // The entities' level time, not the shared one another world may be advancing.
                game_time: entities.game_time,
                min_y: 0,
                logical_height: global.world.dimensions.logical_height_of(dimension),
                dimension,
                raining_at: &raining,
                border: None,
                void_damage: hybrid_game::level::VoidDamage::default(),
                invulnerable_heal_exhaustion: true,
                enter_gateway: &mut no_gateway,
                random: &mut random,
                out: &mut out,
                ahead: &[],
                lend: None,
            };
            if !std::mem::replace(&mut named, true) {
                let source = *hurt.source();
                hurt.set_names(hybrid_game::mob::source_names(&entities, &env, &source));
            }
            let step = hybrid_game::mob::step_player_hurt(
                world,
                &mut entities,
                &mut env,
                &mut spares,
                id,
                &mut hurt,
            );
            world.entities = entities;
            match step {
                Some(None) => {
                    world.restore_random(random);
                    hurt.ask(
                        hooks,
                        &level.damage_types,
                        hybrid_game::hooks::DamageWorld::Level(world),
                    );
                    random = world.lend_random();
                    if world
                        .entities
                        .store
                        .get(id)
                        .is_none_or(|e| e.uuid() != uuid)
                    {
                        break Some(false);
                    }
                }
                other => break other.flatten(),
            }
        };
        if done.is_some() {
            // The kills' rewards may draw from the level random.
            world.restore_random(random);
            kills::award_now(world, global, frame, dimension, &mut out);
            let deliver = |world: &mut Level, part: &[Effect]| {
                let mut random = world.lend_random();
                deliver_simple(
                    &world.seeds,
                    part,
                    &mut world.entities,
                    None,
                    &global.roster.network_ids,
                    &mut random,
                    global,
                    frame,
                );
                world.restore_random(random);
            };
            kills::spawn_with_deaths(world, global, frame, dimension, &mut out, deliver);
            random = world.lend_random();
        }
        world.restore_random(random);
        for effect in out {
            if let Effect::GameEvent {
                event,
                pos,
                context,
            } = effect
            {
                world.game_event(event, pos, context);
            }
        }
        done.unwrap_or(false)
    }
}

/// A game event for the world to post: the event, its position and context.
pub(crate) type PendingGameEvent = (u16, Vec3, hybrid_game::level::GameEventContext);

/// The [`Effect::GameEvent`]s of `effects`, for the world to post.
fn collect_game_events(effects: &[Effect], out: &mut Vec<PendingGameEvent>) {
    for effect in effects {
        if let Effect::GameEvent {
            event,
            pos,
            context,
        } = effect
        {
            out.push((*event, *pos, *context));
        }
    }
}

/// [`Effect::To`] for a player that left the world: it reaches the player in its new world
/// (the boss bars' removal once they notice it is gone).
fn send_departed(
    entities: &Entities,
    global: &Global,
    player: EntityId,
    packet: &Arc<SharedPacket>,
) {
    if let Some(uuid) = entities.departed_uuid(player)
        && let Some((sink, _)) = global
            .roster
            .players
            .connection(crate::player_list::Uuid(uuid))
    {
        sink.send_shared(packet);
    }
}

/// The clock packet for a player in `world`, with its own time if it has one.
pub(crate) fn time_for(global: &Global, uuid: u128, world: crate::world::WorldId) -> SetTime {
    let packet = full_time_sync(&global.world, world);
    match global
        .roster
        .players
        .own_view(crate::player_list::Uuid(uuid))
    {
        Some((Some(time), _)) => time.apply(&packet, global.world.dimensions.default_clock(world)),
        _ => packet,
    }
}

/// The weather packets of a player entering a world with `world` (the world's own), or its
/// own weather.
pub(crate) fn weather_for(global: &Global, uuid: u128, world: Vec<GameEvent>) -> Vec<GameEvent> {
    match global
        .roster
        .players
        .own_view(crate::player_list::Uuid(uuid))
    {
        Some((_, Some(downfall))) => own_weather_packets(downfall),
        _ => world,
    }
}

/// The weather a player with its own weather sees (CraftBukkit's `setPlayerWeather`, without
/// the fade): rain or clear at once, no thunder.
pub(crate) fn own_weather_packets(downfall: bool) -> Vec<GameEvent> {
    let ev = |event, param| GameEvent { event, param };
    vec![
        if downfall {
            ev(survival::START_RAINING, 0.0)
        } else {
            ev(survival::STOP_RAINING, 0.0)
        },
        ev(
            survival::RAIN_LEVEL_CHANGE,
            if downfall { 1.0 } else { 0.0 },
        ),
        ev(survival::THUNDER_LEVEL_CHANGE, 0.0),
    ]
}

/// The weather timers of `advanceWeatherCycle` with `WEATHER_CHANGE` (Bukkit's
/// `WeatherChangeEvent` and `ThunderChangeEvent`): when the rain or thunder flips, plugins
/// may cancel it and the old weather stays. The timers are not locked while handlers run.
fn weather_change_event(
    global: &Global,
    values: &WorldValues,
    dimension: &str,
    random: &mut LegacyRandom,
) {
    let (old, new) = {
        let mut data = values.weather();
        let old = (data.raining, data.thundering);
        data.advance(random);
        (old, (data.raining, data.thundering))
    };
    let (old_code, new_code) = (weather_code(old.0, old.1), weather_code(new.0, new.1));
    if old_code == new_code {
        return;
    }
    let mut ev = hybrid_game::hooks::Event {
        cause: new_code,
        extra: i64::from(old_code),
        flags: thunder_bits(old.1, new.1),
        ..hybrid_game::hooks::Event::new(hybrid_game::hooks::EventKind::WeatherChange)
    };
    crate::plugins::hooks(global, dimension).event(&mut ev);
    if ev.cancelled {
        let mut data = values.weather();
        data.raining = old.0;
        data.thundering = old.1;
    }
}

mod drops;

#[cfg(test)]
mod tests;
