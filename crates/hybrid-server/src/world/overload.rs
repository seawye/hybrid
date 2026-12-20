//! The overload regulator of a world (`performance.overload`): while the world ticks are
//! slower than `tick-millis` on average over a whole `step-seconds`, the world sheds load one
//! level at a time (a slower chunk load rate of the players, rarer natural spawn rounds, no
//! wake-ups of inactive mobs, a smaller path finding budget, a shorter simulation distance)
//! and gives the levels back in reverse order once ticks are fast again. A tick counts at most
//! twice `tick-millis` towards the average: single slow ticks (a collection of a plugin's JVM,
//! a burst of chunks) never shed load, only load that lasts.
//!
//! Each world has its own regulator (no shared state, tile-ready); it costs one addition per
//! tick.

use hybrid_config::OverloadRules;
use hybrid_platform::limits::HeldMemory;

/// One level of the regulator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// The players' chunk load rate divided by `n`.
    LoadRate(u16),
    /// Natural spawn rounds `n` times rarer.
    SpawnInterval(u16),
    /// No wake-ups of inactive mobs.
    PauseWakeUps,
    /// The path finding budget divided by `n`.
    PathBudget(u16),
    /// The simulation distance lowered to `n` chunks.
    SimulationDistance(u8),
}

/// What the levels in force change; the default changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Relief {
    /// Divisor of the players' chunk load rate.
    pub(crate) load_rate_divisor: u16,
    /// Factor on the natural spawn intervals.
    pub(crate) spawn_interval_scale: u16,
    /// Inactive mobs are not woken up.
    pub(crate) pause_wake_ups: bool,
    /// Divisor of the path finding budget.
    pub(crate) path_budget_divisor: u16,
    /// The simulation distance in chunks; `None` keeps the world's own.
    pub(crate) simulation_distance: Option<u8>,
}

impl Default for Relief {
    fn default() -> Self {
        Relief {
            load_rate_divisor: 1,
            spawn_interval_scale: 1,
            pause_wake_ups: false,
            path_budget_divisor: 1,
            simulation_distance: None,
        }
    }
}

/// What of a world the regulator can limit further only when it is limited already.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Limited {
    /// The path finding budget (`performance.mobs.path-nodes-per-tick`).
    pub(crate) paths: bool,
    /// The players' chunk load rate (`performance.chunks.player-max-load-rate`; without one the
    /// regulator's step introduces [`super::tickets::OVERLOAD_LOAD_RATE`]).
    pub(crate) loads: bool,
}

/// A level change of [`Regulator::update`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LevelChange {
    pub(crate) from: usize,
    pub(crate) to: usize,
    /// The smoothed world tick time in milliseconds.
    pub(crate) millis: f64,
    pub(crate) relief: Relief,
}

/// The regulator of one world.
#[derive(Debug, Default)]
pub(crate) struct Regulator {
    /// Levels in force.
    level: usize,
    /// Ticks since the level last changed.
    since_change: u32,
    /// The tick times of the current `step-seconds`.
    window: CappedMean,
}

/// The mean of a window of tick times with each tick counted at most `cap` milliseconds: one
/// slow tick moves the mean by at most `cap` / ticks, so only lasting load raises it above the
/// limit. Shared by the tracker's overload protection.
#[derive(Debug, Default)]
pub(crate) struct CappedMean {
    millis: f64,
    ticks: u32,
}

impl CappedMean {
    /// Takes one tick of `millis` (counted at most `cap`); after `len` ticks returns their mean
    /// and starts a new window.
    pub(crate) fn push(&mut self, millis: f64, cap: f64, len: u32) -> Option<f64> {
        self.millis += millis.min(cap);
        self.ticks += 1;
        if self.ticks < len.max(1) {
            return None;
        }
        let mean = self.millis / f64::from(self.ticks);
        *self = CappedMean::default();
        Some(mean)
    }
}

