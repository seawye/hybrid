//! `ChunkGenerator.findNearestMapStructure` on a world's terrain generator (`/locate
//! structure`, exploration maps, eyes of ender, dolphins), with its plugin event
//! (`STRUCTURES_LOCATE`, [`search_with_event`]).

use std::sync::Arc;

use crate::hooks::EventKind;
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_worldgen::generator::TerrainGenerator;
use hybrid_worldgen::structure::placement::StructurePlacement;
use hybrid_worldgen::structure::rings::StillSearching;
use hybrid_worldgen::structure::state::StructureState;
use hybrid_worldgen::structure::{LevelHeight, StructureId, StructureSetId};

use crate::hooks::{GameHooks, HookWorld};
use crate::state::level::generation::Generation;
use crate::state::level::structure_refs::StructureReferences;

/// `LocateCommand.MAX_STRUCTURE_SEARCH_RADIUS` (the radius eyes of ender search too).
pub const MAX_STRUCTURE_SEARCH_RADIUS: i32 = 100;

/// `BlockPos.distSqr`.
fn dist_sqr(a: BlockPos, b: BlockPos) -> f64 {
    let d = |p: i32, q: i32| f64::from(p) - f64::from(q);
    let (x, y, z) = (d(a.x, b.x), d(a.y, b.y), d(a.z, b.z));
    x * x + y * y + z * z
}

/// `StructurePlacement.getLocatePos`.
fn locate_pos(placement: &StructurePlacement, chunk: ChunkPos) -> BlockPos {
    let offset = placement.spreading().map_or([0, 0, 0], |s| s.locate_offset);
    BlockPos::new(
        (chunk.x << 4).saturating_add(offset[0]),
        offset[1],
        (chunk.z << 4).saturating_add(offset[2]),
    )
}

/// `getStructureGeneratingAt`: the set's start in `chunk`, if wanted and `claim` takes it
/// (`createReference`: `checkStructurePresence` skips referenced starts, `tryAddReference`).
fn generating_at(
    terrain: &TerrainGenerator,
    state: StructureState<'_>,
    set: StructureSetId,
    wanted: &[StructureId],
    chunk: ChunkPos,
    level: LevelHeight,
    claim: &mut dyn FnMut(ChunkPos, StructureId) -> bool,
) -> Option<(BlockPos, StructureId)> {
    let id = terrain.structure_start_in(&state, set, chunk, level)?;
    (wanted.contains(&id) && claim(chunk, id)).then(|| {
        (
            locate_pos(&terrain.structures().set(set).placement, chunk),
            id,
        )
    })
}

/// A structure search: the structures, where it starts, how far it goes (chunks, or placement
/// spacings of spread structures) and whether it only takes starts no exploration map leads
/// to yet (`skipKnownStructures`), referencing the one found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    /// The structures.
    pub wanted: Vec<StructureId>,
    /// Where it starts.
    pub origin: BlockPos,
    /// How far it goes.
    pub radius: i32,
    /// Only unreferenced starts.
    pub find_unexplored: bool,
}

pub use crate::state::locate::StructuresLocate;

/// `ChunkGenerator.findNearestMapStructure` with its plugin event: when `hooks` (the world's,
/// as [`crate::state::Level::hooks_for`] gives them for `STRUCTURES_LOCATE`) are given,
/// the handlers see the search first (with `world` to read) and may cancel it (nothing is
/// found), give the result (no search runs) or change its structures, radius and
/// `find_unexplored`. Then it searches the start-referencing way with `refs` when it finds
/// unexplored starts only. The result is the position and the structure's id;
/// [`StillSearching`] when it depends on stronghold positions a plugin's world has not found
/// yet: their search goes on (or starts) in the background, as it can take minutes.
pub fn search_with_event(
    hooks: Option<Arc<dyn GameHooks + Send>>,
    world: HookWorld<'_>,
    generation: &Generation,
    mut search: Search,
    level: LevelHeight,
    refs: &StructureReferences,
) -> Result<Option<(BlockPos, String)>, StillSearching> {
    let terrain = &*generation.terrain();
    let registry = terrain.structures();
    if let Some(hooks) = hooks {
        let mut locate = StructuresLocate {
            origin: search.origin,
            structures: search
                .wanted
                .iter()
                .map(|&id| registry.structure(id).name.clone())
                .collect(),
            radius: search.radius,
            find_unexplored: search.find_unexplored,
            cancelled: false,
            result: None,
        };
        hooks.structures_locate(world, &mut locate);
        if locate.cancelled {
            return Ok(None);
        }
        if locate.result.is_some() {
            return Ok(locate.result);
        }
        search = Search {
            wanted: locate
                .structures
                .iter()
                .filter_map(|name| registry.structure_id(name))
                .collect(),
            origin: search.origin,
            radius: locate.radius,
            find_unexplored: locate.find_unexplored,
        };
    }
    let found = if search.find_unexplored {
        // Nothing is referenced before the whole search can run.
        rings_known(terrain, &search.wanted).and_then(|()| {
            nearest_structure_claiming(
                terrain,
                &search.wanted,
                search.origin,
                level,
                search.radius,
                &mut |chunk, id| refs.try_add_reference(chunk, &registry.structure(id).name),
            )
        })
    } else {
        nearest_structure(terrain, &search.wanted, search.origin, level, search.radius)
    };
    if found.is_err() {
        generation.shared.search_structures();
    }
    Ok(found?.map(|(pos, id)| (pos, registry.structure(id).name.clone())))
}

