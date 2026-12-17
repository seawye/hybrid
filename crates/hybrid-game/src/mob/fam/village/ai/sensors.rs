//! Villager sensors: hostiles, beds and home candidates.

use super::super::villager::{self as v, vs, vs_mut};
use super::{Sensor, kind_of};
use crate::mob::brain::behavior::{self as bh};
use crate::mob::brain::{GlobalPos, MemValue, MemoryType as M, brain, brain_ref, sensing};
use crate::mob::{Kind, Tick};
use crate::poi::{Occupancy, PoiType};
use hybrid_base::BlockPos;
use hybrid_base::random::RandomSource;

pub(super) fn sensor_fam(s: Sensor) -> crate::mob::brain::sensor::FamSensor {
    crate::mob::brain::sensor::FamSensor::Village(s)
}

// --- Sensors -------------------------------------------------------------------------------

pub fn sensor_scan_rate(s: Sensor) -> i32 {
    match s {
        Sensor::SecondaryPois => 40,
        Sensor::Golem => 200,
        _ => 20,
    }
}

pub fn sensor_requires(s: &Sensor) -> &'static [M] {
    match s {
        Sensor::Idle => &[],
        Sensor::NearestBed => &[M::NearestBed],
        Sensor::Hostiles => &[M::NearestHostile, M::NearestVisibleLivingEntities],
        Sensor::Babies => &[M::VisibleVillagerBabies],
        Sensor::SecondaryPois => &[M::SecondaryJobSite],
        Sensor::Golem => &[M::NearestLivingEntities, M::GolemDetectedRecently],
    }
}

/// `VillagerHostilesSensor.ACCEPTABLE_DISTANCE_FROM_HOSTILES`.
fn hostile_distance(kind: Kind) -> Option<f32> {
    Some(match kind {
        Kind::Drowned
        | Kind::Husk
        | Kind::Frostbite
        | Kind::Vex
        | Kind::Zombie
        | Kind::ZombieVillager => 8.0,
        Kind::Evoker | Kind::Illusioner | Kind::Ravager => 12.0,
        Kind::Pillager => 15.0,
        Kind::Vindicator | Kind::Zoglin => 10.0,
        _ => return None,
    })
}

pub fn sensor_tick(t: &mut Tick<'_, '_>, s: Sensor) {
    match s {
        Sensor::Idle => {}
        Sensor::NearestBed => nearest_bed(t),
        Sensor::Hostiles => {
            // `NearestVisibleLivingEntitySensor`: the closest visible matching one.
            let found = sensing::visible_find_closest(t, |t, id| {
                let Some(d) = t.ents.mob(id).and_then(|m| hostile_distance(m.kind)) else {
                    return false;
                };
                bh::dist_sqr(t, id) <= f64::from(d * d)
            });
            brain(t).set_opt(M::NearestHostile, found.map(MemValue::Entity));
        }
        Sensor::Babies => {
            let mut babies = Vec::new();
            sensing::visible_find_all(
                t,
                |t, id| {
                    t.ents
                        .mob(id)
                        .is_some_and(|m| m.kind == Kind::Villager && m.baby)
                },
                &mut babies,
            );
            brain(t).set(M::VisibleVillagerBabies, MemValue::Entities(babies));
        }
        Sensor::SecondaryPois => {
            let center = t.block_pos();
            let prof = vs(t.mob_ref()).profession;
            let dim: std::sync::Arc<str> = t.env.dimension.into();
            let mut sites = Vec::new();
            // A profession without a secondary POI finds none: its scan reads nothing.
            for x in (-4..=4).filter(|_| v::has_secondary_poi(prof)) {
                for y in -2..=2 {
                    for z in -4..=4 {
                        let p = center.offset(x, y, z);
                        if v::secondary_poi(prof, t.level.block(p)) {
                            sites.push(GlobalPos {
                                dimension: dim.clone(),
                                pos: p,
                            });
                        }
                    }
                }
            }
            if sites.is_empty() {
                brain(t).erase(M::SecondaryJobSite);
            } else {
                brain(t).set(M::SecondaryJobSite, MemValue::GlobalPositions(sites));
            }
        }
        Sensor::Golem => {
            let golem = brain_ref(t)
                .entities(M::NearestLivingEntities)
                .iter()
                .any(|&id| kind_of(t, id) == Some(Kind::IronGolem));
            if golem {
                v::golem_detected(t.mob());
            }
        }
    }
}

/// `NearestBedSensor.doTick`.
fn nearest_bed(t: &mut Tick<'_, '_>) {
    if !t.mob_ref().baby {
        return;
    }
    let now = t.game_time();
    let last = now + i64::from(t.env.random.next_int_bounded(20));
    {
        let vv = vs_mut(t.mob());
        vv.bed_tried = 0;
        vv.bed_last_update = last;
    }
    let (targets, _) = home_candidates(t, true, last);
    let reach = targets
        .iter()
        .map(|&(ty, _)| ty.valid_range())
        .fold(1, i32::max);
    let positions: Vec<BlockPos> = targets.iter().map(|&(_, p)| p).collect();
    let path = crate::mob::nav::create_path_to_any(t, &positions, reach);
    if let Some(p) = path.filter(|p| p.reached) {
        if t.ents.poi.get_type(p.target).is_some() {
            brain(t).set(M::NearestBed, MemValue::Pos(p.target));
        }
    } else if vs(t.mob_ref()).bed_tried < 5 {
        vs_mut(t.mob()).bed_cache.retain(|&(_, at)| at >= last);
    }
}

/// The beds `findAllWithType(HOME, cacheTest, pos, 48, ANY)` of the nearest bed sensor
/// (`sensor`) or `SetClosestHomeAsWalkTarget`, with their batch cache.
pub(super) fn home_candidates(
    t: &mut Tick<'_, '_>,
    sensor: bool,
    last: i64,
) -> (Vec<(PoiType, BlockPos)>, i32) {
    let center = t.block_pos();
    let records = t
        .ents
        .poi
        .in_range(|ty| ty == PoiType::Home, center, 48, Occupancy::Any);
    let vv = vs_mut(t.mob());
    let mut tried = if sensor { vv.bed_tried } else { 0 };
    let mut out = Vec::new();
    {
        let cache = if sensor {
            &mut vv.bed_cache
        } else {
            &mut vv.home_cache
        };
        for r in records {
            if cache.iter().any(|&(p, _)| p == r.pos) {
                continue;
            }
            tried += 1;
            if tried >= 5 {
                continue;
            }
            cache.push((r.pos, last + 40));
            out.push((r.ty, r.pos));
        }
    }
    if sensor {
        vv.bed_tried = tried;
    }
    (out, tried)
}

// --- Shape, duration, requirements ------------------------------------------------------------
