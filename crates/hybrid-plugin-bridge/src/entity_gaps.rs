//! The entity properties of entities 1.8 of the world a plugin call runs on: Paper's spawn
//! reason and origin, `noPhysics`, the default gravity, jumping, riptiding, a living entity's
//! killer and idle ticks, a mob's head limits and aggression, the states of pandas, endermen,
//! camels, allays and piglins, a fishing hook's wait times and lure angles, a bolt's cause, a
//! vehicle's damage, a dragon's podium, a merchant's customer and the per-player settings
//! (experience cooldown, idle time, transfer, death score, flying fall damage, view and
//! simulation distance, fishing hook). The game keeps them where Vanilla or Paper does; see
//! `hybrid_game::plugin_state::extra`.

use hybrid_abi::entities::prop;
use hybrid_abi::status;
use hybrid_abi::{Str, Uuid, Value, Vec3, key, value_tag};
use hybrid_base::{BlockPos, Vec3 as GameVec3};
use hybrid_data::names;
use hybrid_game::entities::Entities;
use hybrid_game::mob::{
    self, Kind, MissileKind, MobData, PandaState,
    plugin_state::{self, Flag},
};
use hybrid_world::entity::{EntityFlags, EntityId};

use super::goals::with_mob;
use super::player_props::any_entity;
use super::{PluginWorld, ReadWorld};

type Result<T> = std::result::Result<T, i32>;

/// The highest distance a player may have of its own (`distance_limits::MAX`).
const MAX_DISTANCE: i32 = 32;
/// `lastHurtByPlayerMemoryTime` Paper's `setKiller` gives.
const KILLER_MEMORY: i32 = 100;

pub(super) fn ours(p: u32) -> bool {
    (prop::SPAWN_REASON..=prop::HOOK_MAX_LURE_TIME).contains(&p)
}

pub(super) fn value(tag: u32) -> Value {
    Value {
        tag,
        i: 0,
        f: 0.0,
        v: Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        uuid: Uuid::NIL,
        key: key::NONE,
        text: Str::new(""),
    }
}

pub(super) fn int(i: i64) -> Value {
    Value {
        i,
        ..value(value_tag::INT)
    }
}

pub(super) fn flag(on: bool) -> Value {
    Value {
        i: i64::from(on),
        ..value(value_tag::BOOL)
    }
}

pub(super) fn float(f: f64) -> Value {
    Value {
        f,
        ..value(value_tag::FLOAT)
    }
}

/// Paper's origin: where the entity was added, or where a player first joined.
fn origin(ents: &Entities, id: EntityId) -> Option<GameVec3> {
    match ents.player(id) {
        Some(p) => p.survival.origin,
        None => ents.spawn_info(id).and_then(|i| i.origin),
    }
}

fn vec3(v: GameVec3) -> Value {
    Value {
        v: Vec3 {
            x: v.x,
            y: v.y,
            z: v.z,
        },
        ..value(value_tag::VEC3)
    }
}

pub(super) fn block(p: BlockPos) -> Value {
    vec3(GameVec3::new(
        f64::from(p.x),
        f64::from(p.y),
        f64::from(p.z),
    ))
}

pub(super) fn uuid(u: u128) -> Value {
    Value {
        uuid: Uuid::from_u128(u),
        ..value(value_tag::UUID)
    }
}

/// The UUID of an entity of the world, nil for none.
pub(super) fn uuid_of(ents: &Entities, id: Option<EntityId>) -> Value {
    uuid(id.and_then(|i| ents.store.get(i)).map_or(0, |e| e.uuid()))
}

/// A whole number a property takes (a bool, an int or a whole float within `i32`).
pub(super) fn whole(v: &Value) -> Result<i32> {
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

pub(super) fn boolean(v: &Value) -> Result<bool> {
    match whole(v)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(status::INVALID_ARGUMENT),
    }
}

