//! The villager brain (`VillagerGoalPackages`, the villager behaviours and sensors).
//!
//! Every package is built like Vanilla's (`getCorePackage`, `getWorkPackage`, …) from the
//! shared behaviours of [`crate::mob::brain::behavior`] and the villager behaviours here.
//! What a behaviour keeps between ticks that is not `Copy` (retry caches, the farmland list,
//! the shown trades) lives in the villager state ([`super::villager::Villager`]).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::{BlockPos, SectionPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_data::block::property::{AGE, OPEN};
use hybrid_data::item::ids as items;
use hybrid_data::names;
use hybrid_protocol::packets::play::clientbound::SoundSource;
use hybrid_world::entity::EntityId;

use super::villager::{self as v, profession, vs};
use crate::mob::brain::behavior::{self as bh, FamBehavior, Shape, Spec, present};
use crate::mob::brain::memory::MemoryStatus as S;

use crate::mob::brain::{
    Activity, ActivitySpec, BrainSpec, GlobalPos, MemValue, MemoryStatus, MemoryType as M,
    SensorKind, brain, brain_ref,
};
use crate::mob::spawn::Category;
use crate::mob::{Kind, Tick, WorldAction, randompos};
use crate::poi::PoiType;

mod checks;
mod running;
mod sensors;
mod triggers;
pub use checks::*;
pub use running::*;
pub use sensors::*;
pub use triggers::*;

const SPEED: f32 = 0.5;

pub use crate::state::mob::fam::village::ai::{Acquire, Behavior, Sensor};

fn spec(b: Behavior) -> Spec {
    Spec::fam(FamBehavior::Village(b))
}

// --- Look filters ----------------------------------------------------------------------------

fn kind_of(t: &Tick<'_, '_>, id: EntityId) -> Option<Kind> {
    t.ents.mob(id).map(|m| m.kind)
}

fn is_villager(t: &Tick<'_, '_>, id: EntityId) -> bool {
    kind_of(t, id) == Some(Kind::Villager)
}

fn is_cat(t: &Tick<'_, '_>, id: EntityId) -> bool {
    kind_of(t, id) == Some(Kind::Cat)
}

fn is_player(t: &Tick<'_, '_>, id: EntityId) -> bool {
    t.ents.player(id).is_some()
}

fn category(t: &Tick<'_, '_>, id: EntityId) -> Option<Category> {
    t.ents
        .look_candidate(id)
        .and_then(|(kind, _)| Category::of(kind))
}

fn is_creature(t: &Tick<'_, '_>, id: EntityId) -> bool {
    category(t, id) == Some(Category::Creature)
}
fn is_water_creature(t: &Tick<'_, '_>, id: EntityId) -> bool {
    category(t, id) == Some(Category::WaterCreature)
}
fn is_axolotls(t: &Tick<'_, '_>, id: EntityId) -> bool {
    category(t, id) == Some(Category::Axolotls)
}
fn is_underground_water(t: &Tick<'_, '_>, id: EntityId) -> bool {
    category(t, id) == Some(Category::UndergroundWaterCreature)
}
fn is_water_ambient(t: &Tick<'_, '_>, id: EntityId) -> bool {
    category(t, id) == Some(Category::WaterAmbient)
}
fn is_monster(t: &Tick<'_, '_>, id: EntityId) -> bool {
    category(t, id) == Some(Category::Monster)
}

/// `getFullLookBehavior`.
fn full_look() -> (i32, Spec) {
    (
        5,
        Spec::run_one(vec![
            (Spec::look_at_entity(Some(is_cat), 8.0), 8),
            (Spec::look_at_entity(Some(is_villager), 8.0), 2),
            (Spec::look_at_entity(Some(is_player), 8.0), 2),
            (Spec::look_at_entity(Some(is_creature), 8.0), 1),
            (Spec::look_at_entity(Some(is_water_creature), 8.0), 1),
            (Spec::look_at_entity(Some(is_axolotls), 8.0), 1),
            (Spec::look_at_entity(Some(is_underground_water), 8.0), 1),
            (Spec::look_at_entity(Some(is_water_ambient), 8.0), 1),
            (Spec::look_at_entity(Some(is_monster), 8.0), 1),
            (Spec::do_nothing(30, 60), 2),
        ]),
    )
}

/// `getMinimalLookBehavior`.
fn minimal_look() -> (i32, Spec) {
    (
        5,
        Spec::run_one(vec![
            (Spec::look_at_entity(Some(is_villager), 8.0), 2),
            (Spec::look_at_entity(Some(is_player), 8.0), 2),
            (Spec::do_nothing(30, 60), 8),
        ]),
    )
}

fn interact_with(filter: bh::EntityPred) -> Spec {
    Spec::of(bh::Behavior::InteractWith {
        filter,
        range: 8,
        memory: M::InteractionTarget,
        speed: SPEED,
        stop: 2,
    })
}

fn stroll(speed: f32) -> Spec {
    spec(Behavior::VillageStroll {
        speed,
        xz: 10,
        y: 7,
    })
}

