//! `PistonMovingBlockEntity`: a block on its way, its progress and how it lands, plus the
//! entities it pushes.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{
    ArmorStand, DecorationActions, Game, LevelActions, MobLiving, MobMount, PortalActions,
    VehicleActions,
};

use hybrid_base::{Aabb, BlockPos, Direction, Vec3};
use hybrid_block::{self as shared, StateExt};
use hybrid_data::block::property::{EXTENDED, FACING, PISTON_TYPE, SHORT, WATERLOGGED};
use hybrid_data::block::values::PistonType;
use hybrid_data::block::{BlockState, CollisionGrid, ids};
use hybrid_data::entity::ids as entity_ids;
use hybrid_world::entity::{EntityFlags, EntityId};

use super::{is_piston_base, resolver::axis};
use crate::state::level::Level;
use crate::state::level::block_entity::BlockEntity;
use crate::update;

pub use crate::state::block::piston::moving::MovingPiston;

impl MovingPiston {
    /// `MovingPistonBlock.newMovingBlockEntity(...)`.
    pub fn new(
        moved_state: BlockState,
        direction: Direction,
        extending: bool,
        source: bool,
    ) -> MovingPiston {
        MovingPiston {
            moved_state,
            direction,
            extending,
            source,
            progress: 0.0,
            progress_o: 0.0,
            last_ticked: 0,
        }
    }

    /// `getProgress(a)`.
    pub fn progress(&self, a: f32) -> f32 {
        let a = a.min(1.0);
        self.progress_o + a * (self.progress - self.progress_o)
    }

    /// `getExtendedProgress(progress)`.
    fn extended_progress(&self, progress: f32) -> f32 {
        if self.extending {
            progress - 1.0
        } else {
            1.0 - progress
        }
    }

    /// `getMovementDirection()` / `getPushDirection()`.
    pub fn movement_direction(&self) -> Direction {
        if self.extending {
            self.direction
        } else {
            self.direction.opposite()
        }
    }

    /// `getCollisionRelatedBlockState()`: a retracting piston base collides like its head.
    fn collision_related_state(&self) -> BlockState {
        if !self.extending && self.source && is_piston_base(self.moved_state) {
            let sticky = self.moved_state.is(ids::STICKY_PISTON);
            let facing = self.moved_state.get(FACING).unwrap_or(Direction::North);
            ids::PISTON_HEAD
                .default_state()
                .set(SHORT, self.progress > 0.25)
                .set(
                    PISTON_TYPE,
                    if sticky {
                        PistonType::Sticky
                    } else {
                        PistonType::Normal
                    },
                )
                .set(FACING, facing)
        } else {
            self.moved_state
        }
    }
}

thread_local! {
    /// `PistonMovingBlockEntity.NOCLIP`: while a piston moves an entity, moving blocks of that
    /// direction do not collide with it.
    static NOCLIP: std::cell::Cell<Option<Direction>> = const { std::cell::Cell::new(None) };
}

