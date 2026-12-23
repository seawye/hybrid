//! Behaviours (`BehaviorControl`): timed behaviours (`Behavior` with entry conditions and a
//! random duration), one shot triggers (`OneShot`, the declarative `BehaviorBuilder` ones),
//! gates (`GateBehavior`, `RunOne`, `TriggerGate`) and the shared Vanilla behaviours. Family
//! behaviours plug in as [`Behavior::Fam`].

#![allow(
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::names;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::SwingAnimation;
use hybrid_protocol::packets::play::serverbound::Hand;
use hybrid_world::entity::EntityId;

use super::memory::MemoryStatus as S;
use super::memory::MemoryType as M;

mod one_shots;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use one_shots::*;
mod run;
mod spec;
pub use run::*;

use super::{
    Brain, MemValue, MemoryStatus, MemoryType, Tick, Tracker, WalkTarget, brain, brain_ref, sensing,
};
use crate::mob::Kind;
use crate::output::Effect;

pub use crate::state::mob::brain::behavior::{
    Behavior, Cond, EntityPred, FamBehavior, Finder, PanicMode, Status, StrollMode,
};

/// How a behaviour runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// `OneShot`: triggers once, stops on the next tick.
    OneShot,
    /// `Behavior`: entry conditions, a random duration, start/tick/stop.
    Timed,
    /// `DoNothing`.
    Idle,
    /// `GateBehavior`.
    Gate,
}

/// A behaviour to add to a brain: the value, its duration and its children.
#[derive(Debug)]
pub struct Spec {
    behavior: Behavior,
    min: i32,
    max: i32,
    children: Vec<(Spec, i32)>,
}

/// The shape of a behaviour.
pub fn shape(b: &Behavior) -> Shape {
    match b {
        Behavior::Gate { .. } => Shape::Gate,
        Behavior::DoNothing => Shape::Idle,
        Behavior::Swim { .. }
        | Behavior::LookAtTargetSink
        | Behavior::MoveToTargetSink { .. }
        | Behavior::CountDownCooldown(_)
        | Behavior::AnimalPanic { .. }
        | Behavior::AnimalMakeLove { .. }
        | Behavior::FollowTemptation { .. }
        | Behavior::RandomLookAround { .. } => Shape::Timed,
        Behavior::Fam(FamBehavior::Brainy(b)) => crate::mob::fam::brainy::behavior_shape(b),
        Behavior::Fam(FamBehavior::Mount(b)) => crate::mob::fam::mount::behavior_shape(b),
        Behavior::Fam(FamBehavior::Village(b)) => crate::mob::fam::village::behavior_shape(b),
        Behavior::Fam(FamBehavior::Warden(b)) => crate::mob::boss::warden::ai::behavior_shape(b),
        _ => Shape::OneShot,
    }
}