/// The structure sets `wanted` are placed by (`getPlacementsForStructure`).
fn sets_of(terrain: &TerrainGenerator, wanted: &[StructureId]) -> Vec<StructureSetId> {
    let registry = terrain.structures();
    let holds = |id: StructureSetId| {
        let structures = &registry.set(id).structures;
        structures.iter().any(|(s, _)| wanted.contains(s))
    };
    let sets = registry.possible_sets().iter().copied();
    sets.filter(|&id| holds(id)).collect()
}

/// Whether every ring position of `wanted` is known, or found without waiting long
/// ([`hybrid_worldgen::structure::rings::Ring::position_now`]).
fn rings_known(terrain: &TerrainGenerator, wanted: &[StructureId]) -> Result<(), StillSearching> {
    if !terrain.samples_plugins() {
        return Ok(());
    }
    let state = StructureState::new(terrain);
    for set in sets_of(terrain, wanted) {
        if let StructurePlacement::ConcentricRings { rings, .. } =
            &terrain.structures().set(set).placement
        {
            for ring in state.rings(rings) {
                ring.position_now()?;
            }
        }
    }
    Ok(())
}

/// `ServerLevel.findNearestMapStructure(structures, origin, max_radius, false)` for the
/// structures `names` (the content of a structure tag) with its plugin event (`world` is what
/// the handlers read): `None` in a world that generates no structures, and while the answer is
/// [`StillSearching`].
pub fn nearest_named(
    level: &crate::state::Level,
    world: HookWorld<'_>,
    names: &[&str],
    origin: BlockPos,
    max_radius: i32,
) -> Option<BlockPos> {
    let g = level.generation.as_ref().filter(|g| g.structures)?;
    let terrain = g.terrain();
    let wanted: Vec<_> = names
        .iter()
        .filter_map(|id| terrain.structures().structure_id(id))
        .collect();
    let height = LevelHeight {
        min_y: level.min_y(),
        height: level
            .max_y()
            .saturating_sub(level.min_y())
            .saturating_add(1),
    };
    let search = Search {
        wanted,
        origin,
        radius: max_radius,
        find_unexplored: false,
    };
    search_with_event(
        level.hooks_for(EventKind::StructuresLocate),
        world,
        g,
        search,
        height,
        level.structure_refs(),
    )
    .ok()
    .flatten()
    .map(|(pos, _)| pos)
}

/// `ExplorationMapFunction.claimStructureAt`: references the start of one of `wanted` whose
/// box holds `pos` (`StructureManager.getStructureAt`: the starts within reach, 8 chunks),
/// if it can be referenced. None while ring positions are [`StillSearching`] (the search that
/// follows then finds nothing either).
pub fn claim_structure_at(
    terrain: &TerrainGenerator,
    wanted: &[StructureId],
    pos: BlockPos,
    level: LevelHeight,
    refs: &StructureReferences,
) {
    let registry = terrain.structures();
    claim_structure_with(terrain, wanted, pos, level, &mut |chunk, id| {
        refs.try_add_reference(chunk, &registry.structure(id).name)
    });
}

