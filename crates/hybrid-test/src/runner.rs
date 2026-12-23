//! Runs scenarios and compares their traces with the goldens.
//!
//! [`check`] runs a scenario twice, with the world's parallel phases run serially and in
//! parallel (verify mode): both traces must be identical. Then the trace must equal the golden
//! exactly: the blessed golden if the scenario has one, else the Vanilla recording.
//!
//! `HYBRID_BLESS=<scenario>,...` (or `all`; set by `cargo xtask golden bless`) writes the
//! traces of those scenarios as their blessed goldens instead of comparing them.
//! `HYBRID_SCENARIO=<scenario>,...` runs only those scenarios.
//! `HYBRID_SCENARIO_SHARD=<k>/<n>` runs only part k of n (CI jobs side by side): the
//! scenarios in name order, every n-th from the k-th on, so the parts together run all of them.
//!
//! [`check_quick`] is the quick tier (`cargo xtask parity quick`): the
//! fast scenarios without the slow ones listed in `scenarios/quick-skip.txt`.

use std::collections::HashMap;
use std::path::PathBuf;

use hybrid_base::{BlockPos, ChunkPos, jcast};
use hybrid_chunk::{BlockStates, PalettedContainer};
use hybrid_data::block::BlockState;

use crate::golden::{self, Keys};
use crate::scenario::{OpKind, Scenario, Tier};
use crate::trace::{Blocks, Frame, Trace};
use crate::world::{Execution, ScenarioWorld, SectionRead, WorldFactory, parse_state, state_name};

/// Differences listed per failing scenario.
const DIFF_LIMIT: usize = 30;

/// Runs `scenario` in a world from `factory` and records its trace.
pub fn record(
    scenario: &Scenario,
    factory: WorldFactory,
    execution: Execution,
) -> Result<Trace, String> {
    let mut frames = Vec::new();
    let mut trace = stream(scenario, factory, execution, &mut |_, frame| {
        frames.push(frame);
        Ok(true)
    })?;
    trace.frames = frames;
    Ok(trace)
}

/// Runs `scenario` in a world from `factory` and hands every frame to `sink` as it is
/// recorded, with the trace so far (its palette; it keeps no frames); the run stops early
/// when `sink` returns `false`. Returns the trace without frames.
pub fn stream(
    scenario: &Scenario,
    factory: WorldFactory,
    execution: Execution,
    sink: &mut dyn FnMut(&Trace, Frame) -> Result<bool, String>,
) -> Result<Trace, String> {
    let mut world = factory(&scenario.world, execution);
    for op in &scenario.setup {
        apply_in(world.as_mut(), scenario, op, false, &mut Vec::new())?;
    }
    world.settle_light();
    world.add_entities(&scenario.entities, scenario.entity_seed)?;
    world.settle_light();
    let mut trace = Trace::new(scenario.min, scenario.max);
    // Palette index per block state, filled as states show up.
    let mut cache = vec![u32::MAX; 1 << 16];
    // Each frame shares the unchanged blocks of the frame before (see `Frame::blocks`).
    let mut volume = Vec::new();
    let mut sections = Sections::new();
    let frame = observe(
        world.as_mut(),
        scenario,
        &mut trace,
        (&mut cache, &mut volume, &Blocks::default(), &mut sections),
        0,
    )?;
    // The actions in tick order (stable: in their order within a tick); a long session
    // replay has thousands.
    let mut actions: Vec<&crate::scenario::Op> = scenario.actions.iter().collect();
    actions.sort_by_key(|a| a.tick);
    let mut actions = actions.into_iter().peekable();
    let mut last = frame.blocks.clone();
    if !sink(&trace, frame)? {
        return Ok(trace);
    }
    for tick in 1..=scenario.ticks {
        crate::watchdog::tick(tick);
        for (i, spec) in scenario.entities.iter().enumerate() {
            if spec.join == Some(tick) {
                world.join(spec, i)?;
            }
        }
        world.client_begin()?;
        let mut acted = false;
        let mut feedback = Vec::new();
        while actions.peek().is_some_and(|a| a.tick < tick) {
            actions.next();
        }
        while let Some(op) = actions.next_if(|a| a.tick == tick) {
            apply_in(world.as_mut(), scenario, op, true, &mut feedback)?;
            acted = true;
        }
        world.client_end()?;
        // Vanilla handles a packet action at once, before the light of the tick's actions
        // settles; this world handles the packets with the clients' tick end, so their block
        // changes (a placed torch) settle after it.
        if acted {
            world.settle_light();
        }
        world.step();
        let mut frame = observe(
            world.as_mut(),
            scenario,
            &mut trace,
            (&mut cache, &mut volume, &last, &mut sections),
            tick,
        )?;
        if scenario.world.feedback {
            frame.feedback = feedback
                .into_iter()
                .map(crate::trace::canonical_feedback)
                .collect();
        }
        last.clone_from(&frame.blocks);
        if !sink(&trace, frame)? {
            break;
        }
    }
    Ok(trace)
}