/// `PistonMovingBlockEntity.getCollisionShape(level, pos)`: the boxes of the moving block
/// relative to its position (the head of a moving source piston, else the moved block, at its
/// progress; a retracting source piston also its extended base).
pub fn collision_boxes(m: &MovingPiston, out: &mut Vec<[f64; 6]>) {
    let start = out.len();
    let base = !m.extending && m.source && is_piston_base(m.moved_state);
    if base {
        out.extend_from_slice(m.moved_state.set(EXTENDED, true).collision_shape());
    }
    if m.progress < 1.0 && NOCLIP.get() == Some(m.movement_direction()) {
        return;
    }
    let state = if m.source {
        ids::PISTON_HEAD
            .default_state()
            .set(FACING, m.direction)
            .set(SHORT, m.extending != (1.0 - m.progress < 0.25))
    } else {
        m.moved_state
    };
    let progress = f64::from(m.extended_progress(m.progress));
    let [sx, sy, sz] = m.direction.normal();
    let (xo, yo, zo) = (
        f64::from(sx) * progress,
        f64::from(sy) * progress,
        f64::from(sz) * progress,
    );
    for b in state.collision_shape() {
        out.push([
            b[0] + xo,
            b[1] + yo,
            b[2] + zo,
            b[3] + xo,
            b[4] + yo,
            b[5] + zo,
        ]);
    }
    // `Shapes.or(base, head).optimize()`: a union that fills the block is `Shapes.block()`,
    // whose only cell lines are the block's faces (entities inside it are not stopped
    // halfway).
    if base && fills_block(&out[start..]) {
        out.truncate(start);
        out.push([0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    }
}

/// Whether `boxes` lie in the unit cube and cover all of it.
fn fills_block(boxes: &[[f64; 6]]) -> bool {
    if boxes
        .iter()
        .any(|b| (0..3).any(|a| b[a] < -1.0e-7 || b[a + 3] > 1.0 + 1.0e-7))
    {
        return false;
    }
    let lines = |a: usize| {
        let mut v: Vec<f64> = boxes.iter().flat_map(|b| [b[a], b[a + 3]]).collect();
        v.extend([0.0, 1.0]);
        v.sort_by(f64::total_cmp);
        v.dedup_by(|x, y| (*x - *y).abs() < 1.0e-7);
        v
    };
    let (xs, ys, zs) = (lines(0), lines(1), lines(2));
    let mids = |v: &[f64]| -> Vec<f64> { v.windows(2).map(|w| (w[0] + w[1]) / 2.0).collect() };
    let (mx, my, mz) = (mids(&xs), mids(&ys), mids(&zs));
    mx.iter().all(|&x| {
        my.iter().all(|&y| {
            mz.iter().all(|&z| {
                boxes
                    .iter()
                    .any(|b| b[0] < x && x < b[3] && b[1] < y && y < b[4] && b[2] < z && z < b[5])
            })
        })
    })
}

/// The cell grid of [`collision_boxes`] as Vanilla's `VoxelShape` has it (the extended base
/// alone, else `Shapes.or(base, moved)` optimized); `None` = its boxes alone collide alike.
pub fn collision_grid(m: &MovingPiston) -> Option<&'static CollisionGrid> {
    let base = (!m.extending && m.source && is_piston_base(m.moved_state))
        .then(|| m.moved_state.set(EXTENDED, true));
    if m.progress < 1.0 && NOCLIP.get() == Some(m.movement_direction()) {
        return base.and_then(BlockState::collision_grid);
    }
    let moved = if m.source {
        ids::PISTON_HEAD
            .default_state()
            .set(FACING, m.direction)
            .set(SHORT, m.extending != (1.0 - m.progress < 0.25))
    } else {
        m.moved_state
    };
    let progress = f64::from(m.extended_progress(m.progress));
    let offset = m
        .direction
        .normal()
        .map(|s| (f64::from(s) * progress).to_bits());
    super::shape::joined(super::shape::Key {
        base,
        moved,
        offset,
    })
}

/// The collision boxes of the moving block at `pos`, if the block entity is there, and the
/// cell grid they collide with ([`collision_grid`]).
pub fn collision_boxes_at(
    block_entities: &crate::state::level::block_entity::BlockEntities,
    pos: BlockPos,
    state: impl FnOnce() -> BlockState,
    out: &mut Vec<[f64; 6]>,
) -> Option<&'static CollisionGrid> {
    match block_entities.get(pos) {
        Some(BlockEntity::MovingPiston(m)) => {
            collision_boxes(m, out);
            collision_grid(m)
        }
        Some(BlockEntity::Container(c)) => {
            if let Some(lid) = &c.lid {
                out.push(crate::block::container::shulker_box_shape(state(), lid));
            }
            None
        }
        _ => None,
    }
}

fn moving_mut(level: &mut Level, pos: BlockPos) -> Option<&mut MovingPiston> {
    match level.block_entity_mut(pos) {
        Some(BlockEntity::MovingPiston(m)) => Some(m),
        _ => None,
    }
}

/// `PistonMovingBlockEntity.tick(level, pos, state, entity)`.
pub fn moving_piston_tick(level: &mut Level, pos: BlockPos, _state: BlockState) {
    let game_time = level.game_time();
    let Some(entity) = moving_mut(level, pos) else {
        return;
    };
    entity.last_ticked = game_time;
    entity.progress_o = entity.progress;
    if entity.progress_o >= 1.0 {
        let moved = entity.moved_state;
        level.remove_block_entity(pos);
        if level.block(pos).is(ids::MOVING_PISTON) {
            let new = shared::update_from_neighbour_shapes(level, moved, pos);
            if new.is_air() {
                level.set_block(
                    pos,
                    moved,
                    update::NONE | update::MOVE_BY_PISTON | update::SKIP_BLOCK_ENTITY_SIDEEFFECTS,
                );
                level.update_or_destroy(moved, new, pos, update::ALL, crate::update::UPDATE_LIMIT);
            } else {
                let new = if new.waterlogged() {
                    new.set(WATERLOGGED, false)
                } else {
                    new
                };
                level.set_block(pos, new, update::ALL | update::MOVE_BY_PISTON);
                level.neighbor_changed(pos, new.block());
            }
        }
    } else {
        let new_progress = entity.progress + 0.5;
        let snapshot = entity.clone();
        move_collided_entities(level, pos, new_progress, &snapshot);
        move_stuck_entities(level, pos, new_progress, &snapshot);
        if let Some(entity) = moving_mut(level, pos) {
            entity.progress = new_progress.min(1.0);
        }
    }
}