/// The memories a behaviour requires (`getRequiredMemories` / the declarative instances).
pub fn requirements(b: &Behavior) -> &'static [(MemoryType, MemoryStatus)] {
    match b {
        Behavior::Gate { entry, .. } => entry,
        Behavior::TriggerGate { .. }
        | Behavior::TriggerIf(_)
        | Behavior::Check(_)
        | Behavior::Sequence
        | Behavior::Swim { .. }
        | Behavior::DoNothing
        | Behavior::BecomePassive { .. }
        | Behavior::EraseMemoryIf { .. }
        | Behavior::CopyMemoryWithExpiry { .. }
        | Behavior::WalkAwayFrom { .. }
        | Behavior::CountDownCooldown(_) => dynamic_requirements(b),
        Behavior::LookAtTargetSink => &[(M::LookTarget, S::ValuePresent)],
        Behavior::MoveToTargetSink { .. } => &[
            (M::CantReachWalkTargetSince, S::Registered),
            (M::Path, S::ValueAbsent),
            (M::WalkTarget, S::ValuePresent),
        ],
        Behavior::StartAttacking { .. } => &[
            (M::AttackTarget, S::ValueAbsent),
            (M::CantReachWalkTargetSince, S::Registered),
        ],
        Behavior::StopAttackingIfTargetInvalid { .. } => &[
            (M::AttackTarget, S::ValuePresent),
            (M::CantReachWalkTargetSince, S::Registered),
        ],
        Behavior::WalkToAttackTarget { .. } => &[
            (M::WalkTarget, S::Registered),
            (M::LookTarget, S::Registered),
            (M::AttackTarget, S::ValuePresent),
            (M::NearestVisibleLivingEntities, S::Registered),
        ],
        Behavior::MeleeAttack { .. } => &[
            (M::LookTarget, S::Registered),
            (M::AttackTarget, S::ValuePresent),
            (M::AttackCoolingDown, S::ValueAbsent),
            (M::NearestVisibleLivingEntities, S::ValuePresent),
        ],
        Behavior::LookAtEntity { .. } | Behavior::LookAtEntitySometimes { .. } => &[
            (M::LookTarget, S::ValueAbsent),
            (M::NearestVisibleLivingEntities, S::ValuePresent),
        ],
        Behavior::Stroll { .. } => &[(M::WalkTarget, S::ValueAbsent)],
        Behavior::WalkToLookTarget { .. } => &[
            (M::WalkTarget, S::ValueAbsent),
            (M::LookTarget, S::ValuePresent),
        ],
        Behavior::AnimalPanic { .. } => {
            &[(M::IsPanicking, S::Registered), (M::HurtBy, S::Registered)]
        }
        Behavior::AnimalMakeLove { .. } => &[
            (M::NearestVisibleLivingEntities, S::ValuePresent),
            (M::BreedTarget, S::ValueAbsent),
            (M::WalkTarget, S::Registered),
            (M::LookTarget, S::Registered),
            (M::IsPanicking, S::ValueAbsent),
        ],
        Behavior::FollowTemptation { .. } => &[
            (M::LookTarget, S::Registered),
            (M::WalkTarget, S::Registered),
            (M::TemptationCooldownTicks, S::ValueAbsent),
            (M::TemptingPlayer, S::ValuePresent),
            (M::BreedTarget, S::ValueAbsent),
            (M::IsPanicking, S::ValueAbsent),
        ],
        Behavior::BabyFollowAdult { .. } => &[
            (M::NearestVisibleAdult, S::ValuePresent),
            (M::LookTarget, S::Registered),
            (M::WalkTarget, S::ValueAbsent),
        ],
        Behavior::GoToWantedItem { interrupt, .. } => {
            if *interrupt {
                &[
                    (M::LookTarget, S::Registered),
                    (M::WalkTarget, S::Registered),
                    (M::NearestVisibleWantedItem, S::ValuePresent),
                    (M::ItemPickupCooldownTicks, S::Registered),
                ]
            } else {
                &[
                    (M::LookTarget, S::Registered),
                    (M::WalkTarget, S::ValueAbsent),
                    (M::NearestVisibleWantedItem, S::ValuePresent),
                    (M::ItemPickupCooldownTicks, S::Registered),
                ]
            }
        }
        Behavior::StopBeingAngryIfTargetDead => &[(M::AngryAt, S::ValuePresent)],
        Behavior::InteractWithDoor { .. } => &[
            (M::Path, S::ValuePresent),
            (M::DoorsToClose, S::Registered),
            (M::NearestLivingEntities, S::Registered),
        ],
        Behavior::TryFindLand { .. } | Behavior::TryFindWater { .. } => &[
            (M::AttackTarget, S::ValueAbsent),
            (M::WalkTarget, S::ValueAbsent),
            (M::LookTarget, S::Registered),
        ],
        Behavior::RandomLookAround { .. } => &[
            (M::LookTarget, S::ValueAbsent),
            (M::GazeCooldownTicks, S::ValueAbsent),
        ],
        Behavior::StrollToPoi { .. }
        | Behavior::StrollAroundPoi { .. }
        | Behavior::InteractWith { .. }
        | Behavior::GoToTargetLocation { .. } => dynamic_requirements(b),
        Behavior::SetLookAndInteract { .. } => &[
            (M::LookTarget, S::Registered),
            (M::InteractionTarget, S::ValueAbsent),
            (M::NearestVisibleLivingEntities, S::ValuePresent),
        ],
        Behavior::BackUpIfTooClose { .. } => &[
            (M::WalkTarget, S::ValueAbsent),
            (M::LookTarget, S::Registered),
            (M::AttackTarget, S::ValuePresent),
            (M::NearestVisibleLivingEntities, S::ValuePresent),
        ],
        Behavior::Mount { .. } => &[
            (M::LookTarget, S::Registered),
            (M::WalkTarget, S::ValueAbsent),
            (M::RideTarget, S::ValuePresent),
        ],
        Behavior::Dismount { .. } => &[(M::RideTarget, S::Registered)],
        Behavior::Fam(FamBehavior::Brainy(b)) => crate::mob::fam::brainy::behavior_requirements(b),
        Behavior::Fam(FamBehavior::Mount(b)) => crate::mob::fam::mount::behavior_requirements(b),
        Behavior::Fam(FamBehavior::Village(b)) => {
            crate::mob::fam::village::behavior_requirements(b)
        }
        Behavior::Fam(FamBehavior::Warden(b)) => {
            crate::mob::boss::warden::ai::behavior_requirements(b)
        }
    }
}

