//! The game test framework of `/test` and the test instance blocks (Vanilla's
//! `net.minecraft.gametest.framework`): the `minecraft:test_instance` and
//! `minecraft:test_environment` registries of the data packs, the runner with its batches,
//! environments, retries and reports, and the ticker.
//!
//! The ticker of a server is one (`GameTestTicker.SINGLETON`); its tests tick at the end of the
//! tick of the world they are in, so a run never needs a main thread. A batch whose world is
//! not the one starting it is spawned by its own world on its next tick.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_data::names;
use hybrid_platform::time::Instant;
use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::Value;
use hybrid_base::{Aabb, BlockPos};
use hybrid_data::registry::qualify;

use hybrid_game::block::test_instance::{self, Action, BlockBox, TestShape, action};
use hybrid_game::level::Level;
use hybrid_game::survival::{Difficulty, Rule};
use hybrid_protocol::packets::play::clientbound::{SystemChat, TestInstanceBlockStatus};
use hybrid_protocol::text::{Arg, Color, Component, NamedColor};
use hybrid_worldgen::template::transform::Rotation;

use super::Env;
use super::source::{CommandSource, SourceKind};
use crate::Parts;
use crate::WorldId;
use crate::player_list::Uuid;

mod commands;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use commands::*;
mod execution;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use execution::*;

/// `TEST_NEARBY_SEARCH_RADIUS`.
const NEARBY_RADIUS: i32 = 15;
/// `TEST_FULL_SEARCH_RADIUS`.
const FULL_RADIUS: i32 = 250;
/// `GameTestBatchFactory.MAX_TESTS_PER_BATCH`.
const MAX_TESTS_PER_BATCH: usize = 50;
/// `GameTestRunner.DEFAULT_TESTS_PER_ROW`.
pub const DEFAULT_TESTS_PER_ROW: i32 = 8;

// --- Registries ------------------------------------------------------------------------------

/// A `Holder<TestEnvironmentDefinition>`: a registry entry or an inline definition.
#[derive(Clone, Debug, PartialEq)]
enum EnvRef {
    Id(String),
    Inline(Box<EnvDef>),
}

impl EnvRef {
    /// `getRegisteredName`.
    fn registered_name(&self) -> String {
        match self {
            EnvRef::Id(id) => id.clone(),
            EnvRef::Inline(_) => "[unregistered]".to_owned(),
        }
    }
}

/// `TestEnvironmentDefinition.Weather.Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WeatherType {
    Clear,
    Rain,
    Thunder,
}

impl WeatherType {
    fn apply(self, global: &Parts<'_>) {
        let mut data = global.world.level.weather();
        match self {
            WeatherType::Clear => data.set(100_000, 0, false, false),
            WeatherType::Rain => data.set(0, 100_000, true, false),
            WeatherType::Thunder => data.set(0, 100_000, true, true),
        }
    }
}

/// `TestEnvironmentDefinition`.
#[derive(Clone, Debug, PartialEq)]
enum EnvDef {
    AllOf(Vec<EnvRef>),
    ClockTime {
        clock: String,
        time: i32,
    },
    Difficulty(Difficulty),
    Function {
        setup: Option<String>,
        teardown: Option<String>,
    },
    GameRules(Vec<(String, i32)>),
    Timelines,
    Weather(WeatherType),
}

/// A `GameTestInstance` of the registry.
#[derive(Clone, Debug, PartialEq)]
pub struct TestDef {
    /// The registry id.
    pub id: String,
    /// `function` tests: the test function; `None` for `block_based` tests.
    function: Option<String>,
    environment: EnvRef,
    dimension: String,
    structure: String,
    max_ticks: i32,
    setup_ticks: i32,
    required: bool,
    rotation: Rotation,
    max_attempts: i32,
    required_successes: i32,
    sky_access: bool,
    padding: i32,
}

impl TestDef {
    fn shape(&self) -> TestShape {
        TestShape {
            rotation: self.rotation,
            padding: self.padding,
            sky_access: self.sky_access,
        }
    }

    fn world(&self, global: &Parts<'_>) -> Option<WorldId> {
        global.world.dimensions.world(&self.dimension)
    }

