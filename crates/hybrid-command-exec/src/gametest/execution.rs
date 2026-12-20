//! Running test batches: structure placement, ticking, retries, reports and listeners.

use super::super::Env;
use super::super::source::CommandSource;
use super::{
    Batch, EnvRef, GameTests, GridState, Info, Registry, Report, Runner, Spawner, Step, TestError,
    TickerState, activate, block_aabb, end_environment, minmax, output_player_coordinates,
    output_test_coordinates, place_test_structure, say, shape_of, size_i, unforce_all, with_tests,
};
use crate::Parts;
use crate::WorldId;
use hybrid_base::Aabb;
use hybrid_data::block::ids;
use hybrid_data::names;
use hybrid_game::block::{
    self,
    test_instance::{self, Data, Status, TestInstance},
};
use hybrid_game::level::{Level, update};
use hybrid_protocol::text::{Arg, Color, Component, NamedColor};
use hybrid_worldgen::template::transform::Rotation;
use std::fmt::Write as _;
use std::sync::Arc;

impl Runner {
    pub fn from_infos(
        mut infos: Vec<Info>,
        max_per_batch: usize,
        existing: Spawner,
        new: Spawner,
        halt_on_error: bool,
        clear_between_batches: bool,
        source: CommandSource,
    ) -> Runner {
        let mut reports = Vec::new();
        for (i, info) in infos.iter_mut().enumerate() {
            info.report = i;
            reports.push(Report::default());
        }
        let all: Vec<usize> = (0..infos.len()).collect();
        let batches = batch(&infos, &all, max_per_batch);
        Runner {
            infos,
            reports,
            batches,
            current: None,
            pending: None,
            rerun: Vec::new(),
            stopped: true,
            environment: None,
            existing,
            new,
            halt_on_error,
            clear_between_batches,
            max_per_batch,
            source,
            dimensions: Vec::new(),
        }
    }
}

/// `GameTestBatchFactory.fromGameTestInfo(max)`: grouped by environment and dimension in
/// order of first appearance, split into batches of at most `max`.
fn batch(infos: &[Info], tests: &[usize], max: usize) -> Vec<Batch> {
    let mut groups: Vec<(EnvRef, WorldId, Vec<usize>)> = Vec::new();
    for &i in tests {
        let info = &infos[i];
        let key = (&info.test.environment, info.world);
        match groups.iter_mut().find(|(e, w, _)| (e, *w) == key) {
            Some((_, _, list)) => list.push(i),
            None => groups.push((info.test.environment.clone(), info.world, vec![i])),
        }
    }
    let mut out = Vec::new();
    for (environment, world, list) in groups {
        for (index, chunk) in list.chunks(max.max(1)).enumerate() {
            out.push(Batch {
                index,
                tests: chunk.to_vec(),
                environment: environment.clone(),
                world,
            });
        }
    }
    out
}

/// `TestCommand.trackAndStartRunner`.
pub(super) fn track_and_start(
    tests: &mut GameTests,
    step: &mut Step<'_, '_>,
    mut runner: Runner,
) -> i32 {
    for info in &mut runner.infos {
        info.tracked = true;
    }
    runner.stopped = false;
    tests.ticking.clear();
    tests.runner = Some(runner);
    run_batch(tests, step, 0);
    1
}

