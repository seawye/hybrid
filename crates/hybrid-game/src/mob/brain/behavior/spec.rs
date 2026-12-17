//! Behaviour specs: the builders that compose the behaviour trees of brains.

use super::super::memory::MemoryType as M;
use super::super::{MemoryStatus, MemoryType, Tick};
use super::{Behavior, Cond, EntityPred, FamBehavior, Finder, PanicMode, Spec, StrollMode};
use crate::mob::Kind;
use crate::state::damage::tag;

impl Spec {
    /// A behaviour with Vanilla's default duration (60 ticks).
    pub fn of(behavior: Behavior) -> Spec {
        Spec {
            behavior,
            min: 60,
            max: 60,
            children: Vec::new(),
        }
    }

    /// A timed behaviour with `minDuration` and `maxDuration`.
    pub fn timed(behavior: Behavior, min: i32, max: i32) -> Spec {
        Spec {
            behavior,
            min,
            max,
            children: Vec::new(),
        }
    }

    /// The behaviour value, to adjust its parameters.
    pub fn behavior_mut(&mut self) -> Option<&mut Behavior> {
        Some(&mut self.behavior)
    }

    /// Sets the duration of a timed behaviour.
    pub fn set_duration(&mut self, min: i32, max: i32) {
        self.min = min;
        self.max = max;
    }

    /// Sets the start hook of `AnimalPanic`, `AnimalMakeLove` or `FollowTemptation`.
    pub fn set_on_start(&mut self, f: fn(&mut Tick<'_, '_>)) {
        match &mut self.behavior {
            Behavior::AnimalPanic { on_start, .. }
            | Behavior::AnimalMakeLove { on_start, .. }
            | Behavior::FollowTemptation { on_start, .. } => *on_start = Some(f),
            _ => {}
        }
    }

    /// Sets the close enough distance function of `FollowTemptation`.
    pub fn set_close_fn(&mut self, f: fn(&Tick<'_, '_>) -> f64) {
        if let Behavior::FollowTemptation { close_fn, .. } = &mut self.behavior {
            *close_fn = Some(f);
        }
    }

    /// Sets the speed function of the walking behaviours.
    pub fn set_speed_fn(&mut self, f: fn(&Tick<'_, '_>) -> f32) {
        match &mut self.behavior {
            Behavior::WalkToAttackTarget { speed_fn, .. }
            | Behavior::WalkToLookTarget { speed_fn, .. }
            | Behavior::BabyFollowAdult { speed_fn, .. } => *speed_fn = Some(f),
            _ => {}
        }
    }

    pub(crate) fn into_parts(self) -> (Behavior, i32, i32, Vec<(Spec, i32)>) {
        (self.behavior, self.min, self.max, self.children)
    }

    /// `RunOne(weighted)`: shuffled, the first that starts runs.
    pub fn run_one(children: Vec<(Spec, i32)>) -> Spec {
        Spec::gate(&[], &[], true, true, children)
    }

    /// `RunOne(entry, weighted)`.
    pub fn run_one_if(
        entry: &'static [(MemoryType, MemoryStatus)],
        children: Vec<(Spec, i32)>,
    ) -> Spec {
        Spec::gate(entry, &[], true, true, children)
    }

    /// `GateBehavior(entry, exitErased, order, running, behaviours)`.
    pub fn gate(
        entry: &'static [(MemoryType, MemoryStatus)],
        exit: &'static [MemoryType],
        shuffled: bool,
        run_one: bool,
        children: Vec<(Spec, i32)>,
    ) -> Spec {
        Spec {
            behavior: Behavior::Gate {
                entry,
                exit,
                shuffled,
                run_one,
            },
            min: 60,
            max: 60,
            children,
        }
    }

    /// `TriggerGate.triggerOneShuffled(weighted)`.
    pub fn trigger_one_shuffled(children: Vec<(Spec, i32)>) -> Spec {
        Spec {
            behavior: Behavior::TriggerGate {
                shuffled: true,
                run_one: true,
            },
            min: 60,
            max: 60,
            children,
        }
    }

    /// `BehaviorBuilder.triggerIf(predicate, behaviour)`.
    pub fn trigger_if(cond: Cond, inner: Spec) -> Spec {
        Spec {
            behavior: Behavior::TriggerIf(cond),
            min: 60,
            max: 60,
            children: vec![(inner, 1)],
        }
    }

    /// `BehaviorBuilder.sequence(first, second)`.
    pub fn sequence(first: Spec, second: Spec) -> Spec {
        Spec {
            behavior: Behavior::Sequence,
            min: 60,
            max: 60,
            children: vec![(first, 1), (second, 1)],
        }
    }

    // Constructors of the shared behaviours with Vanilla's parameters.

