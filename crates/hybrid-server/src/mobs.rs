//! Mobs in a world: the entity tick of mobs, arrows and experience orbs in Vanilla's tick
//! order, the attacks of players, natural spawning and the animals of new chunks.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_data::names;
use std::sync::Arc;

use hybrid_base::random::LegacyRandom;
use hybrid_base::{Aabb, BlockPos, ChunkPos, Vec3};
use hybrid_config::{GameMode, VanillaOr, WorldRules};
use hybrid_data::entity::ids;
use hybrid_game::advancements::{Event, TriggerKind};
use hybrid_game::entities::Entities;
use hybrid_game::item::ItemStack;
use hybrid_game::level::{BlockInteraction, Level};
use hybrid_game::lightning::{self, StrikeInput};
use hybrid_game::minecart;
use hybrid_game::mob::{
    self, ActivationSettings, DragonFight, Dynamic, Environment, MobContext, MobSettings,
    SpawnInput, SpawnLimits, SpawnTable, Spawner, WakeUp, WorldAction,
};
use hybrid_game::player::{self, EntityAction, VehicleInput, using};
use hybrid_game::riding::{self, Walk};
use hybrid_game::survival::{BlockAccess, DamageSource, Difficulty, Rule};
use hybrid_world::entity::EntityId;

use crate::global::Global;
use crate::spawn_speed::{PlayerSpeeds, live_players};

/// The End's dimension key.
const END_DIMENSION: &str = names::dimension::THE_END;
use crate::survival::{WorldBlocks, WorldSurvival, raining_at};

/// Block access without blocks, for effects applied after a tick.
struct NoBlocks;

impl BlockAccess for NoBlocks {
    fn block_state(&self, _: BlockPos) -> Option<hybrid_data::block::BlockState> {
        None
    }
}

mod bosses;
mod entity_phase;
mod entity_tick;
mod environment;
mod gravity;
mod player_events;
mod plugin_spawns;
mod saved;
mod settings;
mod vehicle_input;
use settings::{settings, spawn_intervals, spawn_limits};
mod entity_action;
pub(crate) use entity_action::PlayerActions;
pub use entity_action::player_entity_action;

use environment::{EnvMemo, environment, environment_with};

use player_events::{player_entity_event, unknown_entity_event};
use saved::{FightData, RaidsData, TraderSavedData};
pub use vehicle_input::player_vehicle_input;
use vehicle_input::stop_riding_in_walk;

/// The mob state of one world.
#[derive(Debug)]
pub(crate) struct WorldMobs {
    /// The End's dragon fight.
    fight: Option<DragonFight>,
    fight_data: Option<Arc<FightData>>,
    cx: MobContext,
    spawner: Spawner,
    table: Option<Arc<SpawnTable>>,
    seed: i64,
    /// The start values of the mobs that generation places with structures.
    pub(crate) structure_mobs: Option<Arc<mob::GeneratedMobs>>,
    /// The factory of `WorldGenRegion.getRandom()` for chunk generation spawns.
    region_random: hybrid_worldgen::random::AnyPositional,
    settings: MobSettings,
    /// [`Self::settings`] and [`Self::spawn_intervals`] of the rules, before the overload
    /// regulator's relief.
    rule_settings: MobSettings,
    rule_spawn_intervals: [u16; 7],
    /// What the overload regulator sheds (`performance.overload`).
    relief: crate::world::overload::Relief,
    limits: SpawnLimits,
    /// Plugins' changes of the spawning and the bonus chest setting.
    pub(crate) plugin: plugin_spawns::PluginSpawns,
    /// Ticks between natural spawn rounds per category (`performance.spawning.*-interval`).
    spawn_intervals: [u16; 7],
    /// The players' speeds for `performance.spawning.fast-player-speed`.
    speeds: PlayerSpeeds,
    /// Generated chunks waiting to become live, with the ticks they waited.
    generated: Vec<(ChunkPos, u32)>,
    scratch: Vec<ChunkPos>,
    ticks: u64,
    /// The environment [`Self::update_environment`] computed for the next mob tick.
    env_memo: EnvMemo,
    /// The activation range state (`performance.activation-range`).
    activation: hybrid_game::mob::Activation,
    /// The players of the tick that activate mobs, reused.
    activation_players: Vec<(EntityId, Vec3)>,
    /// The entities the ticking lightning bolt strikes.
    bolt_hits: Vec<EntityId>,
    /// The custom spawners of the overworld (`ServerLevel.customSpawners`).
    phantoms: hybrid_game::mob::PhantomSpawner,
    patrols: hybrid_game::mob::PatrolSpawner,
    cats: mob::CatSpawner,
    siege: hybrid_game::raid::VillageSiege,
    raids_data: Option<Arc<RaidsData>>,
    /// `WanderingTraderSpawner` (overworld) and its saved data.
    traders: Option<hybrid_game::mob::TraderSpawner>,
    trader_data: Option<Arc<TraderSavedData>>,
    /// Reused buffers of the item entities' tick.
    item_scratch: crate::blocks::ItemScratch,
    /// The entity walk's step stack, reused (`tickNonPassenger`/`tickPassenger`).
    ride_walk: riding::TickWalk,
    /// World changes entity ticks queued and that were applied after their tick, since the
    /// world started.
    deferred_actions: u64,
    /// A `/hybrid profile` runs this tick (set by the world).
    pub(crate) profiling: bool,
    /// The entity times of the running or last profile.
    entity_profile: Option<crate::profiler::EntityProfile>,
}

/// What the item entities' tick needs from the world.
#[derive(Clone, Copy)]
pub(crate) struct ItemTick {
    /// Despawn and merge rules.
    pub(crate) settings: crate::blocks::ItemSettings,
}

impl WorldMobs {
    /// [`crate::world::ServerWorld::fresh_custom_spawners`]; the siege keeps no counter.
    pub(crate) fn fresh_custom_spawners(&mut self) {
        self.phantoms = hybrid_game::mob::PhantomSpawner::default();
        self.patrols = hybrid_game::mob::PatrolSpawner::default();
        self.cats = mob::CatSpawner::default();
        if let Some(t) = &mut self.traders {
            t.tick_delay = 1200;
        }
    }

    /// [`crate::world::ServerWorld::fresh_dragon_fight`].
    pub(crate) fn fresh_dragon_fight(&mut self) {
        if let Some(fight) = &mut self.fight {
            fight.fresh_player_scan();
        }
    }

