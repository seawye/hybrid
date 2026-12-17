//! The night skip when enough players sleep, and the time skip it causes.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

impl ServerWorld {
    /// The night skip of `ServerLevel.tick`: enough players slept long enough. They wake,
    /// the dimension's clock moves to its `wake_up_from_sleep` marker (with `advance_time`)
    /// and rain stops (with `advance_weather`).
    pub(super) fn skip_night(&mut self, global: &Global) {
        use hybrid_game::survival::Rule;
        let hooks = crate::plugins::hooks(global, &self.dimension);
        if !hybrid_game::survival::skip_night(&mut self.level, &hooks) {
            return;
        }
        let (advance_time, advance_weather) = {
            let rules = global.world.level.rules();
            (
                rules.bool(Rule::ADVANCE_TIME),
                rules.bool(Rule::ADVANCE_WEATHER),
            )
        };
        let clock = global.world.dimensions.default_clock(self.id);
        if advance_time && let Some(clock) = clock {
            // `modifyClock` sends the clock whatever the marker did; a skip a plugin
            // cancelled changes nothing.
            let moved = if global
                .plugin
                .plugins
                .wants(hybrid_abi::events::event::TIME_SKIP)
            {
                self.time_skip(global, clock) == hybrid_game::survival::MoveResult::Moved
            } else {
                global
                    .world
                    .level
                    .clocks()
                    .move_to_marker(clock, "minecraft:wake_up_from_sleep");
                true
            };
            if moved {
                crate::survival::broadcast_time(
                    &global.parts(),
                    &crate::survival::clock_update(&global.world.level, clock),
                );
            }
        }
        if advance_weather && self.survival.weather.is_raining() {
            // `resetWeatherCycle`.
            let mut weather = global.world.level.weather();
            weather.rain_time = 0;
            weather.raining = false;
            weather.thunder_time = 0;
            weather.thundering = false;
        }
    }

    /// `moveToTimeMarker(wake_up_from_sleep)` of the night skip as plugins allow it
    /// (`TIME_SKIP`, Bukkit's `TimeSkipEvent`): cancelled, the time stays; handlers may change
    /// the ticks skipped.
    pub(super) fn time_skip(
        &mut self,
        global: &Global,
        clock: usize,
    ) -> hybrid_game::survival::MoveResult {
        use hybrid_game::survival::MoveResult;
        /// The most ticks a plugin may skip at once (a thousand days).
        const MAX_SKIP: i64 = 24_000_000;
        let skip = {
            let clocks = global.world.level.clocks();
            let Some(c) = clocks.clocks.get(clock) else {
                return MoveResult::NoTimeMarkerFound;
            };
            let Some(marker) = c.marker("minecraft:wake_up_from_sleep") else {
                return MoveResult::NoTimeMarkerFound;
            };
            if marker.occurs_at(c.total_ticks) {
                return MoveResult::NotMoved;
            }
            marker.resolve_time_to_move_to(c.total_ticks) - c.total_ticks
        };
        let mut ev = hybrid_game::hooks::Event {
            value: skip,
            ..hybrid_game::hooks::Event::new(hybrid_game::hooks::EventKind::TimeSkip)
        };
        let frame = std::sync::Arc::clone(&self.frame);
        crate::plugins::hooks(global, &self.dimension.clone()).event_in(
            Some(&mut crate::plugins::PluginWorld(self, &*frame)),
            &mut ev,
        );
        if ev.cancelled {
            return MoveResult::NotMoved;
        }
        let mut clocks = global.world.level.clocks();
        let Some(total) = clocks.ticks(clock) else {
            return MoveResult::NoTimeMarkerFound;
        };
        let skip = ev.value.clamp(0, MAX_SKIP);
        clocks.set_total_ticks(clock, total.saturating_add(skip));
        MoveResult::Moved
    }
}
