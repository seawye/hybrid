//! Entities 2.6 of the world a plugin call runs on: the properties of fishing hooks, eyes of
//! ender and boats (Bukkit's `FishHook`, `EnderSignal`, `Boat.getStatus`) and the actions that
//! need the game's own code paths: leads (`setLeashHolder`), players' sleep (`sleep`,
//! `wakeup`), pulling a hooked entity and the parts of an ender dragon.

use hybrid_abi::entities::{ActionSpec, entity_action as action, prop};
use hybrid_abi::status;
use hybrid_abi::{Str, Uuid, Value, Vec3, key, value_tag};
use hybrid_base::{BlockPos, Vec3 as GameVec3};
use hybrid_game::entities::Entities;
use hybrid_game::fishing::{Bobber, HookState};
use hybrid_game::mob::{MissileData, MissileKind};
use hybrid_game::vehicle::Status;
use hybrid_world::entity::EntityId;

use super::player_props::any_entity;
use super::{PluginWorld, ReadWorld};

type Result<T> = std::result::Result<T, i32>;

fn value(tag: u32, i: i64, v: GameVec3, uuid: Uuid) -> Value {
    Value {
        tag,
        i,
        f: 0.0,
        v: Vec3 {
            x: v.x,
            y: v.y,
            z: v.z,
        },
        uuid,
        key: key::NONE,
        text: Str::new(""),
    }
}

fn int(i: i64) -> Value {
    value(value_tag::INT, i, GameVec3::ZERO, Uuid::NIL)
}

fn flag(on: bool) -> Value {
    value(value_tag::BOOL, i64::from(on), GameVec3::ZERO, Uuid::NIL)
}

fn none() -> Value {
    value(value_tag::NONE, 0, GameVec3::ZERO, Uuid::NIL)
}

fn vec3(v: GameVec3) -> Value {
    value(value_tag::VEC3, 0, v, Uuid::NIL)
}

fn ours(p: u32) -> bool {
    (prop::HOOK_STATE..=prop::BOAT_STATUS).contains(&p)
}

/// A whole number a property takes (a bool, an int or a whole float within `i32`).
fn whole(v: &Value) -> Result<i32> {
    let n = match v.tag {
        value_tag::BOOL | value_tag::INT => v.i,
        value_tag::FLOAT if v.f.fract() == 0.0 && v.f.abs() <= f64::from(i32::MAX) => {
            #[allow(clippy::cast_possible_truncation, reason = "whole and within i32")]
            let n = v.f as i64;
            n
        }
        _ => return Err(status::INVALID_ARGUMENT),
    };
    i32::try_from(n).map_err(|_| status::INVALID_ARGUMENT)
}

/// A finite point a property takes.
fn point(v: &Value) -> Result<GameVec3> {
    let p = GameVec3::new(v.v.x, v.v.y, v.v.z);
    if v.tag == value_tag::VEC3
        && [p.x, p.y, p.z]
            .iter()
            .all(|c| c.is_finite() && c.abs() < 3.0e7)
    {
        Ok(p)
    } else {
        Err(status::INVALID_ARGUMENT)
    }
}

fn bobber(ents: &Entities, id: EntityId) -> Result<Bobber> {
    ents.missile(id)
        .filter(|d| d.kind == MissileKind::FishingBobber)
        .map(|d| d.bobber.as_deref().cloned().unwrap_or_default())
        .ok_or(status::INVALID_ARGUMENT)
}

fn bobber_mut(ents: &mut Entities, id: EntityId) -> Result<&mut Bobber> {
    ents.missile_mut(id)
        .filter(|d| d.kind == MissileKind::FishingBobber)
        .map(|d| &mut **d.bobber.get_or_insert_with(Default::default))
        .ok_or(status::INVALID_ARGUMENT)
}

fn eye(ents: &Entities, id: EntityId) -> Result<&MissileData> {
    ents.missile(id)
        .filter(|d| d.kind == MissileKind::EyeOfEnder)
        .ok_or(status::INVALID_ARGUMENT)
}

fn eye_mut(ents: &mut Entities, id: EntityId) -> Result<&mut MissileData> {
    ents.missile_mut(id)
        .filter(|d| d.kind == MissileKind::EyeOfEnder)
        .ok_or(status::INVALID_ARGUMENT)
}