/// `PistonMovingBlockEntity.finalTick()`: the block lands at once.
pub fn final_tick(level: &mut Level, pos: BlockPos) {
    let Some(entity) = moving_mut(level, pos) else {
        return;
    };
    if entity.progress_o >= 1.0 {
        return;
    }
    entity.progress = 1.0;
    entity.progress_o = 1.0;
    let (moved, source) = (entity.moved_state, entity.source);
    level.remove_block_entity(pos);
    if level.block(pos).is(ids::MOVING_PISTON) {
        let new = if source {
            BlockState::AIR
        } else {
            shared::update_from_neighbour_shapes(level, moved, pos)
        };
        level.pistons.in_final_tick += 1;
        level.set_block_and_update(pos, new);
        level.pistons.in_final_tick -= 1;
        level.neighbor_changed(pos, new.block());
    }
}

/// The block shape boxes of `state` moved to `pos` and the entity's progress
/// (`moveByPositionAndProgress`).
fn moved_box(pos: BlockPos, b: &[f64; 6], entity: &MovingPiston) -> Aabb {
    let current = f64::from(entity.extended_progress(entity.progress));
    let [sx, sy, sz] = entity.direction.normal();
    let (dx, dy, dz) = (
        f64::from(pos.x) + current * f64::from(sx),
        f64::from(pos.y) + current * f64::from(sy),
        f64::from(pos.z) + current * f64::from(sz),
    );
    Aabb::new(
        b[0] + dx,
        b[1] + dy,
        b[2] + dz,
        b[3] + dx,
        b[4] + dy,
        b[5] + dz,
    )
}

/// `PistonMath.getMovementArea(aabb, direction, amount)`.
fn movement_area(aabb: Aabb, direction: Direction, amount: f64) -> Aabb {
    let step = match direction {
        Direction::Down | Direction::North | Direction::West => -1.0,
        _ => 1.0,
    };
    let delta = amount * step;
    let (min, max) = (delta.min(0.0), delta.max(0.0));
    let a = aabb;
    match direction {
        Direction::West => Aabb::new(
            a.min_x + min,
            a.min_y,
            a.min_z,
            a.min_x + max,
            a.max_y,
            a.max_z,
        ),
        Direction::East => Aabb::new(
            a.max_x + min,
            a.min_y,
            a.min_z,
            a.max_x + max,
            a.max_y,
            a.max_z,
        ),
        Direction::Down => Aabb::new(
            a.min_x,
            a.min_y + min,
            a.min_z,
            a.max_x,
            a.min_y + max,
            a.max_z,
        ),
        Direction::Up => Aabb::new(
            a.min_x,
            a.max_y + min,
            a.min_z,
            a.max_x,
            a.max_y + max,
            a.max_z,
        ),
        Direction::North => Aabb::new(
            a.min_x,
            a.min_y,
            a.min_z + min,
            a.max_x,
            a.max_y,
            a.min_z + max,
        ),
        Direction::South => Aabb::new(
            a.min_x,
            a.min_y,
            a.max_z + min,
            a.max_x,
            a.max_y,
            a.max_z + max,
        ),
    }
}

/// `AABB.minmax(other)`.
fn minmax(a: Aabb, b: Aabb) -> Aabb {
    Aabb::new(
        a.min_x.min(b.min_x),
        a.min_y.min(b.min_y),
        a.min_z.min(b.min_z),
        a.max_x.max(b.max_x),
        a.max_y.max(b.max_y),
        a.max_z.max(b.max_z),
    )
}

/// `getMovement(aabbToBeOutsideOf, movement, aabb)`.
fn movement(outside: &Aabb, direction: Direction, aabb: &Aabb) -> f64 {
    match direction {
        Direction::East => outside.max_x - aabb.min_x,
        Direction::West => aabb.max_x - outside.min_x,
        Direction::Up => outside.max_y - aabb.min_y,
        Direction::Down => aabb.max_y - outside.min_y,
        Direction::South => outside.max_z - aabb.min_z,
        Direction::North => aabb.max_z - outside.min_z,
    }
}

/// Whether the server moves `id` when a piston pushes it. Players move themselves: their client
/// simulates pistons and the server accepts the resulting movement. Entities that ignore
/// pistons (`PushReaction.IGNORE`: markers, area effect clouds, hanging entities) stay.
fn pushed_by_server(level: &Level, id: EntityId) -> bool {
    let Some(entity) = level.entities.store.get(id) else {
        return false;
    };
    let kind = entity.kind();
    // `PushReaction.IGNORE_ENTITY`: markers, displays, interactions, marker armor stands.
    let ignores = kind == entity_ids::MARKER
        || kind == entity_ids::INTERACTION
        || Game::is_display_kind(kind)
        || level.entities.mob(id).is_some_and(Game::is_marker);
    kind != entity_ids::PLAYER
        && !ignores
        && kind != entity_ids::AREA_EFFECT_CLOUD
        && kind != entity_ids::LEASH_KNOT
}

