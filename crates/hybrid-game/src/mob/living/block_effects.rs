//! Effects of the blocks mobs stand in: freezing, honey and bubble columns.

use super::super::{Tick, kinds};
use super::{check_fall_damage, entity_event, hurt_self, ignite_self, on_pos, trample_turtle_egg};
use crate::hook_events::Combuster;
use crate::rules::Rule;
use crate::state::damage::DamageSource;
use crate::survival::blocks::inside_walk;
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_data::block::property::DRAG;
use hybrid_data::names;
use hybrid_item::effect::{EffectInstance, MobEffect};

/// `applyEffectsFromBlocks` / `checkInsideBlocks`: `stepOn` of the block below, the contact
/// blocks (cactus, berry bushes, campfires, wither roses, powder snow, honey, crops under
/// ravagers), fire, lava, cobwebs and bubble columns.
pub(super) fn apply_effects_from_blocks(t: &mut Tick<'_, '_>) {
    use hybrid_data::block::ids;
    // `getOnPosLegacy` before anything acts: also where the fall lands.
    let effect_pos = on_pos(t, f64::from(0.2_f32));
    let effect_state = t.level.block(effect_pos);
    // `stepOn` of the block below (mobs are never careful).
    step_on_below(t);
    if !t.exists() {
        return;
    }
    let was_freezing = t.mob_ref().ticks_frozen > 0;
    let kind = t.mob_ref().kind;
    // The moves of this tick, then the way to where the mob is now; a mob that did not
    // move: where it stands, for a passenger the way its vehicle took it since the tick
    // started (`applyEffectsFromBlocks`; a teleport starts anew, `snapTo`).
    let mut path = std::mem::take(&mut t.cx.movements);
    let pos = t.pos();
    let old_pos = if t.ents.vehicle_of(t.id).is_some() {
        t.core().old_pos()
    } else {
        pos
    };
    crate::survival::inside::finish(&mut path, old_pos, pos);
    let feet_in_snow = t.level.block(t.block_pos()).block() == ids::POWDER_SNOW;
    let ravager_griefs =
        kind == super::super::Kind::Ravager && t.env.rules.bool(Rule::MOB_GRIEFING);
    let mut stuck = None;
    let mut honey = [BlockPos::new(0, 0, 0); 8];
    let mut honey_count = 0;
    let mut bubbles = [(BlockPos::new(0, 0, 0), false); 4];
    let mut bubble_count = 0;
    let mut eyeblossom = false;
    // `PowderSnowBlock.entityInside` runs once per powder snow block: their heights in the
    // order the mob meets them.
    let mut snow_ys = Vec::new();
    let dims = t.core().dims();
    let fast_fall = t.mob_ref().fall_distance > 2.5;
    // `WebBlock.entityInside`: Weaving halves the slowdown.
    let web = if t.mob_ref().effects.has(MobEffect::WEAVING) {
        Vec3::new(0.5, 0.25, 0.5)
    } else {
        Vec3::new(0.25, f64::from(0.05_f32), 0.25)
    };
    // `checkInsideBlocks` stops at once for a mob that is not alive (`LivingEntity.isAlive`:
    // no health left): a dying mob is no longer slowed, hurt or carried by the blocks it is in.
    let alive = t.mob_ref().is_alive();
    let (id, actions, level) = (t.id, &mut t.cx.actions, t.level);
    // `Spider.makeStuckInBlock`: spiders and cave spiders pass cobwebs.
    let spider = matches!(
        kind,
        super::super::Kind::Spider | super::super::Kind::CaveSpider
    );
    let veto = crate::gameplay_actions::inside_veto_of(level, t.ents, id);
    let way = (dims, fast_fall);
    let walk = if alive { path.as_slice() } else { &[] };
    let inside = inside_walk(t.env.blocks, t.env.facts, way, walk, None, veto, |cell| {
        // `entityInside` of the blocks that slow, carry or react to the mob, in the
        // order it meets them.
        let (pos, block) = (cell.pos, cell.state.block());
        if level.has_entity_inside(cell.state) {
            // The blocks with a behaviour of their own: pressure plates, tripwire, buttons,
            // detector rails, big dripleaves, lily pads.
            actions.push(super::super::WorldAction::EntityInside(pos, id));
        }
        if block == ids::COBWEB {
            if !spider {
                stuck = Some(web);
            }
        } else if block == ids::SWEET_BERRY_BUSH {
            if !matches!(kind, super::super::Kind::Fox | super::super::Kind::Bee) {
                stuck = Some(Vec3::new(f64::from(0.8_f32), 0.75, f64::from(0.8_f32)));
            }
        } else if block == ids::POWDER_SNOW {
            snow_ys.push(pos.y);
            // `Frostbite.makeStuckInBlock` ignores powder snow.
            if feet_in_snow && kind != super::super::Kind::Frostbite {
                stuck = Some(Vec3::new(f64::from(0.9_f32), 1.5, f64::from(0.9_f32)));
            }
        } else if block == ids::HONEY_BLOCK {
            if let Some(slot) = honey.get_mut(honey_count) {
                *slot = pos;
                honey_count += 1;
            }
        } else if block == ids::OPEN_EYEBLOSSOM {
            // `EyeblossomBlock.entityInside` (in `#bee_attractive`).
            eyeblossom |= kind == super::super::Kind::Bee;
        } else if block == ids::BUBBLE_COLUMN {
            // `BubbleColumnBlock.entityInside`: only where the mob ends up.
            if cell.precise
                && let Some(slot) = bubbles.get_mut(bubble_count)
            {
                *slot = (pos, cell.state.get(DRAG) == Some(true));
                bubble_count += 1;
            }
        } else if ravager_griefs
            && matches!(
                hybrid_block::class_of_block(block),
                hybrid_block::Class::Crop | hybrid_block::Class::PitcherCrop
            )
        {
            // `CropBlock.entityInside` / `PitcherCropBlock.entityInside`.
            actions.push(super::super::WorldAction::DestroyBlockBy(pos, true, id));
        }
    });
    // 26.4: the fall of this tick's moves; `onInsideBlock` of a `#fall_damage_resetting`
    // block the centre passes through ends the fall before it.
    let fall_y: f64 = path.iter().map(|m| m.to.y - m.from.y).sum();
    let fall_reset = path
        .iter()
        .any(|m| crate::mob::physics::passes_fall_resetting(t.level, m.from, m.to));
    path.clear();
    t.cx.movements = path;
    // A plugin's `EntityInsideBlockEvent` decided first: nothing acts on an entity gone since.
    if !t.exists() {
        return;
    }
    // The `entityInside` effects that act at once.
    immediate_effects(t, &inside, kind, eyeblossom);
    if !t.exists() {
        return;
    }
    // `PowderSnowBlock.entityInside` acts on a living entity only while its feet are in the
    // snow, once per powder snow block touched.
    if feet_in_snow {
        for y in snow_ys {
            let v = t.velocity();
            if v.x != 0.0 || v.z != 0.0 {
                let p = t.pos();
                crate::block::contact::snowflakes(t.env.random, &mut t.cx.actions, p, y);
            }
        }
    }
    let fire_immune = t.core().kind().info().fire_immune;
    let previous_fire = t.mob_ref().fire_ticks;
    // `wasOnFire = isOnFire()`.
    let was_on_fire = !fire_immune && previous_fire > 0;
    // The collected effects, step by step (`StepBasedCollector.applyAndClear`).
    for step in inside.steps() {
        if !apply_step(t, step, fire_immune) {
            return;
        }
    }
    // `makeStuckInBlock` inside the walk ends the fall (`WitherBoss` ignores it).
    let fall_reset = fall_reset || (stuck.is_some() && kind != super::super::Kind::Wither);
    let effect = (effect_state, effect_pos);
    if !fall_after_walk(t, fall_y, fall_reset, inside.water_visited, effect) {
        return;
    }
    // `isInRain`: the feet's block or the column at the top of the box.
    let p = t.pos();
    let feet = BlockPos::containing(p.x, p.y, p.z);
    let in_rain = (t.env.raining_at)(feet)
        || (t.env.raining_at)(BlockPos::containing(
            f64::from(feet.x),
            t.aabb().max_y,
            f64::from(feet.z),
        ));
    let m = t.mob();
    if in_rain && m.fire_ticks > 0 {
        // `clearFire`.
        m.fire_ticks = 0;
    }
    // Not burning and not ignited this tick: `-getFireImmuneTicks()`, 0 for mobs.
    if !(m.fire_ticks > 0 && !fire_immune) && m.fire_ticks <= previous_fire {
        m.fire_ticks = 0;
    }
    if (was_on_fire && m.fire_ticks <= 0) || (was_freezing && m.ticks_frozen <= 0) {
        extinguish_sound(t);
    }
    // Cobwebs, sweet berry bushes and powder snow slow the next move (`makeStuckInBlock`);
    // `WitherBoss.makeStuckInBlock` does nothing.
    if let Some(s) = stuck
        && kind != super::super::Kind::Wither
    {
        t.mob().stuck_speed = s;
    }
    // `HoneyBlock.entityInside` of each honey block touched.
    for pos in honey.into_iter().take(honey_count) {
        honey_slide(t, pos);
    }
    for (pos, drag_down) in bubbles.into_iter().take(bubble_count) {
        bubble_column(t, pos, drag_down);
    }
}

