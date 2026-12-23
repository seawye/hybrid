//! The plugins' vehicle events of boats and minecarts: what the
//! vehicles' code hands to [`crate::inventory_events`]. Each asks the subscription mask first,
//! so vehicles without listeners pay one branch.

use crate::hooks::EventKind;
use crate::hooks::codes::vehicle_collision;
use hybrid_base::{BlockPos, Vec3};
use hybrid_world::entity::EntityId;

use crate::hooks::{GameHooks, HookWorld, Place};
use crate::inventory_events as events;
use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;
use crate::state::damage::DamageSource;

/// The UUID and type name of entity `id`.
fn ident(ents: &Entities, id: EntityId) -> Option<(u128, &'static str)> {
    ents.store.get(id).map(|e| (e.uuid(), e.kind().name()))
}

/// The UUID of entity `id` (0 for none).
fn uuid_of(ents: &Entities, id: Option<EntityId>) -> u128 {
    id.and_then(|id| ents.store.get(id)).map_or(0, |e| e.uuid())
}

/// Where entity `id` is and looks.
fn place_of(ents: &Entities, id: EntityId) -> Option<Place> {
    let e = ents.store.get(id)?;
    let r = e.rot();
    Some(Place::looking(e.pos(), r.y_rot, r.x_rot))
}

/// A boat or minecart `id` just built from `player`'s item enters the world: Bukkit's
/// `EntityPlaceEvent` against the block below it, then `addFreshEntity`'s create and spawn
/// events ([`Entities::spawned_by`]). `false`: cancelled, the vehicle is removed again (the
/// caller keeps the item).
pub(crate) fn created(level: &Level, ents: &mut Entities, id: EntityId, player: EntityId) -> bool {
    if !placed(ents, id, Some(player)) {
        ents.despawn_unspawned(id);
        return false;
    }
    let placer = uuid_of(ents, Some(player));
    ents.spawned_by(
        Some(level),
        id,
        crate::hooks::codes::spawn_reason::DEFAULT,
        0,
        placer,
    )
}

/// `ENTITY_PLACE` of the vehicle `id` a player placed: whether it may stay.
fn placed(ents: &Entities, id: EntityId, player: Option<EntityId>) -> bool {
    let Some(pos) = ents.store.get(id).map(|e| e.pos()) else {
        return true;
    };
    let below = hybrid_base::BlockPos::containing(pos.x, pos.y - 1.0e-3, pos.z);
    crate::gameplay_actions::allowed(
        ents,
        crate::gameplay_actions::action::ENTITY_PLACE,
        id,
        |a| {
            a.other_of(ents, player)
                .pos(below)
                .cause(hybrid_base::Direction::Up as u32)
        },
    )
}

/// The world plugins may read while a vehicle is hurt.
fn hurt_world<'w>(ents: &'w Entities, level: Option<&'w Level>) -> HookWorld<'w> {
    HookWorld {
        level,
        entities: Some(ents),
        player: None,
        attributes: None,
        held: None,
    }
}

/// `VehicleDamageEvent` in `VehicleEntity.hurtServer`, before the hit applies: the damage to
/// apply, `None` when cancelled (the hit does not count).
pub(crate) fn damage(
    ents: &Entities,
    env: &Env<'_>,
    id: EntityId,
    source: &DamageSource,
    amount: f32,
) -> Option<f32> {
    if !env.hooks.wants(EventKind::VehicleDamage) {
        return Some(amount);
    }
    let Some((uuid, kind)) = ident(ents, id) else {
        return Some(amount);
    };
    events::vehicle_damage(
        env.hooks,
        hurt_world(ents, env.hook_world.level),
        uuid,
        kind,
        (uuid_of(ents, source.cause), uuid_of(ents, source.direct)),
        &env.types.get(source.kind).id,
        amount,
    )
}

/// `VehicleDestroyEvent` right before a hurt vehicle breaks (or a creative player's hit
/// removes it). `false`: cancelled, it stays (the caller sets its damage to 40).
pub(crate) fn destroy(
    ents: &Entities,
    env: &Env<'_>,
    id: EntityId,
    source: &DamageSource,
    amount: f32,
) -> bool {
    if !env.hooks.wants(EventKind::VehicleDestroy) {
        return true;
    }
    let Some((uuid, kind)) = ident(ents, id) else {
        return true;
    };
    events::vehicle_destroy(
        env.hooks,
        hurt_world(ents, env.hook_world.level),
        uuid,
        kind,
        (uuid_of(ents, source.cause), uuid_of(ents, source.direct)),
        &env.types.get(source.kind).id,
        amount,
    )
}