/// Requirements that depend on the behaviour's memory parameters.
fn dynamic_requirements(b: &Behavior) -> &'static [(MemoryType, MemoryStatus)] {
    match *b {
        Behavior::BecomePassive { memory, .. } => passive_requirements(memory),
        Behavior::EraseMemoryIf { memory, .. } | Behavior::CountDownCooldown(memory) => {
            present(memory)
        }
        Behavior::CopyMemoryWithExpiry { source, target, .. } => copy_requirements(source, target),
        Behavior::WalkAwayFrom { memory, .. }
        | Behavior::StrollToPoi { memory, .. }
        | Behavior::StrollAroundPoi { memory, .. } => away_requirements(memory),
        Behavior::InteractWith { memory, .. } => interact_requirements(memory),
        Behavior::GoToTargetLocation { memory, .. } => location_requirements(memory),
        _ => &[],
    }
}

/// `[(memory, VALUE_PRESENT)]` for any memory type.
pub fn present(m: MemoryType) -> &'static [(MemoryType, MemoryStatus)] {
    static TABLE: std::sync::OnceLock<Vec<[(MemoryType, MemoryStatus); 1]>> =
        std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        MemoryType::ALL
            .iter()
            .map(|&m| [(m, S::ValuePresent)])
            .collect()
    });
    &t[m as usize]
}

fn passive_requirements(m: MemoryType) -> &'static [(MemoryType, MemoryStatus)] {
    static TABLE: std::sync::OnceLock<Vec<[(MemoryType, MemoryStatus); 3]>> =
        std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        MemoryType::ALL
            .iter()
            .map(|&m| {
                [
                    (M::AttackTarget, S::Registered),
                    (M::Pacified, S::ValueAbsent),
                    (m, S::ValuePresent),
                ]
            })
            .collect()
    });
    &t[m as usize]
}

fn interact_requirements(m: MemoryType) -> &'static [(MemoryType, MemoryStatus)] {
    static TABLE: std::sync::OnceLock<Vec<[(MemoryType, MemoryStatus); 4]>> =
        std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        MemoryType::ALL
            .iter()
            .map(|&m| {
                [
                    (m, S::Registered),
                    (M::LookTarget, S::Registered),
                    (M::WalkTarget, S::ValueAbsent),
                    (M::NearestVisibleLivingEntities, S::ValuePresent),
                ]
            })
            .collect()
    });
    &t[m as usize]
}

fn location_requirements(m: MemoryType) -> &'static [(MemoryType, MemoryStatus)] {
    static TABLE: std::sync::OnceLock<Vec<[(MemoryType, MemoryStatus); 4]>> =
        std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        MemoryType::ALL
            .iter()
            .map(|&m| {
                [
                    (m, S::ValuePresent),
                    (M::AttackTarget, S::ValueAbsent),
                    (M::WalkTarget, S::ValueAbsent),
                    (M::LookTarget, S::Registered),
                ]
            })
            .collect()
    });
    &t[m as usize]
}

fn away_requirements(m: MemoryType) -> &'static [(MemoryType, MemoryStatus)] {
    static TABLE: std::sync::OnceLock<Vec<[(MemoryType, MemoryStatus); 2]>> =
        std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        MemoryType::ALL
            .iter()
            .map(|&m| [(M::WalkTarget, S::Registered), (m, S::ValuePresent)])
            .collect()
    });
    &t[m as usize]
}