/// `moveEntityByPiston`: `entity.move(MoverType.PISTON, delta)` (at most 0.51 per axis and
/// game tick over all moving blocks, then the block collisions; on the ground only after
/// a collision below), then `applyEffectsFromBlocks` along the way. The entity moves along
/// `direction`; blocks moving along `piston` do not collide (`NOCLIP`), also when
/// `fixEntityWithinPistonBase` moves the entity the opposite way.
fn move_entity(
    level: &mut Level,
    id: EntityId,
    delta: f64,
    piston: Direction,
    direction: Direction,
) {
    move_entity_by(level, id, delta, Some(piston), direction);
}

/// `entity.move(MoverType.SHULKER_BOX, delta)` along `direction` (`ShulkerBoxBlockEntity.
/// moveCollidedEntities`): like a piston move without its 0.51 limit, the moving blocks
/// collide and mobs keep their stuck speed rule (`MoverType.SELF` handling).
pub fn move_entity_by_shulker_box(
    level: &mut Level,
    id: EntityId,
    delta: f64,
    direction: Direction,
) {
    move_entity_by(level, id, delta, None, direction);
}

/// [`move_entity`] by a piston moving along `piston`, or by a shulker box lid (`None`).
fn move_entity_by(
    level: &mut Level,
    id: EntityId,
    delta: f64,
    piston: Option<Direction>,
    direction: Direction,
) {
    // `BlockAttachedEntity.move`: item frames, paintings and cushions break.
    if Game::decoration_ticks(
        level
            .entities
            .store
            .get(id)
            .map_or(entity_ids::PLAYER, |e| e.kind()),
    ) {
        if delta != 0.0 {
            Game::break_in_level(level, id);
        }
        return;
    }
    let [sx, sy, sz] = direction.normal();
    let wanted = Vec3::new(
        delta * f64::from(sx),
        delta * f64::from(sy),
        delta * f64::from(sz),
    );
    if level.entities.item(id).is_some_and(|d| d.no_physics) {
        // `Entity.move` with `noPhysics` (an item inside a block): no piston limit, no
        // collisions, then `applyEffectsFromBlocks` along the way.
        let Some((pos, dims)) = level.entities.store.get(id).map(|e| (e.pos(), e.dims())) else {
            return;
        };
        let to = pos + wanted;
        if let Some(mut entity) = level.entities.store.get_mut(id) {
            entity.set_pos(to);
        }
        if piston.is_some() {
            effects_along(level, id, dims, pos, to);
        }
        return;
    }
    let wanted = match piston {
        Some(_) => match limit_piston_movement(level, id, wanted) {
            Some(wanted) => wanted,
            None => return,
        },
        None => wanted,
    };
    if level.entities.mob(id).is_some() {
        // A mob moves like in its own tick (`LivingEntity` collision, steps, restitution).
        Game::with_mob_env(level, |level, ents, env, cx| {
            let mut t = crate::state::callback::Tick {
                level,
                ents,
                env,
                cx,
                id,
            };
            if piston.is_some() {
                NOCLIP.set(piston);
                Game::move_by_piston(&mut t, wanted);
                NOCLIP.set(None);
            } else {
                Game::move_self(&mut t, wanted);
            }
        });
        return;
    }
    let mut boxes = std::mem::take(&mut level.pistons.boxes);
    let mut ents = std::mem::take(&mut level.entities);
    let moved = move_other(level, &mut ents, &mut boxes, id, wanted, piston);
    level.entities = ents;
    level.pistons.boxes = boxes;
    if piston.is_some()
        && let Some((pos, to, dims)) = moved
    {
        effects_along(level, id, dims, pos, to);
    }
}

