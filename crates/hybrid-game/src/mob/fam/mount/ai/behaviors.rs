//! Behaviour callbacks of the mount and companion brains and their movement helpers.

use super::super::Behavior;
use super::set_pose;
use crate::mob::Tick;
use crate::mob::brain::behavior::{self as b, Shape};
use crate::mob::brain::{
    self, MemValue, MemoryStatus as S, MemoryType as M, Tracker, WalkTarget, brain_ref,
};
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::names;
use hybrid_world::entity::{EntityId, Pose};

pub fn behavior_duration(b: &Behavior) -> (i32, i32) {
    match b {
        Behavior::GiveItems => (20, 20),
        Behavior::BreezeShoot => (20, 20),
        Behavior::BreezeLongJump => (200, 200),
        _ => (60, 60),
    }
}

pub fn behavior_shape(b: &Behavior) -> Shape {
    match b {
        Behavior::StayClose | Behavior::Idle => Shape::OneShot,
        _ => Shape::Timed,
    }
}

pub fn behavior_requirements(b: &Behavior) -> &'static [(M, S)] {
    match b {
        Behavior::GiveItems => &[
            (M::LookTarget, S::Registered),
            (M::WalkTarget, S::Registered),
            (M::ItemPickupCooldownTicks, S::Registered),
        ],
        Behavior::StayClose => &[
            (M::LookTarget, S::Registered),
            (M::WalkTarget, S::Registered),
        ],
        Behavior::Charge { .. } => &[
            (M::ChargeCooldownTicks, S::ValueAbsent),
            (M::AttackTarget, S::ValuePresent),
        ],
        Behavior::BreezeShoot => &[
            (M::AttackTarget, S::ValuePresent),
            (M::BreezeShootCooldown, S::ValueAbsent),
            (M::BreezeShootCharging, S::ValueAbsent),
            (M::BreezeShootRecovering, S::ValueAbsent),
            (M::BreezeShoot, S::ValuePresent),
            (M::WalkTarget, S::ValueAbsent),
            (M::BreezeJumpTarget, S::ValueAbsent),
        ],
        Behavior::BreezeLongJump => &[
            (M::AttackTarget, S::ValuePresent),
            (M::BreezeJumpCooldown, S::ValueAbsent),
            (M::BreezeJumpInhaling, S::Registered),
            (M::BreezeJumpTarget, S::Registered),
            (M::BreezeShoot, S::ValueAbsent),
            (M::WalkTarget, S::ValueAbsent),
            (M::BreezeLeavingWater, S::Registered),
        ],
        Behavior::BreezeShootWhenStuck => &[
            (M::AttackTarget, S::ValuePresent),
            (M::BreezeJumpInhaling, S::ValueAbsent),
            (M::BreezeJumpTarget, S::ValueAbsent),
            (M::WalkTarget, S::ValueAbsent),
            (M::BreezeShoot, S::ValueAbsent),
        ],
        Behavior::BreezeSlide => &[
            (M::AttackTarget, S::ValuePresent),
            (M::WalkTarget, S::ValueAbsent),
            (M::BreezeJumpCooldown, S::ValueAbsent),
            (M::BreezeShoot, S::ValueAbsent),
        ],
        Behavior::GolemTransport(_) => &[
            (M::VisitedBlockPositions, S::Registered),
            (M::UnreachableTransportBlockPositions, S::Registered),
            (M::TransportItemsCooldownTicks, S::ValueAbsent),
            (M::IsPanicking, S::ValueAbsent),
        ],
        Behavior::CamelSitting { .. } | Behavior::Idle => &[],
    }
}

pub fn behavior_no_timeout(b: &Behavior) -> bool {
    matches!(b, Behavior::GolemTransport(_))
}

