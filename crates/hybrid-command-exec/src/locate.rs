//! `locate` (`LocateCommand`) and `place` (`PlaceCommand`) on the world's terrain generator.
//!
//! `locate structure` searches like `ChunkGenerator.findNearestMapStructure` and `locate biome`
//! like `BiomeSource.findClosestBiome3d`. Points of interest are not tracked, so `locate poi`
//! finds nothing. `place` generates on a copy of the live chunks and replays the result on the
//! world (`hybrid_game::level::place`).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_data::names;
use hybrid_platform::time::Instant;

use crate::syntax::{LocateOp, PlaceOp};
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_command::error::CommandError;
use hybrid_command::{Arg as ErrArg, Args, GameValue, ResourceOrTag};
use hybrid_data::registry::HolderSetRef;
use hybrid_game::hooks::HookWorld;
use hybrid_game::level::{
    MAX_STRUCTURE_SEARCH_RADIUS, Search, claim_structure_at, search_with_event,
};
use hybrid_protocol::text::{Arg, ClickEvent, Color, Component, HoverEvent, NamedColor};
use hybrid_worldgen::biome::BiomeResolver;
use hybrid_worldgen::generator::TerrainGenerator;
use hybrid_worldgen::structure::rings::StillSearching;
use hybrid_worldgen::structure::{LevelHeight, StructureId};

use super::Env;
use super::blocks_cmd::{missing, not_loaded, this_world};
use super::execute::loaded_block_pos;
use super::source::CommandSource;

/// `MAX_BIOME_SEARCH_RADIUS`, `BIOME_SAMPLE_RESOLUTION_HORIZONTAL` and `_VERTICAL`.
const BIOME_SEARCH: (i32, i32, i32) = (6400, 32, 64);

/// The answer of `/locate structure` while the strongholds of a plugin's world are not found.
const STILL_SEARCHING: &str =
    "The strongholds of this world are still being searched for, try again later";

fn source_block(source: &CommandSource) -> BlockPos {
    let p = source.pos;
    BlockPos::new(
        hybrid_base::math::floor(p.x),
        hybrid_base::math::floor(p.y),
        hybrid_base::math::floor(p.z),
    )
}

/// `asPrintable` of a resource or tag argument.
fn printable(arg: &ResourceOrTag) -> String {
    match arg {
        ResourceOrTag::Resource(id) => id.clone(),
        ResourceOrTag::Tag(tag) => format!("#{tag}"),
    }
}

fn resource_or_tag<'a>(args: &'a Args, name: &str) -> Result<&'a ResourceOrTag, CommandError> {
    match args.game(name) {
        Some(GameValue::ResourceOrTag(r)) => Ok(r),
        _ => Err(missing(name)),
    }
}

fn level_height(env: &Env<'_>) -> LevelHeight {
    LevelHeight {
        min_y: env.level.min_y(),
        height: env
            .level
            .max_y()
            .saturating_sub(env.level.min_y())
            .saturating_add(1),
    }
}