/// `entity.move(type, wanted)` of an entity that is no mob, no decoration and no item without
/// physics (the entities out of `level` in `ents`, `boxes` scratch space), moved by a piston
/// along `piston` or else by a shulker box lid or a shulker: the block and entity collisions,
/// the ground flag and the stopped motion. Returns where it was and is, with its size.
pub fn move_other(
    level: &Level,
    ents: &mut crate::state::Entities,
    boxes: &mut Vec<crate::physics::Collider>,
    id: EntityId,
    wanted: Vec3,
    piston: Option<Direction>,
) -> Option<(Vec3, Vec3, hybrid_world::entity::Dimensions)> {
    let (pos, aabb, dims, on_ground) = ents.store.get(id).map(|e| {
        (
            e.pos(),
            e.aabb(),
            e.dims(),
            e.flags().contains(EntityFlags::ON_GROUND),
        )
    })?;
    let step = ents.mob(id).map_or(0.0, |m| m.attrs.step_height as f32);
    // `Entity.move`: a stuck entity makes the slowed move (a piston's in full) and stands
    // still.
    let mut wanted = wanted;
    if let Some(stuck) = take_stuck(ents, id) {
        if piston.is_none() {
            wanted = wanted.multiply(stuck.x, stuck.y, stuck.z);
        }
        if let Some(mut entity) = ents.store.get_mut(id) {
            entity.set_velocity(Vec3::ZERO);
        }
    }
    let solid = entity_collisions(level, ents, id, aabb, wanted);
    NOCLIP.set(piston);
    let moved = if solid.is_empty() {
        crate::physics::collide_in_context(
            &level.view(),
            aabb,
            wanted,
            step,
            on_ground,
            boxes,
            false,
            crate::physics::SnowCollision::None,
            true,
        )
    } else {
        collide_with_entities(level, aabb, wanted, &solid, boxes)
    };
    NOCLIP.set(None);
    let length = moved.length_sqr();
    let to = pos + moved;
    if (length > 1.0e-7 || wanted.length_sqr() - length < 1.0e-7)
        && let Some(mut entity) = ents.store.get_mut(id)
    {
        entity.set_pos(to);
    }
    // `setOnGroundWithMovement(verticalCollision && delta.y < 0.0, ...)`, then
    // `restituteMovementAfterCollisions` without bounciness (`-x * 0.0` and `(0.0 - y) * 0.0`
    // keep Java's signed zeros).
    let vertical = wanted.y != moved.y;
    let below = vertical && wanted.y < 0.0;
    let x_collision = !java_equal(wanted.x, moved.x);
    let z_collision = !java_equal(wanted.z, moved.z);
    // `movedVertically || isLocalInstanceAuthoritative()`: the server sets the ground state
    // (and `verticalCollisionBelow`, which the movement packets of a player read) of a player
    // only on a move with a vertical part.
    let player = ents.player(id).is_some();
    let sets_ground = !player || wanted.y.abs() > 0.0;
    if player
        && sets_ground
        && let Some(p) = ents.player_mut(id)
    {
        p.connection.movement.floating.player_below = below;
    }
    if let Some(mut entity) = ents.store.get_mut(id) {
        if sets_ground {
            entity.set_flags(EntityFlags::ON_GROUND, below);
        }
        if vertical && wanted.y != 0.0 || x_collision || z_collision {
            let mut v = entity.as_ref().velocity();
            if x_collision {
                v.x = -v.x * 0.0;
            }
            if z_collision {
                v.z = -v.z * 0.0;
            }
            if vertical {
                v.y = (0.0 - v.y) * 0.0;
            }
            entity.set_velocity(v);
        }
    }
    Some((pos, to, dims))
}

/// `applyEffectsFromBlocks(previousPos, position())`.
fn effects_along(
    level: &mut Level,
    id: EntityId,
    dims: hybrid_world::entity::Dimensions,
    from: Vec3,
    to: Vec3,
) {
    let way = [crate::contact_inside::Movement::plain(from, to)];
    // The blocks with an `entityInside` in walk order, and the multiplier of those that make
    // an entity that is no mob stuck (`WebBlock`, `PowderSnowBlock`).
    let mut cells: Vec<(BlockPos, bool, Option<Vec3>)> = Vec::new();
    let view = level.view();
    let walker = crate::contact_inside::Walker {
        blocks: &view,
        facts: None,
        dims,
        fast_fall: false,
    };
    walker.walk(&way, |cell| {
        if cell.in_block {
            let hook = level.has_entity_inside(cell.state);
            let stuck = crate::block::falling::stuck_multiplier(cell.state.block());
            if hook || stuck.is_some() {
                cells.push((cell.pos, hook, stuck));
            }
        }
        true
    });
    for (p, hook, stuck) in cells {
        if !level.entities.store.contains(id) {
            break;
        }
        if hook {
            level.entity_inside(p, id);
        }
        if let Some(m) = stuck {
            make_stuck(&mut level.entities, id, m);
        }
    }
    // Nether and end portals (`NetherPortalBlock.entityInside`): the entity goes through
    // them in its next tick. Players enter portals in their own tick.
    let player = level
        .entities
        .store
        .get(id)
        .is_none_or(|e| e.kind() == entity_ids::PLAYER);
    if !player {
        let (a, b) = (dims.bounding_box(from), dims.bounding_box(to));
        let swept = Aabb::new(
            a.min_x.min(b.min_x),
            a.min_y.min(b.min_y),
            a.min_z.min(b.min_z),
            a.max_x.max(b.max_x),
            a.max_y.max(b.max_y),
            a.max_z.max(b.max_z),
        );
        Game::enter_pushed(level, id, swept);
    }
}