/// `GameTestRunner.runBatch`.
fn run_batch(tests: &mut GameTests, step: &mut Step<'_, '_>, index: usize) {
    let Some(runner) = tests.runner.as_mut() else {
        return;
    };
    if index >= runner.batches.len() {
        end_environment(runner, step);
        run_scheduled_reruns(tests, step);
        return;
    }
    if runner.batches[index].world != step.env.world {
        runner.pending = Some(index);
        return;
    }
    runner.pending = None;
    let registry = tests.registry(step.env.global);
    let Some(runner) = tests.runner.as_mut() else {
        return;
    };
    let level = &mut *step.env.level;
    if index > 0 && runner.clear_between_batches {
        let last: Vec<usize> = runner.batches[index - 1].tests.clone();
        for i in last {
            if let Some(pos) = runner.infos[i].pos {
                let shape = shape_of(&registry, level, pos);
                if let Some(t) = test_instance::get(level, pos) {
                    let area = t.test_box(pos, shape);
                    test_instance::clear_space(level, area);
                }
                level.destroy_block(pos, false, None);
            }
        }
    }
    let world = step.env.world;
    {
        let Runner {
            infos,
            existing,
            new,
            ..
        } = &mut *runner;
        existing.on_batch_start(&registry, level, world, infos);
        new.on_batch_start(&registry, level, world, infos);
    }
    let batch_tests = runner.batches[index].tests.clone();
    let mut spawned = Vec::new();
    for i in batch_tests {
        let in_place = runner.infos[i].pos.is_some();
        let ok = {
            let Runner {
                infos,
                reports,
                existing,
                new,
                ..
            } = &mut *runner;
            let spawner = if in_place && !matches!(existing, Spawner::SameAsNew) {
                existing
            } else {
                new
            };
            spawner.spawn(&registry, level, infos, reports, i)
        };
        if ok {
            spawned.push(i);
        }
    }
    let environment = runner.batches[index].environment.clone();
    log::info!(
        "Running test environment '{}' batch {} ({} tests)...",
        environment.registered_name(),
        runner.batches[index].index,
        spawned.len()
    );
    end_environment(runner, step);
    let activation = registry
        .environment(&environment)
        .map(|d| activate(d, &registry, step));
    let Some(runner) = tests.runner.as_mut() else {
        return;
    };
    runner.environment = activation;
    runner.current = Some(index);
    // `TestBatchSummaryDisplayer.testBatchStarting`.
    runner.source.send_success(
        step.env.global,
        Component::translatable_args(
            "commands.test.batch.starting",
            vec![
                Arg::String(environment.registered_name()),
                Arg::Int(i32::try_from(runner.batches[index].index).unwrap_or(i32::MAX)),
            ],
        ),
        true,
    );
    for &i in &spawned {
        runner.infos[i].in_batch = true;
    }
    runner.batches[index].tests.clone_from(&spawned);
    tests.ticking.extend(spawned);
}

/// `GameTestRunner.runScheduledRerunTests`.
fn run_scheduled_reruns(tests: &mut GameTests, step: &mut Step<'_, '_>) {
    let Some(runner) = tests.runner.as_mut() else {
        return;
    };
    if runner.rerun.is_empty() {
        runner.batches.clear();
        runner.stopped = true;
        return;
    }
    let names: Vec<String> = runner
        .rerun
        .iter()
        .map(|&i| runner.infos[i].test.id.clone())
        .collect();
    log::info!("Starting re-run of tests: {}", names.join(", "));
    let rerun = std::mem::take(&mut runner.rerun);
    runner.batches = batch(&runner.infos, &rerun, runner.max_per_batch);
    runner.stopped = false;
    run_batch(tests, step, 0);
}

/// `GameTestRunner.rerunTest`.
fn rerun_test(runner: &mut Runner, i: usize) -> usize {
    let old = &runner.infos[i];
    let mut copy = Info::new(
        Arc::clone(&old.test),
        old.world,
        old.extra_rotation,
        old.retry,
    );
    copy.pos = old.pos;
    copy.report = old.report;
    copy.tracked = old.tracked;
    runner.infos.push(copy);
    let index = runner.infos.len() - 1;
    runner.rerun.push(index);
    index
}

impl Spawner {
    /// `onBatchStart`: a grid that clears on batches clears the last batch's tests and starts
    /// at its first corner again.
    fn on_batch_start(
        &mut self,
        registry: &Registry,
        level: &mut Level,
        world: WorldId,
        infos: &[Info],
    ) {
        let Spawner::Grid(grid) = self else {
            return;
        };
        if !grid.clear_on_batch {
            return;
        }
        let Some(state) = grid.grids.get_mut(&world.0) else {
            return;
        };
        for &i in &state.last_batch {
            let Some(pos) = infos.get(i).and_then(|t| t.pos) else {
                continue;
            };
            let shape = shape_of(registry, level, pos);
            if let Some(t) = test_instance::get(level, pos) {
                let area = t.test_box(pos, shape);
                test_instance::clear_space(level, area);
            }
        }
        state.last_batch.clear();
        state.next = state.first;
        state.row = block_aabb(state.first);
        state.row_count = 0;
    }