fn extinguish_sound(t: &mut Tick<'_, '_>) {
    let m = t.mob();
    if m.extinguish_sound_cooldown != 0 {
        return;
    }
    m.extinguish_sound_cooldown = 20;
    if !m.silent {
        let r = &mut m.random;
        let pitch = 1.6 + (r.next_float() - r.next_float()) * 0.4;
        kinds::play_sound(
            t,
            names::sound_event::ENTITY_GENERIC_EXTINGUISH_FIRE,
            0.7,
            pitch,
        );
    }
}

/// 26.4 `updateFallDistanceAndCheckFallDamage` after the walk: the fall of the moves `fall_y`,
/// ended by `fall_reset` or by water touched, halved in lava, then the landing on the block
/// at `getOnPosLegacy`; false when the mob is gone.
#[inline]
fn fall_after_walk(
    t: &mut Tick<'_, '_>,
    fall_y: f64,
    fall_reset: bool,
    water_visited: bool,
    (effect_state, effect_pos): (BlockState, BlockPos),
) -> bool {
    if fall_reset {
        t.mob().fall_distance = 0.0;
    }
    // `EntityFluidInteraction.getFallDistanceMultiplier`: water touched ends the fall, lava
    // halves it.
    let fluids = t.mob_ref().fluids;
    let multiplier = if water_visited || fluids.in_water() {
        0.0
    } else if fluids.in_lava() {
        0.5
    } else {
        1.0
    };
    let on_ground = t.on_ground();
    check_fall_damage(t, (fall_y, multiplier), on_ground, effect_state, effect_pos);
    t.exists() && !t.mob_ref().removed
}

