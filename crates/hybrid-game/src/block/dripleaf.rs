//! The tilting leaf of big dripleaves (`BigDripleafBlock`): an entity standing on it tips it
//! over step by step until it lets the entity through; it rights itself later or when powered.

use hybrid_base::BlockPos;
use hybrid_base::random::RandomSource;
use hybrid_data::block::property::TILT;
use hybrid_data::block::values::Tilt;
use hybrid_data::block::{BlockId, BlockState, ids};
use hybrid_world::entity::EntityId;

use super::{BlockBehaviour, sound_id};
use crate::game_events::events;
use crate::output::SOUND_BLOCKS;
use crate::state::level::Level;
use crate::update;

pub(super) fn fill(block: BlockId, b: &mut BlockBehaviour) {
    if block == ids::BIG_DRIPLEAF {
        b.tick = Some(tick);
        b.neighbor_changed = Some(neighbor_changed);
        b.entity_inside = Some(entity_inside);
    }
}

/// `DELAY_UNTIL_NEXT_TILT_STATE`.
fn delay(tilt: Tilt) -> Option<i32> {
    match tilt {
        Tilt::Unstable | Tilt::Partial => Some(10),
        Tilt::Full => Some(100),
        Tilt::None => None,
    }
}

/// `BigDripleafBlock.entityInside`: an entity standing on the leaf (`canEntityTilt`) makes it
/// unstable.
fn entity_inside(level: &mut Level, state: BlockState, pos: BlockPos, entity: EntityId) {
    if state.get(TILT) != Some(Tilt::None) || level.has_neighbor_signal(pos) {
        return;
    }
    let Some(e) = level.entities.store.get(entity) else {
        return;
    };
    let on_ground = e
        .flags()
        .contains(hybrid_world::entity::EntityFlags::ON_GROUND);
    if on_ground
        && e.pos().y > f64::from(pos.y) + f64::from(0.6875_f32)
        && !super::contact::physical_cancelled(level, pos, entity)
        && may_tilt(level, state, pos, entity, Tilt::Unstable)
    {
        set_tilt_and_schedule(level, state, pos, Tilt::Unstable, None);
    }
}

/// Whether plugins let `entity` tilt the leaf.
fn may_tilt(level: &Level, state: BlockState, pos: BlockPos, entity: EntityId, tilt: Tilt) -> bool {
    crate::hook_events::change_block_in(level, entity, pos, state.set(TILT, tilt))
}

/// `BigDripleafBlock.tick`.
fn tick(level: &mut Level, state: BlockState, pos: BlockPos) {
    if level.has_neighbor_signal(pos) {
        reset_tilt(level, state, pos);
        return;
    }
    let down = sound_id("block.big_dripleaf.tilt_down");
    match state.get(TILT) {
        Some(Tilt::Unstable) => set_tilt_and_schedule(level, state, pos, Tilt::Partial, Some(down)),
        Some(Tilt::Partial) => set_tilt_and_schedule(level, state, pos, Tilt::Full, Some(down)),
        Some(Tilt::Full) => reset_tilt(level, state, pos),
        _ => {}
    }
}

/// `BigDripleafBlock.neighborChanged`: power rights the leaf.
fn neighbor_changed(level: &mut Level, state: BlockState, pos: BlockPos, _: BlockId, _: bool) {
    if level.has_neighbor_signal(pos) {
        reset_tilt(level, state, pos);
    }
}

/// `setTiltAndScheduleTick`.
fn set_tilt_and_schedule(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    tilt: Tilt,
    sound: Option<u16>,
) {
    set_tilt(level, state, pos, tilt);
    if let Some(sound) = sound {
        play_tilt_sound(level, pos, sound);
    }
    if let Some(d) = delay(tilt) {
        level.schedule_block_tick(pos, ids::BIG_DRIPLEAF, d);
    }
}

/// `BigDripleafBlock.onProjectileHit`: the leaf tips over at once.
pub(super) fn projectile_hit(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    hit: &super::projectile_hit::ProjectileHit,
) {
    if !may_tilt(level, state, pos, hit.projectile, Tilt::Full) {
        return;
    }
    set_tilt_and_schedule(
        level,
        state,
        pos,
        Tilt::Full,
        Some(sound_id("block.big_dripleaf.tilt_down")),
    );
}

/// `resetTilt`.
fn reset_tilt(level: &mut Level, state: BlockState, pos: BlockPos) {
    set_tilt(level, state, pos, Tilt::None);
    if state.get(TILT) != Some(Tilt::None) {
        play_tilt_sound(level, pos, sound_id("block.big_dripleaf.tilt_up"));
    }
}

/// `setTilt`: every tilt but `unstable` makes a vibration when it changes.
fn set_tilt(level: &mut Level, state: BlockState, pos: BlockPos, tilt: Tilt) {
    let previous = state.get(TILT);
    let new = state.set(TILT, tilt);
    level.set_block(pos, new, update::CLIENTS);
    if tilt != Tilt::Unstable && previous != Some(tilt) {
        level.game_event_at(None, events().block_change, pos);
    }
}

/// `playTiltSound`: `Mth.randomBetween(random, 0.8F, 1.2F)` pitch.
fn play_tilt_sound(level: &mut Level, pos: BlockPos, sound: u16) {
    let pitch = level.random().next_float() * (1.2_f32 - 0.8_f32) + 0.8;
    level.play_block_sound(None, pos, sound, SOUND_BLOCKS, 1.0, pitch);
}
