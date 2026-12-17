//! The shulker box lid (`ShulkerBoxBlockEntity.tick`): its progress, its shape while it opens
//! and the entities it pushes.

use crate::actions::{ArmorStand, DecorationActions, Game};

use hybrid_base::{Aabb, BlockPos, Direction, Vec3};
use hybrid_data::block::property::FACING;
use hybrid_data::block::{BlockKind, BlockState};

use super::{LidStatus, ShulkerLid};
use crate::state::level::Level;
use crate::state::level::block_entity::BlockEntity;

/// `ShulkerBoxBlockEntity.tick` → `updateAnimation`: the lid moves a tenth per tick; when it
/// starts and stops moving the box updates its neighbours (`doNeighborUpdates`), which is what
/// observers and other neighbours see of a box being opened or closed.
/// The lid is no slot: its ticks leave the box unchanged for hoppers.
pub(crate) fn shulker_tick(level: &mut Level, pos: BlockPos, state: BlockState) {
    let Some(BlockEntity::Container(c)) = level.block_entities.get_mut_unchanged(pos) else {
        return;
    };
    let Some(lid) = c.lid.as_mut() else {
        return;
    };
    lid.progress_old = lid.progress;
    let opening = lid.status == LidStatus::Opening;
    let mut updates = 0;
    match lid.status {
        LidStatus::Closed => lid.progress = 0.0,
        LidStatus::Opening => {
            lid.progress += 0.1;
            if lid.progress_old == 0.0 {
                updates += 1;
            }
            if lid.progress >= 1.0 {
                lid.status = LidStatus::Opened;
                lid.progress = 1.0;
                updates += 1;
            }
        }
        LidStatus::Opened => lid.progress = 1.0,
        LidStatus::Closing => {
            lid.progress -= 0.1;
            if lid.progress_old == 1.0 {
                updates += 1;
            }
            if lid.progress <= 0.0 {
                lid.status = LidStatus::Closed;
                lid.progress = 0.0;
                updates += 1;
            }
        }
    }
    let (old, now) = (lid.progress_old, lid.progress);
    if now != old {
        level.block_entities.lid_moved();
    }
    for _ in 0..updates {
        // `doNeighborUpdates`.
        level.update_neighbour_shapes(state, pos, crate::update::ALL, crate::update::UPDATE_LIMIT);
        level.update_neighbors_at(pos, state.block());
    }
    // `moveCollidedEntities` while opening (also on the tick the lid finishes opening).
    if opening && state.block().info().kind == BlockKind::ShulkerBoxBlock {
        move_collided_entities(level, pos, state, old, now);
    }
}

/// `Shulker.getProgressDeltaAabb(1, direction, from, to, at)`: the box the lid sweeps from
/// `from` to `to` (a unit box at the bottom centre `at`, grown by the larger and cut by one
/// plus the smaller progress along `direction`).
fn progress_delta_aabb(direction: Direction, from: f32, to: f32, at: Vec3) -> Aabb {
    let max = f64::from(from.max(to));
    let min = f64::from(from.min(to));
    let [sx, sy, sz] = direction.normal().map(f64::from);
    let mut b = Aabb::new(-0.5, 0.0, -0.5, 0.5, 1.0, 0.5);
    // `expandTowards(step * max)`.
    let grow = |lo: &mut f64, hi: &mut f64, d: f64| {
        if d < 0.0 {
            *lo += d;
        } else if d > 0.0 {
            *hi += d;
        }
    };
    grow(&mut b.min_x, &mut b.max_x, sx * max);
    grow(&mut b.min_y, &mut b.max_y, sy * max);
    grow(&mut b.min_z, &mut b.max_z, sz * max);
    // `contract(-step * (1 + min))`.
    let cut = |lo: &mut f64, hi: &mut f64, d: f64| {
        if d < 0.0 {
            *lo -= d;
        } else if d > 0.0 {
            *hi -= d;
        }
    };
    cut(&mut b.min_x, &mut b.max_x, -sx * (1.0 + min));
    cut(&mut b.min_y, &mut b.max_y, -sy * (1.0 + min));
    cut(&mut b.min_z, &mut b.max_z, -sz * (1.0 + min));
    Aabb::new(
        b.min_x + at.x,
        b.min_y + at.y,
        b.min_z + at.z,
        b.max_x + at.x,
        b.max_y + at.y,
        b.max_z + at.z,
    )
}

/// `ShulkerBoxBlock.getShape` from `ShulkerBoxBlockEntity.getBoundingBox(state)`: the block
/// box grown by half the lid's progress (`getProgress(1)`) towards its facing, relative to the
/// block.
pub fn shulker_box_shape(state: BlockState, lid: &ShulkerLid) -> [f64; 6] {
    let facing = state.get(FACING).unwrap_or(Direction::Up);
    // `Mth.lerp(1, progressOld, progress)` in float.
    let progress = lid.progress_old + 1.0 * (lid.progress - lid.progress_old);
    let b = progress_delta_aabb(facing, -1.0, 0.5 * progress, Vec3::new(0.5, 0.0, 0.5));
    [b.min_x, b.min_y, b.min_z, b.max_x, b.max_y, b.max_z]
}

/// `ShulkerBoxBlockEntity.moveCollidedEntities`: the entities in the box the lid swept this
/// tick (no spectators) move out of it along the facing (`MoverType.SHULKER_BOX`), except
/// those that ignore pushes (`PushReaction.IGNORE_ENTITY`). Players move themselves: their
/// client opens the lid too.
fn move_collided_entities(level: &mut Level, pos: BlockPos, state: BlockState, old: f32, now: f32) {
    use hybrid_data::entity::ids as entity_ids;
    let facing = state.get(FACING).unwrap_or(Direction::Up);
    let at = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y),
        f64::from(pos.z) + 0.5,
    );
    let area = progress_delta_aabb(facing, old, now, at);
    let mut ids = Vec::new();
    level
        .entities
        .store
        .for_each_in(&area, false, |id| ids.push(id));
    if ids.is_empty() {
        return;
    }
    let size = match facing.normal() {
        [x, 0, 0] if x != 0 => area.max_x - area.min_x,
        [0, y, 0] if y != 0 => area.max_y - area.min_y,
        _ => area.max_z - area.min_z,
    };
    for id in ids {
        let Some(kind) = level.entities.store.get(id).map(|e| e.kind()) else {
            continue;
        };
        let ignores = kind == entity_ids::PLAYER
            || kind == entity_ids::MARKER
            || kind == entity_ids::INTERACTION
            || kind == entity_ids::AREA_EFFECT_CLOUD
            || kind == entity_ids::OMINOUS_ITEM_SPAWNER
            || Game::is_display_kind(kind)
            || level.entities.mob(id).is_some_and(Game::is_marker);
        if !ignores {
            crate::block::piston::move_entity_by_shulker_box(level, id, size + 0.01, facing);
        }
    }
}