/// `locate ...` around the source in the world it runs on.
pub fn locate(
    op: LocateOp,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    this_world(source, env)?;
    let origin = source_block(source);
    let started = hybrid_platform::time::now();
    match op {
        LocateOp::Structure => {
            let arg = resource_or_tag(args, "structure")?;
            let ids = match arg {
                // `getHolders`: an id the registry does not have is invalid.
                ResourceOrTag::Resource(id)
                    if !hybrid_command::Source::resource_exists(
                        source,
                        names::registry::WORLDGEN_STRUCTURE,
                        id,
                    ) =>
                {
                    return Err(CommandError::new(
                        "commands.locate.structure.invalid",
                        vec![ErrArg::Str(printable(arg))],
                    ));
                }
                ResourceOrTag::Resource(id) => vec![id.clone()],
                ResourceOrTag::Tag(tag) => {
                    let tags = env.global.systems.game.tags();
                    tags.get(names::registry::WORLDGEN_STRUCTURE)
                        .and_then(|t| t.get(tag))
                        .cloned()
                        .ok_or_else(|| {
                            CommandError::new(
                                "commands.locate.structure.invalid",
                                vec![ErrArg::Str(printable(arg))],
                            )
                        })?
                }
            };
            let level = &*env.level;
            let found = match level.generation.as_ref().filter(|g| g.structures) {
                Some(g) => {
                    let terrain = g.terrain();
                    let search = Search {
                        wanted: ids
                            .iter()
                            .filter_map(|id| terrain.structures().structure_id(id))
                            .collect(),
                        origin,
                        radius: MAX_STRUCTURE_SEARCH_RADIUS,
                        find_unexplored: false,
                    };
                    search_with_event(
                        level.hooks_for(hybrid_game::hooks::EventKind::StructuresLocate),
                        HookWorld::of(level),
                        g,
                        search,
                        level_height(env),
                        level.structure_refs(),
                    )
                    .map_err(|StillSearching| {
                        // No translation key: clients show the text itself.
                        CommandError::new(STILL_SEARCHING, vec![])
                    })?
                }
                None => None,
            };
            let Some((pos, name)) = found else {
                return Err(CommandError::new(
                    "commands.locate.structure.not_found",
                    vec![ErrArg::Str(printable(arg))],
                ));
            };
            Ok(show_result(
                source,
                env,
                arg,
                origin,
                (pos, &name),
                "commands.locate.structure.success",
                false,
                started,
            ))
        }
        LocateOp::Biome => {
            let arg = resource_or_tag(args, "biome")?;
            let found = env.level.generation.as_ref().and_then(|g| {
                let terrain = &g.terrain();
                let accepted = |id: u16| {
                    let name = &terrain.biomes().get(id).name;
                    match arg {
                        ResourceOrTag::Resource(r) => r == name,
                        ResourceOrTag::Tag(tag) => env.global.systems.game.in_tag(
                            names::registry::WORLDGEN_BIOME,
                            tag,
                            name,
                        ),
                    }
                };
                let (min_y, max_y) = (env.level.min_y(), env.level.max_y());
                closest_biome(terrain, origin, (min_y, max_y), BIOME_SEARCH, &accepted)
                    .map(|(pos, id)| (pos, terrain.biomes().get(id).name.clone()))
            });
            let Some((pos, name)) = found else {
                return Err(CommandError::new(
                    "commands.locate.biome.not_found",
                    vec![ErrArg::Str(printable(arg))],
                ));
            };
            Ok(show_result(
                source,
                env,
                arg,
                origin,
                (pos, &name),
                "commands.locate.biome.success",
                true,
                started,
            ))
        }
        // `PoiManager.findClosestWithType`: no point of interest is tracked yet.
        LocateOp::Poi => {
            let arg = resource_or_tag(args, "poi")?;
            Err(CommandError::new(
                "commands.locate.poi.not_found",
                vec![ErrArg::Str(printable(arg))],
            ))
        }
    }
}

