//! The living entity tick of a mob in Vanilla's order: `Entity.baseTick`,
//! `LivingEntity.baseTick`, `Mob.baseTick`, `LivingEntity.aiStep` with `Mob.serverAiStep`,
//! `travel` and `Entity.move`, then the body rotation.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{ArmorStand, Game, LocationEffects, RidingActions};
use hybrid_data::names;

use crate::hook_events::Combuster;
use hybrid_base::math::floor;
use hybrid_base::random::RandomSource;
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::EntityEvent;
use hybrid_world::entity::{EntityFlags, EntityId};

use super::physics::{self, Blocks};
use super::{Tick, combat, goals, kinds, nav};
use crate::output::Effect;
use crate::rules::Rule;
use crate::state::damage::DamageSource;
use crate::survival::blocks::{Landing, is_in_wall};
mod wear;
pub use wear::hurt_equipment;
mod air;
use air::{m_air, set_air};

mod block_effects;
pub(crate) mod fluids;
mod pushing;
mod sounds;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use sounds::*;
pub(crate) mod travel;
pub use block_effects::*;
pub use fluids::*;
pub use pushing::*;
pub use travel::*;

/// `Entity.EntityEvent` ids used by mobs.
pub mod event {
    pub const DEATH: i8 = 3;
    pub const EAT_GRASS: i8 = 10;
    pub const POOF: i8 = 60;
    pub const DROWN: i8 = 67;
    pub use crate::output::SPAWN_POOF;
}

/// Broadcasts an entity event of the ticking mob to the players tracking it.
pub fn entity_event(t: &mut Tick<'_, '_>, id: EntityId, event: i8) {
    let Some(e) = t.ents.store.get(id) else {
        return;
    };
    let network_id = e.network_id().0;
    t.env.out.push(Effect::Tracking {
        entity: id,
        with_self: false,
        packet: SharedPacket::of(&EntityEvent {
            entity_id: network_id,
            event,
        }),
    });
}

/// `Mob.tick` (with the kind specific parts before and after `LivingEntity.tick`).
pub fn tick(t: &mut Tick<'_, '_>) {
    let air = t.mob_ref().air;
    mob_tick(t);
    // `setAirSupply` sets `DATA_AIR_SUPPLY_ID`: a changed air supply makes the synched data
    // dirty, so the tracker sends this tick (`sendChanges`), whatever the kind changed it.
    if t.exists() && t.mob_ref().air != air {
        t.core_mut().mark_data_dirty();
    }
    // `Bee.tick` after `super.tick()`, also for a bee that went into its hive during it.
    if t.exists() && t.mob_ref().kind == super::Kind::Bee {
        super::fam::wildlife::bee::nectar_tick(t);
    }
}

fn mob_tick(t: &mut Tick<'_, '_>) {
    // `Entity.baseTick`: `computeSpeed`.
    let pos = t.pos();
    let m = t.mob();
    m.known_speed = pos - m.last_known_pos.unwrap_or(pos);
    m.last_known_pos = Some(pos);
    kinds::before_tick(t);
    if t.mob_ref().removed {
        return;
    }
    base_tick(t);
    if t.mob_ref().removed {
        return;
    }
    // `updatingUsingItem` of the zombies' spears.
    if matches!(
        t.mob_ref().kind,
        super::Kind::Zombie
            | super::Kind::Husk
            | super::Kind::Frostbite
            | super::Kind::ZombieVillager
            | super::Kind::ZombifiedPiglin
    ) {
        super::fam::undead::zombies::spear_use_tick(t);
        if !t.exists() || t.mob_ref().removed {
            return;
        }
    }
    // `detectEquipmentUpdates`.
    super::fam::undead::cubes::detect_equipment(t);
    super::equipment::detect_updates(t);
    if !t.exists() {
        return;
    }
    let rot = t.core().rot();
    let start = (t.pos(), rot.y_rot, rot.x_rot);
    ai_step(t);
    if t.mob_ref().removed || !t.exists() {
        return;
    }
    // Paper's `EntityMoveEvent` at the end of `aiStep`: a cancelled move goes back.
    if let Some((pos, y_rot, x_rot)) = crate::gameplay_actions::entity_move(t.ents, t.id, start) {
        let mut rot = t.core().rot();
        rot.y_rot = y_rot;
        rot.x_rot = x_rot;
        let mut e = t.core_mut();
        e.set_pos(pos);
        e.set_rot(rot);
    }
    // `tickHeadTurn` → `BodyRotationControl.clientTick` (`CamelBodyRotationControl`, the
    // armadillo's: none while it is scared; `ShulkerBodyRotationControl`: never).
    let turns_body = match t.mob_ref().kind {
        super::Kind::Shulker => false,
        super::Kind::Camel | super::Kind::CamelHusk => super::fam::mount::camel::turns_body(t),
        super::Kind::Armadillo => !super::fam::brainy::armadillo::is_scared(t.mob_ref()),
        // `CreakingBodyRotationControl`: only while it can move.
        super::Kind::Creaking => super::fam::mount::creaking::can_move(t.mob_ref()),
        _ => true,
    };
    if t.mob_ref().kind == super::Kind::ArmorStand {
        // `ArmorStand.tickHeadTurn`: the body follows the yaw.
        let y = t.core().rot().y_rot;
        Game::tick_head_turn(t.mob(), y);
    } else if turns_body {
        nav::tick_body_rotation(t);
    }
    // `refreshDirtyAttributes`: a lowered max health caps the health.
    {
        let m = t.mob();
        let max = m.attrs.max_health as f32;
        if m.health > max {
            m.health = max;
        }
    }
    if t.mob_ref().tick_count % 5 == 0 {
        update_control_flags(t);
    }
    kinds::after_tick(t);
}

/// `Mob.updateControlFlags`: a mob a mob rider steers runs no move or look goals of its own;
/// a mob in a boat does not jump.
fn update_control_flags(t: &mut Tick<'_, '_>) {
    use super::goals::flag;
    let no_controller =
        super::controlling_mob_passenger(t.level.game_data(), t.ents, t.id).is_none();
    let not_in_boat = t.ents.vehicle_of(t.id).is_none_or(|v| {
        t.ents
            .store
            .get(v)
            .is_none_or(|e| crate::state::vehicle::BoatKind::of(e.kind()).is_none())
    });
    let goals = &mut t.mob().goals;
    goals.set_control_flags(flag::MOVE | flag::LOOK, no_controller);
    goals.set_control_flags(flag::JUMP, no_controller && not_in_boat);
}