    /// `describe`: the rows of the test instance screen.
    fn describe(&self) -> Component {
        let row = |key: &str, value: Component| {
            Component::translatable(key, vec![value.color(Color::Named(NamedColor::Blue))])
                .append(Component::text("\n"))
        };
        let kind = if self.function.is_some() {
            "test_instance.type.function"
        } else {
            "test_instance.type.block_based"
        };
        let mut out = row(
            "test_instance.description.type",
            Component::translatable(kind, vec![]),
        );
        if let Some(function) = &self.function {
            out = out.append(row(
                "test_instance.description.function",
                Component::text(function.clone()),
            ));
        }
        out.append(row(
            "test_instance.description.structure",
            Component::text(self.structure.clone()),
        ))
        .append(row(
            "test_instance.description.batch",
            Component::text(self.environment.registered_name()),
        ))
        .append(row(
            "test_instance.description.dimension",
            Component::text(self.dimension.clone()),
        ))
    }
}

/// The test registries of the data packs.
#[derive(Debug, Default)]
pub struct Registry {
    tests: Vec<Arc<TestDef>>,
    environments: BTreeMap<String, EnvDef>,
}

impl Registry {
    fn get(&self, id: &str) -> Option<&Arc<TestDef>> {
        self.tests.iter().find(|t| t.id == id)
    }

    fn environment<'r>(&'r self, env: &'r EnvRef) -> Option<&'r EnvDef> {
        match env {
            EnvRef::Id(id) => self.environments.get(id),
            EnvRef::Inline(def) => Some(def),
        }
    }

    fn load(global: &Parts<'_>) -> Registry {
        let mut out = Registry::default();
        let Some(packs) = global.systems.packs.loaded() else {
            return out;
        };
        if let Some(reg) = packs.registry(names::registry::TEST_ENVIRONMENT) {
            for e in reg.entries() {
                match serde_json::from_str::<Value>(e.json.get())
                    .ok()
                    .and_then(|v| parse_env(&v))
                {
                    Some(def) => {
                        out.environments.insert(e.id.clone(), def);
                    }
                    None => log::error!("Couldn't parse test environment {}", e.id),
                }
            }
        }
        if let Some(reg) = packs.registry(names::registry::TEST_INSTANCE) {
            for e in reg.entries() {
                match serde_json::from_str::<Value>(e.json.get())
                    .ok()
                    .and_then(|v| parse_test(&e.id, &v))
                {
                    Some(def) => out.tests.push(Arc::new(def)),
                    None => log::error!("Couldn't parse test instance {}", e.id),
                }
            }
        }
        out
    }
}

fn parse_env_ref(v: &Value) -> Option<EnvRef> {
    match v {
        Value::String(id) => Some(EnvRef::Id(qualify(id).into_owned())),
        Value::Object(_) => parse_env(v).map(|d| EnvRef::Inline(Box::new(d))),
        _ => None,
    }
}

fn parse_env(v: &Value) -> Option<EnvDef> {
    let kind = qualify(v.get("type")?.as_str()?);
    let string = |name: &str| {
        v.get(name)
            .and_then(Value::as_str)
            .map(|s| qualify(s).into_owned())
    };
    Some(match &*kind {
        names::test_environment_definition_type::ALL_OF => EnvDef::AllOf(
            v.get("definitions")?
                .as_array()?
                .iter()
                .map(parse_env_ref)
                .collect::<Option<Vec<_>>>()?,
        ),
        names::test_environment_definition_type::CLOCK_TIME => EnvDef::ClockTime {
            clock: string("clock")?,
            time: i32::try_from(v.get("time")?.as_i64()?)
                .ok()
                .filter(|t| *t >= 0)?,
        },
        names::test_environment_definition_type::DIFFICULTY => {
            EnvDef::Difficulty(match v.get("difficulty")?.as_str()? {
                "peaceful" => Difficulty::Peaceful,
                "easy" => Difficulty::Easy,
                "normal" => Difficulty::Normal,
                "hard" => Difficulty::Hard,
                _ => return None,
            })
        }
        names::test_environment_definition_type::FUNCTION => EnvDef::Function {
            setup: string("setup"),
            teardown: string("teardown"),
        },
        names::test_environment_definition_type::GAME_RULES => EnvDef::GameRules(
            v.get("rules")?
                .as_object()?
                .iter()
                .map(|(k, value)| {
                    let value = match value {
                        Value::Bool(b) => i32::from(*b),
                        Value::Number(n) => i32::try_from(n.as_i64()?).ok()?,
                        _ => return None,
                    };
                    Some((qualify(k).into_owned(), value))
                })
                .collect::<Option<Vec<_>>>()?,
        ),
        names::test_environment_definition_type::TIMELINE_ATTRIBUTES => EnvDef::Timelines,
        names::test_environment_definition_type::WEATHER => {
            EnvDef::Weather(match v.get("weather")?.as_str()? {
                "clear" => WeatherType::Clear,
                "rain" => WeatherType::Rain,
                "thunder" => WeatherType::Thunder,
                _ => return None,
            })
        }
        _ => return None,
    })
}