/// `stepOn` of the block below (mobs are never careful).
#[inline]
fn step_on_below(t: &mut Tick<'_, '_>) {
    use hybrid_data::block::ids;
    if t.on_ground() {
        let on = on_pos(t, f64::from(0.2_f32));
        let block = t.level.block(on).block();
        if block == ids::TURTLE_EGG {
            trample_turtle_egg(t, 100);
        } else if crate::block::contact::has_step_on(block) {
            t.cx.actions
                .push(super::super::WorldAction::StepOn(on, t.id));
        } else if block == ids::MAGMA_BLOCK {
            // `MagmaBlock.stepOn`.
            let source = DamageSource::of(t.env.types.hot_floor);
            hurt_self(t, source, 1.0);
        } else if block == ids::SLIME_BLOCK {
            // `SlimeBlock.stepOn`.
            let v = t.velocity();
            if v.y.abs() < 0.1 {
                let scale = 0.4 + v.y.abs() * 0.2;
                t.set_velocity(Vec3::new(v.x * scale, v.y, v.z * scale));
            }
        }
    }
}

/// The `entityInside` effects that act at once: cactus, sweet berry bushes, campfires, wither
/// roses and eyeblossoms.
#[inline]
fn immediate_effects(
    t: &mut Tick<'_, '_>,
    inside: &crate::survival::blocks::Inside,
    kind: super::super::Kind,
    eyeblossom: bool,
) {
    if inside.cactus {
        let source = DamageSource::of(t.env.types.cactus);
        hurt_self(t, source, 1.0);
    }
    if let Some(grown) = inside.berry_bush
        && grown
        && !matches!(kind, super::super::Kind::Fox | super::super::Kind::Bee)
        && t.exists()
    {
        // `SweetBerryBushBlock.entityInside`: the movement since the tick started.
        let moved = t.core().old_pos() - t.pos();
        if moved.x * moved.x + moved.z * moved.z > 0.0
            && (moved.x.abs() >= f64::from(0.003_f32) || moved.z.abs() >= f64::from(0.003_f32))
        {
            let source = DamageSource::of(t.env.types.sweet_berry_bush);
            hurt_self(t, source, 1.0);
        }
    }
    if let Some(damage) = inside.campfire
        && t.exists()
    {
        let source = DamageSource::of(t.env.types.campfire);
        hurt_self(t, source, damage);
    }
    if inside.wither_rose && t.exists() && t.env.difficulty != crate::rules::Difficulty::Peaceful {
        // `WitherRoseBlock.entityInside`.
        let effect = EffectInstance::new(MobEffect::WITHER, 40, 0);
        let type_id = kind.type_id();
        crate::effect::consume::add_effect(
            t.level.game_data(),
            type_id,
            effect,
            &mut crate::effect::living::MobHost { t },
        );
    }
    if eyeblossom
        && t.exists()
        && t.env.difficulty != crate::rules::Difficulty::Peaceful
        && !t.mob_ref().effects.has(MobEffect::POISON)
    {
        // `EyeblossomBlock.entityInside`: a bee in an open eyeblossom is poisoned.
        let effect = EffectInstance::new(MobEffect::POISON, 25, 0);
        let type_id = kind.type_id();
        crate::effect::consume::add_effect(
            t.level.game_data(),
            type_id,
            effect,
            &mut crate::effect::living::MobHost { t },
        );
    }
}