/// A finite number a property takes.
#[allow(
    clippy::cast_precision_loss,
    reason = "property values are far inside f64's exact integers"
)]
pub(super) fn number(v: &Value) -> Result<f64> {
    let n = match v.tag {
        value_tag::BOOL | value_tag::INT => v.i as f64,
        value_tag::FLOAT => v.f,
        _ => return Err(status::INVALID_ARGUMENT),
    };
    if n.is_finite() {
        Ok(n)
    } else {
        Err(status::INVALID_ARGUMENT)
    }
}

/// The block a [`value_tag::VEC3`] names, `None` for [`value_tag::NONE`].
pub(super) fn block_of(v: &Value) -> Result<Option<BlockPos>> {
    match v.tag {
        value_tag::NONE => Ok(None),
        value_tag::VEC3
            if [v.v.x, v.v.y, v.v.z]
                .iter()
                .all(|c| c.is_finite() && c.abs() < 3.0e7) =>
        {
            Ok(Some(BlockPos::containing(v.v.x, v.v.y, v.v.z)))
        }
        _ => Err(status::INVALID_ARGUMENT),
    }
}

/// The mob flag of a property.
pub(super) fn mob_flag(p: u32) -> Option<Flag> {
    Some(match p {
        prop::JUMPING => Flag::Jumping,
        prop::AGGRESSIVE => Flag::Aggressive,
        prop::PANDA_EATING => Flag::Panda(PandaState::Eating),
        prop::PANDA_ON_BACK => Flag::Panda(PandaState::OnBack),
        prop::PANDA_ROLLING => Flag::Panda(PandaState::Rolling),
        prop::PANDA_SNEEZING => Flag::Panda(PandaState::Sneezing),
        prop::ENDERMAN_SCREAMING => Flag::Screaming,
        prop::ENDERMAN_STARED_AT => Flag::StaredAt,
        prop::CAMEL_DASHING => Flag::Dashing,
        _ => return None,
    })
}

fn mob(ents: &Entities, id: EntityId) -> Result<&MobData> {
    ents.mob(id).ok_or(status::INVALID_ARGUMENT)
}

pub(super) fn bobber(ents: &Entities, id: EntityId) -> Result<()> {
    ents.missile(id)
        .filter(|d| d.kind == MissileKind::FishingBobber)
        .map(|_| ())
        .ok_or(status::INVALID_ARGUMENT)
}

/// One of this module's properties, `None` for the others; `INVALID_ARGUMENT` for an entity
/// without it.
pub(super) fn get(w: &impl ReadWorld, entity: u128, p: u32) -> Option<Result<Value>> {
    ours(p).then(|| read(w, entity, p))
}

fn read(w: &impl ReadWorld, entity: u128, p: u32) -> Result<Value> {
    let ents = w.entities()?;
    let id = any_entity(ents, entity)?;
    if let Some(f) = mob_flag(p) {
        return plugin_state::get(mob(ents, id)?, f)
            .map(flag)
            .ok_or(status::INVALID_ARGUMENT);
    }
    if (prop::PLAYER_EXP_COOLDOWN..=prop::PLAYER_FISHING).contains(&p) {
        return read_player(w, ents, id, entity, p);
    }
    Ok(match p {
        prop::SPAWN_REASON => int(ents.spawn_info(id).map_or(0, |i| i64::from(i.reason))),
        prop::ORIGIN => match origin(ents, id) {
            Some(o) => vec3(o),
            None => value(value_tag::NONE),
        },
        prop::ORIGIN_WORLD => match origin(ents, id) {
            Some(_) => uuid(w.level()?.settings.uid),
            None => uuid(0),
        },
        prop::NO_PHYSICS => {
            flag(ents.no_physics(id) || ents.item(id).is_some_and(|i| i.no_physics))
        }
        prop::DEFAULT_GRAVITY => float(default_gravity(w, ents, id, entity)?),
        prop::RIPTIDING => {
            let spinning = ents
                .player(id)
                .is_some_and(|p| p.survival.spin_attack.is_some());
            if ents.mob(id).is_none() && ents.player(id).is_none() {
                return Err(status::INVALID_ARGUMENT);
            }
            flag(spinning || ents.plugin_riptide(id))
        }
        prop::NO_ACTION_TICKS => int(i64::from(mob(ents, id)?.no_action_time)),
        prop::POSE_FIXED => flag(
            ents.store
                .get(id)
                .is_some_and(|e| e.flags().contains(EntityFlags::POSE_FIXED)),
        ),
        prop::KILLER => match ents.player(id) {
            // `getLastHurtByPlayer`, also while that player is in another world.
            Some(p) => match p.survival.last_hurt_by_player {
                Some((Some(k), _)) => uuid_of(ents, Some(k)),
                Some((None, _)) if p.survival.last_hurt_by_elsewhere.1.is_some() => {
                    uuid(p.survival.last_hurt_by_player_uuid)
                }
                _ => uuid(0),
            },
            None => uuid_of(ents, mob(ents, id)?.last_hurt_by_player),
        },
        _ => read_kind(w, ents, id, p)?,
    })
}