/// `checkExtraStartConditions`.
pub fn behavior_check(t: &mut Tick<'_, '_>, b: &mut Behavior) -> bool {
    match b {
        Behavior::CamelSitting { min_pose_ticks } => {
            let now = t.game_time();
            let m = t.mob_ref();
            !m.fluids.in_water()
                && super::super::camel::pose_time(m, now) >= i64::from(*min_pose_ticks)
                && !t.ents.is_leashed(t.id)
                && t.on_ground()
                && !crate::mob::has_controlling_passenger(t.level.game_data(), t.ents, t.id)
                && super::super::camel::can_change_pose(t)
        }
        Behavior::GiveItems => can_throw_item(t),
        Behavior::GolemTransport(_) => super::super::transport::check(t),
        Behavior::Charge { .. } => brain_ref(t).has(M::AttackTarget),
        Behavior::BreezeShoot => {
            if t.core().pose() != Pose::Standing {
                return false;
            }
            let Some(target) = brain_ref(t).entity(M::AttackTarget) else {
                return false;
            };
            let within =
                b::entity_pos(t, target).is_some_and(|p| t.pos().distance_to_sqr(p) < 256.0);
            if !within {
                brain::brain(t).erase(M::BreezeShoot);
            }
            within
        }
        Behavior::BreezeLongJump => long_jump_can_run(t),
        Behavior::BreezeShootWhenStuck => {
            t.ents.vehicle_of(t.id).is_some()
                || t.mob_ref().fluids.in_water()
                || t.mob_ref()
                    .effects
                    .has(hybrid_item::effect::MobEffect::LEVITATION)
        }
        Behavior::BreezeSlide => {
            t.on_ground() && !t.mob_ref().fluids.in_water() && t.core().pose() == Pose::Standing
        }
        _ => true,
    }
}

/// `canStillUse`.
pub fn behavior_can_still_use(t: &mut Tick<'_, '_>, b: &mut Behavior, _now: i64) -> bool {
    match b {
        Behavior::GiveItems => can_throw_item(t),
        Behavior::GolemTransport(_) => super::super::transport::can_still_use(t),
        Behavior::Charge { start, .. } => charge_can_still_use(t, *start),
        Behavior::BreezeShoot => {
            brain_ref(t).has(M::AttackTarget) && brain_ref(t).has(M::BreezeShoot)
        }
        Behavior::BreezeLongJump => {
            t.core().pose() != Pose::Standing && !brain_ref(t).has(M::BreezeJumpCooldown)
        }
        _ => false,
    }
}

/// `start`.
pub fn behavior_start(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) {
    match b {
        Behavior::CamelSitting { .. } => {
            if super::super::camel::is_sitting(t.mob_ref()) {
                super::super::camel::stand_up(t);
            } else if !brain_ref(t).has(M::IsPanicking) {
                super::super::camel::sit_down(t);
            }
        }
        Behavior::GiveItems => {
            if let Some(tracker) = deposit_target(t) {
                b::set_walk_and_look(t, tracker, 2.25, 3);
            }
        }
        Behavior::Charge {
            speed,
            zombie,
            start,
            velocity,
        } => {
            *start = t.pos();
            let Some(target) = brain_ref(t).entity(M::AttackTarget) else {
                return;
            };
            let Some(tp) = b::entity_pos(t, target) else {
                return;
            };
            *velocity = (tp - t.pos()).normalize() * f64::from(*speed);
            if charge_can_still_use(t, *start) {
                let s = if *zombie {
                    names::sound_event::ENTITY_ZOMBIE_NAUTILUS_DASH
                } else {
                    names::sound_event::ENTITY_NAUTILUS_DASH
                };
                super::super::make_sound(t, s);
            }
        }
        Behavior::BreezeShoot => {
            if brain_ref(t).has(M::AttackTarget) {
                set_pose(t, Pose::Shooting);
            }
            brain::brain(t).set_with_expiry(M::BreezeShootCharging, MemValue::Unit, 15);
            crate::mob::kinds::play_sound(t, names::sound_event::ENTITY_BREEZE_INHALE, 1.0, 1.0);
        }
        Behavior::BreezeLongJump => {
            if !brain_ref(t).has(M::BreezeJumpInhaling) {
                brain::brain(t).set_with_expiry(M::BreezeJumpInhaling, MemValue::Unit, 10);
            }
            set_pose(t, Pose::Inhaling);
            crate::survival::play_entity_sound(
                &t.level.seeds,
                t.env.out,
                t.ents,
                None,
                t.id,
                names::sound_event::ENTITY_BREEZE_CHARGE,
                hybrid_protocol::packets::play::clientbound::SoundSource::Hostile,
                1.0,
                1.0,
            );
            if let Some(target) = brain_ref(t).pos(M::BreezeJumpTarget) {
                look_at_eyes(
                    t,
                    crate::mob::randompos::bottom_center(target) + Vec3::new(0.0, 0.5, 0.0),
                );
            }
        }
        Behavior::BreezeShootWhenStuck => {
            brain::brain(t).set_with_expiry(M::BreezeShoot, MemValue::Unit, 60);
        }
        Behavior::BreezeSlide => breeze_slide_start(t),
        Behavior::GolemTransport(_) => super::super::transport::start(t),
        _ => {}
    }
    let _ = now;
}