/// One step of the collected effects (`StepBasedCollector.applyAndClear`); false when the mob is
/// gone.
#[inline]
fn apply_step(
    t: &mut Tick<'_, '_>,
    step: &crate::survival::blocks::StepEffects,
    fire_immune: bool,
) -> bool {
    if step.freeze {
        // `InsideBlockEffectType.FREEZE`.
        t.mob().in_powder_snow = true;
        if can_freeze(t.level.game_data(), t.mob_ref()) && !freeze_locked(t) {
            let m = t.mob();
            m.ticks_frozen = (m.ticks_frozen + 1).min(TICKS_TO_FREEZE);
            t.core_mut().mark_data_dirty();
        }
    }
    if step.clear_freeze && t.mob_ref().ticks_frozen != 0 && !freeze_locked(t) {
        // `InsideBlockEffectType.CLEAR_FREEZE`.
        t.mob().ticks_frozen = 0;
        t.core_mut().mark_data_dirty();
    }
    if let Some(damage) = step.fire
        && !fire_immune
    {
        // `BaseFireBlock.fireIgnite`.
        let m = t.mob();
        if m.fire_ticks < 0 {
            m.fire_ticks += 1;
        }
        if m.fire_ticks >= 0 {
            let by = step.fire_pos.map_or(Combuster::Other, Combuster::Block);
            ignite_self(t, 160, by);
        }
        let source = DamageSource::of(t.env.types.in_fire);
        hurt_self(t, source, damage);
    }
    if !t.exists() {
        return false;
    }
    if step.lava_blocks > 0 && !fire_immune {
        // `lavaIgnite` and `lavaHurt`.
        let by = step.lava_pos.map_or(Combuster::Other, Combuster::Block);
        ignite_self(t, 300, by);
        let source = DamageSource::of(t.env.types.lava);
        // The pitch comes from the mob's own random, drawn only for a sound that plays.
        if hurt_self(t, source, 4.0) && !t.mob_ref().silent {
            let pitch = 2.0 + t.mob().random.next_float() * 0.4;
            kinds::play_sound(t, names::sound_event::ENTITY_GENERIC_BURN, 0.4, pitch);
        }
    }
    if !t.exists() {
        return false;
    }
    if let Some(snow) = step.melt_snow
        && t.mob_ref().fire_ticks > 0
        && t.env.rules.bool(Rule::MOB_GRIEFING)
    {
        // `PowderSnowBlock.entityInside`'s `runBefore(EXTINGUISH)`: a burning mob melts it.
        if t.may_change_block(snow, BlockState::AIR) {
            t.cx.actions
                .push(super::super::WorldAction::DestroyBlock(snow, false));
        }
    }
    if let Some(cauldron) = step.cauldron
        && t.mob_ref().fire_ticks > 0
    {
        t.cx.actions
            .push(super::super::WorldAction::BurningInCauldron(cauldron));
    }
    let m = t.mob();
    if step.extinguish && m.fire_ticks > 0 {
        // `clearFire`.
        m.fire_ticks = 0;
    }
    true
}