fn parse_test(id: &str, v: &Value) -> Option<TestDef> {
    let kind = qualify(v.get("type")?.as_str()?);
    let function = match &*kind {
        names::test_environment_definition_type::FUNCTION => {
            Some(qualify(v.get("function")?.as_str()?).into_owned())
        }
        names::test_instance_type::BLOCK_BASED => None,
        _ => return None,
    };
    let int = |name: &str, default: Option<i64>| -> Option<i32> {
        match v.get(name) {
            Some(n) => i32::try_from(n.as_i64()?).ok(),
            None => default.and_then(|d| i32::try_from(d).ok()),
        }
    };
    let bool = |name: &str, default: bool| v.get(name).and_then(Value::as_bool).unwrap_or(default);
    let positive = |n: i32| (n > 0).then_some(n);
    Some(TestDef {
        id: id.to_owned(),
        function,
        environment: parse_env_ref(v.get("environment")?)?,
        dimension: v.get("dimension").and_then(Value::as_str).map_or_else(
            || names::dimension::OVERWORLD.to_owned(),
            |d| qualify(d).into_owned(),
        ),
        structure: qualify(v.get("structure")?.as_str()?).into_owned(),
        max_ticks: positive(int("max_ticks", None)?)?,
        setup_ticks: int("setup_ticks", Some(0)).filter(|n| *n >= 0)?,
        required: bool("required", true),
        rotation: match v.get("rotation") {
            Some(r) => Rotation::ALL
                .into_iter()
                .find(|x| test_instance::rotation_name(*x) == r.as_str().unwrap_or(""))?,
            None => Rotation::None,
        },
        max_attempts: positive(int("max_attempts", Some(1))?)?,
        required_successes: positive(int("required_successes", Some(1))?)?,
        sky_access: bool("sky_access", false),
        padding: int("padding", Some(0)).filter(|n| (0..=128).contains(n))?,
    })
}

// --- Test runs -------------------------------------------------------------------------------

/// `RetryOptions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retry {
    tries: i32,
    halt_on_failure: bool,
}

impl Retry {
    /// `noRetries`.
    pub const NONE: Retry = Retry {
        tries: 1,
        halt_on_failure: true,
    };

    pub fn new(tries: i32, halt_on_failure: bool) -> Retry {
        Retry {
            tries,
            halt_on_failure,
        }
    }

    fn unlimited(self) -> bool {
        self.tries < 1
    }

    fn has_tries_left(self, attempts: i32, successes: i32) -> bool {
        let failures = attempts != successes;
        let more = self.unlimited() || attempts < self.tries;
        more && (!failures || !self.halt_on_failure)
    }

    fn has_retries(self) -> bool {
        self.tries != 1
    }
}

/// `GameTestException` and its kinds.
#[derive(Clone, Debug, PartialEq)]
enum TestError {
    /// `GameTestAssertException`.
    Assert { message: Component, tick: i32 },
    /// `GameTestAssertPosException`.
    Pos {
        message: Component,
        absolute: BlockPos,
        relative: BlockPos,
        tick: i32,
    },
    /// `GameTestTimeoutException`.
    Timeout(Component),
    /// `UnknownGameTestException`: the message of what went wrong.
    Unknown(String),
}

