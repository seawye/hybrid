//! Travel and collision movement of living mobs.

use crate::actions::{Game, MinecartActions, VehicleActions};
use hybrid_data::names;

use super::super::physics;
use super::super::{Tick, WorldAction};
use super::{
    block_speed_factor, check_supporting_block, fluid_jump_threshold, java_equal, move_self,
    movement_emission, on_pos, pos_below_affecting_movement, post_game_event,
};
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_data::block::property::{FACING, OPEN};
use hybrid_world::entity::EntityFlags;

/// `computeModifiedFriction`.
pub fn modified_friction(friction: f32, modifier: f32) -> f32 {
    (1.0 - (1.0 - friction) * modifier).clamp(0.0, 1.0)
}

/// `moveRelative(speed, input)`.
pub fn move_relative(t: &mut Tick<'_, '_>, speed: f32, input: Vec3) {
    let length = input.length_sqr();
    if length < 1.0e-7 {
        // `addDeltaMovement(Vec3.ZERO)`: adding +0.0 turns a -0.0 component into +0.0.
        let v = t.velocity();
        t.set_velocity(v + Vec3::ZERO);
        return;
    }
    let movement = if length > 1.0 {
        input.normalize()
    } else {
        input
    } * f64::from(speed);
    let rad = f64::from(t.core().rot().y_rot * super::super::DEG_TO_RAD);
    let sin = f64::from(hybrid_base::math::sin(rad));
    let cos = f64::from(hybrid_base::math::cos(rad));
    let delta = Vec3::new(
        movement.x * cos - movement.z * sin,
        movement.y,
        movement.z * cos + movement.x * sin,
    );
    let v = t.velocity();
    t.set_velocity(v + delta);
}

/// `onClimbable`: spiders climbing walls; never the horses, camels, llamas, ghasts and
/// phantoms; else a `#climbable` block at the feet or an open trapdoor above a ladder facing
/// the same way (`trapdoorUsableAsLadder`).
pub fn on_climbable(t: &Tick<'_, '_>) -> bool {
    use super::super::Kind;
    match t.mob_ref().kind {
        Kind::Spider | Kind::CaveSpider => return t.mob_ref().climbing,
        k if k.is_abstract_horse() => return false,
        Kind::Phantom | Kind::HappyGhast | Kind::Ghast => return false,
        _ => {}
    }
    climbable_at(t.level, t.env.facts, t.block_pos())
}

pub(super) fn climbable_at(
    level: &crate::state::Level,
    facts: &crate::survival::blocks::BlockFacts,
    pos: BlockPos,
) -> bool {
    let state = level.block(pos);
    if facts.is_climbable(state.block()) {
        return true;
    }
    if state.block().info().kind != hybrid_data::block::BlockKind::TrapDoorBlock
        || !state.flag(OPEN)
    {
        return false;
    }
    let below = level.block(BlockPos::new(pos.x, pos.y - 1, pos.z));
    below.block() == hybrid_data::block::ids::LADDER && below.get(FACING) == state.get(FACING)
}

/// `LivingEntity.travel`.
pub(super) fn travel(t: &mut Tick<'_, '_>, input: Vec3) {
    if t.mob_ref().kind.family() != super::super::Family::Classic
        && super::super::fam::travel(t, input)
    {
        return;
    }
    base_travel(t, input);
}

/// `LivingEntity.travel` without the kind's override (`super.travel(input)`).
pub fn base_travel(t: &mut Tick<'_, '_>, input: Vec3) {
    let fluids = t.mob_ref().fluids;
    // `shouldTravelInFluid`: in a liquid it cannot stand on (striders walk on lava).
    let stands = t.mob_ref().nav.stands_on_lava && {
        let p = t.pos();
        super::super::is_lava(t.level.block(BlockPos::containing(p.x, p.y, p.z)))
    };
    if (fluids.in_water() || fluids.in_lava()) && !stands {
        travel_in_fluid(t, input);
        if !t.exists() {
            return;
        }
        super::super::fam::undead::cubes::buoyancy(t);
        float_in_liquid_while_ridden(t);
    } else {
        travel_in_air(t, input);
    }
}

