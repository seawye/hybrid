//! `PoiCompetitorScan`: the villagers sharing a job site keep it for the one with the most
//! experience.

use hybrid_world::entity::EntityId;

use super::ai::global_pos;
use super::villager::{self as v, vs};
use crate::mob::brain::{MemValue, MemoryType as M, brain_ref};
use crate::mob::{Kind, Tick};

/// `PoiCompetitorScan` (the trigger of the behaviour): always runs once the mob has a job site.
pub(super) fn poi_competitor_scan(t: &mut Tick<'_, '_>) -> bool {
    let Some(job) = global_pos(t, M::JobSite) else {
        return false;
    };
    let Some(ty) = t.ents.poi.get_type(job.pos) else {
        return true;
    };
    let nearby: Vec<EntityId> = brain_ref(t).entities(M::NearestLivingEntities).to_vec();
    prefetch(t, &nearby);
    let mut winner = t.id;
    for id in nearby {
        if id == t.id {
            continue;
        }
        // A living villager with the same job site whose profession holds it.
        let competes = t.ents.mob(id).is_some_and(|m| {
            m.kind == Kind::Villager
                && m.is_alive()
                && matches!(
                    m.brain.as_deref().and_then(|b| b.get(M::JobSite)),
                    Some(MemValue::GlobalPos(g))
                        if g.pos == job.pos && g.dimension == job.dimension
                )
                && v::held_job_site(vs(m).profession, ty)
        });
        if !competes {
            continue;
        }
        let xp = |e: EntityId| {
            t.ents
                .mob(e)
                .map_or(0, |m| super::state(m).merchant.villager_xp)
        };
        let (win, lose) = if xp(winner) > xp(id) {
            (winner, id)
        } else {
            (id, winner)
        };
        if let Some(b) = t.ents.mob_mut(lose).and_then(|m| m.brain.as_deref_mut()) {
            b.erase(M::JobSite);
        }
        winner = win;
    }
    true
}

/// Fetches what the scan reads of the neighbours ahead, in passes along the pointers (their
/// mob data, their brains, their job site memories): the scan then no longer waits for one
/// cache miss after the other (#592). Only hints: nothing changes.
fn prefetch(t: &Tick<'_, '_>, ids: &[EntityId]) {
    use hybrid_base::prefetch::{lines, read};
    let mobs = || ids.iter().filter_map(|&id| t.ents.mob(id));
    for m in mobs() {
        read(&raw const m.kind);
        read(&raw const m.health);
        read(&raw const m.removed);
        read(&raw const m.brain);
    }
    for b in mobs().filter_map(|m| m.brain.as_deref()) {
        lines(b);
    }
    for b in mobs().filter_map(|m| m.brain.as_deref()) {
        b.prefetch_memory(M::JobSite);
    }
}
