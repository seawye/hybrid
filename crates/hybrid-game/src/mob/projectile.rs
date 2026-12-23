//! Arrows (`AbstractArrow`, `Arrow` with its potion, `SpectralArrow`) shot by bows,
//! skeletons, strays and bogged.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{ArmorStand, ExperienceOrbActions, Game};
use hybrid_data::names;

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_data::block::property::DRAG;
use hybrid_data::entity::ids as entity_ids;
use hybrid_protocol::packets::play::clientbound::SoundSource;
use hybrid_world::entity::{EntityFlags, EntityId, NewEntity, Rotation};

use super::{MobContext, Tick, atan2_deg};
use crate::hook_events::Shot;
use crate::output::play_sound;
use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;
use crate::state::motion::FluidTracking;

mod spawned;
use spawned::queue_projectile_spawned;
pub use spawned::run_projectile_spawned;
mod mob_arrow;
pub(crate) use mob_arrow::mob_arrow;

mod arrow_tick;
pub use arrow_tick::*;
pub mod plugin_hit;

/// Whether `kind` is an arrow (`Arrow` or `SpectralArrow`).
pub fn is_arrow_kind(kind: hybrid_data::entity::EntityTypeId) -> bool {
    kind == entity_ids::ARROW || kind == entity_ids::SPECTRAL_ARROW
}

/// Whether `kind` is a `Projectile` (arrows, tridents, thrown items and potions, fireballs,
/// skulls, wind charges, llama spit, shulker bullets, fishing hooks, fireworks): Paper fires
/// `ProjectileLaunchEvent` when one is added to the world.
pub fn is_projectile_kind(kind: hybrid_data::entity::EntityTypeId) -> bool {
    use crate::mob::missile::MissileKind;
    is_arrow_kind(kind)
        || kind == entity_ids::WITHER_SKULL
        || kind == entity_ids::DRAGON_FIREBALL
        || MissileKind::of(kind)
            .is_some_and(|k| !matches!(k, MissileKind::EvokerFangs | MissileKind::EyeOfEnder))
}

pub use crate::state::mob::projectile::{ArrowData, StuckArrows};

impl ArrowData {
    /// An arrow that was just shot.
    pub fn shot(
        owner: Option<EntityId>,
        base_damage: f64,
        pickup: u8,
        random_state: i64,
        item: crate::item::ItemStack,
    ) -> ArrowData {
        ArrowData {
            owner,
            owner_uuid: None,
            base_damage,
            in_ground: false,
            life: 0,
            shake: 0,
            crit: false,
            left_owner: false,
            last_state: None,
            tick_count: 0,
            pickup,
            random_state,
            knockback: 0.0,
            fire: 0,
            fluids: FluidTracking::default(),
            item: crate::state::cut::Tracked::new(item),
            in_ground_time: 0,
            spectral_duration: 200,
            has_been_shot: false,
            pierce_level: 0,
            pierced: Vec::new(),
            pierced_killed: Vec::new(),
            crossbow_sound: false,
            weapon: crate::state::cut::Tracked::new(None),
            last_deflected: None,
        }
    }

    /// The arrow's `potion_contents` (`Arrow.getPotionContents`).
    pub fn potion(&self) -> crate::effect::potion::PotionContents {
        crate::effect::potion::PotionContents::of_stack(&self.item)
    }

    /// `ID_EFFECT_COLOR`: the potion colour, -1 without a potion.
    pub fn color(&self) -> i32 {
        let contents = self.potion();
        if contents == crate::effect::potion::PotionContents::default() {
            -1
        } else {
            contents.color()
        }
    }
}

/// The item an arrow item is shot as (`ArrowItem.createArrow`): its entity type and the
/// pickup stack (count 1).
pub fn arrow_of(
    ammo: &crate::item::ItemStack,
) -> (hybrid_data::entity::EntityTypeId, crate::item::ItemStack) {
    let mut item = ammo.clone();
    item.count = 1;
    let kind = if crate::item::item_id(ammo).name() == names::item::SPECTRAL_ARROW {
        entity_ids::SPECTRAL_ARROW
    } else {
        entity_ids::ARROW
    };
    (kind, item)
}

/// `startUsingItem` with the bow: the "using item" living flag is synched.
pub fn start_using_item(t: &mut Tick<'_, '_>) {
    let m = t.mob();
    m.using_item = 0;
    m.stabbed.clear();
    t.core_mut().mark_data_dirty();
}

/// `stopUsingItem`.
pub fn stop_using_item(t: &mut Tick<'_, '_>) {
    if t.mob_ref().using_item >= 0 {
        let m = t.mob();
        m.using_item = -1;
        m.stabbed = Vec::new();
        t.core_mut().mark_data_dirty();
    }
}