/// The requirements of a `CopyMemoryWithExpiry` pair: immutable rows, one row of targets
/// per source, built the first time a brain uses that source.
type Requirements = &'static [(MemoryType, MemoryStatus)];

fn copy_requirements(source: MemoryType, target: MemoryType) -> Requirements {
    type Row = Vec<[(MemoryType, MemoryStatus); 2]>;
    static TABLE: [std::sync::OnceLock<Row>; super::memory::MEMORY_COUNT] =
        [const { std::sync::OnceLock::new() }; super::memory::MEMORY_COUNT];
    let row = TABLE[source as usize].get_or_init(|| {
        MemoryType::ALL
            .iter()
            .map(|&d| [(source, S::ValuePresent), (d, S::ValueAbsent)])
            .collect()
    });
    &row[target as usize]
}

// --- The protocol ------------------------------------------------------------------------

fn node_copy(t: &Tick<'_, '_>, node: u16) -> Option<super::Node> {
    let b = t.mob_ref().brain.as_deref()?;
    let n = b.nodes.get(usize::from(node))?;
    Some(super::Node {
        behavior: n.behavior,
        end: n.end,
        min_duration: n.min_duration,
        max_duration: n.max_duration,
        children: Vec::new(),
        random: None,
    })
}

fn children(t: &Tick<'_, '_>, node: u16) -> ([super::Child; super::MAX_CHILDREN], usize) {
    let mut out = [super::Child {
        node: 0,
        weight: 0,
        rand_weight: 0.0,
    }; super::MAX_CHILDREN];
    let Some(n) = t
        .mob_ref()
        .brain
        .as_deref()
        .and_then(|b| b.nodes.get(usize::from(node)))
    else {
        return (out, 0);
    };
    let len = n.children.len();
    out[..len].copy_from_slice(&n.children);
    (out, len)
}

fn alive(t: &Tick<'_, '_>) -> bool {
    t.exists() && t.mob_ref().brain.is_some()
}

fn write(t: &mut Tick<'_, '_>, node: u16, f: impl FnOnce(&mut super::Node)) {
    if !alive(t) {
        return;
    }
    if let Some(n) = brain(t).nodes.get_mut(usize::from(node)) {
        f(n);
    }
}

fn set_status(t: &mut Tick<'_, '_>, node: u16, status: Status) {
    if alive(t) {
        brain(t).set_status(node, status);
    }
}

fn status(t: &Tick<'_, '_>, node: u16) -> Status {
    t.mob_ref()
        .brain
        .as_deref()
        .map_or(Status::Stopped, |b| b.status(node))
}

/// `ShufflingList.shuffle` with the list's own random.
fn shuffle(t: &mut Tick<'_, '_>, node: u16) {
    if !alive(t) {
        return;
    }
    let level = t.level;
    let Some(n) = brain(t).nodes.get_mut(usize::from(node)) else {
        return;
    };
    let shuffled = matches!(
        n.behavior,
        Behavior::Gate { shuffled: true, .. } | Behavior::TriggerGate { shuffled: true, .. }
    );
    if !shuffled {
        return;
    }
    let random = n.random.get_or_insert_with(|| {
        Box::new(hybrid_base::random::LegacyRandom::new(
            level.seeds.shuffle_seed(),
        ))
    });
    for c in &mut n.children {
        let r = random.next_float();
        let w = c.weight as f32;
        c.rand_weight = -hybrid_base::jmath::pow(f64::from(r), f64::from(1.0 / w));
    }
    // `List.sort` is stable, like `sort_by`.
    n.children
        .sort_by(|a, b| a.rand_weight.total_cmp(&b.rand_weight));
}