    pub fn swim(chance: f32) -> Spec {
        Spec::of(Behavior::Swim { chance })
    }
    pub fn look_at_target_sink(min: i32, max: i32) -> Spec {
        Spec::timed(Behavior::LookAtTargetSink, min, max)
    }
    pub fn move_to_target_sink() -> Spec {
        Spec::move_to_target_sink_for(150, 250)
    }
    pub fn move_to_target_sink_for(min: i32, max: i32) -> Spec {
        Spec::timed(
            Behavior::MoveToTargetSink {
                cooldown: 0,
                has_path: false,
                last_target: None,
                speed: 0.0,
            },
            min,
            max,
        )
    }
    pub fn count_down(memory: MemoryType) -> Spec {
        Spec::of(Behavior::CountDownCooldown(memory))
    }
    pub fn start_attacking(cond: Option<Cond>, finder: Finder) -> Spec {
        Spec::of(Behavior::StartAttacking { cond, finder })
    }
    pub fn stop_attacking_if_invalid() -> Spec {
        Spec::of(Behavior::StopAttackingIfTargetInvalid {
            stop_when: None,
            on_erased: None,
            tired: true,
        })
    }
    pub fn walk_to_attack_target(speed: f32) -> Spec {
        Spec::of(Behavior::WalkToAttackTarget {
            speed,
            speed_fn: None,
        })
    }
    pub fn melee(cooldown: i32) -> Spec {
        Spec::of(Behavior::MeleeAttack {
            cond: None,
            cooldown,
        })
    }
    pub fn look_at_entity(filter: Option<EntityPred>, max_dist: f32) -> Spec {
        Spec::of(Behavior::LookAtEntity { filter, max_dist })
    }
    pub fn look_at_entity_sometimes(
        filter: Option<EntityPred>,
        max_dist: f32,
        min: i32,
        max: i32,
    ) -> Spec {
        Spec::of(Behavior::LookAtEntitySometimes {
            filter,
            max_dist,
            min,
            max,
            ticks: 0,
        })
    }
    pub fn stroll(speed: f32) -> Spec {
        Spec::of(Behavior::Stroll {
            speed,
            h: 10,
            v: 7,
            mode: StrollMode::Land { from_water: true },
        })
    }
    pub fn stroll_mode(speed: f32, h: i32, v: i32, mode: StrollMode) -> Spec {
        Spec::of(Behavior::Stroll { speed, h, v, mode })
    }
    pub fn walk_to_look_target(speed: f32, close: i32) -> Spec {
        Spec::of(Behavior::WalkToLookTarget {
            cond: None,
            speed,
            close,
            speed_fn: None,
        })
    }
    pub fn do_nothing(min: i32, max: i32) -> Spec {
        Spec::timed(Behavior::DoNothing, min, max)
    }
    pub fn animal_panic(speed: f32) -> Spec {
        Spec::timed(
            Behavior::AnimalPanic {
                speed,
                mode: PanicMode::Land,
                causes: tag::PANIC_CAUSES,
                on_start: None,
            },
            100,
            120,
        )
    }
    pub fn make_love(partner: Kind, speed: f32, close: i32) -> Spec {
        Spec::timed(
            Behavior::AnimalMakeLove {
                partner,
                speed,
                close,
                spawn_at: 0,
                on_start: None,
            },
            110,
            110,
        )
    }
    pub fn follow_temptation(speed: fn(&Tick<'_, '_>) -> f32, close: f64, look_eyes: bool) -> Spec {
        Spec::of(Behavior::FollowTemptation {
            speed,
            close,
            look_eyes,
            close_fn: None,
            on_start: None,
        })
    }
    pub fn baby_follow_adult(min: i32, max: i32, speed: f32) -> Spec {
        Spec::of(Behavior::BabyFollowAdult {
            min,
            max,
            speed,
            memory: M::NearestVisibleAdult,
            target_eye: false,
            speed_fn: None,
        })
    }
    pub fn become_passive(memory: MemoryType, duration: i32) -> Spec {
        Spec::of(Behavior::BecomePassive { memory, duration })
    }
    pub fn erase_if(cond: Cond, memory: MemoryType) -> Spec {
        Spec::of(Behavior::EraseMemoryIf { cond, memory })
    }
    pub fn copy_with_expiry(
        cond: Cond,
        source: MemoryType,
        target: MemoryType,
        min: i32,
        max: i32,
    ) -> Spec {
        Spec::of(Behavior::CopyMemoryWithExpiry {
            cond,
            source,
            target,
            min,
            max,
        })
    }
    pub fn go_to_wanted_item(
        cond: Option<Cond>,
        speed: f32,
        interrupt: bool,
        max_dist: i32,
    ) -> Spec {
        Spec::of(Behavior::GoToWantedItem {
            cond,
            speed,
            interrupt,
            max_dist,
        })
    }
    pub fn walk_away_from(memory: MemoryType, speed: f32, distance: i32, interrupt: bool) -> Spec {
        Spec::of(Behavior::WalkAwayFrom {
            memory,
            speed,
            distance,
            interrupt,
        })
    }
    pub fn try_find_land(range: i32, speed: f32) -> Spec {
        Spec::of(Behavior::TryFindLand {
            range,
            speed,
            next_ok: 0,
        })
    }
    pub fn try_find_water(range: i32, speed: f32) -> Spec {
        Spec::of(Behavior::TryFindWater {
            range,
            speed,
            next_ok: 0,
        })
    }
    pub fn random_look_around(
        min: i32,
        max: i32,
        max_yaw: f32,
        min_pitch: f32,
        max_pitch: f32,
    ) -> Spec {
        Spec::of(Behavior::RandomLookAround {
            min,
            max,
            max_yaw,
            min_pitch,
            max_pitch,
        })
    }
    pub fn fam(b: FamBehavior) -> Spec {
        let (min, max) = fam_duration(&b);
        Spec::timed(Behavior::Fam(b), min, max)
    }
}

fn fam_duration(b: &FamBehavior) -> (i32, i32) {
    match b {
        FamBehavior::Brainy(b) => crate::mob::fam::brainy::behavior_duration(b),
        FamBehavior::Mount(b) => crate::mob::fam::mount::behavior_duration(b),
        FamBehavior::Village(b) => crate::mob::fam::village::behavior_duration(b),
        FamBehavior::Warden(b) => crate::mob::boss::warden::ai::behavior_duration(b),
    }
}