/// `Projectile.getMovementToShoot` and `shoot`: the velocity and rotation of a shot.
pub fn shoot(
    random: &mut LegacyRandom,
    dir: Vec3,
    power: f32,
    uncertainty: f32,
) -> (Vec3, Rotation) {
    let spread = 0.017_227_5 * f64::from(uncertainty);
    let n = dir.normalize();
    let v = Vec3::new(
        n.x + random.triangle(0.0, spread),
        n.y + random.triangle(0.0, spread),
        n.z + random.triangle(0.0, spread),
    ) * f64::from(power);
    let sd = (v.x * v.x + v.z * v.z).sqrt();
    let rot = Rotation {
        y_rot: atan2_deg(v.x, v.z) as f32,
        x_rot: atan2_deg(v.y, sd) as f32,
        y_head_rot: 0.0,
    };
    (v, rot)
}

/// `BowItem.releaseUsing` / `ProjectileWeaponItem.shoot` of one arrow: spawns it at `start`
/// flying along `dir` with `power` and `uncertainty`, fired from `weapon` (Flame sets it on
/// fire; Power and Punch apply at the hit), with the shooter's `movement` added after the
/// spread (`shootFromRotation`). Dispensers and other shooters use it too. An `owner` shooting
/// a `weapon` asks Bukkit's `EntityShootBowEvent` first, with the force that comes with the
/// weapon (a bow's draw, not the arrow's speed). `crossbow`: the pierce level of a crossbow's
/// arrow.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn shoot_arrow(
    seeds: &crate::seeds::Seeds,
    game_data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    level: Option<&Level>,
    network_ids: &hybrid_world::entity::NetworkIds,
    start: Vec3,
    dir: Vec3,
    (power, uncertainty, movement): (f32, f32, Vec3),
    owner: Option<EntityId>,
    weapon: Option<(&crate::item::ItemStack, f32)>,
    ammo: &crate::item::ItemStack,
    crit: bool,
    pickup: u8,
    crossbow: Option<u8>,
) -> Shot {
    let (weapon, force) = weapon.map_or((None, 0.0), |(w, force)| (Some(w), force));
    // The arrow's own random (its constructor), then `shoot` draws the spread from it.
    let mut own = LegacyRandom::new(crate::seeds::new_entity_seed(seeds));
    let uuid = crate::seeds::new_uuid(seeds);
    let (velocity, rot) = shoot(&mut own, dir, power, uncertainty);
    let velocity = velocity + movement;
    let (kind, item) = arrow_of(ammo);
    let mut data = ArrowData::shot(owner, 2.0, pickup, own.state(), item);
    data.crit = crit;
    *data.weapon = weapon.cloned();
    if let Some(pierce) = crossbow {
        data.pierce_level = pierce;
        data.crossbow_sound = true;
    }
    let mut new = NewEntity::new(kind, network_ids.next(), uuid, start);
    new.velocity = velocity;
    new.rot = rot;
    new.flags = EntityFlags::HAS_IMPULSE;
    let id = ents.make_arrow(new, data);
    let shot = shoot_made(ents, level, id, owner, weapon.map(|w| (w, force)), ammo);
    if shot == Shot::Flies(id) {
        flame(game_data, ents, id, weapon);
        queue_projectile_spawned(game_data, ents, id, ammo, weapon);
    }
    shot
}

/// The shot of the projectile `id`, made but not added: Bukkit's `EntityShootBowEvent` of an
/// `owner` with a `weapon` (and its force), then `Projectile.spawnProjectile`.
pub(crate) fn shoot_made(
    ents: &mut Entities,
    level: Option<&Level>,
    id: EntityId,
    owner: Option<EntityId>,
    weapon: Option<(&crate::item::ItemStack, f32)>,
    ammo: &crate::item::ItemStack,
) -> Shot {
    if let (Some(owner), Some((weapon, force))) = (owner, weapon) {
        let shot = crate::hook_events::shoot_bow_of(ents, level, owner, weapon, ammo, id, force);
        if shot != Shot::Flies(id) {
            return shot;
        }
    }
    crate::gameplay_actions::added_to_world(ents, id);
    if ents.launched(level, id, owner) {
        Shot::Flies(id)
    } else {
        Shot::Removed
    }
}

/// Flame of `weapon` on the arrow `id` just added (`onProjectileSpawned`); Power and Punch
/// apply at the hit.
fn flame(
    game_data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    id: EntityId,
    weapon: Option<&crate::item::ItemStack>,
) {
    if weapon.is_none_or(|w| {
        super::attack::combat_data(game_data)
            .enchants
            .projectile_ignite(w)
            .is_none()
    }) {
        return;
    }
    if let Some(a) = ents.arrow_mut(id) {
        // `igniteForSeconds(100)`.
        a.fire = a.fire.max(2000);
    }
    if let Some(mut e) = ents.store.get_mut(id) {
        e.set_flags(EntityFlags::ON_FIRE, true);
    }
}