/// `Entity.baseTick` + `LivingEntity.baseTick` + `Mob.baseTick`.
fn base_tick(t: &mut Tick<'_, '_>) {
    // `LivingEntity.baseTick` starts with `EnchantmentHelper.tickEffects`.
    Game::mob_tick_effects(t);
    if !t.exists() {
        return;
    }
    {
        let m = t.mob();
        m.extinguish_sound_cooldown = m.extinguish_sound_cooldown.saturating_sub(1);
        m.was_in_powder_snow = m.in_powder_snow;
        m.in_powder_snow = false;
        // `Entity.baseTick`: `boardingCooldown--`.
        if m.boarding_cooldown > 0 {
            m.boarding_cooldown -= 1;
        }
    }
    sprint_particle(t);
    update_fluids(t);
    let fire_immune = t.core().kind().info().fire_immune;
    let in_lava = t.mob_ref().fluids.in_lava();
    if t.mob_ref().fire_ticks > 0 {
        if fire_immune {
            t.mob().fire_ticks = 0;
        } else {
            if t.mob_ref().fire_ticks % 20 == 0 && !in_lava {
                let source = DamageSource::of(t.env.types.on_fire);
                hurt_self(t, source, 1.0);
            }
            t.mob().fire_ticks -= 1;
        }
    }
    if in_lava {
        t.mob().fall_distance *= 0.5;
    }
    if let Some(amount) = t
        .level
        .settings
        .void_damage
        .damage_at(t.pos().y, t.level.min_y())
    {
        let source = DamageSource::of(t.env.types.out_of_world);
        hurt_self(t, source, amount);
    }
    let on_fire = t.mob_ref().fire_ticks > 0;
    t.core_mut().set_flags(EntityFlags::ON_FIRE, on_fire);
    if !t.exists() {
        return;
    }
    // The end of `Entity.baseTick`: `Leashable.tickLeash`.
    super::tame::tick_leash(t);
    if !t.exists() {
        return;
    }
    // `LivingEntity.baseTick`.
    if t.mob_ref().is_alive() {
        let eye = Vec3::new(t.pos().x, t.eye_y(), t.pos().z);
        let width = t.core().dims().width;
        if is_in_wall(t.env.blocks, t.env.facts, eye, width) {
            let source = DamageSource::of(t.env.types.in_wall);
            hurt_self(t, source, 1.0);
        }
        if !t.exists() {
            return;
        }
        tick_air(t);
        if !t.exists() {
            return;
        }
        let p = t.block_pos();
        if std::mem::replace(&mut t.mob().last_pos, p) != p {
            // `onChangedBlock`.
            Game::mob_changed_block(t);
            if !t.exists() {
                return;
            }
        }
    }
    {
        let m = t.mob();
        if m.hurt_time > 0 {
            m.hurt_time -= 1;
        }
        if m.damage_cooldown > 0 {
            m.damage_cooldown -= 1;
        }
    }
    // `LivingEntity.tick`: stuck arrows fall out one by one.
    tick_stuck_arrows(t);
    if t.mob_ref().is_dead_or_dying() {
        tick_death(t);
        if t.mob_ref().removed {
            return;
        }
    }
    {
        let m = t.mob();
        if m.last_hurt_by_player_time > 0 {
            m.last_hurt_by_player_time -= 1;
        } else {
            m.last_hurt_by_player = None;
        }
    }
    if let Some(mob) = t.mob_ref().last_hurt_mob
        && t.other(mob).is_none()
    {
        t.mob().last_hurt_mob = None;
    }
    if let Some(by) = t.mob_ref().last_hurt_by_mob {
        let expired = t.mob_ref().tick_count - t.mob_ref().last_hurt_by_mob_time > 100;
        if t.other(by).is_none() || expired {
            t.mob().last_hurt_by_mob = None;
        }
    }
    // `tickEffects`.
    crate::effect::living::tick_mob(t);
    if !t.exists() || t.mob_ref().removed {
        return;
    }
    // `Mob.baseTick`: the ambient sound (armor stands and mannequins are no `Mob`).
    if t.mob_ref().is_alive() && t.mob_ref().kind.family() != super::Family::Decor {
        let vehicle = !t.ents.passengers_of(t.id).is_empty();
        let m = t.mob();
        let roll = m.random.next_int_bounded(1000);
        let time = m.ambient_sound_time;
        m.ambient_sound_time += 1;
        if roll < time {
            m.ambient_sound_time = -kinds::ambient_sound_interval(m.kind, vehicle);
            kinds::play_ambient_sound(t);
        }
    }
    if t.exists() && t.mob_ref().kind.family() != super::Family::Classic {
        super::fam::after_base_tick(t);
    }
}

/// `LivingEntity.baseTick`: the air supply under water (`decreaseAirSupply`, drowning) and
/// out of it (`increaseAirSupply`).
#[inline]
fn tick_air(t: &mut Tick<'_, '_>) {
    let level_data = t.level.game_data();
    let (eye_in_water, max_air) = (t.mob_ref().fluids.eye_in_water, t.ents.max_air(t.id, 300));
    let bubble = {
        let p = t.pos();
        t.env
            .facts
            .is_bubble_column(t.level.block(BlockPos::containing(p.x, t.eye_y(), p.z)))
    };
    if eye_in_water && !bubble {
        // `SulfurCube.canBreatheUnderwater`: also while holding a block;
        // `HappyGhast.canBreatheUnderwater`: babies always.
        let breathes = t.mob_ref().kind.breathes_underwater(level_data)
            || (t.mob_ref().kind == super::Kind::SulfurCube
                && super::fam::undead::cubes::has_body_item(t.mob_ref()))
            || (t.mob_ref().kind == super::Kind::HappyGhast && t.mob_ref().baby);
        if !breathes && !t.mob_ref().effects.has_water_breathing() {
            // `decreaseAirSupply`: Respiration (`OXYGEN_BONUS`) may keep the air.
            let m = t.mob();
            let bonus = crate::mob::equipment::attribute(
                level_data,
                m,
                names::attribute::OXYGEN_BONUS,
                0.0,
                0.0,
                1024.0,
            );
            if !(bonus > 0.0 && m.random.next_double() >= 1.0 / (bonus + 1.0)) {
                set_air(t, m_air(t) - 1);
            }
            if t.mob_ref().air <= -20 {
                set_air(t, 0);
                let id = t.id;
                entity_event(t, id, event::DROWN);
                let source = DamageSource::of(t.env.types.drown);
                hurt_self(t, source, 2.0);
            }
        } else if t.mob_ref().air < max_air && t.mob_ref().effects.refills_air() {
            set_air(t, (m_air(t) + 4).min(max_air));
        }
        if t.exists() {
            let id = t.id;
            Game::dismount_underwater(t.ents, t.env, id);
        }
    } else if t.mob_ref().air < max_air {
        set_air(t, (m_air(t) + 4).min(max_air));
    }
}

