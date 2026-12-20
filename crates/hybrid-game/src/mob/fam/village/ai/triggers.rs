//! Stop and one-shot behaviours of villagers: doors, points of interest, homes and play.

use super::super::villager::{self as v, profession, vs, vs_mut};
use super::{
    Acquire, Behavior, SPEED, can_see_sky, close_doors, closer_than_block, closer_to_center,
    global_pos, here, home_candidates, is_mob_door, is_open, is_village, is_villager, manhattan,
    memory_poi, no_blocks_above, other_global, path_nodes, prof, remember_door, same_dimension,
    section_closest_to_village, sections_to_village, set_door, set_held, villager_brain_has,
};
use crate::item::{EquipmentSlot, ItemStack};
use crate::mob::brain::behavior::{self as bh};
use crate::mob::brain::{
    Activity, MemValue, MemoryType as M, Tracker, WalkTarget, brain, brain_ref, sensing,
};
use crate::mob::{Kind, Tick, WorldAction, randompos};
use crate::poi::{Occupancy, PoiType};
use hybrid_base::BlockPos;
use hybrid_base::random::RandomSource;
use hybrid_data::block::property::OCCUPIED;
use hybrid_data::names;
use hybrid_world::entity::EntityId;

pub fn behavior_stop(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) {
    match b {
        Behavior::FollowTradingPlayer => {
            let br = brain(t);
            br.erase(M::WalkTarget);
            br.erase(M::LookTarget);
        }
        Behavior::GoToPotentialJobSite => {
            if let Some(g) = global_pos(t, M::PotentialJobSite)
                && same_dimension(t, &g)
                && t.ents.poi.exists(g.pos, |_| true)
            {
                t.ents.poi.release(g.pos);
            }
            brain(t).erase(M::PotentialJobSite);
        }
        Behavior::HarvestFarmland {
            next_ok, worked, ..
        } => {
            let br = brain(t);
            br.erase(M::LookTarget);
            br.erase(M::WalkTarget);
            *worked = 0;
            *next_ok = now + 40;
        }
        Behavior::UseBonemeal { last_session, .. } => {
            t.mob()
                .equipment
                .set(EquipmentSlot::MainHand, ItemStack::EMPTY);
            t.core_mut().mark_data_dirty();
            *last_session = t.mob_ref().tick_count;
        }
        Behavior::ShowTrades { .. } => {
            brain(t).erase(M::InteractionTarget);
            set_held(t, ItemStack::EMPTY, 0.085);
            vs_mut(t.mob()).shown_player_stack = None;
        }
        Behavior::GiveGift { until_next, .. } => {
            *until_next = 600 + t.env.random.next_int_bounded(6001);
            let br = brain(t);
            br.erase(M::InteractionTarget);
            br.erase(M::WalkTarget);
            br.erase(M::LookTarget);
        }
        Behavior::JumpOnBed {
            bed,
            time_to_reach,
            jumps,
            cooldown,
        } => {
            *bed = None;
            *time_to_reach = 0;
            *jumps = 0;
            *cooldown = 0;
        }
        Behavior::SleepInBed { next_ok } => {
            if v::is_sleeping(t.mob_ref()) {
                v::stop_sleeping(t);
                *next_ok = now + 40;
            }
        }
        Behavior::TradeWithVillager => brain(t).erase(M::InteractionTarget),
        Behavior::MakeLove { .. } => brain(t).erase(M::BreedTarget),
        Behavior::Celebrate => v::update_activity_from_schedule(t),
        _ => {}
    }
}

// --- One shots ---------------------------------------------------------------------------------