/// `AbstractSkeleton.performRangedAttack` with the bow's draw `power`.
pub fn skeleton_shoot(t: &mut Tick<'_, '_>, target: EntityId, power: f32) {
    let Some(o) = t.other(target) else {
        return;
    };
    let p = t.pos();
    // `getEyeY() - 0.1F`.
    let start = Vec3::new(p.x, t.eye_y() - f64::from(0.1_f32), p.z);
    let difficulty = t.env.difficulty;
    let id = t.id;
    // `getItemInHand(getWeaponHoldingHand(BOW))` and `getProjectile(bow)`: an arrow held in
    // a hand (off hand first), else a plain arrow.
    let (weapon, ammo) = {
        use crate::item::EquipmentSlot;
        let m = t.mob_ref();
        let bow = hybrid_data::item::ids::BOW.0;
        let main = m.equipment.get(EquipmentSlot::MainHand);
        let off = m.equipment.get(EquipmentSlot::OffHand);
        let weapon = if !main.is_empty() && main.item == bow {
            main.clone()
        } else {
            off.clone()
        };
        let is_arrow = |s: &crate::item::ItemStack| {
            !s.is_empty()
                && t.level
                    .game_data()
                    .is_some_and(|d| d.tags.item(s.item, hybrid_data::tags::item::ARROWS))
        };
        let ammo = if is_arrow(off) {
            Some(off.clone())
        } else if is_arrow(main) {
            Some(main.clone())
        } else {
            None
        };
        (weapon, ammo)
    };
    let level = t.level;
    let m = t.mob();
    // The arrow's own random (its constructor); `setBaseDamageFromMob` and `shoot` draw from
    // it, not from the skeleton's.
    let mut own = LegacyRandom::new(crate::seeds::new_entity_seed(&level.seeds));
    // `getArrow` of the skeleton kinds: tipped arrows and the wither skeleton's fire.
    let (effect, fire) = super::fam::undead::skeleton_arrow(m.kind);
    let (kind, item) = match &ammo {
        None => (entity_ids::ARROW, mob_arrow(effect)),
        Some(a) => {
            let (kind, mut item) = arrow_of(a);
            // `Arrow.addEffect` onto the held arrow's potion.
            if kind == entity_ids::ARROW
                && let Some(e) = effect
            {
                let mut contents = crate::effect::potion::PotionContents::of_stack(&item);
                contents.custom_effects.push(e);
                item.set_component(
                    hybrid_protocol::components::ids::POTION_CONTENTS,
                    contents.encode(),
                );
            }
            (kind, item)
        }
    };
    // The `AbstractArrow` constructor with the weapon: its Piercing level.
    let weapon = (!weapon.is_empty()).then_some(weapon);
    let pierce = match (&weapon, t.level.game_data()) {
        (Some(w), Some(d)) => {
            d.enchants
                .piercing_count(t.level.game_data(), w, &item, t.env.random)
        }
        _ => 0,
    };
    let base_damage =
        f64::from(power) * 2.0 + own.triangle(f64::from(difficulty as i32) * 0.11, 0.574_25);
    let xd = o.pos.x - p.x;
    // `target.getY(0.3333333333333333)`.
    let target_y = o.pos.y + f64::from(o.height) * 0.333_333_333_333_333_3;
    let yd = target_y - start.y;
    let zd = o.pos.z - p.z;
    let dist = (xd * xd + zd * zd).sqrt();
    let uncertainty = (14 - difficulty as i32 * 4) as f32;
    let (velocity, rot) = shoot(
        &mut own,
        // `getTrajectoryCorrectionFactor`: the arrow's gravity 0.05 times 4 (26.4).
        Vec3::new(xd, yd + dist * (0.05 * 4.0), zd),
        1.6,
        uncertainty,
    );
    let uuid = crate::seeds::new_uuid(&t.level.seeds);
    let ammo = item.clone();
    let mut data = ArrowData::shot(Some(id), base_damage, 0, own.state(), item);
    data.crit = false;
    // `igniteForSeconds(100)` of the wither skeleton's arrow.
    data.fire = if fire { 2000 } else { 0 };
    data.pierce_level = u8::try_from(pierce.clamp(0, 127)).unwrap_or(0);
    (*data.weapon).clone_from(&weapon);
    let mut new = NewEntity::new(kind, t.level.network_ids().next(), uuid, start);
    new.velocity = velocity;
    new.rot = rot;
    new.flags = EntityFlags::HAS_IMPULSE;
    if data.fire > 0 {
        new.flags.set(EntityFlags::ON_FIRE, true);
    }
    let arrow = t.ents.make_arrow(new, data);
    let shot = shoot_made(
        t.ents,
        Some(t.level),
        arrow,
        Some(id),
        weapon.as_ref().map(|w| (w, power)),
        &ammo,
    );
    if shot == Shot::Cancelled {
        return;
    }
    if shot == Shot::Flies(arrow) {
        flame(t.level.game_data(), t.ents, arrow, weapon.as_ref());
        queue_projectile_spawned(t.level.game_data(), t.ents, arrow, &ammo, weapon.as_ref());
        run_projectile_spawned(t.level, t.ents, t.env, t.cx);
    }
    let m = t.mob();
    let pitch = 1.0 / (m.random.next_float() * 0.4 + 0.8);
    super::kinds::play_sound(t, names::sound_event::ENTITY_SKELETON_SHOOT, 1.0, pitch);
}