/// `LivingEntity.tick`: stuck arrows fall out one by one.
#[inline]
fn tick_stuck_arrows(t: &mut Tick<'_, '_>) {
    if !t.ents.kinds.stuck_arrows.is_empty() {
        let id = t.id;
        let mut changed = false;
        if let Some(new) = arrows(t.ents, id).and_then(super::projectile::StuckArrows::tick_arrows)
        {
            let old = arrows(t.ents, id).map_or(0, |a| a.count);
            // `setArrowCount(arrowCount - 1)` with its event.
            let new = crate::gameplay_actions::arrow_body_count_of(t.level, t.ents, id, old, new);
            changed |= arrows(t.ents, id).is_some_and(|a| a.set_arrows(new));
        }
        changed |= arrows(t.ents, id).is_some_and(super::projectile::StuckArrows::tick_stingers);
        if t.ents
            .kinds_of(id)
            .and_then(|p| p.stuck_arrows.get(&id))
            .is_some_and(super::projectile::StuckArrows::is_empty)
        {
            t.ents
                .kinds_of_mut(id)
                .and_then(|p| p.stuck_arrows.remove(&id));
        }
        if changed {
            t.core_mut().mark_data_dirty();
        }
    }
}

/// The stuck arrows and stingers of the mob `id`.
fn arrows(
    ents: &mut crate::state::Entities,
    id: EntityId,
) -> Option<&mut super::projectile::StuckArrows> {
    ents.kinds_of_mut(id)
        .and_then(|p| p.stuck_arrows.get_mut(&id))
}

/// `LivingEntity.tickDeath`.
pub(crate) fn tick_death(t: &mut Tick<'_, '_>) {
    if super::boss::tick_death(t) {
        return;
    }
    t.mob().death_time += 1;
    if t.mob_ref().death_time >= 20 {
        // The mob is removed right after: the packet goes where it was.
        let e = t.core();
        let (entity_id, pos) = (e.network_id().0, e.pos());
        t.env.out.push(Effect::TrackingAt {
            entity: t.id,
            pos,
            packet: SharedPacket::of(&EntityEvent {
                entity_id,
                event: event::POOF,
            }),
        });
        // `remove(KILLED)` → `triggerOnDeathMobEffects`.
        crate::effect::living::on_mob_killed(t);
        t.mob().removed = true;
    }
}

/// Hurts the ticking mob itself (environment damage).
pub fn hurt_self(t: &mut Tick<'_, '_>, source: DamageSource, amount: f32) -> bool {
    let id = t.id;
    combat::hurt(t.level, t.ents, t.env, t.cx, id, source, amount)
}

/// `equipment.tick`: the lodestone compasses in the mob's equipment.
#[inline]
fn tick_equipment_compasses(t: &mut Tick<'_, '_>) {
    let (level, dimension) = (t.level, t.env.dimension);
    let crate::state::Entities {
        poi, kinds, store, ..
    } = &mut *t.ents;
    if let Some(m) = store
        .loc(t.id)
        .and_then(|loc| kinds.mobs.get_mut(loc.kind_row))
    {
        crate::carried::tick_mob_compasses(level, poi, dimension, m);
    }
}

/// `LivingEntity.aiStep`: jumping from the ground or in a liquid.
#[inline]
fn tick_jumping(t: &mut Tick<'_, '_>) {
    if t.mob_ref().jumping {
        let fluids = t.mob_ref().fluids;
        let on_ground = t.on_ground();
        let threshold = if on_ground {
            fluid_jump_threshold(t)
        } else {
            0.0
        };
        if fluids.water_height > threshold || fluids.lava_height > threshold {
            jump_in_liquid(t);
        } else if on_ground && t.mob_ref().no_jump_delay == 0 {
            // Paper's `EntityJumpEvent`: a cancelled jump stops jumping.
            if crate::gameplay_actions::entity_jump(t.ents, t.id) {
                jump_from_ground(t);
                t.mob().no_jump_delay = 10;
            } else {
                t.mob().jumping = false;
            }
        }
    } else {
        t.mob().no_jump_delay = 0;
    }
}

/// `Mob.burnUndead` of a mob in the sun.
#[inline]
fn burn_undead(t: &mut Tick<'_, '_>) {
    // `burnUndead`: a helmet takes the sun (and wears), else `igniteForSeconds(8)`.
    // `sunProtectionSlot`: the body armour of zombie horses and zombie nautiluses.
    let head = if matches!(
        t.mob_ref().kind,
        super::Kind::ZombieHorse | super::Kind::ZombieNautilus
    ) {
        crate::item::EquipmentSlot::Body
    } else {
        crate::item::EquipmentSlot::Head
    };
    let helmet = t.mob_ref().equipment.get(head).clone();
    if helmet.is_empty() {
        ignite_self(t, 160, Combuster::Other);
    } else if crate::item::is_damageable(&helmet) {
        let amount = t.mob().random.next_int_bounded(2);
        hurt_equipment(t, head, amount);
    }
}

/// `updateFrozenEffectMovementSpeedPenalty` in the mob's first `aiStep` creates its movement
/// speed instance: the tracking sends it (`sendDirtyEntityData`), pairing from then on.
fn speed_instance(t: &mut Tick<'_, '_>) {
    t.core_mut().set_flags(EntityFlags::SPEED_INSTANCE, true);
    t.cx.speed_instances.push(t.id);
}

