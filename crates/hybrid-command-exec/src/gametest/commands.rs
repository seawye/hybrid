//! The `/test` subcommands and the lookup of the test blocks they act on.

use super::super::Env;
use super::super::source::CommandSource;
use super::{
    Batch, FULL_RADIUS, GameTests, Grid, Info, MAX_TESTS_PER_BATCH, NEARBY_RADIUS, Registry, Retry,
    Runner, Spawner, TestDef, coords, reset_test, shape_of, track_and_start, with_tests,
};
use crate::Parts;
use crate::WorldId;
use crate::player_list::Uuid;
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_command::Arg as ErrArg;
use hybrid_command::error::CommandError;
use hybrid_data::block::ids;
use hybrid_game::block::test_instance::{self, Data, Status, TestInstance, TestShape};
use hybrid_game::level::{BlockEntity, Level, update};
use hybrid_protocol::packets::play::clientbound::GameTestHighlightPos;
use hybrid_protocol::text::{Arg, ClickEvent, Color, Component, HoverEvent, NamedColor};
use hybrid_worldgen::template::transform::Rotation;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Every forced chunk of the level stops being forced.
pub fn unforce_all(level: &mut Level) {
    let Level { chunks, forced, .. } = level;
    for pos in forced.sorted() {
        forced.set(chunks, pos, false);
    }
}

// --- `/test` ---------------------------------------------------------------------------------

/// `TestCommand.Info`: the source player's position and the surface there.
fn player_and_surface(
    env: &Env<'_>,
    source: &CommandSource,
) -> (Option<(Vec3, f32, f32)>, BlockPos, i32) {
    let player = source
        .uuid()
        .and_then(|u| {
            super::super::select::online_players(&env.level.entities, env.global, env.world)
                .into_iter()
                .find(|t| t.uuid == u)
        })
        .and_then(|t| t.place);
    let at = player.map_or(source.pos, |(p, _, _)| p);
    let pos = BlockPos::containing(at.x, at.y, at.z);
    let surface = env.level.heightmap_y(
        hybrid_chunk::HeightmapKind::WorldSurface,
        BlockPos::new(pos.x, 384, pos.z),
    );
    (player, pos, surface)
}

/// `createTestPositionAround`.
fn test_position_around(env: &Env<'_>, source: &CommandSource) -> BlockPos {
    let (_, pos, surface) = player_and_surface(env, source);
    BlockPos::new(pos.x, surface, pos.z + 3)
}

fn dimension_name<'a>(global: &Parts<'a>, world: WorldId) -> &'a str {
    global.world.dimensions.name_or_overworld(world)
}

/// `isPlayerInCurrentTestDimension`.
fn player_in_test_dimension(source: &CommandSource, dimensions: &[WorldId]) -> bool {
    source.uuid().is_some()
        && dimensions.len() <= 1
        && dimensions.contains(&source.world)
        && dimensions.contains(&WorldId(0))
}

/// `outputPlayerCoordinates`.
pub fn output_player_coordinates(source: &CommandSource, env: &Env<'_>, dimensions: &[WorldId]) {
    if player_in_test_dimension(source, dimensions) {
        return;
    }
    let (player, pos, _) = player_and_surface(env, source);
    let Some((_, y_rot, x_rot)) = player else {
        return;
    };
    let dimension = dimension_name(env.global, source.world);
    let short = dimension.split_once(':').map_or(dimension, |(_, p)| p);
    let (yr, xr) = (y_rot.floor() as i32, x_rot.floor() as i32);
    let text = Component::text("[")
        .append(Component::translatable_args(
            "test.player.coordinates",
            vec![
                Arg::Int(pos.x),
                Arg::Int(pos.y),
                Arg::Int(pos.z),
                Arg::String(short.to_owned()),
            ],
        ))
        .append(Component::text("]"))
        .color(Color::Named(NamedColor::Gold))
        .click(ClickEvent::SuggestCommand(format!(
            "/execute in {dimension} run tp @s {} {} {} {yr} {xr}",
            pos.x, pos.y, pos.z
        )))
        .hover(HoverEvent::ShowText(Component::translatable(
            "chat.coordinates.tooltip",
            vec![],
        )));
    source.send_success(env.global, text, false);
}