/// `Entity.canBeHitByProjectile` (alive and `isPickable`): living entities but marker armor
/// stands and spectators, end crystals, shulker bullets, the `#redirectable_projectile`s,
/// item frames, paintings and cushions, boats, minecarts, primed TNT and falling blocks.
pub fn can_be_hit_by_projectile(ents: &Entities, id: EntityId) -> bool {
    use super::missile::MissileKind;
    if let Some(p) = ents.player(id) {
        return !p.survival.is_dead_or_dying() && !p.unseen();
    }
    if let Some(m) = ents.mob(id) {
        return m.is_alive() && !(m.kind == super::Kind::ArmorStand && Game::is_marker(m));
    }
    if let Some(d) = ents.missile(id) {
        return !d.removed
            && matches!(
                d.kind,
                MissileKind::Fireball
                    | MissileKind::WindCharge
                    | MissileKind::BreezeWindCharge
                    | MissileKind::ShulkerBullet
            );
    }
    if let Some(s) = ents.special(id) {
        return matches!(s, super::boss::special::SpecialData::EndCrystal(c) if !c.removed);
    }
    if let Some(d) = ents.decor(id) {
        use crate::state::decoration::DecorData;
        return matches!(
            d.data,
            DecorData::Frame(_) | DecorData::Painting(_) | DecorData::Cushion(_)
        );
    }
    // `BlockAttachedEntity.isPickable`: leash knots too.
    ents.store.get(id).is_some_and(|e| {
        let kind = e.kind();
        crate::state::vehicle::BoatKind::of(kind).is_some()
            || crate::state::minecart::MinecartKind::of(kind).is_some()
            || kind == entity_ids::TNT
            || kind == entity_ids::FALLING_BLOCK
            || kind == entity_ids::LEASH_KNOT
    })
}

/// `Projectile.canHitEntity`: `canBeHitByProjectile`, and nothing of the owner's root vehicle
/// (the owner, its mount, the other riders) until the projectile left the owner.
pub fn can_hit_entity(
    ents: &Entities,
    target: EntityId,
    owner: Option<EntityId>,
    left_owner: bool,
) -> bool {
    if !can_be_hit_by_projectile(ents, target) {
        return false;
    }
    let Some(owner) = owner.filter(|&o| ents.store.contains(o)) else {
        return true;
    };
    left_owner || super::root_vehicle(ents, owner) != super::root_vehicle(ents, target)
}

/// `Projectile.isOutsideOwnerCollisionRange`: no pickable entity of the owner's root vehicle
/// (itself and every passenger, `getSelfAndPassengers`) touches `probe` (the projectile's box
/// grown towards its motion and by 1).
pub fn outside_owner_range(ents: &Entities, owner: Option<EntityId>, probe: &Aabb) -> bool {
    let Some(owner) = owner.filter(|&o| ents.store.contains(o)) else {
        return true;
    };
    // `EntitySelector.CAN_BE_PICKED`: no spectators, `isPickable`.
    let touches = |id: EntityId| {
        let pickable = match ents.player(id) {
            Some(p) => !p.unseen(),
            None => ents.mob(id).is_some() || can_be_hit_by_projectile(ents, id),
        };
        pickable
            && ents
                .store
                .get(id)
                .is_some_and(|e| e.aabb().intersects(probe))
    };
    let root = super::root_vehicle(ents, owner);
    if root == owner && ents.passengers_of(owner).is_empty() {
        return !touches(owner);
    }
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        if touches(id) {
            return false;
        }
        stack.extend_from_slice(ents.passengers_of(id));
    }
    true
}

impl StuckArrows {
    /// The arrows' countdown of `LivingEntity.tick`: one arrow falls out after
    /// `20 * (30 - count)` ticks. Returns the count it is about to go to (`setArrowCount`,
    /// [`Self::set_arrows`]); the count itself stays.
    pub fn tick_arrows(&mut self) -> Option<i32> {
        let mut count = self.count;
        Self::countdown(&mut count, &mut self.remove_time).then_some(count)
    }

    /// The stingers' countdown of `LivingEntity.tick`, after the arrows'. Returns whether the
    /// count changed.
    pub fn tick_stingers(&mut self) -> bool {
        Self::countdown(&mut self.stingers, &mut self.remove_stinger_time)
    }

    /// `setArrowCount` with what its event decided (`None`: cancelled). Returns whether the
    /// count changed.
    pub fn set_arrows(&mut self, count: Option<i32>) -> bool {
        match count {
            Some(count) if count != self.count => {
                self.count = count;
                true
            }
            _ => false,
        }
    }

    /// Nothing stuck and no countdown a plugin set.
    pub fn is_empty(&self) -> bool {
        *self == StuckArrows::default()
    }

    fn countdown(count: &mut i32, time: &mut i16) -> bool {
        if *count == 0 {
            return false;
        }
        if *time <= 0 {
            *time = 20 * (30 - i16::try_from((*count).min(30)).unwrap_or(30));
        }
        *time -= 1;
        if *time <= 0 {
            *count -= 1;
            return true;
        }
        false
    }
}