/// [`apply`] in the op's dimension (default the overworld); the region's dimension stays
/// selected. The messages of commands go to `feedback`.
fn apply_in(
    world: &mut dyn ScenarioWorld,
    scenario: &Scenario,
    op: &crate::scenario::Op,
    action: bool,
    feedback: &mut Vec<String>,
) -> Result<(), String> {
    let dimension = op
        .dimension
        .as_deref()
        .unwrap_or(crate::scenario::OVERWORLD);
    if dimension == scenario.world.dimension {
        return apply(world, op, action, feedback);
    }
    world.select_dimension(dimension)?;
    let applied = apply(world, op, action, feedback);
    world.select_dimension(&scenario.world.dimension)?;
    applied
}

fn apply(
    world: &mut dyn ScenarioWorld,
    op: &crate::scenario::Op,
    action: bool,
    feedback: &mut Vec<String>,
) -> Result<(), String> {
    // The actions of a tick run in their order: what the clients sent before is handled first.
    if op.packet.is_none() {
        world.handle_pending_packets()?;
    }
    if let Some(hurt) = &op.hurt {
        return world.hurt(hurt);
    }
    if let Some(effect) = &op.effect {
        return world.effect(effect);
    }
    if let Some(use_item) = &op.use_item {
        return world.use_item(use_item);
    }
    if let Some(command) = &op.command {
        feedback.push(format!("/{command}"));
        feedback.extend(world.command(command)?);
        return Ok(());
    }
    if let Some(potion) = &op.throw_potion {
        return world.throw_potion(potion);
    }
    if let Some(click) = &op.player_use {
        return world.player_use(click);
    }
    if let Some(packet) = &op.packet {
        return world.packet(packet);
    }
    let updates = match op.kind {
        OpKind::Set => false,
        OpKind::Place => true,
        OpKind::Fill => action,
        OpKind::Hurt => return Err("hurt without its damage".to_owned()),
        OpKind::Lightning => return world.lightning(op.from),
        OpKind::Effect => return Err("effect without its effect".to_owned()),
        OpKind::UseItem | OpKind::Interact => return Err("use_item without its item".to_owned()),
        OpKind::Command => return Err("command without its line".to_owned()),
        OpKind::ThrowPotion => return Err("throw_potion without its potion".to_owned()),
        OpKind::Use | OpKind::Attack => {
            return Err("use without its click".to_owned());
        }
        OpKind::Packet => return Err("packet without its packet".to_owned()),
        OpKind::Force | OpKind::Unforce => {
            return world.set_forced(&op.chunks, op.kind == OpKind::Force);
        }
        OpKind::Restart => return world.restart(),
        OpKind::Bonemeal => return world.bonemeal(op.from),
    };
    let state = parse_state(&op.block)?;
    let (a, b) = (op.from, op.to);
    // `BlockPos.betweenClosed` order: x fastest, then y, then z.
    for z in a.z.min(b.z)..=a.z.max(b.z) {
        for y in a.y.min(b.y)..=a.y.max(b.y) {
            for x in a.x.min(b.x)..=a.x.max(b.x) {
                let pos = hybrid_base::BlockPos::new(x, y, z);
                if updates {
                    world.place_block(pos, state);
                } else {
                    world.set_block_raw(pos, state);
                }
            }
        }
    }
    Ok(())
}

/// What the frame before saw of each section of the region (chunk x, section y, chunk z):
/// its block container, `None` while its chunk was not loaded ([`ScenarioWorld::section_blocks`]).
type Sections = HashMap<(i32, i32, i32), Option<PalettedContainer<BlockStates>>>;