impl Regulator {
    /// The levels in their order for `rules`, with the world's own simulation distance and
    /// whether its path finding budget and the players' chunk load rate are limited.
    fn steps(rules: &OverloadRules, simulation_distance: u8, limited: Limited) -> Vec<Step> {
        let mut steps = Vec::new();
        if rules.load_rate_divisor > 1 && limited.loads {
            steps.push(Step::LoadRate(rules.load_rate_divisor));
        }
        if rules.spawn_interval_scale > 1 {
            steps.push(Step::SpawnInterval(rules.spawn_interval_scale));
        }
        if rules.pause_wake_ups {
            steps.push(Step::PauseWakeUps);
        }
        if rules.path_budget_divisor > 1 && limited.paths {
            steps.push(Step::PathBudget(rules.path_budget_divisor));
        }
        if let Some(min) = rules.min_simulation_distance.get() {
            steps.extend(
                (min..simulation_distance)
                    .rev()
                    .map(Step::SimulationDistance),
            );
        }
        steps
    }

    /// Takes this tick's world tick time: `Some` when the level changed. Decides once per
    /// `step-seconds` on the mean of that window (each tick counted at most twice the limit).
    pub(crate) fn update(
        &mut self,
        tick_millis: f64,
        rules: &OverloadRules,
        simulation_distance: u8,
        limited: Limited,
    ) -> Option<LevelChange> {
        self.since_change = self.since_change.saturating_add(1);
        let Some(limit) = rules.tick_millis.get() else {
            self.window = CappedMean::default();
            return self.set(0, tick_millis, rules, simulation_distance, limited);
        };
        let limit = f64::from(limit);
        let step_ticks = u32::from(rules.step_seconds.max(1)) * 20;
        let millis = self.window.push(tick_millis, limit * 2.0, step_ticks)?;
        if millis > limit {
            let max = Self::steps(rules, simulation_distance, limited).len();
            return self.set(
                (self.level + 1).min(max),
                millis,
                rules,
                simulation_distance,
                limited,
            );
        }
        if self.level > 0
            && millis < limit * f64::from(rules.recover_percent) / 100.0
            && self.since_change >= step_ticks * 2
        {
            return self.set(self.level - 1, millis, rules, simulation_distance, limited);
        }
        None
    }

    fn set(
        &mut self,
        level: usize,
        millis: f64,
        rules: &OverloadRules,
        simulation_distance: u8,
        limited: Limited,
    ) -> Option<LevelChange> {
        if level == self.level {
            return None;
        }
        let from = self.level;
        self.level = level;
        self.since_change = 0;
        let mut relief = Relief::default();
        for step in Self::steps(rules, simulation_distance, limited)
            .into_iter()
            .take(level)
        {
            match step {
                Step::LoadRate(n) => relief.load_rate_divisor = n,
                Step::SpawnInterval(n) => relief.spawn_interval_scale = n,
                Step::PauseWakeUps => relief.pause_wake_ups = true,
                Step::PathBudget(n) => relief.path_budget_divisor = n,
                Step::SimulationDistance(n) => relief.simulation_distance = Some(n),
            }
        }
        Some(LevelChange {
            from,
            to: level,
            millis,
            relief,
        })
    }

    /// The text of a level change for the log.
    pub(crate) fn describe(relief: &Relief) -> String {
        let mut parts = Vec::new();
        if relief.load_rate_divisor > 1 {
            parts.push(format!("chunk load rate /{}", relief.load_rate_divisor));
        }
        if relief.spawn_interval_scale > 1 {
            parts.push(format!(
                "natural spawning {}x rarer",
                relief.spawn_interval_scale
            ));
        }
        if relief.pause_wake_ups {
            parts.push("no wake-ups of inactive mobs".to_owned());
        }
        if relief.path_budget_divisor > 1 {
            parts.push(format!(
                "path finding budget /{}",
                relief.path_budget_divisor
            ));
        }
        if let Some(d) = relief.simulation_distance {
            parts.push(format!("simulation distance {d}"));
        }
        if parts.is_empty() {
            "no load shed".to_owned()
        } else {
            parts.join(", ")
        }
    }
}