    /// `legacy_random`: the noise settings' `legacy_random_source` of the world's generator.
    pub(crate) fn new(
        table: Option<Arc<SpawnTable>>,
        (seed, legacy_random): (i64, bool),
        rules: &WorldRules,
    ) -> WorldMobs {
        WorldMobs {
            region_random: mob::region_random_factory(seed, legacy_random),
            fight: None,
            fight_data: None,
            item_scratch: crate::blocks::ItemScratch::default(),
            ride_walk: riding::TickWalk::default(),
            deferred_actions: 0,
            cx: MobContext::default(),
            spawner: Spawner::default(),
            table,
            seed,
            structure_mobs: None,
            settings: settings(rules),
            rule_settings: settings(rules),
            rule_spawn_intervals: spawn_intervals(rules),
            relief: crate::world::overload::Relief::default(),
            limits: spawn_limits(rules),
            plugin: plugin_spawns::PluginSpawns::default(),
            spawn_intervals: spawn_intervals(rules),
            speeds: PlayerSpeeds::new(rules),
            generated: Vec::new(),
            scratch: Vec::new(),
            ticks: 0,
            env_memo: None,
            activation: hybrid_game::mob::Activation::default(),
            activation_players: Vec::new(),
            bolt_hits: Vec::new(),
            phantoms: hybrid_game::mob::PhantomSpawner::default(),
            patrols: hybrid_game::mob::PatrolSpawner::default(),
            cats: mob::CatSpawner::default(),
            siege: hybrid_game::raid::VillageSiege::default(),
            raids_data: None,
            traders: None,
            trader_data: None,
            profiling: false,
            entity_profile: None,
        }
    }

    /// Takes the entity times of the last profile.
    pub(crate) fn take_entity_profile(&mut self) -> Option<crate::profiler::EntityProfile> {
        self.entity_profile.take()
    }

    /// Loads the dimension's raids from their saved data (`Raids.TYPE`).
    pub(crate) fn init_raids(
        &mut self,
        data: &hybrid_storage::saved_data::SavedDataStore,
        level: &mut Level,
    ) {
        match data.read(names::debug_subscription::RAIDS) {
            Ok(Some(saved)) => {
                level.entities.raids = hybrid_game::raid::Raids::load(&level.seeds, &saved);
            }
            Ok(None) => {}
            Err(e) => log::error!("Could not read the raids: {e}"),
        }
        let store = Arc::new(RaidsData::default());
        data.register(Arc::clone(&store) as _);
        self.raids_data = Some(store);
    }

    /// `Raids.tick` (after the scheduled ticks, before the chunks), then the raids' changed
    /// state goes to their saved data.
    pub(crate) fn tick_raids(
        &mut self,
        level: &mut Level,
        survival: &mut WorldSurvival,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
    ) {
        level.flush_poi_changes();
        if level.entities.raids.raids.is_empty() && !level.entities.raids.dirty {
            // `Raids.tick` without raids: only its counter moves.
            level.entities.raids.tick_counter();
        } else {
            let values = std::sync::Arc::clone(&level.values);
            let env = environment(global, dimension, survival, self.seed, level);
            let mut cx = hybrid_game::raid::RaidTick {
                difficulty: values.difficulty(),
                raids_rule: values.rules.bool(Rule::RAIDS),
                table: self.table.as_deref(),
                env,
                out: &mut survival.effects,
            };
            hybrid_game::raid::Raids::tick(level, &mut cx);
            survival.deliver(level, global, frame);
        }
        if let Some(data) = &self.raids_data {
            data.1.store(
                level.entities.raids.tick,
                std::sync::atomic::Ordering::Relaxed,
            );
            if std::mem::take(&mut level.entities.raids.dirty) {
                *data
                    .0
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                    Some(level.entities.raids.save());
            }
        }
    }

    /// Creates the wandering trader spawner from its saved data (`WanderingTraderData.TYPE`).
    pub(crate) fn init_trader_spawner(
        &mut self,
        data: &hybrid_storage::saved_data::SavedDataStore,
        seeds: &hybrid_game::seeds::Seeds,
    ) {
        use hybrid_game::mob::{TraderData, TraderSpawner};
        let saved = match data.read(names::entity_type::WANDERING_TRADER) {
            Ok(saved) => saved,
            Err(e) => {
                log::error!("Could not read the wandering trader data: {e}");
                None
            }
        };
        let trader = saved.as_ref().map(TraderData::load).unwrap_or_default();
        let store = Arc::new(TraderSavedData::default());
        data.register(Arc::clone(&store) as _);
        // `RandomSource.create()`: seeded from the clock (parity runs: the parity seed).
        let seed = seeds.parity_shuffle_seed().unwrap_or_else(|| {
            hybrid_platform::time::wall()
                .duration_since(hybrid_platform::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos() as i64)
        });
        self.traders = Some(TraderSpawner::new(trader, seed));
        self.trader_data = Some(store);
    }

    /// Creates the End's dragon fight from its saved data (`EnderDragonFight.TYPE`).
    pub(crate) fn init_dragon_fight(
        &mut self,
        data: &hybrid_storage::saved_data::SavedDataStore,
        level: &mut Level,
    ) {
        let saved = match data.read(DragonFight::ID) {
            Ok(saved) => saved,
            Err(e) => {
                log::error!("Could not read the dragon fight: {e}");
                None
            }
        };
        let mut bar_random = hybrid_base::random::LegacyRandom::new(
            hybrid_base::random::RandomSource::next_long(level.random()),
        );
        let fight = DragonFight::new(saved.as_ref(), self.seed, &mut bar_random);
        let store = Arc::new(FightData::default());
        data.register(Arc::clone(&store) as _);
        self.fight = Some(fight);
        self.fight_data = Some(store);
    }