fn observe(
    world: &mut dyn ScenarioWorld,
    scenario: &Scenario,
    trace: &mut Trace,
    (cache, blocks, last, sections): (&mut [u32], &mut Vec<u32>, &Blocks, &mut Sections),
    tick: u32,
) -> Result<Frame, String> {
    let light = scenario.world.observe_light;
    let volume: usize = trace.size().iter().product();
    let blocks = if last.len() == volume {
        rescan(&*world, trace, cache, last, sections)
    } else {
        blocks.clear();
        for i in 0..volume {
            let pos = trace.pos_of(i);
            let read = read_block(&*world, pos);
            blocks.push(index_of(trace, cache, read));
        }
        remember_sections(&*world, trace, sections);
        Blocks::new(blocks, last)
    };
    let mut frame = Frame {
        tick,
        blocks,
        ..Frame::default()
    };
    world.block_ticks(trace.min, trace.max, &mut frame.block_ticks);
    world.fluid_ticks(trace.min, trace.max, &mut frame.fluid_ticks);
    world.entities(trace.min, trace.max, &mut frame.entities);
    if light {
        world.light(trace.min, trace.max, &mut frame.light);
    }
    if scenario.world.block_entities {
        world.block_entities(trace.min, trace.max, &mut frame.block_entities);
        frame.block_entities.sort_unstable();
    }
    frame.level_rng = world.level_rng();
    if scenario.world.scores {
        world.scores(&mut frame.scores);
        frame.scores.sort_unstable();
    }
    let classes = &scenario.world.client_classes;
    if scenario.world.client_view || !classes.is_empty() {
        frame.view = world.client_view()?;
    }
    if scenario.world.client_packets {
        frame.wire = world.client_wire();
    }
    if !classes.is_empty() {
        frame.classes = world.client_classes();
        classes.retain_lines(&mut frame.classes);
    }
    for view in &scenario.world.views {
        world.select_dimension(&view.dimension)?;
        world.entities(view.min, view.max, &mut frame.entities);
    }
    if !scenario.world.views.is_empty() {
        world.select_dimension(&scenario.world.dimension)?;
    }
    Ok(frame)
}

/// What a position of the region reads as: its block state, `None` in a chunk that is not
/// loaded ([`crate::scenario::UNLOADED`]).
fn read_block(world: &dyn ScenarioWorld, pos: BlockPos) -> Option<BlockState> {
    world.is_loaded(pos).then(|| world.block(pos))
}

/// The palette index of a read ([`read_block`]), adding the state to the palette if new.
fn index_of(trace: &mut Trace, cache: &mut [u32], read: Option<BlockState>) -> u32 {
    match read {
        Some(state) => {
            let slot = &mut cache[usize::from(state.0)];
            if *slot == u32::MAX {
                *slot = trace.intern(&state_name(state));
            }
            *slot
        }
        None => trace.intern(crate::scenario::UNLOADED),
    }
}

/// The sections of the region, as chunk x, section y, chunk z.
fn region_sections(trace: &Trace) -> impl Iterator<Item = (i32, i32, i32)> {
    let (min, max) = (trace.min, trace.max);
    ((min.z >> 4)..=(max.z >> 4)).flat_map(move |cz| {
        ((min.x >> 4)..=(max.x >> 4))
            .flat_map(move |cx| ((min.y >> 4)..=(max.y >> 4)).map(move |cy| (cx, cy, cz)))
    })
}

/// Takes what every section of the region holds as the frame's ([`Sections`]).
fn remember_sections(world: &dyn ScenarioWorld, trace: &Trace, sections: &mut Sections) {
    sections.clear();
    for key in region_sections(trace) {
        match world.section_blocks(ChunkPos::new(key.0, key.2), key.1) {
            SectionRead::Unknown => {}
            SectionRead::Unloaded => {
                sections.insert(key, None);
            }
            SectionRead::Blocks(now) => {
                sections.insert(key, Some(now.clone()));
            }
        }
    }
}