fn walk_to_memory(memory: M, speed: f32, close: i32, too_far: i32, too_long: i64) -> Spec {
    spec(Behavior::WalkToMemory {
        memory,
        speed,
        close,
        too_far,
        too_long,
    })
}

fn give_gift() -> Spec {
    spec(Behavior::GiveGift {
        until_next: 600,
        given: false,
        since: 0,
    })
}

fn show_trades() -> Spec {
    spec(Behavior::ShowTrades {
        cycle: 0,
        index: 0,
        look_time: 0,
    })
}

fn set_look_and_interact() -> Spec {
    Spec::of(bh::Behavior::SetLookAndInteract {
        filter: is_player,
        range: 4,
    })
}

fn jump_on_bed() -> Spec {
    spec(Behavior::JumpOnBed {
        bed: None,
        time_to_reach: 0,
        jumps: 0,
        cooldown: 0,
    })
}

fn gate_exit(exit: &'static [M], inner: Spec) -> Spec {
    Spec::gate(&[], exit, false, true, vec![(inner, 1)])
}

/// `raidExistsAndActive`.
fn raid_active(t: &mut Tick<'_, '_>) -> bool {
    let pos = t.block_pos();
    t.ents
        .raids
        .raid_at(pos)
        .is_some_and(|r| r.is_active() && !r.is_victory() && !r.is_loss())
}

/// `raidExistsAndNotVictory` (true for a victory, like Vanilla's).
fn raid_victory(t: &mut Tick<'_, '_>) -> bool {
    let pos = t.block_pos();
    t.ents
        .raids
        .raid_at(pos)
        .is_some_and(crate::state::raid::Raid::is_victory)
}

/// `VillagerGoalPackages.getPlayPackage`.
fn play_package() -> ActivitySpec {
    ActivitySpec::with_priorities(
        Activity::Play,
        vec![
            (0, Spec::move_to_target_sink_for(80, 120)),
            full_look(),
            (5, spec(Behavior::PlayTag)),
            (
                5,
                Spec::run_one_if(
                    &[(M::VisibleVillagerBabies, S::ValueAbsent)],
                    vec![
                        (interact_with(is_villager), 2),
                        (interact_with(is_cat), 1),
                        (stroll(SPEED), 1),
                        (Spec::walk_to_look_target(SPEED, 2), 1),
                        (jump_on_bed(), 2),
                        (Spec::do_nothing(20, 40), 2),
                    ],
                ),
            ),
            (99, spec(Behavior::UpdateSchedule)),
        ],
    )
}

/// `VillagerGoalPackages.getWorkPackage`.
fn work_package(prof: u16) -> ActivitySpec {
    let farmer = prof == profession::FARMER;
    ActivitySpec::with_priorities(
        Activity::Work,
        vec![
            minimal_look(),
            (
                5,
                Spec::run_one(vec![
                    (
                        spec(Behavior::WorkAtPoi {
                            composter: farmer,
                            last_check: 0,
                        }),
                        7,
                    ),
                    (
                        Spec::of(bh::Behavior::StrollAroundPoi {
                            memory: M::JobSite,
                            speed: 0.4,
                            max_dist: 4,
                            next_ok: 0,
                        }),
                        2,
                    ),
                    (
                        Spec::of(bh::Behavior::StrollToPoi {
                            memory: M::JobSite,
                            speed: 0.4,
                            close: 1,
                            max_dist: 10,
                            next_ok: 0,
                        }),
                        5,
                    ),
                    (spec(Behavior::StrollToPoiList { next_ok: 0 }), 5),
                    (
                        spec(Behavior::HarvestFarmland {
                            target: None,
                            next_ok: 0,
                            worked: 0,
                        }),
                        if farmer { 2 } else { 5 },
                    ),
                    (
                        spec(Behavior::UseBonemeal {
                            crop: None,
                            next_cycle: 0,
                            last_session: 0,
                            worked: 0,
                        }),
                        if farmer { 4 } else { 7 },
                    ),
                ]),
            ),
            (10, show_trades()),
            (10, set_look_and_interact()),
            (2, walk_to_memory(M::JobSite, SPEED, 9, 100, 1200)),
            (3, give_gift()),
            (99, spec(Behavior::UpdateSchedule)),
        ],
    )
    .requires(&[(M::JobSite, S::ValuePresent)])
}