/// `floatInLiquidWhileRidden`: ridden horses and camels (`#can_float_while_ridden`) rise.
fn float_in_liquid_while_ridden(t: &mut Tick<'_, '_>) {
    use super::super::Kind;
    let kind = t.mob_ref().kind;
    let floats = crate::tags::entity_known(
        t.level.game_data(),
        kind.type_id(),
        hybrid_data::tags::entity_type::CAN_FLOAT_WHILE_RIDDEN,
    )
    .unwrap_or(matches!(
        kind,
        Kind::Horse | Kind::ZombieHorse | Kind::Mule | Kind::Donkey | Kind::Camel | Kind::CamelHusk
    ));
    if !floats || t.ents.passengers_of(t.id).is_empty() {
        return;
    }
    if t.mob_ref().fluids.water_height > fluid_jump_threshold(t) {
        let v = t.velocity();
        t.set_velocity(Vec3::new(v.x, v.y + f64::from(0.04_f32), v.z));
    }
}

/// `getEffectiveGravity`: Slow Falling caps it while falling.
pub fn gravity(t: &Tick<'_, '_>) -> f64 {
    let gravity = if t.core().flags().contains(EntityFlags::NO_GRAVITY) {
        0.0
    } else {
        t.mob_ref().attrs.gravity
    };
    let falling = t.velocity().y <= 0.0;
    t.mob_ref().effects.effective_gravity(gravity, falling)
}

fn travel_in_air(t: &mut Tick<'_, '_>, input: Vec3) {
    let below = pos_below_affecting_movement(t);
    let friction_modifier = t.mob_ref().attrs.friction_modifier as f32;
    // Paper's `frictionState`: true takes the ground's friction also in the air, false none.
    let paper_friction = t.ents.friction(t.id);
    let block_friction = if t.on_ground() || paper_friction == Some(true) {
        modified_friction(
            t.level.block(below).block().info().friction,
            friction_modifier,
        )
    } else {
        1.0
    };
    // `handleRelativeFrictionAndCalculateMovement`.
    let speed = if t.on_ground() {
        let s = t.mob_ref().speed;
        if block_friction > 0.6 {
            s * (0.216_000_02 / (block_friction * block_friction * block_friction))
        } else {
            s
        }
    } else {
        0.02
    };
    move_relative(t, speed, input);
    let climbable = on_climbable(t);
    if climbable {
        t.mob().fall_distance = 0.0;
        let v = t.velocity();
        let max = f64::from(0.15_f32);
        t.set_velocity(Vec3::new(
            v.x.clamp(-max, max),
            v.y.max(-max),
            v.z.clamp(-max, max),
        ));
    }
    let v = t.velocity();
    let before = t.block_pos();
    move_self(t, v);
    if !t.exists() {
        return;
    }
    // `onClimbable()` after the move: the in-block state is cached until the block position
    // changes (`setPosRaw` clears `inBlockState`, #398).
    let climbable = if t.block_pos() == before {
        climbable
    } else {
        on_climbable(t)
    };
    let mut movement = t.velocity();
    // `onClimbable() || wasInPowderSnow && PowderSnowBlock.canEntityWalkOnPowderSnow(this)`.
    let snow_climb = t.mob_ref().was_in_powder_snow && {
        let m = t.mob_ref();
        crate::status::entity_in_tag(
            t.level.game_data(),
            m.kind.type_id(),
            hybrid_data::tags::entity_type::POWDER_SNOW_WALKABLE_MOBS,
        ) || m.equipment.get(crate::item::EquipmentSlot::Feet).item
            == hybrid_data::item::ids::LEATHER_BOOTS.0
    };
    if (t.mob_ref().horizontal_collision || t.mob_ref().jumping) && (climbable || snow_climb) {
        movement.y = 0.2;
    }
    let mut y = movement.y;
    if let Some(a) = t
        .mob_ref()
        .effects
        .amplifier(hybrid_item::effect::MobEffect::LEVITATION)
    {
        y += (0.05 * f64::from(a + 1) - movement.y) * 0.2;
    } else if t.level.is_loaded(below) {
        y -= gravity(t);
    } else if t.pos().y > f64::from(t.level.min_y()) {
        y = -0.1;
    } else {
        y = 0.0;
    }
    let drag_modifier = t.mob_ref().attrs.air_drag_modifier as f32;
    let air_drag = modified_friction(0.91, drag_modifier);
    let friction = if paper_friction == Some(false) {
        1.0
    } else {
        block_friction * air_drag
    };
    let vertical = if omnidirectional_air_mover(t.mob_ref()) {
        air_drag
    } else {
        modified_friction(0.98, drag_modifier)
    };
    if t.mob_ref().discard_friction {
        // `shouldDiscardFriction` (long jumps).
        t.set_velocity(Vec3::new(movement.x, y, movement.z));
        return;
    }
    t.set_velocity(Vec3::new(
        movement.x * f64::from(friction),
        y * f64::from(vertical),
        movement.z * f64::from(friction),
    ));
}