/// `outputTestCoordinates`: only tests of the source's world are located here.
pub fn output_test_coordinates(source: &CommandSource, env: &Env<'_>, dimensions: &[WorldId]) {
    for &world in dimensions {
        if player_in_test_dimension(source, dimensions) {
            return;
        }
        let (_, pos, surface) = player_and_surface(env, source);
        let dimension = dimension_name(env.global, world);
        let short = dimension.split_once(':').map_or(dimension, |(_, p)| p);
        let text = Component::text("[")
            .append(Component::translatable_args(
                "test.run.coordinates",
                vec![
                    Arg::Int(pos.x),
                    Arg::Int(surface),
                    Arg::Int(pos.z),
                    Arg::String(short.to_owned()),
                ],
            ))
            .append(Component::text("]"))
            .color(Color::Named(NamedColor::Yellow))
            .click(ClickEvent::SuggestCommand(format!(
                "/execute in {dimension} run tp @s {} {surface} {} 0 0",
                pos.x, pos.z
            )))
            .hover(HoverEvent::ShowText(Component::translatable(
                "chat.coordinates.tooltip",
                vec![],
            )));
        source.send_success(env.global, text, false);
    }
}

/// `StructureUtils.findTestBlocks`: test instance blocks of the live chunks within `radius`,
/// in chunk order (`ChunkPos.rangeClosed`), then by height.
fn find_test_blocks(level: &Level, center: BlockPos, radius: i32) -> Vec<BlockPos> {
    let r = radius.div_euclid(16) + 1;
    let (cx, cz) = (center.x >> 4, center.z >> 4);
    let r2 = i64::from(radius) * i64::from(radius);
    let mut out = Vec::new();
    for z in cz - r..=cz + r {
        for x in cx - r..=cx + r {
            let mut found: Vec<BlockPos> = level
                .block_entities
                .in_chunk(hybrid_base::ChunkPos::new(x, z))
                .filter(|(_, e)| matches!(e, BlockEntity::TestInstance(_)))
                .map(|(p, _)| p)
                .filter(|p| {
                    (p.x - center.x).abs() <= radius
                        && (p.z - center.z).abs() <= radius
                        && dist_sqr(*p, center) <= r2
                })
                .collect();
            found.sort_by_key(|p| (p.y, p.z, p.x));
            out.extend(found);
        }
    }
    out
}

fn dist_sqr(a: BlockPos, b: BlockPos) -> i64 {
    let d = |a: i32, b: i32| i64::from(a - b) * i64::from(a - b);
    d(a.x, b.x) + d(a.y, b.y) + d(a.z, b.z)
}

/// `findNearestTest`.
fn find_nearest(level: &Level, center: BlockPos, radius: i32) -> Option<BlockPos> {
    let manhattan =
        |p: &BlockPos| (p.x - center.x).abs() + (p.y - center.y).abs() + (p.z - center.z).abs();
    find_test_blocks(level, center, radius)
        .into_iter()
        .min_by_key(manhattan)
}

/// `AABB.clip(from, to)`: whether the segment hits the box.
fn clips(b: &Aabb, from: Vec3, to: Vec3) -> bool {
    let d = [to.x - from.x, to.y - from.y, to.z - from.z];
    let o = [from.x, from.y, from.z];
    let lo = [b.min_x, b.min_y, b.min_z];
    let hi = [b.max_x, b.max_y, b.max_z];
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for axis in 0..3 {
        if d[axis].abs() < 1.0e-12 {
            if o[axis] < lo[axis] || o[axis] > hi[axis] {
                return false;
            }
            continue;
        }
        let a = (lo[axis] - o[axis]) / d[axis];
        let c = (hi[axis] - o[axis]) / d[axis];
        t0 = t0.max(a.min(c));
        t1 = t1.min(a.max(c));
        if t0 > t1 {
            return false;
        }
    }
    true
}