/// The view distance under memory pressure (`performance.overload.memory-percent`): while
/// the memory the server holds ([`crate::budget::held_memory`]: with a cgroup limit the cgroup's
/// memory without the file pages it can drop, else the process's) stays above that share
/// of the memory limit for [`PRESSURE_SAMPLES`] seconds (the program's code the limit counts
/// only as far as it does not fit into half the room between the share and the limit), the view distance goes down one chunk,
/// at most one chunk per [`DOWN_GAP_SECS`] (per `step-seconds` while the memory is above the
/// middle between the share and the limit), to `min-view-distance`. A chunk comes back only
/// after the memory stayed below the share minus [`CALM_MARGIN`] (the tiny memory tier: 5) for
/// a whole calm period without interruption: [`FIRST_CALM_SECS`] until the first lowering, then [`CALM_SECS`], doubled up to
/// [`MAX_CALM_SECS`] each time a raise brings the pressure back within [`RAISE_HOLD_SECS`].
/// Every change of the view distance resets the client's render edge, so the dip after
/// lowering (chunks freed) never raises at once and a raise that does not fit is not tried
/// again soon. Reads the memory once a second, only when on and with a memory limit.
///
/// On the tiny memory tier ([`crate::budget::MemoryPlan::relief_starts_low`]) it starts at
/// `min-view-distance` and gives chunks back only while players are in the world: a join
/// loads and generates a whole view within seconds, faster than the steps could follow, and
/// an empty world shows no memory cost of its view.
#[derive(Debug, Default)]
pub(crate) struct MemoryRelief {
    /// Chunks the view distance is lowered by.
    lowered: u8,
    /// Ticks since the last change.
    since_change: u32,
    /// Starts lowered and holds while the world is empty.
    starts_low: bool,
    /// Percentage points below the share for a raise ([`CALM_MARGIN`] if not configured).
    calm_margin: Option<u8>,
    /// The first step ran.
    started: bool,
    /// Samples in a row above the share since the last change.
    above: u32,
    /// Samples in a row below the share minus the calm margin since the last change.
    calm: u32,
    /// Seconds of calm the next raise needs; 0 until the first lowering.
    calm_needed: u32,
    /// The last change was a raise.
    raised: bool,
}

/// Percentage points below the share the memory has to stay under for a raise, unless the
/// memory tier sets its own ([`crate::budget::MemoryPlan::relief_calm_margin`]).
const CALM_MARGIN: u8 = 10;
/// Seconds in a row above the share before the view distance goes down.
const PRESSURE_SAMPLES: u32 = 3;
/// Least seconds between a change and the next lowering (unless memory is critical).
const DOWN_GAP_SECS: u32 = 60;
/// Seconds of calm before a raise until the first lowering (the climb of a relief that
/// starts low).
const FIRST_CALM_SECS: u32 = 60;
/// Seconds of calm before a raise after a lowering.
const CALM_SECS: u32 = 300;
/// The most seconds of calm a raise waits for after raises that brought pressure back.
const MAX_CALM_SECS: u32 = 3600;
/// A lowering within these seconds after a raise counts as caused by the raise.
const RAISE_HOLD_SECS: u32 = 600;

impl MemoryRelief {
    /// Starts lowered and holds while the world is empty (the tiny memory tier), and gives a
    /// chunk back below the share minus `calm_margin` percentage points.
    pub(crate) fn configure(&mut self, starts_low: bool, calm_margin: u8) {
        self.starts_low = starts_low;
        self.calm_margin = Some(calm_margin);
    }

    /// Whether the next update is the first one of a relief that starts low.
    pub(crate) fn starting(&self) -> bool {
        self.starts_low && !self.started
    }