    /// What commands told the fight since the last tick, `EnderDragonFight.tick` (before the
    /// entities), and the crystal placed since the last tick (`tryRespawn`).
    pub(crate) fn tick_dragon_fight(
        &mut self,
        level: &mut Level,
        survival: &mut WorldSurvival,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
    ) {
        let level_data = level.game_data_arc().cloned();
        self.flush_dragon_events(level, survival, global, frame, dimension);
        let Some(fight) = &mut self.fight else {
            self.cx.dragon_fight = None;
            return;
        };
        let state = &global.world.level;
        let hooks = crate::plugins::hooks(global, dimension);
        let values = std::sync::Arc::clone(&level.values);
        let no_blocks = NoBlocks;
        let raining = |_| false;
        let mut no_gateway = |_| false;
        let names = |name: &str, uuid| crate::scoreboard::display_name(&global.parts(), name, uuid);
        let teams = |holder: &str| crate::scoreboard::entity_team(&global.parts(), holder);
        // The fight has the whole level and draws `level.getRandom()` from it; its `Env`
        // random is the unseeded `RandomSource.create()` of the spikes and gateways.
        let level_seeds = level.seeds.clone();
        let mut random = LegacyRandom::new(hybrid_game::seeds::new_unique_seed(&level_seeds));
        let mut env = survival.env(
            level_data.as_deref(),
            &level_seeds,
            &mut random,
            state,
            &values,
            &no_blocks,
            &raining,
            dimension,
            &mut no_gateway,
            &hooks,
            &names,
            &teams,
        );
        if std::mem::take(&mut level.output().try_dragon_respawn) {
            fight.try_respawn(level);
        }
        fight.tick(level, &mut env, &mut self.cx);
        self.cx.dragon_fight = Some(fight.view());
        self.store_fight();
        self.apply_explosion_hurts(level, survival, global, frame, dimension);
        self.apply_actions(level, survival, global, frame, dimension);
        survival.deliver(level, global, frame);
    }

    /// What the dragon and the crystals reported, handed to the fight.
    fn dragon_events(
        &mut self,
        level: &mut Level,
        survival: &mut WorldSurvival,
        global: &Global,
        dimension: &str,
    ) {
        let level_data = level.game_data_arc().cloned();
        let events = std::mem::take(&mut self.cx.dragon_events);
        let Some(fight) = &mut self.fight else {
            return;
        };
        let state = &global.world.level;
        let hooks = crate::plugins::hooks(global, dimension);
        let values = std::sync::Arc::clone(&level.values);
        let no_blocks = NoBlocks;
        let raining = |_| false;
        let mut no_gateway = |_| false;
        let names = |name: &str, uuid| crate::scoreboard::display_name(&global.parts(), name, uuid);
        let teams = |holder: &str| crate::scoreboard::entity_team(&global.parts(), holder);
        // As in `tick_dragon_fight`: the fight draws the level random from the level.
        let level_seeds = level.seeds.clone();
        let mut random = LegacyRandom::new(hybrid_game::seeds::new_unique_seed(&level_seeds));
        let mut env = survival.env(
            level_data.as_deref(),
            &level_seeds,
            &mut random,
            state,
            &values,
            &no_blocks,
            &raining,
            dimension,
            &mut no_gateway,
            &hooks,
            &names,
            &teams,
        );
        for event in events {
            fight.handle(level, &mut env, &mut self.cx, event);
        }
        self.cx.dragon_fight = Some(fight.view());
        self.store_fight();
    }

    /// World changes entity ticks queued and that were applied after their tick, since the
    /// world started (see `docs/architecture/world-access.md`).
    pub(crate) fn deferred_actions(&self) -> u64 {
        self.deferred_actions
    }

    /// What the entities' tick asked of the world (tickets, gateway exits, pearl owners).
    pub(crate) fn take_travel(&mut self) -> Vec<hybrid_game::portal::TravelRequest> {
        std::mem::take(&mut self.cx.travel)
    }

    /// Takes over changed rules (config reload).
    pub(crate) fn set_rules(&mut self, rules: &WorldRules) {
        self.rule_settings = settings(rules);
        self.limits = spawn_limits(rules);
        self.rule_spawn_intervals = spawn_intervals(rules);
        self.speeds = PlayerSpeeds::new(rules);
        self.apply_relief();
    }

    /// Takes the overload regulator's relief: rarer natural spawn rounds, no wake-ups of
    /// inactive mobs, a smaller path finding budget.
    pub(crate) fn set_relief(&mut self, relief: crate::world::overload::Relief) {
        self.relief = relief;
        self.apply_relief();
    }

    fn apply_relief(&mut self) {
        let relief = self.relief;
        let mut settings = self.rule_settings;
        if relief.pause_wake_ups {
            for wake_up in &mut settings.activation.wake_up {
                wake_up.max_per_tick = 0;
            }
        }
        if settings.path_nodes_per_tick > 0 {
            settings.path_nodes_per_tick = (settings.path_nodes_per_tick
                / u32::from(relief.path_budget_divisor.max(1)))
            .max(1);
        }
        self.settings = settings;
        let scale = u32::from(relief.spawn_interval_scale.max(1));
        self.spawn_intervals = self
            .rule_spawn_intervals
            .map(|n| u16::try_from(u32::from(n) * scale).unwrap_or(u16::MAX));
    }

    /// `updateSkyBrightness`: this tick's environment (sky darkness from the day time and the
    /// weather), which scheduled and random block ticks read (light checks, turtle eggs).
    pub(crate) fn update_environment(
        &mut self,
        level: &mut Level,
        survival: &WorldSurvival,
        global: &Global,
        dimension: &str,
    ) {
        let memo = Some((&mut self.env_memo, self.ticks + 1));
        let env = environment_with(global, dimension, survival, self.seed, level, memo);
        level.spawner_env.env = env;
        level.entities.day_time = env.day_time;
    }

    /// Natural spawning (`NaturalSpawner` via `ServerChunkCache.tickChunks`) and the animals of
    /// chunks generated since the last tick, in the environment of
    /// [`Self::update_environment`].
    pub(crate) fn spawn(
        &mut self,
        level: &mut Level,
        spawn_point: Option<BlockPos>,
        tiles: Option<&hybrid_game::level::TileRun<'_>>,
        phases: &hybrid_game::level::Phases<'_>,
    ) {
        let env = level.spawner_env.env;
        let Some(table) = self.table.clone() else {
            return;
        };
        let values = std::sync::Arc::clone(&level.values);
        let difficulty = values.difficulty();
        // New chunks: their animals once they are live.
        level.chunks.take_generated(&mut self.scratch);
        self.generated
            .extend(self.scratch.drain(..).map(|c| (c, 0)));
        if !self.generated.is_empty() {
            let mut waiting = Vec::new();
            for (chunk, waited) in std::mem::take(&mut self.generated) {
                if !level.chunks.is_loaded_full(chunk) {
                    // Generated chunks become live within a few ticks unless they unload.
                    if waited < 200 {
                        waiting.push((chunk, waited + 1));
                    }
                    continue;
                }
                if values.rules.bool(Rule::SPAWN_MOBS) {
                    mob::spawn_for_chunk_generation(
                        level,
                        &table,
                        &env,
                        chunk,
                        (self.seed, &self.region_random),
                        difficulty,
                    );
                }
            }
            self.generated = waiting;
        }
        let mut players: Vec<(EntityId, Vec3)> = live_players(&level.entities).collect();
        // `performance.spawning.fast-player-speed`: fast players make no chunks spawn.
        self.speeds.retain_slow(&mut players);
        let input = SpawnInput {
            players: &players,
            spawn_point,
            // `ServerChunkCache.spawnEnemies` (`isSpawningMonsters`): the game rules only; in
            // peaceful the monster attempts still run (and draw) and fail on the spawn rules.
            spawn_enemies: values.rules.bool(Rule::SPAWN_MONSTERS),
            difficulty,
            env,
            limits: self.plugin.limits(self.limits),
            thunder: StrikeInput {
                spawn_mobs: values.rules.bool(Rule::SPAWN_MOBS),
                clock_time: overworld_clock_time(level),
            },
            due: self.plugin.due(self.spawn_intervals, level.game_time()),
        };
        match tiles {
            Some(run) => {
                mob::tick_tiled(level, &table, &mut self.spawner, &input, run, phases);
            }
            None => mob::spawn_tick(level, &table, &mut self.spawner, &input, phases),
        }
    }