/// `LivingEntity.aiStep` with `Mob.aiStep`'s additions.
fn ai_step(t: &mut Tick<'_, '_>) {
    // `EnderDragon.aiStep` replaces `LivingEntity.aiStep` entirely: no tiny-velocity cut-off,
    // no input decay, no equipment tick. `WitherBoss.aiStep` scales the velocity before
    // `super.aiStep()` cuts tiny values off.
    if super::boss::ai_step_override(t) {
        return;
    }
    if !t.core().flags().contains(EntityFlags::SPEED_INSTANCE) {
        speed_instance(t);
    }
    // The kind's `aiStep` override before it calls `super.aiStep()`.
    if t.mob_ref().kind.family() != super::Family::Classic {
        super::fam::ai_step_start(t);
        if !t.exists() || t.mob_ref().removed {
            return;
        }
    } else if t.mob_ref().kind == super::Kind::Enderman {
        // `EnderMan.aiStep`: `updatePersistentAnger(level, true)` (20 to 39 seconds).
        t.mob().jumping = false;
        super::common::update_persistent_anger(t, true, (400, 780));
    }
    // `equipment.tick`: lodestone compasses in the mob's equipment.
    if t.mob_ref()
        .equipment
        .items
        .iter()
        .any(|s| s.item == hybrid_data::item::ids::COMPASS.0)
    {
        tick_equipment_compasses(t);
    }
    // `Monster.updateNoActionTime` (`Raider`: always).
    let kind = t.mob_ref().kind;
    if kind.extends_monster() && (kind.is_raider() || t.light_magic_value() > 0.5) {
        t.mob().no_action_time += 2;
    }
    {
        let m = t.mob();
        if m.no_jump_delay > 0 {
            m.no_jump_delay -= 1;
        }
    }
    let mut v = t.velocity();
    if v.x.abs() < 0.003 {
        v.x = 0.0;
    }
    if v.z.abs() < 0.003 {
        v.z = 0.0;
    }
    if v.y.abs() < 0.003 {
        v.y = 0.0;
    }
    t.set_velocity(v);
    {
        let m = t.mob();
        m.xxa *= 0.98;
        m.zza *= 0.98;
    }
    let decor = t.mob_ref().kind.family() == super::Family::Decor;
    // `isEffectiveAi`: armor stands move with physics, mannequins unless immovable; neither
    // has a `serverAiStep`.
    // A mob its player rider steers (`getControllingPassenger` is a player) is the client's
    // authority: no `serverAiStep` (`isEffectiveAi`) and no movement of its own on the server.
    let rider = t
        .ents
        .passengers_of(t.id)
        .first()
        .copied()
        .filter(|&p| Game::riding_controls(t.ents, p, t.id));
    let effective_ai = if decor {
        let no_gravity = t.core().flags().contains(EntityFlags::NO_GRAVITY);
        Game::stand_moves(t.mob_ref(), no_gravity)
    } else {
        !t.mob_ref().no_ai && rider.is_none()
    };
    // A plugin's NPC (a player NPC is a mannequin) is moved by its controls.
    let npc = t.ents.npc(t.id).is_some();
    // `isImmobile`: dead or held by the kind (a stunned ravager).
    if t.mob_ref().is_dead_or_dying() || super::fam::is_immobile(t.mob_ref()) {
        let m = t.mob();
        m.jumping = false;
        m.xxa = 0.0;
        m.zza = 0.0;
    } else if effective_ai && (!decor || npc) {
        server_ai_step(t);
        if !t.exists() {
            return;
        }
        if t.mob_ref().removed {
            removed_in_ai(t);
            return;
        }
    }
    // Jumping (26.4): in the fluids deeper than the threshold (on the ground) or touched at
    // all (in the air), else from the ground.
    tick_jumping(t);
    {
        // Slow Falling and Levitation reset the fall distance before travelling.
        let m = t.mob();
        if m.effects.has(hybrid_item::effect::MobEffect::SLOW_FALLING)
            || m.effects.has(hybrid_item::effect::MobEffect::LEVITATION)
        {
            m.fall_distance = 0.0;
        }
    }
    t.cx.movements.clear();
    if let Some(rider) = rider {
        // `travelRidden`: `tickRidden`, then (`canSimulateMovement` is false on the server) no
        // motion; the rider's client moves it.
        if t.mob_ref().is_alive() {
            tick_ridden(t, rider);
            t.set_velocity(Vec3::ZERO);
        }
    } else if effective_ai {
        let m = t.mob_ref();
        let input = Vec3::new(f64::from(m.xxa), f64::from(m.yya), f64::from(m.zza));
        travel(t, input);
    }
    apply_effects_from_blocks(t);
    if !t.exists() {
        return;
    }
    tick_freezing(t);
    if !t.exists() {
        return;
    }
    push_entities(t);
    if !t.exists() {
        return;
    }
    if t.mob_ref().kind.sensitive_to_water() {
        let p = t.pos();
        let rain = (t.env.raining_at)(BlockPos::containing(p.x, p.y, p.z))
            || (t.env.raining_at)(BlockPos::containing(p.x, t.aabb().max_y, p.z));
        if t.mob_ref().fluids.in_water() || rain {
            let source = DamageSource::of(t.env.types.drown);
            hurt_self(t, source, 1.0);
        }
    }
    if !t.exists() {
        return;
    }
    if t.mob_ref().kind.burns_in_daylight(t.level.game_data())
        && t.mob_ref().is_alive()
        && t.ents.paper(t.id).is_none_or(|s| s.burns_in_day)
        && sun_burn::is_sun_burn_tick(t)
    {
        burn_undead(t);
    }
    // `Mob.aiStep`'s looting.
    if t.mob_ref().kind == super::Kind::Skeleton {
        // `AbstractSkeleton`'s pickup rules and `onEquipItem` reassessment.
        super::fam::undead::skeletons::pick_up_items(t);
    } else if t.mob_ref().kind.family() == super::Family::Classic {
        let rules = super::equipment::PickupRules::default();
        super::equipment::pick_up_items(t, &rules, None, (1.0, 0.0, 1.0));
    } else {
        super::fam::pick_up_items(t);
    }
    if !t.exists() {
        return;
    }
    kinds::ai_step(t);
}

/// The rest of `aiStep` of a mob its AI removed (a silverfish went into stone, a bee into its
/// hive): Vanilla goes on, so it still moves and pushes what is around it there. It takes no
/// damage and picks up nothing any more.
fn removed_in_ai(t: &mut Tick<'_, '_>) {
    tick_jumping(t);
    let m = t.mob_ref();
    let input = Vec3::new(f64::from(m.xxa), f64::from(m.yya), f64::from(m.zza));
    t.cx.movements.clear();
    travel(t, input);
    t.cx.movements.clear();
    if t.exists() {
        push_entities(t);
    }
}