pub fn behavior_trigger(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) -> bool {
    match b {
        Behavior::Door {
            last_node,
            cooldown,
        } => door(t, last_node, cooldown),
        Behavior::WakeUp => {
            if !brain_ref(t).is_active(Activity::Rest) && v::is_sleeping(t.mob_ref()) {
                v::stop_sleeping(t);
                true
            } else {
                false
            }
        }
        Behavior::ReactToBell => {
            let pos = t.block_pos();
            if t.ents.raids.raid_at(pos).is_none() {
                brain(t).set_active_activity_if_possible(Activity::Hide);
            }
            true
        }
        Behavior::SetRaidStatus => {
            if t.env.random.next_int_bounded(20) != 0 {
                return false;
            }
            let pos = t.block_pos();
            let status = t
                .ents
                .raids
                .raid_at(pos)
                .map(|r| r.has_first_wave_spawned() && !r.is_between_waves());
            if let Some(fighting) = status {
                let a = if fighting {
                    Activity::Raid
                } else {
                    Activity::PreRaid
                };
                let br = brain(t);
                br.set_default_activity(a);
                br.set_active_activity_if_possible(a);
            }
            true
        }
        Behavior::ValidatePoi { memory } => validate_poi(t, *memory),
        Behavior::PoiCompetitorScan => super::super::poi_scan::poi_competitor_scan(t),
        Behavior::AcquirePoi { which, next_start } => acquire_poi(t, *which, next_start, now),
        Behavior::YieldJobSite => yield_job_site(t),
        Behavior::AssignProfession => {
            let Some(g) = global_pos(t, M::PotentialJobSite) else {
                return false;
            };
            if !closer_to_center(g.pos, t.pos(), 2.0) {
                return false;
            }
            let br = brain(t);
            br.erase(M::PotentialJobSite);
            br.set(M::JobSite, MemValue::GlobalPos(g.clone()));
            let me = t.id;
            v::entity_event(t, me, 14);
            if prof(t) != profession::NONE {
                return true;
            }
            if same_dimension(t, &g)
                && let Some(p) = t
                    .ents
                    .poi
                    .get_type(g.pos)
                    .and_then(v::profession_of_job_site)
            {
                v::set_profession(t.mob(), p);
                t.core_mut().mark_data_dirty();
                v::refresh_brain(t);
            }
            true
        }
        Behavior::ResetProfession => {
            let vv = vs(t.mob_ref());
            let firable = vv.profession != profession::NONE && vv.profession != profession::NITWIT;
            if firable
                && super::super::state(t.mob_ref()).merchant.villager_xp == 0
                && vv.level <= 1
            {
                v::set_profession(t.mob(), profession::NONE);
                t.core_mut().mark_data_dirty();
                v::refresh_brain(t);
                true
            } else {
                false
            }
        }
        Behavior::StrollToPoiList { next_ok } => {
            let list = match brain_ref(t).get(M::SecondaryJobSite) {
                Some(MemValue::GlobalPositions(l)) => l.clone(),
                _ => return false,
            };
            let Some(stay) = global_pos(t, M::JobSite) else {
                return false;
            };
            if list.is_empty() {
                return false;
            }
            let i = t.env.random.next_int_bounded(list.len() as i32);
            let target = &list[usize::try_from(i).unwrap_or(0)];
            if !same_dimension(t, target) || !closer_to_center(stay.pos, t.pos(), 6.0) {
                return false;
            }
            if now > *next_ok {
                brain(t).set(
                    M::WalkTarget,
                    MemValue::Walk(WalkTarget::block(target.pos, SPEED, 1)),
                );
                *next_ok = now + 100;
            }
            true
        }
        Behavior::WalkToMemory {
            memory,
            speed,
            close,
            too_far,
            too_long,
        } => walk_to_memory_trigger(t, *memory, *speed, *close, *too_far, *too_long, now),
        Behavior::UpdateSchedule => {
            v::update_activity_from_schedule(t);
            true
        }
        Behavior::PlayTag => play_tag(t),
        _ => trigger_stroll_and_village(t, b, now),
    }
}

