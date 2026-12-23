//! Exploration maps and dolphin treasure with their structure search beside the world tick
//! (`performance.structure-searches.in-background`): it can take longer than a tick.
//!
//! Who needs a search asks first ([`MapSearch::prepared`], [`nearest`]) and leaves everything as
//! it is until the answer is there: a container keeps its loot table, a dolphin its fish. So
//! nothing is half done when the world is saved or stops meanwhile. The answer is Vanilla's for
//! the moment it is used: if another map took a structure since, it is searched again. Whoever
//! cannot wait (a container that breaks) searches in the tick, as Vanilla does.

use std::sync::{Arc, Mutex};

use hybrid_base::{BlockPos, ChunkPos, Vec3};
use hybrid_gamedata::loot::ExplorationMap;
use hybrid_world::entity::EntityId;
use hybrid_worldgen::structure::{LevelHeight, StructureId};

use super::{EXPLORER, Maps, exploration_map, finished, render_biome_preview};
use crate::hooks::{EventKind, GameHooks};
use crate::item::ItemStack;
use crate::state::level::Level;
use crate::state::level::generation::Generation;
pub(crate) use crate::state::level::searches::Asker;
use crate::state::level::searches::{
    Answer, Claim, Entry, Place, Progress, Question, Searches, Want, lock,
};
use crate::state::level::settings::StructureSearchSettings;
use crate::state::level::structure_refs::StructureReferences;

/// Answers nobody has used yet that are kept.
const KEPT: usize = 32;

/// How far a merchant or dolphin may have moved from where its search started.
const MOVED: i64 = 16;

/// Whether the level searches structures beside its tick. Not when plugins hear of a search or
/// compute a part of the world: their code runs in the tick.
pub(crate) fn in_background(level: &Level) -> bool {
    let Some(generation) = &level.generation else {
        return false;
    };
    level.settings.structure_searches.in_background
        && generation.structures
        && level.hooks_for(EventKind::StructuresLocate).is_none()
        && {
            let terrain = generation.terrain();
            !terrain.samples_plugins() && terrain.custom_biomes().is_none()
        }
}

fn height(level: &Level) -> LevelHeight {
    LevelHeight {
        min_y: level.min_y(),
        height: level
            .max_y()
            .saturating_sub(level.min_y())
            .saturating_add(1),
    }
}

/// The exploration maps of one loot roll or trade.
pub(crate) struct MapSearch {
    generation: Option<Generation>,
    maps: Option<Arc<Maps>>,
    refs: Arc<StructureReferences>,
    height: LevelHeight,
    sea_level: i32,
    settings: StructureSearchSettings,
    hooks: Option<Arc<dyn GameHooks + Send>>,
    trade: bool,
    /// With the level's background searches.
    background: Option<(Asker, Arc<Mutex<Searches>>)>,
}

impl MapSearch {
    /// Of `level`, for the loot (or with `trade` the offers) of `asker`, `None` if nothing was
    /// searched ahead for it.
    pub(crate) fn of(level: &Level, asker: Option<Asker>, trade: bool) -> MapSearch {
        let generation = level.generation.clone();
        MapSearch {
            sea_level: generation.as_ref().map_or(63, |g| g.terrain().sea_level()),
            generation,
            maps: level.maps_shared(),
            refs: Arc::clone(level.structure_refs()),
            height: height(level),
            settings: level.settings.structure_searches,
            hooks: level.hooks_for(EventKind::StructuresLocate),
            trade,
            background: asker
                .filter(|_| in_background(level))
                .map(|asker| (asker, Arc::clone(&level.searches.shared))),
        }
    }

    fn question(&self, asker: Asker, request: &ExplorationMap, origin: Vec3) -> Question {
        Question {
            asker,
            want: Want::Map {
                skip_known: self
                    .settings
                    .skip_known(request.skip_existing_chunks, self.trade),
                request: request.clone(),
            },
            at: BlockPos::containing(origin.x, origin.y, origin.z),
        }
    }

    /// Whether [`MapSearch::map`] has its answer. If not, its search starts.
    pub(crate) fn prepared(&self, request: &ExplorationMap, origin: Vec3) -> bool {
        let (Some((asker, shared)), Some(generation), true) = (
            &self.background,
            &self.generation,
            self.settings.treasure_maps,
        ) else {
            return true;
        };
        ask(shared, &self.question(*asker, request, origin), || Place {
            generation: generation.clone(),
            refs: Arc::clone(&self.refs),
            height: self.height,
            sea_level: self.sea_level,
        }) != Asked::Searching
    }