/// `AbstractBoat.Status` in Vanilla's order; -1 before the first tick.
fn status_id(s: Status) -> i64 {
    match s {
        Status::InWater => 0,
        Status::UnderWater => 1,
        Status::UnderFlowingWater => 2,
        Status::OnLand => 3,
        Status::InAir => 4,
        Status::Unset => -1,
    }
}

/// One of this module's properties, `None` for the others; `INVALID_ARGUMENT` for an entity
/// without it.
pub(super) fn get(w: &impl ReadWorld, entity: u128, p: u32) -> Option<Result<Value>> {
    ours(p).then(|| read(w, entity, p))
}

fn read(w: &impl ReadWorld, entity: u128, p: u32) -> Result<Value> {
    let ents = w.entities()?;
    let id = any_entity(ents, entity)?;
    Ok(match p {
        prop::HOOK_STATE => int(match bobber(ents, id)?.state {
            HookState::Flying => 0,
            HookState::HookedInEntity => 1,
            HookState::Bobbing => 2,
        }),
        prop::HOOK_OPEN_WATER => flag(bobber(ents, id)?.open_water),
        prop::HOOK_HOOKED => {
            let uuid = bobber(ents, id)?
                .hooked
                .and_then(|h| ents.store.get(h))
                .map_or(Uuid::NIL, |e| Uuid::from_u128(e.uuid()));
            value(value_tag::UUID, 0, GameVec3::ZERO, uuid)
        }
        prop::HOOK_LURE_TIME => int(i64::from(bobber(ents, id)?.time_until_lured)),
        prop::HOOK_BITE_TIME => int(i64::from(bobber(ents, id)?.time_until_hooked)),
        prop::EYE_TARGET => {
            let d = eye(ents, id)?;
            if d.ints[0] == 0 { none() } else { vec3(d.vec) }
        }
        prop::EYE_SIGNAL_TO => {
            eye(ents, id)?;
            none()
        }
        prop::EYE_LIFE => int(i64::from(eye(ents, id)?.life)),
        prop::EYE_DROP => flag(eye(ents, id)?.ints[1] != 0),
        prop::BOAT_STATUS => int(status_id(
            ents.boat(id).ok_or(status::INVALID_ARGUMENT)?.status,
        )),
        _ => return Err(status::INVALID_ARGUMENT),
    })
}

/// Sets one of this module's properties, `None` for the others; read-only ones and those the
/// entity does not have are `INVALID_ARGUMENT`.
pub(super) fn set(w: &mut PluginWorld<'_>, entity: u128, p: u32, v: &Value) -> Option<Result<()>> {
    ours(p).then(|| write(w.0.entities_mut(), entity, p, v))
}

fn write(ents: &mut Entities, entity: u128, p: u32, v: &Value) -> Result<()> {
    let id = any_entity(ents, entity)?;
    match p {
        prop::HOOK_HOOKED => {
            bobber(ents, id)?;
            if v.tag != value_tag::UUID {
                return Err(status::INVALID_ARGUMENT);
            }
            let hooked = if v.uuid.is_nil() {
                None
            } else {
                Some(any_entity(ents, v.uuid.to_u128())?)
            };
            hybrid_game::fishing::set_hooked(ents, id, hooked);
        }
        prop::HOOK_LURE_TIME | prop::HOOK_BITE_TIME => {
            let ticks = whole(v)?;
            if ticks < 0 {
                return Err(status::INVALID_ARGUMENT);
            }
            let b = bobber_mut(ents, id)?;
            if p == prop::HOOK_LURE_TIME {
                b.time_until_lured = ticks;
            } else {
                b.time_until_hooked = ticks;
            }
        }
        prop::EYE_TARGET => {
            let target = (v.tag != value_tag::NONE).then(|| point(v)).transpose()?;
            let d = eye_mut(ents, id)?;
            d.ints[0] = i32::from(target.is_some());
            d.vec = target.unwrap_or(d.vec);
        }
        prop::EYE_SIGNAL_TO => {
            let to = point(v)?;
            eye(ents, id)?;
            hybrid_game::mob::signal_to(ents, id, to);
        }
        prop::EYE_LIFE => {
            let life = whole(v)?;
            eye_mut(ents, id)?.life = life;
        }
        prop::EYE_DROP => {
            let drop = whole(v)?;
            if !(0..=1).contains(&drop) {
                return Err(status::INVALID_ARGUMENT);
            }
            eye_mut(ents, id)?.ints[1] = drop;
        }
        _ => return Err(status::INVALID_ARGUMENT),
    }
    Ok(())
}