impl TestError {
    /// `getDescription`.
    fn description(&self) -> Component {
        match self {
            TestError::Assert { message, tick } => Component::translatable_args(
                "test.error.tick",
                vec![Arg::Component(Box::new(message.clone())), Arg::Int(*tick)],
            ),
            TestError::Pos {
                message,
                absolute,
                relative,
                tick,
            } => Component::translatable_args(
                "test.error.position",
                vec![
                    Arg::Component(Box::new(message.clone())),
                    Arg::Int(absolute.x),
                    Arg::Int(absolute.y),
                    Arg::Int(absolute.z),
                    Arg::Int(relative.x),
                    Arg::Int(relative.y),
                    Arg::Int(relative.z),
                    Arg::Int(*tick),
                ],
            ),
            TestError::Timeout(message) => message.clone(),
            TestError::Unknown(reason) => Component::translatable_args(
                "test.error.unknown",
                vec![Arg::String(reason.clone())],
            ),
        }
    }

    /// `getMessage`.
    fn message(&self, frame: &dyn crate::CommandFrame) -> String {
        match self {
            TestError::Unknown(reason) => reason.clone(),
            _ => frame.english(&self.description()),
        }
    }
}

/// `ReportGameListener`: shared by a test and its reruns.
#[derive(Clone, Copy, Debug, Default)]
struct Report {
    attempts: i32,
    successes: i32,
}

/// `GameTestInfo`.
#[derive(Debug)]
struct Info {
    test: Arc<TestDef>,
    world: WorldId,
    pos: Option<BlockPos>,
    extra_rotation: Rotation,
    retry: Retry,
    placed: bool,
    chunks_loaded: bool,
    tick: i32,
    started: bool,
    done: bool,
    error: Option<TestError>,
    started_at: Option<Instant>,
    run_ms: u128,
    /// The `onEachTick` checks of a block based test: the next tick to check and the end.
    checks: Option<(i32, i32)>,
    report: usize,
    /// In the run's summary tracker.
    tracked: bool,
    /// In the current batch's tracker.
    in_batch: bool,
}

impl Info {
    fn new(test: Arc<TestDef>, world: WorldId, extra_rotation: Rotation, retry: Retry) -> Info {
        Info {
            test,
            world,
            pos: None,
            extra_rotation,
            retry,
            placed: false,
            chunks_loaded: false,
            tick: 0,
            started: false,
            done: false,
            error: None,
            started_at: None,
            run_ms: 0,
            checks: None,
            report: 0,
            tracked: false,
            in_batch: false,
        }
    }

    /// `getRotation`.
    fn rotation(&self) -> Rotation {
        self.test.rotation.rotated(self.extra_rotation)
    }

    fn fail(&mut self, message: Component) {
        self.error = Some(TestError::Assert {
            message,
            tick: self.tick,
        });
    }

    fn finish(&mut self) {
        if !self.done {
            self.done = true;
            if let Some(at) = self.started_at.take() {
                self.run_ms = at.elapsed().as_millis();
            }
        }
    }

    fn run_time(&self) -> u128 {
        self.started_at
            .map_or(self.run_ms, |at| at.elapsed().as_millis())
    }
}

/// A batch (`GameTestBatch`).
#[derive(Debug)]
struct Batch {
    index: usize,
    tests: Vec<usize>,
    environment: EnvRef,
    world: WorldId,
}

/// `TestEnvironmentDefinition.Activation`.
#[derive(Debug)]
enum Activation {
    AllOf(Vec<Activation>),
    Clock { clock: usize, previous: i64 },
    Difficulty(Difficulty),
    Function(Option<String>),
    Rules(Vec<(Rule, i32)>),
    None,
    Weather(WeatherType),
}

/// Where new tests are built (`StructureSpawner`).
#[derive(Debug)]
enum Spawner {
    /// `IN_PLACE`.
    InPlace,
    /// `NOT_SET`.
    NotSet,
    /// The same spawner as the one for new tests (`/test verify`).
    SameAsNew,
    /// `StructureGridSpawner`, one grid per world.
    Grid(Grid),
}

#[derive(Debug)]
struct Grid {
    tests_per_row: i32,
    clear_on_batch: bool,
    /// `firstTestNorthWestCorner` per world.
    first: BTreeMap<u16, BlockPos>,
    grids: BTreeMap<u16, GridState>,
}

#[derive(Debug)]
struct GridState {
    first: BlockPos,
    next: BlockPos,
    row: Aabb,
    row_count: i32,
    last_batch: Vec<usize>,
}

/// `new AABB(pos)`.
fn block_aabb(p: BlockPos) -> Aabb {
    BlockBox { min: p, max: p }.aabb()
}

