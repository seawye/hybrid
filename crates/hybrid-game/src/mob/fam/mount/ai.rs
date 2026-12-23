//! The brains of the family (`CamelAi`, `HappyGhastAi`, `NautilusAi`, `ZombieNautilusAi`,
//! `AllayAi`, `CopperGolemAi`, `BreezeAi`, `CreakingAi`) and the family's own behaviours
//! (`CamelAi.RandomSitting`, `GoAndGiveItemsToTarget`, `StayCloseToTarget`, `ChargeAttack`,
//! the breeze's `Shoot`, `LongJump`, `ShootWhenStuck`, `Slide`) and sensor
//! (`BreezeAttackEntitySensor`).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::names;
use hybrid_nbt::Compound;
use hybrid_world::entity::{EntityId, Pose};

use super::{Behavior, Sensor};

use crate::mob::brain::behavior::{
    self as b, Behavior as B, FamBehavior, PanicMode, Spec, StrollMode,
};
use crate::mob::brain::sensor::{FamSensor, SensorKind};
use crate::mob::brain::{
    self, Activity, ActivitySpec, Brain, BrainSpec, MemValue, MemoryStatus as S, MemoryType as M,
    brain_ref, sensing,
};
use crate::mob::{Kind, MobData, Tick};
use crate::state::damage::tag;

mod behaviors;
pub use behaviors::*;

// --- Brain setup --------------------------------------------------------------------------

fn fam(b: Behavior) -> Spec {
    Spec::fam(FamBehavior::Mount(b))
}

fn install(m: &mut MobData, spec: BrainSpec) {
    let brain = Brain::new(spec, &mut m.random);
    m.brain = Some(Box::new(brain));
}

/// A player (`SetEntityLookTargetSometimes.create(EntityType.PLAYER, ...)`).
fn is_player(t: &Tick<'_, '_>, id: EntityId) -> bool {
    t.ents.player(id).is_some()
}

/// `AnimalPanic(speed, flyHeight)`: flees through the air.
fn fly_panic(speed: f32, fly_height: i32) -> Spec {
    Spec::timed(
        B::AnimalPanic {
            speed,
            mode: PanicMode::Fly(fly_height),
            causes: tag::PANIC_CAUSES,
            on_start: None,
        },
        100,
        120,
    )
}

/// `BabyFollowAdult.create(range, speed, memory, targetEyeHeight)`.
fn follow_adult(min: i32, max: i32, speed: f32, memory: M, target_eye: bool) -> Spec {
    Spec::of(B::BabyFollowAdult {
        min,
        max,
        speed,
        memory,
        target_eye,
        speed_fn: None,
    })
}

/// Whether a camel may walk (`not(Camel::refuseToMove)`).
fn camel_moves(t: &mut Tick<'_, '_>) -> bool {
    let now = t.game_time();
    !super::camel::refuse_to_move(t.mob_ref(), now)
}

/// `FollowTemptation(.., mob -> mob.isBaby() ? 2.5 : 3.5)` of camels and nautiluses.
fn baby_tempt(mut spec: Spec) -> Spec {
    spec.set_close_fn(|t| if t.mob_ref().baby { 2.5 } else { 3.5 });
    spec
}