/// The blocks of the frame after `last`: only the sections whose content changed (or is not
/// known) are read again; equal containers read the same. New palette entries are added in
/// y, z, x order of their blocks, as a full read adds them.
fn rescan(
    world: &dyn ScenarioWorld,
    trace: &mut Trace,
    cache: &mut [u32],
    last: &Blocks,
    sections: &mut Sections,
) -> Blocks {
    let [sx, _, sz] = trace.size();
    let (min, max) = (trace.min, trace.max);
    let mut blocks = last.clone();
    let mut changed: Vec<(usize, Option<BlockState>)> = Vec::new();
    for key in region_sections(trace) {
        let now = match world.section_blocks(ChunkPos::new(key.0, key.2), key.1) {
            SectionRead::Unknown => {
                sections.remove(&key);
                None
            }
            SectionRead::Unloaded => Some(None),
            SectionRead::Blocks(blocks) => Some(Some(blocks)),
        };
        if let Some(now) = now {
            if sections
                .get(&key)
                .is_some_and(|before| before.as_ref() == now)
            {
                continue;
            }
            sections.insert(key, now.cloned());
        }
        let (cx, cy, cz) = key;
        for y in min.y.max(cy << 4)..=max.y.min((cy << 4) + 15) {
            for z in min.z.max(cz << 4)..=max.z.min((cz << 4) + 15) {
                for x in min.x.max(cx << 4)..=max.x.min((cx << 4) + 15) {
                    let read = read_block(world, BlockPos::new(x, y, z));
                    let i = (jcast::index(y - min.y) * sz + jcast::index(z - min.z)) * sx
                        + jcast::index(x - min.x);
                    let known = match read {
                        Some(state) => cache[usize::from(state.0)],
                        None => u32::MAX,
                    };
                    if known == u32::MAX || last.get(i) != Some(known) {
                        changed.push((i, read));
                    }
                }
            }
        }
    }
    changed.sort_unstable_by_key(|c| c.0);
    for (i, read) in changed {
        let index = index_of(trace, cache, read);
        if last.get(i) != Some(index) {
            let _ = blocks.set(i, index);
        }
    }
    blocks
}

/// Path of the Vanilla golden of a scenario (repository or bulk tier).
pub fn golden_path(scenario: &Scenario) -> PathBuf {
    match scenario.tier {
        Tier::Fast => golden::crate_dir()
            .join("goldens/scenarios")
            .join(format!("{}.json", scenario.name)),
        Tier::Bulk => golden::bulk_dir().join("scenarios").join(format!(
            "{}-{}.json",
            scenario.name,
            &scenario.sha1[..12]
        )),
    }
}

/// Path of the `k`th alternative Vanilla golden (from 1) of a scenario with `world.generated`:
/// Vanilla generates such chunks differently from run to run (#388), so it keeps up to five
/// recordings that differ, `<golden>.alt<k>.json` next to the golden (#406).
pub fn alternative_path(golden: &std::path::Path, k: usize) -> PathBuf {
    golden.with_extension(format!("alt{k}.json"))
}

/// Path of the blessed golden of a scenario.
pub fn blessed_path(scenario: &Scenario) -> PathBuf {
    golden::crate_dir()
        .join("goldens/blessed")
        .join(format!("{}.json", scenario.name))
}

fn bless_requested(name: &str) -> bool {
    std::env::var("HYBRID_BLESS")
        .is_ok_and(|v| v.split(',').any(|n| n.trim() == name || n.trim() == "all"))
}

/// The expected trace of a scenario: blessed, else Vanilla's, after checking its key.
fn expected(scenario: &Scenario) -> Result<Trace, String> {
    let blessed = blessed_path(scenario);
    if blessed.exists() {
        let trace = read_trace(&blessed)?;
        if trace.blessed_for.as_deref() != Some(scenario.sha1.as_str()) {
            return Err(format!(
                "{} was blessed for another version of the scenario; bless it again with \
                 `cargo xtask golden bless {}` or delete it",
                blessed.display(),
                scenario.name
            ));
        }
        return Ok(trace);
    }
    if scenario.world.profile != "vanilla" {
        return Err(format!(
            "profile `{}` cannot be recorded on Vanilla: bless the scenario with \
             `cargo xtask golden bless {}`",
            scenario.world.profile, scenario.name
        ));
    }
    let path = golden_path(scenario);
    match scenario.tier {
        Tier::Fast => Keys::check(
            path.parent().expect("golden directory"),
            &scenario.name,
            &scenario.sha1,
        )?,
        Tier::Bulk if !path.exists() => {
            return Err(format!(
                "bulk golden {} is missing; run `cargo xtask golden regen --bulk` (needs Java 25)",
                path.display()
            ));
        }
        Tier::Bulk => {}
    }
    read_trace(&path)
}