/// `tick`.
pub fn behavior_tick(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) {
    match b {
        Behavior::GiveItems => {
            let Some(tracker) = deposit_target(t) else {
                return;
            };
            let Some(pos) = b::tracker_pos(t, &tracker) else {
                return;
            };
            let p = t.pos();
            let eye = Vec3::new(p.x, t.eye_y(), p.z);
            if pos.distance_to_sqr(eye) < 9.0 {
                throw_to(t, pos);
                brain::brain(t).set(M::ItemPickupCooldownTicks, MemValue::Int(60));
            }
        }
        Behavior::Charge { velocity, .. } => charge_tick(t, *velocity, b, now),
        Behavior::BreezeShoot => breeze_shoot_tick(t),
        Behavior::BreezeLongJump => long_jump_tick(t),
        Behavior::GolemTransport(s) => super::super::transport::tick(t, s),
        _ => {}
    }
}

/// `stop`.
pub fn behavior_stop(t: &mut Tick<'_, '_>, b: &mut Behavior, _now: i64) {
    match b {
        Behavior::Charge { .. } => charge_stop(t),
        Behavior::GolemTransport(s) => super::super::transport::stop(t, s),
        Behavior::BreezeShoot => {
            if t.core().pose() == Pose::Shooting {
                set_pose(t, Pose::Standing);
            }
            let br = brain::brain(t);
            br.set_with_expiry(M::BreezeShootCooldown, MemValue::Unit, 10);
            br.erase(M::BreezeShoot);
        }
        Behavior::BreezeLongJump => {
            let pose = t.core().pose();
            if pose == Pose::LongJumping || pose == Pose::Inhaling {
                set_pose(t, Pose::Standing);
            }
            let br = brain::brain(t);
            br.erase(M::BreezeJumpTarget);
            br.erase(M::BreezeJumpInhaling);
            br.erase(M::BreezeLeavingWater);
        }
        _ => {}
    }
}

/// One shots: `StayCloseToTarget`.
pub fn behavior_trigger(t: &mut Tick<'_, '_>, b: &mut Behavior, _now: i64) -> bool {
    match b {
        Behavior::StayClose => {
            let wants_item = brain_ref(t).has(M::NearestVisibleWantedItem);
            let Some(tracker) = deposit_target(t) else {
                return false;
            };
            if wants_item {
                return false;
            }
            let Some(pos) = b::tracker_pos(t, &tracker) else {
                return false;
            };
            if pos.distance_to_sqr(t.pos()) < 16.0 * 16.0 {
                return false;
            }
            let br = brain::brain(t);
            br.set(M::LookTarget, MemValue::Look(tracker));
            br.set(
                M::WalkTarget,
                MemValue::Walk(WalkTarget {
                    target: tracker,
                    speed: 2.25,
                    close_enough: 4,
                }),
            );
            true
        }
        _ => false,
    }
}

// --- Allay ----------------------------------------------------------------------------------

/// `GoAndGiveItemsToTarget.canThrowItemToTarget`: items in the inventory and somewhere to
/// bring them.
fn can_throw_item(t: &mut Tick<'_, '_>) -> bool {
    !super::super::allay::allay(t.mob_ref()).inventory.is_empty() && deposit_target(t).is_some()
}