    /// Takes one tick: `Some` with the view distance to use when it changes. `view_distance`
    /// is the world's own, `limit` the memory limit in bytes, `occupied` whether players are in
    /// the world, `held` reads the memory the server holds.
    pub(crate) fn update(
        &mut self,
        tick: u64,
        rules: &OverloadRules,
        limit: Option<u64>,
        view_distance: u8,
        occupied: bool,
        held: impl FnOnce() -> Option<HeldMemory>,
    ) -> Option<u8> {
        self.since_change = self.since_change.saturating_add(1);
        let (Some(percent), Some(limit)) = (rules.memory_percent.get(), limit) else {
            // Switched off: the whole view distance at once.
            return (std::mem::take(&mut self.lowered) > 0).then_some(view_distance);
        };
        let most = view_distance.saturating_sub(rules.min_view_distance);
        if self.starts_low && !std::mem::replace(&mut self.started, true) && most > 0 {
            self.lowered = most;
            return Some(self.change(view_distance, most, most));
        }
        if !tick.is_multiple_of(20) {
            return None;
        }
        let held = held()?;
        let high = limit / 100 * u64::from(percent);
        // The code in use has to stay in memory next to the server's own, but the room above
        // the share is there for it: it counts only beyond half that room (like the server's
        // own memory, the whole of it past the middle between the share and the limit).
        let room = limit.saturating_sub(high) / 2;
        let rss = held.own.max((held.own + held.mapped).saturating_sub(room));
        let margin = self.calm_margin.unwrap_or(CALM_MARGIN);
        let low = limit / 100 * u64::from(percent.saturating_sub(margin));
        self.above = if rss > high { self.above + 1 } else { 0 };
        self.calm = if rss < low { self.calm + 1 } else { 0 };
        let since = self.since_change / 20;
        if self.raised && since >= RAISE_HOLD_SECS && self.calm_needed > CALM_SECS {
            // The last raise held: the next one waits the base calm again.
            self.calm_needed = CALM_SECS;
        }
        let critical = rss > high + (limit.saturating_sub(high)) / 2
            && since >= u32::from(rules.step_seconds.max(1));
        if self.above >= PRESSURE_SAMPLES
            && self.lowered < most
            && (since >= DOWN_GAP_SECS || critical)
        {
            self.calm_needed = if self.raised && since < RAISE_HOLD_SECS {
                (self.calm_needed * 2).clamp(CALM_SECS, MAX_CALM_SECS)
            } else {
                self.calm_needed.max(CALM_SECS)
            };
            self.raised = false;
            return Some(self.change(view_distance, most, self.lowered + 1));
        }
        let calm_needed = if self.calm_needed == 0 {
            FIRST_CALM_SECS
        } else {
            self.calm_needed
        };
        if self.lowered > 0 && self.calm >= calm_needed && (occupied || !self.starts_low) {
            self.raised = true;
            return Some(self.change(view_distance, most, self.lowered - 1));
        }
        None
    }

    /// Sets the chunks the view distance is lowered by and starts the waits anew.
    fn change(&mut self, view_distance: u8, most: u8, lowered: u8) -> u8 {
        self.lowered = lowered.min(most);
        self.since_change = 0;
        self.above = 0;
        self.calm = 0;
        view_distance - self.lowered
    }
}

impl super::ServerWorld {
    /// Applies a level change of the overload regulator: logs it, hands the relief to the
    /// mobs and the chunk load rates, sets the simulation distance and tells the plugins (`WORLD_OVERLOAD`).
    pub(super) fn apply_relief(&mut self, change: &LevelChange, global: &crate::global::Global) {
        let what = Regulator::describe(&change.relief);
        if change.to > change.from {
            log::warn!(
                "{} is overloaded ({:.1} ms per tick): overload level {}, {what} \
                 (performance.overload)",
                self.dimension,
                change.millis,
                change.to
            );
        } else {
            log::info!(
                "{}: overload level {} ({:.1} ms per tick), {what}",
                self.dimension,
                change.to,
                change.millis
            );
        }
        self.mobs.set_relief(change.relief);
        self.load_rates.set_divisor(change.relief.load_rate_divisor);
        self.set_simulation_distance(
            change
                .relief
                .simulation_distance
                .unwrap_or(self.rule_simulation_distance),
        );
        let mut ev = hybrid_game::hooks::Event {
            key: self.dimension.clone(),
            value: i64::try_from(change.to).unwrap_or(i64::MAX),
            extra: i64::try_from(change.from).unwrap_or(i64::MAX),
            amount: change.millis,
            text: what,
            ..hybrid_game::hooks::Event::new(hybrid_game::hooks::EventKind::WorldOverload)
        };
        crate::plugins::hooks_of_world(global, self.id).event(&mut ev);
    }