    /// `spawnStructure`: whether the test got its structure.
    fn spawn(
        &mut self,
        registry: &Registry,
        level: &mut Level,
        infos: &mut [Info],
        reports: &mut [Report],
        i: usize,
    ) -> bool {
        match self {
            Spawner::NotSet | Spawner::SameAsNew => false,
            Spawner::InPlace => {
                if prepare_structure(registry, level, &mut infos[i], reports) {
                    start_execution(&mut infos[i], 1);
                    true
                } else {
                    false
                }
            }
            Spawner::Grid(grid) => {
                let world = infos[i].world;
                let first = grid.first.get(&world.0).copied().unwrap_or_default();
                let state = grid.grids.entry(world.0).or_insert_with(|| GridState {
                    first,
                    next: first,
                    row: block_aabb(first),
                    row_count: 0,
                    last_batch: Vec::new(),
                });
                let corner = state.next;
                infos[i].pos = Some(corner);
                if !prepare_structure(registry, level, &mut infos[i], reports) {
                    return false;
                }
                start_execution(&mut infos[i], 1);
                let shape = infos[i].test.shape();
                let Some(t) = test_instance::get(level, corner) else {
                    return true;
                };
                let bounds = t.test_box(corner, shape).aabb();
                state.row = minmax(state.row, bounds);
                state.next.x += size_i(bounds.max_x - bounds.min_x) + 5;
                state.row_count += 1;
                if state.row_count >= grid.tests_per_row {
                    state.row_count = 0;
                    state.next.z += size_i(state.row.max_z - state.row.min_z) + 6;
                    state.next.x = state.first.x;
                    state.row = block_aabb(state.next);
                }
                state.last_batch.push(i);
                true
            }
        }
    }
}

/// `GameTestInfo.startExecution(delay)`.
fn start_execution(info: &mut Info, delay: i32) {
    info.tick = -(info.test.setup_ticks + delay + 1);
}

/// `GameTestInfo.prepareTestStructure`: a test instance block at the test's position with its
/// structure placed.
fn prepare_structure(
    registry: &Registry,
    level: &mut Level,
    info: &mut Info,
    reports: &mut [Report],
) -> bool {
    let Some(pos) = info.pos else {
        return false;
    };
    level.set_block(pos, ids::TEST_INSTANCE_BLOCK.default_state(), update::ALL);
    if test_instance::get(level, pos).is_none() {
        return false;
    }
    let size = level
        .structure_template(&info.test.structure)
        .map_or([1, 1, 1], |t| {
            let s = t.size();
            [s.x, s.y, s.z]
        });
    test_instance::set(
        level,
        pos,
        Data {
            test: Some(info.test.id.clone()),
            size,
            rotation: info.extra_rotation,
            ignore_entities: false,
            status: Status::Cleared,
            error_message: None,
        },
    );
    place_structure(registry, level, info, reports);
    true
}

/// `GameTestInfo.placeStructure`.
fn place_structure(
    registry: &Registry,
    level: &mut Level,
    info: &mut Info,
    reports: &mut [Report],
) {
    if info.placed {
        return;
    }
    let Some(pos) = info.pos else {
        return;
    };
    if !place_test_structure(registry, level, pos) {
        let name = test_instance::get(level, pos).map_or_else(
            || Component::translatable("test_instance_block.invalid_test", vec![]),
            TestInstance::test_name,
        );
        let name = level_english(&name);
        info.fail(Component::translatable_args(
            "test.error.structure.failure",
            vec![Arg::String(name)],
        ));
    }
    info.placed = true;
    let shape = info.test.shape();
    test_instance::encase_structure(level, pos, shape);
    if let Some(t) = test_instance::get(level, pos) {
        let area = t.test_box(pos, shape);
        level.chunks.clear_block_ticks(area.min, area.max);
        level.clear_block_events(area.min, area.max);
    }
    // `ReportGameListener.testStructureLoaded`.
    if let Some(r) = reports.get_mut(info.report) {
        r.attempts += 1;
    }
}

/// `Component.getString` of a test name (a literal id or the invalid test key).
fn level_english(name: &Component) -> String {
    name.plain()
}