/// `AllayAi.getItemDepositPosition`: the liked note block while it is fresh, else the liked
/// player within 64 blocks in survival or creative.
fn deposit_target(t: &mut Tick<'_, '_>) -> Option<Tracker> {
    if let Some(pos) = brain_ref(t).pos(M::LikedNoteblockPosition) {
        let fresh = brain_ref(t).has(M::LikedNoteblockCooldownTicks);
        let close = BlockPos::new(pos.x, pos.y, pos.z).dist_sqr(t.block_pos()) < 1024.0 * 1024.0;
        let note = t.level.block(pos).block().name() == names::block::NOTE_BLOCK;
        if fresh && close && note {
            return Some(Tracker::block(BlockPos::new(pos.x, pos.y + 1, pos.z)));
        }
        brain::brain(t).erase(M::LikedNoteblockPosition);
    }
    liked_player_near(t).map(|id| Tracker::entity(id, true))
}

/// `AllayAi.getLikedPlayer`: the liked player within 64 blocks in survival or creative.
fn liked_player_near(t: &Tick<'_, '_>) -> Option<EntityId> {
    let uuid = brain_ref(t).uuid(M::LikedPlayer)?;
    let id = t.ents.player_by_uuid(uuid)?;
    let p = t.ents.player(id)?;
    let mode_ok = matches!(
        p.game_mode,
        hybrid_config::GameMode::Survival | hybrid_config::GameMode::Creative
    );
    let close = t
        .ents
        .store
        .get(id)
        .is_some_and(|e| e.pos().distance_to_sqr(t.pos()) < 64.0 * 64.0);
    (mode_ok && close).then_some(id)
}

/// `AllayAi.throwItem`: one item towards the target, the throw sound now and then.
fn throw_to(t: &mut Tick<'_, '_>, target: Vec3) {
    let stack = {
        let a = super::super::allay::allay_mut(t.mob());
        if a.inventory.is_empty() {
            return;
        }
        let one = a.inventory.with_count(1);
        a.inventory.shrink(1);
        one
    };
    let id = t.id;
    // `ALLAY_DROP_ITEM_ON_BLOCK` for the liked player, at the block below the target.
    let drop_kind = crate::state::advancements::trigger::TriggerKind::ALLAY_DROP_ITEM_ON_BLOCK;
    if let Some(player) = liked_player_near(t)
        && crate::advancements::view::listens(t.ents, player, drop_kind)
    {
        let below = hybrid_base::block_pos_of(target).offset(0, -1, 0);
        let state = t.block(below);
        if let Some(p) = t.ents.player_mut(player) {
            p.advancements.trigger(
                crate::state::advancements::trigger::Event::AllayDropItemOnBlock(
                    below,
                    state,
                    stack.clone(),
                ),
            );
        }
    }
    super::super::allay::throw_item(
        t.ents,
        t.env,
        id,
        stack,
        target + Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(f64::from(0.2_f32), f64::from(0.3_f32), f64::from(0.2_f32)),
        0.2,
    );
    if t.env.game_time % 7 == 0 && t.env.random.next_double() < 0.9 {
        const PITCHES: [f32; 16] = [
            0.5625, 0.625, 0.75, 0.9375, 1.0, 1.0, 1.125, 1.25, 1.5, 1.875, 2.0, 2.25, 2.5, 3.0,
            3.75, 4.0,
        ];
        let i = usize::try_from(t.env.random.next_int_bounded(16)).unwrap_or(0);
        let pitch = PITCHES.get(i).copied().unwrap_or(1.0);
        crate::survival::play_entity_sound(
            &t.level.seeds,
            t.env.out,
            t.ents,
            None,
            id,
            names::sound_event::ENTITY_ALLAY_ITEM_THROWN,
            hybrid_protocol::packets::play::clientbound::SoundSource::Neutral,
            1.0,
            pitch,
        );
    }
}

// --- Nautilus charge (`ChargeAttack`) ---------------------------------------------------------