/// `getDefaultGravity`: the gravity attribute of a living entity, the type's for the others.
fn default_gravity(w: &impl ReadWorld, ents: &Entities, id: EntityId, entity: u128) -> Result<f64> {
    if ents.mob(id).is_some() || ents.player(id).is_some() {
        return super::entity_props::attribute(w, entity, names::attribute::GRAVITY)
            .map(|(_, v)| v);
    }
    let kind = ents.store.get(id).ok_or(status::NOT_FOUND)?.kind();
    Ok(hybrid_game::plugin_state::default_gravity(kind))
}

/// The properties of single kinds.
fn read_kind(w: &impl ReadWorld, ents: &Entities, id: EntityId, p: u32) -> Result<Value> {
    Ok(match p {
        prop::HEAD_ROT_SPEED => {
            #[allow(clippy::cast_possible_truncation, reason = "whole degrees")]
            let n = mob(ents, id)?.kind.head_rot_speed() as i64;
            int(n)
        }
        prop::MAX_HEAD_PITCH => {
            #[allow(clippy::cast_possible_truncation, reason = "whole degrees")]
            let n = hybrid_game::mob::max_head_x_rot(mob(ents, id)?) as i64;
            int(n)
        }
        prop::PANDA_SCARED => flag(
            mob::panda_is_scared(mob(ents, id)?, w.level()?.is_thundering())
                .ok_or(status::INVALID_ARGUMENT)?,
        ),
        prop::DANCING => {
            flag(plugin_state::dancing(mob(ents, id)?).ok_or(status::INVALID_ARGUMENT)?)
        }
        prop::DANCE_TICKS => {
            require(mob(ents, id)?, Kind::Piglin)?;
            int(0)
        }
        prop::ALLAY_JUKEBOX => {
            let m = mob(ents, id)?;
            require(m, Kind::Allay)?;
            mob::allay(m)
                .jukebox_pos
                .map_or_else(|| value(value_tag::NONE), block)
        }
        prop::HOOK_MIN_WAIT
        | prop::HOOK_MAX_WAIT
        | prop::HOOK_MIN_LURE_ANGLE
        | prop::HOOK_MAX_LURE_ANGLE
        | prop::HOOK_APPLY_LURE
        | prop::HOOK_MIN_LURE_TIME
        | prop::HOOK_MAX_LURE_TIME => {
            bobber(ents, id)?;
            let h = ents.hook_mods(id);
            match p {
                prop::HOOK_MIN_WAIT => int(i64::from(h.min_wait)),
                prop::HOOK_MIN_LURE_TIME => int(i64::from(h.min_lure_time)),
                prop::HOOK_MAX_LURE_TIME => int(i64::from(h.max_lure_time)),
                prop::HOOK_MAX_WAIT => int(i64::from(h.max_wait)),
                prop::HOOK_MIN_LURE_ANGLE => float(f64::from(h.min_angle)),
                prop::HOOK_MAX_LURE_ANGLE => float(f64::from(h.max_angle)),
                _ => flag(h.apply_lure),
            }
        }
        prop::LIGHTNING_CAUSE => {
            uuid_of(ents, ents.bolt(id).ok_or(status::INVALID_ARGUMENT)?.cause)
        }
        prop::VEHICLE_DAMAGE => float(f64::from(
            ents.minecart(id)
                .map(|m| m.damage)
                .or_else(|| ents.boat(id).map(|b| b.damage))
                .ok_or(status::INVALID_ARGUMENT)?,
        )),
        prop::DRAGON_PODIUM => block(hybrid_game::mob::podium_origin(
            mob(ents, id)?
                .boss
                .dragon()
                .ok_or(status::INVALID_ARGUMENT)?,
        )),
        prop::TRADING_PLAYER => {
            let m = mob(ents, id)?;
            if !matches!(m.kind, Kind::Villager | Kind::WanderingTrader) {
                return Err(status::INVALID_ARGUMENT);
            }
            let trade = &mob::village_state(m).merchant;
            if trade.remote_trade.is_some() {
                uuid(trade.trading_uuid)
            } else {
                uuid_of(ents, trade.trading_player)
            }
        }
        prop::CAN_EXPLODE => {
            let m = mob(ents, id)?;
            require(m, Kind::SulfurCube)?;
            flag(mob::can_explode(m))
        }
        _ => return Err(status::INVALID_ARGUMENT),
    })
}