pub use crate::contact_blocks::TICKS_TO_FREEZE;

/// `LivingEntity.canFreeze`: not an `#immune_to_freezing` kind, not on fire and no
/// `#freeze_immune_wearables` (leather) armor.
fn can_freeze(data: Option<&hybrid_gamedata::GameData>, m: &super::super::MobData) -> bool {
    use super::super::Kind;
    use crate::tags::entity_known as has;
    use hybrid_data::tags::entity_type as bit;
    let immune = has(data, m.kind.type_id(), bit::IMMUNE_TO_FREEZING).unwrap_or(
        matches!(m.kind, Kind::PolarBear | Kind::SnowGolem | Kind::Wither)
            || super::super::fam::undead::is_undead(m.kind),
    );
    // `Skeleton.canFreeze` and `SulfurCube.canFreeze` with a body item.
    if immune
        || m.kind == Kind::Skeleton
        || (!m.kind.type_id().info().fire_immune && m.is_on_fire())
        || (m.kind == Kind::SulfurCube && super::super::fam::undead::cubes::has_body_item(m))
    {
        return false;
    }
    !wears_freeze_immune(data, m)
}

/// `LivingEntity.isWearingFreezeImmuneWearables`: `#freeze_immune_wearables` (leather) in an
/// armor slot.
pub fn wears_freeze_immune(
    data: Option<&hybrid_gamedata::GameData>,
    m: &super::super::MobData,
) -> bool {
    use crate::item::EquipmentSlot;
    use crate::tags::item_known;
    use hybrid_data::item::ids;
    let leather = [
        ids::LEATHER_BOOTS,
        ids::LEATHER_LEGGINGS,
        ids::LEATHER_CHESTPLATE,
        ids::LEATHER_HELMET,
        ids::LEATHER_HORSE_ARMOR,
    ];
    [
        EquipmentSlot::Feet,
        EquipmentSlot::Legs,
        EquipmentSlot::Chest,
        EquipmentSlot::Head,
        EquipmentSlot::Body,
    ]
    .into_iter()
    .any(|slot| {
        let id = crate::item::item_id(m.equipment.get(slot));
        item_known(
            data,
            id.0,
            hybrid_data::tags::item::FREEZE_IMMUNE_WEARABLES,
        )
        .unwrap_or_else(|| leather.contains(&id))
    })
}

