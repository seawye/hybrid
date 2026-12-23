//! Paths that a block change or a stuck navigation makes the mobs compute again
//! (`recomputePath`, `ServerLevel.sendBlockUpdated` for the navigating mobs).

use hybrid_base::{BlockPos, Vec3};
use hybrid_world::entity::EntityId;

use crate::mob::brain::{MemValue, MemoryType};
use crate::state::Entities;
use crate::state::Level;

use super::{Path, Tick, Want, can_update_path, create_path_to_here};

/// `recomputePath`.
pub(super) fn recompute_path(t: &mut Tick<'_, '_>) {
    let time = t.game_time();
    if time - t.mob_ref().nav.time_last_recompute <= 20 || !can_update_path(t) {
        t.mob().nav.has_delayed_recomputation = true;
        return;
    }
    let Some(target) = t.mob_ref().nav.target_pos else {
        return;
    };
    // Navigation runs before the brain. InteractWithDoor still sees the remembered path
    // even if the replacement advances to its first node in this tick.
    let mob = t.mob();
    let reach = mob.nav.reach_range;
    let old = mob.nav.path.take();
    if let Some(brain) = mob.brain.as_deref_mut()
        && let Some(value @ MemValue::Unit) = brain.get_mut(MemoryType::Path)
    {
        *value = MemValue::ReplacedPath(old.as_ref().and_then(Path::previous_and_next));
    }
    let path = create_path_to_here(t, target, reach, Want::Inline).path();
    set_path(t, path);
    let nav = &mut t.mob().nav;
    nav.time_last_recompute = time;
    nav.has_delayed_recomputation = false;
}

/// Gives the mob `path`; a mob with a path counts for [`block_shape_changed`].
fn set_path(t: &mut Tick<'_, '_>, path: Option<Path>) {
    let some = path.is_some();
    t.mob().nav.path = path;
    if some {
        t.ents.note_pathing(t.id);
    }
}

/// Where a navigating mob's remaining path lies for [`block_shape_changed`]
/// (`shouldRecomputePath`).
enum PathCheck {
    /// The mob is gone or has no unfinished path: it leaves the set of pathing mobs.
    Gone,
    /// It does not react now (a recomputation is delayed already).
    Skip,
    /// A block change closer than `distance` to `middle` makes it recompute.
    Sphere(Vec3, f64),
}

fn path_check(ents: &Entities, id: EntityId) -> PathCheck {
    let Some(nav) = ents.mob(id).map(|m| &m.nav) else {
        return PathCheck::Gone;
    };
    let Some(path) = nav.path.as_ref().filter(|p| !p.is_done()) else {
        return PathCheck::Gone;
    };
    if nav.has_delayed_recomputation {
        return PathCheck::Skip;
    }
    let Some(end) = path.nodes.last() else {
        return PathCheck::Skip;
    };
    let Some(p) = ents.store.get(id).map(|e| e.pos()) else {
        return PathCheck::Skip;
    };
    let middle = Vec3::new(
        (f64::from(end.x) + p.x) / 2.0,
        (f64::from(end.y) + p.y) / 2.0,
        (f64::from(end.z) + p.z) / 2.0,
    );
    PathCheck::Sphere(middle, (path.nodes.len() - path.next) as f64)
}

/// `BlockPos.closerToCenterThan(middle, distance)`.
#[inline]
fn near(pos: BlockPos, middle: Vec3, distance: f64) -> bool {
    let dx = f64::from(pos.x) + 0.5 - middle.x;
    let dy = f64::from(pos.y) + 0.5 - middle.y;
    let dz = f64::from(pos.z) + 0.5 - middle.z;
    dx * dx + dy * dy + dz * dz < distance * distance
}

pub(crate) use crate::state::mob::nav::recompute::PathBatch;

impl PathBatch {
    fn build(&mut self, ents: &mut Entities) {
        let mut gone = Vec::new();
        for id in ents.pathing_mobs() {
            match path_check(ents, id) {
                PathCheck::Gone => gone.push(id),
                PathCheck::Skip => {}
                PathCheck::Sphere(middle, distance) => {
                    self.checks.push((id, Some((middle, distance))));
                }
            }
        }
        if !gone.is_empty() {
            ents.forget_pathing(&gone);
        }
        self.built = true;
    }

    /// Takes the state of the mobs at `hits` again after [`block_shape_changed`] recomputed or
    /// delayed them.
    fn refresh(&mut self, ents: &Entities, hits: &[usize]) {
        for &at in hits {
            if let Some((id, check)) = self.checks.get_mut(at) {
                *check = match path_check(ents, *id) {
                    PathCheck::Sphere(middle, distance) => Some((middle, distance)),
                    PathCheck::Gone | PathCheck::Skip => None,
                };
            }
        }
    }
}

impl Level {
    /// Block changes can trigger `Mob.getMaxFallDistance` while players are lent out.
    pub fn begin_path_target_loan(&mut self) {
        self.lent_path_exclusions = Some(hybrid_base::hash::FxHashSet::default());
    }

    /// Keep target eligibility for the existing player rows until packet handling ends.
    pub fn update_lent_path_target(&mut self, id: EntityId, player: &crate::state::PlayerData) {
        if let Some(excluded) = &mut self.lent_path_exclusions {
            if crate::mob::goals::player_targetable(player) {
                excluded.remove(&id);
            } else {
                excluded.insert(id);
            }
        }
    }