/// `setStingerCount(getStingerCount() + 1)` of a living entity (`Bee.doHurtTarget`).
pub fn add_stinger(ents: &mut Entities, id: EntityId) {
    if ents.mob(id).is_some() {
        if let Some(kinds) = ents.kinds_of_mut(id) {
            let a = kinds.stuck_arrows.entry(id).or_default();
            a.stingers = a.stingers.saturating_add(1);
        }
    } else if let Some(p) = ents.player_mut(id) {
        p.survival.arrows.stingers = p.survival.arrows.stingers.saturating_add(1);
    } else {
        return;
    }
    if let Some(mut e) = ents.store.get_mut(id) {
        e.mark_data_dirty();
    }
}

/// `setArrowCount(getArrowCount() + 1)` of a living entity, with Bukkit's
/// `ArrowBodyCountChangeEvent`.
fn add_stuck_arrow(level: &Level, ents: &mut Entities, id: EntityId) {
    let old = if ents.mob(id).is_some() {
        ents.kinds_of(id)
            .and_then(|k| k.stuck_arrows.get(&id))
            .map_or(0, |a| a.count)
    } else if let Some(p) = ents.player(id) {
        p.survival.arrows.count
    } else {
        return;
    };
    let new = old.saturating_add(1);
    let new = crate::gameplay_actions::arrow_body_count_of(level, ents, id, old, new);
    let Some(new) = new.filter(|&new| new != old) else {
        return;
    };
    if ents.mob(id).is_some() {
        if let Some(kinds) = ents.kinds_of_mut(id) {
            kinds.stuck_arrows.entry(id).or_default().count = new;
        }
    } else if let Some(p) = ents.player_mut(id) {
        p.survival.arrows.count = new;
    }
    if let Some(mut e) = ents.store.get_mut(id) {
        e.mark_data_dirty();
    }
}

/// `getRemainingFireTicks` of a living entity.
fn fire_ticks(ents: &Entities, id: EntityId) -> Option<i32> {
    ents.mob(id)
        .map(|m| m.fire_ticks)
        .or_else(|| ents.player(id).map(|p| p.survival.fire_ticks))
}

/// `Entity.applyEffectsFromBlocks(from, to)` of a projectile whose box was `start_box` at
/// `from`: `entityInside` (buttons, pressure plates, tripwires) of the blocks the box passes
/// on its way ([`crate::survival::inside`]), as world actions.
pub fn inside_blocks(
    level: &Level,
    cx: &mut MobContext,
    id: EntityId,
    start_box: Aabb,
    from: Vec3,
    to: Vec3,
) {
    let dims = level.entities.store.get(id).map_or(
        hybrid_world::entity::Dimensions {
            width: (start_box.max_x - start_box.min_x) as f32,
            height: (start_box.max_y - start_box.min_y) as f32,
        },
        |e| e.dims(),
    );
    let way = [crate::survival::inside::Movement::plain(from, to)];
    crate::block::plate::for_each_inside(level, dims, &way, |pos| {
        cx.actions.push(super::WorldAction::EntityInside(pos, id));
    });
}

/// `Entity.updateFluidInteraction` of a projectile whose box is `aabb`: falling into water
/// splashes (`doWaterSplashEffect`, with draws from its own random), then flowing water and
/// lava push it unless it is not `pushed` (`isPushedByFluid`: an arrow in the ground).
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn flight_fluids(
    level: &Level,
    env: &mut Env<'_>,
    (id, kind): (EntityId, hybrid_data::entity::EntityTypeId),
    (pos, aabb): (Vec3, Aabb),
    velocity: &mut Vec3,
    fluids: &mut FluidTracking,
    random: &mut LegacyRandom,
    pushed: bool,
) {
    let (contact, currents) =
        super::living::fluid_currents(level, crate::survival::blocks::fluid_facts(), aabb, pos);
    let was_tracked = fluids.tracked;
    if fluids.update(&contact) {
        let splash = super::living::water_splash_draws(random, *velocity, kind.info().width, 0.2);
        let source = if kind == entity_ids::SHULKER_BULLET {
            SoundSource::Hostile
        } else {
            SoundSource::Neutral
        };
        super::living::splash_effects(env.out, env.seeds, id, pos, source, splash);
    }
    if pushed {
        *velocity = currents.apply(
            *velocity,
            (contact.in_water(), contact.in_lava()),
            was_tracked,
            Game::lava_current_scale(level),
        );
    }
}

/// [`flight_fluids`] of a projectile where it is now in the store, with the state of its own
/// random.
pub fn stored_flight_fluids(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    id: EntityId,
    (mut fluids, random_state): (FluidTracking, i64),
    pushed: bool,
) -> (FluidTracking, i64) {
    let Some(e) = ents.store.get(id) else {
        return (fluids, random_state);
    };
    let (kind, pos, old) = (e.kind(), e.pos(), e.velocity());
    let mut aabb = e.aabb();
    if kind == entity_ids::WIND_CHARGE || kind == entity_ids::BREEZE_WIND_CHARGE {
        // `AbstractWindCharge.makeBoundingBox`: around the charge, not on top of its position.
        aabb = aabb.offset(0.0, -f64::from(0.15_f32), 0.0);
    }
    let mut velocity = old;
    let mut random = LegacyRandom::from_state(random_state);
    flight_fluids(
        level,
        env,
        (id, kind),
        (pos, aabb),
        &mut velocity,
        &mut fluids,
        &mut random,
        pushed,
    );
    if velocity != old
        && let Some(mut e) = ents.store.get_mut(id)
    {
        e.set_velocity(velocity);
    }
    (fluids, random.state())
}