/// `tickRidden` of a mob its player `rider` steers: it turns to the rider's view
/// (`getRiddenRotation`: the rider's yaw, half its pitch).
fn tick_ridden(t: &mut Tick<'_, '_>, rider: EntityId) {
    use super::Kind;
    let Some(r) = t.ents.store.get(rider).map(|e| e.rot()) else {
        return;
    };
    let kind = t.mob_ref().kind;
    let mut rot = t.core().rot();
    let (y_rot, x_rot) = match kind {
        // `AbstractNautilus` and `HappyGhast`: a part of the way each tick.
        Kind::Nautilus | Kind::ZombieNautilus | Kind::HappyGhast => {
            let turn = if kind == Kind::HappyGhast { 0.08 } else { 0.5 };
            let y = rot.y_rot + hybrid_base::math::wrap_degrees_f(r.y_rot - rot.y_rot) * turn;
            (y, r.x_rot * 0.5)
        }
        // `Camel.getRiddenRotation`: its own while it refuses to move (the head and body
        // still turn to it).
        Kind::Camel | Kind::CamelHusk
            if super::fam::mount::camel::refuse_to_move(t.mob_ref(), t.env.game_time) =>
        {
            (rot.y_rot, rot.x_rot)
        }
        _ => (r.y_rot, r.x_rot * 0.5),
    };
    // `Entity.setRot` keeps both angles within (-360, 360); `AbstractNautilus` and
    // `HappyGhast` turn the body and head to the angle before that, the others to `getYRot`.
    rot.y_rot = y_rot % 360.0;
    rot.x_rot = x_rot % 360.0;
    let body = match kind {
        Kind::Nautilus | Kind::ZombieNautilus | Kind::HappyGhast => y_rot,
        _ => rot.y_rot,
    };
    rot.y_head_rot = body;
    t.core_mut().set_rot(rot);
    t.mob().y_body_rot = body;
}

/// `Mob.jumpInLiquid`.
fn jump_in_liquid(t: &mut Tick<'_, '_>) {
    if t.mob_ref().kind.family() != super::Family::Classic && super::fam::jump_in_liquid(t) {
        return;
    }
    let dy = if t.mob_ref().nav.can_float {
        f64::from(0.04_f32)
    } else {
        0.3
    };
    let v = t.velocity();
    t.set_velocity(Vec3::new(v.x, v.y + dy, v.z));
}

/// `jumpFromGround`.
fn jump_from_ground(t: &mut Tick<'_, '_>) {
    let rabbit = t.mob_ref().kind == super::Kind::Rabbit;
    let multiplier = if rabbit {
        super::fam::companion::rabbit::jump_multiplier(t)
    } else {
        1.0
    };
    let mut power = t.mob_ref().attrs.jump_strength as f32 * multiplier * block_jump_factor(t)
        + t.mob_ref().effects.jump_boost_power();
    // `AbstractCubeMob.jumpFromGround` (and `MagmaCube`'s): the jump power replaces the
    // vertical motion, even a faster upward one (a knock-up just before the jump), and
    // jumps however weak it is.
    let cube = matches!(
        t.mob_ref().kind,
        super::Kind::Slime | super::Kind::MagmaCube | super::Kind::SulfurCube
    );
    if power <= 1.0e-5 && !cube {
        return;
    }
    if t.mob_ref().kind.family() != super::Family::Classic {
        power += super::fam::jump_power_bonus(t.mob_ref());
    }
    let v = t.velocity();
    let y = if cube {
        f64::from(power)
    } else {
        f64::from(power).max(v.y)
    };
    t.set_velocity(Vec3::new(v.x, y, v.z));
    t.core_mut().set_flags(EntityFlags::HAS_IMPULSE, true);
    if rabbit {
        super::fam::companion::rabbit::after_jump(t);
    } else if t.mob_ref().kind == super::Kind::Sniffer {
        sniffer_after_jump(t);
    }
}

/// `Sniffer.jumpFromGround` after the jump: a push forwards when it jumps from standing.
fn sniffer_after_jump(t: &mut Tick<'_, '_>) {
    if t.mob_ref().move_ctl.speed_modifier > 0.0 {
        let v = t.velocity();
        if v.x * v.x + v.z * v.z < 0.01 {
            move_relative(t, 0.1, Vec3::new(0.0, 0.0, 1.0));
        }
    }
}

fn block_jump_factor(t: &Tick<'_, '_>) -> f32 {
    let here = t.level.block(t.block_pos()).block().info().jump_factor;
    let below = t
        .level
        .block(pos_below_affecting_movement(t))
        .block()
        .info()
        .jump_factor;
    if here == 1.0 { below } else { here }
}

fn block_speed_factor(t: &Tick<'_, '_>) -> f32 {
    let state = t.level.block(t.block_pos());
    let here = state.block().info().speed_factor;
    let water = super::is_water(state) && state.block().name() == names::block::WATER;
    let factor = if water || t.env.facts.is_bubble_column(state) || here != 1.0 {
        here
    } else {
        t.level
            .block(pos_below_affecting_movement(t))
            .block()
            .info()
            .speed_factor
    };
    // `getAttributeValue(MOVEMENT_EFFICIENCY)` with the equipment's (and enchantments')
    // modifiers.
    let m = t.mob_ref();
    let efficiency = super::equipment::attribute(
        t.level.game_data(),
        m,
        names::attribute::MOVEMENT_EFFICIENCY,
        m.attrs.movement_efficiency,
        0.0,
        1.0,
    ) as f32;
    factor + efficiency * (1.0 - factor)
}

/// `canSpawnSprintParticle` → `spawnSprintParticle`: the particles are the client's, the
/// server still draws their position.
fn sprint_particle(t: &mut Tick<'_, '_>) {
    // `canSpawnSprintParticle`: iron golems walking one in five ticks, rabbits never.
    let can = match t.mob_ref().kind {
        super::Kind::Rabbit => false,
        super::Kind::IronGolem => {
            let v = t.velocity();
            v.x * v.x + v.z * v.z > f64::from(2.500_000_3e-7_f32)
                && t.mob().random.next_int_bounded(5) == 0
        }
        _ => {
            let flags = t.core().flags();
            let fluids = t.mob_ref().fluids;
            flags.contains(EntityFlags::SPRINTING)
                && !flags.contains(EntityFlags::CROUCHING)
                && !fluids.in_water()
                && !fluids.in_lava()
                && t.mob_ref().is_alive()
        }
    };
    if !can {
        return;
    }
    let state = t.level.block(on_pos(t, f64::from(0.2_f32)));
    if !render_invisible(state) {
        let r = &mut t.mob().random;
        let _ = (r.next_double(), r.next_double());
    }
}

/// `getRenderShape() == RenderShape.INVISIBLE`: no sprint particles come from the block.
pub(crate) fn render_invisible(state: BlockState) -> bool {
    use hybrid_data::block::BlockKind as K;
    matches!(
        state.block().info().kind,
        K::AirBlock
            | K::BarrierBlock
            | K::LiquidBlock
            | K::BubbleColumnBlock
            | K::LightBlock
            | K::EndGatewayBlock
            | K::EndPortalBlock
            | K::StructureVoidBlock
            | K::MovingPistonBlock
    )
}