/// `VillagerGoalPackages.getCorePackage`.
fn core_package() -> ActivitySpec {
    ActivitySpec::with_priorities(
        Activity::Core,
        vec![
            (0, Spec::swim(0.8)),
            (
                0,
                spec(Behavior::Door {
                    last_node: None,
                    cooldown: 0,
                }),
            ),
            (0, Spec::look_at_target_sink(45, 90)),
            (0, spec(Behavior::PanicTrigger)),
            (0, spec(Behavior::WakeUp)),
            (0, spec(Behavior::ReactToBell)),
            (0, spec(Behavior::SetRaidStatus)),
            (0, spec(Behavior::ValidatePoi { memory: M::JobSite })),
            (
                0,
                spec(Behavior::ValidatePoi {
                    memory: M::PotentialJobSite,
                }),
            ),
            (1, Spec::move_to_target_sink()),
            (2, spec(Behavior::PoiCompetitorScan)),
            (3, spec(Behavior::FollowTradingPlayer)),
            (5, Spec::go_to_wanted_item(None, SPEED, false, 4)),
            (
                6,
                spec(Behavior::AcquirePoi {
                    which: Acquire::Job,
                    next_start: 0,
                }),
            ),
            (7, spec(Behavior::GoToPotentialJobSite)),
            (8, spec(Behavior::YieldJobSite)),
            (
                10,
                spec(Behavior::AcquirePoi {
                    which: Acquire::Home,
                    next_start: 0,
                }),
            ),
            (
                10,
                spec(Behavior::AcquirePoi {
                    which: Acquire::Meeting,
                    next_start: 0,
                }),
            ),
            (10, spec(Behavior::AssignProfession)),
            (10, spec(Behavior::ResetProfession)),
        ],
    )
}

/// `VillagerGoalPackages.getMeetPackage`.
fn meet_package() -> ActivitySpec {
    ActivitySpec::with_priorities(
        Activity::Meet,
        vec![
            (
                2,
                Spec::trigger_one_shuffled(vec![
                    (
                        Spec::of(bh::Behavior::StrollAroundPoi {
                            memory: M::MeetingPoint,
                            speed: 0.4,
                            max_dist: 40,
                            next_ok: 0,
                        }),
                        2,
                    ),
                    (spec(Behavior::SocializeAtBell), 2),
                ]),
            ),
            (10, show_trades()),
            (10, set_look_and_interact()),
            (2, walk_to_memory(M::MeetingPoint, SPEED, 6, 100, 200)),
            (3, give_gift()),
            (
                3,
                spec(Behavior::ValidatePoi {
                    memory: M::MeetingPoint,
                }),
            ),
            (
                3,
                gate_exit(&[M::InteractionTarget], spec(Behavior::TradeWithVillager)),
            ),
            full_look(),
            (99, spec(Behavior::UpdateSchedule)),
        ],
    )
    .requires(&[(M::MeetingPoint, S::ValuePresent)])
}

/// `VillagerGoalPackages.getRestPackage`.
fn rest_package() -> ActivitySpec {
    ActivitySpec::with_priorities(
        Activity::Rest,
        vec![
            (2, walk_to_memory(M::Home, SPEED, 1, 150, 1200)),
            (3, spec(Behavior::ValidatePoi { memory: M::Home })),
            (3, spec(Behavior::SleepInBed { next_ok: 0 })),
            (
                5,
                Spec::run_one_if(
                    &[(M::Home, S::ValueAbsent)],
                    vec![
                        (spec(Behavior::ClosestHome), 1),
                        (spec(Behavior::InsideBrownian), 4),
                        (spec(Behavior::ClosestVillage), 2),
                        (Spec::do_nothing(20, 40), 2),
                    ],
                ),
            ),
            minimal_look(),
            (99, spec(Behavior::UpdateSchedule)),
        ],
    )
}

/// `VillagerGoalPackages.getIdlePackage`.
fn idle_package() -> ActivitySpec {
    ActivitySpec::with_priorities(
        Activity::Idle,
        vec![
            (
                2,
                Spec::run_one(vec![
                    (interact_with(is_villager), 2),
                    (spec(Behavior::InteractBreed), 1),
                    (interact_with(is_cat), 1),
                    (stroll(SPEED), 1),
                    (Spec::walk_to_look_target(SPEED, 2), 1),
                    (jump_on_bed(), 1),
                    (Spec::do_nothing(30, 60), 1),
                ]),
            ),
            (3, give_gift()),
            (3, set_look_and_interact()),
            (3, show_trades()),
            (
                3,
                gate_exit(&[M::InteractionTarget], spec(Behavior::TradeWithVillager)),
            ),
            (
                3,
                gate_exit(&[M::BreedTarget], spec(Behavior::MakeLove { birth: 0 })),
            ),
            full_look(),
            (99, spec(Behavior::UpdateSchedule)),
        ],
    )
}

/// `VillagerGoalPackages.getPanicPackage`.
fn panic_package() -> ActivitySpec {
    let runaway = SPEED * 1.5;
    ActivitySpec::with_priorities(
        Activity::Panic,
        vec![
            (0, spec(Behavior::CalmDown)),
            (
                1,
                Spec::walk_away_from(M::NearestHostile, runaway, 6, false),
            ),
            (1, Spec::walk_away_from(M::HurtByEntity, runaway, 6, false)),
            (
                3,
                spec(Behavior::VillageStroll {
                    speed: runaway,
                    xz: 2,
                    y: 2,
                }),
            ),
            minimal_look(),
        ],
    )
}

/// `VillagerGoalPackages.getPreRaidPackage`.
fn pre_raid_package() -> ActivitySpec {
    ActivitySpec::with_priorities(
        Activity::PreRaid,
        vec![
            (0, spec(Behavior::RingBell)),
            (
                0,
                Spec::trigger_one_shuffled(vec![
                    (walk_to_memory(M::MeetingPoint, SPEED * 1.5, 2, 150, 200), 6),
                    (stroll(SPEED * 1.5), 2),
                ]),
            ),
            minimal_look(),
            (99, spec(Behavior::ResetRaidStatus)),
        ],
    )
}