/// `tryStart`.
pub fn try_start(t: &mut Tick<'_, '_>, node: u16, now: i64) -> bool {
    let Some(n) = node_copy(t, node) else {
        return false;
    };
    match shape(&n.behavior) {
        Shape::OneShot => {
            if trigger(t, node, now) {
                set_status(t, node, Status::Running);
                true
            } else {
                false
            }
        }
        Shape::Idle => {
            let d = start_duration(t, &n);
            set_status(t, node, Status::Running);
            write(t, node, |x| x.end = now + i64::from(d));
            true
        }
        Shape::Timed => {
            let mut b = n.behavior;
            if !brain_ref(t).check_all(requirements(&b)) {
                return false;
            }
            let ok = check_extra(t, &mut b);
            if !alive(t) {
                return false;
            }
            if !ok {
                write(t, node, |x| x.behavior = b);
                return false;
            }
            let d = start_duration(t, &n);
            set_status(t, node, Status::Running);
            write(t, node, |x| x.end = now + i64::from(d));
            start(t, &mut b, now);
            write(t, node, |x| x.behavior = b);
            true
        }
        Shape::Gate => {
            let Behavior::Gate {
                entry,
                shuffled,
                run_one,
                ..
            } = n.behavior
            else {
                return false;
            };
            if !brain_ref(t).check_all(entry) {
                return false;
            }
            set_status(t, node, Status::Running);
            if shuffled {
                shuffle(t, node);
            }
            let (list, len) = children(t, node);
            for c in &list[..len] {
                if !alive(t) {
                    break;
                }
                if status(t, c.node) == Status::Stopped && try_start(t, c.node, now) && run_one {
                    break;
                }
            }
            true
        }
    }
}

/// `tickOrStop`.
pub fn tick_or_stop(t: &mut Tick<'_, '_>, node: u16, now: i64) {
    let Some(n) = node_copy(t, node) else {
        return;
    };
    match shape(&n.behavior) {
        Shape::OneShot => do_stop(t, node, now),
        Shape::Idle => {
            if now > n.end {
                do_stop(t, node, now);
            }
        }
        Shape::Timed => {
            let mut b = n.behavior;
            let timed_out = !no_timeout(&b) && now > n.end;
            if !timed_out && can_still_use(t, &mut b, now) {
                tick(t, &mut b, now);
                write(t, node, |x| x.behavior = b);
            } else {
                write(t, node, |x| x.behavior = b);
                do_stop(t, node, now);
            }
        }
        Shape::Gate => {
            let (list, len) = children(t, node);
            for c in &list[..len] {
                if !alive(t) {
                    return;
                }
                if status(t, c.node) == Status::Running {
                    tick_or_stop(t, c.node, now);
                }
            }
            if alive(t)
                && list[..len]
                    .iter()
                    .all(|c| status(t, c.node) != Status::Running)
            {
                do_stop(t, node, now);
            }
        }
    }
}

/// `doStop`.
pub fn do_stop(t: &mut Tick<'_, '_>, node: u16, now: i64) {
    let Some(n) = node_copy(t, node) else {
        return;
    };
    set_status(t, node, Status::Stopped);
    match shape(&n.behavior) {
        Shape::OneShot | Shape::Idle => {}
        Shape::Timed => {
            let mut b = n.behavior;
            if alive(t) {
                brain(t).stop_timed_out = now > n.end;
            }
            stop(t, &mut b, now);
            write(t, node, |x| x.behavior = b);
        }
        Shape::Gate => {
            let (list, len) = children(t, node);
            for c in &list[..len] {
                if alive(t) && status(t, c.node) == Status::Running {
                    do_stop(t, c.node, now);
                }
            }
            if let Behavior::Gate { exit, .. } = n.behavior
                && alive(t)
            {
                for &m in exit {
                    brain(t).erase(m);
                }
            }
        }
    }
}

/// `Trigger.trigger` of a one shot: the declarative memory checks, then the body.
pub fn trigger(t: &mut Tick<'_, '_>, node: u16, now: i64) -> bool {
    let Some(n) = node_copy(t, node) else {
        return false;
    };
    let mut b = n.behavior;
    if !brain_ref(t).check_all(requirements(&b)) {
        return false;
    }
    let r = match b {
        Behavior::TriggerIf(cond) => {
            if !cond(t) {
                return false;
            }
            let (list, len) = children(t, node);
            len > 0 && trigger(t, list[0].node, now)
        }
        Behavior::Check(cond) => cond(t),
        Behavior::Sequence => {
            let (list, len) = children(t, node);
            list[..len]
                .iter()
                .all(|c| alive(t) && trigger(t, c.node, now))
        }
        Behavior::TriggerGate { shuffled, run_one } => {
            if shuffled {
                shuffle(t, node);
            }
            let (list, len) = children(t, node);
            for c in &list[..len] {
                if !alive(t) {
                    break;
                }
                if trigger(t, c.node, now) && run_one {
                    break;
                }
            }
            true
        }
        _ => one_shot(t, &mut b, now),
    };
    write(t, node, |x| x.behavior = b);
    r
}

