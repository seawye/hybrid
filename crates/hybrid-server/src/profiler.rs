//! `/hybrid profile` and `/hybrid lag`: a phase profiler that runs only while a
//! measurement is taken (#250, #665).
//!
//! Without a measurement a world tick pays one relaxed atomic load and a branch per phase.
//! While one runs, each world times its tick phases, every ticked entity, block entity,
//! scheduled tick and block event (by kind and chunk) into its own [`WorldProfile`]: nothing on
//! the hot path is shared between worlds. The plugin host times each plugin's calls. At the end
//! the server takes the worlds' profiles between their ticks; a profile writes a text report
//! under the server folder and sends a summary, a lag measurement keeps its ranked
//! [`lag::LagReport`] for the pages of `/hybrid lag`.
#![allow(
    clippy::cast_precision_loss,
    reason = "statistics, timings and test data: counts and durations stay far below 2^52 and the target ranges"
)]

pub(crate) mod lag;

use hybrid_platform::time::{Duration, Instant};
use std::fmt::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_data::entity::EntityTypeId;
use hybrid_game::level::{BlockCost, BlockTimings};
use hybrid_game::mob::Category;
use hybrid_plugin_host::PluginTime;
use hybrid_world::chunks::{ChunkWaste, Relights};

use crate::commands::CommandSource;

/// A phase of a world tick, in tick order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    /// The players' packets.
    NetworkIn,
    /// Plugin tasks and movement events (also the Open Bukkit Layer).
    Plugins,
    /// Player moves, actions, respawns and travel.
    Players,
    /// Data pack functions and schedules.
    Functions,
    /// Border, weather, time and the mob environment.
    WorldState,
    /// Scheduled block and fluid ticks (redstone, fluids, command blocks).
    BlockTicks,
    /// Raids.
    Raids,
    /// Chunk tickets, loading, unloading, light hand-off.
    Chunks,
    /// Natural spawning.
    Spawning,
    /// Random ticks, weather ticks of the chunks.
    RandomTicks,
    /// Block events (pistons, note blocks, chests).
    BlockEvents,
    /// Entity ticks.
    Entities,
    /// Block entity ticks (hoppers, furnaces, spawners).
    BlockEntities,
    /// The entity tracker and its packets.
    Tracking,
    /// Chunk packets.
    ChunkSending,
    /// The player ticks (sleep, survival, items).
    PlayerTicks,
    /// Connections, scoreboard and the packet flush.
    NetworkOut,
    /// Autosave rounds.
    Saving,
    /// Not part of a tick: the chunk system's work between ticks (finished generation, light
    /// and load jobs applied, next steps started, chunks a player waits for sent at once).
    ChunksBetweenTicks,
}

impl Phase {
    /// Every phase.
    pub(crate) const ALL: [Phase; 19] = [
        Phase::NetworkIn,
        Phase::Plugins,
        Phase::Players,
        Phase::Functions,
        Phase::WorldState,
        Phase::BlockTicks,
        Phase::Raids,
        Phase::Chunks,
        Phase::Spawning,
        Phase::RandomTicks,
        Phase::BlockEvents,
        Phase::Entities,
        Phase::BlockEntities,
        Phase::Tracking,
        Phase::ChunkSending,
        Phase::PlayerTicks,
        Phase::NetworkOut,
        Phase::Saving,
        Phase::ChunksBetweenTicks,
    ];

    fn index(self) -> usize {
        Phase::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }

    /// The name in the report.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Phase::NetworkIn => "network in (packets)",
            Phase::Plugins => "plugins",
            Phase::Players => "player actions",
            Phase::Functions => "functions",
            Phase::WorldState => "world state (weather, time)",
            Phase::BlockTicks => "block ticks (redstone, fluids)",
            Phase::Raids => "raids",
            Phase::Chunks => "chunk system (load, light)",
            Phase::Spawning => "mob spawning",
            Phase::RandomTicks => "random ticks",
            Phase::BlockEvents => "block events (pistons)",
            Phase::Entities => "entities",
            Phase::BlockEntities => "block entities",
            Phase::Tracking => "entity tracking",
            Phase::ChunkSending => "chunk sending",
            Phase::PlayerTicks => "player ticks",
            Phase::NetworkOut => "network out (flush)",
            Phase::Saving => "saving",
            Phase::ChunksBetweenTicks => "chunk system between ticks (not in tick time)",
        }
    }
}