/// `VillagerGoalPackages.getRaidPackage`.
fn raid_package() -> ActivitySpec {
    ActivitySpec::with_priorities(
        Activity::Raid,
        vec![
            (
                0,
                Spec::sequence(
                    Spec::of(bh::Behavior::Check(raid_victory)),
                    Spec::trigger_one_shuffled(vec![
                        (spec(Behavior::SkySeeingSpot { speed: SPEED }), 5),
                        (stroll(SPEED * 1.1), 2),
                    ]),
                ),
            ),
            (0, spec(Behavior::Celebrate)),
            (
                2,
                Spec::sequence(
                    Spec::of(bh::Behavior::Check(raid_active)),
                    spec(Behavior::LocateHiding {
                        radius: 24,
                        speed: SPEED * 1.4,
                        close: 1,
                    }),
                ),
            ),
            minimal_look(),
            (99, spec(Behavior::ResetRaidStatus)),
        ],
    )
}

/// `VillagerGoalPackages.getHidePackage`.
fn hide_package() -> ActivitySpec {
    ActivitySpec::with_priorities(
        Activity::Hide,
        vec![
            (
                0,
                spec(Behavior::HiddenState {
                    stay_ticks: 15 * 20,
                    close: 2,
                }),
            ),
            (
                1,
                spec(Behavior::LocateHiding {
                    radius: 32,
                    speed: SPEED * 1.25,
                    close: 2,
                }),
            ),
            minimal_look(),
        ],
    )
}

/// The brain of a villager (`BRAIN_PROVIDER` with `VillagerGoalPackages`).
pub fn brain_spec(prof: u16, baby: bool) -> BrainSpec {
    let mut activities = Vec::new();
    if baby {
        activities.push(play_package());
    } else {
        activities.push(work_package(prof));
    }
    activities.push(core_package());
    activities.push(meet_package());
    activities.push(rest_package());
    activities.push(idle_package());
    activities.push(panic_package());
    activities.push(pre_raid_package());
    activities.push(raid_package());
    activities.push(hide_package());
    BrainSpec {
        memories: vec![
            M::Home,
            M::JobSite,
            M::PotentialJobSite,
            M::MeetingPoint,
            M::NearestLivingEntities,
            M::NearestVisibleLivingEntities,
            M::VisibleVillagerBabies,
            M::NearestPlayers,
            M::NearestVisiblePlayer,
            M::NearestVisibleAttackablePlayer,
            M::NearestVisibleWantedItem,
            M::ItemPickupCooldownTicks,
            M::WalkTarget,
            M::LookTarget,
            M::InteractionTarget,
            M::BreedTarget,
            M::Path,
            M::DoorsToClose,
            M::NearestBed,
            M::HurtBy,
            M::HurtByEntity,
            M::NearestHostile,
            M::SecondaryJobSite,
            M::HidingPlace,
            M::HeardBellTime,
            M::CantReachWalkTargetSince,
            M::LastSlept,
            M::LastWoken,
            M::LastWorkedAtPoi,
            M::GolemDetectedRecently,
        ],
        sensors: vec![
            SensorKind::NearestLivingEntities,
            SensorKind::NearestPlayers,
            SensorKind::NearestItems,
            SensorKind::Fam(sensor_fam(Sensor::NearestBed)),
            SensorKind::HurtBy,
            SensorKind::Fam(sensor_fam(Sensor::Hostiles)),
            SensorKind::Fam(sensor_fam(Sensor::Babies)),
            SensorKind::Fam(sensor_fam(Sensor::SecondaryPois)),
            SensorKind::Fam(sensor_fam(Sensor::Golem)),
        ],
        activities,
        core: vec![Activity::Core],
        default_activity: Some(Activity::Idle),
        schedule: None,
    }
}

pub fn behavior_duration(b: &Behavior) -> (i32, i32) {
    match b {
        Behavior::FollowTradingPlayer => (i32::MAX, i32::MAX),
        Behavior::GoToPotentialJobSite => (1200, 1200),
        Behavior::ShowTrades { .. } => (400, 1600),
        Behavior::GiveGift { .. } => (100, 100),
        Behavior::MakeLove { .. } => (350, 350),
        Behavior::Celebrate => (600, 600),
        _ => (60, 60),
    }
}

pub fn behavior_shape(b: &Behavior) -> Shape {
    match b {
        Behavior::PanicTrigger
        | Behavior::FollowTradingPlayer
        | Behavior::GoToPotentialJobSite
        | Behavior::WorkAtPoi { .. }
        | Behavior::HarvestFarmland { .. }
        | Behavior::UseBonemeal { .. }
        | Behavior::ShowTrades { .. }
        | Behavior::GiveGift { .. }
        | Behavior::JumpOnBed { .. }
        | Behavior::SleepInBed { .. }
        | Behavior::TradeWithVillager
        | Behavior::MakeLove { .. }
        | Behavior::Celebrate => Shape::Timed,
        _ => Shape::OneShot,
    }
}