fn require(m: &MobData, kind: Kind) -> Result<()> {
    if m.kind == kind {
        Ok(())
    } else {
        Err(status::INVALID_ARGUMENT)
    }
}

fn read_player(
    w: &impl ReadWorld,
    ents: &Entities,
    id: EntityId,
    uuid: u128,
    p: u32,
) -> Result<Value> {
    if matches!(
        p,
        prop::PLAYER_VIEW_DISTANCE | prop::PLAYER_SIMULATION_DISTANCE
    ) {
        let (view, simulation) = if let Some(player) = ents.player(id) {
            let paper = &player.connection.paper;
            (paper.view_distance, paper.simulation_distance)
        } else {
            let c = w
                .lent_attributes(uuid)
                .ok_or(status::INVALID_ARGUMENT)?
                .connection;
            (c.view_distance, c.simulation_distance)
        };
        let own = if p == prop::PLAYER_VIEW_DISTANCE {
            view
        } else {
            simulation
        };
        let distance = match own {
            Some(d) => i32::from(d),
            None if p == prop::PLAYER_VIEW_DISTANCE => w.level()?.chunks.settings().view_distance,
            None => w.level()?.chunks.settings().simulation_distance,
        };
        return Ok(int(i64::from(distance)));
    }
    if let Some(lent) = w.lent_attributes(uuid) {
        match p {
            prop::PLAYER_EXP_COOLDOWN => return Ok(int(i64::from(lent.survival.take_xp_delay))),
            prop::PLAYER_DEATH_SCORE => return Ok(int(i64::from(lent.survival.score))),
            _ => {}
        }
    }
    let player = ents.player(id).ok_or(status::INVALID_ARGUMENT)?;
    let paper = &player.connection.paper;
    Ok(match p {
        prop::PLAYER_EXP_COOLDOWN => int(i64::from(player.survival.take_xp_delay)),
        prop::PLAYER_IDLE_MILLIS => int(i64::try_from(
            player.connection.last_action.elapsed().as_millis(),
        )
        .unwrap_or(i64::MAX)),
        prop::PLAYER_TRANSFERRED => flag(paper.transferred),
        prop::PLAYER_DEATH_SCORE => int(i64::from(player.survival.score)),
        prop::PLAYER_FLYING_FALL_DAMAGE => int(paper.flying_fall_damage.map_or(-1, i64::from)),
        prop::PLAYER_FISHING => uuid_of(ents, player.survival.fishing),
        _ => return Err(status::INVALID_ARGUMENT),
    })
}

/// Sets one of this module's properties that need more than the entity store (a player's own
/// view and simulation distance, a piglin's dance), `None` for the others.
pub(super) fn set(w: &mut PluginWorld<'_>, entity: u128, p: u32, v: &Value) -> Option<Result<()>> {
    (ours(p) && needs_world(w.0.entities(), entity, p)).then(|| match p {
        prop::DANCING | prop::DANCE_TICKS => piglin_dance(w, entity, p, v),
        _ => write_distance(w, entity, p, v),
    })
}