/// `LivingEntity.aiStep`'s freezing after `applyEffectsFromBlocks`: thawing outside powder
/// snow, the speed penalty (`removeFrost`, `tryAddFrost`) and the freeze damage every two
/// seconds once fully frozen.
pub(super) fn tick_freezing(t: &mut Tick<'_, '_>) {
    use crate::effect::Operation;
    use crate::effect::attribute::Attribute;
    let effect = t.mob_ref().effects.has(MobEffect::FREEZING);
    if (!can_freeze(t.level.game_data(), t.mob_ref()) || !t.mob_ref().in_powder_snow && !effect)
        && !freeze_locked(t)
    {
        let m = t.mob();
        let before = m.ticks_frozen;
        m.ticks_frozen = (m.ticks_frozen - 2).max(0);
        if m.ticks_frozen != before {
            t.core_mut().mark_data_dirty();
        }
    }
    // `updateFrozenEffectMovementSpeedPenalty`.
    let frozen = t.mob_ref().ticks_frozen;
    let mut changed = frozen <= 0
        && t.mob()
            .effects
            .modifiers
            .remove(Attribute::MOVEMENT_SPEED, POWDER_SNOW_SPEED);
    if frozen > 0 {
        let percent = frozen.min(TICKS_TO_FREEZE) as f32 / TICKS_TO_FREEZE as f32;
        t.mob().effects.modifiers.set(
            Attribute::MOVEMENT_SPEED,
            POWDER_SNOW_SPEED,
            f64::from(-0.05 * percent),
            Operation::AddValue,
        );
        changed = true;
    }
    if changed {
        let id = t.id;
        crate::effect::living::sync_mob(&t.level.seeds, t.ents, t.env.out, id);
    }
    if t.mob_ref().tick_count % 40 == 0
        && frozen >= TICKS_TO_FREEZE
        && can_freeze(t.level.game_data(), t.mob_ref())
    {
        // `freeze` damage, five times for `#freeze_hurts_extra_types`.
        let kind = t.mob_ref().kind;
        let extra = crate::tags::entity_known(
            t.level.game_data(),
            kind.type_id(),
            hybrid_data::tags::entity_type::FREEZE_HURTS_EXTRA_TYPES,
        )
        .unwrap_or(matches!(
            kind,
            super::super::Kind::Strider | super::super::Kind::Blaze | super::super::Kind::MagmaCube
        ));
        let amount = if effect { 1.5 } else { 1.0 };
        let amount = if extra { amount * 5.0 } else { amount };
        let source = DamageSource::of(t.env.types.freeze);
        hurt_self(t, source, amount);
    }
}

/// `Entity.freezeForTicks` of a mob (`FreezingMobEffect`).
pub fn freeze_for_ticks(t: &mut Tick<'_, '_>, ticks: i32) {
    if can_freeze(t.level.game_data(), t.mob_ref()) && !freeze_locked(t) {
        let m = t.mob();
        m.ticks_frozen = m.ticks_frozen.saturating_add(ticks).min(TICKS_TO_FREEZE);
        t.core_mut().mark_data_dirty();
    }
}

/// `SPEED_MODIFIER_POWDER_SNOW_ID`.
const POWDER_SNOW_SPEED: &str = names::block::POWDER_SNOW;