/// `behavior_trigger` continued: strolling, homes, shelter, villages and the bell meeting.
#[inline]
fn trigger_stroll_and_village(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) -> bool {
    match b {
        Behavior::VillageStroll { speed, xz, y } => {
            let pos = t.block_pos();
            let land = if is_village(t, pos) {
                randompos::land_pos(t, *xz, *y)
            } else {
                let section = pos.section();
                let best = section_closest_to_village(t, section, 2);
                if best == section {
                    randompos::land_pos(t, *xz, *y)
                } else {
                    let c = best.origin().offset(8, 8, 8);
                    randompos::default_pos_towards(
                        t,
                        *xz,
                        *y,
                        randompos::bottom_center(c),
                        randompos::half_pi(),
                    )
                }
            };
            brain(t).set_opt(
                M::WalkTarget,
                land.map(|p| MemValue::Walk(WalkTarget::at(p, *speed, 0))),
            );
            true
        }
        Behavior::ClosestHome => closest_home(t),
        Behavior::InsideBrownian => {
            let pos = t.block_pos();
            if can_see_sky(t, pos) {
                return false;
            }
            let mut list = Vec::with_capacity(27);
            // `BlockPos.betweenClosedStream`: x fastest, then y, then z.
            for z in -1..=1 {
                for y in -1..=1 {
                    for x in -1..=1 {
                        list.push(pos.offset(x, y, z));
                    }
                }
            }
            // `Collections.shuffle(list)`: a random of its own, not the mob's.
            let mut own = hybrid_base::random::LegacyRandom::new(
                crate::seeds::new_shuffle_seed(&t.level.seeds),
            );
            crate::poi::shuffle(&mut list, &mut own);
            let dims = t.core().dims();
            let mut scratch = Vec::new();
            let found = list.into_iter().find(|&p| {
                !can_see_sky(t, p)
                    && t.level.is_loaded(p)
                    && stand_on(t, p)
                    && crate::mob::physics::no_collision(
                        &t.level.view(),
                        &dims.bounding_box(t.pos()),
                        &mut scratch,
                    )
            });
            if let Some(p) = found {
                brain(t).set(
                    M::WalkTarget,
                    MemValue::Walk(WalkTarget::block(p, SPEED, 0)),
                );
            }
            true
        }
        Behavior::ClosestVillage => {
            let pos = t.block_pos();
            if is_village(t, pos) {
                return false;
            }
            let current = sections_to_village(t, pos);
            let mut target = None;
            for _ in 0..5 {
                let land = randompos::land_pos_weighted(t, 15, 7, |t, p| {
                    -f64::from(sections_to_village(t, p))
                });
                if let Some(l) = land {
                    let d = sections_to_village(t, BlockPos::containing(l.x, l.y, l.z));
                    if d < current {
                        target = Some(l);
                        break;
                    }
                    if d == current {
                        target = Some(l);
                    }
                }
            }
            if let Some(l) = target {
                brain(t).set(M::WalkTarget, MemValue::Walk(WalkTarget::at(l, SPEED, 4)));
            }
            true
        }
        Behavior::SocializeAtBell => {
            let Some(meeting) = global_pos(t, M::MeetingPoint) else {
                return false;
            };
            if t.env.random.next_int_bounded(100) != 0
                || !same_dimension(t, &meeting)
                || !closer_to_center(meeting.pos, t.pos(), 4.0)
                || sensing::visible_find_closest(t, is_villager).is_none()
            {
                return false;
            }
            if let Some(other) = sensing::visible_find_closest(t, |t, id| {
                is_villager(t, id) && bh::dist_sqr(t, id) <= 32.0
            }) {
                let br = brain(t);
                br.set(M::InteractionTarget, MemValue::Entity(other));
                br.set(M::LookTarget, MemValue::Look(Tracker::entity(other, true)));
                br.set(
                    M::WalkTarget,
                    MemValue::Walk(WalkTarget::entity(other, 0.3, 1)),
                );
            }
            true
        }
        _ => trigger_panic_and_hiding(t, b, now),
    }
}