/// Whether `p` of `entity` needs more than the entity store.
fn needs_world(ents: &Entities, entity: u128, p: u32) -> bool {
    match p {
        prop::PLAYER_VIEW_DISTANCE | prop::PLAYER_SIMULATION_DISTANCE => true,
        prop::DANCING | prop::DANCE_TICKS => ents
            .store
            .by_uuid(entity)
            .and_then(|id| ents.mob(id))
            .is_some_and(|m| m.kind == Kind::Piglin),
        _ => false,
    }
}

/// Sets one of this module's properties that only the entity store holds, `None` for the
/// others; read-only ones and those the entity does not have are `INVALID_ARGUMENT`.
pub(super) fn set_stored(
    ents: &mut Entities,
    entity: u128,
    p: u32,
    v: &Value,
) -> Option<Result<()>> {
    (ours(p) && !needs_world(ents, entity, p)).then(|| write(ents, entity, p, v))
}

fn write(ents: &mut Entities, entity: u128, p: u32, v: &Value) -> Result<()> {
    let id = any_entity(ents, entity)?;
    if (prop::PLAYER_EXP_COOLDOWN..=prop::PLAYER_FISHING).contains(&p) {
        return write_player(ents, id, p, v);
    }
    if matches!(p, prop::DANCING | prop::DANCE_TICKS) {
        return allay_dance(ents, id, p, v);
    }
    if let Some(f) = mob_flag(p) {
        let on = boolean(v)?;
        let m = ents.mob_mut(id).ok_or(status::INVALID_ARGUMENT)?;
        if !plugin_state::set(m, f, on) {
            return Err(status::INVALID_ARGUMENT);
        }
        return dirty(ents, id);
    }
    match p {
        prop::NO_PHYSICS => {
            let on = boolean(v)?;
            ents.change_paper(id, |s| s.no_physics = on);
        }
        prop::RIPTIDING => {
            let on = boolean(v)?;
            if ents.mob(id).is_none() && ents.player(id).is_none() {
                return Err(status::INVALID_ARGUMENT);
            }
            ents.change_paper(id, |s| s.riptide = on);
            return dirty(ents, id);
        }
        prop::NO_ACTION_TICKS => {
            let n = whole(v)?;
            ents.mob_mut(id)
                .ok_or(status::INVALID_ARGUMENT)?
                .no_action_time = n;
        }
        prop::KILLER => set_killer(ents, id, v)?,
        prop::POSE_FIXED => {
            let on = boolean(v)?;
            let mut e = ents.store.get_mut(id).ok_or(status::NOT_FOUND)?;
            e.set_flags(EntityFlags::POSE_FIXED, on);
        }
        _ => return write_kind(ents, id, p, v),
    }
    Ok(())
}

fn dirty(ents: &mut Entities, id: EntityId) -> Result<()> {
    let mut e = ents.store.get_mut(id).ok_or(status::NOT_FOUND)?;
    e.mark_data_dirty();
    Ok(())
}

/// Paper's `setKiller`: the player for 100 ticks, nil forgets.
fn set_killer(ents: &mut Entities, id: EntityId, v: &Value) -> Result<()> {
    if v.tag != value_tag::UUID {
        return Err(status::INVALID_ARGUMENT);
    }
    let killer = if v.uuid.is_nil() {
        None
    } else {
        Some(
            ents.player_by_uuid(v.uuid.to_u128())
                .ok_or(status::INVALID_ARGUMENT)?,
        )
    };
    // Which player it is, kept when one of them changes worlds.
    let life = killer
        .and_then(|k| Some((ents.store.get(k)?, ents.player(k)?)))
        .map_or(0, |(e, p)| {
            hybrid_game::presence::life(e.network_id().0, p.connection.presence.lives())
        });
    // Paper's `setKiller`: `setLastHurtByMob` of a killer first, then the player.
    if let Some(p) = ents.player_mut(id) {
        let s = &mut p.survival;
        if let Some(k) = killer {
            s.last_hurt_by_mob = Some((Some(k), s.tick_count));
            s.last_hurt_by_mob_uuid = v.uuid.to_u128();
            s.last_hurt_by_lives.0 = life;
            s.last_hurt_by_elsewhere.0 = None;
        }
        s.last_hurt_by_player = killer.map(|k| (Some(k), KILLER_MEMORY));
        s.last_hurt_by_player_uuid = v.uuid.to_u128();
        s.last_hurt_by_lives.1 = life;
        s.last_hurt_by_elsewhere.1 = None;
        return Ok(());
    }
    let m = ents.mob_mut(id).ok_or(status::INVALID_ARGUMENT)?;
    if let Some(k) = killer {
        m.last_hurt_by_mob = Some(k);
        m.last_hurt_by_mob_time = m.tick_count;
    }
    m.last_hurt_by_player = killer;
    m.last_hurt_by_player_time = if killer.is_some() { KILLER_MEMORY } else { 0 };
    Ok(())
}