/// The `stuckSpeedMultiplier` of an entity that is no mob, reset (`Entity.move`); `None`
/// when it is not stuck.
fn take_stuck(ents: &mut crate::state::Entities, id: EntityId) -> Option<Vec3> {
    let stuck = if let Some(d) = ents.item_mut(id) {
        &mut d.stuck
    } else if let Some(d) = ents.falling_block_mut(id) {
        &mut d.stuck
    } else if let Some(d) = ents.primed_tnt_mut(id) {
        &mut d.stuck
    } else {
        &mut ents.experience_orb_mut(id)?.stuck
    };
    (stuck.length_sqr() > 1.0e-7).then(|| std::mem::replace(stuck, Vec3::ZERO))
}

/// `makeStuckInBlock(state, multiplier)` of an entity that is no mob: no fall distance, the
/// next move slowed.
fn make_stuck(ents: &mut crate::state::Entities, id: EntityId, multiplier: Vec3) {
    let (stuck, fall) = if let Some(d) = ents.item_mut(id) {
        (&mut d.stuck, &mut d.fall_distance)
    } else if let Some(d) = ents.falling_block_mut(id) {
        (&mut d.stuck, &mut d.fall_distance)
    } else if let Some(d) = ents.primed_tnt_mut(id) {
        (&mut d.stuck, &mut d.fall_distance)
    } else if let Some(d) = ents.experience_orb_mut(id) {
        (&mut d.stuck, &mut d.fall_distance)
    } else {
        return;
    };
    *stuck = multiplier;
    *fall = 0.0;
}

/// `getEntityCollisions(entity, box.expandTowards(movement))` of an entity that is not a mob:
/// boats and minecarts collide with what `AbstractBoat.canVehicleCollide` allows, other
/// entities with boats, live shulkers and adult happy ghasts (`canBeCollidedWith`); never
/// with an entity of the same root vehicle.
/// `collideBoundingBox(entity, movement, box, level, entityColliders)` with the entity
/// collisions `solid` (no step up off them): the blocks, the world border and `solid`.
pub(crate) fn collide_with_entities(
    level: &Level,
    aabb: Aabb,
    wanted: Vec3,
    solid: &[Aabb],
    boxes: &mut Vec<crate::physics::Collider>,
) -> Vec3 {
    use crate::physics;
    boxes.clear();
    boxes.extend(solid.iter().map(|&b| physics::Collider::from(b)));
    let area = aabb.expand_towards(wanted.x, wanted.y, wanted.z);
    physics::border_boxes(&level.border, &aabb, &area, boxes);
    physics::colliders_for(
        &level.view(),
        &area,
        boxes,
        None,
        physics::SnowCollision::None,
        Some(aabb.min_y),
    );
    physics::collide_with_shapes(wanted, aabb, boxes)
}

pub(crate) fn entity_collisions(
    level: &Level,
    ents: &crate::state::Entities,
    id: EntityId,
    aabb: Aabb,
    movement: Vec3,
) -> Vec<Aabb> {
    let area = aabb.expand_towards(movement.x, movement.y, movement.z);
    let size = (area.max_x - area.min_x + area.max_y - area.min_y + area.max_z - area.min_z) / 3.0;
    let mut out = Vec::new();
    if size < 1.0e-7 {
        return out;
    }
    let root = |mut e: EntityId| {
        while let Some(v) = ents.vehicle_of(e) {
            e = v;
        }
        e
    };
    let is_vehicle = |o: EntityId| {
        ents.store.get(o).is_some_and(|e| {
            crate::state::vehicle::BoatKind::of(e.kind()).is_some()
                || crate::state::minecart::MinecartKind::of(e.kind()).is_some()
        })
    };
    let vehicle = is_vehicle(id);
    let own_root = root(id);
    let test = area.inflate(1.0e-7, 1.0e-7, 1.0e-7);
    ents.store.for_each_in(&test, false, |o| {
        if o == id || root(o) == own_root {
            return;
        }
        let solid = if vehicle {
            Game::blocks_boat(&level.chunks, ents, o)
        } else {
            can_be_collided_with(ents, o, id)
        };
        if solid && let Some(e) = ents.store.get(o) {
            out.push(e.aabb());
        }
    });
    out
}