/// `Camel` brain: `CamelAi`.
pub fn camel_brain(m: &mut MobData) {
    let core = ActivitySpec::new(
        Activity::Core,
        0,
        vec![
            Spec::swim(0.8),
            // `CamelPanic`: the standing up is in the camel's hurt, the mob controlled check in
            // the panic's start check.
            Spec::animal_panic(4.0),
            Spec::look_at_target_sink(45, 90),
            Spec::move_to_target_sink(),
            Spec::count_down(M::TemptationCooldownTicks),
            Spec::count_down(M::GazeCooldownTicks),
        ],
    );
    let partner = m.kind;
    let idle = ActivitySpec::with_priorities(
        Activity::Idle,
        vec![
            (
                0,
                Spec::look_at_entity_sometimes(Some(is_player), 6.0, 30, 60),
            ),
            (1, Spec::make_love(partner, 1.0, 2)),
            (
                2,
                Spec::run_one(vec![
                    (baby_tempt(Spec::follow_temptation(|_| 2.5, 3.5, false)), 1),
                    (
                        Spec::trigger_if(
                            camel_moves,
                            follow_adult(5, 16, 2.5, M::NearestVisibleAdult, false),
                        ),
                        1,
                    ),
                ]),
            ),
            (3, Spec::random_look_around(150, 250, 30.0, 0.0, 0.0)),
            (
                4,
                Spec::run_one_if(
                    &[(M::WalkTarget, S::ValueAbsent)],
                    vec![
                        (Spec::trigger_if(camel_moves, Spec::stroll(2.0)), 1),
                        (
                            Spec::trigger_if(camel_moves, Spec::walk_to_look_target(2.0, 3)),
                            1,
                        ),
                        (
                            fam(Behavior::CamelSitting {
                                min_pose_ticks: 400,
                            }),
                            1,
                        ),
                        (Spec::do_nothing(30, 60), 1),
                    ],
                ),
            ),
        ],
    );
    install(
        m,
        BrainSpec {
            sensors: vec![
                SensorKind::NearestLivingEntities,
                SensorKind::HurtBy,
                SensorKind::Tempting(None),
                SensorKind::NearestAdult,
            ],
            activities: vec![core, idle],
            ..BrainSpec::default()
        },
    );
}

/// The ghastling brain: `HappyGhastAi`.
pub fn happy_ghast_brain(m: &mut MobData) {
    let core = ActivitySpec::new(
        Activity::Core,
        0,
        vec![
            Spec::swim(0.8),
            fly_panic(2.0, 0),
            Spec::look_at_target_sink(45, 90),
            Spec::move_to_target_sink(),
            Spec::count_down(M::TemptationCooldownTicks),
        ],
    );
    let idle = ActivitySpec::with_priorities(
        Activity::Idle,
        vec![
            (1, Spec::follow_temptation(|_| 1.25, 3.0, true)),
            (2, follow_adult(3, 16, 1.1, M::NearestVisiblePlayer, true)),
            (3, follow_adult(3, 16, 1.1, M::NearestVisibleAdult, true)),
            (
                4,
                Spec::run_one(vec![
                    (Spec::stroll_mode(1.0, 10, 7, StrollMode::Fly), 1),
                    (Spec::walk_to_look_target(1.0, 3), 1),
                ]),
            ),
        ],
    );
    let panic = ActivitySpec::with_priorities(Activity::Panic, Vec::new())
        .requires(&[(M::IsPanicking, S::ValuePresent)]);
    install(
        m,
        BrainSpec {
            sensors: vec![
                SensorKind::NearestLivingEntities,
                SensorKind::HurtBy,
                SensorKind::Tempting(None),
                SensorKind::NearestAdultAnyType,
                SensorKind::NearestPlayers,
            ],
            activities: vec![core, idle, panic],
            ..BrainSpec::default()
        },
    );
}