/// `LocateCommand.showLocateResult`.
#[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
fn show_result(
    source: &CommandSource,
    env: &Env<'_>,
    arg: &ResourceOrTag,
    origin: BlockPos,
    (found, name): (BlockPos, &str),
    key: &str,
    include_y: bool,
    started: Instant,
) -> i32 {
    let found_name = match arg {
        ResourceOrTag::Resource(_) => printable(arg),
        ResourceOrTag::Tag(_) => format!("{} ({name})", printable(arg)),
    };
    let dx = found.x.wrapping_sub(origin.x);
    let dy = found.y.wrapping_sub(origin.y);
    let dz = found.z.wrapping_sub(origin.z);
    let distance = if include_y {
        let sqr = f64::from(dx) * f64::from(dx)
            + f64::from(dy) * f64::from(dy)
            + f64::from(dz) * f64::from(dz);
        hybrid_base::math::floor_f((sqr as f32).sqrt())
    } else {
        // `dist`: int arithmetic like Java.
        let sqr = dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz));
        hybrid_base::math::floor_f((sqr as f32).sqrt())
    };
    let y = if include_y {
        found.y.to_string()
    } else {
        "~".to_owned()
    };
    let coordinates = Component::translatable(
        "chat.square_brackets",
        vec![Component::translatable_args(
            "chat.coordinates",
            vec![Arg::Int(found.x), Arg::String(y.clone()), Arg::Int(found.z)],
        )],
    )
    .color(Color::Named(NamedColor::Green))
    .click(ClickEvent::SuggestCommand(format!(
        "/tp @s {} {y} {}",
        found.x, found.z
    )))
    .hover(HoverEvent::ShowText(Component::translatable(
        "chat.coordinates.tooltip",
        vec![],
    )));
    source.send_success(
        env.global,
        Component::translatable_args(
            key,
            vec![
                Arg::String(found_name.clone()),
                Arg::from(coordinates),
                Arg::Int(distance),
            ],
        ),
        false,
    );
    log::info!(
        "Locating element {found_name} took {} ms",
        started.elapsed().as_millis()
    );
    distance
}

/// `Mth.outFromOrigin(origin, lower, upper, step)`.
fn out_from_origin(origin: i32, lower: i32, upper: i32, step: i32) -> Vec<i32> {
    let mut out = Vec::new();
    if lower > upper || step < 1 {
        return out;
    }
    let center = origin.clamp(lower, upper);
    let mut cursor = center;
    loop {
        let distance = center.abs_diff(cursor);
        let distance = i32::try_from(distance).unwrap_or(i32::MAX);
        if !(center.saturating_sub(distance) >= lower || center.saturating_add(distance) <= upper) {
            break;
        }
        out.push(cursor);
        let previous_negative = cursor <= center;
        let can_move_positive = center.saturating_add(distance).saturating_add(step) <= upper;
        cursor = 'next: {
            if !previous_negative || !can_move_positive {
                let attempt = center
                    .saturating_sub(distance)
                    .saturating_sub(if previous_negative { step } else { 0 });
                if attempt >= lower {
                    break 'next attempt;
                }
            }
            center.saturating_add(distance).saturating_add(step)
        };
    }
    out
}

/// `BlockPos.spiralAround(ZERO, radius, EAST, SOUTH)`: calls `f` with each `(x, z)` until it
/// returns a value.
fn spiral<T>(radius: i32, mut f: impl FnMut(i32, i32) -> Option<T>) -> Option<T> {
    const DIRECTIONS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let (mut x, mut z) = (0i32, 1i32);
    let legs = radius.saturating_mul(4);
    let (mut leg, mut leg_size, mut leg_index) = (-1i32, 0i32, 0i32);
    loop {
        let index = usize::try_from(leg.saturating_add(4) % 4).unwrap_or(0);
        let (dx, dz) = DIRECTIONS.get(index).copied().unwrap_or((0, 0));
        x = x.saturating_add(dx);
        z = z.saturating_add(dz);
        if leg_index >= leg_size {
            if leg >= legs {
                return None;
            }
            leg = leg.saturating_add(1);
            leg_index = 0;
            leg_size = leg / 2 + 1;
        }
        leg_index = leg_index.saturating_add(1);
        if let Some(found) = f(x, z) {
            return Some(found);
        }
    }
}