fn minmax(a: Aabb, b: Aabb) -> Aabb {
    Aabb::new(
        a.min_x.min(b.min_x),
        a.min_y.min(b.min_y),
        a.min_z.min(b.min_z),
        a.max_x.max(b.max_x),
        a.max_y.max(b.max_y),
        a.max_z.max(b.max_z),
    )
}

fn size_i(v: f64) -> i32 {
    v as i32
}

/// `GameTestRunner`.
struct Runner {
    infos: Vec<Info>,
    reports: Vec<Report>,
    batches: Vec<Batch>,
    /// The batch that was started last.
    current: Option<usize>,
    /// A batch that waits for its world to tick.
    pending: Option<usize>,
    rerun: Vec<usize>,
    stopped: bool,
    environment: Option<Activation>,
    existing: Spawner,
    new: Spawner,
    halt_on_error: bool,
    clear_between_batches: bool,
    max_per_batch: usize,
    /// `trackAndStartRunner`'s source (batch and summary messages).
    source: CommandSource,
    /// The dimensions of `TestSummaryDisplayer`.
    dimensions: Vec<WorldId>,
}

/// `GameTestTicker.State`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum TickerState {
    #[default]
    Idle,
    Running,
    Halting,
}

/// The game tests of the server (`GameTestTicker.SINGLETON`, `FailedTestTracker`).
#[derive(Default)]
pub struct GameTests {
    registry: Option<Arc<Registry>>,
    runner: Option<Runner>,
    ticking: Vec<usize>,
    state: TickerState,
    /// `LAST_FAILED_TESTS`.
    failed: Vec<Arc<TestDef>>,
}

/// What a step leaves to do once the game tests are unlocked: functions of test environments
/// (they may run `/test` themselves).
#[derive(Debug, Default)]
struct Deferred {
    functions: Vec<String>,
}

impl Deferred {
    fn run(self, env: &mut Env<'_>) {
        for id in self.functions {
            let library = env.global.systems.game.functions();
            let Some(function) = library.get(&id).cloned() else {
                log::error!("Test Batch failed for non-existent function {id}");
                continue;
            };
            let mut source = CommandSource::new(
                env.frame.arc(),
                SourceKind::Console,
                crate::syntax::level::GAMEMASTERS,
                env.world,
                env.global.systems.game.spawn(),
                (0.0, 0.0),
                None,
            );
            source.silent = true;
            super::functions::run_function(&function, &source, env);
        }
    }
}

/// The step a world takes with the game tests locked.
struct Step<'e, 'a> {
    env: &'e mut Env<'a>,
    deferred: Deferred,
}

impl GameTests {
    fn registry(&mut self, global: &Parts<'_>) -> Arc<Registry> {
        Arc::clone(
            self.registry
                .get_or_insert_with(|| Arc::new(Registry::load(global))),
        )
    }

    /// `GameTestTicker.clear`.
    fn clear(&mut self, step: &mut Step<'_, '_>) {
        if self.state != TickerState::Idle {
            self.state = TickerState::Halting;
            return;
        }
        self.ticking.clear();
        if let Some(mut runner) = self.runner.take() {
            runner.stopped = true;
            end_environment(&mut runner, step);
        }
    }
}

/// Runs `f` with the game tests locked, then what it deferred.
fn with_tests<R>(env: &mut Env<'_>, f: impl FnOnce(&mut GameTests, &mut Step<'_, '_>) -> R) -> R {
    let global: &Parts<'_> = env.global;
    let (result, deferred) = {
        let mut tests = global.systems.game.game_tests();
        let mut step = Step {
            env,
            deferred: Deferred::default(),
        };
        let result = f(&mut tests, &mut step);
        (result, step.deferred)
    };
    deferred.run(env);
    result
}

/// Sends `message` to an online player that accepts system messages.
fn tell_player(global: &Parts<'_>, uuid: u128, message: Component) {
    if let Some((sink, inbox)) = global.roster.players.connection(Uuid(uuid)) {
        let accepts = inbox
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .accepts_system(false);
        if accepts {
            sink.send(&SystemChat {
                content: message,
                overlay: false,
            });
        }
    }
}

/// `ReportGameListener.say`: to every player.
fn say(global: &Parts<'_>, color: NamedColor, text: String) {
    global.roster.players.broadcast_system(
        Component::text(text).color(Color::Named(color)),
        false,
        None,
    );
}