/// The eye position and look end `distance` away of the source player.
fn eye_ray(env: &Env<'_>, source: &CommandSource, distance: f64) -> Option<(Vec3, Vec3)> {
    let (player, _, _) = player_and_surface(env, source);
    let (pos, y_rot, x_rot) = player?;
    let eye = Vec3::new(pos.x, pos.y + 1.62, pos.z);
    // `getLookAngle()`.
    let look = hybrid_game::mob::view_vector(x_rot, y_rot);
    let end = Vec3::new(
        eye.x + look.x * distance,
        eye.y + look.y * distance,
        eye.z + look.z * distance,
    );
    Some((eye, end))
}

/// `lookedAtTestPos`.
fn looked_at(
    registry: &Registry,
    env: &Env<'_>,
    source: &CommandSource,
) -> Result<Vec<BlockPos>, CommandError> {
    let (start, end) = eye_ray(env, source, 250.0)
        .ok_or_else(|| CommandError::new("permissions.requires.player", vec![]))?;
    let center = BlockPos::containing(source.pos.x, source.pos.y, source.pos.z);
    let mut hits: Vec<BlockPos> = find_test_blocks(env.level, center, 250)
        .into_iter()
        .filter(|&p| {
            test_instance::get(env.level, p).is_some_and(|t| {
                let shape = shape_of(registry, env.level, p);
                clips(&t.structure_box(p, shape).aabb(), start, end)
            })
        })
        .collect();
    hits.sort_by_key(|p| dist_sqr(*p, center));
    hits.truncate(1);
    Ok(hits)
}

/// How `/test` finds its tests (`TestFinder`).
#[derive(Debug)]
pub enum Finder {
    /// `byResourceSelection` of a pattern, `amount` copies.
    Selection { pattern: String, copies: usize },
    /// `allNearby`.
    AllNearby,
    /// `nearest`.
    Nearest,
    /// `lookedAt`.
    LookedAt,
    /// `radius`.
    Radius(i32),
    /// `failedTests(onlyRequired)`.
    Failed { only_required: bool },
}