/// The time of the ticked entities by type and chunk.
#[derive(Debug, Default)]
pub(crate) struct EntityProfile {
    pub(crate) by: FxHashMap<(EntityTypeId, ChunkPos), (Duration, u64)>,
    current: Option<(EntityTypeId, ChunkPos, Instant)>,
}

impl EntityProfile {
    /// The next entity's tick starts; the one before ends.
    pub(crate) fn next(&mut self, kind: EntityTypeId, chunk: ChunkPos) {
        let now = hybrid_platform::time::now();
        self.close(now);
        self.current = Some((kind, chunk, now));
    }

    /// The last entity's tick ended.
    pub(crate) fn finish(&mut self) {
        self.close(hybrid_platform::time::now());
    }

    fn close(&mut self, now: Instant) {
        if let Some((kind, chunk, start)) = self.current.take() {
            let spent = now.saturating_duration_since(start);
            let slot = self.by.entry((kind, chunk)).or_default();
            slot.0 += spent;
            slot.1 += 1;
        }
    }
}

/// What a world measured during a profile.
#[derive(Debug)]
pub(crate) struct WorldProfile {
    phases: [Duration; Phase::ALL.len()],
    ticks: u64,
    last: Instant,
    /// Synchronous chunk loads (count, waited) when the profile started.
    pub(crate) sync_loads_at_start: (u64, Duration),
    /// Synchronous chunk loads during the profile.
    pub(crate) sync_loads: (u64, Duration),
    /// Light updates after block changes when the profile started.
    pub(crate) relights_at_start: Relights,
    /// Light updates after block changes during the profile.
    pub(crate) relights: Relights,
    pub(crate) entities: EntityProfile,
    /// Block entities, scheduled ticks and block events.
    pub(crate) blocks: BlockTimings,
    /// Chunk work done for nothing when the profile started, and during it.
    pub(crate) waste_at_start: ChunkWaste,
    pub(crate) waste: ChunkWaste,
}

impl WorldProfile {
    pub(crate) fn new(sync_loads: (u64, Duration), relights: Relights) -> Self {
        WorldProfile {
            phases: [Duration::ZERO; Phase::ALL.len()],
            ticks: 0,
            last: hybrid_platform::time::now(),
            sync_loads_at_start: sync_loads,
            sync_loads: (0, Duration::ZERO),
            relights_at_start: relights,
            relights: Relights::default(),
            entities: EntityProfile::default(),
            blocks: BlockTimings::default(),
            waste_at_start: ChunkWaste::default(),
            waste: ChunkWaste::default(),
        }
    }

    /// A world tick starts.
    pub(crate) fn begin_tick(&mut self) {
        self.ticks += 1;
        self.resume();
    }

    pub(crate) fn resume(&mut self) {
        self.last = hybrid_platform::time::now();
    }

    /// The time since the last lap belongs to `phase`.
    pub(crate) fn lap(&mut self, phase: Phase) {
        let now = hybrid_platform::time::now();
        if let Some(slot) = self.phases.get_mut(phase.index()) {
            *slot += now.saturating_duration_since(self.last);
        }
        self.last = now;
    }

    /// The world's measured tick time by phase.
    pub(crate) fn phases(&self) -> impl Iterator<Item = (Phase, Duration)> + '_ {
        Phase::ALL.into_iter().zip(self.phases.iter().copied())
    }

    /// The world ticks measured.
    pub(crate) fn ticks(&self) -> u64 {
        self.ticks
    }

    /// Adds `time` to `phase` outside the laps of a tick (work between ticks).
    pub(crate) fn add(&mut self, phase: Phase, time: Duration) {
        if let Some(slot) = self.phases.get_mut(phase.index()) {
            *slot += time;
        }
    }
}

/// What a measurement is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// `/hybrid profile`: a report file and a summary.
    Profile,
    /// `/hybrid lag`: the ranked lag report.
    Lag,
}

/// A profile being taken.
struct Session<S> {
    source: S,
    kind: Kind,
    until: Instant,
    started: Instant,
    server: [Duration; 3],
    tick_time: Duration,
    ticks: u64,
}