pub fn behavior_no_timeout(b: &Behavior) -> bool {
    matches!(
        b,
        Behavior::FollowTradingPlayer | Behavior::JumpOnBed { .. } | Behavior::SleepInBed { .. }
    )
}

const REG: MemoryStatus = S::Registered;
const ABSENT: MemoryStatus = S::ValueAbsent;
const PRESENT: MemoryStatus = S::ValuePresent;

pub fn behavior_requirements(b: &Behavior) -> &'static [(M, MemoryStatus)] {
    match b {
        Behavior::Idle
        | Behavior::PanicTrigger
        | Behavior::WakeUp
        | Behavior::SetRaidStatus
        | Behavior::UpdateSchedule
        | Behavior::Celebrate
        | Behavior::ResetRaidStatus => &[],
        Behavior::Door { .. } => &[
            (M::Path, PRESENT),
            (M::DoorsToClose, REG),
            (M::NearestLivingEntities, REG),
        ],
        Behavior::ReactToBell => &[(M::HeardBellTime, PRESENT)],
        Behavior::ValidatePoi { memory } => present(*memory),
        Behavior::PoiCompetitorScan => {
            &[(M::JobSite, PRESENT), (M::NearestLivingEntities, PRESENT)]
        }
        Behavior::FollowTradingPlayer => &[(M::WalkTarget, REG), (M::LookTarget, REG)],
        Behavior::AcquirePoi { which, .. } => match which {
            Acquire::Job => &[(M::JobSite, ABSENT), (M::PotentialJobSite, ABSENT)],
            Acquire::Home => &[(M::Home, ABSENT)],
            Acquire::Meeting => &[(M::MeetingPoint, ABSENT)],
        },
        Behavior::GoToPotentialJobSite => &[(M::PotentialJobSite, PRESENT)],
        Behavior::YieldJobSite => &[
            (M::PotentialJobSite, PRESENT),
            (M::JobSite, ABSENT),
            (M::NearestLivingEntities, PRESENT),
            (M::WalkTarget, REG),
            (M::LookTarget, REG),
        ],
        Behavior::AssignProfession => &[(M::PotentialJobSite, PRESENT), (M::JobSite, REG)],
        Behavior::ResetProfession => &[(M::JobSite, ABSENT)],
        Behavior::WorkAtPoi { .. } => &[(M::JobSite, PRESENT), (M::LookTarget, REG)],
        Behavior::StrollToPoiList { .. } => &[
            (M::WalkTarget, REG),
            (M::SecondaryJobSite, PRESENT),
            (M::JobSite, PRESENT),
        ],
        Behavior::HarvestFarmland { .. } => &[
            (M::LookTarget, ABSENT),
            (M::WalkTarget, ABSENT),
            (M::SecondaryJobSite, PRESENT),
        ],
        Behavior::UseBonemeal { .. } => &[(M::LookTarget, ABSENT), (M::WalkTarget, ABSENT)],
        Behavior::ShowTrades { .. } => &[(M::InteractionTarget, PRESENT)],
        Behavior::WalkToMemory { memory, .. } => match memory {
            M::Home => &[
                (M::CantReachWalkTargetSince, REG),
                (M::WalkTarget, ABSENT),
                (M::Home, PRESENT),
            ],
            M::MeetingPoint => &[
                (M::CantReachWalkTargetSince, REG),
                (M::WalkTarget, ABSENT),
                (M::MeetingPoint, PRESENT),
            ],
            _ => &[
                (M::CantReachWalkTargetSince, REG),
                (M::WalkTarget, ABSENT),
                (M::JobSite, PRESENT),
            ],
        },
        Behavior::GiveGift { .. } => &[
            (M::WalkTarget, REG),
            (M::LookTarget, REG),
            (M::InteractionTarget, REG),
            (M::NearestVisiblePlayer, PRESENT),
        ],
        Behavior::PlayTag => &[
            (M::VisibleVillagerBabies, PRESENT),
            (M::WalkTarget, ABSENT),
            (M::LookTarget, REG),
            (M::InteractionTarget, REG),
        ],
        Behavior::VillageStroll { .. }
        | Behavior::InsideBrownian
        | Behavior::ClosestVillage
        | Behavior::SkySeeingSpot { .. } => &[(M::WalkTarget, ABSENT)],
        Behavior::JumpOnBed { .. } => &[(M::NearestBed, PRESENT), (M::WalkTarget, ABSENT)],
        Behavior::SleepInBed { .. } => &[
            (M::Home, PRESENT),
            (M::LastWoken, REG),
            (M::LastSlept, REG),
            (M::WalkTarget, REG),
            (M::CantReachWalkTargetSince, REG),
        ],
        Behavior::ClosestHome => &[(M::WalkTarget, ABSENT), (M::Home, ABSENT)],
        Behavior::SocializeAtBell => &[
            (M::WalkTarget, REG),
            (M::LookTarget, REG),
            (M::MeetingPoint, PRESENT),
            (M::NearestVisibleLivingEntities, PRESENT),
            (M::InteractionTarget, ABSENT),
        ],
        Behavior::TradeWithVillager => &[
            (M::InteractionTarget, PRESENT),
            (M::NearestVisibleLivingEntities, PRESENT),
        ],
        Behavior::MakeLove { .. } => &[
            (M::BreedTarget, PRESENT),
            (M::NearestVisibleLivingEntities, PRESENT),
        ],
        Behavior::CalmDown => &[
            (M::HurtBy, REG),
            (M::HurtByEntity, REG),
            (M::NearestHostile, REG),
        ],
        Behavior::RingBell => &[(M::MeetingPoint, PRESENT)],
        Behavior::LocateHiding { .. } => &[
            (M::WalkTarget, ABSENT),
            (M::Home, REG),
            (M::HidingPlace, REG),
            (M::Path, REG),
            (M::LookTarget, REG),
            (M::BreedTarget, REG),
            (M::InteractionTarget, REG),
        ],
        Behavior::HiddenState { .. } => &[(M::HidingPlace, PRESENT), (M::HeardBellTime, PRESENT)],
        Behavior::InteractBreed => &[
            (M::BreedTarget, REG),
            (M::LookTarget, REG),
            (M::WalkTarget, ABSENT),
            (M::NearestVisibleLivingEntities, PRESENT),
        ],
    }
}