/// `behavior_trigger` continued: calming down, ringing the bell, open sky and hiding places.
#[inline]
fn trigger_panic_and_hiding(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) -> bool {
    match b {
        Behavior::CalmDown => {
            let hurt_by_near = brain_ref(t)
                .entity(M::HurtByEntity)
                .is_some_and(|e| bh::dist_sqr(t, e) <= 36.0);
            let scared =
                brain_ref(t).has(M::HurtBy) || brain_ref(t).has(M::NearestHostile) || hurt_by_near;
            if !scared {
                let br = brain(t);
                br.erase(M::HurtBy);
                br.erase(M::HurtByEntity);
                v::update_activity_from_schedule(t);
            }
            true
        }
        Behavior::RingBell => {
            if t.env.random.next_float() <= 0.95 {
                return false;
            }
            if let Some(g) = global_pos(t, M::MeetingPoint)
                && closer_than_block(g.pos, t.block_pos(), 3.0)
                && t.level.block(g.pos).block().name() == names::block::BELL
            {
                let id = t.id;
                t.cx.actions.push(WorldAction::RingBell(g.pos, Some(id)));
            }
            true
        }
        Behavior::SkySeeingSpot { speed } => {
            let pos = t.block_pos();
            if can_see_sky(t, pos) {
                return false;
            }
            for _ in 0..10 {
                let r = &mut t.mob().random;
                let p = pos.offset(
                    r.next_int_bounded(20) - 10,
                    r.next_int_bounded(6) - 3,
                    r.next_int_bounded(20) - 10,
                );
                if no_blocks_above(t, p) {
                    brain(t).set(
                        M::WalkTarget,
                        MemValue::Walk(WalkTarget::at(randompos::bottom_center(p), *speed, 0)),
                    );
                    break;
                }
            }
            true
        }
        Behavior::LocateHiding {
            radius,
            speed,
            close,
        } => {
            let pos = t.block_pos();
            let me = t.pos();
            let close_d = f64::from(*close);
            let near = t
                .ents
                .poi
                .find(
                    |ty| ty == PoiType::Home,
                    |_| true,
                    pos,
                    *close + 1,
                    Occupancy::Any,
                )
                .filter(|p| closer_to_center(*p, me, close_d));
            let found = near
                .or_else(|| {
                    let mut r = std::mem::replace(
                        &mut t.mob().random,
                        hybrid_base::random::LegacyRandom::new(0),
                    );
                    let p = t.ents.poi.get_random(
                        |ty| ty == PoiType::Home,
                        |_| true,
                        Occupancy::Any,
                        pos,
                        *radius,
                        &mut r,
                    );
                    t.mob().random = r;
                    p
                })
                .or_else(|| global_pos(t, M::Home).map(|g| g.pos));
            if let Some(p) = found {
                let g = here(t, p);
                let br = brain(t);
                br.erase(M::Path);
                br.erase(M::LookTarget);
                br.erase(M::BreedTarget);
                br.erase(M::InteractionTarget);
                br.set(M::HidingPlace, MemValue::GlobalPos(g));
                if !closer_to_center(p, me, close_d) {
                    br.set(
                        M::WalkTarget,
                        MemValue::Walk(WalkTarget::block(p, *speed, *close)),
                    );
                }
            }
            true
        }
        _ => trigger_raid_and_breed(t, b, now),
    }
}

/// `behavior_trigger` continued: raid reset, hidden state and breeding.
#[inline]
fn trigger_raid_and_breed(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) -> bool {
    match b {
        Behavior::ResetRaidStatus => {
            if t.env.random.next_int_bounded(20) != 0 {
                return false;
            }
            let pos = t.block_pos();
            let over = t
                .ents
                .raids
                .raid_at(pos)
                .is_none_or(|r| r.is_stopped() || r.is_loss());
            if over {
                brain(t).set_default_activity(Activity::Idle);
                v::update_activity_from_schedule(t);
            }
            true
        }
        Behavior::HiddenState { stay_ticks, close } => {
            let Some(heard) = brain_ref(t).long(M::HeardBellTime) else {
                return false;
            };
            let Some(hide) = global_pos(t, M::HidingPlace) else {
                return false;
            };
            let timed_out = heard + 300 <= now;
            let hidden = vs(t.mob_ref()).ticks_hidden;
            if hidden <= *stay_ticks && !timed_out {
                if closer_than_block(hide.pos, t.block_pos(), f64::from(*close)) {
                    vs_mut(t.mob()).ticks_hidden += 1;
                }
            } else {
                let br = brain(t);
                br.erase(M::HeardBellTime);
                br.erase(M::HidingPlace);
                v::update_activity_from_schedule(t);
                vs_mut(t.mob()).ticks_hidden = 0;
            }
            true
        }
        Behavior::InteractBreed => {
            if !v::can_breed(t.mob_ref()) {
                return false;
            }
            let valid = |t: &Tick<'_, '_>, id: EntityId| {
                is_villager(t, id) && t.ents.mob(id).is_some_and(v::can_breed)
            };
            if sensing::visible_find_closest(t, valid).is_none() {
                return false;
            }
            if let Some(id) = sensing::visible_find_closest(t, |t, id| {
                bh::dist_sqr(t, id) <= 64.0 && valid(t, id)
            }) {
                let br = brain(t);
                br.set(M::BreedTarget, MemValue::Entity(id));
                br.set(M::LookTarget, MemValue::Look(Tracker::entity(id, true)));
                br.set(
                    M::WalkTarget,
                    MemValue::Walk(WalkTarget::entity(id, SPEED, 2)),
                );
            }
            true
        }
        _ => false,
    }
}

