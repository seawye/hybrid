//! Brain specs of piglins and piglin brutes.

use super::{
    Behavior, brute_attack_target, brute_not_nearest_valid_target, can_hunt,
    doesnt_see_loved_holder, find_attack_target, has_crossbow, is_adult, is_baby, is_brute,
    is_dancing, is_near_zombified, is_passenger, is_piglin, is_player, not_dancing,
    not_holding_loved_in_off_hand, not_nearest_valid_target, p, player_holding_loved,
    wants_to_stop_fleeing, wants_to_stop_riding,
};
use crate::mob::brain::behavior::{self as bh, Spec};
use crate::mob::brain::{Activity, ActivitySpec, BrainSpec, MemoryType as M, SensorKind};

fn look_behaviors() -> Vec<(Spec, i32)> {
    vec![
        (Spec::look_at_entity(Some(is_player), 8.0), 1),
        (Spec::look_at_entity(Some(is_piglin), 8.0), 1),
        (Spec::look_at_entity(None, 8.0), 1),
    ]
}

fn idle_look() -> Spec {
    let mut list = look_behaviors();
    list.push((Spec::do_nothing(30, 60), 1));
    Spec::run_one(list)
}

fn idle_movement() -> Spec {
    Spec::run_one(vec![
        (Spec::stroll(0.6), 2),
        (
            Spec::of(bh::Behavior::InteractWith {
                filter: is_piglin,
                range: 8,
                memory: M::InteractionTarget,
                speed: 0.6,
                stop: 2,
            }),
            2,
        ),
        (
            Spec::trigger_if(doesnt_see_loved_holder, Spec::walk_to_look_target(0.6, 3)),
            2,
        ),
        (Spec::do_nothing(30, 60), 1),
    ])
}

/// The piglin's fight activity.
fn piglin_fight() -> ActivitySpec {
    ActivitySpec::with_memory(
        Activity::Fight,
        10,
        vec![
            Spec::of(bh::Behavior::StopAttackingIfTargetInvalid {
                stop_when: Some(not_nearest_valid_target),
                on_erased: None,
                tired: true,
            }),
            Spec::trigger_if(
                has_crossbow,
                Spec::of(bh::Behavior::BackUpIfTooClose {
                    distance: 5,
                    speed: 0.75,
                }),
            ),
            Spec::walk_to_attack_target(1.0),
            p(Behavior::SpearApproach {
                speed: 1.0,
                distance_sqr: 100.0,
            }),
            p(Behavior::SpearAttack {
                charge: 1.0,
                reposition: 1.0,
                radius_sqr: 4.0,
            }),
            p(Behavior::SpearRetreat { speed: 1.0 }),
            Spec::melee(20),
            p(Behavior::CrossbowAttack { state: 0, delay: 0 }),
            p(Behavior::RememberIfHoglinWasKilled),
            Spec::erase_if(is_near_zombified, M::AttackTarget),
        ],
        M::AttackTarget,
    )
}

/// The piglin's celebrate activity.
fn piglin_celebrate() -> ActivitySpec {
    ActivitySpec::with_memory(
        Activity::Celebrate,
        10,
        vec![
            Spec::walk_away_from(M::NearestRepellent, 1.0, 8, false),
            Spec::look_at_entity(Some(player_holding_loved), 14.0),
            Spec::start_attacking(Some(is_adult), find_attack_target),
            Spec::trigger_if(
                not_dancing,
                Spec::of(bh::Behavior::GoToTargetLocation {
                    memory: M::CelebrateLocation,
                    close: 2,
                    speed: 1.0,
                }),
            ),
            Spec::trigger_if(
                is_dancing,
                Spec::of(bh::Behavior::GoToTargetLocation {
                    memory: M::CelebrateLocation,
                    close: 4,
                    speed: 0.6,
                }),
            ),
            Spec::run_one(vec![
                (Spec::look_at_entity(Some(is_piglin), 8.0), 1),
                (
                    Spec::stroll_mode(0.6, 2, 1, bh::StrollMode::Land { from_water: true }),
                    1,
                ),
                (Spec::do_nothing(10, 20), 1),
            ]),
        ],
        M::CelebrateLocation,
    )
}