/// What the server tick reports of itself while a profile runs.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ServerLaps {
    pub(crate) before: Duration,
    pub(crate) worlds: Duration,
    pub(crate) after: Duration,
    pub(crate) total: Duration,
}

/// A finished profile's server part, handed to the report with the worlds' parts.
pub(crate) struct Finished<S = CommandSource> {
    pub(crate) source: S,
    pub(crate) kind: Kind,
    pub(crate) wall: Duration,
    pub(crate) ticks: u64,
    pub(crate) server: [Duration; 3],
    pub(crate) tick_time: Duration,
    /// The plugins' own time (the server adds it when the measurement ends).
    pub(crate) plugins: Vec<PluginTime>,
}

/// The profiler of the server (in [`Global`](crate::global::Global)).
pub(crate) struct Profiler<S = CommandSource> {
    active: AtomicBool,
    session: Mutex<Option<Session<S>>>,
    /// A finished profile waits for the worlds' parts.
    collecting: AtomicBool,
}

impl<S> std::fmt::Debug for Profiler<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Profiler")
            .field("active", &self.is_active())
            .finish_non_exhaustive()
    }
}

impl<S> Default for Profiler<S> {
    fn default() -> Self {
        Profiler {
            active: AtomicBool::new(false),
            session: Mutex::new(None),
            collecting: AtomicBool::new(false),
        }
    }
}

impl<S> Profiler<S> {
    /// Whether a profile runs: one relaxed load, what the ticks pay without one.
    #[inline]
    pub(crate) fn is_active(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    /// Starts a measurement of `seconds`; `false` when one runs or is still being collected.
    pub(crate) fn start(&self, source: S, kind: Kind, seconds: u32) -> bool {
        let mut session = self
            .session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if session.is_some() || self.collecting.load(Ordering::Acquire) {
            return false;
        }
        let now = hybrid_platform::time::now();
        *session = Some(Session {
            source,
            kind,
            until: now + Duration::from_secs(u64::from(seconds)),
            started: now,
            server: [Duration::ZERO; 3],
            tick_time: Duration::ZERO,
            ticks: 0,
        });
        self.active.store(true, Ordering::Release);
        true
    }

    /// Ends a running measurement of `kind` with the next server tick; `false` without one.
    pub(crate) fn stop(&self, kind: Kind) -> bool {
        let mut session = self
            .session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match session.as_mut() {
            Some(running) if running.kind == kind => {
                running.until = hybrid_platform::time::now();
                true
            }
            _ => false,
        }
    }

    /// The server tick ended (only called while active): adds its laps; returns the finished
    /// profile once its time is up.
    pub(crate) fn server_tick(&self, laps: ServerLaps) -> Option<Finished<S>> {
        let mut guard = self
            .session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let session = guard.as_mut()?;
        session.ticks += 1;
        session.tick_time += laps.total;
        for (slot, lap) in session
            .server
            .iter_mut()
            .zip([laps.before, laps.worlds, laps.after])
        {
            *slot += lap;
        }
        if hybrid_platform::time::now() < session.until {
            return None;
        }
        let session = guard.take()?;
        self.collecting.store(true, Ordering::Release);
        self.active.store(false, Ordering::Release);
        Some(Finished {
            source: session.source,
            kind: session.kind,
            wall: session.started.elapsed(),
            ticks: session.ticks,
            server: session.server,
            tick_time: session.tick_time,
            plugins: Vec::new(),
        })
    }

    /// The report of the last profile is out; a new one may start.
    pub(crate) fn collected(&self) {
        self.collecting.store(false, Ordering::Release);
    }
}

/// One line of a report table: a name, the time and the count behind it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Row {
    pub(crate) name: String,
    pub(crate) millis_per_tick: f64,
    pub(crate) percent: f64,
    pub(crate) count: u64,
    /// `x z` of a chunk row, for the teleport click.
    pub(crate) chunk: Option<(String, ChunkPos)>,
}