/// The place of vehicle `id` at the start of its tick when a plugin listens to
/// `VEHICLE_MOVE` (the `from` of [`update_and_move`]).
pub(crate) fn tick_start(ents: &Entities, env: &Env<'_>, id: EntityId) -> Option<Place> {
    if !env.hooks.wants(EventKind::VehicleMove) {
        return None;
    }
    place_of(ents, id)
}

/// Whether a plugin listens to the events of [`update_and_move`].
pub(crate) fn wants_tick(env: &Env<'_>) -> bool {
    env.hooks.wants(EventKind::VehicleUpdate) || env.hooks.wants(EventKind::VehicleMove)
}

/// `VehicleUpdateEvent` of vehicle `id`'s tick, then `VehicleMoveEvent` when it is no longer
/// where it was at `from` (position or rotation). Returns its place now when a plugin listens
/// to moves.
pub(crate) fn update_and_move(
    level: &Level,
    ents: &Entities,
    env: &Env<'_>,
    id: EntityId,
    from: Option<Place>,
) -> Option<Place> {
    let (update, moves) = (
        env.hooks.wants(EventKind::VehicleUpdate),
        env.hooks.wants(EventKind::VehicleMove),
    );
    if !update && !moves {
        return None;
    }
    let (uuid, kind) = ident(ents, id)?;
    let to = place_of(ents, id)?;
    let world = HookWorld::split(level, ents);
    if update {
        events::vehicle_update(env.hooks, world, uuid, kind);
    }
    if moves && let Some(from) = from.filter(|f| *f != to) {
        events::vehicle_move(env.hooks, world, uuid, kind, from, to);
    }
    moves.then_some(to)
}

/// `VehicleBlockCollisionEvent` after `Entity.move` of vehicle `id` ran into something
/// sideways: it wanted to move by `delta`, moved by `movement` and is now at `pos`. The block
/// is the one beside its feet in the blocked direction (x before z), unless that is air.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub(crate) fn block_collision(
    hooks: &dyn GameHooks,
    level: &Level,
    ents: &Entities,
    id: EntityId,
    pos: Vec3,
    delta: Vec3,
    movement: Vec3,
) {
    if !hooks.wants(EventKind::VehicleBlockCollision) {
        return;
    }
    let Some((uuid, kind)) = ident(ents, id) else {
        return;
    };
    let mut block = BlockPos::containing(pos.x, pos.y, pos.z);
    if delta.x > movement.x {
        block.x += 1;
    } else if delta.x < movement.x {
        block.x -= 1;
    } else if delta.z > movement.z {
        block.z += 1;
    } else if delta.z < movement.z {
        block.z -= 1;
    }
    if level.block(block).is_air() {
        return;
    }
    events::vehicle_block_collision(
        hooks,
        HookWorld::split(level, ents),
        uuid,
        kind,
        block,
        delta,
    );
}

/// `VehicleEntityCollisionEvent` of `vehicle` and `other` (not riding the same vehicle):
/// whether the part `suppressed` by the bit of [`vehicle_collision`] may happen.
fn collision(
    level: Option<&Level>,
    ents: &Entities,
    vehicle: EntityId,
    other: EntityId,
    suppressed: u32,
) -> bool {
    let Some(hooks) = ents.hooks_for(EventKind::VehicleEntityCollision) else {
        return true;
    };
    if crate::mob::root_vehicle(ents, vehicle) == crate::mob::root_vehicle(ents, other) {
        return true;
    }
    let (Some((uuid, kind)), Some(other)) = (ident(ents, vehicle), ents.store.get(other)) else {
        return true;
    };
    let world = HookWorld {
        level,
        entities: Some(ents),
        player: None,
        attributes: None,
        held: None,
    };
    events::vehicle_entity_collision(&*hooks, world, uuid, kind, other.uuid())
        .is_some_and(|flags| flags & suppressed == 0)
}

/// Whether `vehicle` may push `other` (the plugins' `VEHICLE_ENTITY_COLLISION`, unless
/// cancelled or `NO_COLLISION`).
pub(crate) fn may_push(
    level: Option<&Level>,
    ents: &Entities,
    vehicle: EntityId,
    other: EntityId,
) -> bool {
    collision(level, ents, vehicle, other, vehicle_collision::NO_COLLISION)
}

/// Whether `vehicle` may pick the mob `other` up (the plugins' `VEHICLE_ENTITY_COLLISION`,
/// unless cancelled or `NO_PICKUP`).
pub(crate) fn may_pick_up(
    level: Option<&Level>,
    ents: &Entities,
    vehicle: EntityId,
    other: EntityId,
) -> bool {
    collision(level, ents, vehicle, other, vehicle_collision::NO_PICKUP)
}