/// `getOnPos(offset)`: with a supporting block its column at `offset` below the feet (the
/// supporting block itself under fences, walls and fence gates), else the block at `offset`
/// below the position. Every path that clears `onGround` clears the supporting block too.
fn on_pos(t: &Tick<'_, '_>, offset: f64) -> BlockPos {
    let p = t.pos();
    let y = floor(p.y - offset);
    let Some(s) = t.mob_ref().supporting.filter(|_| t.on_ground()) else {
        return BlockPos::new(floor(p.x), y, floor(p.z));
    };
    if offset <= f64::from(1.0e-5_f32) {
        return s;
    }
    let state = t.level.block(s);
    let tags = crate::block::block_tags();
    let keeps = (offset <= 0.5 && tags.fences.contains(state))
        || tags.walls.contains(state)
        || hybrid_block::class_of_block(state.block()) == hybrid_block::Class::FenceGate;
    if keeps { s } else { BlockPos::new(s.x, y, s.z) }
}

/// `Entity.checkSupportingBlock(onGround, movement)` after a move (`movement` is the
/// collided movement; `None` for `setOnGround`).
pub(crate) fn check_supporting_block(
    t: &mut Tick<'_, '_>,
    on_ground: bool,
    movement: Option<Vec3>,
    lava_bottom: Option<f64>,
    snow: physics::SnowCollision,
) {
    if !on_ground {
        let m = t.mob();
        m.ground_no_blocks = false;
        m.supporting = None;
        return;
    }
    let b = t.aabb();
    let test = Aabb::new(
        b.min_x,
        b.min_y - 1.0e-6,
        b.min_z,
        b.max_x,
        b.min_y,
        b.max_z,
    );
    let at = t.pos();
    let view = t.level.view();
    let find = |area: &Aabb| {
        physics::supporting_block_in_context(&view, area, at, b.min_y, lava_bottom, snow)
    };
    let mut found = find(&test);
    let m = t.mob_ref();
    if found.is_some() || m.ground_no_blocks {
        t.mob().supporting = found;
    } else if let Some(mv) = movement {
        found = find(&test.offset(-mv.x, 0.0, -mv.z));
        t.mob().supporting = found;
    }
    t.mob().ground_no_blocks = found.is_none();
}

/// `getBlockPosBelowThatAffectsMyMovement`.
fn pos_below_affecting_movement(t: &Tick<'_, '_>) -> BlockPos {
    on_pos(t, f64::from(0.500_001_f32))
}

/// `Mth.equal(double, double)`.
fn java_equal(a: f64, b: f64) -> bool {
    (b - a).abs() < 1.0e-5
}

/// 26.4 `updateFallDistanceAndCheckFallDamage` (from `applyEffectsFromBlocks`): the fall of
/// this tick's moves `ya`, scaled by the fluids' multiplier, then
/// `LivingEntity.checkFallDamage` → `Entity.checkFallDamage` → `Block.fallOn`.
pub(super) fn check_fall_damage(
    t: &mut Tick<'_, '_>,
    (ya, multiplier): (f64, f32),
    on_ground: bool,
    on_state: BlockState,
    on_pos: BlockPos,
) {
    if ya < 0.0 {
        t.mob().fall_distance -= ya;
    }
    t.mob().fall_distance *= f64::from(multiplier);
    if on_ground {
        let distance = t.mob_ref().fall_distance;
        if distance > 0.0 {
            // `onChangedBlock` of a landing.
            Game::mob_changed_block(t);
            if !t.exists() {
                return;
            }
            fall_particles(t, distance, on_state, on_pos);
        }
    }
    if on_ground {
        let distance = t.mob_ref().fall_distance;
        // Paper's `EntityLandEvent`: cancelled, the landing does nothing.
        if distance > 0.0
            && let Some(distance) =
                crate::gameplay_actions::entity_land(t.level, t.ents, t.id, on_pos, distance)
        {
            // `TurtleEggBlock.fallOn`: zombies land on eggs without breaking them.
            if on_state.block() == hybrid_data::block::ids::TURTLE_EGG
                && !crate::mob::fam::undead::zombies::is_zombie(t.mob_ref().kind)
            {
                trample_turtle_egg(t, 3);
            }
            let pos = t.pos();
            post_game_event(
                t,
                crate::game_events::events().hit_ground,
                pos,
                Some(on_state),
            );
            match t.env.facts.landing(on_state) {
                Landing::Fall(m) => {
                    cause_fall_damage(t, distance, m);
                }
                // `SlimeBlock.fallOn`: mobs never suppress the bounce.
                Landing::Slime => {
                    cause_fall_damage(t, distance, 0.0);
                }
                Landing::Honey => {
                    // `HoneyBlock.fallOn`.
                    kinds::play_sound(t, names::sound_event::BLOCK_HONEY_BLOCK_SLIDE, 1.0, 1.0);
                    let id = t.id;
                    entity_event(t, id, 54);
                    if cause_fall_damage(t, distance, 0.2) && t.exists() {
                        kinds::play_sound(t, names::sound_event::BLOCK_HONEY_BLOCK_FALL, 0.5, 0.75);
                    }
                }
                Landing::Stalagmite => {
                    cause_fall_damage(t, distance + 2.5, 2.0);
                }
                Landing::Bed => {
                    cause_fall_damage(t, distance * f64::from(1.0_f32 - 0.5), 1.0);
                }
                Landing::Farmland => {
                    // `FarmlandBlock.fallOn`: the level random decides, mob griefing allows.
                    if f64::from(t.env.random.next_float()) < distance - 0.5
                        && t.env.rules.bool(Rule::MOB_GRIEFING)
                    {
                        let dims = t.core().dims();
                        if crate::block::contact::can_trample(dims.width, dims.height) {
                            // `pushEntitiesUp` snaps the mob within its own move: it has
                            // not moved this tick for its body rotation (the push follows).
                            t.core_mut().set_old_pos();
                            let id = t.id;
                            t.cx.actions
                                .push(super::WorldAction::TrampleFarmland(on_pos, id, None));
                        }
                    }
                    cause_fall_damage(t, distance, 1.0);
                }
                Landing::PowderSnow => {
                    // `PowderSnowBlock.fallOn`: no damage, only the fall sound.
                    if distance >= 4.0 {
                        let sound = if distance < 7.0 {
                            t.mob_ref().kind.fall_sound_small()
                        } else {
                            t.mob_ref().kind.fall_sound_big()
                        };
                        kinds::play_sound(t, sound, 1.0, 1.0);
                    }
                }
            }
        }
        if t.exists() {
            t.mob().fall_distance = 0.0;
        }
    }
}