fn read_trace(path: &std::path::Path) -> Result<Trace, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Trace::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes both traces of a verify-mode difference to the system's temporary directory (rare
/// differences, often only under load, can then be read in full); names where.
fn keep_verify_traces(name: &str, serial: &Trace, parallel: &Trace) -> String {
    let dir = std::env::temp_dir().join("hybrid-parity-verify");
    let write = |side: &str, trace: &Trace| {
        std::fs::write(dir.join(format!("{name}.{side}.json")), trace.to_json())
    };
    if std::fs::create_dir_all(&dir).is_err()
        || write("serial", serial).is_err()
        || write("parallel", parallel).is_err()
    {
        return String::new();
    }
    format!(" (both traces in {})", dir.display())
}

/// Runs a scenario in verify mode and compares it with its golden (or blesses it).
pub fn check(scenario: &Scenario, factory: WorldFactory) -> Result<(), String> {
    crate::watchdog::run("serial");
    let serial = record(scenario, factory, Execution::Serial)?;
    crate::watchdog::run("parallel");
    let parallel = record(scenario, factory, Execution::Parallel)?;
    crate::watchdog::run("compare");
    let diff = serial.diff(&parallel, DIFF_LIMIT);
    if !diff.is_empty() {
        return Err(format!(
            "verify mode: the parallel run differs from the serial run{}:\n  {}",
            keep_verify_traces(&scenario.name, &serial, &parallel),
            diff.join("\n  ")
        ));
    }
    if bless_requested(&scenario.name) {
        let path = blessed_path(scenario);
        let mut trace = serial;
        trace.blessed_for = Some(scenario.sha1.clone());
        std::fs::create_dir_all(path.parent().expect("blessed directory"))
            .map_err(|e| e.to_string())?;
        std::fs::write(&path, trace.to_json()).map_err(|e| format!("{}: {e}", path.display()))?;
        eprintln!("blessed {}", path.display());
        return Ok(());
    }
    let mut expected = vec![expected(scenario)?];
    if scenario.world.generated && !blessed_path(scenario).exists() {
        // The other Vanilla recordings: the scenario equals one of them exactly (#406).
        let golden = golden_path(scenario);
        for k in 1.. {
            let path = alternative_path(&golden, k);
            if !path.exists() {
                break;
            }
            expected.push(read_trace(&path)?);
        }
    }
    let mut serial = serial;
    for trace in &mut expected {
        scenario.world.client_classes.retain(trace);
    }
    if scenario.world.client_view && !scenario.world.view_events {
        // Level and entity events only count where the scenario asks for them.
        for trace in expected.iter_mut().chain([&mut serial]) {
            for frame in &mut trace.frames {
                frame
                    .view
                    .retain(|e| !e.contains(" level_event ") && !e.contains(" entity_event "));
            }
        }
    }
    if scenario.world.unordered_ticks {
        expected.iter_mut().for_each(Trace::sort_ticks);
        serial.sort_ticks();
    }
    // With several recordings, the one the run follows longest.
    let (expected, first) = expected
        .iter()
        .map(|e| (e, e.first_divergence(&serial)))
        .rev()
        .max_by_key(|(_, t)| t.unwrap_or(u32::MAX))
        .expect("a golden");
    let known = scenario.diverges.as_ref();
    if first == known.map(|d| d.tick) {
        return crate::packet_stream::check(scenario, expected, &serial, &parallel);
    }
    let diff = expected.diff(&serial, DIFF_LIMIT);
    match (known, first) {
        (Some(d), None) => Err(format!(
            "matches the golden now: remove scenarios/divergences/{}.toml (tick {}: {})",
            scenario.name, d.tick, d.cause
        )),
        (Some(d), Some(t)) => Err(format!(
            "the first divergence moved from tick {} to tick {t} ({}; {}, owner {}): {} the \
             tick in scenarios/divergences/{}.toml if intended:\n  {}",
            d.tick,
            scenario.description,
            d.cause,
            d.owner,
            if t > d.tick {
                "progress, raise"
            } else {
                "regression, or lower"
            },
            scenario.name,
            diff.join("\n  ")
        )),
        _ => Err(format!(
            "differs from the golden ({}):\n  {}",
            scenario.description,
            diff.join("\n  ")
        )),
    }
}