/// `GameTestTicker.tick` for the tests of `world`, and a batch that waits for this world.
pub fn tick(env: &mut Env<'_>) {
    with_tests(env, |tests, step| {
        let Some(runner) = tests.runner.as_ref() else {
            return;
        };
        let pending = runner
            .pending
            .filter(|&p| runner.batches.get(p).map(|b| b.world) == Some(step.env.world));
        if let Some(pending) = pending {
            run_batch(tests, step, pending);
        }
        if tests.runner.is_none() {
            return;
        }
        tests.state = TickerState::Running;
        let snapshot = tests.ticking.clone();
        let registry = tests.registry(step.env.global);
        for i in snapshot {
            let Some(runner) = tests.runner.as_ref() else {
                break;
            };
            if runner
                .infos
                .get(i)
                .is_none_or(|t| t.world != step.env.world)
            {
                continue;
            }
            tick_info(tests, step, &registry, i);
        }
        if let Some(runner) = tests.runner.as_ref() {
            tests
                .ticking
                .retain(|&i| runner.infos.get(i).is_some_and(|t| !t.done));
        }
        let finishing = tests.state;
        tests.state = TickerState::Idle;
        if finishing == TickerState::Halting {
            tests.clear(step);
        }
    });
}

/// `GameTestInfo.tick(runner)`.
fn tick_info(tests: &mut GameTests, step: &mut Step<'_, '_>, registry: &Registry, i: usize) {
    let Some(runner) = tests.runner.as_mut() else {
        return;
    };
    let level = &mut *step.env.level;
    let info = &mut runner.infos[i];
    if info.done {
        return;
    }
    if !info.placed {
        info.fail(Component::translatable(
            "test.error.ticking_without_structure",
            vec![],
        ));
    }
    let block = info.pos.and_then(|p| test_instance::get(level, p).cloned());
    if block.is_none() {
        info.fail(Component::translatable(
            "test.error.missing_block_entity",
            vec![],
        ));
    }
    if info.error.is_some() {
        info.finish();
    } else if !info.chunks_loaded {
        let (Some(pos), Some(block)) = (info.pos, block.as_ref()) else {
            return;
        };
        let area = block.structure_box(pos, info.test.shape());
        if !area
            .chunks()
            .all(|c| level.entities.store.is_chunk_ticking(c.x, c.z))
        {
            return;
        }
        info.chunks_loaded = true;
    }
    tick_internal(info, level, registry);
    if !info.done {
        return;
    }
    if info.error.is_some() {
        test_failed(tests, step, i);
    } else {
        test_passed(tests, step, i);
    }
}

/// The block based test of a test (`GameTestHelper` over its structure).
fn block_based(level: &Level, info: &Info) -> Option<block::BlockBasedTest> {
    let pos = info.pos?;
    let block = test_instance::get(level, pos)?;
    let shape = info.test.shape();
    let b = block.structure_box(pos, shape);
    let mut size = [
        b.max.x - b.min.x + 1,
        b.max.y - b.min.y + 1,
        b.max.z - b.min.z + 1,
    ];
    if matches!(
        info.rotation(),
        Rotation::Clockwise90 | Rotation::Counterclockwise90
    ) {
        size.swap(0, 2);
    }
    Some(block::BlockBasedTest {
        origin: block.start_corner(pos, shape),
        rotation: info.rotation(),
        size,
    })
}

/// The exception of a failed assertion at `tick`.
fn assertion(failure: block::Failure, tick: i32) -> TestError {
    match failure.at {
        Some((absolute, relative)) => TestError::Pos {
            message: *failure.message,
            absolute,
            relative,
            tick,
        },
        None => TestError::Assert {
            message: *failure.message,
            tick,
        },
    }
}

/// `GameTestInfo.tickInternal`.
fn tick_internal(info: &mut Info, level: &mut Level, registry: &Registry) {
    info.tick += 1;
    if info.tick < 0 {
        return;
    }
    if !info.started {
        start_test(info, level);
    }
    // `runAtTickTimeMap`: one check per tick from the start until the timeout.
    while let Some((next, until)) = info.checks {
        if next > info.tick || next >= until {
            break;
        }
        info.checks = Some((next + 1, until));
        let Some(test) = block_based(level, info) else {
            break;
        };
        match test.check(level) {
            Ok(true) => succeed(info, level),
            Ok(false) => {}
            Err(e) => info.error = Some(assertion(e, info.tick)),
        }
    }
    let _ = registry;
    if info.tick > info.test.max_ticks {
        info.error = Some(TestError::Timeout(Component::translatable_args(
            "test.error.timeout.no_result",
            vec![Arg::Int(info.test.max_ticks)],
        )));
    }
}