/// `LivingEntity.checkFallDamage`: the landing dust of a fall of at least one damaging
/// block, more for higher falls.
fn fall_particles(t: &mut Tick<'_, '_>, distance: f64, on_state: BlockState, on_pos: BlockPos) {
    let power = floor(distance + 1.0e-6 - t.mob_ref().attrs.safe_fall_distance).max(0);
    if power <= 0 || on_state.is_air() {
        return;
    }
    let p = t.pos();
    let (mut x, mut z) = (p.x, p.z);
    let here = t.block_pos();
    if on_pos.x != here.x || on_pos.z != here.z {
        let x_diff = x - f64::from(on_pos.x) - 0.5;
        let z_diff = z - f64::from(on_pos.z) - 0.5;
        let max = x_diff.abs().max(z_diff.abs());
        x = f64::from(on_pos.x) + 0.5 + x_diff / max * 0.5;
        z = f64::from(on_pos.z) + 0.5 + z_diff / max * 0.5;
    }
    let scale = (f64::from(0.2_f32) + f64::from(power) / 15.0).min(2.5);
    let count = (150.0 * scale) as i32;
    let mut particle = crate::level::particles::simple(names::particle_type::BLOCK);
    hybrid_protocol::codec::write_varint(&mut particle.options, i32::from(on_state.0));
    t.cx.send_particles(
        particle,
        Vec3::new(x, p.y, z),
        count,
        Vec3::ZERO,
        f64::from(0.15_f32),
    );
}

/// `LivingEntity.causeFallDamage`; returns whether the mob took damage.
fn cause_fall_damage(t: &mut Tick<'_, '_>, distance: f64, multiplier: f32) -> bool {
    if t.mob_ref().kind.fall_damage_immune(t.level.game_data()) {
        return false;
    }
    // `AbstractHorse.causeFallDamage` passes the fall on only after taking damage itself;
    // `Entity.causeFallDamage` first.
    let kind = t.mob_ref().kind;
    let horse = crate::mob::fam::companion::is_horse(kind)
        || matches!(kind, super::Kind::Camel | super::Kind::CamelHusk);
    if !horse {
        propagate_fall(t, distance, multiplier);
    }
    let attrs = t.mob_ref().attrs;
    let power = distance + 1.0e-6 - attrs.safe_fall_distance;
    let damage = floor(power * f64::from(multiplier) * attrs.fall_damage_multiplier);
    if damage > 0 {
        let sound = if damage > 4 {
            t.mob_ref().kind.fall_sound_big()
        } else {
            t.mob_ref().kind.fall_sound_small()
        };
        kinds::play_sound(t, sound, 1.0, 1.0);
        play_block_fall_sound(t);
        let source = DamageSource::of(t.env.types.fall);
        let hurt = hurt_self(t, source, damage as f32);
        if horse && t.exists() {
            propagate_fall(t, distance, multiplier);
        }
        kinds::on_fall_damage(t, distance);
        return hurt;
    }
    kinds::on_fall_damage(t, distance);
    false
}

/// `Entity.propagateFallToPassengers`: every passenger takes the fall too.
fn propagate_fall(t: &mut Tick<'_, '_>, distance: f64, multiplier: f32) {
    let passengers = t.ents.passengers_of(t.id).to_vec();
    for p in passengers {
        if t.ents.mob(p).is_some() {
            let mut pt = Tick {
                level: t.level,
                ents: &mut *t.ents,
                env: &mut *t.env,
                cx: &mut *t.cx,
                id: p,
            };
            cause_fall_damage(&mut pt, distance, multiplier);
        } else if t.ents.player(p).is_some() {
            let kind = t.env.types.fall;
            crate::survival::player::passenger_fall(t.ents, t.env, p, distance, multiplier, kind);
        }
    }
}

/// `LivingEntity.playBlockFallSound`: the fall sound of the block 0.2 below the feet.
fn play_block_fall_sound(t: &mut Tick<'_, '_>) {
    let p = t.pos();
    let state = t.level.block(BlockPos::new(
        floor(p.x),
        floor(p.y - f64::from(0.2_f32)),
        floor(p.z),
    ));
    if state.is_air() {
        return;
    }
    let st = state.block().sound();
    let sound = hybrid_protocol::packets::play::clientbound::SoundEvent(i32::from(st.fall_sound));
    play_sound_event(t, sound, st.volume * 0.5, st.pitch * 0.75);
}

/// Queues `TurtleEggBlock.destroyEgg` for the eggs the mob stands on.
fn trample_turtle_egg(t: &mut Tick<'_, '_>, randomness: i32) {
    let pos = on_pos(t, f64::from(0.2_f32));
    // `canDestroyEgg`: living entities but turtles and bats, with `mob_griefing`.
    let can_destroy = !matches!(t.mob_ref().kind, super::Kind::Turtle | super::Kind::Bat)
        && t.env.rules.bool(Rule::MOB_GRIEFING);
    t.cx.actions.push(super::WorldAction::TrampleTurtleEgg {
        pos,
        by: t.id,
        can_destroy,
        randomness,
    });
}

/// `Mob.serverAiStep`.
fn server_ai_step(t: &mut Tick<'_, '_>) {
    {
        let m = t.mob();
        m.no_action_time += 1;
        m.seen.clear();
        m.unseen.clear();
    }
    // Paper's `Mob.aware`: an unaware mob thinks nothing, only its physics run.
    if !t.ents.aware(t.id) {
        return;
    }
    let id_based = t.mob_ref().tick_count + t.core().network_id().0;
    let full = id_based % 2 == 0 || t.mob_ref().tick_count <= 1;
    let without_ai = t.ents.npc_without_ai(t.id);
    if without_ai {
        // A plugin's NPC without AI: only its controls run (Citizens' NPCs on Paper).
    } else if t.cx.ai_throttled {
        // Dynamic activation: the mob goes on with the goals it chose before.
    } else if full {
        goals::tick_selector(t, goals::Which::Targets);
        goals::tick_selector(t, goals::Which::Goals);
    } else {
        goals::tick_running(t, goals::Which::Targets, false);
        goals::tick_running(t, goals::Which::Goals, false);
    }
    if !t.exists() {
        return;
    }
    nav::tick(t);
    if !without_ai && !t.mob_ref().removed {
        kinds::custom_server_ai_step(t);
    }
    if !t.exists() {
        return;
    }
    if !super::boss::move_control(t) {
        nav::tick_move_control(t);
    }
    nav::tick_look_control(t);
    if t.mob_ref().kind == super::Kind::Rabbit {
        super::fam::companion::rabbit::jump_control(t);
        return;
    }
    let m = t.mob();
    m.jumping = m.jump;
    m.jump = false;
}