/// `BiomeSource.findClosestBiome3d(origin, radius, horizontal, vertical, allowed, ...)` in a
/// world from `min_y` to `max_y`.
fn closest_biome(
    terrain: &TerrainGenerator,
    origin: BlockPos,
    (min_y, max_y): (i32, i32),
    (radius, horizontal, vertical): (i32, i32, i32),
    allowed: &dyn Fn(u16) -> bool,
) -> Option<(BlockPos, u16)> {
    let source = terrain.biome_source();
    let custom = terrain.custom_biomes().is_some();
    let candidates: Vec<u16> = source
        .possible_biomes()
        .into_iter()
        .filter(|&b| allowed(b))
        .collect();
    if candidates.is_empty() && !custom {
        return None;
    }
    let mut resolver = source.create_caching_resolver(terrain.program(), terrain.climate());
    let ys = out_from_origin(
        origin.y,
        min_y.saturating_add(1),
        max_y.saturating_add(1),
        vertical,
    );
    spiral(radius.div_euclid(horizontal), |sx, sz| {
        let x = origin.x.saturating_add(sx.saturating_mul(horizontal));
        let z = origin.z.saturating_add(sz.saturating_mul(horizontal));
        ys.iter().find_map(|&y| {
            // A plugin's biome source has its own possible biomes.
            let (biome, found) = if let Some(biome) = terrain.custom_biome(x >> 2, y >> 2, z >> 2) {
                (biome, allowed(biome))
            } else {
                let biome = resolver.noise_biome(x >> 2, y >> 2, z >> 2);
                (biome, candidates.contains(&biome))
            };
            found.then(|| (BlockPos::new(x, y, z), biome))
        })
    })
}

/// The packs and the terrain generator `place` generates with.
fn generation(
    env: &Env<'_>,
) -> Option<(
    std::sync::Arc<hybrid_datapack::LoadedPacks>,
    std::sync::Arc<TerrainGenerator>,
)> {
    let packs = env.global.systems.packs.loaded()?;
    let generator = env.level.generation.as_ref()?;
    Some((std::sync::Arc::clone(packs), generator.terrain()))
}

/// The random of a placement: the level's own (`level.getRandom()`), given back with
/// [`return_random`].
fn placement_random(env: &mut Env<'_>) -> hybrid_base::random::DecorationRandom {
    hybrid_base::random::DecorationRandom::legacy(env.level.random().clone())
}

/// The level's random goes on where the placement left it.
fn return_random(env: &mut Env<'_>, random: hybrid_base::random::DecorationRandom) {
    if let Some(random) = random.into_legacy() {
        *env.level.random() = random;
    }
}

/// `PlaceCommand`: generates on a copy of the live chunks around the placement and replays it
/// on the world.
pub fn place(
    op: PlaceOp,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    // Its block changes are one batch for the navigating mobs.
    hybrid_game::level::Level::block_batch_in(
        env,
        |env| &mut *env.level,
        |env| place_in(op, args, source, env),
    )
}