pub use crate::state::mob::projectile::BubbleDrag;

/// `BubbleColumnBlock.entityInside` (only `isPrecise`) of the bubble columns a throwable
/// passes: on the way `from` to where it is now (`applyEffectsFromBlocks`), or, with `from` =
/// `None`, those in its box (`ThrowableProjectile.handleFirstTickBubbleColumn`). Each pushes the
/// motion up or down, more on the column's top (`onAboveBubbleColumn`, with splash and bubble
/// particles drawn from the level's `random`) than inside it (`onInsideBubbleColumn`).
/// On the way it also keeps the throwable's `fallDistance` ([`update_fall`]).
pub fn bubble_columns(
    level: &Level,
    ents: &mut Entities,
    random: &mut LegacyRandom,
    cx: &mut MobContext,
    id: EntityId,
    from: Option<Vec3>,
    drag: BubbleDrag,
) {
    use hybrid_base::math::floor;
    use hybrid_data::block::ids::BUBBLE_COLUMN;
    let fast_fall = fall_distance(ents, id).is_some_and(|f| *f > 2.5);
    let Some(e) = ents.store.get(id) else {
        return;
    };
    let (pos, dims, aabb) = (e.pos(), e.dims(), e.aabb());
    let mut v = e.velocity();
    // `resetFallDistance` on the way: bubble columns, powder snow and cobwebs (`entityInside`).
    let mut fall_reset = false;
    let bubble =
        |at: BlockPos, down: bool, v: &mut Vec3, random: &mut LegacyRandom, cx: &mut MobContext| {
            let above = level.block(BlockPos::new(at.x, at.y + 1, at.z));
            let nothing_above =
                above.collision_shape().is_empty() && above.fluid_state().is_empty();
            v.y = match (drag, nothing_above, down) {
                (BubbleDrag::Projectile, _, true) => v.y - 0.03,
                (BubbleDrag::Projectile, true, false) => v.y + 0.1,
                (BubbleDrag::Projectile, false, false) => v.y + 0.06,
                (BubbleDrag::Entity, true, true) => (v.y - 0.03).max(-0.9),
                (BubbleDrag::Entity, true, false) => (v.y + 0.1).min(1.8),
                (BubbleDrag::Entity, false, true) => (v.y - 0.03).max(-0.3),
                (BubbleDrag::Entity, false, false) => (v.y + 0.06).min(0.7),
            };
            if nothing_above {
                bubble_column_particles(random, cx, at);
            }
        };
    let drag_down = |state: BlockState| state.get(DRAG) == Some(true);
    match from {
        Some(from) => {
            let way = [crate::survival::inside::Movement::plain(from, pos)];
            let view = level.view();
            let walker = crate::survival::inside::Walker {
                blocks: &view,
                facts: None,
                dims,
                fast_fall,
            };
            walker.walk(&way, |cell| {
                if cell.in_block && cell.precise && cell.state.block() == BUBBLE_COLUMN {
                    fall_reset = true;
                    bubble(cell.pos, drag_down(cell.state), &mut v, random, cx);
                } else if cell.in_block
                    && cell.state.block() == hybrid_data::block::ids::HONEY_BLOCK
                {
                    crate::block::contact::honey_slide(cell.pos, pos, false, dims.width, &mut v);
                } else if cell.in_block
                    && cell.state.block() == hybrid_data::block::ids::POWDER_SNOW
                {
                    fall_reset = true;
                    snowflakes(random, cx, pos, v, cell.pos.y);
                } else if cell.in_block && cell.state.block() == hybrid_data::block::ids::COBWEB {
                    fall_reset = true;
                }
                true
            });
            // `onInsideBlock`: the centre passes a `#fall_damage_resetting` block.
            fall_reset |= super::physics::passes_fall_resetting(level, from, pos);
        }
        None => {
            // `findBlocksIn(getBoundingBox())`: Y, then Z, then X.
            for y in floor(aabb.min_y)..=floor(aabb.max_y) {
                for z in floor(aabb.min_z)..=floor(aabb.max_z) {
                    for x in floor(aabb.min_x)..=floor(aabb.max_x) {
                        let at = BlockPos::new(x, y, z);
                        let state = level.block(at);
                        if state.block() == BUBBLE_COLUMN {
                            fall_reset = true;
                            bubble(at, drag_down(state), &mut v, random, cx);
                        }
                    }
                }
            }
        }
    }
    if v != e.velocity()
        && let Some(mut entity) = ents.store.get_mut(id)
    {
        entity.set_velocity(v);
    }
    update_fall(ents, id, from.map(|from| pos.y - from.y), fall_reset);
}

/// `fallDistance` of a throwable (a missile or a thrown potion).
fn fall_distance(ents: &mut Entities, id: EntityId) -> Option<&mut f64> {
    if ents.missile(id).is_some() {
        return ents.missile_mut(id).map(|d| &mut d.fall_distance);
    }
    match ents.special_mut(id)? {
        crate::mob::boss::special::SpecialData::ThrownPotion(p) => Some(&mut p.fall_distance),
        _ => None,
    }
}