/// The nautilus brains: `NautilusAi` and `ZombieNautilusAi`.
pub fn nautilus_brain(m: &mut MobData) {
    let zombie = m.kind == Kind::ZombieNautilus;
    let mut core = vec![
        Spec::look_at_target_sink(45, 90),
        Spec::move_to_target_sink(),
        Spec::count_down(M::TemptationCooldownTicks),
        Spec::count_down(M::ChargeCooldownTicks),
        Spec::count_down(M::AttackTargetCooldown),
    ];
    if !zombie {
        core.insert(0, Spec::animal_panic(1.6));
    }
    let wander = || {
        Spec::gate(
            &[(M::WalkTarget, S::ValueAbsent)],
            &[],
            false,
            false,
            vec![
                (Spec::stroll_mode(1.0, 10, 7, StrollMode::Swim), 2),
                (Spec::walk_to_look_target(1.0, 3), 3),
            ],
        )
    };
    let idle = if zombie {
        vec![
            (1, baby_tempt(Spec::follow_temptation(|_| 0.9, 3.5, false))),
            (2, Spec::start_attacking(None, nautilus_target)),
            (3, wander()),
        ]
    } else {
        vec![
            (1, Spec::make_love(Kind::Nautilus, 0.4, 2)),
            (2, baby_tempt(Spec::follow_temptation(|_| 1.3, 3.5, false))),
            (3, Spec::start_attacking(None, nautilus_target)),
            (4, wander()),
        ]
    };
    let fight = ActivitySpec::with_priorities(
        Activity::Fight,
        vec![(
            0,
            fam(Behavior::Charge {
                speed: if zombie { 0.5 } else { 0.6 },
                zombie,
                start: Vec3::ZERO,
                velocity: Vec3::ZERO,
            }),
        )],
    )
    .requires(&[
        (M::AttackTarget, S::ValuePresent),
        (M::TemptingPlayer, S::ValueAbsent),
        (M::BreedTarget, S::ValueAbsent),
        (M::ChargeCooldownTicks, S::ValueAbsent),
    ]);
    install(
        m,
        BrainSpec {
            memories: vec![M::AngryAt, M::AttackTargetCooldown],
            sensors: vec![
                SensorKind::NearestLivingEntities,
                SensorKind::NearestAdult,
                SensorKind::NearestPlayers,
                SensorKind::HurtBy,
                SensorKind::Tempting(Some(hybrid_data::tags::item::NAUTILUS_FOOD)),
            ],
            activities: vec![
                ActivitySpec::new(Activity::Core, 0, core),
                ActivitySpec::with_priorities(Activity::Idle, idle),
                fight,
            ],
            ..BrainSpec::default()
        },
    );
}

/// `NautilusAi.initMemories`: the first non-player attack waits 2400 to 3600 ticks.
pub fn nautilus_init_memories(m: &mut MobData, random: &mut crate::mob::fam::SpawnRandom) {
    let ticks = random.next_int_between_inclusive(2400, 3600);
    if let Some(b) = m.brain.as_deref_mut() {
        b.set(M::AttackTargetCooldown, MemValue::Int(ticks));
    }
}

/// `NautilusAi.setAngerTarget`: angry at the attacker for 400 ticks.
pub fn nautilus_set_anger(m: &mut MobData, uuid: u128, _now: i64) {
    if let Some(b) = m.brain.as_deref_mut() {
        b.erase(M::CantReachWalkTargetSince);
        b.set_with_expiry(M::AngryAt, MemValue::Uuid(uuid), 400);
    }
}

/// `NautilusAi.findNearestValidAttackTarget`.
fn nautilus_target(t: &mut Tick<'_, '_>) -> Option<EntityId> {
    let m = t.mob_ref();
    let breeding = brain_ref(t).has(M::BreedTarget);
    if breeding || !m.fluids.in_water() || m.baby || m.tame {
        return None;
    }
    if let Some(uuid) = brain_ref(t).uuid(M::AngryAt)
        && let Some(id) = b::living_from_uuid(t, uuid)
        && in_water(t, id)
        && sensing::is_attackable_ignoring_los(t, id)
    {
        return Some(id);
    }
    if brain_ref(t).has(M::AttackTargetCooldown) {
        return None;
    }
    let ticks = t.env.random.next_int_between_inclusive(2400, 3600);
    brain::brain(t).set(M::AttackTargetCooldown, MemValue::Int(ticks));
    if t.env.random.next_float() < 0.5 {
        return None;
    }
    sensing::visible_find_closest(t, |t, id| {
        in_water(t, id)
            && crate::mob::brain::sensor::in_entity_tag(
                t,
                id,
                hybrid_data::tags::entity_type::NAUTILUS_HOSTILES,
            )
    })
}