fn charge_can_still_use(t: &mut Tick<'_, '_>, start: Vec3) -> bool {
    let Some(target) = brain_ref(t).entity(M::AttackTarget) else {
        return false;
    };
    if t.mob_ref().tame {
        return false;
    }
    let p = t.pos();
    if p.distance_to_sqr(start) >= 12.0 * 12.0 {
        return false;
    }
    let Some(tp) = b::entity_pos(t, target) else {
        return false;
    };
    if tp.distance_to_sqr(p) >= 11.0 * 11.0 {
        return false;
    }
    crate::mob::living::has_line_of_sight(t, target) && !brain_ref(t).has(M::ChargeCooldownTicks)
}

fn charge_tick(t: &mut Tick<'_, '_>, velocity: Vec3, b: &mut Behavior, now: i64) {
    let Some(target) = brain_ref(t).entity(M::AttackTarget) else {
        return;
    };
    if let Some(o) = t.other(target) {
        crate::mob::kinds::look_at_entity(t, o, 360.0, 360.0);
    }
    t.set_velocity(velocity);
    // The first living entity in its box that it may attack.
    let aabb = t.aabb();
    let mut hit = None;
    let me = t.id;
    let mut found = std::mem::take(&mut t.cx.ids);
    found.clear();
    t.ents.store.for_each_in(&aabb, false, |id| found.push(id));
    for &id in &found {
        if id != me
            && (t.ents.mob(id).is_some() || t.ents.player(id).is_some())
            && crate::mob::goals::can_attack(t, id)
        {
            hit = Some(id);
            break;
        }
    }
    t.cx.ids = found;
    let Some(victim) = hit else {
        return;
    };
    if t.ents.passengers_of(me).contains(&victim) {
        return;
    }
    let damage = t.mob_ref().attrs.attack_damage;
    let source = crate::mob::combat::entity_source(t.ents, t.env.types.mob_attack, me, me);
    if crate::mob::combat::hurt(t.level, t.ents, t.env, t.cx, victim, source, damage as f32) {
        crate::mob::attack::post_attack_effects(t.level, t.ents, t.env, t.cx, victim, &source);
    }
    // `dealKnockBack`: the speed effects change the push.
    let effects = &t.mob_ref().effects;
    let level = |e| effects.amplifier(e).map_or(0, |a| a + 1);
    let boost = 0.25
        * (level(hybrid_item::effect::MobEffect::SPEED)
            - level(hybrid_item::effect::MobEffect::SLOWNESS)) as f32;
    let speed = if let Behavior::Charge { speed, .. } = b {
        *speed
    } else {
        0.6
    };
    let factor = (speed * t.mob_ref().attrs.movement_speed as f32).clamp(0.2, 2.0) + boost;
    let power = f64::from(factor * 2.0);
    let v = t.velocity();
    crate::mob::combat::knock_living(t.ents, t.env, victim, power * 0.5, -v.x, -v.z, None);
    let _ = now;
    charge_stop(t);
}

fn charge_stop(t: &mut Tick<'_, '_>) {
    let br = brain::brain(t);
    br.set(M::ChargeCooldownTicks, MemValue::Int(80));
    br.erase(M::AttackTarget);
}

// --- Breeze ---------------------------------------------------------------------------------

/// `LivingEntity.lookAt(EYES, pos)`: head and body turn at once.
fn look_at_eyes(t: &mut Tick<'_, '_>, at: Vec3) {
    let p = t.pos();
    let eye = Vec3::new(p.x, t.eye_y(), p.z);
    let d = at - eye;
    let h = (d.x * d.x + d.z * d.z).sqrt();
    let x_rot = hybrid_base::math::wrap_degrees_f(-(crate::mob::atan2_deg(d.y, h) as f32));
    let y_rot = hybrid_base::math::wrap_degrees_f(crate::mob::atan2_deg(d.z, d.x) as f32 - 90.0);
    let mut e = t.core_mut();
    let mut rot = e.as_ref().rot();
    rot.x_rot = x_rot;
    rot.y_rot = y_rot;
    rot.y_head_rot = y_rot;
    e.set_rot(rot);
    t.mob().y_body_rot = y_rot;
}