/// The server as a source (`createCommandSourceStack`).
fn server_source(global: &Parts<'_>, frame: &dyn crate::CommandFrame) -> CommandSource {
    CommandSource::new(
        frame.arc(),
        SourceKind::Console,
        4,
        WorldId(0),
        global.systems.game.spawn(),
        (0.0, 0.0),
        None,
    )
}

// --- Environments ----------------------------------------------------------------------------

fn activate(def: &EnvDef, registry: &Registry, step: &mut Step<'_, '_>) -> Activation {
    let global = step.env.global;
    match def {
        EnvDef::AllOf(list) => Activation::AllOf(
            list.iter()
                .map(|r| match registry.environment(r) {
                    Some(d) => activate(d, registry, step),
                    None => Activation::None,
                })
                .collect(),
        ),
        EnvDef::ClockTime { clock, time } => {
            let mut clocks = global.world.level.clocks();
            let Some(index) = clocks.index(clock) else {
                return Activation::None;
            };
            let previous = clocks.total_ticks(index);
            clocks.set_total_ticks(index, i64::from(*time));
            drop(clocks);
            clock_changed(global, index);
            Activation::Clock {
                clock: index,
                previous,
            }
        }
        EnvDef::Difficulty(d) => {
            let previous = global.world.level.difficulty();
            set_difficulty(global, *d);
            Activation::Difficulty(previous)
        }
        EnvDef::Function { setup, teardown } => {
            if let Some(f) = setup {
                step.deferred.functions.push(f.clone());
            }
            Activation::Function(teardown.clone())
        }
        EnvDef::GameRules(rules) => {
            let rules: Vec<(Rule, i32)> = rules
                .iter()
                .filter_map(|(name, v)| {
                    Rule::by_name(name.strip_prefix("minecraft:").unwrap_or(name)).map(|r| (r, *v))
                })
                .collect();
            let previous = {
                let current = global.world.level.rules();
                rules.iter().map(|(r, _)| (*r, current.get(*r))).collect()
            };
            set_rules(global, step.env.frame, &rules);
            Activation::Rules(previous)
        }
        // Environment attribute timelines are not modelled.
        EnvDef::Timelines => Activation::None,
        EnvDef::Weather(w) => {
            let previous = {
                let data = global.world.level.weather();
                if data.thundering {
                    WeatherType::Thunder
                } else if data.raining {
                    WeatherType::Rain
                } else {
                    WeatherType::Clear
                }
            };
            w.apply(global);
            Activation::Weather(previous)
        }
    }
}

fn teardown(activation: Activation, step: &mut Step<'_, '_>) {
    let global = step.env.global;
    match activation {
        Activation::AllOf(list) => {
            for a in list.into_iter().rev() {
                teardown(a, step);
            }
        }
        Activation::Clock { clock, previous } => {
            global.world.level.clocks().set_total_ticks(clock, previous);
            clock_changed(global, clock);
        }
        Activation::Difficulty(d) => set_difficulty(global, d),
        Activation::Function(f) => {
            if let Some(f) = f {
                step.deferred.functions.push(f);
            }
        }
        Activation::Rules(rules) => set_rules(global, step.env.frame, &rules),
        Activation::None => {}
        Activation::Weather(w) => w.apply(global),
    }
}

fn clock_changed(global: &Parts<'_>, clock: usize) {
    crate::world_sync::broadcast_time(
        global,
        &crate::world_sync::clock_update(&global.world.level, clock),
    );
}

/// `MinecraftServer.setDifficulty(difficulty, true)`.
fn set_difficulty(global: &Parts<'_>, difficulty: Difficulty) {
    global.world.level.set_difficulty(difficulty);
    global.roster.players.broadcast(
        &crate::world_sync::change_difficulty(&global.world.level),
        None,
    );
}

/// `GameRules.setAll(map, server)` with the rules' change callbacks.
fn set_rules(global: &Parts<'_>, frame: &dyn crate::CommandFrame, rules: &[(Rule, i32)]) {
    for &(rule, value) in rules {
        let changed = {
            let mut current = global.world.level.rules_mut();
            let changed = current.get(rule) != value;
            current.set(rule, value);
            changed
        };
        if !changed {
            continue;
        }
        super::survival::on_game_rule_changed(global, frame, rule, value);
    }
}