    /// The view and simulation distance of the world's settings (or the last a plugin set),
    /// before memory pressure and the regulator lower them.
    pub(crate) fn rule_distances(&self) -> (u8, u8) {
        (self.rule_view_distance, self.rule_simulation_distance)
    }

    /// Sets the world's own view distance (`World.setViewDistance`). While memory pressure
    /// keeps it lower, it stays at most at that lower distance until the relief steps.
    pub(crate) fn set_rule_view_distance(&mut self, distance: u8) {
        let now = u8::try_from(self.level.chunks.settings().view_distance).unwrap_or(distance);
        let relieved = now < self.rule_view_distance;
        self.rule_view_distance = distance;
        self.set_view_distance(if relieved {
            distance.min(now)
        } else {
            distance
        });
    }

    /// Sets the world's own simulation distance (`World.setSimulationDistance`). While the
    /// regulator keeps it lower, it stays at most at that lower distance until its next level.
    pub(crate) fn set_rule_simulation_distance(&mut self, distance: u8) {
        let now =
            u8::try_from(self.level.chunks.settings().simulation_distance).unwrap_or(distance);
        let relieved = now < self.rule_simulation_distance;
        self.rule_simulation_distance = distance;
        self.set_simulation_distance(if relieved {
            distance.min(now)
        } else {
            distance
        });
    }
}

#[cfg(test)]
mod tests {
    use hybrid_config::{Profile, RuleSet, WorldRules};

    use super::*;

    /// The tiny memory tier starts at `min-view-distance` and gives chunks back only while
    /// players are in the world; otherwise the relief starts at the whole view distance.
    #[test]
    fn memory_relief_starts_low_and_holds_while_empty() {
        let rules = WorldRules::for_profile(Profile::Balanced).overload;
        let min = rules.min_view_distance;
        let limit = Some(128 << 20);
        let free = || {
            Some(HeldMemory {
                own: 16 << 20,
                mapped: 0,
            })
        };
        let mut normal = MemoryRelief::default();
        let mut low = MemoryRelief::default();
        low.configure(true, CALM_MARGIN);
        assert_eq!(normal.update(1, &rules, limit, 10, false, free), None);
        assert_eq!(low.update(1, &rules, limit, 10, false, free), Some(min));
        let step = u64::from(rules.step_seconds) * 20;
        for tick in 2..step * 4 {
            assert_eq!(low.update(tick, &rules, limit, 10, false, free), None);
        }
        let mut distance = min;
        for tick in step * 4..20 * 60 * 8 {
            if let Some(d) = low.update(tick, &rules, limit, 10, true, free) {
                assert_eq!(d, distance + 1);
                distance = d;
            }
        }
        assert_eq!(distance, 10);
    }

    /// The program's code the cgroup counts takes the room above the share first: 11 MiB of it
    /// next to 98 MiB of the server's own under 128 MiB still gives chunks back, 28 MiB (code
    /// that no longer fits beside it) takes them.
    #[test]
    fn memory_relief_counts_program_code_beyond_its_room() {
        let rules = WorldRules::for_profile(Profile::Balanced).overload;
        let mib = 1u64 << 20;
        let limit = Some(128 * mib);
        let run = |mapped: u64| {
            let mut relief = MemoryRelief::default();
            relief.configure(false, 5);
            let mut distances = Vec::new();
            for tick in 1..20 * 60 * 12 {
                let own = if tick < 20 * 120 { 112 * mib } else { 98 * mib };
                let held = || Some(HeldMemory { own, mapped });
                if let Some(d) = relief.update(tick, &rules, limit, 10, true, held) {
                    distances.push(d);
                }
            }
            distances
        };
        assert_eq!(run(11 * mib), [9, 10]);
        assert_eq!(run(28 * mib).last(), Some(&rules.min_view_distance));
    }