/// `loadedAndEntityCanStandOn(pos, entity)`.
fn stand_on(t: &Tick<'_, '_>, pos: BlockPos) -> bool {
    let state = t.level.block(pos);
    hybrid_block::is_face_sturdy(
        state,
        hybrid_base::Direction::Up,
        hybrid_block::SupportType::Full,
    )
}

/// `InteractWithDoor`.
pub(crate) fn door(
    t: &mut Tick<'_, '_>,
    last_node: &mut Option<BlockPos>,
    cooldown: &mut i32,
) -> bool {
    let Some((prev, next)) = path_nodes(t, t.id) else {
        return false;
    };
    if *last_node == Some(next) {
        *cooldown = 20;
    } else {
        *cooldown -= 1;
        if *cooldown > 0 {
            return false;
        }
    }
    *last_node = Some(next);
    let state = t.level.block(prev);
    if is_mob_door(t.level.game_data(), state) {
        if !is_open(state) {
            set_door(t, prev, true);
        }
        remember_door(t, prev);
    }
    let state = t.level.block(next);
    if is_mob_door(t.level.game_data(), state) && !is_open(state) {
        set_door(t, next, true);
        remember_door(t, next);
    }
    if brain_ref(t).has(M::DoorsToClose) {
        close_doors(t, Some(prev), Some(next));
    }
    true
}

/// `ValidateNearbyPoi`.
fn validate_poi(t: &mut Tick<'_, '_>, memory: M) -> bool {
    let Some(g) = global_pos(t, memory) else {
        return false;
    };
    if !same_dimension(t, &g) || !closer_to_center(g.pos, t.pos(), 16.0) {
        return false;
    }
    let pos = g.pos;
    let exists = t
        .ents
        .poi
        .get_type(pos)
        .is_some_and(|ty| memory_poi(t, memory, ty));
    if !exists {
        brain(t).erase(memory);
        return true;
    }
    let state = t.level.block(pos);
    let occupied = v::is_villager_bed(t.level.game_data(), state)
        && state.flag(OCCUPIED)
        && !v::is_sleeping(t.mob_ref());
    if occupied {
        brain(t).erase(memory);
        // `bedIsOccupiedByVillager`: a sleeping villager in the bed's block.
        let area = hybrid_base::Aabb::new(
            f64::from(pos.x),
            f64::from(pos.y),
            f64::from(pos.z),
            f64::from(pos.x + 1),
            f64::from(pos.y + 1),
            f64::from(pos.z + 1),
        );
        let mut by_villager = false;
        let ents = &*t.ents;
        ents.store.for_each_in(&area, false, |id| {
            if ents
                .mob(id)
                .is_some_and(|m| m.kind == Kind::Villager && v::is_sleeping(m))
            {
                by_villager = true;
            }
        });
        if !by_villager {
            t.ents.poi.release(pos);
        }
    }
    true
}