fn no_timeout(b: &Behavior) -> bool {
    match b {
        Behavior::CountDownCooldown(_) | Behavior::FollowTemptation { .. } => true,
        Behavior::Fam(FamBehavior::Brainy(b)) => crate::mob::fam::brainy::behavior_no_timeout(b),
        Behavior::Fam(FamBehavior::Mount(b)) => crate::mob::fam::mount::behavior_no_timeout(b),
        Behavior::Fam(FamBehavior::Village(b)) => crate::mob::fam::village::behavior_no_timeout(b),
        Behavior::Fam(FamBehavior::Warden(b)) => {
            crate::mob::boss::warden::ai::behavior_no_timeout(b)
        }
        _ => false,
    }
}

// --- Helpers --------------------------------------------------------------------------------

/// The position of a living entity or item (`position()`).
pub fn entity_pos(t: &Tick<'_, '_>, id: EntityId) -> Option<Vec3> {
    t.ents.store.get(id).map(|e| e.pos())
}

/// Whether the entity exists and is alive.
pub fn is_alive(t: &Tick<'_, '_>, id: EntityId) -> bool {
    if let Some(m) = t.ents.mob(id) {
        return m.is_alive();
    }
    if let Some(p) = t.ents.player(id) {
        return !p.survival.is_dead_or_dying();
    }
    t.ents.store.get(id).is_some()
}

fn tracker_eye_y(t: &Tick<'_, '_>, id: EntityId, e: &hybrid_world::entity::EntityRef<'_>) -> f64 {
    t.other(id).map_or_else(
        || e.pos().y + f64::from(e.kind().info().eye_height),
        |o| o.eye_y,
    )
}

/// Where a tracked entity that left the world was (at its eyes for `eye`): Vanilla's
/// `EntityTracker` holds the removed entity.
#[cold]
fn left_pos(t: &Tick<'_, '_>, id: EntityId, eye: bool) -> Option<Vec3> {
    let (kind, mut pos) = t.ents.look_candidate(id)?;
    if eye {
        pos.y += f64::from(kind.info().eye_height);
    }
    Some(pos)
}

/// `PositionTracker.currentPosition`.
pub fn tracker_pos(t: &Tick<'_, '_>, tr: &Tracker) -> Option<Vec3> {
    match *tr {
        Tracker::Block { center, .. } => Some(center),
        Tracker::Entity { id, track_eye, .. } => {
            let Some(e) = t.ents.store.get(id) else {
                return left_pos(t, id, track_eye);
            };
            if track_eye {
                let eye = tracker_eye_y(t, id, &e);
                Some(Vec3::new(e.pos().x, eye, e.pos().z))
            } else {
                Some(e.pos())
            }
        }
    }
}

/// `PositionTracker.currentBlockPosition`.
pub fn tracker_block(t: &Tick<'_, '_>, tr: &Tracker) -> Option<BlockPos> {
    match *tr {
        Tracker::Block { pos, .. } => Some(pos),
        Tracker::Entity { id, target_eye, .. } => {
            let Some(e) = t.ents.store.get(id) else {
                return left_pos(t, id, target_eye).map(|p| BlockPos::containing(p.x, p.y, p.z));
            };
            let p = e.pos();
            let y = if target_eye {
                tracker_eye_y(t, id, &e)
            } else {
                p.y
            };
            Some(BlockPos::containing(p.x, y, p.z))
        }
    }
}

/// `PositionTracker.isVisibleBy(body)`.
pub fn tracker_visible(t: &mut Tick<'_, '_>, tr: &Tracker) -> bool {
    match *tr {
        Tracker::Block { .. } => true,
        Tracker::Entity { id, .. } => {
            let living = t.ents.player(id).is_some() || t.ents.mob(id).is_some();
            if !living {
                return t.ents.store.get(id).is_some();
            }
            is_alive(t, id) && sensing::visible_contains(t, id)
        }
    }
}