/// `ResourceSelectorArgument`: `*` any run, `?` one character.
pub fn wildcard(text: &str, pattern: &str) -> bool {
    let t: Vec<char> = text.chars().collect();
    let p: Vec<char> = pattern.chars().collect();
    let (mut ti, mut pi) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            ti += 1;
            pi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ti));
            pi += 1;
        } else if let Some((sp, st)) = star {
            pi = sp + 1;
            ti = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

impl Finder {
    /// `findTests`.
    fn tests(&self, tests: &GameTests, registry: &Registry) -> Vec<Arc<TestDef>> {
        match self {
            Finder::Selection { pattern, copies } => {
                let mut ids: Vec<&Arc<TestDef>> = registry
                    .tests
                    .iter()
                    .filter(|t| wildcard(&t.id, pattern))
                    .collect();
                ids.sort_by(|a, b| a.id.cmp(&b.id));
                let one: Vec<Arc<TestDef>> = ids.into_iter().cloned().collect();
                let mut out = Vec::new();
                for _ in 0..*copies {
                    out.extend(one.iter().cloned());
                }
                out
            }
            Finder::Failed { only_required } => tests
                .failed
                .iter()
                .filter(|t| !only_required || t.required)
                .cloned()
                .collect(),
            _ => Vec::new(),
        }
    }

    /// `findTestPos` in the source's world.
    fn positions(
        &self,
        registry: &Registry,
        env: &Env<'_>,
        source: &CommandSource,
    ) -> Result<Vec<BlockPos>, CommandError> {
        let center = BlockPos::containing(source.pos.x, source.pos.y, source.pos.z);
        Ok(match self {
            Finder::AllNearby => find_test_blocks(env.level, center, FULL_RADIUS),
            Finder::Nearest => find_nearest(env.level, center, NEARBY_RADIUS)
                .into_iter()
                .collect(),
            Finder::LookedAt => looked_at(registry, env, source)?,
            Finder::Radius(r) => find_test_blocks(env.level, center, *r),
            Finder::Selection { .. } | Finder::Failed { .. } => Vec::new(),
        })
    }
}

/// `verifyStructureExists`.
fn structure_exists(source: &CommandSource, env: &Env<'_>, structure: &str) -> bool {
    if env.level.structure_template(structure).is_some() {
        return true;
    }
    source.send_failure(
        env.global,
        Component::translatable_args(
            "commands.test.error.structure_not_found",
            vec![Arg::String(structure.to_owned())],
        ),
    );
    false
}

/// `toGameTestInfos`: the tests of test instance blocks.
fn infos_at(
    registry: &Registry,
    env: &Env<'_>,
    source: &CommandSource,
    positions: &[BlockPos],
    retry: Retry,
) -> Vec<Info> {
    let mut out = Vec::new();
    for &pos in positions {
        let Some(block) = test_instance::get(env.level, pos) else {
            source.send_failure(
                env.global,
                Component::translatable_args(
                    "commands.test.error.test_instance_not_found.position",
                    coords(pos),
                ),
            );
            continue;
        };
        let Some(test) = block.data.test.as_deref().and_then(|id| registry.get(id)) else {
            source.send_failure(
                env.global,
                Component::translatable_args(
                    "commands.test.error.non_existant_test",
                    vec![Arg::Component(Box::new(block.test_name()))],
                ),
            );
            continue;
        };
        let rotation = block.rotation(test.shape());
        let mut info = Info::new(Arc::clone(test), env.world, rotation, retry);
        info.pos = Some(pos);
        if structure_exists(source, env, &test.structure) {
            out.push(info);
        }
    }
    out
}

/// `toGameTestInfo`: new tests of the registry.
fn infos_of(
    env: &Env<'_>,
    source: &CommandSource,
    tests: Vec<Arc<TestDef>>,
    retry: Retry,
    rotation: Rotation,
) -> Vec<Info> {
    let mut out = Vec::new();
    for test in tests {
        if !structure_exists(source, env, &test.structure) {
            continue;
        }
        let Some(world) = test.world(env.global) else {
            source.send_failure(
                env.global,
                Component::text(format!(
                    "Could not resolve level for dimension: {}",
                    test.dimension
                )),
            );
            continue;
        };
        out.push(Info::new(test, world, rotation, retry));
    }
    out
}

/// `StructureUtils.getRotationForRotationSteps`.
fn rotation_steps(steps: i32) -> Result<Rotation, CommandError> {
    usize::try_from(steps)
        .ok()
        .and_then(|s| Rotation::ALL.get(s).copied())
        .ok_or_else(|| {
            CommandError::new(
                "command.failed",
                vec![ErrArg::Str(format!(
                    "rotationSteps must be a value from 0-3. Got value {steps}"
                ))],
            )
        })
}

fn grid(env: &Env<'_>, source: &CommandSource, tests_per_row: i32, clear_on_batch: bool) -> Grid {
    let mut first = BTreeMap::new();
    first.insert(env.world.0, test_position_around(env, source));
    Grid {
        tests_per_row,
        clear_on_batch,
        first,
        grids: BTreeMap::new(),
    }
}

/// `TestCommand.run`.
pub fn run(
    env: &mut Env<'_>,
    source: &CommandSource,
    finder: &Finder,
    retry: Retry,
    rotation_steps_n: i32,
    tests_per_row: i32,
) -> Result<i32, CommandError> {
    with_tests(env, |tests, step| {
        tests.clear(step);
        let registry = tests.registry(step.env.global);
        let positions = finder.positions(&registry, step.env, source)?;
        let mut infos = infos_at(&registry, step.env, source, &positions, retry);
        let selected = finder.tests(tests, &registry);
        let rotation = if selected.is_empty() {
            Rotation::None
        } else {
            rotation_steps(rotation_steps_n)?
        };
        infos.extend(infos_of(step.env, source, selected, retry, rotation));
        let global = step.env.global;
        if infos.is_empty() {
            source.send_success(
                global,
                Component::translatable("commands.test.no_tests", vec![]),
                false,
            );
            return Ok(0);
        }
        tests.failed.clear();
        source.send_success(
            global,
            Component::translatable_args(
                "commands.test.run.running",
                vec![Arg::Int(i32::try_from(infos.len()).unwrap_or(i32::MAX))],
            ),
            false,
        );
        let runner = Runner::from_infos(
            infos,
            MAX_TESTS_PER_BATCH,
            Spawner::InPlace,
            Spawner::Grid(grid(step.env, source, tests_per_row, false)),
            false,
            false,
            source.clone(),
        );
        Ok(track_and_start(tests, step, runner))
    })
}

/// `TestCommand.verify`: every test 100 times in each rotation.
pub fn verify(
    env: &mut Env<'_>,
    source: &CommandSource,
    finder: &Finder,
) -> Result<i32, CommandError> {
    with_tests(env, |tests, step| {
        tests.clear(step);
        let registry = tests.registry(step.env.global);
        let positions = finder.positions(&registry, step.env, source)?;
        let mut base = infos_at(&registry, step.env, source, &positions, Retry::NONE);
        let selected = finder.tests(tests, &registry);
        base.extend(infos_of(
            step.env,
            source,
            selected,
            Retry::NONE,
            Rotation::None,
        ));
        tests.failed.clear();
        let mut infos = Vec::new();
        let mut batches = Vec::new();
        for info in &base {
            for (index, rotation) in Rotation::ALL.into_iter().enumerate() {
                let mut list = Vec::new();
                for _ in 0..100 {
                    let mut copy = Info::new(
                        Arc::clone(&info.test),
                        info.world,
                        rotation,
                        Retry::new(1, true),
                    );
                    copy.pos = info.pos;
                    infos.push(copy);
                    list.push(infos.len() - 1);
                }
                batches.push(Batch {
                    index,
                    tests: list,
                    environment: info.test.environment.clone(),
                    world: info.world,
                });
            }
        }
        let mut runner = Runner::from_infos(
            infos,
            100,
            Spawner::SameAsNew,
            Spawner::Grid(grid(step.env, source, 10, true)),
            true,
            true,
            source.clone(),
        );
        runner.batches = batches;
        Ok(track_and_start(tests, step, runner))
    })
}

/// `TestCommand.locate`.
pub fn locate(
    env: &mut Env<'_>,
    source: &CommandSource,
    finder: &Finder,
) -> Result<i32, CommandError> {
    let global = env.global;
    source.send_system(
        global,
        Component::translatable("commands.test.locate.started", vec![]),
    );
    let registry = with_tests(env, |tests, step| tests.registry(step.env.global));
    let selected: Vec<String> = with_tests(env, |tests, _| {
        finder
            .tests(tests, &registry)
            .into_iter()
            .map(|t| t.id.clone())
            .collect()
    });
    let mut found = finder.positions(&registry, env, source)?;
    if !selected.is_empty() {
        let center = BlockPos::containing(source.pos.x, source.pos.y, source.pos.z);
        for p in find_test_blocks(env.level, center, FULL_RADIUS) {
            if test_instance::get(env.level, p)
                .and_then(|t| t.data.test.as_deref())
                .is_some_and(|id| selected.iter().any(|s| s == id))
                && !found.contains(&p)
            {
                found.push(p);
            }
        }
    }
    let source_pos = BlockPos::containing(source.pos.x, source.pos.y, source.pos.z);
    let dimension = dimension_name(env.global, env.world);
    let mut count = 0;
    for p in found {
        let Some(block) = test_instance::get(env.level, p) else {
            continue;
        };
        let shape = shape_of(&registry, env.level, p);
        let facing = block.rotation(shape).rotate(hybrid_base::Direction::North);
        let tp = p.relative_by(facing, 3);
        let yaw = facing_yaw(facing.opposite()) as i32;
        let command = format!(
            "/execute in {dimension} run tp @s {} {} {} {yaw} 0",
            tp.x, tp.y, tp.z
        );
        let dx = i64::from(source_pos.x - p.x);
        let dz = i64::from(source_pos.z - p.z);
        let distance = ((dx * dx + dz * dz) as f32).sqrt().floor() as i32;
        let path = dimension.split_once(':').map_or(dimension, |(_, p)| p);
        let coordinates = Component::text("[")
            .append(
                Component::translatable_args("chat.coordinates", coords(p))
                    .append(Component::text(format!(" ->[{path}]"))),
            )
            .append(Component::text("]"))
            .color(Color::Named(NamedColor::Green))
            .click(ClickEvent::SuggestCommand(command))
            .hover(HoverEvent::ShowText(Component::translatable(
                "chat.coordinates.tooltip",
                vec![],
            )));
        source.send_success(
            global,
            Component::translatable_args(
                "commands.test.locate.found",
                vec![
                    Arg::Component(Box::new(coordinates)),
                    Arg::String(distance.to_string()),
                ],
            ),
            false,
        );
        count += 1;
    }
    if count == 0 {
        return Err(CommandError::new(
            "commands.test.error.no_test_instances",
            vec![],
        ));
    }
    output_player_coordinates(source, env, &[env.world]);
    source.send_success(
        global,
        Component::translatable_args("commands.test.locate.done", vec![Arg::Int(count)]),
        true,
    );
    Ok(count)
}

/// `Direction.toYRot`.
fn facing_yaw(d: hybrid_base::Direction) -> f32 {
    match d {
        hybrid_base::Direction::South => 0.0,
        hybrid_base::Direction::West => 90.0,
        hybrid_base::Direction::North => 180.0,
        hybrid_base::Direction::East => 270.0,
        _ => 0.0,
    }
}

trait RelativeBy {
    fn relative_by(self, d: hybrid_base::Direction, n: i32) -> BlockPos;
}

impl RelativeBy for BlockPos {
    fn relative_by(self, d: hybrid_base::Direction, n: i32) -> BlockPos {
        let mut p = self;
        for _ in 0..n {
            p = p.relative(d);
        }
        p
    }
}

/// `TestCommand.reset`.
pub fn reset(
    env: &mut Env<'_>,
    source: &CommandSource,
    finder: &Finder,
) -> Result<i32, CommandError> {
    with_tests(env, |tests, step| {
        tests.clear(step);
        let registry = tests.registry(step.env.global);
        let positions = finder.positions(&registry, step.env, source)?;
        let infos = infos_at(&registry, step.env, source, &positions, Retry::NONE);
        let global = step.env.global;
        let mut feedback = |m: Component| source.send_system(global, m);
        for info in &infos {
            if let Some(pos) = info.pos {
                reset_test(&registry, step.env.level, pos, &mut feedback);
            }
        }
        if infos.is_empty() {
            return Err(CommandError::new(
                "commands.test.clear.error.no_tests",
                vec![],
            ));
        }
        let n = i32::try_from(infos.len()).unwrap_or(i32::MAX);
        source.send_success(
            global,
            Component::translatable_args("commands.test.reset.success", vec![Arg::Int(n)]),
            true,
        );
        Ok(n)
    })
}

/// `TestCommand.clear`.
pub fn clear(
    env: &mut Env<'_>,
    source: &CommandSource,
    finder: &Finder,
) -> Result<i32, CommandError> {
    with_tests(env, |tests, step| {
        tests.clear(step);
        let registry = tests.registry(step.env.global);
        let positions = finder.positions(&registry, step.env, source)?;
        let level = &mut *step.env.level;
        let mut n = 0;
        for pos in positions {
            let shape = shape_of(&registry, level, pos);
            let Some(block) = test_instance::get(level, pos) else {
                continue;
            };
            let area = block.test_box(pos, shape);
            test_instance::clear_space(level, area);
            test_instance::remove_barriers(level, pos, shape);
            level.destroy_block(pos, false, None);
            n += 1;
        }
        if n == 0 {
            return Err(CommandError::new(
                "commands.test.clear.error.no_tests",
                vec![],
            ));
        }
        source.send_success(
            step.env.global,
            Component::translatable_args("commands.test.clear.success", vec![Arg::Int(n)]),
            true,
        );
        Ok(n)
    })
}

/// `TestCommand.stopTests`.
pub fn stop(env: &mut Env<'_>) -> i32 {
    with_tests(env, super::GameTests::clear);
    1
}

/// `TestCommand.createNewStructure`.
pub fn create(
    env: &mut Env<'_>,
    source: &CommandSource,
    id: &str,
    size: [i32; 3],
) -> Result<i32, CommandError> {
    if size.iter().any(|s| *s > 48) {
        return Err(CommandError::new(
            "commands.test.error.too_large",
            vec![ErrArg::Int(48)],
        ));
    }
    // Vanilla takes any smaller number and clears the box it spans the other way.
    if let Some(&low) = size.iter().find(|s| **s < 1) {
        return Err(CommandError::new(
            "argument.integer.low",
            vec![ErrArg::Int(1), ErrArg::Int(low)],
        ));
    }
    let pos = test_position_around(env, source);
    let level = &mut *env.level;
    // `StructureUtils.createNewEmptyTest`.
    let mut probe = TestInstance::default();
    probe.data.size = size;
    let area = probe.structure_box(pos, TestShape::default());
    test_instance::clear_space(level, area);
    level.set_block(pos, ids::TEST_INSTANCE_BLOCK.default_state(), update::ALL);
    test_instance::set(
        level,
        pos,
        Data {
            test: Some(id.to_owned()),
            size,
            rotation: Rotation::None,
            ignore_entities: false,
            status: Status::Cleared,
            error_message: None,
        },
    );
    let low = probe.structure_pos(pos, TestShape::default());
    for x in 0..size[0] {
        for z in 0..size[2] {
            level.set_block(
                BlockPos::new(low.x + x, low.y, low.z + z),
                ids::BEDROCK.default_state(),
                update::ALL,
            );
        }
    }
    source.send_success(
        env.global,
        Component::translatable_args(
            "commands.test.create.success",
            vec![Arg::String(id.to_owned())],
        ),
        true,
    );
    Ok(1)
}

/// `TestCommand.showPos`.
pub fn pos(env: &mut Env<'_>, source: &CommandSource, var: &str) -> Result<i32, CommandError> {
    let (start, end) = eye_ray(env, source, 10.0)
        .ok_or_else(|| CommandError::new("permissions.requires.player", vec![]))?;
    let target = hybrid_game::mob::clip(&*env.level, start, end)
        .map_or_else(|| BlockPos::containing(end.x, end.y, end.z), |(p, _)| p);
    let registry = with_tests(env, |tests, step| tests.registry(step.env.global));
    let containing = |radius: i32| {
        find_test_blocks(env.level, target, radius)
            .into_iter()
            .find(|&p| {
                test_instance::get(env.level, p).is_some_and(|t| {
                    t.structure_box(p, shape_of(&registry, env.level, p))
                        .contains(target)
                })
            })
    };
    let Some(test_pos) = containing(NEARBY_RADIUS).or_else(|| containing(FULL_RADIUS)) else {
        return Err(CommandError::new(
            "commands.test.error.no_test_containing_pos",
            vec![
                ErrArg::Int(target.x),
                ErrArg::Int(target.y),
                ErrArg::Int(target.z),
            ],
        ));
    };
    let Some(block) = test_instance::get(env.level, test_pos) else {
        return Err(CommandError::new(
            "commands.test.error.test_instance_not_found",
            vec![],
        ));
    };
    let origin = block.structure_pos(test_pos, shape_of(&registry, env.level, test_pos));
    let rel = BlockPos::new(
        target.x - origin.x,
        target.y - origin.y,
        target.z - origin.z,
    );
    let description = format!("{}, {}, {}", rel.x, rel.y, rel.z);
    let name = block.test_name().plain();
    let coordinates = Component::translatable_args(
        "commands.test.coordinates",
        vec![Arg::Int(rel.x), Arg::Int(rel.y), Arg::Int(rel.z)],
    )
    .bold(true)
    .color(Color::Named(NamedColor::Green))
    .hover(HoverEvent::ShowText(Component::translatable(
        "commands.test.coordinates.copy",
        vec![],
    )))
    .click(ClickEvent::CopyToClipboard(format!(
        "final BlockPos {var} = new BlockPos({description});"
    )));
    source.send_success(
        env.global,
        Component::translatable_args(
            "commands.test.relative_position",
            vec![Arg::String(name), Arg::Component(Box::new(coordinates))],
        ),
        false,
    );
    if let Some(uuid) = source.uuid()
        && let Some((sink, _)) = env.global.roster.players.connection(Uuid(uuid))
    {
        sink.send(&GameTestHighlightPos {
            absolute: target,
            relative: rel,
        });
    }
    Ok(1)
}