/// `Shoot.tick`: after the charge, one wind charge, then the recovery.
fn breeze_shoot_tick(t: &mut Tick<'_, '_>) {
    let Some(target) = brain_ref(t).entity(M::AttackTarget) else {
        return;
    };
    let Some(tp) = b::entity_pos(t, target) else {
        return;
    };
    look_at_eyes(t, tp);
    if brain_ref(t).has(M::BreezeShootCharging) || brain_ref(t).has(M::BreezeShootRecovering) {
        return;
    }
    brain::brain(t).set_with_expiry(M::BreezeShootRecovering, MemValue::Unit, 4);
    let riding = t.ents.vehicle_of(target).is_some();
    let target_h = t
        .ents
        .store
        .get(target)
        .map_or(1.8, |e| f64::from(e.dims().height));
    let firing = super::super::breeze::firing_y(t);
    let p = t.pos();
    let dir = Vec3::new(
        tp.x - p.x,
        tp.y + target_h * if riding { 0.8 } else { 0.3 } - firing,
        tp.z - p.z,
    );
    let uncertainty = (5 - t.env.difficulty as i32 * 4) as f32;
    let mut own = crate::mob::missile::new_projectile_random(&t.level.seeds);
    let velocity = super::super::wind::movement_to_shoot(&mut own, dir, 0.7, uncertainty);
    let rot = super::super::wind::rotation_of(velocity);
    let mut data =
        super::super::wind::new_charge(crate::mob::missile::MissileKind::BreezeWindCharge);
    data.random_state = own.state();
    crate::mob::missile::spawn_shot(t, Vec3::new(p.x, firing, p.z), velocity, rot, data);
    crate::mob::kinds::play_sound(t, names::sound_event::ENTITY_BREEZE_SHOOT, 1.5, 1.0);
}

/// `Slide.start`: away from a close target, behind it or into the middle ring.
fn breeze_slide_start(t: &mut Tick<'_, '_>) {
    let Some(enemy) = brain_ref(t).entity(M::AttackTarget) else {
        return;
    };
    let Some(ep) = b::entity_pos(t, enemy) else {
        return;
    };
    let mut position = None;
    if super::super::breeze::within_inner_circle(t, ep)
        && let Some(away) = crate::mob::randompos::default_pos_away(t, 5, 5, ep)
        && has_line_of_sight_to(t, away)
        && ep.distance_to_sqr(away) > ep.distance_to_sqr(t.pos())
    {
        position = Some(away);
    }
    let position = match position {
        Some(p) => p,
        None => {
            if t.mob().random.next_boolean() {
                point_behind(t, enemy, ep)
            } else {
                let p = t.pos();
                let dir = ep - p;
                let f = t.mob().random.next_double();
                let dist = dir.length() - (8.0 + f * (4.0 - 8.0));
                p + dir.normalize() * dist
            }
        }
    };
    brain::brain(t).set(
        M::WalkTarget,
        MemValue::Walk(WalkTarget {
            target: Tracker::at(Vec3::new(
                position.x.floor() + 0.5,
                position.y.floor(),
                position.z.floor() + 0.5,
            )),
            speed: 0.6,
            close_enough: 1,
        }),
    );
}

/// `BreezeUtil.randomPointBehindTarget`.
fn point_behind(t: &mut Tick<'_, '_>, enemy: EntityId, ep: Vec3) -> Vec3 {
    let head = t.ents.store.get(enemy).map_or(0.0, |e| e.rot().y_head_rot);
    let r = &mut t.mob().random;
    let angle = head + 180.0 + r.next_gaussian() as f32 * 90.0 / 2.0;
    let dist = 4.0 + r.next_float() * (8.0 - 4.0);
    let dir = b::direction_from_rotation(0.0, angle) * f64::from(dist);
    ep + dir
}

/// `BreezeUtil.hasLineOfSight`: within 50 blocks (or the follow range) and no block in
/// between.
fn has_line_of_sight_to(t: &Tick<'_, '_>, target: Vec3) -> bool {
    let from = t.pos();
    let max = t.mob_ref().attrs.follow_range.max(50.0);
    if target.distance_to_sqr(from) > max * max {
        return false;
    }
    crate::mob::physics::clip(t.level, from, target).is_none()
}