/// Runs one of this module's actions, `None` for the others.
pub(super) fn act(
    w: &mut PluginWorld<'_>,
    entity: u128,
    spec: &ActionSpec,
) -> Option<Result<Value>> {
    Some(match spec.action {
        action::LEASH => leash(w, entity, spec.target.to_u128()),
        action::PLAYER_SLEEP | action::PLAYER_WAKE_UP => sleep(w, entity, spec),
        action::HOOK_PULL => {
            let ents = w.0.entities_mut();
            any_entity(ents, entity).and_then(|id| {
                bobber(ents, id)?;
                Ok(flag(hybrid_game::fishing::pull_hooked(ents, id)))
            })
        }
        action::DRAGON_PART => dragon_part(w.0.entities(), entity, spec.arg),
        _ => return None,
    })
}

/// Whether `id` counts as alive for a lead (`isAlive`).
fn alive(ents: &Entities, id: EntityId) -> bool {
    if let Some(m) = ents.mob(id) {
        return m.is_alive();
    }
    if let Some(p) = ents.player(id) {
        return !p.survival.is_dead_or_dying();
    }
    ents.store.get(id).is_some()
}

/// Paper's `setLeashHolder`: `removeLeash`, then `setLeashedTo(holder, true)`.
fn leash(w: &mut PluginWorld<'_>, entity: u128, holder: u128) -> Result<Value> {
    let ents = w.0.entities();
    let id = any_entity(ents, entity)?;
    if ents.mob(id).is_none() && ents.boat(id).is_none() {
        return Err(status::INVALID_ARGUMENT);
    }
    let holder = if holder == 0 {
        None
    } else {
        let h = any_entity(ents, holder)?;
        if h == id || !alive(ents, h) {
            return Ok(flag(false));
        }
        Some(h)
    };
    let leashed = hybrid_game::mob::leash_holder(ents, id).is_some();
    if holder.is_none() && !leashed {
        return Ok(flag(false));
    }
    let dimension = w.0.dimension().to_owned();
    let (w_level, w_frame) = w.0.level_and_frame();
    w_frame.with_entities(w_level, &dimension, |_, ents, env, _| {
        hybrid_game::mob::drop_leash(ents, env, id, false);
        if let Some(h) = holder {
            hybrid_game::mob::set_leashed_to(ents, env, id, h);
        }
    });
    Ok(flag(true))
}

/// `startSleepInBed(pos, force)` and `stopSleepInBed(true, updateLevelList)` of a player.
fn sleep(w: &mut PluginWorld<'_>, entity: u128, spec: &ActionSpec) -> Result<Value> {
    let id =
        w.0.entities()
            .player_by_uuid(entity)
            .ok_or(status::INVALID_ARGUMENT)?;
    let dimension = w.0.dimension().to_owned();
    let hooks = w.1.hooks(&dimension);
    let level = w.0.level_mut();
    if spec.action == action::PLAYER_WAKE_UP {
        let slept = level
            .entities
            .player(id)
            .is_some_and(|p| p.survival.sleeping_pos.is_some());
        hybrid_game::survival::stop_sleep_in_bed(level, id, true, spec.arg == 1, &hooks);
        return Ok(flag(slept));
    }
    let bed = BlockPos::new(spec.pos.x, spec.pos.y, spec.pos.z);
    if !level.is_loaded(bed) {
        return Ok(flag(false));
    }
    let force = spec.arg == 1;
    Ok(flag(hybrid_game::survival::plugin_sleep(
        level, id, bed, force, &hooks,
    )))
}

/// Where part `index` of the ender dragon `entity` is.
fn dragon_part(ents: &Entities, entity: u128, index: i64) -> Result<Value> {
    let id = any_entity(ents, entity)?;
    let parts = ents
        .mob(id)
        .and_then(|m| m.boss.dragon())
        .map(|s| s.parts)
        .ok_or(status::INVALID_ARGUMENT)?;
    usize::try_from(index)
        .ok()
        .and_then(|i| parts.get(i).copied())
        .map(vec3)
        .ok_or(status::INVALID_ARGUMENT)
}