/// `omnidirectionalAirMover`: parrots, bees and sulfur cubes holding a block slow down
/// vertically like horizontally in the air.
pub(crate) fn omnidirectional_air_mover(m: &super::super::MobData) -> bool {
    match m.kind {
        super::super::Kind::Parrot | super::super::Kind::Bee => true,
        super::super::Kind::SulfurCube => {
            !m.equipment.get(crate::item::EquipmentSlot::Body).is_empty()
        }
        _ => false,
    }
}

fn travel_in_fluid(t: &mut Tick<'_, '_>, input: Vec3) {
    let falling = t.velocity().y <= 0.0;
    let old_y = t.pos().y;
    let base_gravity = gravity(t);
    if t.mob_ref().fluids.in_water() {
        let mut slow_down = super::super::fam::water_slow_down(t.mob_ref().kind);
        let mut speed = 0.02_f32;
        // Depth Strider on the boots (`getAttributeValue(WATER_MOVEMENT_EFFICIENCY)`).
        let m = t.mob_ref();
        let mut walker = super::super::equipment::attribute(
            t.level.game_data(),
            m,
            names::attribute::WATER_MOVEMENT_EFFICIENCY,
            m.attrs.water_movement_efficiency,
            0.0,
            1.0,
        ) as f32;
        if !t.on_ground() {
            walker *= 0.5;
        }
        if walker > 0.0 {
            slow_down += (0.546_000_06 - slow_down) * walker;
            speed += (t.mob_ref().speed - speed) * walker;
        }
        if t.mob_ref()
            .effects
            .has(hybrid_item::effect::MobEffect::DOLPHINS_GRACE)
        {
            slow_down = 0.96;
        }
        move_relative(t, speed, input);
        let v = t.velocity();
        move_self(t, v);
        if !t.exists() {
            return;
        }
        let mut movement = t.velocity();
        if t.mob_ref().horizontal_collision && on_climbable(t) {
            movement.y = 0.2;
        }
        movement = movement.multiply(
            f64::from(slow_down),
            f64::from(0.8_f32),
            f64::from(slow_down),
        );
        t.set_velocity(fluid_falling_adjusted(base_gravity, falling, movement));
    } else {
        move_relative(t, 0.02, input);
        let v = t.velocity();
        move_self(t, v);
        if !t.exists() {
            return;
        }
        let shallow = t.mob_ref().fluids.lava_height <= fluid_jump_threshold(t);
        let sprinting = t.core().flags().contains(EntityFlags::SPRINTING);
        t.set_velocity(lava_motion(
            t.velocity(),
            base_gravity,
            falling,
            shallow,
            sprinting,
        ));
    }
    // `jumpOutOfFluid`: 26.4 only while jumping, swimming or steered.
    let v = t.velocity();
    let trying = t.mob_ref().jumping
        || t.core()
            .flags()
            .contains(hybrid_world::entity::EntityFlags::SWIMMING)
        || crate::mob::has_controlling_passenger(t.level.game_data(), t.ents, t.id);
    if trying && t.mob_ref().horizontal_collision {
        let probe = t
            .aabb()
            .offset(v.x, v.y + f64::from(0.6_f32) - t.pos().y + old_y, v.z);
        let snow = snow_collision(t.level.game_data(), t.mob_ref(), t.aabb());
        let view = t.level.view();
        if physics::no_collision_in_context(&view, &probe, t.pos().y, snow, &mut t.cx.boxes)
            && !physics::contains_any_liquid(t.level, &probe)
        {
            t.set_velocity(Vec3::new(v.x, f64::from(0.3_f32), v.z));
        }
    }
}