/// `HoneyBlock.entityInside`: a mob sliding down the side of a honey block.
fn honey_slide(t: &mut Tick<'_, '_>, pos: BlockPos) {
    let old_dy = |dy: f64| dy / f64::from(0.98_f32) + 0.08;
    let new_dy = |dy: f64| (dy - 0.08) * f64::from(0.98_f32);
    let p = t.pos();
    let v = t.velocity();
    // `isSlidingDown`.
    if t.on_ground() || p.y > f64::from(pos.y) + 0.9375 - 1.0e-7 || old_dy(v.y) >= -0.08 {
        return;
    }
    let dx = (f64::from(pos.x) + 0.5 - p.x).abs();
    let dz = (f64::from(pos.z) + 0.5 - p.z).abs();
    let overlap = 0.4375 + f64::from(t.core().dims().width / 2.0);
    if !(dx + 1.0e-7 > overlap || dz + 1.0e-7 > overlap) {
        return;
    }
    // `doSlideMovement`.
    let old = old_dy(v.y);
    let velocity = if old < -0.13 {
        let factor = -0.05 / old;
        Vec3::new(v.x * factor, new_dy(-0.05), v.z * factor)
    } else {
        Vec3::new(v.x, new_dy(-0.05), v.z)
    };
    t.set_velocity(velocity);
    t.mob().fall_distance = 0.0;
    // `maybeDoSlideEffects`: living entities.
    if t.env.random.next_int_bounded(5) == 0 {
        kinds::play_sound(t, names::sound_event::BLOCK_HONEY_BLOCK_SLIDE, 1.0, 1.0);
    }
    if t.env.random.next_int_bounded(5) == 0 {
        let id = t.id;
        entity_event(t, id, 53);
    }
}

/// `BubbleColumnBlock.entityInside`: an upward or downward drag, stronger at the top
/// (`onAboveBubbleColumn`) than inside (`onInsideBubbleColumn`).
fn bubble_column(t: &mut Tick<'_, '_>, pos: BlockPos, drag_down: bool) {
    let above = t.level.block(BlockPos::new(pos.x, pos.y + 1, pos.z));
    let nothing_above = above.collision_shape().is_empty() && above.fluid_state().is_empty();
    let v = t.velocity();
    let yd = match (nothing_above, drag_down) {
        (true, true) => (v.y - 0.03).max(-0.9),
        (true, false) => (v.y + 0.1).min(1.8),
        (false, true) => (v.y - 0.03).max(-0.3),
        (false, false) => (v.y + 0.06).min(0.7),
    };
    t.set_velocity(Vec3::new(v.x, yd, v.z));
    if nothing_above {
        send_bubble_column_particles(t, pos);
    } else {
        t.mob().fall_distance = 0.0;
    }
}

/// `Entity.sendBubbleColumnParticles`: splashes and bubbles at random spots on the column's
/// top, drawn from the level's random.
fn send_bubble_column_particles(t: &mut Tick<'_, '_>, pos: BlockPos) {
    use crate::level::particles::simple;
    let (x, y, z) = (f64::from(pos.x), f64::from(pos.y + 1), f64::from(pos.z));
    for _ in 0..2 {
        let at = Vec3::new(
            x + t.env.random.next_double(),
            y,
            z + t.env.random.next_double(),
        );
        t.cx.send_particles(simple(names::particle_type::SPLASH), at, 1, Vec3::ZERO, 1.0);
        let at = Vec3::new(
            x + t.env.random.next_double(),
            y,
            z + t.env.random.next_double(),
        );
        t.cx.send_particles(
            simple(names::particle_type::BUBBLE),
            at,
            1,
            Vec3::new(0.0, 0.01, 0.0),
            0.2,
        );
    }
}

/// Paper's `freezeLocked`: a plugin keeps the game from changing the ticks the mob froze.
fn freeze_locked(t: &Tick<'_, '_>) -> bool {
    t.core()
        .flags()
        .contains(hybrid_world::entity::EntityFlags::FREEZE_LOCKED)
}