/// `GameTestInfo.startTest`.
fn start_test(info: &mut Info, level: &mut Level) {
    info.started = true;
    info.started_at = Some(hybrid_platform::time::now());
    if let Some(pos) = info.pos {
        test_instance::set_status(level, pos, Status::Running);
    }
    match info.test.function.clone() {
        // `BuiltinTestFunctions.ALWAYS_PASS`.
        Some(f) if f == names::permission_check_type::ALWAYS_PASS => succeed(info, level),
        Some(f) => {
            info.error = Some(TestError::Unknown(format!(
                "Trying to access missing test function: {f}"
            )));
        }
        None => {
            let Some(test) = block_based(level, info) else {
                return;
            };
            match test.run(level) {
                Ok(()) => info.checks = Some((info.tick, info.test.max_ticks)),
                Err(e) => info.error = Some(assertion(e, info.tick)),
            }
        }
    }
}

/// `GameTestInfo.succeed`: entities other than players in the structure go.
fn succeed(info: &mut Info, level: &mut Level) {
    if info.error.is_some() {
        return;
    }
    info.finish();
    let Some(pos) = info.pos else {
        return;
    };
    let Some(block) = test_instance::get(level, pos) else {
        return;
    };
    let b = block.structure_box(pos, info.test.shape()).aabb();
    let area = Aabb::new(
        b.min_x - 1.0,
        b.min_y - 1.0,
        b.min_z - 1.0,
        b.max_x + 1.0,
        b.max_y + 1.0,
        b.max_z + 1.0,
    );
    let mut found = Vec::new();
    level
        .entities
        .store
        .for_each_non_player_in(&area, |id| found.push(id));
    for id in found {
        if level.entities.player(id).is_none() {
            level.entities.despawn(id);
        }
    }
}

/// `ReportGameListener.reportPassed`.
fn report_passed(runner: &Runner, level: &mut Level, global: &Parts<'_>, i: usize, text: String) {
    if let Some(pos) = runner.infos[i].pos
        && test_instance::get(level, pos).is_some()
    {
        test_instance::set_status(level, pos, Status::Finished);
    }
    say(global, NamedColor::Green, text);
    log::info!(
        "{} passed! ({}ms)",
        runner.infos[i].test.id,
        runner.infos[i].run_time()
    );
}

/// `ReportGameListener.reportFailure` with the error message of `visualizeFailedTest`.
fn report_failure(
    runner: &Runner,
    level: &mut Level,
    global: &Parts<'_>,
    i: usize,
    description: Component,
    message: &str,
    root: Option<&TestError>,
) {
    let info = &runner.infos[i];
    if let Some(pos) = info.pos
        && test_instance::get(level, pos).is_some()
    {
        test_instance::set_error_message(level, pos, description);
    }
    let text = format!(
        "{}{} failed! {}",
        if info.test.required {
            ""
        } else {
            "(optional) "
        },
        info.test.id,
        message
    );
    let color = if info.test.required {
        NamedColor::Red
    } else {
        NamedColor::Yellow
    };
    say(global, color, text.clone());
    if let Some(TestError::Pos {
        absolute, message, ..
    }) = root
        && let Some(pos) = info.pos
    {
        test_instance::mark_error(level, pos, *absolute, message.clone());
    }
    if info.test.required {
        log::error!("{text}");
    } else {
        log::warn!("{text}");
    }
}

/// The description and the message `reportFailure` shows for a test's own error.
fn failure_text(frame: &dyn crate::CommandFrame, error: &TestError) -> (Component, String) {
    let description = match error {
        TestError::Assert { .. } | TestError::Pos { .. } => error.description(),
        _ => Component::text(error.message(frame)),
    };
    (description, error.message(frame))
}