    /// `tickChunks` after the random ticks: the custom spawners of the overworld, only with
    /// `doMobSpawning`.
    pub(crate) fn custom_spawn(&mut self, level: &mut Level, global: &Global, dimension: &str) {
        let values = std::sync::Arc::clone(&level.values);
        if dimension != names::dimension::OVERWORLD || !values.rules.bool(Rule::SPAWN_MOBS) {
            return;
        }
        let Some(table) = self.table.clone() else {
            return;
        };
        let env = level.spawner_env.env;
        // `isAtTimeMarker(defaultClock, ROLL_VILLAGE_SIEGE)`.
        let roll_siege = global
            .world
            .dimensions
            .world(dimension)
            .and_then(|w| global.world.dimensions.default_clock(w))
            .is_some_and(|clock| {
                level.values.clocks().clocks.get(clock).is_some_and(|c| {
                    c.marker("minecraft:roll_village_siege")
                        .is_some_and(|m| m.occurs_at(c.total_ticks))
                })
            });
        let difficulty = values.difficulty();
        let players: Vec<(EntityId, Vec3)> = live_players(&level.entities).collect();
        // `isSpawningMonsters()` (`spawn_mobs` holds here): no difficulty check, the spawners
        // draw the level random in peaceful too and fail on `canSpawn`/`isHarderThan`.
        let spawn_enemies = values.rules.bool(Rule::SPAWN_MONSTERS);
        self.custom_spawners(
            level,
            &table,
            &values.rules,
            spawn_enemies,
            difficulty,
            env,
            &players,
            roll_siege,
        );
    }

    /// `tickCustomSpawners`: phantoms, patrols, cats and zombie sieges.
    #[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
    fn custom_spawners(
        &mut self,
        level: &mut Level,
        table: &SpawnTable,
        rules: &hybrid_game::survival::GameRules,
        spawn_enemies: bool,
        difficulty: Difficulty,
        env: Environment,
        players: &[(EntityId, Vec3)],
        roll_siege: bool,
    ) {
        use hybrid_game::mob::PatrolInput;
        level.flush_poi_changes();
        let rest = |id: EntityId| {
            level.entities.player(id).map_or(0, |p| {
                p.stats.get(hybrid_game::stats::custom::TIME_SINCE_REST)
            })
        };
        let rests: Vec<(EntityId, i32)> = players.iter().map(|&(id, _)| (id, rest(id))).collect();
        let time_since_rest = |id: EntityId| rests.iter().find(|r| r.0 == id).map_or(0, |r| r.1);
        mob::phantom_spawner_tick(
            &mut self.phantoms,
            level,
            &env,
            difficulty,
            rules.bool(Rule::SPAWN_PHANTOMS),
            spawn_enemies,
            &time_since_rest,
        );
        let patrol_players: Vec<(Vec3, bool)> = level
            .entities
            .all_players()
            .filter_map(|(id, p)| {
                let e = level.entities.store.get(id)?;
                Some((e.pos(), p.game_mode == GameMode::Spectator))
            })
            .collect();
        // `CAN_PILLAGER_PATROL_SPAWN` at the position (the `early_game` timeline, biomes).
        let can_patrol = |level: &Level, pos: BlockPos| {
            level.bool_attribute_at(
                hybrid_gamedata::environment::attr::CAN_PILLAGER_PATROL_SPAWN,
                hybrid_game::level::attributes_center(pos),
                env.can_pillager_patrol_spawn,
            )
        };
        let input = PatrolInput {
            enabled: spawn_enemies && rules.bool(Rule::SPAWN_PATROLS),
            difficulty,
            env,
            players: &patrol_players,
            table: Some(table),
            can_patrol_spawn: &can_patrol,
        };
        mob::patrol_spawner_tick(level, &mut self.patrols, &input);
        let ids: Vec<EntityId> = players.iter().map(|p| p.0).collect();
        mob::cat_spawner_tick(
            level,
            Some(table),
            &mut self.cats,
            &mut self.spawner.structures,
            &env,
            difficulty,
            &ids,
        );
        hybrid_game::raid::siege_tick(
            level,
            &mut self.siege,
            &hybrid_game::raid::SiegeInput {
                spawn_enemies,
                difficulty,
                env,
                at_roll_marker: roll_siege,
                table: Some(table),
            },
        );
        if let Some(traders) = &mut self.traders {
            use hybrid_game::mob::TraderInput;
            // `getRandomPlayer`: the alive players.
            let alive: Vec<Vec3> = level
                .entities
                .all_players()
                .filter(|(_, p)| !p.survival.is_dead_or_dying())
                .filter_map(|(id, _)| level.entities.store.get(id).map(|e| e.pos()))
                .collect();
            let input = TraderInput {
                enabled: rules.bool(Rule::SPAWN_WANDERING_TRADERS),
                difficulty,
                env,
                table: Some(table),
                players: &alive,
            };
            mob::spawner_tick(level, traders, &input);
            if std::mem::take(&mut traders.dirty)
                && let Some(store) = &self.trader_data
            {
                *store
                    .0
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(traders.data.save());
            }
        }
    }