fn end_environment(runner: &mut Runner, step: &mut Step<'_, '_>) {
    if let Some(a) = runner.environment.take() {
        teardown(a, step);
    }
}

// --- Test instance blocks --------------------------------------------------------------------

fn shape_of(registry: &Registry, level: &Level, pos: BlockPos) -> TestShape {
    test_instance::get(level, pos)
        .and_then(|t| t.data.test.as_deref())
        .and_then(|id| registry.get(id))
        .map(|t| t.shape())
        .unwrap_or_default()
}

/// `getStructureTemplate(level, test)`.
fn template_of(
    registry: &Registry,
    level: &Level,
    test: &str,
) -> Option<Arc<hybrid_worldgen::template::structure::StructureTemplate>> {
    level.structure_template(&registry.get(test)?.structure)
}

/// `TestInstanceBlockEntity.placeStructure()`: whether the test had a structure.
fn place_test_structure(registry: &Registry, level: &mut Level, pos: BlockPos) -> bool {
    let Some(test) = test_instance::get(level, pos).and_then(|t| t.data.test.clone()) else {
        return false;
    };
    let Some(template) = template_of(registry, level, &test) else {
        return false;
    };
    let shape = shape_of(registry, level, pos);
    test_instance::place_structure(level, pos, shape, &template);
    true
}

fn coords(pos: BlockPos) -> Vec<Arg> {
    vec![Arg::Int(pos.x), Arg::Int(pos.y), Arg::Int(pos.z)]
}

/// `TestInstanceBlockEntity.resetTest`.
fn reset_test(
    registry: &Registry,
    level: &mut Level,
    pos: BlockPos,
    feedback: &mut dyn FnMut(Component),
) {
    let shape = shape_of(registry, level, pos);
    let template = test_instance::get(level, pos)
        .and_then(|t| t.data.test.clone())
        .and_then(|test| template_of(registry, level, &test));
    test_instance::reset_test(level, pos, shape, template.as_ref(), feedback);
}

/// `TestInstanceBlockEntity.saveTest`.
fn save_test(
    registry: &Registry,
    level: &mut Level,
    pos: BlockPos,
    feedback: &mut dyn FnMut(Component),
) -> Option<String> {
    let shape = shape_of(registry, level, pos);
    let structure = test_instance::get(level, pos)
        .and_then(|t| t.data.test.as_deref())
        .and_then(|id| registry.get(id))
        .map(|t| t.structure.clone());
    test_instance::save_test(level, pos, shape, structure, feedback)
}

/// `TestInstanceBlockEntity.exportTest`: a dedicated server has no test structure directory.
fn export_test(
    registry: &Registry,
    level: &mut Level,
    pos: BlockPos,
    feedback: &mut dyn FnMut(Component),
) -> bool {
    if save_test(registry, level, pos, feedback).is_none() {
        return false;
    }
    feedback(
        Component::text("Test structure exporting is disabled")
            .color(Color::Named(NamedColor::Red)),
    );
    true
}

/// `handleTestInstanceBlockAction` of the queued packets of the tick.
pub fn handle_actions(env: &mut Env<'_>) {
    if env.level.test_instance_actions.is_empty() {
        return;
    }
    let actions = std::mem::take(&mut env.level.test_instance_actions);
    for a in actions {
        handle_action(env, a);
    }
}

fn handle_action(env: &mut Env<'_>, a: Action) {
    let global = env.global;
    if test_instance::get(env.level, a.pos).is_none() {
        return;
    }
    let player = a.player;
    let mut feedback = |m: Component| tell_player(global, player, m);
    if a.action == action::QUERY || a.action == action::INIT {
        let registry = with_tests(env, |tests, step| tests.registry(step.env.global));
        let test = a.data.test.as_deref().and_then(|id| registry.get(id));
        let status = match test {
            Some(t) => t.describe(),
            None => Component::translatable("test_instance.description.no_test", vec![])
                .color(Color::Named(NamedColor::Red)),
        };
        let size = if a.action == action::QUERY {
            a.data
                .test
                .as_deref()
                .and_then(|t| template_of(&registry, env.level, t))
                .map(|t| {
                    let s = t.size();
                    [s.x, s.y, s.z]
                })
        } else {
            None
        };
        if let Some((sink, _)) = global.roster.players.connection(Uuid(player)) {
            sink.send(&TestInstanceBlockStatus { status, size });
        }
        return;
    }
    test_instance::set(env.level, a.pos, a.data);
    let registry = with_tests(env, |tests, step| tests.registry(step.env.global));
    match a.action {
        action::RESET => reset_test(&registry, env.level, a.pos, &mut feedback),
        action::SAVE => {
            save_test(&registry, env.level, a.pos, &mut feedback);
        }
        action::EXPORT => {
            export_test(&registry, env.level, a.pos, &mut feedback);
        }
        action::RUN => run_test_block(env, a.pos, &mut feedback),
        _ => {}
    }
    env.level.send_block_entity_updated(a.pos);
}