    /// The filled map of `request` at `origin`, `None` if no structure is found
    /// (`ExplorationMapFunction.run`).
    pub(crate) fn map(&self, request: &ExplorationMap, origin: Vec3) -> Option<ItemStack> {
        if !self.settings.treasure_maps {
            return None;
        }
        let (generation, maps) = (self.generation.as_ref()?, self.maps.as_deref()?);
        if let Some((asker, shared)) = &self.background
            && let Some(answer) = take(shared, &self.question(*asker, request, origin), &self.refs)
        {
            let (found, data) = answer.found.zip(answer.map)?;
            return Some(finished(maps, data, found, request));
        }
        exploration_map(
            generation,
            maps,
            self.height.min_y,
            self.height.height,
            self.sea_level,
            request,
            origin,
            &self.refs,
            self.settings
                .skip_known(request.skip_existing_chunks, self.trade),
            self.hooks.clone(),
        )
    }
}

/// The nearest structure for `id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Nearest {
    /// Ask again next tick.
    Searching,
    Found(Option<BlockPos>),
    /// Search in the tick ([`crate::locate::nearest_named`]).
    InTick,
}

/// `findNearestMapStructure(names, at, radius, false)` beside the tick, for the entity `id`.
pub(crate) fn nearest(
    level: &Level,
    id: EntityId,
    names: &'static [&'static str],
    at: BlockPos,
    radius: i32,
) -> Nearest {
    let Some(generation) = level.generation.as_ref().filter(|_| in_background(level)) else {
        return Nearest::InTick;
    };
    let question = Question {
        asker: Asker::Entity(id),
        want: Want::Nearest { names, radius },
        at,
    };
    let shared = &level.searches.shared;
    let place = || Place {
        generation: generation.clone(),
        refs: Arc::clone(level.structure_refs()),
        height: height(level),
        sea_level: 0,
    };
    match ask(shared, &question, place) {
        Asked::Searching => Nearest::Searching,
        Asked::Answered => take(shared, &question, level.structure_refs())
            .map_or(Nearest::InTick, |answer| Nearest::Found(answer.found)),
        Asked::Failed => Nearest::InTick,
    }
}

impl Question {
    /// Whether an answer to this one answers `new`: a merchant or dolphin moves meanwhile, its
    /// structure is the nearest from where it was when it asked.
    fn answers(&self, new: &Question) -> bool {
        let near = match self.asker {
            Asker::Block(_) => self.at == new.at,
            Asker::Entity(_) => {
                let d =
                    |a: i32, b: i32| i64::from(a).abs_diff(i64::from(b)) <= MOVED.unsigned_abs();
                d(self.at.x, new.at.x) && d(self.at.y, new.at.y) && d(self.at.z, new.at.z)
            }
        };
        self.asker == new.asker && self.want == new.want && near
    }
}

impl Answer {
    /// Whether every start the search came to is still free or taken as it was then.
    fn holds(&self, refs: &StructureReferences) -> bool {
        self.claims
            .iter()
            .all(|c| (refs.references(c.chunk, &c.structure) < 1) == c.free)
    }

    /// References the starts the search took.
    fn claim(&self, refs: &StructureReferences) {
        for c in self.claims.iter().filter(|c| c.free) {
            refs.add_reference(c.chunk, &c.structure);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    Answered,
    Searching,
    Failed,
}

/// How far the search of `question` is; one that has not started, or whose answer no longer
/// holds, starts.
fn ask(shared: &Arc<Mutex<Searches>>, question: &Question, place: impl FnOnce() -> Place) -> Asked {
    let place = place();
    let mut searches = lock(shared);
    let asked = searches
        .entries
        .iter()
        .position(|e| e.question.answers(question));
    let queued = match asked.map(|i| (i, &searches.entries[i].progress)) {
        Some((_, Progress::Done(answer))) if answer.holds(&place.refs) => return Asked::Answered,
        Some((_, Progress::Failed)) => return Asked::Failed,
        Some((_, Progress::Running)) => return Asked::Searching,
        Some((_, Progress::Queued(_))) => true,
        Some((i, Progress::Done(_))) => {
            searches.entries.remove(i);
            false
        }
        None => false,
    };
    if !queued {
        let id = searches.next_id;
        searches.next_id = id.wrapping_add(1);
        searches.entries.push(Entry {
            id,
            question: question.clone(),
            progress: Progress::Queued(Box::new(place)),
        });
    }
    if searches.running {
        return Asked::Searching;
    }
    let worker = Arc::clone(shared);
    match hybrid_platform::thread::named("map-search".to_owned()).spawn(move || work(&worker)) {
        Ok(_) => {
            searches.running = true;
            Asked::Searching
        }
        Err(e) => {
            log::warn!("cannot start the structure search of a map: {e}");
            Asked::Failed
        }
    }
}

/// The answer to `question`, used up, its structures referenced. `None` if there is none that
/// holds: whoever asks now searches itself, so one still queued goes.
fn take(
    shared: &Mutex<Searches>,
    question: &Question,
    refs: &StructureReferences,
) -> Option<Answer> {
    let mut searches = lock(shared);
    let i = searches
        .entries
        .iter()
        .position(|e| e.question.answers(question) && !matches!(e.progress, Progress::Running))?;
    let Progress::Done(answer) = searches.entries.remove(i).progress else {
        return None;
    };
    answer.holds(refs).then(|| {
        answer.claim(refs);
        *answer
    })
}

/// Ends the entry `id` in any case, by a panic as [`Progress::Failed`].
struct Ending<'a> {
    shared: &'a Mutex<Searches>,
    id: u64,
    progress: Progress,
}

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        let mut searches = lock(self.shared);
        searches.ended = searches.ended.wrapping_add(1);
        if std::thread::panicking() {
            searches.running = false;
        }
        let progress = std::mem::replace(&mut self.progress, Progress::Failed);
        if let Some(entry) = searches.entries.iter_mut().find(|e| e.id == self.id) {
            entry.progress = progress;
        }
        let over = |e: &Entry| matches!(e.progress, Progress::Done(_) | Progress::Failed);
        if searches.entries.iter().filter(|e| over(e)).count() > KEPT
            && let Some(oldest) = searches.entries.iter().position(over)
        {
            searches.entries.remove(oldest);
        }
    }
}