/// `AcquirePoi` checks the five closest candidates' blocks before pathfinding. Bring just
/// those beds into the live POI manager while the level can still load chunks. The brain
/// owns all retry updates, random draws and claims.
pub fn prepare_villager_beds(
    level: &mut crate::state::Level,
    ents: &mut crate::state::Entities,
    id: EntityId,
    now: i64,
) {
    let Some(m) = ents.mob(id) else { return };
    let Some(brain) = m.brain.as_deref() else {
        return;
    };
    if brain.has(M::Home)
        || m.no_ai
        || !m.is_alive()
        || !ents.aware(id)
        || ents.npc_without_ai(id)
        || !brain.nodes.iter().any(|node| {
            matches!(
                node.behavior,
                bh::Behavior::Fam(bh::FamBehavior::Village(Behavior::AcquirePoi {
                    which: Acquire::Home, next_start,
                })) if next_start != 0 && next_start <= now
            )
        })
    {
        return;
    }
    let Some(pos) = ents.store.get(id).map(|e| e.pos()) else {
        return;
    };
    let center = BlockPos::containing(pos.x, pos.y, pos.z);
    let c = center.chunk();
    if (c.z - 3..=c.z + 3).all(|z| {
        (c.x - 3..=c.x + 3).all(|x| ents.poi.is_loaded(hybrid_base::ChunkPos::new(x, z)))
    }) {
        return;
    }
    let records = ents.poi.available_beds(&level.chunks, center);
    let cache = &vs(m).acquire_cache[Acquire::Home as usize];
    let picked = closest_pois(records, center, |pos| {
        !cache
            .iter()
            .any(|&(p, r)| p == pos && now - r.previous < 400 && now < r.next)
    });
    for (_, bed) in picked {
        let chunk = bed.chunk();
        if !ents.poi.is_loaded(chunk) {
            std::mem::swap(&mut *level.entities, ents);
            level.load_chunk(chunk);
            if level.is_loaded(bed) {
                level.load_poi(chunk);
            }
            std::mem::swap(&mut *level.entities, ents);
        }
    }
}

/// `findAllClosestFirstWithType(...).limit(5)` tests the cache in stream order, before
/// the stable sort and the limit.
fn closest_pois(
    records: Vec<crate::poi::PoiRecord>,
    center: BlockPos,
    mut pass: impl FnMut(BlockPos) -> bool,
) -> Vec<(PoiType, BlockPos)> {
    let mut picked: Vec<_> = records
        .into_iter()
        .filter(|r| pass(r.pos))
        .map(|r| (r.ty, r.pos))
        .collect();
    picked.sort_by(|a, b| a.1.dist_sqr(center).total_cmp(&b.1.dist_sqr(center)));
    picked.truncate(5);
    picked
}

/// `AcquirePoi`'s one shot.
fn acquire_poi(t: &mut Tick<'_, '_>, which: Acquire, next_start: &mut i64, now: i64) -> bool {
    let only_adult = matches!(which, Acquire::Job | Acquire::Meeting);
    if only_adult && t.mob_ref().baby {
        return false;
    }
    let game_time = t.game_time();
    if *next_start == 0 {
        *next_start = game_time + i64::from(t.env.random.next_int_bounded(20));
        return false;
    }
    if game_time < *next_start {
        return false;
    }
    *next_start = now + 20 + i64::from(t.env.random.next_int_bounded(20));
    let slot = which as usize;
    vs_mut(t.mob()).acquire_cache[slot].retain(|(_, r)| now - r.previous < 400);
    let p = prof(t);
    let pred = move |ty: PoiType| match which {
        Acquire::Job => v::acquirable_job_site(p, ty),
        Acquire::Home => ty == PoiType::Home,
        Acquire::Meeting => ty == PoiType::Meeting,
    };
    let center = t.block_pos();
    let records = if which == Acquire::Home {
        t.ents.poi.available_beds(&t.level.chunks, center)
    } else {
        t.ents.poi.in_range(pred, center, 48, Occupancy::HasSpace)
    };
    let Some(m) = t.ents.mob_mut(t.id) else {
        return false;
    };
    let cache = &mut vs_mut(m).acquire_cache[slot];
    let mut picked = closest_pois(records, center, |pos| {
        let Some((_, marker)) = cache.iter_mut().find(|(p, _)| *p == pos) else {
            return true;
        };
        if now < marker.next {
            return false;
        }
        marker.mark(t.env.random, now);
        true
    });
    if which == Acquire::Home {
        picked.retain(|&(_, pos)| {
            if !t.ents.poi.is_loaded(pos.chunk()) {
                return false;
            }
            let s = t.level.block(pos);
            v::is_villager_bed(t.level.game_data(), s) && !s.flag(OCCUPIED)
        });
    }
    let reach = picked
        .iter()
        .map(|&(ty, _)| ty.valid_range())
        .fold(1, i32::max);
    let targets: Vec<BlockPos> = picked.iter().map(|&(_, p)| p).collect();
    let path = if targets.is_empty() {
        None
    } else {
        crate::mob::nav::create_path_to_any(t, &targets, reach)
    };
    match path.filter(|p| p.reached) {
        Some(path) => {
            let target = path.target;
            if t.ents.poi.get_type(target).is_some() {
                t.ents.poi.take(pred, |_, p| p == target, target, 1);
                let g = here(t, target);
                let memory = match which {
                    Acquire::Job => M::PotentialJobSite,
                    Acquire::Home => M::Home,
                    Acquire::Meeting => M::MeetingPoint,
                };
                brain(t).set(memory, MemValue::GlobalPos(g));
                if which != Acquire::Job {
                    let me = t.id;
                    v::entity_event(t, me, 14);
                }
                vs_mut(t.mob()).acquire_cache[slot].clear();
            }
        }
        None => {
            for (_, pos) in picked {
                if vs(t.mob_ref()).acquire_cache[slot]
                    .iter()
                    .any(|(p, _)| *p == pos)
                {
                    continue;
                }
                let r = super::super::villager::Retry::new(t.env.random, now);
                vs_mut(t.mob()).acquire_cache[slot].push((pos, r));
            }
        }
    }
    true
}