/// The entity types whose boxes other entities can collide with (`canBeCollidedWith`): boats
/// and rafts, shulkers and happy ghasts.
fn solid_kinds() -> &'static hybrid_world::entity::KindSet {
    static KINDS: std::sync::OnceLock<hybrid_world::entity::KindSet> =
        std::sync::OnceLock::new();
    KINDS.get_or_init(|| {
        let kinds: Vec<hybrid_data::entity::EntityTypeId> = (0
            ..hybrid_data::entity::ENTITY_TYPES.len())
            .filter_map(|i| u16::try_from(i).ok())
            .map(hybrid_data::entity::EntityTypeId)
            .filter(|&k| {
                crate::state::vehicle::BoatKind::of(k).is_some()
                    || k == entity_ids::SHULKER
                    || k == entity_ids::HAPPY_GHAST
            })
            .collect();
        hybrid_world::entity::KindSet::of(&kinds)
    })
}

/// `other.canBeCollidedWith(entity)` on the server: boats always, live shulkers, live adult
/// happy ghasts on their still timeout (or carrying passengers, for another happy ghast).
fn can_be_collided_with(ents: &crate::state::Entities, other: EntityId, entity: EntityId) -> bool {
    if ents
        .store
        .get(other)
        .is_some_and(|e| crate::state::vehicle::BoatKind::of(e.kind()).is_some())
    {
        return true;
    }
    ents.mob(other).is_some_and(|m| {
        m.is_alive()
            && match m.kind {
                crate::mob_kind::Kind::Shulker => true,
                crate::mob_kind::Kind::HappyGhast if !m.baby => {
                    Game::on_still_timeout(m)
                        || !ents.passengers_of(other).is_empty()
                            && ents
                                .mob(entity)
                                .is_some_and(|e| e.kind == crate::mob_kind::Kind::HappyGhast)
                }
                _ => false,
            }
    })
}

/// `level.getEntityCollisions(entity, area)` of an entity that is no boat or minecart into
/// `out`: the boxes of the entities it can collide with ([`can_be_collided_with`]), not of its
/// own root vehicle's. Costs a few bit tests in a world without such entities.
pub(crate) fn solid_entity_boxes(
    ents: &crate::state::Entities,
    id: EntityId,
    area: Aabb,
    out: &mut Vec<Aabb>,
) {
    out.clear();
    let kinds = solid_kinds();
    if !ents.store.has_any_of(kinds) {
        return;
    }
    let size = (area.max_x - area.min_x + area.max_y - area.min_y + area.max_z - area.min_z) / 3.0;
    if size < 1.0e-7 {
        return;
    }
    let root = |mut e: EntityId| {
        while let Some(v) = ents.vehicle_of(e) {
            e = v;
        }
        e
    };
    let own_root = root(id);
    let test = area.inflate(1.0e-7, 1.0e-7, 1.0e-7);
    ents.store.for_each_of_kinds_in(&test, kinds, |o| {
        if o == id || root(o) == own_root || !can_be_collided_with(ents, o, id) {
            return;
        }
        if let Some(e) = ents.store.get(o) {
            out.push(e.aabb());
        }
    });
}

/// `Mth.equal`: within `1.0E-5F`.
fn java_equal(a: f64, b: f64) -> bool {
    (b - a).abs() < f64::from(1.0e-5_f32)
}

/// `Entity.limitPistonMovement`: the movement of one axis, capped so the entity moves at most
/// 0.51 along each axis per game tick; `None` when nothing is left.
fn limit_piston_movement(level: &mut Level, id: EntityId, v: Vec3) -> Option<Vec3> {
    if v.length_sqr() <= 1.0e-7 {
        return Some(v);
    }
    let now = level.game_time();
    let scratch = &mut level.pistons;
    if scratch.deltas_time != now {
        scratch.deltas.clear();
        scratch.deltas_time = now;
    }
    let deltas = scratch.deltas.entry(id).or_insert([0.0; 3]);
    let (axis, amount) = if v.x != 0.0 {
        (0, v.x)
    } else if v.y != 0.0 {
        (1, v.y)
    } else if v.z != 0.0 {
        (2, v.z)
    } else {
        return None;
    };
    let min = (amount + deltas[axis]).clamp(-0.51, 0.51);
    let amount = min - deltas[axis];
    deltas[axis] = min;
    if amount.abs() <= f64::from(1.0e-5_f32) {
        return None;
    }
    let mut out = Vec3::ZERO;
    match axis {
        0 => out.x = amount,
        1 => out.y = amount,
        _ => out.z = amount,
    }
    Some(out)
}