fn in_water(t: &Tick<'_, '_>, id: EntityId) -> bool {
    if let Some(m) = t.ents.mob(id) {
        return m.fluids.in_water();
    }
    t.ents.store.get(id).is_some_and(|e| {
        let p = e.pos();
        crate::mob::is_water(t.level.block(BlockPos::containing(p.x, p.y, p.z)))
    })
}

/// The allay brain: `AllayAi`.
pub fn allay_brain(m: &mut MobData) {
    let core = ActivitySpec::new(
        Activity::Core,
        0,
        vec![
            Spec::swim(0.8),
            Spec::animal_panic(2.5),
            Spec::look_at_target_sink(45, 90),
            Spec::move_to_target_sink(),
            Spec::count_down(M::LikedNoteblockCooldownTicks),
            Spec::count_down(M::ItemPickupCooldownTicks),
        ],
    );
    let idle = ActivitySpec::new(
        Activity::Idle,
        0,
        vec![
            Spec::go_to_wanted_item(None, 1.75, true, 32),
            fam(Behavior::GiveItems),
            fam(Behavior::StayClose),
            Spec::look_at_entity_sometimes(None, 6.0, 30, 60),
            Spec::run_one(vec![
                (Spec::stroll_mode(1.0, 10, 7, StrollMode::Fly), 2),
                (Spec::walk_to_look_target(1.0, 3), 2),
                (Spec::do_nothing(30, 60), 1),
            ]),
        ],
    );
    install(
        m,
        BrainSpec {
            memories: vec![
                M::LikedPlayer,
                M::LikedNoteblockPosition,
                M::LikedNoteblockCooldownTicks,
            ],
            sensors: vec![
                SensorKind::NearestLivingEntities,
                SensorKind::NearestPlayers,
                SensorKind::HurtBy,
                SensorKind::NearestItems,
            ],
            activities: vec![core, idle],
            ..BrainSpec::default()
        },
    );
}

/// The allay's liked player (`LIKED_PLAYER`).
pub fn liked_player(m: &MobData) -> Option<u128> {
    m.brain.as_deref().and_then(|b| b.uuid(M::LikedPlayer))
}

/// Sets or forgets the allay's liked player.
pub fn set_liked_player(m: &mut MobData, uuid: Option<u128>) {
    if let Some(b) = m.brain.as_deref_mut() {
        b.set_opt(M::LikedPlayer, uuid.map(MemValue::Uuid));
    }
}

/// The allay's pickup cooldown (`ITEM_PICKUP_COOLDOWN_TICKS` present).
pub fn on_pickup_cooldown(m: &MobData) -> bool {
    m.brain
        .as_deref()
        .is_some_and(|b| b.has(M::ItemPickupCooldownTicks))
}

/// `AllayAi.hearNoteblock` (from the allay's vibration listener).
pub fn hear_noteblock(m: &mut MobData, pos: BlockPos, dimension: &str) {
    let Some(b) = m.brain.as_deref_mut() else {
        return;
    };
    let current = b.pos(M::LikedNoteblockPosition);
    if current.is_none() {
        b.set(
            M::LikedNoteblockPosition,
            MemValue::GlobalPos(crate::mob::brain::GlobalPos {
                dimension: dimension.into(),
                pos,
            }),
        );
        b.set(M::LikedNoteblockCooldownTicks, MemValue::Int(600));
    } else if current == Some(pos) {
        b.set(M::LikedNoteblockCooldownTicks, MemValue::Int(600));
    }
}