/// A finished profile in numbers.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Report {
    pub(crate) seconds: f64,
    pub(crate) ticks: u64,
    pub(crate) mspt: f64,
    pub(crate) phases: Vec<Row>,
    pub(crate) entity_types: Vec<Row>,
    pub(crate) chunks: Vec<Row>,
    pub(crate) plugins: Vec<Row>,
    /// Block entities, scheduled block and fluid ticks, block events, random ticks and the
    /// precipitation checks, by kind.
    pub(crate) block_work: Vec<Row>,
    /// The time of each phase with detail rows that none of them took (the loops, untimed
    /// work like entity movement, the profiler's own clock reads), by world.
    pub(crate) unattributed: Vec<Row>,
    /// The natural spawn attempts by category.
    pub(crate) spawning: Vec<Row>,
    pub(crate) sync_loads: (u64, Duration),
    /// Light updates after block changes, all worlds.
    pub(crate) relights: Relights,
    /// Chunk work done for nothing, all worlds.
    pub(crate) waste: ChunkWaste,
}

/// Rows of the report's top lists.
const TOP: usize = 10;

/// Rows past [`TOP`] stay in a list while they take at least this percentage of the tick time.
const MIN_PERCENT: f64 = 1.0;

/// The phases whose time the detail rows (entities, block work) break down.
const DETAILED: [Phase; 5] = [
    Phase::BlockTicks,
    Phase::RandomTicks,
    Phase::BlockEvents,
    Phase::Entities,
    Phase::BlockEntities,
];

/// The phase a block cost is timed in.
fn phase_of(cost: BlockCost) -> Phase {
    match cost {
        BlockCost::BlockEntity(_) => Phase::BlockEntities,
        BlockCost::BlockTick(_) | BlockCost::FluidTick(_) => Phase::BlockTicks,
        BlockCost::BlockEvent(_) => Phase::BlockEvents,
        BlockCost::RandomTick(_) | BlockCost::Precipitation => Phase::RandomTicks,
    }
}

fn by_time(a: &Row, b: &Row) -> std::cmp::Ordering {
    b.millis_per_tick.total_cmp(&a.millis_per_tick)
}

/// Sorts `rows` by time and folds those past [`TOP`] under [`MIN_PERCENT`] into one row: the
/// list keeps every row that matters and still adds up to its whole time.
fn fold_tail(rows: &mut Vec<Row>) {
    rows.sort_by(by_time);
    let keep = rows
        .iter()
        .position(|r| r.percent < MIN_PERCENT)
        .unwrap_or(rows.len())
        .max(TOP);
    // Folding a single row would only hide its name.
    if rows.len() <= keep + 1 {
        return;
    }
    let rest = rows.split_off(keep);
    let mut folded = Row {
        name: format!(
            "{} more, each under {MIN_PERCENT} % of the tick",
            rest.len()
        ),
        millis_per_tick: 0.0,
        percent: 0.0,
        count: 0,
        chunk: None,
    };
    for r in rest {
        folded.millis_per_tick += r.millis_per_tick;
        folded.percent += r.percent;
        folded.count += r.count;
    }
    rows.push(folded);
}