/// Parses a `HYBRID_SCENARIO_SHARD` value `<k>/<n>` into (k, n).
fn shard(v: &str) -> Option<(usize, usize)> {
    let (k, n) = v.trim().split_once('/')?;
    let (k, n) = (k.trim().parse().ok()?, n.trim().parse().ok()?);
    (1 <= k && k <= n).then_some((k, n))
}

/// Checks every scenario of a tier; returns one message per failing scenario.
pub fn check_tier(tier: Tier, factory: WorldFactory) -> Vec<String> {
    check_where(tier, factory, &[])
}

/// Checks the quick tier: the fast scenarios except those in `scenarios/quick-skip.txt` (one
/// name per line, `#` comments). The full fast tier still runs them all.
pub fn check_quick(factory: WorldFactory) -> Vec<String> {
    let path = Scenario::dir().join("quick-skip.txt");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => return vec![format!("{}: {e}", path.display())],
    };
    let skip: Vec<&str> = text
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .collect();
    let stale: Vec<&str> = skip
        .iter()
        .copied()
        .filter(|n| !Scenario::dir().join(format!("{n}.json")).is_file())
        .collect();
    if !stale.is_empty() {
        return vec![format!(
            "{}: no such scenarios (remove them): {}",
            path.display(),
            stale.join(", ")
        )];
    }
    check_where(Tier::Fast, factory, &skip)
}

fn check_where(tier: Tier, factory: WorldFactory, skip: &[&str]) -> Vec<String> {
    let scenarios = match Scenario::all() {
        Ok(s) => s,
        Err(e) => return vec![e],
    };
    let only = std::env::var("HYBRID_SCENARIO").ok();
    let (part, parts) = match std::env::var("HYBRID_SCENARIO_SHARD") {
        Ok(v) => match shard(&v) {
            Some(s) => s,
            None => {
                return vec![format!(
                    "HYBRID_SCENARIO_SHARD={v}: expected <k>/<n>, 1 <= k <= n"
                )];
            }
        },
        Err(_) => (1, 1),
    };
    let todo: Vec<&Scenario> = scenarios
        .iter()
        .filter(|s| s.tier == tier && !skip.contains(&s.name.as_str()))
        .filter(|s| {
            only.as_deref()
                .is_none_or(|o| o.split(',').any(|n| n.trim() == s.name))
        })
        .enumerate()
        .filter(|(i, _)| i % parts == part - 1)
        .map(|(_, s)| s)
        .collect();
    // Scenarios with a data pack change the installed game data (`install_game_data`, e.g.
    // enchantment registry ids) that every server of the process reads: they run alone in
    // processes of their own, side by side with the others (`check_alone`).
    let (mut alone, mut todo): (Vec<&Scenario>, Vec<&Scenario>) =
        todo.into_iter().partition(|s| s.world.datapack.is_some());
    // `cargo xtask parity quick` runs the two groups in two processes side by side; `serial`
    // is a process of `check_alone`.
    let mode = std::env::var("HYBRID_SCENARIO_ALONE");
    match mode.as_deref() {
        Ok("skip") => alone.clear(),
        Ok("only" | "serial") => todo.clear(),
        Ok(v) => {
            return vec![format!("HYBRID_SCENARIO_ALONE={v}: expected skip or only")];
        }
        Err(_) => {}
    }
    // The libtest thread is named after the test: the processes of `check_alone` run it.
    let test = std::thread::current()
        .name()
        .filter(|n| *n != "main" && mode.as_deref() != Ok("serial"))
        .map(str::to_owned);
    // Scenarios are independent: run them on all cores, report in name order.
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let limit = match crate::watchdog::limit(tier) {
        Ok(l) => l,
        Err(e) => return vec![e],
    };
    // One watchdog slot per worker and one for the data pack scenarios run here.
    let slots = threads.min(todo.len()) + 1;
    crate::watchdog::Watchdog::guard(limit, slots, |watchdog| {
        run_all(&todo, &alone, test.as_deref(), threads, factory, watchdog)
    })
}