    /// Memory that grows with the view and swings like a collector (a dip after each change
    /// as chunks are freed): the view distance settles instead of flapping, never comes back
    /// within the calm period after a lowering, and a raise that brings pressure back waits
    /// longer next time.
    #[test]
    fn memory_relief_settles_without_flapping() {
        let mut rules = WorldRules::for_profile(Profile::Balanced).overload;
        rules.min_view_distance = 4;
        let mib = 1u64 << 20;
        let limit = 128 * mib;
        let mut relief = MemoryRelief::default();
        relief.configure(true, CALM_MARGIN);
        let mut distance = 10u8;
        let mut changes: Vec<(u64, u8)> = Vec::new();
        let mut since_change = 0u64;
        for tick in 1..20 * 60 * 60 {
            let second = tick / 20;
            // About 60 MiB fixed, 0.8 MiB per chunk of view radius squared (8: 111 MiB above
            // the 108.8 MiB share, 7: 99 MiB between, 6: 89 MiB below 96 MiB), a slow sawtooth of
            // +-6 MiB and 30 s of a dip after each change.
            let d = u64::from(distance);
            let saw = (second % 600) * 12 * mib / 600;
            let dip = if since_change < 30 * 20 { 20 * mib } else { 0 };
            let rss = (60 * mib + d * d * 4 * mib / 5 + saw).saturating_sub(6 * mib + dip);
            since_change += 1;
            let held = || {
                Some(HeldMemory {
                    own: rss,
                    mapped: 0,
                })
            };
            if let Some(d) = relief.update(tick, &rules, Some(limit), 10, true, held) {
                changes.push((second, d));
                distance = d;
                since_change = 0;
            }
        }
        let first_down = changes
            .windows(2)
            .position(|w| w[1].1 < w[0].1)
            .map(|i| i + 1);
        let first_down = first_down.unwrap_or(changes.len());
        for w in changes[first_down..].windows(2) {
            if w[1].1 > w[0].1 {
                assert!(w[1].0 - w[0].0 >= u64::from(CALM_SECS), "{changes:?}");
            } else {
                assert!(w[1].0 - w[0].0 >= u64::from(DOWN_GAP_SECS), "{changes:?}");
            }
        }
        // The climb 4..8, then at most a few tries of 8 in an hour.
        assert!(changes.len() <= 10, "{changes:?}");
        assert!(changes.iter().all(|c| c.1 <= 8), "{changes:?}");
    }

    /// Steps up one level per `step-seconds` under lasting overload, never on single slow
    /// ticks, and back down with hysteresis.
    #[test]
    fn steps_up_under_overload_and_back_with_hysteresis() {
        let mut rules = WorldRules::for_profile(Profile::Performance).overload;
        // No profile lowers the simulation distance; an operator may.
        rules.min_simulation_distance = hybrid_config::DisabledOr::Value(5);
        let mut r = Regulator::default();
        let paths = Limited {
            paths: true,
            loads: false,
        };
        let step = u32::from(rules.step_seconds) * 20;
        let mut changes = Vec::new();
        for _ in 0..step * 8 {
            if let Some(c) = r.update(80.0, &rules, 8, paths) {
                changes.push(c);
            }
        }
        // Spawning, wake-ups, paths, then simulation distance 7, 6, 5.
        assert_eq!(changes.len(), 6);
        assert_eq!(changes[0].relief.spawn_interval_scale, 4);
        let last = changes.last().unwrap().relief;
        assert!(last.pause_wake_ups);
        assert_eq!(last.path_budget_divisor, 2);
        assert_eq!(last.simulation_distance, Some(5));
        // Between the thresholds nothing changes.
        for _ in 0..step * 4 {
            assert_eq!(r.update(40.0, &rules, 8, paths), None);
        }
        let mut level = 6;
        for _ in 0..step * 20 {
            if let Some(c) = r.update(10.0, &rules, 8, paths) {
                assert_eq!(c.to, level - 1);
                level = c.to;
            }
        }
        assert_eq!(level, 0);
        // A slow tick every 30 seconds sheds nothing, however slow.
        let mut r = Regulator::default();
        for tick in 0..20 * 600 {
            let millis = if tick % 600 == 0 { 2000.0 } else { 4.0 };
            assert_eq!(r.update(millis, &rules, 8, paths), None);
        }
        // Off in the vanilla profile.
        let vanilla = WorldRules::for_profile(Profile::Vanilla).overload;
        assert!(vanilla.tick_millis.get().is_none());
        assert_eq!(r.update(500.0, &vanilla, 8, paths), None);
    }
}