/// `travelInLava` after the move. Adding gravity also adds positive zero to both
/// horizontal components, including a negative zero left by a collision.
pub(crate) fn lava_motion(
    v: Vec3,
    gravity: f64,
    falling: bool,
    shallow: bool,
    sprinting: bool,
) -> Vec3 {
    let m = if shallow {
        let slowed = v.multiply(0.5, f64::from(0.8_f32), 0.5);
        if sprinting {
            slowed
        } else {
            fluid_falling_adjusted(gravity, falling, slowed)
        }
    } else {
        v.multiply(0.5, 0.5, 0.5)
    };
    if gravity == 0.0 {
        m
    } else {
        Vec3::new(m.x + 0.0, m.y - gravity / 4.0, m.z + 0.0)
    }
}

/// `getFluidFallingAdjustedMovement`.
fn fluid_falling_adjusted(gravity: f64, falling: bool, movement: Vec3) -> Vec3 {
    if gravity == 0.0 {
        return movement;
    }
    let y = if falling
        && (movement.y - 0.005).abs() >= 0.003
        && (movement.y - gravity / 16.0).abs() < 0.003
    {
        -0.003
    } else {
        movement.y - gravity / 16.0
    };
    Vec3::new(movement.x, y, movement.z)
}

/// Bukkit's `VehicleBlockCollisionEvent` (fired in `Entity.move`) of the mobs Bukkit counts as
/// vehicles (pigs, striders, horses and their kin, camels, happy ghasts, nautiluses) that ran
/// into a block sideways.
fn vehicle_block_collision(t: &mut Tick<'_, '_>, delta: Vec3, movement: Vec3) {
    use crate::mob::Kind;
    let kind = t.mob_ref().kind;
    if !(kind.is_abstract_horse()
        || matches!(
            kind,
            Kind::Pig | Kind::Strider | Kind::HappyGhast | Kind::Nautilus | Kind::ZombieNautilus
        ))
    {
        return;
    }
    let Some(hooks) = t
        .ents
        .hooks_for(crate::hooks::EventKind::VehicleBlockCollision)
    else {
        return;
    };
    let pos = t.pos();
    Game::block_collision(&*hooks, t.level, t.ents, t.id, pos, delta, movement);
}

/// A mob opens or closes doors before travelling. The level applies those actions
/// after the mob tick, but both halves already have their new shape for this move.
struct PendingDoors<'a> {
    blocks: &'a dyn physics::Blocks,
    actions: &'a [WorldAction],
}

impl physics::Blocks for PendingDoors<'_> {
    fn state(&self, pos: BlockPos) -> BlockState {
        use hybrid_block::PosExt;
        use hybrid_data::block::{BlockKind, property::DOUBLE_BLOCK_HALF, values::DoubleBlockHalf};

        let state = self.blocks.state(pos);
        if !matches!(
            state.block().info().kind,
            BlockKind::DoorBlock | BlockKind::WeatheringCopperDoorBlock
        ) {
            return state;
        }
        let other = if state.get(DOUBLE_BLOCK_HALF) == Some(DoubleBlockHalf::Lower) {
            pos.above()
        } else {
            pos.below()
        };
        for action in self.actions.iter().rev() {
            if let WorldAction::SetDoorOpen(at, open, _) = *action
                && (at == pos || (at == other && self.blocks.state(other).block() == state.block()))
            {
                return state.set(OPEN, open);
            }
        }
        state
    }

    fn border(&self) -> Option<&crate::state::level::border::WorldBorder> {
        self.blocks.border()
    }

    fn moving_piston_boxes(
        &self,
        pos: BlockPos,
        out: &mut Vec<[f64; 6]>,
    ) -> Option<&'static hybrid_data::block::CollisionGrid> {
        self.blocks.moving_piston_boxes(pos, out)
    }
}

