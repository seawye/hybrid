//! The step and swim game events of moving boats and minecarts
//! (`Entity.applyMovementEmissionAndPlaySound` with `MovementEmission.EVENTS`).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::{Aabb, Vec3};
use hybrid_data::block::BlockState;
use hybrid_world::entity::EntityId;

use crate::level::game_event::GameEventContext;
use crate::mob::physics::SnowCollision;
use crate::mob::supporting::SupportingBlock;
use crate::output::Effect;
use crate::state::Level;
use crate::state::context::Env;
use crate::state::motion::StepDistance;

/// A vehicle after a move.
pub(crate) struct Moved {
    pub id: EntityId,
    pub pos: Vec3,
    pub aabb: Aabb,
    /// The way it went (after the collisions).
    pub movement: Vec3,
    pub on_ground: bool,
    pub on_rails: bool,
    pub in_water: bool,
}

/// Counts the way of a move and posts `STEP` (on the ground or on rails) or `SWIM` when the
/// next step is due. A resting vehicle and one between two steps look up no block.
pub(crate) fn movement_emission(
    level: &Level,
    env: &mut Env<'_>,
    steps: &mut StepDistance,
    m: &Moved,
) {
    let mv = m.movement;
    let scale = f64::from(0.6_f32);
    let horizontal = ((mv.x * mv.x + mv.z * mv.z).sqrt() * scale) as f32;
    if mv.y == 0.0 && steps.moved + horizontal <= steps.next {
        steps.moved += horizontal;
        return;
    }
    let view = level.view();
    let mut below = SupportingBlock::default();
    below.check(
        &view,
        m.on_ground,
        &m.aabb,
        m.pos,
        Some(mv),
        SnowCollision::None,
    );
    let supporting_pos = below.on_pos(&view, m.pos, 1.0e-5);
    let supporting = level.block(supporting_pos);
    steps.moved += if env.facts.step_climbable(supporting.block()) {
        (mv.length() * scale) as f32
    } else {
        horizontal
    };
    if steps.moved <= steps.next || supporting.is_air() {
        return;
    }
    let effect_pos = below.on_pos(&view, m.pos, 0.2);
    let effect = level.block(effect_pos);
    let rests = m.on_ground || m.on_rails;
    let steps_on =
        |state: BlockState| !state.is_air() && (rests || env.facts.step_climbable(state.block()));
    let on_supporting = steps_on(supporting);
    let stepped = on_supporting || effect_pos != supporting_pos && steps_on(effect);
    if !stepped && !m.in_water {
        return;
    }
    steps.next = (steps.moved as i32).saturating_add(1) as f32;
    let events = crate::game_events::events();
    let (event, context) = if on_supporting {
        let context = GameEventContext::with_state(Some(m.id), supporting);
        (events.step, context)
    } else if stepped {
        // Only the block of the step sound, which vehicles do not play.
        return;
    } else {
        (events.swim, GameEventContext::of(Some(m.id)))
    };
    env.out.push(Effect::GameEvent {
        event,
        pos: m.pos,
        context,
    });
}

/// The step and swim events of a boat's move (`moved`: where it is now, the way it went and
/// whether it is on the ground), not while it rides something.
pub(crate) fn boat_steps(
    level: &Level,
    ents: &mut crate::state::Entities,
    env: &mut Env<'_>,
    id: EntityId,
    moved: (Vec3, Vec3, bool),
) {
    let (pos, movement, on_ground) = moved;
    if ents.vehicle_of(id).is_some() {
        return;
    }
    let Some(at) = ents.store.get(id).map(|e| (e.pos(), e.aabb())) else {
        return;
    };
    let Some(b) = ents.boat_mut(id) else {
        return;
    };
    let by = pos - at.0;
    let moved = Moved {
        id,
        pos,
        aabb: at.1.offset(by.x, by.y, by.z),
        movement,
        on_ground,
        on_rails: false,
        in_water: b.in_water,
    };
    movement_emission(level, env, &mut b.steps, &moved);
}
