//! The entity actions of entities 1.8 of the world a plugin call runs on: a warden's
//! disturbance, an enderman's teleports, wind charges and TNT minecarts exploding, ranged
//! attacks, the entities on a player's shoulders, a player's block break and last death
//! location, a firework attached to a glider, an allay's duplication, a painting or item frame
//! shown anew after a change and whether a living entity can use an equipment slot. Each runs
//! the game's own code path.

use hybrid_abi::entities::{ActionSpec, entity_action as action};
use hybrid_abi::status;
use hybrid_abi::{Str, Uuid, Value, Vec3, key, value_tag};
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3 as GameVec3};
use hybrid_game::entities::Entities;
use hybrid_game::item::EquipmentSlot;
use hybrid_game::mob::Kind;
use hybrid_world::entity::EntityId;

use super::PluginWorld;
use super::goals::with_mob;
use super::player_props::any_entity;

type Result<T> = std::result::Result<T, i32>;

fn flag(on: bool) -> Value {
    Value {
        tag: value_tag::BOOL,
        i: i64::from(on),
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

fn uuid(u: u128) -> Value {
    Value {
        tag: value_tag::UUID,
        i: 0,
        uuid: Uuid::from_u128(u),
        ..flag(false)
    }
}

fn pos_of(spec: &ActionSpec) -> BlockPos {
    BlockPos::new(spec.pos.x, spec.pos.y, spec.pos.z)
}

/// Runs one of this module's actions, `None` for the others.
pub(super) fn act(
    w: &mut PluginWorld<'_>,
    entity: u128,
    spec: &ActionSpec,
) -> Option<Result<Value>> {
    Some(match spec.action {
        action::WARDEN_DISTURB => in_world(w, entity, |_, ents, env, _, id| {
            hybrid_game::mob::disturb(ents, env, id, pos_of(spec))
        }),
        action::ENDERMAN_TELEPORT | action::ENDERMAN_TELEPORT_TOWARDS => {
            enderman_teleport(w, entity, spec)
        }
        action::EXPLODE => in_world(w, entity, |level, ents, env, cx, id| {
            hybrid_game::mob::explode_now(level, ents, env, cx, id)
                || hybrid_game::minecart::explode_tnt_now(ents, env, cx, id)
        }),
        action::RANGED_ATTACK => ranged_attack(w, entity, spec),
        action::SHOULDER | action::SET_SHOULDER | action::RELEASE_SHOULDER => {
            shoulder(w, entity, spec)
        }
        action::BREAK_BLOCK => break_block(w, entity, pos_of(spec)),
        action::SET_LAST_DEATH => set_last_death(w, entity, spec),
        action::FIREWORK_ATTACH => {
            let ents = w.0.entities_mut();
            any_entity(ents, entity).and_then(|id| {
                let to = any_entity(ents, spec.target.to_u128())?;
                if ents.mob(to).is_none() && ents.player(to).is_none() {
                    return Err(status::INVALID_ARGUMENT);
                }
                if hybrid_game::firework::attach(ents, id, to) {
                    Ok(flag(true))
                } else {
                    Err(status::INVALID_ARGUMENT)
                }
            })
        }
        action::ALLAY_DUPLICATE => allay_duplicate(w, entity),
        action::HANGING_REFRESH => hanging_refresh(w, entity, spec.arg == 1),
        action::CAN_USE_SLOT => can_use_slot(w.0.entities(), entity, spec.arg),
        _ => return None,
    })
}

/// Runs `f` with the world's entities lent to a survival environment; `INVALID_ARGUMENT` when
/// it returns false.
pub(super) fn in_world(
    w: &mut PluginWorld<'_>,
    entity: u128,
    f: impl FnOnce(
        &hybrid_game::level::Level,
        &mut Entities,
        &mut hybrid_game::survival::Env<'_>,
        &mut hybrid_game::mob::MobContext,
        EntityId,
    ) -> bool,
) -> Result<Value> {
    let id = any_entity(w.0.entities(), entity)?;
    let dimension = w.0.dimension().to_owned();
    let (w_level, w_frame) = w.0.level_and_frame();
    let done = w_frame.with_entities(w_level, &dimension, |l, e, env, cx| f(l, e, env, cx, id));
    if done {
        Ok(flag(true))
    } else {
        Err(status::INVALID_ARGUMENT)
    }
}

/// `EnderMan.teleport()` and `teleportTowards(entity)`.
fn enderman_teleport(w: &mut PluginWorld<'_>, entity: u128, spec: &ActionSpec) -> Result<Value> {
    let towards = if spec.action == action::ENDERMAN_TELEPORT_TOWARDS {
        let ents = w.0.entities();
        let target = any_entity(ents, spec.target.to_u128())?;
        let e = ents.store.get(target).ok_or(status::NOT_FOUND)?;
        let eye = e.pos().y + f64::from(e.kind().info().eye_height);
        Some((e.pos(), eye))
    } else {
        None
    };
    with_mob(w, entity, |t| {
        if t.mob_ref().kind != Kind::Enderman {
            return Err(status::INVALID_ARGUMENT);
        }
        let moved = if let Some((to, eye)) = towards {
            hybrid_game::mob::teleport_towards(t, to, eye)
        } else {
            let id = t.id;
            hybrid_game::mob::teleport_randomly(t.level, t.ents, t.env, t.cx, id)
        };
        Ok(flag(moved))
    })
}

/// `RangedAttackMob.performRangedAttack(target, charge)`.
fn ranged_attack(w: &mut PluginWorld<'_>, entity: u128, spec: &ActionSpec) -> Result<Value> {
    if !(0..=1000).contains(&spec.arg) {
        return Err(status::INVALID_ARGUMENT);
    }
    #[allow(clippy::cast_precision_loss, reason = "0 to 1000")]
    let power = spec.arg as f32 / 1000.0;
    let target = any_entity(w.0.entities(), spec.target.to_u128())?;
    with_mob(w, entity, |t| {
        match t.mob_ref().kind {
            Kind::Skeleton | Kind::Stray | Kind::Bogged | Kind::Parched | Kind::WitherSkeleton => {
                hybrid_game::mob::skeleton_shoot(t, target, power);
            }
            Kind::Drowned
            | Kind::Illusioner
            | Kind::Llama
            | Kind::TraderLlama
            | Kind::Piglin
            | Kind::Pillager
            | Kind::SnowGolem
            | Kind::Witch => hybrid_game::mob::perform_ranged_attack(t, target, power),
            _ => return Err(status::INVALID_ARGUMENT),
        }
        Ok(flag(true))
    })
}

/// The entities on a player's shoulders: whether one sits there, putting one there (Bukkit's
/// `setShoulderEntityLeft`: saved as a passenger, removed from the world) and letting it go
/// (`respawnEntityOnShoulder`).
fn shoulder(w: &mut PluginWorld<'_>, entity: u128, spec: &ActionSpec) -> Result<Value> {
    let left = match spec.arg {
        0 => true,
        1 => false,
        _ => return Err(status::INVALID_ARGUMENT),
    };
    let ents = w.0.entities();
    let id = ents
        .player_by_uuid(entity)
        .ok_or(status::INVALID_ARGUMENT)?;
    let shoulders = |ents: &Entities| {
        ents.player(id)
            .map(|p| p.survival.shoulders.clone())
            .unwrap_or_default()
    };
    let current = shoulders(ents);
    let side = if left { &current.left } else { &current.right };
    match spec.action {
        action::SHOULDER => Ok(flag(!side.is_empty())),
        action::SET_SHOULDER => {
            let tag = if spec.target.is_nil() {
                hybrid_nbt::Compound::new()
            } else {
                let target = any_entity(ents, spec.target.to_u128())?;
                if target == id || ents.player(target).is_some() {
                    return Err(status::INVALID_ARGUMENT);
                }
                let kind = ents.store.get(target).ok_or(status::NOT_FOUND)?.kind();
                let mut tag = hybrid_game::mob::nbt_save_full(
                    crate::game_data_of(&*w).as_deref(),
                    ents,
                    target,
                )
                .ok_or(status::INVALID_ARGUMENT)?;
                tag.insert("id", hybrid_nbt::Tag::String(kind.name().into()));
                super::entity_ops::remove_entity(w.0.entities_mut(), spec.target.to_u128())?;
                tag
            };
            let changed = !(tag.is_empty() && side.is_empty());
            set_side(w.0.entities_mut(), id, left, tag);
            Ok(flag(changed))
        }
        _ => release_shoulder(w, id, left, side),
    }
}

fn set_side(ents: &mut Entities, id: EntityId, left: bool, tag: hybrid_nbt::Compound) {
    if let Some(p) = ents.player_mut(id) {
        let s = &mut p.survival.shoulders;
        if left {
            s.left = tag;
        } else {
            s.right = tag;
        }
    }
    if let Some(mut e) = ents.store.get_mut(id) {
        e.mark_data_dirty();
    }
}

/// `respawnEntityOnShoulder`: the entity comes back 0.7 blocks above the player, owned by it.
fn release_shoulder(
    w: &mut PluginWorld<'_>,
    id: EntityId,
    left: bool,
    tag: &hybrid_nbt::Compound,
) -> Result<Value> {
    if tag.is_empty() {
        return Ok(uuid(0));
    }
    let (owner, p) = {
        let e = w.0.entities().store.get(id).ok_or(status::NOT_FOUND)?;
        (e.uuid(), e.pos())
    };
    let seed = hybrid_game::experience_orb::with_entity_random(
        &crate::seeds_of(&*w),
        RandomSource::next_long,
    );
    let mut loaded = hybrid_game::mob::load_mob(tag, seed).ok_or(status::INVALID_ARGUMENT)?;
    loaded.data.owner = Some(owner);
    let pos = GameVec3::new(p.x, p.y + f64::from(0.7_f32), p.z);
    let new =
        w.0.level_mut()
            .with_spawn_world(|ents, level, network_ids| {
                let new = hybrid_game::mob::spawn(
                    ents,
                    network_ids,
                    loaded.uuid,
                    pos,
                    loaded.rot,
                    loaded.data,
                );
                if let Some(mut e) = ents.store.get_mut(new) {
                    e.set_velocity(loaded.velocity);
                }
                ents.spawned(
                    level,
                    new,
                    hybrid_abi::events::spawn_reason::DEFAULT,
                    owner,
                )
                .then(|| ents.store.get(new).map(|e| e.uuid()))
                .flatten()
            });
    set_side(w.0.entities_mut(), id, left, hybrid_nbt::Compound::new());
    Ok(uuid(new.unwrap_or(0)))
}

/// Paper's `Player.breakBlock`: queued for the player's next tick, where its game mode breaks
/// the block as a dig would (`destroyBlock`).
fn break_block(w: &mut PluginWorld<'_>, entity: u128, pos: BlockPos) -> Result<Value> {
    let level = w.0.level();
    let id = level
        .entities
        .player_by_uuid(entity)
        .ok_or(status::INVALID_ARGUMENT)?;
    if !level.is_loaded(pos) || level.block(pos).is_air() {
        return Ok(flag(false));
    }
    let p =
        w.0.entities_mut()
            .player_mut(id)
            .ok_or(status::INVALID_ARGUMENT)?;
    p.connection.paper.breaks.push(pos);
    Ok(flag(true))
}

/// Sets `lastDeathLocation` to `pos` in the world with the UUID `target`; nil forgets it.
fn set_last_death(w: &mut PluginWorld<'_>, entity: u128, spec: &ActionSpec) -> Result<Value> {
    let place = if spec.target.is_nil() {
        None
    } else {
        let wanted = spec.target.to_u128();
        let name =
            w.1.parts()
                .world
                .dimensions
                .names()
                .find(|n| super::entity_gaps::world_uuid(n) == wanted)
                .ok_or(status::INVALID_ARGUMENT)?
                .to_owned();
        Some((name, pos_of(spec)))
    };
    let ents = w.0.entities_mut();
    let id = ents
        .player_by_uuid(entity)
        .ok_or(status::INVALID_ARGUMENT)?;
    let p = ents.player_mut(id).ok_or(status::INVALID_ARGUMENT)?;
    p.survival.last_death = place;
    Ok(flag(true))
}

/// `duplicateAllay`.
fn allay_duplicate(w: &mut PluginWorld<'_>, entity: u128) -> Result<Value> {
    let ents = w.0.entities();
    let id = any_entity(ents, entity)?;
    if ents.mob(id).is_none_or(|m| m.kind != Kind::Allay) {
        return Err(status::INVALID_ARGUMENT);
    }
    let dimension = w.0.dimension().to_owned();
    let (w_level, w_frame) = w.0.level_and_frame();
    let new = w_frame.with_entities(w_level, &dimension, |level, ents, _, _| {
        hybrid_game::mob::duplicate_allay(level, ents, id)
            .and_then(|n| ents.store.get(n).map(|e| e.uuid()))
    });
    Ok(uuid(new.unwrap_or(0)))
}

/// A painting or item frame after a plugin changed it (Paper's `CraftHanging.update`): when it
/// survives where it is (`check`) its viewers get its spawn and data again.
fn hanging_refresh(w: &mut PluginWorld<'_>, entity: u128, check: bool) -> Result<Value> {
    use hybrid_protocol::packets::play::clientbound::{AddEntity, SetEntityData};
    use hybrid_protocol::types::{self, LpVec3, RawBytes};
    let level = w.0.level();
    let ents = &level.entities;
    let id = any_entity(ents, entity)?;
    let (data, pos) =
        hybrid_game::decoration::add_entity_packet(ents, id).ok_or(status::INVALID_ARGUMENT)?;
    if check && !hybrid_game::decoration::survives(level, ents, id) {
        return Ok(flag(false));
    }
    let e = ents.store.get(id).ok_or(status::NOT_FOUND)?;
    let rot = e.rot();
    let network_id = e.network_id().0;
    let add = hybrid_protocol::SharedPacket::of(&AddEntity {
        entity_id: network_id,
        uuid: types::Uuid(e.uuid()),
        entity_type: i32::from(e.kind().0),
        position: types::Vec3 {
            x: pos.x,
            y: pos.y,
            z: pos.z,
        },
        movement: LpVec3(types::Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }),
        x_rot: hybrid_base::math::pack_degrees(rot.x_rot),
        y_rot: hybrid_base::math::pack_degrees(rot.y_rot),
        y_head_rot: hybrid_base::math::pack_degrees(rot.y_head_rot),
        data,
    });
    let items = hybrid_game::player::all_entity_data(ents, id);
    let data = items.map(|items| {
        hybrid_protocol::SharedPacket::of(&SetEntityData {
            entity_id: network_id,
            items: RawBytes(items),
        })
    });
    for viewer in w.0.seen_by(id) {
        if let Some(p) = ents.player(*viewer) {
            p.connection.sink.send_shared(&add);
            if let Some(d) = &data {
                p.connection.sink.send_shared(d);
            }
        }
    }
    Ok(flag(true))
}

/// `LivingEntity.canUseSlot`.
fn can_use_slot(ents: &Entities, entity: u128, slot: i64) -> Result<Value> {
    let id = any_entity(ents, entity)?;
    let slot = u8::try_from(slot)
        .ok()
        .and_then(EquipmentSlot::from_ordinal)
        .ok_or(status::INVALID_ARGUMENT)?;
    if ents.player(id).is_some() {
        return Ok(flag(!matches!(
            slot,
            EquipmentSlot::Body | EquipmentSlot::Saddle
        )));
    }
    let m = ents.mob(id).ok_or(status::INVALID_ARGUMENT)?;
    Ok(flag(if hybrid_game::decoration::is_stand(m.kind) {
        hybrid_game::decoration::can_use_slot(m, slot)
    } else {
        hybrid_game::mob::can_use_slot(m, slot)
    }))
}