/// [`claim_structure_at`] with `claim` as in [`nearest_structure_claiming`].
pub(crate) fn claim_structure_with(
    terrain: &TerrainGenerator,
    wanted: &[StructureId],
    pos: BlockPos,
    level: LevelHeight,
    claim: &mut dyn FnMut(ChunkPos, StructureId) -> bool,
) {
    if rings_known(terrain, wanted).is_err() {
        return;
    }
    let state = StructureState::new(terrain);
    let sets = sets_of(terrain, wanted);
    let center = ChunkPos::new(pos.x >> 4, pos.z >> 4);
    for dx in -8..=8 {
        for dz in -8..=8 {
            let chunk = ChunkPos::new(center.x + dx, center.z + dz);
            for &set in &sets {
                let Some(id) = terrain.structure_start_in(&state, set, chunk, level) else {
                    continue;
                };
                if !wanted.contains(&id) {
                    continue;
                }
                let inside = hybrid_worldgen::place::structure_start(terrain, id, chunk, level)
                    .is_some_and(|start| start.bounding_box().is_inside(pos));
                if inside {
                    claim(chunk, id);
                    return;
                }
            }
        }
    }
}

/// `ChunkGenerator.findNearestMapStructure(level, structures, pos, radius, false)`.
pub fn nearest_structure(
    terrain: &TerrainGenerator,
    wanted: &[StructureId],
    origin: BlockPos,
    level: LevelHeight,
    max_radius: i32,
) -> Result<Option<(BlockPos, StructureId)>, StillSearching> {
    nearest_structure_claiming(terrain, wanted, origin, level, max_radius, &mut |_, _| true)
}

/// `ChunkGenerator.findNearestMapStructure(level, structures, pos, radius, createReference)`:
/// a start counts only when `claim(start chunk, structure)` takes it (with `createReference`:
/// unreferenced, and then referenced). Like Vanilla, every closer ring start found on the way
/// is claimed.
pub fn nearest_structure_claiming(
    terrain: &TerrainGenerator,
    wanted: &[StructureId],
    origin: BlockPos,
    level: LevelHeight,
    max_radius: i32,
    claim: &mut dyn FnMut(ChunkPos, StructureId) -> bool,
) -> Result<Option<(BlockPos, StructureId)>, StillSearching> {
    let state = StructureState::new(terrain);
    let registry = terrain.structures();
    let sets = sets_of(terrain, wanted);
    let mut nearest: Option<(BlockPos, StructureId)> = None;
    let mut best = f64::MAX;
    let mut spreads = Vec::new();
    for &set in &sets {
        match &registry.set(set).placement {
            StructurePlacement::ConcentricRings { rings, .. } => {
                let mut closest: Option<((BlockPos, StructureId), f64)> = None;
                for ring in state.rings(rings) {
                    // One too far away whatever its search finds is not searched for.
                    if closest
                        .as_ref()
                        .is_some_and(|(_, d)| ring.least_dist_sqr(origin, 32) >= *d)
                    {
                        continue;
                    }
                    let chunk = ring.position_now()?;
                    let center = BlockPos::new((chunk.x << 4) + 8, 32, (chunk.z << 4) + 8);
                    let dist = dist_sqr(center, origin);
                    if closest.as_ref().is_none_or(|(_, d)| dist < *d)
                        && let Some(found) =
                            generating_at(terrain, state, set, wanted, chunk, level, claim)
                    {
                        closest = Some((found, dist));
                    }
                }
                if let Some((found, _)) = closest {
                    let dist = dist_sqr(origin, found.0);
                    if dist < best {
                        best = dist;
                        nearest = Some(found);
                    }
                }
            }
            StructurePlacement::RandomSpread { spacing, .. } => spreads.push((set, *spacing)),
            StructurePlacement::DimensionOrigin => {}
        }
    }
    if spreads.is_empty() {
        return Ok(nearest);
    }
    let (cx, cz) = (origin.x >> 4, origin.z >> 4);
    let seed = state.level_seed();
    for radius in 0..=max_radius {
        let mut found_something = false;
        for &(set, spacing) in &spreads {
            let placement = &registry.set(set).placement;
            let mut found = None;
            'ring: for x in -radius..=radius {
                let x_edge = x == -radius || x == radius;
                for z in -radius..=radius {
                    if !x_edge && z != -radius && z != radius {
                        continue;
                    }
                    let sector_x = cx.saturating_add(spacing.saturating_mul(x));
                    let sector_z = cz.saturating_add(spacing.saturating_mul(z));
                    let Some(chunk) = placement.potential_structure_chunk(seed, sector_x, sector_z)
                    else {
                        continue;
                    };
                    found = generating_at(terrain, state, set, wanted, chunk, level, claim);
                    if found.is_some() {
                        break 'ring;
                    }
                }
            }
            if let Some(found) = found {
                found_something = true;
                let dist = dist_sqr(origin, found.0);
                if dist < best {
                    best = dist;
                    nearest = Some(found);
                }
            }
        }
        if found_something {
            return Ok(nearest);
        }
    }
    Ok(nearest)
}