/// Runs `todo` on `threads` workers and the data pack scenarios `alone` (in processes of
/// their own when the test is named `test`); returns one message per failing scenario, in
/// name order.
fn run_all(
    todo: &[&Scenario],
    alone: &[&Scenario],
    test: Option<&str>,
    threads: usize,
    factory: WorldFactory,
    watchdog: Option<&crate::watchdog::Watchdog>,
) -> Vec<String> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let workers = threads.min(todo.len());
    let (mut results, alone_failed) = std::thread::scope(|scope| {
        let alone_run = test
            .filter(|_| !alone.is_empty())
            .map(|t| scope.spawn(move || check_alone(alone, t, threads)));
        let workers: Vec<_> = (0..workers)
            .map(|w| {
                let next = &next;
                scope.spawn(move || {
                    if let Some(watchdog) = watchdog {
                        watchdog.enter(w);
                    }
                    let mut failed = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(s) = todo.get(i) else {
                            return failed;
                        };
                        let _running = crate::watchdog::begin(&s.name);
                        if let Err(e) = check(s, factory) {
                            failed.push((i, format!("{}: {e}", s.name)));
                        }
                    }
                })
            })
            .collect();
        let results: Vec<(usize, String)> = workers
            .into_iter()
            .flat_map(|w| w.join().unwrap_or_else(|p| std::panic::resume_unwind(p)))
            .collect();
        let alone_failed =
            alone_run.map(|r| r.join().unwrap_or_else(|p| std::panic::resume_unwind(p)));
        (results, alone_failed)
    });
    // Here, one after the other, when this process is one of `check_alone`'s (or the test has
    // no name to run it by).
    let alone_failed = alone_failed.unwrap_or_else(|| {
        if let Some(watchdog) = watchdog {
            watchdog.enter(workers);
        }
        alone
            .iter()
            .filter_map(|s| {
                let _running = crate::watchdog::begin(&s.name);
                check(s, factory).err().map(|e| format!("{}: {e}", s.name))
            })
            .collect()
    });
    for (i, f) in alone_failed.into_iter().enumerate() {
        results.push((todo.len().saturating_add(i), f));
    }
    results.sort_by_key(|r| r.0);
    results.into_iter().map(|r| r.1).collect()
}

/// Whether the test data pack `name` has enchantments of its own.
fn adds_enchantments(name: &str) -> bool {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("datapacks")
        .join(name)
        .join("data");
    std::fs::read_dir(data).is_ok_and(|dirs| {
        dirs.flatten()
            .any(|d| d.path().join("enchantment").is_dir())
    })
}

/// Runs the data pack scenarios `alone` in child processes of this test binary, `threads / 4`
/// (at least 2) at a time: each runs test `test` for its scenarios with
/// `HYBRID_SCENARIO_ALONE=serial`, one after the other in its own process. The registry
/// names of saved items stay those of a process's first server, so a pack with enchantments has
/// a process of its own; the scenarios of the others share as many as run at a time.
/// Returns one message per failing child, with its output.
fn check_alone(alone: &[&Scenario], test: &str, threads: usize) -> Vec<String> {
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => return vec![format!("data pack scenarios: test binary: {e}")],
    };
    let parts = (threads / 4).max(2);
    let mut groups = std::collections::BTreeMap::<_, Vec<&str>>::new();
    for (i, s) in alone.iter().enumerate() {
        let own = s.world.datapack.as_deref().filter(|p| adds_enchantments(p));
        let shared = if own.is_some() { 0 } else { i % parts };
        groups.entry((own, shared)).or_default().push(&s.name);
    }
    let groups: Vec<String> = groups.into_values().map(|names| names.join(",")).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let run = || {
        let mut done = Vec::new();
        while let Some(names) = groups.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
        {
            let mut cmd = std::process::Command::new(&exe);
            cmd.args(["--exact", test, "--include-ignored", "--test-threads", "1"])
                .env("HYBRID_SCENARIO", names)
                .env("HYBRID_SCENARIO_ALONE", "serial")
                .env_remove("HYBRID_SCENARIO_SHARD")
                .stdin(std::process::Stdio::null());
            done.push((names, cmd.output()));
        }
        done
    };
    std::thread::scope(|scope| {
        let runs: Vec<_> = (0..parts.min(groups.len()))
            .map(|_| scope.spawn(run))
            .collect();
        runs.into_iter()
            .flat_map(|r| r.join().unwrap_or_else(|p| std::panic::resume_unwind(p)))
            .filter_map(|(names, out)| match out {
                Ok(o) if o.status.success() => None,
                Ok(o) => Some(format!(
                    "data pack scenarios {names} ({}):\n{}{}",
                    o.status,
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                )),
                Err(e) => Some(format!(
                    "data pack scenarios {names}: {}: {e}",
                    exe.display()
                )),
            })
            .collect()
    })
}