fn write_kind(ents: &mut Entities, id: EntityId, p: u32, v: &Value) -> Result<()> {
    match p {
        prop::ALLAY_JUKEBOX => {
            let to = block_of(v)?;
            let m = ents.mob_mut(id).ok_or(status::INVALID_ARGUMENT)?;
            require(m, Kind::Allay)?;
            match (to, mob::allay(m).jukebox_pos) {
                (Some(pos), _) => mob::set_jukebox_playing(m, pos, true),
                (None, Some(old)) => mob::set_jukebox_playing(m, old, false),
                (None, None) => {}
            }
            return dirty(ents, id);
        }
        prop::HOOK_MIN_WAIT
        | prop::HOOK_MAX_WAIT
        | prop::HOOK_MIN_LURE_TIME
        | prop::HOOK_MAX_LURE_TIME => {
            let n = whole(v)?;
            bobber(ents, id)?;
            if n < 0 {
                return Err(status::INVALID_ARGUMENT);
            }
            ents.change_paper(id, |s| match p {
                prop::HOOK_MIN_WAIT => s.hook.min_wait = n,
                prop::HOOK_MAX_WAIT => s.hook.max_wait = n,
                prop::HOOK_MIN_LURE_TIME => s.hook.min_lure_time = n,
                _ => s.hook.max_lure_time = n,
            });
        }
        prop::HOOK_MIN_LURE_ANGLE | prop::HOOK_MAX_LURE_ANGLE => {
            let a = number(v)?;
            bobber(ents, id)?;
            if !(0.0..=360.0).contains(&a) {
                return Err(status::INVALID_ARGUMENT);
            }
            #[allow(clippy::cast_possible_truncation, reason = "an angle within 0 to 360")]
            let a = a as f32;
            ents.change_paper(id, |s| {
                if p == prop::HOOK_MIN_LURE_ANGLE {
                    s.hook.min_angle = a;
                } else {
                    s.hook.max_angle = a;
                }
            });
        }
        prop::HOOK_APPLY_LURE => {
            let on = boolean(v)?;
            bobber(ents, id)?;
            ents.change_paper(id, |s| s.hook.apply_lure = on);
        }
        prop::VEHICLE_DAMAGE => {
            #[allow(clippy::cast_possible_truncation, reason = "Vanilla keeps a float")]
            let d = number(v)? as f32;
            if let Some(m) = ents.minecart_mut(id) {
                m.damage = d;
            } else {
                ents.boat_mut(id).ok_or(status::INVALID_ARGUMENT)?.damage = d;
            }
            return dirty(ents, id);
        }
        prop::DRAGON_PODIUM => {
            let to = block_of(v)?;
            let m = ents.mob_mut(id).ok_or(status::INVALID_ARGUMENT)?;
            m.boss.dragon_mut().ok_or(status::INVALID_ARGUMENT)?.podium = to;
        }
        prop::LIGHTNING_CAUSE => {
            // Settable since 1.12: a player of the world or nil.
            if v.tag != value_tag::UUID {
                return Err(status::INVALID_ARGUMENT);
            }
            let cause = if v.uuid.is_nil() {
                None
            } else {
                Some(
                    ents.player_by_uuid(v.uuid.to_u128())
                        .ok_or(status::INVALID_ARGUMENT)?,
                )
            };
            ents.bolt_mut(id).ok_or(status::INVALID_ARGUMENT)?.cause = cause;
        }
        _ => return Err(status::INVALID_ARGUMENT),
    }
    Ok(())
}