/// `YieldJobSite`.
fn yield_job_site(t: &mut Tick<'_, '_>) -> bool {
    if t.mob_ref().baby || prof(t) != profession::NONE {
        return false;
    }
    let Some(g) = global_pos(t, M::PotentialJobSite) else {
        return false;
    };
    let pos = g.pos;
    let Some(ty) = t.ents.poi.get_type(pos) else {
        return true;
    };
    let nearby: Vec<EntityId> = brain_ref(t).entities(M::NearestLivingEntities).to_vec();
    for id in nearby {
        if id == t.id || !is_villager(t, id) || !bh::is_alive(t, id) {
            continue;
        }
        if villager_brain_has(t, id, M::PotentialJobSite) {
            continue;
        }
        let their_prof = t
            .ents
            .mob(id)
            .map_or(profession::NONE, |m| vs(m).profession);
        if !v::held_job_site(their_prof, ty) {
            continue;
        }
        let wants = match other_global(t, id, M::JobSite) {
            Some(j) => j.pos == pos,
            None => can_reach_as(t, id, pos, ty.valid_range()),
        };
        if !wants {
            continue;
        }
        let br = brain(t);
        br.erase(M::WalkTarget);
        br.erase(M::LookTarget);
        br.erase(M::PotentialJobSite);
        if !villager_brain_has(t, id, M::JobSite) {
            let g = here(t, pos);
            if let Some(b) = t.ents.mob_mut(id).and_then(|m| m.brain.as_deref_mut()) {
                let target = Tracker::block(pos);
                b.set(M::LookTarget, MemValue::Look(target));
                b.set(
                    M::WalkTarget,
                    MemValue::Walk(WalkTarget {
                        target,
                        speed: SPEED,
                        close_enough: 1,
                    }),
                );
                b.set(M::PotentialJobSite, MemValue::GlobalPos(g));
            }
        }
        break;
    }
    true
}

/// `canReachPos` of another villager: its own path search.
fn can_reach_as(t: &mut Tick<'_, '_>, other: EntityId, pos: BlockPos, reach: i32) -> bool {
    let mut o = Tick {
        level: t.level,
        ents: &mut *t.ents,
        env: &mut *t.env,
        cx: &mut *t.cx,
        id: other,
    };
    crate::mob::nav::create_path_to(&mut o, pos, reach).is_some_and(|p| p.reached)
}

/// `SetWalkTargetFromBlockMemory`.
fn walk_to_memory_trigger(
    t: &mut Tick<'_, '_>,
    memory: M,
    speed: f32,
    close: i32,
    too_far: i32,
    too_long: i64,
    now: i64,
) -> bool {
    let Some(g) = global_pos(t, memory) else {
        return false;
    };
    let cant = brain_ref(t).long(M::CantReachWalkTargetSince);
    let give_up = |t: &mut Tick<'_, '_>| {
        v::release_poi(t, memory);
        let br = brain(t);
        br.erase(memory);
        br.set(M::CantReachWalkTargetSince, MemValue::Long(now));
    };
    if !same_dimension(t, &g) || cant.is_some_and(|c| t.game_time() - c > too_long) {
        give_up(t);
        return true;
    }
    let me = t.block_pos();
    if manhattan(g.pos, me) > too_far {
        let mut tries = 0;
        loop {
            let towards = randompos::default_pos_towards(
                t,
                15,
                7,
                randompos::bottom_center(g.pos),
                randompos::half_pi(),
            );
            if let Some(p) = towards
                && manhattan(BlockPos::containing(p.x, p.y, p.z), me) <= too_far
            {
                brain(t).set(
                    M::WalkTarget,
                    MemValue::Walk(WalkTarget::at(p, speed, close)),
                );
                break;
            }
            tries += 1;
            if tries == 1000 {
                give_up(t);
                return true;
            }
        }
    } else if manhattan(g.pos, me) > close {
        brain(t).set(
            M::WalkTarget,
            MemValue::Walk(WalkTarget::block(g.pos, speed, close)),
        );
    }
    true
}