// --- Helpers --------------------------------------------------------------------------------

pub(super) fn global_pos(t: &Tick<'_, '_>, memory: M) -> Option<GlobalPos> {
    match brain_ref(t).get(memory) {
        Some(MemValue::GlobalPos(g)) => Some(g.clone()),
        _ => None,
    }
}

fn here(t: &Tick<'_, '_>, pos: BlockPos) -> GlobalPos {
    GlobalPos {
        dimension: t.env.dimension.into(),
        pos,
    }
}

fn same_dimension(t: &Tick<'_, '_>, g: &GlobalPos) -> bool {
    *g.dimension == *t.env.dimension
}

/// `BlockPos.closerToCenterThan(position, distance)`.
fn closer_to_center(pos: BlockPos, v: Vec3, d: f64) -> bool {
    let c = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 0.5,
        f64::from(pos.z) + 0.5,
    );
    c.distance_to_sqr(v) < d * d
}

/// `Vec3i.closerThan(other, distance)`.
fn closer_than_block(a: BlockPos, b: BlockPos, d: f64) -> bool {
    a.dist_sqr(b) < d * d
}

fn manhattan(a: BlockPos, b: BlockPos) -> i32 {
    (a.x - b.x).abs() + (a.y - b.y).abs() + (a.z - b.z).abs()
}

fn prof(t: &Tick<'_, '_>) -> u16 {
    vs(t.mob_ref()).profession
}

/// The POI predicate of a validated memory.
fn memory_poi(t: &Tick<'_, '_>, memory: M, ty: PoiType) -> bool {
    match memory {
        M::JobSite => v::held_job_site(prof(t), ty),
        M::PotentialJobSite => v::acquirable_job_site(prof(t), ty),
        M::Home => ty == PoiType::Home,
        M::MeetingPoint => ty == PoiType::Meeting,
        _ => false,
    }
}

/// `#mob_interactable_doors`: wooden and copper doors.
fn is_mob_door(data: Option<&hybrid_gamedata::GameData>, state: BlockState) -> bool {
    crate::block::place::tags::MOB_INTERACTABLE_DOORS.has(data, state)
}

fn is_open(state: BlockState) -> bool {
    state.flag(OPEN)
}

fn set_door(t: &mut Tick<'_, '_>, pos: BlockPos, open: bool) {
    let id = t.id;
    t.cx.actions
        .push(WorldAction::SetDoorOpen(pos, open, Some(id)));
}

fn remember_door(t: &mut Tick<'_, '_>, pos: BlockPos) {
    let g = here(t, pos);
    let mut doors = match brain_ref(t).get(M::DoorsToClose) {
        Some(MemValue::GlobalPositions(v)) => v.clone(),
        _ => Vec::new(),
    };
    if !doors.contains(&g) {
        doors.push(g);
    }
    brain(t).set(M::DoorsToClose, MemValue::GlobalPositions(doors));
}

fn path_nodes(t: &Tick<'_, '_>, id: EntityId) -> Option<(BlockPos, BlockPos)> {
    let mob = t.ents.mob(id)?;
    match mob.brain.as_deref()?.get(M::Path)? {
        MemValue::ReplacedPath(nodes) => *nodes,
        _ => mob.nav.path.as_ref()?.previous_and_next(),
    }
}

/// `InteractWithDoor.closeDoorsThatIHaveOpenedOrPassedThrough`.
pub fn close_doors(t: &mut Tick<'_, '_>, from: Option<BlockPos>, to: Option<BlockPos>) {
    let doors = match brain_ref(t).get(M::DoorsToClose) {
        Some(MemValue::GlobalPositions(v)) => v.clone(),
        _ => return,
    };
    let mut keep = Vec::new();
    for g in doors {
        let pos = g.pos;
        if from == Some(pos) || to == Some(pos) {
            keep.push(g);
            continue;
        }
        if !same_dimension(t, &g) || !closer_to_center(pos, t.pos(), 3.0) {
            continue;
        }
        let state = t.level.block(pos);
        if !is_mob_door(t.level.game_data(), state) || !is_open(state) {
            continue;
        }
        if others_coming_through(t, pos) {
            continue;
        }
        set_door(t, pos, false);
    }
    brain(t).set(M::DoorsToClose, MemValue::GlobalPositions(keep));
}