    /// `entityTickList.forEach(tickNonPassenger)`: falling blocks, mobs, arrows, orbs and the
    /// players' `ServerPlayer.tick` in tick order. Mobs, arrows and orbs only tick in chunks
    /// that tick.
    #[allow(
        clippy::too_many_arguments,
        reason = "shared state and frame are separate parameters"
    )]
    pub(crate) fn tick_entities(
        &mut self,
        level: &mut Level,
        survival: &mut WorldSurvival,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
        items: ItemTick,
        players: &crate::players::PlayerWalk<'_>,
    ) {
        self.ticks += 1;
        level.flush_poi_changes();
        // `detectEquipmentUpdates` of the mobs whose equipment a menu changed.
        for id in std::mem::take(&mut level.entities.equipment_updates) {
            if let Some(e) = hybrid_game::mob::tracking_update(&level.entities, id) {
                survival.effects.push(e);
            }
        }
        let state = &global.world.level;
        let hooks = crate::plugins::hooks(global, dimension);
        let values = std::sync::Arc::clone(&level.values);
        // `WitherSkullBlock.setPlacedBy` of the skulls players placed since the last tick.
        for pos in std::mem::take(&mut level.output().summon_checks) {
            let seed = hybrid_game::seeds::new_entity_seed(&level.seeds);
            mob::check_spawn(level, pos, values.difficulty(), seed);
        }
        // `getNearestPlayer` skips spectators.
        let has_players = level
            .entities
            .all_players()
            .any(|(_, p)| p.game_mode != GameMode::Spectator);
        let memo = Some((&mut self.env_memo, self.ticks));
        let env = environment_with(global, dimension, survival, self.seed, level, memo);
        // `performance.mobs.parallel-pathfinding`: the searches wait for the path phase on
        // any number of threads (one runs them there one after another), so that the paths
        // and when the mobs get them depend only on the rule, not on the cores.
        let path_threads = survival
            .compute
            .as_ref()
            .map_or(1, crate::compute::Compute::phase_threads);
        self.cx.paths.enabled = self.settings.parallel_pathfinding;
        self.cx.begin_tick(env, self.settings, has_players);
        self.cx.team_push = crate::scoreboard::team_push(&global.parts());
        self.anger_piglins(level, survival, global, dimension, &values, &hooks);
        // What spawner blocks read when the block entities tick after the entities.
        level.spawner_env = hybrid_game::block::SpawnerEnv {
            env,
            difficulty: values.difficulty(),
            spawner_blocks_work: values.rules.bool(Rule::SPAWNER_BLOCKS_WORK),
            spawn_mobs: values.rules.bool(Rule::SPAWN_MOBS),
            spawn_monsters: values.rules.bool(Rule::SPAWN_MONSTERS),
        };
        self.activation_players.clear();
        if self.settings.activation.enabled() {
            self.activation_players
                .extend(live_players(&level.entities));
        }
        self.activation.begin_tick(
            self.settings.activation,
            self.ticks,
            &self.activation_players,
        );
        let mut cursor = level.entities.store.tick_cursor();
        survival.settle(level, global, frame);
        let mut run = entity_phase::PhaseRun {
            survival,
            global,
            frame,
            state,
            dimension,
            values: &values,
            hooks: &hooks,
            items,
            players,
            in_end: dimension == END_DIMENSION,
            activation: self.activation.enabled(),
            tnt_left: self.settings.max_tnt_per_tick,
            profile: if self.profiling {
                Some(self.entity_profile.take().unwrap_or_default())
            } else {
                None
            },
        };
        let mut ents = std::mem::take(&mut level.entities);
        let mut walk = std::mem::take(&mut self.ride_walk);
        while let Some(step) = walk.next(level.game_data(), &mut ents, &mut cursor) {
            match step {
                Walk::Tick { id, .. } => {
                    let queued = self.cx.travel.len();
                    self.tick_one(level, &mut run, &mut ents, id);
                    // The apply point after the entity's tick: plugin writes of its events.
                    if level.plugin_safe_point_due() {
                        std::mem::swap(&mut level.entities, &mut ents);
                        level.plugin_safe_point();
                        std::mem::swap(&mut level.entities, &mut ents);
                    }
                    let left = self.cx.travel.get(queued..).is_some_and(|new| {
                        new.iter().any(|r| {
                            matches!(r, hybrid_game::portal::TravelRequest::Portal { entity, .. } if *entity == id)
                        })
                    });
                    if left {
                        walk.left_world(id);
                    }
                }
                Walk::StopRiding(id) => stop_riding_in_walk(
                    level,
                    run.survival,
                    global,
                    dimension,
                    &values,
                    &hooks,
                    &mut ents,
                    id,
                ),
                Walk::SneakOff(id) => {
                    stop_riding_in_walk(
                        level,
                        run.survival,
                        global,
                        dimension,
                        &values,
                        &hooks,
                        &mut ents,
                        id,
                    );
                    // Paper's `setShiftKeyDown(false)`: the player stands until the client
                    // presses the key again.
                    if level.settings.dismount_releases_sneak
                        && let Some(mut e) = ents.store.get_mut(id)
                        && e.as_ref()
                            .flags()
                            .contains(hybrid_world::entity::EntityFlags::CROUCHING)
                    {
                        e.set_flags(hybrid_world::entity::EntityFlags::CROUCHING, false);
                        e.mark_data_dirty();
                    }
                }
                // The unit's drops enter the world before the next unit ticks.
                Walk::UnitEnd => {
                    if run.survival.unsettled(level) {
                        std::mem::swap(&mut level.entities, &mut ents);
                        run.survival.settle(level, global, frame);
                        std::mem::swap(&mut level.entities, &mut ents);
                    }
                }
            }
        }
        self.ride_walk = walk;
        let mut profile = run.profile;
        self.cx.ai_throttled = false;
        self.run_paths(level, survival, path_threads);
        if let Some(profile) = &mut profile {
            profile.finish();
        }
        self.entity_profile = profile;
        mob::sweep_boss_bars(&mut self.cx, &ents, &mut survival.effects);
        entity_tick::tick_leashes(
            level, &mut ents, survival, global, dimension, &values, &hooks,
        );
        level.entities = ents;
        if !self.cx.actions.is_empty() {
            self.apply_actions(level, survival, global, frame, dimension);
        }
        // `TheEndGatewayBlockEntity.triggerCooldown` of the gateways that took an entity.
        for pos in std::mem::take(&mut self.cx.gateways) {
            let state = level.block(pos);
            hybrid_game::block::trigger_gateway_cooldown(level, pos, state);
        }
        survival.deliver(level, global, frame);
    }

    /// The damage of an explosion made outside the entity tick (a plugin's `explode`) and
    /// what it queued, applied at once as after an exploding entity's tick.
    pub(crate) fn after_explosion(
        &mut self,
        level: &mut Level,
        survival: &mut WorldSurvival,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
    ) {
        self.apply_explosion_hurts(level, survival, global, frame, dimension);
        self.apply_actions(level, survival, global, frame, dimension);
        survival.deliver(level, global, frame);
    }

    /// The mob context of the players' ticks (their `pushEntities` and `touch`); afterwards
    /// [`Self::after_player_ticks`].
    pub(crate) fn cx_mut(&mut self) -> &mut MobContext {
        &mut self.cx
    }

    /// Applies what the players' ticks queued in the mob context (a cube they touched).
    pub(crate) fn after_player_ticks(
        &mut self,
        level: &mut Level,
        survival: &mut WorldSurvival,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
    ) {
        if self.cx.actions.is_empty()
            && self.cx.dragon_events.is_empty()
            && self.cx.discarded.is_empty()
        {
            return;
        }
        self.apply_actions(level, survival, global, frame, dimension);
        survival.deliver(level, global, frame);
    }

    /// Applies what the last mob tick queued: explosions and block changes.
    fn apply_actions(
        &mut self,
        level: &mut Level,
        survival: &mut WorldSurvival,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
    ) {
        let values = std::sync::Arc::clone(&level.values);
        while !self.cx.actions.is_empty() || !self.cx.dragon_events.is_empty() {
            self.apply_queued(level, survival, global, frame, dimension, &values.rules);
            self.finish_removals(level);
            if !self.cx.dragon_events.is_empty() {
                self.dragon_events(level, survival, global, dimension);
                self.finish_removals(level);
            }
        }
        self.finish_removals(level);
    }

    /// One round of the queued world changes.
    fn apply_queued(
        &mut self,
        level: &mut Level,
        survival: &mut WorldSurvival,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
        rules: &hybrid_game::survival::GameRules,
    ) {
        let actions = std::mem::take(&mut self.cx.actions);
        self.deferred_actions += actions.len() as u64;
        for action in actions {
            match action {
                WorldAction::Explode(_) | WorldAction::ExplodeWith { .. } => {
                    action.explode(level, rules);
                    self.apply_explosion_hurts(level, survival, global, frame, dimension);
                }
                // An enchantment's world effect; an `explode` hurts at once.
                WorldAction::Enchant(a) => {
                    if let Some(summoned) = hybrid_game::enchant::world_apply(level, &a) {
                        join_team_of(level, global, a.entity, summoned);
                    }
                    self.apply_explosion_hurts(level, survival, global, frame, dimension);
                }
                WorldAction::Particles(p) => level.send_particles_packet(*p),
                WorldAction::LevelEvent(event, pos, data) => {
                    level.level_event(None, event, pos, data);
                }
                WorldAction::ConvertTeam { from, to, leave } => {
                    crate::scoreboard::convert_team(&global.parts(), from, to, leave);
                }
                WorldAction::SetDoorOpen(pos, open, source) => {
                    hybrid_game::block::set_door_open(level, pos, open, source);
                }
                WorldAction::WindBurst(b) => {
                    // `ExplosionInteraction.TRIGGER` without damage (`damagesEntities` off).
                    level.explode_with(
                        b.source,
                        None,
                        b.pos,
                        b.radius,
                        BlockInteraction::TriggerBlock,
                        hybrid_game::level::ExplosionStyle {
                            damages_entities: false,
                            knockback: b.knockback,
                            wind_sound: Some(b.sound),
                            resistance: hybrid_game::level::BlockResistance::WindCharge,
                            fire: false,
                            bad_respawn_point: false,
                            damage: None,
                        },
                    );
                }
                WorldAction::Level(action) => action.apply(level),
                WorldAction::PearlLanding(pearl) => {
                    self.land_pearl(level, survival, global, frame, dimension, pearl);
                }
                other => {
                    other.apply_to_level(level);
                }
            }
        }
        self.finish_removals(level);
    }

    /// [`WorldAction::PearlLanding`]: the owner's teleport of an ender pearl after the
    /// explosion its hit made.
    fn land_pearl(
        &mut self,
        level: &mut Level,
        survival: &mut WorldSurvival,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
        pearl: hybrid_world::entity::EntityId,
    ) {
        let state = &global.world.level;
        let hooks = crate::plugins::hooks(global, dimension);
        let values = std::sync::Arc::clone(&level.values);
        let mut ents = std::mem::take(&mut level.entities);
        let mut random = level.lend_random();
        {
            let blocks = WorldBlocks(&level.chunks);
            let raining = |_| false;
            let mut no_gateway = |_| false;
            let names =
                |name: &str, uuid| crate::scoreboard::display_name(&global.parts(), name, uuid);
            let teams = |holder: &str| crate::scoreboard::entity_team(&global.parts(), holder);
            let mut env = survival.env(
                level.game_data(),
                &level.seeds,
                &mut random,
                state,
                &values,
                &blocks,
                &raining,
                dimension,
                &mut no_gateway,
                &hooks,
                &names,
                &teams,
            );
            env.level = Some(level);
            hybrid_game::mob::land_after(level, &mut ents, &mut env, &mut self.cx, pearl);
        }
        level.restore_random(random);
        level.entities = ents;
        survival.deliver(level, global, frame);
    }

    /// `entity.hurtServer(explosion damage)` of the living entities the last explosions hit.
    fn apply_explosion_hurts(
        &mut self,
        level: &mut Level,
        survival: &mut WorldSurvival,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
    ) {
        let level_data = level.game_data_arc().cloned();
        if level.output().explosion_hurts.is_empty() && level.output().falling_hurts.is_empty() {
            level.finish_explosion();
            return;
        }
        let state = &global.world.level;
        let hooks = crate::plugins::hooks(global, dimension);
        let values = std::sync::Arc::clone(&level.values);
        let mut hurts = std::mem::take(&mut level.output().explosion_hurts).into_iter();
        let mut falling = std::mem::take(&mut level.output().falling_hurts);
        let no_blocks = NoBlocks;
        let raining = |_| false;
        let mut no_gateway = |_| false;
        let names = |name: &str, uuid| crate::scoreboard::display_name(&global.parts(), name, uuid);
        let teams = |holder: &str| crate::scoreboard::entity_team(&global.parts(), holder);
        loop {
            let mut random = level.lend_random();
            let mut env = survival.env(
                level_data.as_deref(),
                &level.seeds,
                &mut random,
                state,
                &values,
                &no_blocks,
                &raining,
                dimension,
                &mut no_gateway,
                &hooks,
                &names,
                &teams,
            );
            let mut ents = std::mem::take(&mut level.entities);
            env.level = Some(level);
            if !falling.is_empty() {
                hybrid_game::block::apply_falling_hurts(
                    level,
                    &mut ents,
                    &mut env,
                    &mut self.cx,
                    std::mem::take(&mut falling),
                );
            }
            for hurt in hurts.by_ref() {
                hurt.aim(&mut ents);
                // `damageSources().explosion(source, indirect)`.
                let mut source = match (hurt.source, hurt.indirect) {
                    // `badRespawnPointExplosion(center)`.
                    _ if hurt.bad_respawn_point => DamageSource::of(env.types.bad_respawn_point),
                    // An enchantment's `explode` with a damage type: from the user or the centre.
                    _ if hurt.damage.is_some() => {
                        let (kind, by_user) = hurt.damage.unwrap_or((env.types.explosion, false));
                        match hurt.source.filter(|_| by_user) {
                            Some(user) => mob::entity_source(&ents, kind, user, user),
                            None => DamageSource::of(kind),
                        }
                    }
                    (Some(direct), Some(cause)) => {
                        mob::entity_source(&ents, env.types.player_explosion, cause, direct)
                    }
                    (direct, _) => {
                        let mut source = DamageSource::of(env.types.explosion);
                        source.direct = direct;
                        source.position = Some(
                            direct
                                .and_then(|d| ents.store.get(d))
                                .map_or(hurt.center, |e| e.pos()),
                        );
                        source
                    }
                };
                source.position.get_or_insert(hurt.center);
                if ents.boat(hurt.target).is_some() || ents.minecart(hurt.target).is_some() {
                    // `VehicleEntity.ignoreExplosion`: mob explosions without mob griefing.
                    let mob_source = hurt.indirect.is_some_and(|c| ents.mob(c).is_some());
                    if !mob_source || values.rules.bool(Rule::MOB_GRIEFING) {
                        player::hurt_vehicle(
                            &mut ents,
                            &mut env,
                            &mut self.cx,
                            hurt.target,
                            source,
                            hurt.amount,
                        );
                    }
                    continue;
                }
                // `ignoreExplosion` of the block-like entities: block-attached entities and armor
                // stands (invisible ones always).
                let blocklike = hurt.affects_blocklike(values.rules.bool(Rule::MOB_GRIEFING));
                let ignores = if ents.decor(hurt.target).is_some() {
                    !blocklike
                } else {
                    ents.mob(hurt.target)
                        .filter(|m| m.kind == hybrid_game::mob::Kind::ArmorStand)
                        .is_some_and(|_| {
                            !blocklike
                                || ents.store.get(hurt.target).is_some_and(|e| {
                                    e.flags()
                                        .contains(hybrid_world::entity::EntityFlags::INVISIBLE)
                                })
                        })
                };
                if ignores {
                    continue;
                }
                let first = env.out.len();
                mob::combat_hurt(
                    level,
                    &mut ents,
                    &mut env,
                    &mut self.cx,
                    hurt.target,
                    source,
                    hurt.amount,
                );
                // Award the orbs before the next victim draws entity seeds for its drops.
                if env
                    .out
                    .get(first..)
                    .unwrap_or_default()
                    .iter()
                    .any(|e| matches!(e, hybrid_game::survival::Effect::Experience { .. }))
                {
                    break;
                }
            }
            level.entities = ents;
            level.restore_random(random);
            if hurts.len() == 0 {
                break;
            }
            survival.settle(level, global, frame);
        }
        // What the victims dropped (`dropAllDeathLoot`: items and experience orbs) comes
        // before the blocks' drops of `interactWithBlocks`.
        survival.deliver(level, global, frame);
        // `interactWithBlocks` after `hurtEntities`.
        level.finish_explosion();
        self.finish_removals(level);
    }

    /// The magic damage block entities dealt this tick (conduits hunting mobs).
    /// What the items players use do to other entities, after the players' ticks: the
    /// kinetic weapons they hold out (`onUseTick` of `updatingUsingItem`); a plugin's
    /// `noPhysics` on a player ends with its tick.
    pub(crate) fn tick_player_items(
        &mut self,
        level: &mut Level,
        survival: &mut WorldSurvival,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
    ) {
        let busy = level
            .entities
            .all_players()
            .any(|(_, p)| p.survival.using_item.is_some());
        level.entities.reset_players_no_physics();
        if !busy {
            return;
        }
        let state = &global.world.level;
        let hooks = crate::plugins::hooks(global, dimension);
        let values = std::sync::Arc::clone(&level.values);
        let mut ents = std::mem::take(&mut level.entities);
        let mut random = level.lend_random();
        {
            let blocks = WorldBlocks(&level.chunks);
            let raining = |_| false;
            let mut no_gateway = |_| false;
            let names =
                |name: &str, uuid| crate::scoreboard::display_name(&global.parts(), name, uuid);
            let teams = |holder: &str| crate::scoreboard::entity_team(&global.parts(), holder);
            let mut env = survival.env(
                level.game_data(),
                &level.seeds,
                &mut random,
                state,
                &values,
                &blocks,
                &raining,
                dimension,
                &mut no_gateway,
                &hooks,
                &names,
                &teams,
            );
            env.level = Some(level);
            hybrid_game::spear::tick_players(level, &mut ents, &mut env, &mut self.cx);
        }
        level.restore_random(random);
        level.entities = ents;
        if !self.cx.actions.is_empty() {
            self.apply_actions(level, survival, global, frame, dimension);
        }
        self.finish_removals(level);
    }

    pub(crate) fn apply_magic_hurts(
        &mut self,
        level: &mut Level,
        survival: &mut WorldSurvival,
        global: &Global,
        dimension: &str,
    ) {
        let level_data = level.game_data_arc().cloned();
        if level.output().magic_hurts.is_empty() && level.output().rocket_hurts.is_empty() {
            return;
        }
        let state = &global.world.level;
        let hooks = crate::plugins::hooks(global, dimension);
        let values = std::sync::Arc::clone(&level.values);
        let hurts = std::mem::take(&mut level.output().magic_hurts);
        let rockets = std::mem::take(&mut level.output().rocket_hurts);
        let no_blocks = NoBlocks;
        let raining = |_| false;
        let mut no_gateway = |_| false;
        let names = |name: &str, uuid| crate::scoreboard::display_name(&global.parts(), name, uuid);
        let teams = |holder: &str| crate::scoreboard::entity_team(&global.parts(), holder);
        let mut random = level.lend_random();
        let mut env = survival.env(
            level_data.as_deref(),
            &level.seeds,
            &mut random,
            state,
            &values,
            &no_blocks,
            &raining,
            dimension,
            &mut no_gateway,
            &hooks,
            &names,
            &teams,
        );
        let mut ents = std::mem::take(&mut level.entities);
        env.level = Some(level);
        for (target, amount) in hurts {
            let source = DamageSource::of(env.types.magic);
            mob::combat_hurt(
                level,
                &mut ents,
                &mut env,
                &mut self.cx,
                target,
                source,
                amount,
            );
        }
        // `dealExplosionDamage` of rockets in other worlds on the players they follow.
        for (target, hurt) in rockets {
            let source =
                hybrid_game::firework::source_from_elsewhere(&ents, env.types.fireworks, &hurt);
            mob::combat_hurt(
                level,
                &mut ents,
                &mut env,
                &mut self.cx,
                target,
                source,
                hurt.amount,
            );
        }
        level.entities = ents;
        level.restore_random(random);
        self.finish_removals(level);
    }

    /// `LightningBolt.tick` and the `thunderHit` of the entities it strikes.
    fn tick_bolt(
        &mut self,
        level: &mut Level,
        survival: &mut WorldSurvival,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
        id: EntityId,
    ) {
        let mut hits = std::mem::take(&mut self.bolt_hits);
        lightning::tick(level, id, &mut hits);
        if !hits.is_empty() {
            let state = &global.world.level;
            let values = std::sync::Arc::clone(&level.values);
            let mut ents = std::mem::take(&mut level.entities);
            let mut random = level.lend_random();
            {
                let blocks = WorldBlocks(&level.chunks);
                let (weather, climate) = (survival.weather, survival.climate().cloned());
                let chunks = &level.chunks;
                let raining = move |pos| raining_at(chunks, climate.as_deref(), &weather, pos);
                let hooks = crate::plugins::hooks(global, dimension);
                let mut no_gateway = |_| false;
                let names =
                    |name: &str, uuid| crate::scoreboard::display_name(&global.parts(), name, uuid);
                let teams = |holder: &str| crate::scoreboard::entity_team(&global.parts(), holder);
                let mut env = survival.env(
                    level.game_data(),
                    &level.seeds,
                    &mut random,
                    state,
                    &values,
                    &blocks,
                    &raining,
                    dimension,
                    &mut no_gateway,
                    &hooks,
                    &names,
                    &teams,
                );
                env.level = Some(level);
                for &target in &hits {
                    lightning::thunder_hit(level, &mut ents, &mut env, &mut self.cx, target, id);
                }
            }
            level.restore_random(random);
            level.entities = ents;
            self.finish_removals(level);
            // What the hits queued (a conversion's level event and team).
            if !self.cx.actions.is_empty() {
                self.apply_actions(level, survival, global, frame, dimension);
            }
            survival.deliver(level, global, frame);
        }
        self.bolt_hits = hits;
    }

    /// Despawns the entities removed outside their own tick.
    fn finish_removals(&mut self, level: &mut Level) {
        level.despawn_removed(&mut self.cx);
    }
}