/// `ReportGameListener.handleRetry`.
fn handle_retry(tests: &mut GameTests, step: &mut Step<'_, '_>, i: usize, passed: bool) {
    let global = step.env.global;
    let Some(runner) = tests.runner.as_mut() else {
        return;
    };
    let info = &runner.infos[i];
    let report = runner.reports[info.report];
    let retry = info.retry;
    let mut report_as = format!(
        "[Run: {:4}, Ok: {:4}, Fail: {:4}",
        report.attempts,
        report.successes,
        report.attempts - report.successes
    );
    if !retry.unlimited() {
        let _ = write!(report_as, ", Left: {:4}", retry.tries - report.attempts);
    }
    report_as.push(']');
    let name = format!(
        "{} {}! {}ms",
        info.test.id,
        if passed { "passed" } else { "failed" },
        info.run_time()
    );
    let text = format!("{report_as:<53}{name}");
    if passed {
        report_passed(runner, step.env.level, global, i, text);
    } else {
        say(global, NamedColor::Red, text);
    }
    if retry.has_tries_left(report.attempts, report.successes) {
        rerun(tests, step, i);
    }
}

/// `GameTestRunner.rerunTest` with the summary tracker taking the copy.
fn rerun(tests: &mut GameTests, step: &mut Step<'_, '_>, i: usize) {
    let Some(runner) = tests.runner.as_mut() else {
        return;
    };
    rerun_test(runner, i);
    if runner.stopped {
        run_scheduled_reruns(tests, step);
    }
}

/// The listeners of a passed test in Vanilla's order: the report, the summary, the batch.
fn test_passed(tests: &mut GameTests, step: &mut Step<'_, '_>, i: usize) {
    let global = step.env.global;
    // `ReportGameListener.testPassed`.
    {
        let Some(runner) = tests.runner.as_mut() else {
            return;
        };
        let report = runner.infos[i].report;
        runner.reports[report].successes += 1;
    }
    let (retry, flaky, required, attempts, successes, tick) = {
        let Some(runner) = tests.runner.as_ref() else {
            return;
        };
        let info = &runner.infos[i];
        let r = runner.reports[info.report];
        (
            info.retry,
            info.test.max_attempts > 1,
            info.test.required_successes,
            r.attempts,
            r.successes,
            info.tick,
        )
    };
    if retry.has_retries() {
        handle_retry(tests, step, i, true);
    } else if !flaky {
        if let Some(runner) = tests.runner.as_ref() {
            let info = &runner.infos[i];
            let text = format!(
                "{} passed! ({}ms / {}gameticks)",
                info.test.id,
                info.run_time(),
                tick
            );
            report_passed(runner, step.env.level, global, i, text);
        }
    } else if successes >= required {
        if let Some(runner) = tests.runner.as_ref() {
            let text = format!(
                "{} passed {} times of {} attempts.",
                runner.infos[i].test.id, successes, attempts
            );
            report_passed(runner, step.env.level, global, i, text);
        }
    } else {
        if let Some(runner) = tests.runner.as_ref() {
            say(
                global,
                NamedColor::Green,
                format!(
                    "Flaky test {} succeeded, attempt: {} successes: {}",
                    runner.infos[i].test.id, attempts, successes
                ),
            );
        }
        rerun(tests, step, i);
    }
    summary_listener(tests, step, i);
    batch_listener(tests, step, i, true);
}