    /// [`Self::begin_path_target_loan`] for all `players` lent out of this level.
    pub fn lend_path_targets(
        &mut self,
        players: &hybrid_world::entity::Dense<crate::state::PlayerData>,
    ) {
        self.begin_path_target_loan();
        for (id, player) in players.iter() {
            self.update_lent_path_target(id, player);
        }
    }

    /// Player data is back in the level.
    pub fn end_path_target_loan(&mut self) {
        self.lent_path_exclusions = None;
    }

    /// Runs `f`, whose block changes form one batch: nothing in it moves an entity or ticks a
    /// mob (one `fill`, `clone` or `place`, the blocks of one explosion). The navigating mobs
    /// are then read once for all its shape changes ([`block_shape_changed`]), with the same
    /// outcome as one by one. Nested batches belong to the outer one.
    pub fn block_batch<R>(&mut self, f: impl FnOnce(&mut Level) -> R) -> R {
        Level::block_batch_in(self, |level| level, f)
    }

    /// [`Level::block_batch`] for `f` taking `context`, which holds the level (`level`).
    pub fn block_batch_in<C: ?Sized, R>(
        context: &mut C,
        level: impl Fn(&mut C) -> &mut Level,
        f: impl FnOnce(&mut C) -> R,
    ) -> R {
        #[cfg(test)]
        if tests::SINGLE_CHANGES.get() {
            return f(context);
        }
        if level(context).path_batch.is_some() {
            return f(context);
        }
        level(context).path_batch = Some(PathBatch::default());
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&mut *context)));
        // A batch must not outlive its block changes, also when they panic.
        level(context).path_batch = None;
        result.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }
}

/// `ServerLevel.sendBlockUpdated` for the navigating mobs after the collision shape at `pos`
/// changed: every mob whose remaining path passes near it (`shouldRecomputePath`) recomputes
/// its path (`recomputePath`): at once if its last computation is more than 20 ticks ago,
/// else on its next navigation tick.
pub fn block_shape_changed(level: &mut Level, pos: BlockPos) {
    let mut due: Vec<EntityId> = Vec::new();
    if let Some(mut batch) = level.path_batch.take() {
        if !batch.built {
            batch.build(&mut level.entities);
        }
        let hits: Vec<usize> = (0..batch.checks.len())
            .filter(|&at| {
                batch
                    .checks
                    .get(at)
                    .and_then(|&(_, check)| check)
                    .is_some_and(|(middle, distance)| near(pos, middle, distance))
            })
            .collect();
        if !hits.is_empty() {
            due.extend(
                hits.iter()
                    .filter_map(|&at| batch.checks.get(at).map(|c| c.0)),
            );
            recompute_due(level, due);
            batch.refresh(&level.entities, &hits);
        }
        level.path_batch = Some(batch);
        return;
    }
    // Only mobs following a path can react. A mob whose path is gone or done leaves the set:
    // a done path stays done (it only advances or is cut), and a new one notes the mob again.
    let mut gone: Vec<EntityId> = Vec::new();
    for id in level.entities.pathing_mobs() {
        match path_check(&level.entities, id) {
            PathCheck::Gone => gone.push(id),
            PathCheck::Skip => {}
            PathCheck::Sphere(middle, distance) => {
                if near(pos, middle, distance) {
                    due.push(id);
                }
            }
        }
    }
    if !gone.is_empty() {
        level.entities.forget_pathing(&gone);
    }
    recompute_due(level, due);
}

/// Recomputes or delays the paths of the `due` mobs.
fn recompute_due(level: &mut Level, mut due: Vec<EntityId>) {
    if due.is_empty() {
        return;
    }
    // The order of Vanilla's `navigatingMobs` sweep: by mob row.
    due.sort_unstable_by_key(|&id| {
        level
            .entities
            .store
            .loc(id)
            .map_or(u32::MAX, |l| l.kind_row)
    });
    let time = level.game_time();
    // `recomputePath` within 20 ticks of the last one (or while the mob cannot update its path,
    // below) only marks it delayed.
    due.retain(|&id| {
        let Some(m) = level.entities.mob_mut(id) else {
            return false;
        };
        if time - m.nav.time_last_recompute > 20 {
            return m.nav.target_pos.is_some();
        }
        m.nav.has_delayed_recomputation = true;
        false
    });
    if due.is_empty() {
        return;
    }
    crate::level::mob_env::with_mob_env(level, |level, ents, env, cx| {
        cx.path_budget = u64::MAX;
        for id in due {
            let mut t = Tick {
                level,
                ents: &mut *ents,
                env: &mut *env,
                cx: &mut *cx,
                id,
            };
            let Some(target) = t.mob_ref().nav.target_pos else {
                continue;
            };
            // A mob that cannot update its path now (a ground mob in the air) delays it too.
            if !can_update_path(&t) {
                t.mob().nav.has_delayed_recomputation = true;
                continue;
            }
            let reach = t.mob_ref().nav.reach_range;
            t.mob().nav.path = None;
            let path = create_path_to_here(&mut t, target, reach, Want::Inline).path();
            set_path(&mut t, path);
            let nav = &mut t.mob().nav;
            nav.time_last_recompute = time;
            nav.has_delayed_recomputation = false;
        }
    });
}

#[cfg(test)]
mod tests;