fn distance_sqr_to_box(b: &Aabb, p: Vec3) -> f64 {
    let dx = (b.min_x - p.x).max(0.0).max(p.x - b.max_x);
    let dy = (b.min_y - p.y).max(0.0).max(p.y - b.max_y);
    let dz = (b.min_z - p.z).max(0.0).max(p.z - b.max_z);
    dx * dx + dy * dy + dz * dz
}

/// `getOverworldClockTime`: the ticks of the overworld clock.
pub(crate) fn overworld_clock_time(level: &Level) -> i64 {
    level.values.clocks().overworld_ticks()
}

/// The facts of a loaded world's dimension type (Vanilla's by key when it is not loaded).
pub(crate) fn dimension_facts(global: &Global, dimension: &str) -> crate::level::DimensionFacts {
    global
        .world
        .dimensions
        .world(dimension)
        .and_then(|w| global.world.dimensions.facts(w))
        .unwrap_or_else(|| crate::dimensions::facts_of(None, dimension))
}

/// Takes the difficulty, the overworld's clock and the moon over into the level's settings.
pub(crate) fn update_level_facts(level: &mut Level, global: &Global, dimension: &str) {
    level.settings.difficulty = level.values.difficulty();
    level.settings.overworld_clock_time = overworld_clock_time(level);
    level.settings.moon_brightness = moon_brightness(level, global, dimension);
}