/// Builds the report of a profile from the server's part and each world's
/// (dimension name, profile).
pub(crate) fn report<S>(finished: &Finished<S>, worlds: &[(String, WorldProfile)]) -> Report {
    let ticks = finished.ticks.max(1);
    let per_tick = |d: Duration| d.as_secs_f64() * 1000.0 / ticks as f64;
    let tick_ms = per_tick(finished.tick_time);
    let percent = |ms: f64| {
        if tick_ms > 0.0 {
            ms * 100.0 / tick_ms
        } else {
            0.0
        }
    };
    let row = |name: String, time: Duration, count: u64| {
        let ms = per_tick(time);
        Row {
            name,
            millis_per_tick: ms,
            percent: percent(ms),
            count,
            chunk: None,
        }
    };
    let mut phases = Vec::new();
    phases.push(row(
        "server: before worlds (console, global tasks, joins)".into(),
        finished.server[0],
        0,
    ));
    phases.push(row(
        "server: after worlds (hand-offs, saving)".into(),
        finished.server[2],
        0,
    ));
    let mut types: FxHashMap<EntityTypeId, (Duration, u64)> = FxHashMap::default();
    let mut chunks = Vec::new();
    let mut sync_loads = (0, Duration::ZERO);
    let mut relights = Relights::default();
    let mut waste = ChunkWaste::default();
    let mut block_work: FxHashMap<BlockCost, (Duration, u64)> = FxHashMap::default();
    let mut unattributed = Vec::new();
    let mut spawning = [(Duration::ZERO, 0); 7];
    for (dimension, world) in worlds {
        let short = dimension.strip_prefix("minecraft:").unwrap_or(dimension);
        for phase in Phase::ALL {
            let time = world.phases.get(phase.index()).copied().unwrap_or_default();
            if time > Duration::ZERO {
                phases.push(row(
                    format!("{short}: {}", phase.label()),
                    time,
                    world.ticks,
                ));
            }
        }
        let mut detailed = [Duration::ZERO; Phase::ALL.len()];
        let mut by_chunk: FxHashMap<ChunkPos, (Duration, u64)> = FxHashMap::default();
        for ((kind, pos), (time, count)) in &world.entities.by {
            if let Some(slot) = detailed.get_mut(Phase::Entities.index()) {
                *slot += *time;
            }
            for slot in [
                types.entry(*kind).or_default(),
                by_chunk.entry(*pos).or_default(),
            ] {
                slot.0 += *time;
                slot.1 += *count;
            }
        }
        for (pos, (time, count)) in by_chunk {
            let mut r = row(format!("{short} {} {}", pos.x, pos.z), time, count);
            r.chunk = Some((dimension.clone(), pos));
            chunks.push(r);
        }
        for ((cost, _), (time, count)) in &world.blocks.costs {
            if let Some(slot) = detailed.get_mut(phase_of(*cost).index()) {
                *slot += *time;
            }
            let slot = block_work.entry(*cost).or_default();
            slot.0 += *time;
            slot.1 += *count;
        }
        for phase in DETAILED {
            let i = phase.index();
            let time = world.phases.get(i).copied().unwrap_or_default();
            if time > Duration::ZERO {
                let rest = time.saturating_sub(detailed.get(i).copied().unwrap_or_default());
                unattributed.push(row(
                    format!("{short}: {}", phase.label()),
                    rest,
                    world.ticks,
                ));
            }
        }
        for (slot, (time, count)) in spawning.iter_mut().zip(world.blocks.spawning) {
            slot.0 += time;
            slot.1 += count;
        }
        sync_loads.0 += world.sync_loads.0;
        sync_loads.1 += world.sync_loads.1;
        relights.computed += world.relights.computed;
        relights.discarded += world.relights.discarded;
        relights.time += world.relights.time;
        waste.add(world.waste);
    }
    phases.sort_by(by_time);
    unattributed.sort_by(by_time);
    let mut entity_types: Vec<Row> = types
        .into_iter()
        .map(|(kind, (time, count))| {
            let name = kind.name();
            row(
                name.strip_prefix("minecraft:").unwrap_or(name).to_owned(),
                time,
                count,
            )
        })
        .collect();
    fold_tail(&mut entity_types);
    chunks.sort_by(by_time);
    chunks.truncate(TOP);
    let mut plugins: Vec<Row> = finished
        .plugins
        .iter()
        .map(|p| row(p.name.clone(), p.time, p.calls))
        .collect();
    plugins.sort_by(by_time);
    let mut block_work: Vec<Row> = block_work
        .into_iter()
        .map(|(cost, (time, count))| row(lag::block_name(cost), time, count))
        .collect();
    fold_tail(&mut block_work);
    let mut spawning: Vec<Row> = Category::ALL
        .into_iter()
        .zip(spawning)
        .filter(|(_, (_, count))| *count > 0)
        .map(|(category, (time, count))| row(category.name().to_owned(), time, count))
        .collect();
    spawning.sort_by(by_time);
    Report {
        seconds: finished.wall.as_secs_f64(),
        ticks: finished.ticks,
        mspt: tick_ms,
        phases,
        entity_types,
        chunks,
        plugins,
        block_work,
        unattributed,
        spawning,
        sync_loads,
        relights,
        waste,
    }
}