/// `Mob.shouldDespawnInPeaceful` with Paper's `despawnInPeacefulOverride`.
pub fn despawns_in_peaceful(
    ents: &crate::state::Entities,
    id: EntityId,
    kind: super::Kind,
) -> bool {
    ents.paper(id)
        .and_then(|s| s.peaceful_despawn)
        .unwrap_or_else(|| !kind.allowed_in_peaceful())
}

/// `Mob.checkDespawn`.
pub fn check_despawn(t: &mut Tick<'_, '_>) {
    despawn(t.ents, t.cx, t.env.difficulty, t.id);
}

/// `Mob.checkDespawn` of a mob that does not tick this time: Vanilla calls it for every entity
/// of the tick list (entity ticking chunks) before it asks whether the entity is within the
/// simulation distance, and Paper also for the mobs its activation range leaves inactive.
/// Without it such mobs never despawn and fill the natural spawn caps. Returns whether the mob
/// was removed.
pub fn check_despawn_idle(
    ents: &mut crate::state::Entities,
    cx: &super::MobContext,
    difficulty: crate::rules::Difficulty,
    id: EntityId,
) -> bool {
    despawn(ents, cx, difficulty, id);
    ents.mob(id).is_some_and(|m| m.removed)
}

fn despawn(
    ents: &mut crate::state::Entities,
    cx: &super::MobContext,
    difficulty: crate::rules::Difficulty,
    id: EntityId,
) {
    let (Some(m), Some(e)) = (ents.mob(id), ents.store.get(id)) else {
        return;
    };
    // `Mob.checkDespawn`: armor stands and mannequins are no `Mob`.
    if m.kind.family() == super::Family::Decor {
        return;
    }
    let (kind, pos) = (e.kind(), e.pos());
    if difficulty == crate::rules::Difficulty::Peaceful && despawns_in_peaceful(ents, id, m.kind) {
        remove_despawned(ents, id);
        return;
    }
    if !cx.has_players {
        return;
    }
    // `isPersistenceRequired || requiresCustomPersistence` (a passenger or leashed).
    let persistent = m.persistent
        || super::fam::requires_custom_persistence(m)
        || ents.vehicle_of(id).is_some()
        || ents.is_leashed(id);
    let category = super::spawn::Category::of(kind);
    let despawn = f64::from(category.map_or(128, super::spawn::Category::despawn_distance));
    let hard = cx.settings.hard_despawn_range.unwrap_or(despawn);
    let soft = cx.settings.soft_despawn_range;
    // `getNearestPlayer(this, -1.0)`: the distance is only compared with the two ranges, so
    // players farther than both on an axis need not be found.
    let reach = hard.max(soft).max(128.0);
    let mut nearest = f64::MAX;
    let mut found = false;
    ents.store.players_around(pos, reach, |player| {
        if let Some(e) = ents.store.get(player) {
            let dist = e.pos().distance_to_sqr(pos);
            // `getNearestPlayer` skips spectators (looked up only for a closer player) and
            // the dead players `tickDeath` removed from the level (a dying one still counts).
            if dist < nearest
                && !ents.player(player).is_some_and(|p| {
                    p.game_mode == hybrid_config::GameMode::Spectator || p.survival.removed
                })
                && ents.affects_spawning(player)
            {
                nearest = dist;
                found = true;
            }
        }
        false
    });
    // `getNearestPlayer` found nobody (only spectators, or players in other worlds): Vanilla
    // neither despawns nor resets the idle time. One beyond the ranges still counts.
    if !found
        && !ents.all_players().any(|(pid, player)| {
            player.game_mode != hybrid_config::GameMode::Spectator
                && !player.survival.removed
                && ents.affects_spawning(pid)
        })
    {
        return;
    }
    let far_away_ok = super::fam::remove_when_far_away_mob(m, nearest);
    if !persistent && nearest > hard * hard && far_away_ok {
        remove_despawned(ents, id);
        return;
    }
    let Some(m) = ents.mob_mut(id) else {
        return;
    };
    if !persistent
        && m.no_action_time > 600
        && m.random.next_int_bounded(800) == 0
        && nearest > soft * soft
        && far_away_ok
    {
        m.removed = true;
        m.despawned = true;
    } else if nearest < soft * soft {
        m.no_action_time = 0;
    }
}

fn remove_despawned(ents: &mut crate::state::Entities, id: EntityId) {
    if let Some(m) = ents.mob_mut(id) {
        m.removed = true;
        m.despawned = true;
    }
}

/// `Mob.getMaxFallDistance`.
pub fn max_fall_distance(t: &Tick<'_, '_>) -> i32 {
    let m = t.mob_ref();
    if !m.target.is_some_and(|id| {
        goals::can_attack_with_players(t, id, t.level.lent_path_exclusions.as_ref())
    }) {
        return 3;
    }
    if m.kind == super::Kind::Creeper {
        return floor(f64::from(m.health - 1.0 + 3.0));
    }
    let mut sacrifice = (m.health - m.max_health() * 0.33) as i32;
    sacrifice -= (3 - t.env.difficulty as i32) * 4;
    if sacrifice < 0 {
        sacrifice = 0;
    }
    floor(f64::from(sacrifice as f32 + 3.0))
}

/// `Sensing.hasLineOfSight` with its per-tick cache.
pub fn has_line_of_sight(t: &mut Tick<'_, '_>, target: EntityId) -> bool {
    if t.mob_ref().seen.contains(&target) {
        return true;
    }
    if t.mob_ref().unseen.contains(&target) {
        return false;
    }
    let can_see = direct_sight(t, target);
    let m = t.mob();
    if can_see {
        m.seen.push(target);
    } else {
        m.unseen.push(target);
    }
    can_see
}

/// LivingEntity.hasLineOfSight, without Sensing's per-tick cache.
pub(crate) fn direct_sight(t: &Tick<'_, '_>, target: EntityId) -> bool {
    let Some(other) = t.other(target) else {
        return false;
    };
    let p = t.pos();
    let from = Vec3::new(p.x, t.eye_y(), p.z);
    let to = Vec3::new(other.pos.x, other.eye_y, other.pos.z);
    !super::fam::illager::ravager::sight_blocked(t.mob_ref())
        && to.distance_to_sqr(from) <= 128.0 * 128.0
        && physics::clip_as(t.level as &dyn Blocks, from, to, p.y).is_none()
}

mod hooked;
mod moving;
mod pushable;
pub use hooked::{heal_entity, heal_for, ignite_by, ignite_self, regain};
pub use moving::{move_by_piston, move_self};
pub mod sun_burn;
#[cfg(test)]
mod tests;