/// `PlayTagWithOtherKids`.
fn play_tag(t: &mut Tick<'_, '_>) -> bool {
    if t.env.random.next_int_bounded(10) != 0 {
        return false;
    }
    let friends: Vec<EntityId> = brain_ref(t).entities(M::VisibleVillagerBabies).to_vec();
    let me = t.id;
    let chased_by = |t: &Tick<'_, '_>, id: EntityId| {
        t.ents
            .mob(id)
            .and_then(|m| m.brain.as_deref())
            .and_then(|b| b.entity(M::InteractionTarget))
    };
    if friends.iter().any(|&f| chased_by(t, f) == Some(me)) {
        for _ in 0..10 {
            if let Some(p) = randompos::land_pos(t, 20, 8)
                && is_village(t, BlockPos::containing(p.x, p.y, p.z))
            {
                brain(t).set(M::WalkTarget, MemValue::Walk(WalkTarget::at(p, 0.6, 0)));
                break;
            }
        }
        return true;
    }
    // `findSomeoneBeingChased`: the kid with the fewest chasers (1 to 5).
    let mut counts: Vec<(EntityId, i32)> = Vec::new();
    for &f in &friends {
        if let Some(target) = chased_by(t, f) {
            match counts.iter_mut().find(|(e, _)| *e == target) {
                Some((_, c)) => *c += 1,
                None => counts.push((target, 1)),
            }
        }
    }
    counts.sort_by_key(|&(_, c)| c);
    let target = counts
        .into_iter()
        .find(|&(_, c)| c > 0 && c <= 5)
        .map(|(e, _)| e)
        .or_else(|| friends.first().copied());
    if let Some(kid) = target {
        let br = brain(t);
        br.set(M::InteractionTarget, MemValue::Entity(kid));
        br.set(M::LookTarget, MemValue::Look(Tracker::entity(kid, true)));
        br.set(
            M::WalkTarget,
            MemValue::Walk(WalkTarget::entity(kid, 0.6, 1)),
        );
    }
    true
}

/// `SetClosestHomeAsWalkTarget`.
fn closest_home(t: &mut Tick<'_, '_>) -> bool {
    let now = t.game_time();
    if now - vs(t.mob_ref()).home_last_update < 20 {
        return false;
    }
    let center = t.block_pos();
    let closest = t.ents.poi.find_closest(
        |ty| ty == PoiType::Home,
        |_| true,
        center,
        48,
        Occupancy::Any,
    );
    if closest.is_none_or(|c| c.dist_sqr(center) <= 4.0) {
        return false;
    }
    let last = now + i64::from(t.env.random.next_int_bounded(20));
    vs_mut(t.mob()).home_last_update = last;
    let (candidates, tried) = home_candidates(t, false, last);
    let reach = candidates
        .iter()
        .map(|&(ty, _)| ty.valid_range())
        .fold(1, i32::max);
    let positions: Vec<BlockPos> = candidates.iter().map(|&(_, p)| p).collect();
    let path = crate::mob::nav::create_path_to_any(t, &positions, reach);
    match path.filter(|p| p.reached) {
        Some(p) => {
            if t.ents.poi.get_type(p.target).is_some() {
                brain(t).set(
                    M::WalkTarget,
                    MemValue::Walk(WalkTarget::block(p.target, SPEED, 1)),
                );
            }
        }
        None => {
            if tried < 5 {
                vs_mut(t.mob()).home_cache.retain(|&(_, at)| at >= last);
            }
        }
    }
    true
}