fn place_in(
    op: PlaceOp,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    use hybrid_game::level::PlaceArea;
    use hybrid_worldgen::place as wgp;
    this_world(source, env)?;
    let pos_arg = match op {
        PlaceOp::Jigsaw => "position",
        _ => "pos",
    };
    let pos = if args.has(pos_arg) {
        loaded_block_pos(args, pos_arg, source, env)?
    } else {
        source_block(source)
    };
    // `checkLoaded` over the chunks the placement starts in.
    let check = |env: &Env<'_>, min: ChunkPos, max: ChunkPos| {
        let loaded = (min.x..=max.x).all(|x| {
            (min.z..=max.z).all(|z| env.level.chunks.chunk(ChunkPos::new(x, z)).is_some())
        });
        if loaded { Ok(()) } else { Err(not_loaded()) }
    };
    let chunk = pos.chunk();
    let coords = || vec![Arg::Int(pos.x), Arg::Int(pos.y), Arg::Int(pos.z)];
    let height = LevelHeight {
        min_y: env.level.min_y(),
        height: env.level.max_y() - env.level.min_y() + 1,
    };
    match op {
        PlaceOp::Feature => {
            let (id, inline) = super::loot_cmd::resource_or_inline(args, "feature")?;
            let around = (
                ChunkPos::new(chunk.x.saturating_sub(1), chunk.z.saturating_sub(1)),
                ChunkPos::new(chunk.x.saturating_add(1), chunk.z.saturating_add(1)),
            );
            check(env, around.0, around.1)?;
            let failed = || CommandError::new("commands.place.feature.failed", vec![]);
            let (packs, generator) = generation(env).ok_or_else(failed)?;
            let definition = match (&id, inline) {
                (Some(id), _) => serde_json::Value::String(id.clone()),
                (None, Some(json)) => json,
                (None, None) => return Err(missing("feature")),
            };
            let feature =
                wgp::CommandFeature::load(&generator, &packs, &definition).map_err(|e| {
                    CommandError::new(
                        "argument.resource_or_id.failed_to_parse",
                        vec![ErrArg::Str(e.to_string())],
                    )
                })?;
            let mut random = placement_random(env);
            let mut area = PlaceArea::copy(env.level, &generator, around.0, around.1);
            let placed = area.run(&generator, |region| feature.place(region, &mut random, pos));
            return_random(env, random);
            area.apply(env.level);
            if !placed {
                return Err(failed());
            }
            let message = match id {
                Some(id) => {
                    let mut a = vec![Arg::String(id)];
                    a.extend(coords());
                    Component::translatable_args("commands.place.feature.success", a)
                }
                None => {
                    Component::translatable_args("commands.place.feature.success.inline", coords())
                }
            };
            source.send_success(env.global, message, true);
            Ok(1)
        }
        PlaceOp::Jigsaw => {
            let pool = args.identifier("pool").ok_or_else(|| missing("pool"))?;
            let target = args.identifier("target").ok_or_else(|| missing("target"))?;
            let max_depth = args.int("max_depth").copied().unwrap_or(1);
            let failed = || CommandError::new("commands.place.jigsaw.failed", vec![]);
            let (packs, generator) = generation(env).ok_or_else(failed)?;
            if !wgp::has_entry(&packs, names::registry::WORLDGEN_TEMPLATE_POOL, pool) {
                return Err(CommandError::new(
                    "commands.place.jigsaw.invalid",
                    vec![ErrArg::Str(pool.clone())],
                ));
            }
            check(env, chunk, chunk)?;
            let pieces =
                wgp::jigsaw_pieces(&generator, &packs, pool, target, max_depth, pos, height)
                    .map_err(|e| {
                        log::warn!("place jigsaw {pool}: {e}");
                        failed()
                    })?;
            let Some(mut pieces) = pieces else {
                return Err(failed());
            };
            let (min, max) = pieces_chunks(&pieces).unwrap_or((chunk, chunk));
            let mut random = placement_random(env);
            let mut area = PlaceArea::copy(env.level, &generator, min, max);
            area.run(&generator, |region| {
                wgp::place_jigsaw(&generator, &mut pieces, region, &mut random, pos, false);
            });
            return_random(env, random);
            area.apply(env.level);
            source.send_success(
                env.global,
                Component::translatable_args("commands.place.jigsaw.success", coords()),
                true,
            );
            Ok(1)
        }
        PlaceOp::Structure => {
            let id = args
                .identifier("structure")
                .ok_or_else(|| missing("structure"))?;
            let invalid = || {
                CommandError::new(
                    "commands.place.structure.invalid",
                    vec![ErrArg::Str(id.clone())],
                )
            };
            let (_, generator) = generation(env).ok_or_else(invalid)?;
            let structure = generator
                .structures()
                .structure_id(id)
                .ok_or_else(invalid)?;
            let start = wgp::structure_start(&generator, structure, chunk, height)
                .ok_or_else(|| CommandError::new("commands.place.structure.failed", vec![]))?;
            let bb = start.bounding_box();
            let min = ChunkPos::new(bb.min_x() >> 4, bb.min_z() >> 4);
            let max = ChunkPos::new(bb.max_x() >> 4, bb.max_z() >> 4);
            check(env, min, max)?;
            let mut random = placement_random(env);
            let mut area = PlaceArea::copy(env.level, &generator, min, max);
            area.run(&generator, |region| {
                wgp::place_structure(&generator, &start, region, &mut random, (min, max));
            });
            return_random(env, random);
            area.apply(env.level);
            let mut a = vec![Arg::String(id.clone())];
            a.extend(coords());
            source.send_success(
                env.global,
                Component::translatable_args("commands.place.structure.success", a),
                true,
            );
            Ok(1)
        }
        PlaceOp::Template => place_template(args, source, env, pos, false),
        PlaceOp::TemplateStrict => place_template(args, source, env, pos, true),
    }
}