/// `moveCollidedEntities(level, pos, newProgress, self)`.
fn move_collided_entities(level: &mut Level, pos: BlockPos, new_progress: f32, me: &MovingPiston) {
    let direction = me.movement_direction();
    let delta_progress = f64::from(new_progress - me.progress);
    let shape = me.collision_related_state().collision_shape();
    if shape.is_empty() {
        return;
    }
    let mut bounds = shape[0];
    for b in &shape[1..] {
        for i in 0..3 {
            bounds[i] = bounds[i].min(b[i]);
            bounds[i + 3] = bounds[i + 3].max(b[i + 3]);
        }
    }
    let aabb = moved_box(pos, &bounds, me);
    let area = minmax(movement_area(aabb, direction, delta_progress), aabb);
    let mut ids = std::mem::take(&mut level.pistons.entities);
    ids.clear();
    level
        .entities
        .store
        .for_each_in(&area, false, |id| ids.push(id));
    let bounce = me.moved_state.is(ids::SLIME_BLOCK);
    for &id in &ids {
        if !pushed_by_server(level, id) {
            continue;
        }
        if bounce && let Some(mut entity) = level.entities.store.get_mut(id) {
            let mut v = entity.as_ref().velocity();
            let [sx, sy, sz] = direction.normal();
            match axis(direction) {
                0 => v.x = f64::from(sx),
                1 => v.y = f64::from(sy),
                _ => v.z = f64::from(sz),
            }
            entity.set_velocity(v);
        }
        let Some(entity_box) = level.entities.store.get(id).map(|e| e.aabb()) else {
            continue;
        };
        let mut delta: f64 = 0.0;
        for b in shape {
            let moving = movement_area(moved_box(pos, b, me), direction, delta_progress);
            if moving.intersects(&entity_box) {
                delta = delta.max(movement(&moving, direction, &entity_box));
                if delta >= delta_progress {
                    break;
                }
            }
        }
        if delta > 0.0 {
            let delta = delta.min(delta_progress) + 0.01;
            move_entity(level, id, delta, direction, direction);
            if !me.extending && me.source {
                fix_entity_within_piston_base(level, pos, id, direction, delta_progress);
            }
        }
    }
    level.pistons.entities = ids;
}

/// `fixEntityWithinPistonBase(pos, entity, direction, deltaProgress)`.
fn fix_entity_within_piston_base(
    level: &mut Level,
    pos: BlockPos,
    id: EntityId,
    direction: Direction,
    delta_progress: f64,
) {
    let Some(entity_box) = level.entities.store.get(id).map(|e| e.aabb()) else {
        return;
    };
    let block = Aabb::of_block(pos);
    if !entity_box.intersects(&block) {
        return;
    }
    let opposite = direction.opposite();
    let delta = movement(&block, opposite, &entity_box) + 0.01;
    let intersected = Aabb::new(
        entity_box.min_x.max(block.min_x),
        entity_box.min_y.max(block.min_y),
        entity_box.min_z.max(block.min_z),
        entity_box.max_x.min(block.max_x),
        entity_box.max_y.min(block.max_y),
        entity_box.max_z.min(block.max_z),
    );
    let delta_intersected = movement(&block, opposite, &intersected) + 0.01;
    if (delta - delta_intersected).abs() < 0.01 {
        let delta = delta.min(delta_progress) + 0.01;
        move_entity(level, id, delta, direction, opposite);
    }
}

/// `moveStuckEntities(level, pos, newProgress, self)`: honey carries entities standing on it
/// sideways.
fn move_stuck_entities(level: &mut Level, pos: BlockPos, new_progress: f32, me: &MovingPiston) {
    if !me.moved_state.is(ids::HONEY_BLOCK) {
        return;
    }
    let direction = me.movement_direction();
    if axis(direction) == 1 {
        return;
    }
    let sticky_top = me
        .moved_state
        .collision_shape()
        .iter()
        .map(|b| b[4])
        .fold(f64::NEG_INFINITY, f64::max);
    let aabb = moved_box(pos, &[0.0, sticky_top, 0.0, 1.0, 1.500_001, 1.0], me);
    let delta_progress = f64::from(new_progress - me.progress);
    let mut ids = std::mem::take(&mut level.pistons.entities);
    ids.clear();
    level
        .entities
        .store
        .for_each_in(&aabb, false, |id| ids.push(id));
    for &id in &ids {
        // `matchesStickyCritera`: on the ground and supported by the block (mobs and items
        // know their supporting block; players have the position test only) or above it.
        let supported = level
            .entities
            .mob(id)
            .map(|m| m.supporting)
            .or_else(|| level.entities.item(id).map(|i| i.supporting))
            .flatten()
            == Some(pos);
        let matches = level.entities.store.get(id).is_some_and(|e| {
            let p = e.pos();
            e.flags().contains(EntityFlags::ON_GROUND)
                && (supported
                    || p.x >= aabb.min_x
                        && p.x <= aabb.max_x
                        && p.z >= aabb.min_z
                        && p.z <= aabb.max_z)
        });
        if matches && pushed_by_server(level, id) {
            move_entity(level, id, delta_progress, direction, direction);
        }
    }
    level.pistons.entities = ids;
}