/// `LongJump.canRun`.
fn long_jump_can_run(t: &mut Tick<'_, '_>) -> bool {
    let fluids = t.mob_ref().fluids;
    if !t.on_ground() && !fluids.in_water() {
        return false;
    }
    if fluids.water_height > super::super::super::super::eye_height(t.mob_ref()) || fluids.in_lava()
    {
        return false;
    }
    if brain_ref(t).has(M::BreezeJumpTarget) {
        return true;
    }
    let Some(target) = brain_ref(t).entity(M::AttackTarget) else {
        return false;
    };
    let Some(tp) = b::entity_pos(t, target) else {
        return false;
    };
    let range = t.mob_ref().attrs.follow_range;
    let dist_sqr = tp.distance_to_sqr(t.pos());
    if dist_sqr >= range * range {
        brain::brain(t).erase(M::AttackTarget);
        return false;
    }
    if dist_sqr.sqrt() - 4.0 <= 0.0 {
        return false;
    }
    let here = t.block_pos();
    if t.level.block(here).block().name() == names::block::HONEY_BLOCK {
        return false;
    }
    for i in 1..=4 {
        let s = t.level.block(BlockPos::new(here.x, here.y + i, here.z));
        if !s.is_air() && !crate::mob::is_water(s) {
            return false;
        }
    }
    let behind = point_behind(t, target, tp);
    let Some(pos) = snap_to_surface(t, behind) else {
        return false;
    };
    // `getType().isBlockDangerous` of the block below.
    let below = t.level.block(BlockPos::new(pos.x, pos.y - 1, pos.z));
    if crate::block::bed::is_dangerous(t.level.game_data(), below) {
        return false;
    }
    let center = crate::mob::randompos::bottom_center(pos) + Vec3::new(0.0, 0.5, 0.0);
    let above = Vec3::new(center.x, center.y + 4.0, center.z);
    if !has_line_of_sight_to(t, center) && !has_line_of_sight_to(t, above) {
        return false;
    }
    brain::brain(t).set(M::BreezeJumpTarget, MemValue::Pos(pos));
    true
}

/// `LongJump.snapToSurface`: the surface within 10 blocks below, else above.
fn snap_to_surface(t: &Tick<'_, '_>, target: Vec3) -> Option<BlockPos> {
    let down = Vec3::new(target.x, target.y - 10.0, target.z);
    if let Some((_, at)) = crate::mob::physics::clip(t.level, target, down) {
        let p = BlockPos::containing(at.x, at.y, at.z);
        return Some(BlockPos::new(p.x, p.y + 1, p.z));
    }
    let up = Vec3::new(target.x, target.y + 10.0, target.z);
    crate::mob::physics::clip(t.level, target, up).map(|(_, at)| {
        let p = BlockPos::containing(at.x, at.y, at.z);
        BlockPos::new(p.x, p.y + 1, p.z)
    })
}

