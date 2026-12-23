//! What a world's rules, weather, clocks and difficulty are ([`WorldValues`]).

use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::rules::{Difficulty, GameRules, Rule};
use crate::state::survival::{clock::Clocks, weather::WeatherData};

/// The game rules, weather, clocks and difficulty of a world. All worlds hold the same parts
/// (Vanilla: one set for the server) or each has its own (Paper); the code that reads them asks
/// for its world's and does not know which. Cheap to clone; clones share the parts.
#[derive(Clone, Debug)]
pub struct WorldValues {
    /// The game rules.
    pub rules: Arc<GameRules>,
    weather: Arc<Mutex<WeatherData>>,
    clocks: Arc<Mutex<Clocks>>,
    /// The rules whose `advance_time` moves [`Self::clocks`]: those of the clocks' world.
    clock_rules: Arc<GameRules>,
    /// `Difficulty.getId`.
    difficulty: Arc<AtomicI32>,
}

impl Default for WorldValues {
    fn default() -> Self {
        WorldValues::new(
            GameRules::default(),
            WeatherData::default(),
            Clocks::default(),
            Difficulty::default(),
        )
    }
}

impl WorldValues {
    /// Values of their own.
    pub fn new(
        rules: GameRules,
        weather: WeatherData,
        clocks: Clocks,
        difficulty: Difficulty,
    ) -> WorldValues {
        let rules = Arc::new(rules);
        WorldValues {
            clock_rules: Arc::clone(&rules),
            rules,
            weather: Arc::new(Mutex::new(weather)),
            clocks: Arc::new(Mutex::new(clocks)),
            difficulty: Arc::new(AtomicI32::new(difficulty.id())),
        }
    }

    /// These values with the clocks of `of`.
    #[must_use]
    pub fn with_clocks_of(mut self, of: &WorldValues) -> WorldValues {
        self.clocks = Arc::clone(&of.clocks);
        self.clock_rules = Arc::clone(&of.clock_rules);
        self
    }

    /// The clocks, locked for one read or change.
    pub fn clocks(&self) -> MutexGuard<'_, Clocks> {
        self.clocks.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The weather timers, locked for one read or change.
    pub fn weather(&self) -> MutexGuard<'_, WeatherData> {
        self.weather.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The difficulty (`WorldData.getDifficulty`).
    pub fn difficulty(&self) -> Difficulty {
        Difficulty::from_id(self.difficulty.load(Ordering::Relaxed))
    }

    /// Sets the difficulty; [`LevelState::set_difficulty`] keeps hardcore worlds hard.
    ///
    /// [`LevelState::set_difficulty`]: ../../hybrid_server_state/level/struct.LevelState.html
    pub fn set_difficulty(&self, difficulty: Difficulty) {
        self.difficulty.store(difficulty.id(), Ordering::Relaxed);
    }

    /// Whether the clocks run (`advance_time` of the clocks' world).
    pub fn advance_time(&self) -> bool {
        self.clock_rules.bool(Rule::ADVANCE_TIME)
    }

    /// Whether both worlds have the same rules.
    pub fn same_rules(&self, other: &WorldValues) -> bool {
        Arc::ptr_eq(&self.rules, &other.rules)
    }

    /// Whether both worlds have the same weather.
    pub fn same_weather(&self, other: &WorldValues) -> bool {
        Arc::ptr_eq(&self.weather, &other.weather)
    }

    /// Whether both worlds have the same clocks.
    pub fn same_clocks(&self, other: &WorldValues) -> bool {
        Arc::ptr_eq(&self.clocks, &other.clocks)
    }

    /// Whether both worlds have the same difficulty.
    pub fn same_difficulty(&self, other: &WorldValues) -> bool {
        Arc::ptr_eq(&self.difficulty, &other.difficulty)
    }

    /// Takes over the values of `from` in place: everyone who holds these sees them.
    pub fn assign(&self, from: &WorldValues) {
        if !self.same_rules(from) {
            self.rules.assign(&from.rules);
        }
        if !self.same_weather(from) {
            let weather = from.weather().clone();
            *self.weather() = weather;
        }
        if !self.same_clocks(from) {
            let clocks = from.clocks().clone();
            *self.clocks() = clocks;
        }
        self.set_difficulty(from.difficulty());
    }
}