/// The search thread: one search after the other until none is queued.
fn work(shared: &Mutex<Searches>) {
    // Not worth more than the tick or generation.
    let _ = hybrid_platform::thread::set_class(hybrid_platform::thread::ThreadClass::Nice(5));
    loop {
        let (id, question, place) = {
            let mut searches = lock(shared);
            let next = searches.entries.iter_mut().find_map(|e| {
                if !matches!(e.progress, Progress::Queued(_)) {
                    return None;
                }
                match std::mem::replace(&mut e.progress, Progress::Running) {
                    Progress::Queued(place) => Some((e.id, e.question.clone(), place)),
                    _ => None,
                }
            });
            let Some(next) = next else {
                searches.running = false;
                return;
            };
            next
        };
        let mut ending = Ending {
            shared,
            id,
            progress: Progress::Failed,
        };
        let started = hybrid_platform::time::now();
        ending.progress = Progress::Done(Box::new(search(&question, &place)));
        log::debug!(
            "structure search from {:?} took {:.0?}",
            question.at,
            started.elapsed()
        );
    }
}

/// The search itself: only reads.
fn search(question: &Question, place: &Place) -> Answer {
    let terrain = place.generation.terrain();
    let registry = terrain.structures();
    let mut claims: Vec<Claim> = Vec::new();
    let mut own: Vec<(ChunkPos, StructureId)> = Vec::new();
    let mut claim = |chunk: ChunkPos, id: StructureId| {
        if own.contains(&(chunk, id)) {
            return false;
        }
        let structure = &*registry.structure(id).name;
        let free = place.refs.references(chunk, structure) < 1;
        claims.push(Claim {
            chunk,
            structure: Box::from(structure),
            free,
        });
        if free {
            own.push((chunk, id));
        }
        free
    };
    match &question.want {
        Want::Nearest { names, radius } => {
            let wanted: Vec<_> = names
                .iter()
                .filter_map(|id| registry.structure_id(id))
                .collect();
            let found = crate::locate::nearest_structure(
                &terrain,
                &wanted,
                question.at,
                place.height,
                *radius,
            );
            Answer {
                found: found.ok().flatten().map(|(pos, _)| pos),
                ..Answer::default()
            }
        }
        Want::Map {
            request,
            skip_known,
        } => {
            let Some(explorer) = EXPLORER.get() else {
                return Answer::default();
            };
            let wanted = explorer.structures(&terrain, &request.destination);
            if wanted.is_empty() {
                return Answer::default();
            }
            let (at, radius) = (question.at, request.search_radius);
            let found = if *skip_known {
                crate::locate::claim_structure_with(
                    &terrain,
                    &wanted,
                    at,
                    place.height,
                    &mut claim,
                );
                crate::locate::nearest_structure_claiming(
                    &terrain,
                    &wanted,
                    at,
                    place.height,
                    radius,
                    &mut claim,
                )
            } else {
                crate::locate::nearest_structure(&terrain, &wanted, at, place.height, radius)
            };
            let found = found.ok().flatten().map(|(pos, _)| pos);
            let map = found.map(|found| {
                let mut data = super::explorer_map(found, request, &place.generation);
                let mut watery = explorer.water_on_map_outlines(&terrain);
                render_biome_preview(&mut data, place.sea_level, &mut *watery);
                data
            });
            Answer { claims, found, map }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