/// The listeners of a failed test: the report, the summary, the failed tests, the batch.
fn test_failed(tests: &mut GameTests, step: &mut Step<'_, '_>, i: usize) {
    let global = step.env.global;
    let Some(runner) = tests.runner.as_ref() else {
        return;
    };
    let info = &runner.infos[i];
    let Some(error) = info.error.clone() else {
        return;
    };
    let report = runner.reports[info.report];
    let test = Arc::clone(&info.test);
    let has_retries = info.retry.has_retries();
    if test.max_attempts <= 1 {
        let (description, message) = failure_text(step.env.frame, &error);
        report_failure(
            runner,
            step.env.level,
            global,
            i,
            description,
            &message,
            Some(&error),
        );
        if has_retries {
            handle_retry(tests, step, i, false);
        }
    } else {
        let mut text = format!(
            "Flaky test {} failed, attempt: {}/{}",
            test.id, report.attempts, test.max_attempts
        );
        if test.required_successes > 1 {
            let _ = write!(
                text,
                ", successes: {} ({} required)",
                report.successes, test.required_successes
            );
        }
        say(global, NamedColor::Yellow, text);
        if test.max_attempts - report.attempts + report.successes >= test.required_successes {
            rerun(tests, step, i);
        } else if let Some(runner) = tests.runner.as_ref() {
            // `ExhaustedAttemptsException` with the test's error as its cause.
            let cause = error.message(step.env.frame);
            let message = format!(
                "Not enough successes: {} out of {} attempts. Required successes: {}. max attempts: {}. cause: {}",
                report.successes,
                report.attempts,
                test.required_successes,
                test.max_attempts,
                cause
            );
            report_failure(
                runner,
                step.env.level,
                global,
                i,
                Component::text(cause),
                &message,
                Some(&error),
            );
        }
    }
    summary_listener(tests, step, i);
    // `FailedTestTracker.rememberFailedTest`.
    if let Some(runner) = tests.runner.as_ref()
        && runner.infos[i].tracked
    {
        let test = Arc::clone(&runner.infos[i].test);
        if !tests.failed.iter().any(|t| t.id == test.id) {
            tests.failed.push(test);
        }
    }
    batch_listener(tests, step, i, false);
}

/// `TestCommand.TestSummaryDisplayer`.
fn summary_listener(tests: &mut GameTests, step: &mut Step<'_, '_>, i: usize) {
    let global = step.env.global;
    let Some(runner) = tests.runner.as_mut() else {
        return;
    };
    if !runner.infos[i].tracked {
        return;
    }
    let world = runner.infos[i].world;
    if !runner.dimensions.contains(&world) {
        runner.dimensions.push(world);
    }
    let tracked: Vec<&Info> = runner.infos.iter().filter(|t| t.tracked).collect();
    if !tracked.iter().all(|t| t.done) {
        return;
    }
    let total = tracked.len();
    let failed_required = tracked
        .iter()
        .filter(|t| t.error.is_some() && t.test.required)
        .count();
    let failed_optional = tracked
        .iter()
        .filter(|t| t.error.is_some() && !t.test.required)
        .count();
    let source = runner.source.clone();
    let dimensions = runner.dimensions.clone();
    let int = |n: usize| Arg::Int(i32::try_from(n).unwrap_or(i32::MAX));
    source.send_success(
        global,
        Component::translatable_args("commands.test.summary", vec![int(total)])
            .color(Color::Named(NamedColor::White)),
        true,
    );
    if failed_required > 0 {
        source.send_failure(
            global,
            Component::translatable_args(
                "commands.test.summary.failed",
                vec![int(failed_required)],
            ),
        );
    } else {
        source.send_success(
            global,
            Component::translatable("commands.test.summary.all_required_passed", vec![])
                .color(Color::Named(NamedColor::Green)),
            true,
        );
    }
    if failed_optional > 0 {
        source.send_system(
            global,
            Component::translatable_args(
                "commands.test.summary.optional_failed",
                vec![int(failed_optional)],
            ),
        );
    }
    output_player_coordinates(&source, step.env, &dimensions);
    output_test_coordinates(&source, step.env, &dimensions);
}

/// The batch tracker's listener (`GameTestRunner.runBatch`).
fn batch_listener(tests: &mut GameTests, step: &mut Step<'_, '_>, i: usize, passed: bool) {
    let registry = tests.registry(step.env.global);
    let Some(runner) = tests.runner.as_mut() else {
        return;
    };
    if !runner.infos[i].in_batch {
        return;
    }
    if passed && let Some(pos) = runner.infos[i].pos {
        let shape = shape_of(&registry, step.env.level, pos);
        test_instance::remove_barriers(step.env.level, pos, shape);
    }
    if !passed && runner.halt_on_error {
        end_environment(runner, step);
        unforce_all(step.env.level);
        tests.clear(step);
        return;
    }
    let Some(current) = runner.current else {
        return;
    };
    let done = runner.batches[current]
        .tests
        .iter()
        .all(|&t| runner.infos[t].done);
    if done {
        unforce_all(step.env.level);
        run_batch(tests, step, current + 1);
    }
}