/// `applyEffectsFromBlocks`' `updateFallDistanceAndCheckFallDamage` of a throwable that moved
/// `from` by `fall_y` (`None`: it did not move): a reset on the way ends the fall before this
/// move adds to it; water the last `baseTick` saw ends it (`getFallDistanceMultiplier`).
/// Throwables never stand on the ground, so they never land.
fn update_fall(ents: &mut Entities, id: EntityId, moved: Option<f64>, reset: bool) {
    let water = match ents.missile(id) {
        Some(d) => d.fluids.in_water,
        None => matches!(
            ents.special(id),
            Some(crate::mob::boss::special::SpecialData::ThrownPotion(p)) if p.fluids.in_water
        ),
    };
    let Some(fall) = fall_distance(ents, id) else {
        return;
    };
    if reset {
        *fall = 0.0;
    }
    if let Some(y) = moved
        && y < 0.0
    {
        *fall -= y;
    }
    if water {
        *fall = 0.0;
    }
}

fn snowflakes(random: &mut LegacyRandom, cx: &mut MobContext, pos: Vec3, v: Vec3, y: i32) {
    if (v.x != 0.0 || v.z != 0.0) && random.next_boolean() {
        let vx = (random.next_float() * 2.0 - 1.0) * 0.083_333_336;
        let vz = (random.next_float() * 2.0 - 1.0) * 0.083_333_336;
        let pos = Vec3::new(pos.x, f64::from(y + 1), pos.z);
        let packet = crate::level::particles::snowflake(pos, vx, vz);
        cx.actions
            .push(super::WorldAction::Particles(Box::new(packet)));
    }
}

/// `Entity.sendBubbleColumnParticles`: splashes and bubbles at random spots on the column's
/// top, drawn from the level's random.
fn bubble_column_particles(random: &mut LegacyRandom, cx: &mut MobContext, pos: BlockPos) {
    use crate::level::particles::simple;
    let (x, y, z) = (f64::from(pos.x), f64::from(pos.y + 1), f64::from(pos.z));
    for _ in 0..2 {
        let at = Vec3::new(x + random.next_double(), y, z + random.next_double());
        cx.send_particles(simple(names::particle_type::SPLASH), at, 1, Vec3::ZERO, 1.0);
        let at = Vec3::new(x + random.next_double(), y, z + random.next_double());
        cx.send_particles(
            simple(names::particle_type::BUBBLE),
            at,
            1,
            Vec3::new(0.0, 0.01, 0.0),
            0.2,
        );
    }
}

/// `soundEvent`: what the arrow sounds like when it hits.
/// `isInRain` of an arrow at `pos` (its box is 0.5 high).
fn in_rain(level: &Level, pos: Vec3) -> bool {
    let feet = BlockPos::containing(pos.x, pos.y, pos.z);
    level.is_raining_at(feet)
        || level.is_raining_at(BlockPos::new(
            feet.x,
            hybrid_base::math::floor(pos.y + 0.5),
            feet.z,
        ))
}

/// The fire part of an arrow's `applyEffectsFromBlocks` on the way `from` → `to`: fire blocks
/// (`BaseFireBlock.fireIgnite`) and lava (`lavaIgnite`) set it burning, water and powder snow
/// (`EXTINGUISH`) and rain put it out with the extinguish sound (from the arrow's random);
/// behind Paper's `EntityInsideBlockEvent`. A burning arrow melts the powder snow and lowers
/// the cauldron it goes out in where it may (`Projectile.mayInteract`).
fn fire_effects(
    (level, ents): (&Level, &Entities),
    id: EntityId,
    a: &mut ArrowData,
    random: &mut LegacyRandom,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    (start_box, from, to, v): (Aabb, Vec3, Vec3, Vec3),
) {
    let facts = crate::survival::blocks::fluid_facts();
    let dims = hybrid_world::entity::Dimensions {
        width: (start_box.max_x - start_box.min_x) as f32,
        height: (start_box.max_y - start_box.min_y) as f32,
    };
    let way = [crate::survival::inside::Movement::plain(from, to)];
    let view = level.view();
    let inside = crate::survival::blocks::inside_walk(
        &view,
        facts,
        (dims, false),
        &way,
        None,
        crate::gameplay_actions::inside_veto_of(level, ents, id),
        |cell| {
            if cell.state.block() == hybrid_data::block::ids::POWDER_SNOW {
                snowflakes(env.random, cx, to, v, cell.pos.y);
            }
        },
    );
    if !inside.burns() && a.fire == 0 {
        return;
    }
    let previous = a.fire;
    let griefing = env.rules.bool(crate::rules::Rule::MOB_GRIEFING);
    let owner = a.owner;
    let may_interact = |pos: BlockPos| match owner {
        Some(o) if ents.player(o).is_some() => level.may_interact(o, pos),
        Some(_) => griefing,
        None => true,
    };
    for step in inside.steps() {
        if step.fire.is_some() {
            if a.fire < 0 {
                a.fire += 1;
            }
            if a.fire >= 0 {
                a.fire = a.fire.max(160);
            }
        }
        if step.lava_blocks > 0 {
            a.fire = a.fire.max(300);
        }
        if step.extinguish {
            if a.fire > 0 {
                if let Some(snow) = step.melt_snow
                    && griefing
                    && may_interact(snow)
                    && crate::hook_events::change_block_of(level, ents, id, snow, BlockState::AIR)
                {
                    cx.actions
                        .push(super::WorldAction::DestroyBlock(snow, false));
                }
                if let Some(cauldron) = step.cauldron
                    && may_interact(cauldron)
                {
                    cx.actions
                        .push(super::WorldAction::BurningInCauldron(cauldron));
                }
            }
            a.fire = a.fire.min(0);
        }
    }
    if a.fire > 0 && in_rain(level, to) {
        a.fire = 0;
    }
    if previous > 0 && a.fire <= 0 {
        // `playEntityOnFireExtinguishedSound`.
        let pitch = 1.6 + (random.next_float() - random.next_float()) * 0.4;
        play_sound(
            env.out,
            None,
            to,
            names::sound_event::ENTITY_GENERIC_EXTINGUISH_FIRE,
            SoundSource::Neutral,
            0.7,
            pitch,
            crate::output::sound_seed(env.seeds),
        );
    }
    if a.fire <= 0 && a.fire <= previous {
        a.fire = 0;
    }
}