pub(crate) fn piglin_brain() -> BrainSpec {
    let core = ActivitySpec::new(
        Activity::Core,
        0,
        vec![
            Spec::look_at_target_sink(45, 90),
            Spec::move_to_target_sink(),
            Spec::of(bh::Behavior::InteractWithDoor {
                last_node: None,
                cooldown: 0,
            }),
            Spec::copy_with_expiry(is_baby, M::NearestVisibleNemesis, M::AvoidTarget, 100, 140),
            Spec::copy_with_expiry(
                is_near_zombified,
                M::NearestVisibleZombified,
                M::AvoidTarget,
                100,
                140,
            ),
            p(Behavior::StopHoldingItemIfNoLongerAdmiring),
            p(Behavior::StartAdmiringItemIfSeen { duration: 119 }),
            p(Behavior::StartCelebratingIfTargetDead { duration: 300 }),
            Spec::of(bh::Behavior::StopBeingAngryIfTargetDead),
        ],
    );
    let idle = ActivitySpec::new(
        Activity::Idle,
        10,
        vec![
            Spec::look_at_entity(Some(player_holding_loved), 14.0),
            Spec::start_attacking(Some(is_adult), find_attack_target),
            Spec::trigger_if(can_hunt, p(Behavior::StartHuntingHoglin)),
            Spec::walk_away_from(M::NearestRepellent, 1.0, 8, false),
            p(Behavior::BabyRideBabyHoglin { ticks: 0 }),
            idle_look(),
            idle_movement(),
            Spec::of(bh::Behavior::SetLookAndInteract {
                filter: is_player,
                range: 4,
            }),
        ],
    );
    let admire = ActivitySpec::with_memory(
        Activity::AdmireItem,
        10,
        vec![
            Spec::go_to_wanted_item(Some(not_holding_loved_in_off_hand), 1.0, true, 9),
            p(Behavior::StopAdmiringIfItemTooFarAway { distance: 9 }),
            p(Behavior::StopAdmiringIfTired {
                max: 200,
                disable: 200,
            }),
        ],
        M::AdmiringItem,
    );
    let fight = piglin_fight();
    let celebrate = piglin_celebrate();
    let avoid = ActivitySpec::with_memory(
        Activity::Avoid,
        10,
        vec![
            Spec::walk_away_from(M::AvoidTarget, 1.0, 12, true),
            idle_look(),
            idle_movement(),
            Spec::erase_if(wants_to_stop_fleeing, M::AvoidTarget),
        ],
        M::AvoidTarget,
    );
    let mut ride_look = look_behaviors();
    ride_look.push((Spec::of(bh::Behavior::Check(|_| true)), 1));
    let ride = ActivitySpec::with_memory(
        Activity::Ride,
        10,
        vec![
            Spec::of(bh::Behavior::Mount { speed: 0.8 }),
            Spec::look_at_entity(Some(player_holding_loved), 8.0),
            Spec::sequence(
                Spec::of(bh::Behavior::Check(is_passenger)),
                Spec::trigger_one_shuffled(ride_look),
            ),
            Spec::of(bh::Behavior::Dismount {
                max_dist: 8,
                dont_ride_if: wants_to_stop_riding,
            }),
        ],
        M::RideTarget,
    );
    BrainSpec {
        memories: vec![
            M::UniversalAnger,
            M::AteRecently,
            M::SpearFleeingTime,
            M::SpearFleeingPosition,
            M::SpearChargePosition,
            M::SpearEngageTime,
        ],
        sensors: vec![
            SensorKind::NearestLivingEntities,
            SensorKind::NearestPlayers,
            SensorKind::NearestItems,
            SensorKind::HurtBy,
            super::super::sensor(super::super::Sensor::PiglinSpecific),
        ],
        activities: vec![core, idle, admire, fight, celebrate, avoid, ride],
        ..BrainSpec::default()
    }
}

pub(crate) fn brute_brain() -> BrainSpec {
    let core = ActivitySpec::new(
        Activity::Core,
        0,
        vec![
            Spec::look_at_target_sink(45, 90),
            Spec::move_to_target_sink(),
            Spec::of(bh::Behavior::InteractWithDoor {
                last_node: None,
                cooldown: 0,
            }),
            Spec::of(bh::Behavior::StopBeingAngryIfTargetDead),
        ],
    );
    let idle = ActivitySpec::new(
        Activity::Idle,
        10,
        vec![
            Spec::start_attacking(None, brute_attack_target),
            Spec::run_one(vec![
                (Spec::look_at_entity(Some(is_player), 8.0), 1),
                (Spec::look_at_entity(Some(is_piglin), 8.0), 1),
                (Spec::look_at_entity(Some(is_brute), 8.0), 1),
                (Spec::look_at_entity(None, 8.0), 1),
                (Spec::do_nothing(30, 60), 1),
            ]),
            Spec::run_one(vec![
                (Spec::stroll(0.6), 2),
                (
                    Spec::of(bh::Behavior::InteractWith {
                        filter: is_piglin,
                        range: 8,
                        memory: M::InteractionTarget,
                        speed: 0.6,
                        stop: 2,
                    }),
                    2,
                ),
                (
                    Spec::of(bh::Behavior::InteractWith {
                        filter: is_brute,
                        range: 8,
                        memory: M::InteractionTarget,
                        speed: 0.6,
                        stop: 2,
                    }),
                    2,
                ),
                (
                    Spec::of(bh::Behavior::StrollToPoi {
                        memory: M::Home,
                        speed: 0.6,
                        close: 2,
                        max_dist: 100,
                        next_ok: 0,
                    }),
                    2,
                ),
                (
                    Spec::of(bh::Behavior::StrollAroundPoi {
                        memory: M::Home,
                        speed: 0.6,
                        max_dist: 5,
                        next_ok: 0,
                    }),
                    2,
                ),
                (Spec::do_nothing(30, 60), 1),
            ]),
            Spec::of(bh::Behavior::SetLookAndInteract {
                filter: is_player,
                range: 4,
            }),
        ],
    );
    let fight = ActivitySpec::with_memory(
        Activity::Fight,
        10,
        vec![
            Spec::of(bh::Behavior::StopAttackingIfTargetInvalid {
                stop_when: Some(brute_not_nearest_valid_target),
                on_erased: None,
                tired: true,
            }),
            Spec::walk_to_attack_target(1.0),
            Spec::melee(20),
        ],
        M::AttackTarget,
    );
    BrainSpec {
        memories: vec![M::NearestVisibleAdultPiglins],
        sensors: vec![
            SensorKind::NearestLivingEntities,
            SensorKind::NearestPlayers,
            SensorKind::NearestItems,
            SensorKind::HurtBy,
            super::super::sensor(super::super::Sensor::PiglinBruteSpecific),
        ],
        activities: vec![core, idle, fight],
        ..BrainSpec::default()
    }
}