/// The copper golem brain: `CopperGolemAi`.
pub fn copper_golem_brain(m: &mut MobData) {
    let core = ActivitySpec::new(
        Activity::Core,
        0,
        vec![
            Spec::animal_panic(1.5),
            Spec::look_at_target_sink(45, 90),
            Spec::move_to_target_sink(),
            Spec::of(crate::mob::brain::behavior::Behavior::InteractWithDoor {
                last_node: None,
                cooldown: 0,
            }),
            Spec::count_down(M::GazeCooldownTicks),
            Spec::count_down(M::TransportItemsCooldownTicks),
        ],
    );
    let idle = ActivitySpec::with_priorities(
        Activity::Idle,
        vec![
            (
                0,
                fam(Behavior::GolemTransport(
                    super::transport::Transport::default(),
                )),
            ),
            (
                1,
                Spec::look_at_entity_sometimes(Some(is_player), 6.0, 40, 80),
            ),
            (
                2,
                Spec::run_one_if(
                    &[
                        (M::WalkTarget, S::ValueAbsent),
                        (M::TransportItemsCooldownTicks, S::ValuePresent),
                    ],
                    vec![
                        (
                            Spec::stroll_mode(1.0, 2, 2, StrollMode::Land { from_water: true }),
                            1,
                        ),
                        (Spec::do_nothing(30, 60), 1),
                    ],
                ),
            ),
        ],
    );
    install(
        m,
        BrainSpec {
            sensors: vec![SensorKind::NearestLivingEntities, SensorKind::HurtBy],
            activities: vec![core, idle],
            ..BrainSpec::default()
        },
    );
}

/// The breeze brain: `BreezeAi` (default activity `FIGHT`).
pub fn breeze_brain(m: &mut MobData) {
    let core = ActivitySpec::new(
        Activity::Core,
        0,
        vec![Spec::swim(0.8), Spec::look_at_target_sink(45, 90)],
    );
    let idle = ActivitySpec::with_priorities(
        Activity::Idle,
        vec![
            (
                0,
                Spec::start_attacking(None, |t| brain_ref(t).entity(M::NearestAttackable)),
            ),
            (1, Spec::start_attacking(None, hurt_by_living)),
            // `SlideToTargetSink(20, 40)`: the sliding pose is set in the breeze tick.
            (2, Spec::move_to_target_sink_for(20, 40)),
            (
                3,
                Spec::run_one(vec![(Spec::do_nothing(20, 100), 1), (Spec::stroll(0.6), 2)]),
            ),
        ],
    );
    let fight = ActivitySpec::with_priorities(
        Activity::Fight,
        vec![
            (
                0,
                Spec::of(B::StopAttackingIfTargetInvalid {
                    stop_when: Some(|t, id| !super::breeze::was_attackable_last_100(t, id)),
                    on_erased: None,
                    tired: true,
                }),
            ),
            (1, fam(Behavior::BreezeShoot)),
            (2, fam(Behavior::BreezeLongJump)),
            (3, fam(Behavior::BreezeShootWhenStuck)),
            (4, fam(Behavior::BreezeSlide)),
        ],
    )
    .requires(&[
        (M::AttackTarget, S::ValuePresent),
        (M::WalkTarget, S::ValueAbsent),
    ]);
    install(
        m,
        BrainSpec {
            sensors: vec![
                SensorKind::NearestLivingEntities,
                SensorKind::HurtBy,
                SensorKind::NearestPlayers,
                SensorKind::Fam(FamSensor::Mount(Sensor::BreezeAttackEntity)),
            ],
            activities: vec![core, idle, fight],
            default_activity: Some(Activity::Fight),
            ..BrainSpec::default()
        },
    );
}

/// `HURT_BY`'s living cause.
fn hurt_by_living(t: &mut Tick<'_, '_>) -> Option<EntityId> {
    match brain_ref(t).get(M::HurtBy)? {
        MemValue::Damage(_, Some(e)) => {
            let e = *e;
            (t.ents.mob(e).is_some() || t.ents.player(e).is_some()).then_some(e)
        }
        _ => None,
    }
}