/// `TestInstanceBlockEntity.runTest`.
fn run_test_block(env: &mut Env<'_>, pos: BlockPos, feedback: &mut dyn FnMut(Component)) {
    with_tests(env, |tests, step| {
        let registry = tests.registry(step.env.global);
        let level = &mut *step.env.level;
        let Some(block) = test_instance::get(level, pos) else {
            return;
        };
        let test = block
            .data
            .test
            .as_deref()
            .and_then(|id| registry.get(id))
            .cloned();
        let rotation = block.data.rotation;
        let Some(test) = test else {
            feedback(
                Component::translatable_args("test_instance_block.error.no_test", coords(pos))
                    .color(Color::Named(NamedColor::Red)),
            );
            return;
        };
        if !place_test_structure(&registry, level, pos) {
            feedback(
                Component::translatable_args(
                    "test_instance_block.error.no_test_structure",
                    coords(pos),
                )
                .color(Color::Named(NamedColor::Red)),
            );
            return;
        }
        test_instance::clear_error_markers(level, pos);
        tests.clear(step);
        tests.failed.clear();
        feedback(Component::translatable_args(
            "test_instance_block.starting",
            vec![Arg::String(test.id.clone())],
        ));
        let world = step.env.world;
        let mut info = Info::new(Arc::clone(&test), world, rotation, Retry::NONE);
        info.pos = Some(pos);
        let source = server_source(step.env.global, env.frame);
        let runner = Runner::from_infos(
            vec![info],
            MAX_TESTS_PER_BATCH,
            Spawner::InPlace,
            Spawner::NotSet,
            false,
            false,
            source,
        );
        track_and_start(tests, step, runner);
    });
}

// --- The runner ------------------------------------------------------------------------------

impl std::fmt::Debug for GameTests {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameTests").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_instance_registry_entries_parse() {
        let v: Value = serde_json::from_str(
            r#"{"type":"minecraft:function","environment":"minecraft:default",
            "function":"minecraft:always_pass","max_ticks":1,"required":false,
            "setup_ticks":1,"structure":"minecraft:empty"}"#,
        )
        .expect("json");
        let t = parse_test("minecraft:always_pass", &v).expect("parses");
        assert_eq!(t.function.as_deref(), Some("minecraft:always_pass"));
        assert_eq!(t.environment, EnvRef::Id("minecraft:default".into()));
        assert_eq!((t.max_ticks, t.setup_ticks, t.required), (1, 1, false));
        assert_eq!(t.dimension, "minecraft:overworld");
        let v: Value =
            serde_json::from_str(r#"{"type":"minecraft:all_of","definitions":[]}"#).expect("json");
        assert_eq!(parse_env(&v), Some(EnvDef::AllOf(Vec::new())));
        let v: Value = serde_json::from_str(
            r#"{"type":"block_based","environment":{"type":"weather","weather":"rain"},
            "structure":"a:b","max_ticks":0}"#,
        )
        .expect("json");
        assert_eq!(parse_test("a:b", &v), None);
    }

    #[test]
    fn retry_options_like_vanilla() {
        assert!(!Retry::NONE.has_retries());
        assert!(!Retry::NONE.has_tries_left(1, 1));
        let until_failed = Retry::new(0, true);
        assert!(until_failed.has_tries_left(5, 5));
        assert!(!until_failed.has_tries_left(5, 4));
        assert!(Retry::new(3, false).has_tries_left(2, 0));
        assert!(wildcard("minecraft:a/two", "minecraft:a/*"));
        assert!(wildcard("minecraft:a/two", "*:a/t?o"));
        assert!(!wildcard("minecraft:b/two", "minecraft:a/*"));
    }
}