/// `instanceof AbstractArrow || instanceof WindCharge || instanceof IceBall`: arrows, spectral
/// arrows, tridents, the players' wind charges (not the breeze's) and ice balls.
pub fn is_arrow_or_wind_charge(ents: &Entities, id: EntityId) -> bool {
    ents.store.get(id).is_some_and(|e| {
        let k = e.kind();
        is_arrow_kind(k)
            || k == entity_ids::TRIDENT
            || k == entity_ids::WIND_CHARGE
            || k == entity_ids::ICE_BALL
    })
}

fn hit_sound(a: &ArrowData) -> &'static str {
    if a.crossbow_sound {
        names::sound_event::ITEM_CROSSBOW_HIT
    } else {
        names::sound_event::ENTITY_ARROW_HIT
    }
}

/// `Projectile.lerpRotation`.
pub fn lerp_rotation(old: f32, new: f32) -> f32 {
    let mut old = old;
    while new - old < -180.0 {
        old -= 360.0;
    }
    while new - old >= 180.0 {
        old += 360.0;
    }
    old + (new - old) * 0.2
}

pub use crate::clipping::{aabb_clip, segment_box};
/// `AbstractArrow.playerTouch` and `tryPickup` of arrows and tridents: a player takes a
/// projectile in the ground (a returning trident too) once it no longer shakes. Returns whether
/// it was taken; the caller sends `take` and removes it.
pub fn try_pickup(
    ents: &mut crate::state::Entities,
    projectile: EntityId,
    player: &mut crate::state::PlayerData,
    player_id: EntityId,
) -> bool {
    if ents.missile(projectile).is_some() {
        return super::fam::undead::trident::try_pickup(ents, projectile, player, player_id);
    }
    let Some(a) = ents.arrow(projectile) else {
        return false;
    };
    if !a.in_ground || a.shake > 0 {
        return false;
    }
    let infinite = player.game_mode == hybrid_config::GameMode::Creative;
    match a.pickup {
        1 => {
            let mut item = a.item.clone();
            player.inventory.add(None, &mut item, infinite)
        }
        2 => infinite,
        _ => false,
    }
}

/// `AbstractArrow.onHitEntity`'s `modifyDamage(weapon, target, source, baseDamage)` (Power)
/// and `doKnockback`'s `modifyKnockback(weapon, target, source, 0)` (Punch) of an arrow shot
/// from `weapon`.
fn weapon_hit_values(
    ents: &crate::state::Entities,
    env: &mut crate::state::context::Env<'_>,
    weapon: &crate::item::ItemStack,
    source: &crate::state::damage::DamageSource,
    pos: Vec3,
    target: EntityId,
    base_damage: f64,
) -> (f64, f32) {
    let combat = super::attack::combat_data(env.data);
    let (enchants, tags): (
        &hybrid_gamedata::enchant::Enchantments,
        &dyn hybrid_gamedata::predicate::EntityTags,
    ) = (&combat.enchants, combat);
    if enchants.of(weapon).next().is_none() {
        return (f64::from(base_damage as f32), 0.0);
    }
    let world = crate::loot::EnchantWorld::new(env.level, ents);
    let mut cx = super::attack::damage_context(&world, env.data, env.types, tags, target, source);
    // The arrow is at the hit, its stored position still at the start of the tick.
    if let Some(arrow) = &mut cx.direct_attacker {
        arrow.pos = Some(pos);
    }
    if let Some(s) = &mut cx.source {
        s.direct = cx.direct_attacker;
    }
    let damage = enchants.modify_damage(env.data, weapon, &cx, env.random, base_damage as f32);
    let knockback = enchants.modify_knockback(env.data, weapon, &cx, env.random, 0.0);
    (f64::from(damage), knockback)
}