/// `ServerLevel.getMoonBrightness`: dimensions with the `minecraft:moon` timeline follow it, the
/// others keep the attribute's default (`MoonPhase.FULL_MOON`).
pub(crate) fn moon_brightness(level: &Level, global: &Global, dimension: &str) -> f32 {
    /// `DimensionType.MOON_BRIGHTNESS_PER_PHASE`.
    const MOON_BRIGHTNESS: [f32; 8] = [1.0, 0.75, 0.5, 0.25, 0.0, 0.25, 0.5, 0.75];
    if !dimension_facts(global, dimension).timelines.moon {
        return 1.0;
    }
    let moon = {
        let clocks = level.values.clocks();
        clocks.timeline(names::timeline::MOON).and_then(|t| {
            clocks
                .clocks
                .get(t.clock)
                .map(|c| t.current_ticks(c.total_ticks))
        })
    }
    .unwrap_or(0);
    let phase = usize::try_from((moon / 24000).rem_euclid(8)).unwrap_or(0);
    MOON_BRIGHTNESS.get(phase).copied().unwrap_or(1.0)
}

/// `summon_entity` with `join_team`: the summoned entity joins the team of the entity the
/// effect ran on, if it has one (`addPlayerToTeam(spawned.getScoreboardName(), team)`).
fn join_team_of(level: &Level, global: &Global, entity: EntityId, summoned: EntityId) {
    let ents = &level.entities;
    let holder = |id: EntityId| match ents.player(id) {
        Some(p) => Some(p.profile.name.clone()),
        None => ents
            .store
            .get(id)
            .map(|e| hybrid_protocol::types::Uuid(e.uuid()).to_string()),
    };
    let (Some(of), Some(new)) = (holder(entity), holder(summoned)) else {
        return;
    };
    let Some(team) = crate::scoreboard::entity_team(&global.parts(), &of).map(|t| t.name) else {
        return;
    };
    if global.systems.game.scoreboard().join_team(&new, &team) {
        crate::scoreboard::flush(&global.parts());
    }
}