/// The creaking brain: `CreakingAi`.
pub fn creaking_brain(m: &mut MobData) {
    let core = ActivitySpec::new(
        Activity::Core,
        0,
        vec![
            Spec::swim(0.8),
            Spec::look_at_target_sink(45, 90),
            Spec::move_to_target_sink(),
        ],
    );
    let idle = ActivitySpec::new(
        Activity::Idle,
        10,
        vec![
            Spec::start_attacking(
                Some(|t| super::creaking::creaking(t.mob_ref()).active),
                |t| brain_ref(t).entity(M::NearestVisibleAttackablePlayer),
            ),
            Spec::look_at_entity_sometimes(None, 8.0, 30, 60),
            Spec::run_one(vec![
                (Spec::stroll(0.3), 2),
                (Spec::walk_to_look_target(0.3, 3), 2),
                (Spec::do_nothing(30, 60), 1),
            ]),
        ],
    );
    let fight = ActivitySpec::new(
        Activity::Fight,
        10,
        vec![
            Spec::walk_to_attack_target(1.0),
            Spec::of(B::MeleeAttack {
                cond: Some(|t| super::creaking::can_move(t.mob_ref())),
                cooldown: 40,
            }),
            Spec::of(B::StopAttackingIfTargetInvalid {
                stop_when: Some(|t, id| {
                    !brain_ref(t)
                        .entities(M::NearestVisibleAttackablePlayers)
                        .contains(&id)
                }),
                on_erased: None,
                tired: true,
            }),
        ],
    )
    .requires(&[(M::AttackTarget, S::ValuePresent)]);
    install(
        m,
        BrainSpec {
            sensors: vec![
                SensorKind::NearestLivingEntities,
                SensorKind::NearestPlayers,
            ],
            activities: vec![core, idle, fight],
            ..BrainSpec::default()
        },
    );
}

/// The creaking's view of the nearest players (`NEAREST_PLAYERS`).
pub fn nearest_players(t: &Tick<'_, '_>) -> Vec<EntityId> {
    brain_ref(t).entities(M::NearestPlayers).to_vec()
}

/// Sets or erases `ATTACK_TARGET`.
pub fn set_attack_target(m: &mut MobData, target: Option<EntityId>) {
    if let Some(b) = m.brain.as_deref_mut() {
        b.set_opt(M::AttackTarget, target.map(MemValue::Entity));
    }
}

// --- Ticking ------------------------------------------------------------------------------

/// `brain.tick` and the kind's `updateActivity` (the brains of ghastlings only).
pub fn tick(t: &mut Tick<'_, '_>) {
    if t.mob_ref().brain.is_none() {
        return;
    }
    brain::tick(t);
    if !t.exists() || t.mob_ref().removed {
        return;
    }
    let kind = t.mob_ref().kind;
    let b = brain::brain(t);
    match kind {
        Kind::Camel | Kind::CamelHusk | Kind::Allay | Kind::CopperGolem => {
            b.set_active_activity_to_first_valid(&[Activity::Idle]);
        }
        Kind::HappyGhast => {
            b.set_active_activity_to_first_valid(&[Activity::Panic, Activity::Idle]);
        }
        Kind::Nautilus | Kind::ZombieNautilus | Kind::Breeze => {
            b.set_active_activity_to_first_valid(&[Activity::Fight, Activity::Idle]);
        }
        Kind::Creaking => {
            if super::creaking::can_move(t.mob_ref()) {
                brain::brain(t)
                    .set_active_activity_to_first_valid(&[Activity::Fight, Activity::Idle]);
            } else {
                brain::brain(t).use_default_activity();
            }
        }
        _ => {}
    }
    // The mob's target follows `ATTACK_TARGET` (`getTargetFromBrain`).
    let target = brain_ref(t).entity(M::AttackTarget);
    if crate::mob::brain::target_changed(t, target) {
        t.mob().target = target;
    }
    match kind {
        Kind::Camel | Kind::CamelHusk => {
            // `CamelPanic.start`: a panicking camel stands up at once.
            let panicking = brain_ref(t).has(M::IsPanicking);
            if panicking && super::camel::is_sitting(t.mob_ref()) {
                let id = t.id;
                super::camel::stand_up_instantly(t.ents, t.env, id);
            }
        }
        Kind::Breeze => breeze_slide_pose(t),
        _ => {}
    }
}