/// Paper's `World.locateNearestBiome`: the nearest of `biomes` (ids or `#tag`s) within
/// `radius` blocks of `origin`, sampled every `horizontal` and `vertical` blocks, as
/// `/locate biome` finds it (the radius at most Vanilla's 6400), with the biome's id. `None`
/// without one or in a world without a generator (`generation` `None`). It reads only the
/// world's generator and build heights (lowest and highest y), so any thread can search
/// without the world.
pub fn plugin_locate_biome_in(
    generation: Option<&hybrid_game::level::Generation>,
    heights: (i32, i32),
    tags: &crate::systems::RegistryTags,
    biomes: &[&str],
    origin: BlockPos,
    (radius, horizontal, vertical): (i32, i32, i32),
) -> Option<(BlockPos, String)> {
    let terrain = generation?.terrain();
    let biome_tags = tags.get(names::registry::WORLDGEN_BIOME);
    let accepted = |id: u16| {
        let name = &terrain.biomes().get(id).name;
        biomes.iter().any(|b| match HolderSetRef::parse(b) {
            HolderSetRef::Tag(tag) => biome_tags
                .and_then(|t| t.get(&*tag))
                .is_some_and(|members| members.iter().any(|m| m == name)),
            HolderSetRef::Id(id) => *name == *id,
        })
    };
    let search = (
        radius.clamp(0, BIOME_SEARCH.0),
        horizontal.max(1),
        vertical.max(1),
    );
    closest_biome(&terrain, origin, heights, search, &accepted)
        .map(|(pos, id)| (pos, terrain.biomes().get(id).name.clone()))
}

/// The structure search and biome tags of exploration maps
/// ([`hybrid_game::map::Explorer`]), with the registry tags of the loaded data packs.
/// Starts are found from the terrain generator; the references maps add are kept in the
/// world's [`StructureReferences`](hybrid_game::level::StructureReferences).
#[derive(Debug)]
pub struct MapExplorer {
    pub tags: std::sync::Arc<crate::systems::RegistryTags>,
}

/// Bukkit's `World.locateNearestStructure`: the nearest structure of `structure` (ids and
/// `#tag`s separated by spaces) within `radius` chunks of `origin` as `/locate` finds it, with
/// its id (`None` too while the strongholds of a plugin's world are still being searched), after
/// its plugin event; with `skip_known` (`findUnexplored`) as an explorer map
/// searches: structures referenced before are skipped and the one found is referenced. `None`
/// without one.
pub fn plugin_locate(
    level: &hybrid_game::level::Level,
    tags: &crate::systems::RegistryTags,
    structure: &str,
    origin: BlockPos,
    radius: i32,
    skip_known: bool,
) -> Option<(BlockPos, String)> {
    let g = level.generation.as_ref().filter(|g| g.structures)?;
    let terrain = g.terrain();
    let registry = terrain.structures();
    let mut wanted: Vec<StructureId> = Vec::new();
    for entry in structure.split_ascii_whitespace() {
        match HolderSetRef::parse(entry) {
            HolderSetRef::Tag(tag) => wanted.extend(
                tags.get(names::registry::WORLDGEN_STRUCTURE)
                    .and_then(|t| t.get(&*tag))
                    .into_iter()
                    .flatten()
                    .filter_map(|n| registry.structure_id(n)),
            ),
            HolderSetRef::Id(id) => wanted.extend(registry.structure_id(&id)),
        }
    }
    if wanted.is_empty() {
        return None;
    }
    let height = LevelHeight {
        min_y: level.min_y(),
        height: level
            .max_y()
            .saturating_sub(level.min_y())
            .saturating_add(1),
    };
    let refs = level.structure_refs();
    if skip_known {
        claim_structure_at(&terrain, &wanted, origin, height, refs);
    }
    let search = Search {
        wanted,
        origin,
        radius,
        find_unexplored: skip_known,
    };
    search_with_event(
        level.hooks_for(hybrid_game::hooks::EventKind::StructuresLocate),
        HookWorld::of(level),
        g,
        search,
        height,
        refs,
    )
    .ok()
    .flatten()
}