/// An allay's dance (`DANCING`); the other kinds but piglins have none.
fn allay_dance(ents: &mut Entities, id: EntityId, p: u32, v: &Value) -> Result<()> {
    if mob(ents, id)?.kind != Kind::Allay || p != prop::DANCING {
        return Err(status::INVALID_ARGUMENT);
    }
    let on = boolean(v)?;
    if let Some(m) = ents.mob_mut(id) {
        mob::force_dancing(m, on);
    }
    dirty(ents, id)
}

/// A piglin's dance (`DANCING`, `DANCE_TICKS`), which its tick changes.
fn piglin_dance(w: &mut PluginWorld<'_>, entity: u128, p: u32, v: &Value) -> Result<()> {
    let (on, ticks) = if p == prop::DANCING {
        (boolean(v)?, None)
    } else {
        let n = i64::from(whole(v)?);
        (n > 0, Some(n))
    };
    with_mob(w, entity, |t| {
        Ok(plugin_state::set_piglin_dancing(t, on, ticks))
    })
    .map(|_| ())
}

/// A player's own distance: 2 to 32, -1 for the world's.
fn distance(v: &Value) -> Result<Option<u8>> {
    match whole(v)? {
        -1 => Ok(None),
        d @ 2..=MAX_DISTANCE => Ok(u8::try_from(d).ok()),
        _ => Err(status::INVALID_ARGUMENT),
    }
}

fn write_player(ents: &mut Entities, id: EntityId, p: u32, v: &Value) -> Result<()> {
    let player = ents.player_mut(id).ok_or(status::INVALID_ARGUMENT)?;
    match p {
        prop::PLAYER_EXP_COOLDOWN => {
            let n = whole(v)?;
            if n < 0 {
                return Err(status::INVALID_ARGUMENT);
            }
            player.survival.take_xp_delay = n;
        }
        prop::PLAYER_IDLE_MILLIS => {
            if whole(v)? != 0 {
                return Err(status::INVALID_ARGUMENT);
            }
            player.connection.last_action = hybrid_platform::time::now();
        }
        prop::PLAYER_DEATH_SCORE => player.survival.score = whole(v)?,
        prop::PLAYER_FLYING_FALL_DAMAGE => {
            player.connection.paper.flying_fall_damage = match whole(v)? {
                -1 => None,
                0 => Some(false),
                1 => Some(true),
                _ => return Err(status::INVALID_ARGUMENT),
            };
        }
        _ => return Err(status::INVALID_ARGUMENT),
    }
    Ok(())
}

/// A player's own view or simulation distance, which the world's own one caps.
fn write_distance(w: &mut PluginWorld<'_>, entity: u128, p: u32, v: &Value) -> Result<()> {
    use hybrid_protocol::packets::play::clientbound::{SetChunkCacheRadius, SetSimulationDistance};
    let world_view = w.0.view_distance();
    let world_simulation = w.0.level().chunks.settings().simulation_distance;
    let ents = w.0.entities_mut();
    let id = any_entity(ents, entity)?;
    let player = ents.player_mut(id).ok_or(status::INVALID_ARGUMENT)?;
    match p {
        prop::PLAYER_VIEW_DISTANCE => {
            let own = distance(v)?;
            player.connection.paper.view_distance = own;
            let radius = own.map_or(world_view, |d| i32::from(d).min(world_view));
            player.connection.sink.send(&SetChunkCacheRadius { radius });
        }
        prop::PLAYER_SIMULATION_DISTANCE => {
            let own = distance(v)?;
            player.connection.paper.simulation_distance = own;
            let distance = own.map_or(world_simulation, i32::from);
            player
                .connection
                .sink
                .send(&SetSimulationDistance { distance });
        }
        _ => return Err(status::INVALID_ARGUMENT),
    }
    Ok(())
}