/// `areOtherMobsComingThroughDoor`.
fn others_coming_through(t: &Tick<'_, '_>, door: BlockPos) -> bool {
    let me = t.mob_ref().kind;
    brain_ref(t)
        .entities(M::NearestLivingEntities)
        .iter()
        .filter(|&&id| kind_of(t, id) == Some(me))
        .filter(|&&id| bh::entity_pos(t, id).is_some_and(|p| closer_to_center(door, p, 2.0)))
        .any(|&id| path_nodes(t, id).is_some_and(|(prev, next)| prev == door || next == door))
}

fn villager_brain_has(t: &Tick<'_, '_>, id: EntityId, m: M) -> bool {
    t.ents
        .mob(id)
        .and_then(|o| o.brain.as_deref())
        .is_some_and(|b| b.has(m))
}

fn other_global(t: &Tick<'_, '_>, id: EntityId, m: M) -> Option<GlobalPos> {
    match t.ents.mob(id)?.brain.as_deref()?.get(m) {
        Some(MemValue::GlobalPos(g)) => Some(g.clone()),
        _ => None,
    }
}

/// `level.isVillage(pos)`.
fn is_village(t: &Tick<'_, '_>, pos: BlockPos) -> bool {
    t.ents.poi.is_village(pos)
}

fn sections_to_village(t: &Tick<'_, '_>, pos: BlockPos) -> i32 {
    t.ents.poi.sections_to_village(pos.section())
}

/// `BehaviorUtils.findSectionClosestToVillage(level, center, radius)`.
fn section_closest_to_village(t: &Tick<'_, '_>, center: SectionPos, radius: i32) -> SectionPos {
    let mut best = center;
    let mut best_d = t.ents.poi.sections_to_village(center);
    // `SectionPos.cube(center, radius)`: x fastest, then y, then z.
    for z in -radius..=radius {
        for y in -radius..=radius {
            for x in -radius..=radius {
                let s = SectionPos::new(center.x + x, center.y + y, center.z + z);
                let d = t.ents.poi.sections_to_village(s);
                if d < best_d {
                    best = s;
                    best_d = d;
                }
            }
        }
    }
    best
}

/// `canSeeSky(pos)`.
fn can_see_sky(t: &Tick<'_, '_>, pos: BlockPos) -> bool {
    crate::mob::can_see_sky(t.level, pos)
}

/// `MoveToSkySeeingSpot.hasNoBlocksAbove`.
fn no_blocks_above(t: &Tick<'_, '_>, pos: BlockPos) -> bool {
    can_see_sky(t, pos)
        && f64::from(
            t.level
                .heightmap_y(hybrid_chunk::HeightmapKind::MotionBlocking, pos),
        ) <= t.pos().y
}

/// `BehaviorUtils.targetIsValid(brain, memory, VILLAGER)`: a living villager the brain still
/// sees (`entityIsVisible`).
fn target_is_villager(t: &mut Tick<'_, '_>, memory: M) -> Option<EntityId> {
    let id = brain_ref(t).entity(memory)?;
    (is_villager(t, id)
        && bh::is_alive(t, id)
        && crate::mob::brain::sensing::entity_is_visible(t, id))
    .then_some(id)
}

/// `CropBlock.getMaxAge` of a crop block.
fn crop_max_age(state: BlockState) -> Option<i32> {
    match state.block().name() {
        names::block::WHEAT | names::block::CARROTS | names::block::POTATOES => Some(7),
        names::block::BEETROOTS => Some(3),
        names::block::TORCHFLOWER_CROP => Some(2),
        _ => None,
    }
}

fn crop_at_max(state: BlockState) -> bool {
    crop_max_age(state).is_some_and(|m| state.get(AGE).unwrap_or(0) >= m)
}

fn crop_growing(state: BlockState) -> bool {
    crop_max_age(state).is_some_and(|m| state.get(AGE).unwrap_or(0) < m)
}

fn is_farmland(state: BlockState) -> bool {
    state.block().name() == names::block::FARMLAND
}

/// The crop block a plantable seed places.
fn seed_block(item: u16) -> Option<&'static str> {
    Some(match item {
        i if i == items::WHEAT_SEEDS.0 => names::item::WHEAT,
        i if i == items::POTATO.0 => names::block::POTATOES,
        i if i == items::CARROT.0 => names::block::CARROTS,
        i if i == items::BEETROOT_SEEDS.0 => names::block::BEETROOTS,
        i if i == items::TORCHFLOWER_SEEDS.0 => names::block::TORCHFLOWER_CROP,
        i if i == items::PITCHER_POD.0 => names::block::PITCHER_CROP,
        _ => return None,
    })
}