/// The part of `Entity.move` after the mover's own adjustments: collide, move, the collision
/// flags, fall damage, restitution, step effects and the block speed factor.
pub(super) fn move_and_collide(t: &mut Tick<'_, '_>, delta: Vec3) {
    let step = if super::super::fam::undead::cubes::steps_up(t.mob_ref()) {
        t.mob_ref().attrs.step_height as f32
    } else {
        0.0
    };
    let on_ground = t.on_ground();
    let aabb = t.aabb();
    let on_lava = t.mob_ref().nav.stands_on_lava;
    let snow = snow_collision(t.level.game_data(), t.mob_ref(), aabb);
    // `getEntityCollisions(this, box.expandTowards(movement).expandTowards(0, maxUpStep, 0))`.
    let mut solid = Vec::new();
    crate::block::piston::solid_entity_boxes(
        t.ents,
        t.id,
        aabb.expand_towards(delta.x, delta.y, delta.z)
            .expand_towards(0.0, f64::from(step), 0.0),
        &mut solid,
    );
    let view = t.level.view();
    let doors = PendingDoors {
        blocks: &view,
        actions: &t.cx.actions,
    };
    let blocks: &dyn physics::Blocks = if doors
        .actions
        .iter()
        .any(|a| matches!(a, WorldAction::SetDoorOpen(..)))
    {
        &doors
    } else {
        &view
    };
    let movement = physics::collide_with_entities(
        blocks,
        aabb,
        delta,
        step,
        on_ground,
        &mut t.cx.colliders,
        on_lava,
        snow,
        true,
        &solid,
    );
    let length = movement.length_sqr();
    if length > 1.0e-7 || delta.length_sqr() - length < 1.0e-7 {
        let p = t.pos();
        crate::survival::inside::record(
            &mut t.cx.movements,
            crate::survival::inside::Movement {
                from: p,
                to: p + movement,
                original: Some(delta),
            },
        );
        t.core_mut().set_pos(p + movement);
    }
    let x_collision = !java_equal(delta.x, movement.x);
    let z_collision = !java_equal(delta.z, movement.z);
    let horizontal = x_collision || z_collision;
    t.mob().horizontal_collision = horizontal;
    if horizontal {
        vehicle_block_collision(t, delta, movement);
    }
    let moved_vertically = delta.y.abs() > 0.0;
    let mut vertical = t.mob_ref().vertical_collision;
    // `isLocalInstanceAuthoritative`: always, unless a player steers the mob.
    if moved_vertically || !Game::player_controlled(t.ents, t.id) {
        vertical = delta.y != movement.y;
        let below = vertical && delta.y < 0.0;
        t.mob().vertical_collision = vertical;
        t.core_mut().set_flags(EntityFlags::ON_GROUND, below);
        let lava_bottom = on_lava.then(|| t.aabb().min_y);
        let snow = match snow {
            physics::SnowCollision::Walker(_) => physics::SnowCollision::Walker(t.aabb().min_y),
            other => other,
        };
        check_supporting_block(t, below, Some(movement), lava_bottom, snow);
    }
    let effect_pos = on_pos(t, f64::from(0.2_f32));
    let effect_state = t.level.block(effect_pos);
    if moved_vertically && vertical || horizontal {
        restitute_after_collisions(
            t,
            effect_state,
            (
                x_collision,
                z_collision,
                vertical,
                vertical && delta.y < 0.0,
            ),
            movement,
        );
    }
    if t.mob_ref().kind != super::super::Kind::EnderDragon {
        movement_emission(t, movement, effect_pos, effect_state);
    }
    let factor = f64::from(block_speed_factor(t));
    let v = t.velocity();
    t.set_velocity(v.multiply(factor, 1.0, factor));
}