/// `LongJump.tick`: after inhaling it jumps; landing ends the jump with a cooldown and the
/// order to shoot.
fn long_jump_tick(t: &mut Tick<'_, '_>) {
    let in_water = t.mob_ref().fluids.in_water();
    if !in_water && brain_ref(t).has(M::BreezeLeavingWater) {
        brain::brain(t).erase(M::BreezeLeavingWater);
    }
    let pose = t.core().pose();
    let finished_inhaling = !brain_ref(t).has(M::BreezeJumpInhaling) && pose == Pose::Inhaling;
    if finished_inhaling {
        let target = brain_ref(t).pos(M::BreezeJumpTarget);
        let velocity =
            target.and_then(|p| optimal_jump(t, crate::mob::randompos::bottom_center(p)));
        let Some(v) = velocity else {
            set_pose(t, Pose::Standing);
            return;
        };
        if in_water {
            brain::brain(t).set(M::BreezeLeavingWater, MemValue::Unit);
        }
        crate::mob::kinds::play_sound(t, names::sound_event::ENTITY_BREEZE_JUMP, 1.0, 1.0);
        set_pose(t, Pose::LongJumping);
        let body = t.mob_ref().y_body_rot;
        let mut rot = t.core().rot();
        rot.y_rot = body;
        t.core_mut().set_rot(rot);
        super::super::breeze::set_discard_friction(t.mob(), true);
        t.set_velocity(v);
        return;
    }
    let landed_water = in_water && !brain_ref(t).has(M::BreezeLeavingWater);
    if pose == Pose::LongJumping && (t.on_ground() || landed_water) {
        crate::mob::kinds::play_sound(t, names::sound_event::ENTITY_BREEZE_LAND, 1.0, 1.0);
        set_pose(t, Pose::Standing);
        super::super::breeze::set_discard_friction(t.mob(), false);
        let hurt = brain_ref(t).has(M::HurtBy);
        let br = brain::brain(t);
        br.set_with_expiry(
            M::BreezeJumpCooldown,
            MemValue::Unit,
            if hurt { 2 } else { 10 },
        );
        br.set_with_expiry(M::BreezeShoot, MemValue::Unit, 100);
    }
}

/// `LongJump.calculateOptimalJumpVector`: the first of the allowed angles (shuffled) that
/// reaches the target within the maximum speed.
fn optimal_jump(t: &mut Tick<'_, '_>, target: Vec3) -> Option<Vec3> {
    let mut angles = [40, 55, 60, 75, 80];
    let r = &mut t.mob().random;
    for i in (2..=angles.len()).rev() {
        let j = usize::try_from(r.next_int_bounded(i32::try_from(i).unwrap_or(1))).unwrap_or(0);
        angles.swap(i - 1, j);
    }
    let max_velocity = 0.058_333_334_f32 * t.mob_ref().attrs.follow_range as f32;
    let gravity = t.mob_ref().attrs.gravity;
    let mob = t.pos();
    for angle in angles {
        if let Some(v) = jump_vector_for_angle(mob, target, max_velocity, angle, gravity) {
            if let Some(a) = t
                .mob_ref()
                .effects
                .amplifier(hybrid_item::effect::MobEffect::JUMP_BOOST)
            {
                // `getJumpBoostPower`: 0.1 per level.
                let boost = v.normalize().y * 0.1 * (f64::from(a) + 1.0);
                return Some(v + Vec3::new(0.0, boost, 0.0));
            }
            return Some(v);
        }
    }
    None
}

/// `LongJumpUtil.calculateJumpVectorForAngle` without the collision samples.
pub fn jump_vector_for_angle(
    mob: Vec3,
    target: Vec3,
    max_velocity: f32,
    angle: i32,
    gravity: f64,
) -> Option<Vec3> {
    let plane = Vec3::new(target.x - mob.x, 0.0, target.z - mob.z).normalize() * 0.5;
    let target = target - plane;
    let d = target - mob;
    let ang = angle as f32 * std::f32::consts::PI / 180.0;
    let xz = hybrid_base::jmath::atan2(d.z, d.x);
    let r2 = d.x * d.x + d.z * d.z;
    let r = r2.sqrt();
    let y = d.y;
    let sin2 = hybrid_base::jmath::sin(f64::from(2.0 * ang));
    let cos_sqr = hybrid_base::math::square(hybrid_base::jmath::cos(f64::from(ang)));
    let v0sqr = r2 * gravity / (r * sin2 - 2.0 * y * cos_sqr);
    if v0sqr < 0.0 {
        return None;
    }
    let v0 = v0sqr.sqrt();
    if v0 > f64::from(max_velocity) {
        return None;
    }
    let v0r = v0 * hybrid_base::jmath::cos(f64::from(ang));
    let v0y = v0 * hybrid_base::jmath::sin(f64::from(ang));
    Some(
        Vec3::new(
            v0r * hybrid_base::jmath::cos(xz),
            v0y,
            v0r * hybrid_base::jmath::sin(xz),
        ) * f64::from(0.95_f32),
    )
}

// --- The family's sensor --------------------------------------------------------------------