impl hybrid_game::map::Explorer for MapExplorer {
    fn structures(&self, terrain: &TerrainGenerator, destination: &[String]) -> Vec<StructureId> {
        // The holder set: structure ids and `#tag`s.
        let tags = self.tags.get(names::registry::WORLDGEN_STRUCTURE);
        let mut wanted: Vec<StructureId> = Vec::new();
        for entry in destination {
            match HolderSetRef::parse(entry) {
                HolderSetRef::Tag(tag) => wanted.extend(
                    tags.and_then(|t| t.get(&*tag))
                        .into_iter()
                        .flatten()
                        .filter_map(|n| terrain.structures().structure_id(n)),
                ),
                HolderSetRef::Id(id) => wanted.extend(terrain.structures().structure_id(&id)),
            }
        }
        wanted
    }

    fn water_on_map_outlines<'a>(
        &'a self,
        terrain: &'a TerrainGenerator,
    ) -> Box<dyn FnMut(BlockPos) -> bool + 'a> {
        let watery = self
            .tags
            .get(names::registry::WORLDGEN_BIOME)
            .and_then(|t| t.get(hybrid_data::tags::biome::WATER_ON_MAP_OUTLINES.name()));
        let mut resolver = terrain
            .biome_source()
            .create_caching_resolver(terrain.program(), terrain.climate());
        Box::new(move |pos: BlockPos| {
            let biome = terrain
                .custom_biome(pos.x >> 2, pos.y >> 2, pos.z >> 2)
                .unwrap_or_else(|| resolver.noise_biome(pos.x >> 2, pos.y >> 2, pos.z >> 2));
            let name = &terrain.biomes().get(biome).name;
            watery.is_some_and(|w| w.iter().any(|n| n == name))
        })
    }
}

/// The chunks (min and max corner) the pieces' boxes cover.
fn pieces_chunks(
    pieces: &[Box<dyn hybrid_worldgen::structure::piece::StructurePiece>],
) -> Option<(ChunkPos, ChunkPos)> {
    let mut boxes = pieces.iter().map(|p| *p.bounding_box());
    let first = boxes.next()?;
    let (mut min, mut max) = (
        (first.min_x(), first.min_z()),
        (first.max_x(), first.max_z()),
    );
    for b in boxes {
        min = (min.0.min(b.min_x()), min.1.min(b.min_z()));
        max = (max.0.max(b.max_x()), max.1.max(b.max_z()));
    }
    Some((
        ChunkPos::new(min.0 >> 4, min.1 >> 4),
        ChunkPos::new(max.0 >> 4, max.1 >> 4),
    ))
}