/// `SlideToTargetSink.start`/`stop`: slides while walking to a walk target.
fn breeze_slide_pose(t: &mut Tick<'_, '_>) {
    let pose = t.core().pose();
    let walking = brain_ref(t).has(M::WalkTarget) && !t.nav_ref().is_done();
    if walking && pose == Pose::Standing && brain_ref(t).is_active(Activity::Idle) {
        crate::mob::kinds::play_sound(t, names::sound_event::ENTITY_BREEZE_SLIDE, 1.0, 1.0);
        set_pose(t, Pose::Sliding);
    } else if !walking && pose == Pose::Sliding {
        set_pose(t, Pose::Standing);
        if brain_ref(t).has(M::AttackTarget) {
            brain::brain(t).set_with_expiry(M::BreezeShoot, MemValue::Unit, 60);
        }
    }
}

fn set_pose(t: &mut Tick<'_, '_>, pose: Pose) {
    let mut e = t.core_mut();
    e.set_pose(pose);
    e.mark_data_dirty();
}

/// Writes the brain memories (`Brain` in the entity NBT).
pub fn save_brain(m: &MobData, out: &mut Compound) {
    if let Some(b) = m.brain.as_deref() {
        brain::save(b, out);
    }
}

/// Reads the brain memories.
pub fn load_brain(m: &mut MobData, tag: &Compound) {
    if let Some(b) = m.brain.as_deref_mut() {
        brain::load(b, tag);
    }
}

// --- The family's behaviours ----------------------------------------------------------------

pub fn sensor_scan_rate(_s: Sensor) -> i32 {
    20
}

pub fn sensor_requires(s: &Sensor) -> &'static [M] {
    match s {
        Sensor::BreezeAttackEntity => &[
            M::NearestLivingEntities,
            M::NearestVisibleLivingEntities,
            M::NearestAttackable,
        ],
        Sensor::Idle => &[],
    }
}