/// `distanceToSqr(entity)`.
pub fn dist_sqr(t: &Tick<'_, '_>, id: EntityId) -> f64 {
    entity_pos(t, id).map_or(f64::MAX, |p| t.pos().distance_to_sqr(p))
}

/// `closerThan(entity, distance)`.
pub fn closer_than(t: &Tick<'_, '_>, id: EntityId, d: f64) -> bool {
    dist_sqr(t, id) < d * d
}

/// The mob's brain is in another mob: run `f` on it.
pub fn other_brain(t: &mut Tick<'_, '_>, id: EntityId, f: impl FnOnce(&mut Brain)) {
    if let Some(b) = t.ents.mob_mut(id).and_then(|m| m.brain.as_deref_mut()) {
        f(b);
    }
}

/// `BehaviorUtils.setWalkAndLookTargetMemories(walker, tracker, speed, closeEnough)` for the
/// ticking mob.
pub fn set_walk_and_look(t: &mut Tick<'_, '_>, target: Tracker, speed: f32, close: i32) {
    let b = brain(t);
    b.set(M::LookTarget, MemValue::Look(target));
    b.set(
        M::WalkTarget,
        MemValue::Walk(WalkTarget {
            target,
            speed,
            close_enough: close,
        }),
    );
}

/// `BehaviorUtils.lockGazeAndWalkToEachOther`.
pub fn lock_gaze_and_walk_to_each_other(
    t: &mut Tick<'_, '_>,
    other: EntityId,
    speed: f32,
    close: i32,
) {
    let me = t.id;
    brain(t).set(M::LookTarget, MemValue::Look(Tracker::entity(other, true)));
    other_brain(t, other, |b| {
        b.set(M::LookTarget, MemValue::Look(Tracker::entity(me, true)));
    });
    set_walk_and_look(t, Tracker::entity(other, true), speed, close);
    other_brain(t, other, |b| {
        let target = Tracker::entity(me, true);
        b.set(M::LookTarget, MemValue::Look(target));
        b.set(
            M::WalkTarget,
            MemValue::Walk(WalkTarget {
                target,
                speed,
                close_enough: close,
            }),
        );
    });
}

/// `BehaviorUtils.getLivingEntityFromUUIDMemory`: a player by UUID, or a mob within the
/// follow range.
pub fn living_from_uuid(t: &mut Tick<'_, '_>, uuid: u128) -> Option<EntityId> {
    if let Some(p) = t.ents.player_by_uuid(uuid) {
        return Some(p);
    }
    let r = t.mob_ref().attrs.follow_range.max(16.0) * 2.0;
    let area = t.aabb().inflate(r, r, r);
    let mut found = None;
    let ents = &*t.ents;
    ents.store.for_each_in(&area, false, |id| {
        if found.is_none()
            && ents.mob(id).is_some()
            && ents.store.get(id).is_some_and(|e| e.uuid() == uuid)
        {
            found = Some(id);
        }
    });
    found
}

/// `Mob.swing(hand, SwingAnimation.DEFAULT)`: a whack of 6 ticks.
pub fn swing(t: &mut Tick<'_, '_>, off_hand: bool) {
    let hand = if off_hand {
        Hand::OffHand
    } else {
        Hand::MainHand
    };
    send_swing(t, hand, SWING_WHACK, DEFAULT_SWING_TICKS);
}

/// `Mob.swingForAttack(MAIN_HAND)`: the main hand item's `attack_animation` (spears stab),
/// `SwingAnimation.DEFAULT` without one.
pub fn swing_for_attack(t: &mut Tick<'_, '_>) {
    let held = t
        .mob_ref()
        .equipment
        .get(crate::item::EquipmentSlot::MainHand);
    let (kind, ticks) = if held.is_empty() {
        (SWING_WHACK, DEFAULT_SWING_TICKS)
    } else {
        let info = crate::item::item_id(held).info();
        // Only spears have an `attack_animation` component: a stab.
        let kind = if info.piercing_weapon.is_some() {
            SWING_STAB
        } else {
            SWING_WHACK
        };
        (kind, crate::item::attack_animation_ticks(held))
    };
    send_swing(t, Hand::MainHand, kind, ticks);
}

/// `SwingAnimationType.WHACK`.
const SWING_WHACK: i32 = 1;
/// `SwingAnimationType.STAB`.
const SWING_STAB: i32 = 2;
/// `SwingAnimation.DEFAULT.duration`.
const DEFAULT_SWING_TICKS: i32 = 6;