/// `PlaceCommand.placeTemplate`.
fn place_template(
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
    pos: BlockPos,
    strict: bool,
) -> Result<i32, CommandError> {
    use hybrid_game::level::PlaceArea;
    use hybrid_worldgen::template::{Mirror, Rotation, StructurePlaceSettings, StructureProcessor};
    let id = args
        .identifier("template")
        .ok_or_else(|| missing("template"))?;
    let invalid = || {
        CommandError::new(
            "commands.place.template.invalid",
            vec![ErrArg::Str(id.clone())],
        )
    };
    // Without a generator (a world of fixed chunks) the template goes into the loaded chunks.
    let generator = generation(env).map(|(_, g)| g);
    // `getStructureTemplateManager().get(id)`: the world's `generated/` templates first.
    let template = env.level.structure_template(id).ok_or_else(invalid)?;
    let rotation = args
        .string("rotation")
        .and_then(|r| Rotation::from_name(r).ok())
        .unwrap_or_default();
    let mirror = args
        .string("mirror")
        .and_then(|m| Mirror::from_name(m).ok())
        .unwrap_or_default();
    let integrity = args.float("integrity").copied().unwrap_or(1.0);
    let seed = args.int("seed").copied().unwrap_or(0);
    let size = template.size();
    let end = BlockPos::new(
        pos.x.saturating_add(size.x),
        pos.y.saturating_add(size.y),
        pos.z.saturating_add(size.z),
    );
    let (min, max) = (pos.chunk(), end.chunk());
    let loaded = (min.x..=max.x)
        .all(|x| (min.z..=max.z).all(|z| env.level.chunks.chunk(ChunkPos::new(x, z)).is_some()));
    if !loaded {
        return Err(not_loaded());
    }
    let mut settings = StructurePlaceSettings::new()
        .with_mirror(mirror)
        .with_rotation(rotation);
    settings.known_shape = strict;
    let rot = [StructureProcessor::BlockRot {
        rottable_blocks: None,
        integrity,
    }];
    if integrity < 1.0 {
        settings.clear_processors();
        settings.add_processors(&rot);
        settings = settings.with_placement_random();
    }
    // `StructureBlockEntity.createRandom(seed)`: the time for seed 0.
    let seed = if seed == 0 {
        hybrid_platform::time::wall()
            .duration_since(hybrid_platform::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
    } else {
        i64::from(seed)
    };
    let mut random = hybrid_base::random::LegacyRandom::new(seed);
    let flags = 2 | if strict { 816 } else { 0 };
    // The rotated and mirrored template and its neighbour updates may reach past
    // `pos..pos + size` (Vanilla places into the level itself).
    let reach = |v: i32| v.saturating_add(1);
    let (min, max) = (
        BlockPos::new(
            pos.x.saturating_sub(reach(size.x)),
            pos.y,
            pos.z.saturating_sub(reach(size.z)),
        )
        .chunk(),
        BlockPos::new(
            pos.x.saturating_add(reach(size.x)),
            pos.y,
            pos.z.saturating_add(reach(size.z)),
        )
        .chunk(),
    );
    let (area, placed) = if let Some(generator) = &generator {
        let mut area = PlaceArea::copy(env.level, generator, min, max);
        let placed = area.run(generator, |region| {
            template.place_in_world(region, pos, pos, &settings, &mut random, flags)
        });
        (area, placed)
    } else {
        let mut area = PlaceArea::copy_plain(env.level, min, max);
        let placed = area.run_plain(env.level.seed(), |region| {
            template.place_in_world(region, pos, pos, &settings, &mut random, flags)
        });
        (area, placed)
    };
    area.apply(env.level);
    if !placed {
        return Err(CommandError::new("commands.place.template.failed", vec![]));
    }
    let mut a = vec![Arg::String(id.clone())];
    a.extend([Arg::Int(pos.x), Arg::Int(pos.y), Arg::Int(pos.z)]);
    source.send_success(
        env.global,
        Component::translatable_args("commands.place.template.success", a),
        true,
    );
    Ok(1)
}

#[cfg(test)]
mod tests {
    use super::{out_from_origin, spiral};

    #[test]
    fn samples_out_from_origin_like_vanilla() {
        assert_eq!(out_from_origin(5, 0, 10, 2), vec![5, 7, 3, 9, 1]);
        assert_eq!(out_from_origin(0, 0, 4, 1), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn spirals_from_the_centre() {
        let mut seen = Vec::new();
        let none: Option<()> = spiral(1, |x, z| {
            seen.push((x, z));
            None
        });
        assert!(none.is_none());
        assert_eq!(seen.first(), Some(&(0, 0)));
        assert_eq!(seen.len(), 9);
    }
}