/// `Entity.restituteMovementAfterCollisions`: the colliding axes stop, or bounce back with the
/// mob's `bounciness` attribute; landing fast enough on a slime block, bed or shelf mushroom
/// bounces with the block's restitution. `collisions` is x, z, vertical, vertical below.
fn restitute_after_collisions(
    t: &mut Tick<'_, '_>,
    effect_state: BlockState,
    collisions: (bool, bool, bool, bool),
    movement: Vec3,
) {
    let (x_collision, z_collision, vertical, below) = collisions;
    // Mobs never suppress the bounce (`isShiftKeyDown`).
    let mut restitution = if t.mob_ref().kind == super::super::Kind::SulfurCube {
        super::super::fam::undead::cubes::bounciness(t.mob_ref())
    } else {
        entity_bounciness(t.mob_ref().kind)
    };
    let current = t.velocity();
    let mut after = current;
    if x_collision {
        after.x = -current.x * restitution;
    }
    if z_collision {
        after.z = -current.z * restitution;
    }
    let mut bounced = restitution > 0.0 && (x_collision || z_collision);
    if vertical {
        if below {
            restitution = if -current.y > gravity(t)
                && !crate::block::block_tags()
                    .suppresses_bounce
                    .contains(effect_state)
            {
                restitution.max(f64::from(crate::survival::blocks::bounce_restitution(
                    effect_state.block(),
                )))
            } else {
                0.0
            };
        }
        let (compensation, drag) = if restitution > 0.0 {
            let portion = movement.y / current.y;
            let drag_modifier = t.mob_ref().attrs.air_drag_modifier as f32;
            let air_drag = if omnidirectional_air_mover(t.mob_ref()) {
                modified_friction(0.91, drag_modifier)
            } else {
                modified_friction(0.98, drag_modifier)
            };
            bounced = true;
            (
                portion * gravity(t),
                1.0 + portion * (f64::from(air_drag) - 1.0),
            )
        } else {
            (0.0, 1.0)
        };
        after.y = (compensation - current.y) * drag * restitution;
    }
    if bounced {
        // `bounceOn` (the shelf mushroom's sound) and the `bounce` game event.
        if effect_state.block() == hybrid_data::block::ids::SHELF_MUSHROOM {
            let pos = pos_below_affecting_movement(t);
            crate::output::play_sound(
                t.env.out,
                None,
                Vec3::new(
                    f64::from(pos.x) + 0.5,
                    f64::from(pos.y) + 0.5,
                    f64::from(pos.z) + 0.5,
                ),
                names::sound_event::BLOCK_SHELF_MUSHROOM_BOUNCE,
                hybrid_protocol::packets::play::clientbound::SoundSource::Blocks,
                1.0,
                1.0,
                crate::output::sound_seed(&t.level.seeds),
            );
        }
        let pos = t.pos();
        post_game_event(t, crate::game_events::events().bounce, pos, None);
    }
    t.set_velocity(after);
}

/// The mob's powder snow collision: falling more than 2.5 blocks lands on it, powder snow
/// walkers (`#powder_snow_walkable_mobs`, leather boots) stand on it.
fn snow_collision(
    data: Option<&hybrid_gamedata::GameData>,
    m: &super::super::MobData,
    aabb: Aabb,
) -> physics::SnowCollision {
    use super::super::Kind;
    if m.fall_distance > 2.5 {
        physics::SnowCollision::Falling
    } else if crate::tags::entity_known(
        data,
        m.kind.type_id(),
        hybrid_data::tags::entity_type::POWDER_SNOW_WALKABLE_MOBS,
    )
    .unwrap_or(matches!(
        m.kind,
        Kind::Rabbit | Kind::Endermite | Kind::Silverfish | Kind::Fox
    )) || crate::item::item_id(m.equipment.get(crate::item::EquipmentSlot::Feet))
        == hybrid_data::item::ids::LEATHER_BOOTS
    {
        physics::SnowCollision::Walker(aabb.min_y)
    } else {
        physics::SnowCollision::None
    }
}

/// `LivingEntity.getEntityBounciness`: the kind's `bounciness` attribute.
pub(crate) fn entity_bounciness(kind: super::super::Kind) -> f64 {
    use hybrid_data::entity::ATTRIBUTES;
    let info = kind.type_id().info();
    let Some(id) = ATTRIBUTES
        .iter()
        .position(|a| a.name == names::attribute::BOUNCINESS)
    else {
        return 0.0;
    };
    info.attributes
        .iter()
        .find(|(a, _)| usize::from(*a) == id)
        .map_or(ATTRIBUTES[id].default, |&(_, v)| v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mob::brain::tests::{level_with, with_tick};

    #[test]
    fn no_input_still_adds_zero_like_add_delta_movement() {
        let (mut level, id) = level_with(crate::mob::Kind::Bee, 1);
        with_tick(&mut level, id, 0, |t| {
            t.set_velocity(Vec3::new(-0.0, -0.0, 0.1));
            move_relative(t, 0.1, Vec3::ZERO);
            let v = t.velocity();
            assert!(v.x.is_sign_positive() && v.y.is_sign_positive(), "{v:?}");
            assert_eq!(v.z, 0.1);
        });
    }
}