fn play_block_sound(t: &mut Tick<'_, '_>, pos: BlockPos, sound: &str, corner: bool) {
    let at = if corner {
        Vec3::new(f64::from(pos.x), f64::from(pos.y), f64::from(pos.z))
    } else {
        randompos::bottom_center(pos) + Vec3::new(0.0, 0.5, 0.0)
    };
    let seed = crate::output::sound_seed(&t.level.seeds);
    crate::output::play_sound(
        t.env.out,
        None,
        at,
        sound,
        SoundSource::Blocks,
        1.0,
        1.0,
        seed,
    );
}

// --- Checks of timed behaviours ---------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_monster_can_be_selected_but_not_tracked_after_removal() {
        use crate::mob::brain::tests::{level_with, with_tick};
        use crate::mob::brain::{Brain, sensing, sensor};
        use crate::mob::{MobData, fam::SpawnReason, spawn::add_mob};

        let (mut level, id) = level_with(Kind::Villager, 1);
        let creeper = add_mob(
            &mut level,
            MobData::new(Kind::Creeper, 2),
            Vec3::new(3.5, -60.0, 0.5),
            0.0,
            SpawnReason::Command,
        );
        with_tick(&mut level, id, 0, |t| {
            let look = Spec::look_at_entity(Some(is_monster), 8.0);
            let spec = BrainSpec {
                sensors: vec![SensorKind::NearestLivingEntities],
                activities: vec![ActivitySpec::new(Activity::Idle, 0, vec![look])],
                ..BrainSpec::default()
            };
            *brain(t) = Brain::new(spec, t.env.random);
            sensor::tick(t, SensorKind::NearestLivingEntities);
            assert!(sensing::visible_contains(t, creeper));
            t.ents.despawn(creeper);
            assert!(bh::trigger(t, 0, 1));
            let target = brain_ref(t).look_target().expect("cached target");
            assert_eq!(target.entity_id(), Some(creeper));
            assert!(!bh::tracker_visible(t, &target));
            brain(t).erase(M::LookTarget);
            sensor::tick(t, SensorKind::NearestLivingEntities);
            assert!(!bh::trigger(t, 0, 2));
        });
        level.set_game_time(20);
        assert!(level.entities.look_candidate(creeper).is_some());
        level.set_game_time(260);
        assert!(level.entities.look_candidate(creeper).is_none());
    }

    #[test]
    fn door_uses_the_remembered_nodes_until_the_move_sink_ticks() {
        use crate::mob::brain::tests::{level_with, with_tick};
        use crate::mob::brain::{Brain, WalkTarget};
        use crate::mob::nav;
        use hybrid_world::entity::EntityFlags;

        let (mut level, id) = level_with(Kind::Villager, 1);
        level
            .entities
            .store
            .get_mut(id)
            .expect("villager")
            .set_flags(EntityFlags::ON_GROUND, true);
        with_tick(&mut level, id, 100, |t| {
            let spec = BrainSpec {
                activities: vec![ActivitySpec::new(
                    Activity::Core,
                    0,
                    vec![Spec::move_to_target_sink()],
                )],
                ..BrainSpec::default()
            };
            *brain(t) = Brain::new(spec, t.env.random);
            let goal = BlockPos::new(5, -60, 0);
            brain(t).set(
                M::WalkTarget,
                MemValue::Walk(WalkTarget::block(goal, SPEED, 0)),
            );
            assert!(bh::try_start(t, 0, 99));
            t.nav().path.as_mut().expect("walking").next = 2;
            let old = path_nodes(t, id).expect("started");
            t.nav().has_delayed_recomputation = true;
            nav::tick(t);
            let new = t
                .nav_ref()
                .path
                .as_ref()
                .and_then(crate::mob::path::Path::previous_and_next)
                .expect("recomputed");
            assert_ne!(old, new);
            let mut last = Some(new.1);
            let mut cooldown = 7;
            assert!(!door(t, &mut last, &mut cooldown));
            assert_eq!(cooldown, 6);
            bh::tick_or_stop(t, 0, 100);
            assert_eq!(path_nodes(t, id), Some(new));
        });
    }

    #[test]
    fn packages_build() {
        for p in [profession::NONE, profession::FARMER, profession::ARMORER] {
            for baby in [false, true] {
                let mut r = hybrid_base::random::LegacyRandom::new(1);
                let b = crate::mob::brain::Brain::new(brain_spec(p, baby), &mut r);
                assert!(b.is_registered(M::JobSite));
                assert!(b.is_registered(M::NearestHostile));
            }
        }
    }

    #[test]
    fn profession_job_sites() {
        assert_eq!(
            v::profession_of_job_site(PoiType::Farmer),
            Some(profession::FARMER)
        );
        assert_eq!(
            v::profession_of_job_site(PoiType::Weaponsmith),
            Some(profession::WEAPONSMITH)
        );
        assert!(v::acquirable_job_site(profession::NONE, PoiType::Librarian));
        assert!(!v::acquirable_job_site(
            profession::NITWIT,
            PoiType::Librarian
        ));
        assert!(!v::held_job_site(profession::NONE, PoiType::Librarian));
    }
}