/// `LivingEntity.swing`: `swing_animation` to the players tracking the mob. Never `animate`:
/// its action 0 is `WAKE_UP`, which a 26.3 client applies to a player and disconnects with
/// "Network Protocol Error" on any other entity (#243).
fn send_swing(t: &mut Tick<'_, '_>, hand: Hand, kind: i32, duration: i32) {
    let id = t.id;
    send_swing_with(t.ents, t.env.out, id, hand, kind, duration);
}

/// `swing(hand, SwingAnimation.DEFAULT)` of a mob outside its tick (an interaction).
pub fn send_swing_of(
    ents: &crate::state::Entities,
    out: &mut Vec<Effect>,
    id: EntityId,
    hand: Hand,
) {
    send_swing_with(ents, out, id, hand, SWING_WHACK, DEFAULT_SWING_TICKS);
}

fn send_swing_with(
    ents: &crate::state::Entities,
    out: &mut Vec<Effect>,
    id: EntityId,
    hand: Hand,
    kind: i32,
    duration: i32,
) {
    let Some(e) = ents.store.get(id) else {
        return;
    };
    let entity_id = e.network_id().0;
    out.push(Effect::Tracking {
        entity: id,
        with_self: false,
        packet: SharedPacket::of(&SwingAnimation {
            entity_id,
            hand,
            kind,
            duration,
        }),
    });
}

/// The range of a held projectile weapon the mob can use (`isWithinAttackRange`): crossbow
/// piglins 8.
fn projectile_range(t: &Tick<'_, '_>) -> Option<f64> {
    let m = t.mob_ref();
    let held = m.equipment.get(crate::item::EquipmentSlot::MainHand);
    if held.is_empty() {
        return None;
    }
    let name = crate::item::item_id(held).name();
    (m.kind == Kind::Piglin && name == names::item::CROSSBOW).then_some(8.0)
}

/// `BehaviorUtils.isWithinAttackRange(body, target, margin)`.
pub fn within_attack_range(t: &Tick<'_, '_>, target: EntityId, margin: i32) -> bool {
    match projectile_range(t) {
        Some(range) => closer_than(t, target, range - f64::from(margin)),
        None => crate::mob::goals::within_melee_range(t, target),
    }
}

/// `isHoldingUsableNonMeleeWeapon`.
fn holding_non_melee_weapon(t: &Tick<'_, '_>) -> bool {
    projectile_range(t).is_some()
}

/// `BehaviorUtils.isOtherTargetMuchFurtherAwayThanCurrentAttackTarget`.
pub fn much_further_than_target(t: &Tick<'_, '_>, other: EntityId, further: f64) -> bool {
    let Some(current) = brain_ref(t).entity(M::AttackTarget) else {
        return false;
    };
    let d_current = dist_sqr(t, current);
    let d_other = dist_sqr(t, other);
    d_other > d_current + further * further
}

/// `BehaviorUtils.getNearestTarget(body, optional, other)`.
pub fn nearest_target(t: &Tick<'_, '_>, a: Option<EntityId>, b: EntityId) -> EntityId {
    match a {
        None => b,
        Some(a) => {
            if dist_sqr(t, a) < dist_sqr(t, b) {
                a
            } else {
                b
            }
        }
    }
}

/// `LivingEntity.canAttack` for the brain (players in survival/adventure outside peaceful,
/// living mobs).
pub fn can_attack(t: &Tick<'_, '_>, target: EntityId) -> bool {
    crate::mob::goals::can_attack(t, target)
}

// --- Behaviour bodies -----------------------------------------------------------------------

#[cfg(test)]
mod tests;

/// `Behavior.tryStart`'s duration: `minDuration + nextInt(maxDuration + 1 - minDuration)` in
/// Java's wrapping `int` arithmetic: an `Integer.MAX_VALUE` maximum must not overflow.
fn start_duration(t: &mut Tick<'_, '_>, n: &super::Node) -> i32 {
    let bound = n.max_duration.wrapping_add(1).wrapping_sub(n.min_duration);
    n.min_duration
        .wrapping_add(t.env.random.next_int_bounded(bound))
}