/// `BreezeAttackEntitySensor`: the nearest living entities, then the first attackable
/// player or iron golem (no creative or spectator players).
pub fn sensor_tick(t: &mut Tick<'_, '_>, s: Sensor) {
    if !matches!(s, Sensor::BreezeAttackEntity) {
        return;
    }
    let r = t.mob_ref().attrs.follow_range;
    let area = t.aabb().inflate(r, r, r);
    let mut list = Vec::new();
    crate::mob::brain::sensor::living_in(t, &area, &mut list);
    let mut found = None;
    for &id in &list {
        let creative = t
            .ents
            .player(id)
            .is_some_and(crate::state::PlayerData::unseen_or_creative);
        if creative || !super::breeze::can_attack_kind(t, id) {
            continue;
        }
        if sensing::is_attackable(t, id) {
            found = Some(id);
            break;
        }
    }
    let b = brain::brain(t);
    let visible = crate::mob::brain::Visible {
        sight: vec![0; list.len()],
        entities: list.clone(),
    };
    if list.is_empty() {
        b.erase(M::NearestLivingEntities);
    } else {
        b.set(M::NearestLivingEntities, MemValue::Entities(list));
    }
    b.set(M::NearestVisibleLivingEntities, MemValue::Visible(visible));
    b.set_opt(M::NearestAttackable, found.map(MemValue::Entity));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_gets_a_brain() {
        for kind in [
            Kind::Camel,
            Kind::CamelHusk,
            Kind::Nautilus,
            Kind::ZombieNautilus,
            Kind::Allay,
            Kind::CopperGolem,
            Kind::Breeze,
            Kind::Creaking,
        ] {
            let m = MobData::new(kind, 5);
            assert!(m.brain.is_some(), "{kind:?}");
        }
        // Adult happy ghasts use goals.
        assert!(MobData::new(Kind::HappyGhast, 5).brain.is_none());
    }

    #[test]
    fn breeze_defaults_to_fight() {
        let m = MobData::new(Kind::Breeze, 1);
        let b = m.brain.as_deref().expect("brain");
        assert!(b.is_active(Activity::Fight));
    }

    #[test]
    fn jump_vector_reaches_level_targets() {
        let v = jump_vector_for_angle(Vec3::ZERO, Vec3::new(8.0, 0.0, 0.0), 1.4, 40, 0.08)
            .expect("reachable");
        assert!(v.x > 0.0 && v.y > 0.0 && v.z.abs() < 1e-9);
        assert!(
            jump_vector_for_angle(Vec3::ZERO, Vec3::new(80.0, 0.0, 0.0), 1.4, 40, 0.08).is_none()
        );
    }

    #[test]
    fn nautilus_memories() {
        let mut m = MobData::new(Kind::Nautilus, 9);
        let mut random = crate::mob::fam::SpawnRandom::Legacy(m.random.clone());
        nautilus_init_memories(&mut m, &mut random);
        let b = m.brain.as_deref().expect("brain");
        let ticks = b.int(M::AttackTargetCooldown).expect("cooldown");
        assert!((2400..=3600).contains(&ticks));
        nautilus_set_anger(&mut m, 77, 0);
        assert_eq!(
            m.brain.as_deref().and_then(|b| b.uuid(M::AngryAt)),
            Some(77)
        );
    }

    struct LevelBlocks<'a>(&'a crate::state::Level);

    impl crate::state::survival::blocks::BlockAccess for LevelBlocks<'_> {
        fn block_state(&self, pos: BlockPos) -> Option<hybrid_data::block::BlockState> {
            Some(self.0.block(pos))
        }
    }

    /// Runs one mob tick of `id` on `level` at `game_time` (like the brain tests' harness).
    fn tick_mob(level: &mut crate::state::Level, id: EntityId, game_time: i64) {
        let mut ents = std::mem::take(&mut level.entities);
        let types = crate::state::damage::DamageTypes::built_in();
        let facts = crate::survival::blocks::BlockFacts::default();
        let rules = crate::rules::GameRules::default();
        let mut random = hybrid_base::random::LegacyRandom::new(7);
        let mut out = Vec::new();
        let raining = |_| false;
        let hooks = crate::hooks::NoHooks;
        let names = |name: &str, _| hybrid_protocol::text::Component::text(name);
        {
            let blocks = LevelBlocks(level);
            let mut env = crate::state::context::Env {
                types: &types,
                data: level.game_data(),
                seeds: &level.seeds,
                facts: &facts,
                blocks: &blocks,
                rules: &rules,
                difficulty: crate::rules::Difficulty::Normal,
                game_time,
                min_y: level.min_y(),
                logical_height: 384,
                dimension: "minecraft:overworld",
                raining_at: &raining,
                border: None,
                void_damage: crate::level::VoidDamage::default(),
                invulnerable_heal_exhaustion: true,
                display_name: &names,
                entity_team: &|_| None,
                enter_gateway: &mut |_| false,
                random: &mut random,
                out: &mut out,
                hooks: &hooks,
                level: None,
                hook_world: crate::hooks::HookWorld::NONE,
                ahead: &[],
                lend: None,
            };
            let mut cx = crate::mob::MobContext {
                path_budget: u64::MAX,
                ..crate::mob::MobContext::default()
            };
            crate::mob::tick(level, &mut ents, &mut env, &mut cx, id);
        }
        level.entities = ents;
    }

    #[test]
    fn every_kind_ticks_on_a_flat_world() {
        for kind in [
            Kind::Camel,
            Kind::CamelHusk,
            Kind::HappyGhast,
            Kind::Nautilus,
            Kind::ZombieNautilus,
            Kind::Allay,
            Kind::CopperGolem,
            Kind::Breeze,
            Kind::Creaking,
        ] {
            let mut level = crate::level::tests::flat_level();
            let mut m = MobData::new(kind, 11);
            m.persistent = true;
            let id = crate::mob::spawn::add_mob(
                &mut level,
                m,
                Vec3::new(0.5, -60.0, 0.5),
                0.0,
                crate::mob::fam::SpawnReason::Command,
            );
            for time in 0..300 {
                tick_mob(&mut level, id, time);
            }
            assert!(level.entities.mob(id).is_some(), "{kind:?} is still there");
        }
    }
}