/// The report as text (the file under `profiles/`).
pub(crate) fn report_text(report: &Report, version: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Hybrid profile ({version})");
    let _ = writeln!(
        out,
        "{:.1} s, {} ticks, {:.2} ms per tick on average (TPS {:.2})",
        report.seconds,
        report.ticks,
        report.mspt,
        if report.seconds > 0.0 {
            report.ticks as f64 / report.seconds
        } else {
            0.0
        }
    );
    let _ = writeln!(
        out,
        "Synchronous chunk loads that blocked the tick: {} ({} ms)",
        report.sync_loads.0,
        report.sync_loads.1.as_millis()
    );
    let _ = writeln!(
        out,
        "Light after block changes: {} changed chunks computed in {} ms (worker threads), {} of them thrown away and computed again",
        report.relights.computed,
        report.relights.time.as_millis(),
        report.relights.discarded
    );
    let w = &report.waste;
    let _ = writeln!(
        out,
        "Chunk work for nothing (of {} chunks made full): {} steps skipped and {} loads cancelled before they ran, {} jobs finished for chunks nobody needed any more, {} chunks unloaded before full, {} full chunks unloaded unsent, {} chunks loaded again within {} s of their unload",
        w.made_full,
        w.steps_skipped,
        w.loads_cancelled,
        w.done_unneeded,
        w.unloaded_unfinished,
        w.unloaded_unsent,
        w.reloaded,
        hybrid_world::chunks::RELOAD_WINDOW_TICKS / 20,
    );
    for (title, rows) in [
        ("Tick phases", &report.phases),
        (
            "Phase time outside the detail rows below (loops, untimed work such as entity movement, profiler overhead)",
            &report.unattributed,
        ),
        ("Entities by type", &report.entity_types),
        ("Chunks by entity time", &report.chunks),
        ("Plugins (own time, calls)", &report.plugins),
        (
            "Block work by kind (block entities, scheduled ticks, block events, random ticks; calls)",
            &report.block_work,
        ),
        (
            "Spawning by category (attempts; tile mode sums the threads)",
            &report.spawning,
        ),
    ] {
        let _ = writeln!(out, "\n{title}:");
        for r in rows {
            let _ = writeln!(
                out,
                "  {:>8.3} ms/tick {:>6.2} %  {:>9}  {}",
                r.millis_per_tick, r.percent, r.count, r.name
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finished(ticks: u64, tick_ms: u64) -> Finished<()> {
        Finished {
            source: (),
            kind: Kind::Profile,
            wall: Duration::from_secs(1),
            ticks,
            server: [Duration::from_millis(ticks), Duration::ZERO, Duration::ZERO],
            tick_time: Duration::from_millis(ticks * tick_ms),
            plugins: Vec::new(),
        }
    }

    #[test]
    fn report_sorts_phases_types_and_chunks_by_time() {
        let mut world = WorldProfile::new((0, Duration::ZERO), Relights::default());
        world.ticks = 20;
        world.add(Phase::Entities, Duration::from_millis(60));
        world.add(Phase::Chunks, Duration::from_millis(30));
        let zombie = EntityTypeId::by_name("minecraft:zombie").unwrap();
        let cow = EntityTypeId::by_name("minecraft:cow").unwrap();
        world.entities.by.insert(
            (zombie, ChunkPos::new(1, 2)),
            (Duration::from_millis(40), 100),
        );
        world
            .entities
            .by
            .insert((cow, ChunkPos::new(1, 2)), (Duration::from_millis(10), 20));
        world
            .entities
            .by
            .insert((cow, ChunkPos::new(0, 0)), (Duration::from_millis(10), 20));
        let grass = hybrid_data::registry::BLOCK
            .id("minecraft:grass_block")
            .unwrap();
        world.blocks.costs.insert(
            (BlockCost::RandomTick(grass), ChunkPos::new(0, 0)),
            (Duration::from_millis(4), 80),
        );
        world.add(Phase::BlockEntities, Duration::from_millis(10));
        let hopper = hybrid_data::registry::BLOCK_ENTITY_TYPE
            .id("minecraft:hopper")
            .unwrap();
        world.blocks.costs.insert(
            (BlockCost::BlockEntity(hopper), ChunkPos::new(0, 0)),
            (Duration::from_millis(6), 40),
        );
        world.blocks.spawning[Category::Ambient.index()] = (Duration::from_millis(2), 50);
        let report = report(
            &finished(20, 5),
            &[("minecraft:overworld".to_owned(), world)],
        );
        assert_eq!(report.ticks, 20);
        assert!((report.mspt - 5.0).abs() < 1e-9);
        let names: Vec<&str> = report.phases.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "overworld: entities",
                "overworld: chunk system (load, light)",
                "server: before worlds (console, global tasks, joins)",
                "overworld: block entities",
                "server: after worlds (hand-offs, saving)",
            ]
        );
        let first = &report.phases[0];
        assert!((first.millis_per_tick - 3.0).abs() < 1e-9);
        assert!((first.percent - 60.0).abs() < 1e-9);
        assert_eq!(report.entity_types[0].name, "zombie");
        assert_eq!(report.entity_types[1].name, "cow");
        assert_eq!(report.chunks[0].name, "overworld 1 2");
        assert_eq!(
            report.chunks[0].chunk,
            Some(("minecraft:overworld".to_owned(), ChunkPos::new(1, 2)))
        );
        let work: Vec<(&str, u64)> = report
            .block_work
            .iter()
            .map(|r| (r.name.as_str(), r.count))
            .collect();
        assert_eq!(
            work,
            [
                ("hopper (block entity)", 40),
                ("grass_block (random tick)", 80)
            ]
        );
        // Block entities: 10 ms phase, 6 ms in rows; entities: 60 ms phase, all in rows.
        let rest: Vec<&str> = report
            .unattributed
            .iter()
            .map(|r| r.name.as_str())
            .collect();
        assert_eq!(rest, ["overworld: block entities", "overworld: entities"]);
        assert!((report.unattributed[0].millis_per_tick - 0.2).abs() < 1e-9);
        assert!(report.unattributed[1].millis_per_tick.abs() < 1e-9);
        assert_eq!(report.spawning.len(), 1);
        assert_eq!(report.spawning[0].name, "ambient");
        assert!((report.spawning[0].millis_per_tick - 0.1).abs() < 1e-9);
        let text = report_text(&report, "Hybrid test");
        assert!(text.contains("20 ticks"), "{text}");
        assert!(text.contains("zombie"), "{text}");
        assert!(text.contains("hopper (block entity)"), "{text}");
    }

    #[test]
    fn long_lists_keep_rows_over_the_threshold_and_fold_the_rest() {
        let row = |percent: f64| Row {
            name: format!("{percent}"),
            millis_per_tick: percent / 10.0,
            percent,
            count: 1,
            chunk: None,
        };
        // 12 rows of 2 % stay; 5 rows under 1 % fold into one.
        let mut rows: Vec<Row> = (0..5).map(|_| row(0.5)).collect();
        rows.extend((0..12).map(|_| row(2.0)));
        fold_tail(&mut rows);
        assert_eq!(rows.len(), 13);
        let last = rows.last().unwrap();
        assert_eq!(last.name, "5 more, each under 1 % of the tick");
        assert!((last.percent - 2.5).abs() < 1e-9);
        assert_eq!(last.count, 5);
        // Short lists stay whole, and one row is never folded alone.
        let mut rows: Vec<Row> = (0..11).map(|_| row(0.5)).collect();
        fold_tail(&mut rows);
        assert_eq!(rows.len(), 11);
    }

    #[test]
    fn entity_laps_go_to_the_entity_before() {
        let mut p = EntityProfile::default();
        let pig = EntityTypeId::by_name("minecraft:pig").unwrap();
        p.next(pig, ChunkPos::new(0, 0));
        p.next(pig, ChunkPos::new(0, 1));
        p.finish();
        assert_eq!(p.by.values().map(|t| t.1).sum::<u64>(), 2);
        assert_eq!(p.by.len(), 2);
        assert!(p.current.is_none());
    }

    #[test]
    fn one_profile_at_a_time() {
        let profiler = Profiler::<()>::default();
        assert!(!profiler.is_active());
        assert!(profiler.start((), Kind::Profile, 0));
        assert!(profiler.is_active());
        assert!(!profiler.start((), Kind::Profile, 0));
        let laps = ServerLaps {
            before: Duration::from_millis(1),
            worlds: Duration::from_millis(2),
            after: Duration::ZERO,
            total: Duration::from_millis(3),
        };
        let done = profiler
            .server_tick(laps)
            .expect("zero seconds end at once");
        assert_eq!(done.ticks, 1);
        assert!(!profiler.is_active());
        assert!(!profiler.start((), Kind::Profile, 0), "still collecting");
        profiler.collected();
        assert!(profiler.start((), Kind::Profile, 0));
    }
}
