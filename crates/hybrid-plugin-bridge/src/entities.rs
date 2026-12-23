//! `hybrid.entities` for plugins: where entities are, spawning and removing them,
//! typed properties, names, passengers, attributes, effects and persistent data. The world
//! a call runs on owns the entity (the host checked it); the logic lives in
//! [`super::world_api`] and [`super::entity_api`].

use hybrid_data::names;
use std::sync::OnceLock;

use hybrid_abi::entities::{
    ActionSpec, AttributeModifier, AttributeValue, DamageSpec, EffectSpec, EntityInfo, SpawnSpec,
    entity_limits, prop,
};
use hybrid_abi::{
    Aabb, DataValue, Key, Location, Str, Uuid, Value, Vec3, WorldHandle, data_limits, key,
    value_tag,
};
use hybrid_data::entity::ENTITY_TYPES;
use hybrid_nbt::{Compound, List, Tag};
use hybrid_plugin_host::api::{
    EntitiesRead, EntitiesWrite, Error, Owned, Result, keys, persistent,
};
use hybrid_plugin_host::{Location as HostLocation, Text};

use super::entity_props::AttributeWrite;
use super::{
    LevelView, PluginWorld, ReadWorld, entity_actions, entity_objects, entity_ops, entity_props,
    player_props,
};
use hybrid_game::entities::Entities;

/// The largest radius of `near` in blocks.
const MAX_RADIUS: f64 = 1024.0;

/// The highest speed per axis of `set_velocity` in blocks per tick.
const MAX_VELOCITY: f64 = 10.0;

/// A string of a plugin.
///
/// # Safety
/// `s` points to `len` readable bytes or `len` is 0.
pub(super) unsafe fn str_of<'a>(s: Str) -> Result<&'a str> {
    // SAFETY: guaranteed by the caller.
    unsafe { s.to_str() }.ok_or_else(|| Error::invalid("a string is not UTF-8"))
}

/// A `status` code as an error.
fn err(code: i32) -> Error {
    Error::code(code)
}

/// Whether a position is finite and inside the world's coordinate limits.
pub(super) fn valid_pos(p: [f64; 3]) -> bool {
    p.iter().all(|v| v.is_finite() && v.abs() < 3.0e7)
}

pub(super) fn vec3(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

fn to_vec3([x, y, z]: [f64; 3]) -> Vec3 {
    Vec3 { x, y, z }
}

/// The key of an entity type by its registry index.
fn type_key(kind: u32) -> Key {
    static KEYS: OnceLock<Box<[Key]>> = OnceLock::new();
    let all = KEYS.get_or_init(|| {
        ENTITY_TYPES
            .iter()
            .map(|t| keys::intern(t.name).unwrap_or(key::NONE))
            .collect()
    });
    usize::try_from(kind)
        .ok()
        .and_then(|k| all.get(k).copied())
        .unwrap_or(key::NONE)
}

/// The name of an optional key ([`key::NONE`]: none).
fn opt_name(kind: Key) -> Result<Option<&'static str>> {
    if kind == key::NONE {
        return Ok(None);
    }
    keys::require(kind).map(Some)
}

/// Parses SNBT of a plugin as a compound (empty text: an empty compound).
pub(super) fn parse_snbt(text: &str) -> Result<Compound> {
    super::items::snbt_compound(text)
}

/// Whether a property is one of the player-only ones `player_props` handles.
fn player_prop(p: u32) -> bool {
    (prop::PLAYER_FOOD..=prop::PLAYER_WEATHER).contains(&p)
}

/// The value type ([`value_tag`]) of a property.
fn prop_tag(p: u32) -> u32 {
    match p {
        prop::NO_GRAVITY
        | prop::SILENT
        | prop::GLOWING
        | prop::INVULNERABLE
        | prop::NO_AI
        | prop::PERSISTENT
        | prop::CUSTOM_NAME_VISIBLE
        | prop::INVISIBLE
        | prop::ON_GROUND
        | prop::SNEAKING
        | prop::SPRINTING
        | prop::NPC_AI
        | prop::NAVIGATING
        | prop::JUMP
        | prop::NPC_LISTED
        | prop::PLAYER_FLYING
        | prop::PLAYER_MAY_FLY
        | prop::PLAYER_SLEEPING_IGNORED
        | prop::PLAYER_TIME_FIXED
        | prop::VISIBLE_BY_DEFAULT
        | prop::READY_TO_SHEAR
        | prop::COLLIDABLE
        | prop::AWARE
        | prop::MOB_PICKUP
        | prop::ARMOR_STAND_TICKS
        | prop::ARMOR_STAND_MOVES
        | prop::MINECART_SLOW_WHEN_EMPTY
        | prop::SAVED => value_tag::BOOL,
        prop::FIRE_TICKS
        | prop::FREEZE_TICKS
        | prop::AIR
        | prop::AGE
        | prop::TICKS_LIVED
        | prop::PORTAL_COOLDOWN
        | prop::NETWORK_ID
        | prop::POSE
        | prop::ITEM_USE_HAND
        | prop::ITEM_USE_REMAINING
        | prop::ITEM_USE_START
        | prop::ITEM_USE_END
        | prop::NO_DAMAGE_TICKS
        | prop::MAX_NO_DAMAGE_TICKS
        | prop::PLAYER_FOOD
        | prop::PLAYER_XP_LEVEL
        | prop::PLAYER_XP_TOTAL
        | prop::PLAYER_GAME_MODE
        | prop::PLAYER_SELECTED_SLOT
        | prop::PLAYER_TIME
        | prop::PLAYER_WEATHER
        | prop::INCENDIARY
        | prop::MAX_AIR
        | prop::MAX_DOMESTICATION
        | prop::PLAYER_SATURATED_REGEN_RATE
        | prop::PLAYER_UNSATURATED_REGEN_RATE
        | prop::PLAYER_STARVATION_RATE => value_tag::INT,
        prop::PLAYER_SPECTATOR_TARGET => value_tag::UUID,
        _ => value_tag::FLOAT,
    }
}

/// A property's value as a tagged value.
#[allow(
    clippy::cast_possible_truncation,
    reason = "integer properties are whole numbers far inside i64"
)]
pub(super) fn tagged(p: u32, v: f64) -> Value {
    let tag = prop_tag(p);
    Value {
        tag,
        i: if tag == value_tag::FLOAT { 0 } else { v as i64 },
        f: v,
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

/// A tagged value as the number properties take, also Infinity or NaN.
#[allow(
    clippy::cast_precision_loss,
    reason = "property values are far inside f64's exact integers"
)]
fn any_number(value: &Value) -> Result<f64> {
    Ok(match value.tag {
        value_tag::BOOL | value_tag::INT => value.i as f64,
        value_tag::FLOAT => value.f,
        _ => return Err(Error::invalid("a property takes a bool or a number")),
    })
}

/// [`any_number`], finite.
fn number(value: &Value) -> Result<f64> {
    let v = any_number(value)?;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(Error::invalid("the value is not finite"))
    }
}

/// The persistent data of entities of a world.
pub(super) trait PersistentData {
    /// The data of an entity; `None` when it has none.
    fn persistent(&self, entity: u128) -> Result<Option<&Compound>>;
    /// The data of an entity to change.
    fn persistent_mut(&mut self, entity: u128) -> Result<&mut Compound>;
}

fn persistent_mut(entities: &mut Entities, entity: u128) -> Result<&mut Compound> {
    let id = entities
        .store
        .by_uuid(entity)
        .ok_or_else(|| Error::not_found("no such entity"))?;
    entities
        .persistent_data_mut(id)
        .ok_or_else(|| Error::not_found("the entity keeps no persistent data"))
}

impl PersistentData for PluginWorld<'_> {
    fn persistent(&self, entity: u128) -> Result<Option<&Compound>> {
        let entities = self.0.entities();
        let id = entities
            .store
            .by_uuid(entity)
            .ok_or_else(|| Error::not_found("no such entity"))?;
        Ok(entities.persistent_data(id))
    }

    fn persistent_mut(&mut self, entity: u128) -> Result<&mut Compound> {
        persistent_mut(self.0.entities_mut(), entity)
    }
}

impl PersistentData for LevelView<'_> {
    fn persistent(&self, entity: u128) -> Result<Option<&Compound>> {
        if let Some((uuid, data)) = &self.entity_data
            && *uuid == entity
        {
            return Ok(Some(&**data).filter(|d| !d.is_empty()));
        }
        let entities = ReadWorld::entities(self).map_err(err)?;
        let id = entities
            .store
            .by_uuid(entity)
            .ok_or_else(|| Error::not_found("no such entity"))?;
        Ok(entities.persistent_data(id))
    }

    fn persistent_mut(&mut self, entity: u128) -> Result<&mut Compound> {
        if self.entity_data.is_none() {
            return persistent_mut(self.event_entities()?, entity);
        }
        match &mut self.entity_data {
            Some((uuid, data)) if *uuid == entity => Ok(&mut **data),
            _ => Err(Error::wrong_owner()),
        }
    }
}

/// The players an entity is shown to, where the world knows them.
pub(super) trait Viewers {
    /// The tracker's `seenBy` of the entity's last update.
    fn viewers_of(&self, entity: u128) -> Result<Vec<u128>>;
}

impl Viewers for PluginWorld<'_> {
    fn viewers_of(&self, entity: u128) -> Result<Vec<u128>> {
        entity_props::viewers(self, entity).map_err(err)
    }
}

impl Viewers for LevelView<'_> {
    fn viewers_of(&self, entity: u128) -> Result<Vec<u128>> {
        let entities = ReadWorld::entities(self).map_err(err)?;
        entity_props::tracked_by(entities, entity).map_err(err)
    }
}

fn location(w: &(impl ReadWorld + Owned), entity: Uuid) -> Result<Location> {
    let l = entity_ops::entity_location(w, entity.to_u128()).map_err(err)?;
    Ok(Location {
        world: w.handle(),
        pos: to_vec3(l.pos),
        yaw: l.yaw,
        pitch: l.pitch,
    })
}

fn near(
    w: &impl ReadWorld,
    center: Vec3,
    radius: f64,
    kind: Key,
    out: &mut dyn FnMut(&Uuid),
) -> Result<()> {
    let center = vec3(center);
    if !valid_pos(center) || !radius.is_finite() || !(0.0..=MAX_RADIUS).contains(&radius) {
        return Err(Error::invalid("the center or radius is out of range"));
    }
    for uuid in entity_ops::entities_near(w.entities()?, center, radius, opt_name(kind)?) {
        out(&Uuid::from_u128(uuid));
    }
    Ok(())
}

fn in_box(
    w: &impl ReadWorld,
    area: Aabb,
    kind: Key,
    out: &mut dyn FnMut(&EntityInfo),
) -> Result<()> {
    let (min, max) = (vec3(area.min), vec3(area.max));
    let side = f64::from(entity_limits::MAX_BOX_SIDE);
    let sides_ok = (0..3).all(|i| max[i] >= min[i] && max[i] - min[i] <= side);
    if !valid_pos(min) || !valid_pos(max) || !sides_ok {
        return Err(Error::invalid("the box is out of range"));
    }
    entity_ops::entities_in_box(w.entities()?, min, max, opt_name(kind)?, &mut |e| {
        out(&info(&e));
    });
    Ok(())
}

fn info(e: &entity_ops::EntityInfo) -> EntityInfo {
    EntityInfo {
        uuid: Uuid::from_u128(e.uuid),
        pos: to_vec3(e.pos),
        yaw: e.yaw,
        pitch: e.pitch,
        kind: type_key(e.kind),
    }
}

/// A query into `out`: the first entities it finds and how many it found.
fn found_into(
    out: &mut [EntityInfo],
    query: impl FnOnce(&mut dyn FnMut(&EntityInfo)) -> Result<()>,
) -> Result<u32> {
    let mut n = 0usize;
    query(&mut |e| {
        if let Some(slot) = out.get_mut(n) {
            *slot = *e;
        }
        n += 1;
    })?;
    u32::try_from(n).map_err(|_| Error::invalid("too many entities"))
}

fn all_into(w: &impl ReadWorld, kind: Key, out: &mut [EntityInfo]) -> Result<u32> {
    let entities = w.entities()?;
    let kind = opt_name(kind)?;
    found_into(out, |f| {
        entity_ops::all_entities(entities, kind, &mut |e| f(&info(&e)));
        Ok(())
    })
}

/// `get` of several properties; one the entity does not have reads as [`value_tag::NONE`].
fn get_many(w: &impl ReadWorld, entity: Uuid, props: &[u32], out: &mut [Value]) -> Result<()> {
    if props.len() != out.len() {
        return Err(Error::invalid("out must hold one value per property"));
    }
    entity_ops::entity_type(w, entity.to_u128()).map_err(err)?;
    for (&p, slot) in props.iter().zip(out.iter_mut()) {
        *slot = get(w, entity, p).unwrap_or(Value {
            tag: value_tag::NONE,
            ..tagged(p, 0.0)
        });
    }
    Ok(())
}

fn get(w: &impl ReadWorld, entity: Uuid, p: u32) -> Result<Value> {
    if p == prop::PLAYER_SPECTATOR_TARGET {
        let uuid = player_props::spectator_target(w, entity.to_u128()).map_err(err)?;
        return Ok(Value {
            tag: value_tag::UUID,
            uuid,
            ..tagged(p, 0.0)
        });
    }
    if let Some(r) = entity_objects::get(w, entity.to_u128(), p) {
        return r.map_err(err);
    }
    if let Some(r) = super::entity_gaps::get(w, entity.to_u128(), p) {
        return r.map_err(err);
    }
    if let Some(r) = super::body_props::get(w, entity.to_u128(), p) {
        return r.map_err(err);
    }
    if let Some(r) = super::combat_props::get(w, entity.to_u128(), p) {
        return r.map_err(err);
    }
    if let Some(r) = super::mob_state_props::get(w, entity.to_u128(), p) {
        return r.map_err(err);
    }
    if let Some(r) = super::object_state_props::get(w, entity.to_u128(), p) {
        return r.map_err(err);
    }
    if let Some(r) = super::mob_more_props::get(w, entity.to_u128(), p) {
        return r.map_err(err);
    }
    let v = if player_prop(p) {
        player_props::player_get(w, entity.to_u128(), p)
    } else {
        entity_props::entity_get(w, entity.to_u128(), p)
    }
    .map_err(err)?;
    Ok(tagged(p, v))
}

fn data(
    w: &impl PersistentData,
    entity: Uuid,
    k: &str,
    out: &mut dyn FnMut(&DataValue),
) -> Result<()> {
    let k = persistent::key(k)?;
    let tag = w
        .persistent(entity.to_u128())?
        .and_then(|d| d.get(&k))
        .ok_or_else(|| Error::not_found("no value under the key"))?;
    persistent::deliver(tag, out);
    Ok(())
}

fn data_keys(w: &impl PersistentData, entity: Uuid, out: &mut dyn FnMut(&Str)) -> Result<()> {
    if let Some(d) = w.persistent(entity.to_u128())? {
        for (k, _) in d.iter() {
            out(&Str::new(k));
        }
    }
    Ok(())
}

fn set_data(w: &mut impl PersistentData, entity: Uuid, k: &str, value: &DataValue) -> Result<()> {
    let k = persistent::key(k)?;
    let tag = persistent::to_tag(value)?;
    let data = w.persistent_mut(entity.to_u128())?;
    if data.get(&k).is_none() && data.len() >= data_limits::MAX_KEYS as usize {
        return Err(Error::new(
            hybrid_abi::status::LIMIT,
            "too many persistent data keys",
        ));
    }
    data.insert(k, tag);
    Ok(())
}

fn remove_data(w: &mut impl PersistentData, entity: Uuid, k: &str) -> Result<()> {
    let k = persistent::key(k)?;
    w.persistent_mut(entity.to_u128())?.remove(&k);
    Ok(())
}

fn modifiers(
    w: &impl ReadWorld,
    entity: Uuid,
    attribute: Key,
    out: &mut dyn FnMut(&AttributeModifier),
) -> Result<()> {
    let name = keys::require(attribute)?;
    entity_props::modifiers(w, entity.to_u128(), name, &mut |id, amount, operation| {
        out(&AttributeModifier {
            id: Str::new(id),
            amount,
            operation,
        });
    })
    .map_err(err)
}

/// The read functions, the same for a lent world and a read-only view.
macro_rules! entities_read {
    ($ty:ty) => {
        impl EntitiesRead for $ty {
            fn location(&self, entity: Uuid) -> Result<Location> {
                location(self, entity)
            }

            fn velocity(&self, entity: Uuid) -> Result<Vec3> {
                entity_ops::entity_velocity(self, entity.to_u128())
                    .map(to_vec3)
                    .map_err(err)
            }

            fn kind(&self, entity: Uuid) -> Result<Key> {
                let name = entity_ops::entity_type(self, entity.to_u128()).map_err(err)?;
                keys::intern(&name)
            }

            fn near(
                &self,
                _world: WorldHandle,
                center: Vec3,
                radius: f64,
                kind: Key,
                out: &mut dyn FnMut(&Uuid),
            ) -> Result<()> {
                near(self, center, radius, kind, out)
            }

            fn in_box(
                &self,
                _world: WorldHandle,
                area: Aabb,
                kind: Key,
                out: &mut dyn FnMut(&EntityInfo),
            ) -> Result<()> {
                in_box(self, area, kind, out)
            }

            fn in_box_into(
                &self,
                _world: WorldHandle,
                area: Aabb,
                kind: Key,
                out: &mut [EntityInfo],
            ) -> Result<u32> {
                found_into(out, |f| in_box(self, area, kind, f))
            }

            fn all_into(
                &self,
                _world: WorldHandle,
                kind: Key,
                out: &mut [EntityInfo],
            ) -> Result<u32> {
                all_into(self, kind, out)
            }

            fn get(&self, entity: Uuid, p: u32) -> Result<Value> {
                get(self, entity, p)
            }

            fn name(&self, entity: Uuid) -> Result<String> {
                entity_props::entity_name(self, entity.to_u128())
                    .map_err(err)?
                    .ok_or_else(|| Error::not_found("the entity has no custom name"))
            }

            fn passengers(&self, entity: Uuid, out: &mut dyn FnMut(&Uuid)) -> Result<()> {
                for p in entity_props::passengers(self, entity.to_u128()).map_err(err)? {
                    out(&Uuid::from_u128(p));
                }
                Ok(())
            }

            fn vehicle(&self, entity: Uuid) -> Result<Uuid> {
                entity_props::vehicle(self, entity.to_u128())
                    .map_err(err)?
                    .map(Uuid::from_u128)
                    .ok_or_else(|| Error::not_found("the entity rides nothing"))
            }

            fn attribute(&self, entity: Uuid, attribute: Key) -> Result<AttributeValue> {
                let name = keys::require(attribute)?;
                let (base, value) =
                    entity_props::attribute(self, entity.to_u128(), name).map_err(err)?;
                Ok(AttributeValue { base, value })
            }

            fn modifiers(
                &self,
                entity: Uuid,
                attribute: Key,
                out: &mut dyn FnMut(&AttributeModifier),
            ) -> Result<()> {
                modifiers(self, entity, attribute, out)
            }

            fn nbt(&self, entity: Uuid) -> Result<String> {
                let c = entity_ops::entity_nbt(self, entity.to_u128()).map_err(err)?;
                Ok(hybrid_nbt::snbt::to_string(&Tag::Compound(c)))
            }

            fn nbt_bytes(&self, entity: Uuid) -> Result<Vec<u8>> {
                let c = entity_ops::entity_nbt(self, entity.to_u128()).map_err(err)?;
                super::items::named_nbt(&c)
            }

            fn get_many(&self, entity: Uuid, props: &[u32], out: &mut [Value]) -> Result<()> {
                get_many(self, entity, props, out)
            }

            fn data(&self, entity: Uuid, k: &str, out: &mut dyn FnMut(&DataValue)) -> Result<()> {
                data(self, entity, k, out)
            }

            fn data_keys(&self, entity: Uuid, out: &mut dyn FnMut(&Str)) -> Result<()> {
                data_keys(self, entity, out)
            }

            fn viewers(&self, entity: Uuid, out: &mut dyn FnMut(&Uuid)) -> Result<()> {
                for v in self.viewers_of(entity.to_u128())? {
                    out(&Uuid::from_u128(v));
                }
                Ok(())
            }
        }
    };
}

entities_read!(PluginWorld<'_>);
entities_read!(LevelView<'_>);

/// The yaw and pitch of a spawn as the `Rotation` of its data, unless the data has one.
/// Whether a spawn brings entity data beyond its UUID and rotation (a copy, a snapshot, summon
/// data): Vanilla's `/summon` finalizes only a mob summoned without data, and Paper spawns a
/// copy or snapshot without `finalizeSpawn`.
fn carries_data(nbt: &Compound) -> bool {
    nbt.iter()
        .any(|(key, _)| key != "UUID" && key != "Rotation")
}

fn with_rotation(mut nbt: Compound, yaw: f32, pitch: f32) -> Result<Compound> {
    if !yaw.is_finite() || !pitch.is_finite() {
        return Err(Error::invalid("the rotation is not finite"));
    }
    if (yaw != 0.0 || pitch != 0.0) && nbt.get("Rotation").is_none() {
        nbt.insert(
            "Rotation",
            Tag::List(List(vec![Tag::Float(yaw), Tag::Float(pitch)])),
        );
    }
    Ok(nbt)
}

fn spawn_data(spec: &SpawnSpec) -> Result<(&'static str, [f64; 3], Compound)> {
    if (spec.size as usize) < size_of::<SpawnSpec>() {
        return Err(Error::invalid("the spawn spec is too small"));
    }
    let kind = keys::require(spec.kind)?;
    let pos = vec3(spec.pos);
    if !valid_pos(pos) {
        return Err(Error::invalid("the position is out of range"));
    }
    // SAFETY: the plugin's string is valid for the call.
    let text = unsafe { str_of(spec.nbt) }?;
    let nbt = with_rotation(parse_snbt(text)?, spec.yaw, spec.pitch)?;
    Ok((kind, pos, nbt))
}

fn drop_data(spec: &SpawnSpec) -> Result<([f64; 3], Compound)> {
    let (kind, pos, nbt) = spawn_data(spec)?;
    if kind != names::entity_type::ITEM || nbt.get("Passengers").is_some() {
        return Err(Error::invalid("a drop must be a single item entity"));
    }
    Ok((pos, nbt))
}

fn effect_instance(effect: &EffectSpec) -> Result<hybrid_game::effect::EffectInstance> {
    if (effect.size as usize) < size_of::<EffectSpec>()
        || effect.duration_ticks < -1
        || !(0..=255).contains(&effect.amplifier)
        || effect.flags > 7
    {
        return Err(Error::invalid("the effect spec is out of range"));
    }
    let name = keys::require(effect.effect)?;
    entity_ops::effect_instance(name, effect.duration_ticks, effect.amplifier, effect.flags)
        .map_err(err)
}

/// A plugin's velocity, at most [`MAX_VELOCITY`] per axis.
fn checked_velocity(velocity: Vec3) -> Result<[f64; 3]> {
    let v = vec3(velocity);
    if v.iter().any(|c| !c.is_finite() || c.abs() > MAX_VELOCITY) {
        return Err(Error::invalid(
            "a velocity is above 10 blocks per tick per axis",
        ));
    }
    Ok(v)
}

/// The packet's relative bits of `teleport_with`'s `flags`, and whether a rider stays on its
/// vehicle.
fn teleport_bits(flags: u32) -> Result<(i32, bool)> {
    use hybrid_abi::entities::teleport_flag::VEHICLE;
    Ok((teleport_relatives(flags & !VEHICLE)?, flags & VEHICLE != 0))
}

/// The packet's relative bits of a teleport's `flags`, whose values they are.
pub fn teleport_relatives(flags: u32) -> Result<i32> {
    use hybrid_abi::entities::teleport_flag as f;
    const ALL: u32 = f::POSITION_X
        | f::POSITION_Y
        | f::POSITION_Z
        | f::VELOCITY_X
        | f::VELOCITY_Y
        | f::VELOCITY_Z
        | f::VELOCITY_ROTATION;
    i32::try_from(flags)
        .ok()
        .filter(|_| flags & !ALL == 0)
        .ok_or_else(|| Error::invalid("unknown teleport flags"))
}

impl EntitiesWrite for PluginWorld<'_> {
    fn teleport(&mut self, entity: Uuid, to: &Location) -> Result<()> {
        self.teleport_with(entity, to, 0)
    }

    fn teleport_with(&mut self, entity: Uuid, to: &Location, flags: u32) -> Result<()> {
        let bits = teleport_bits(flags)?;
        let pos = vec3(to.pos);
        if !valid_pos(pos) || !to.yaw.is_finite() || !to.pitch.is_finite() {
            return Err(Error::invalid("the location is out of range"));
        }
        let to = HostLocation {
            world: to.world.index,
            pos,
            yaw: to.yaw,
            pitch: to.pitch,
        };
        entity_ops::teleport(self, entity.to_u128(), to, bits).map_err(err)
    }

    fn set_velocity(&mut self, entity: Uuid, velocity: Vec3) -> Result<()> {
        let v = checked_velocity(velocity)?;
        entity_ops::set_velocity(self, entity.to_u128(), v).map_err(err)
    }

    fn spawn(&mut self, _world: WorldHandle, spec: &SpawnSpec) -> Result<Uuid> {
        let (kind, pos, nbt) = spawn_data(spec)?;
        entity_ops::spawn_entity(self, kind, pos, &nbt, !carries_data(&nbt))
            .map(Uuid::from_u128)
            .map_err(err)
    }

    fn prepare_mob(&mut self, world: WorldHandle, kind: Key, pos: Vec3) -> Result<u64> {
        super::prepared::prepare(self, world, keys::require(kind)?, vec3(pos))
    }

    fn spawn_prepared(&mut self, world: WorldHandle, draft: u64, spec: &SpawnSpec) -> Result<Uuid> {
        let (kind, pos, nbt) = spawn_data(spec)?;
        super::prepared::spawn(self, world, draft, kind, pos, nbt)
    }

    fn drop_slot(
        &mut self,
        player: Uuid,
        slot: u32,
        expected: hybrid_abi::ItemStack,
        count: u32,
        spec: &SpawnSpec,
    ) -> Result<Uuid> {
        let (pos, nbt) = drop_data(spec)?;
        let expected = self.1.plugin().item_stacks.get(expected)?;
        super::slot_moves::drop_slot(self, player.to_u128(), slot, &expected, count, pos, &nbt)
            .map(Uuid::from_u128)
    }

    fn remove(&mut self, entity: Uuid) -> Result<()> {
        entity_props::remove(self, entity.to_u128()).map_err(err)
    }

    fn set(&mut self, entity: Uuid, p: u32, value: &Value) -> Result<()> {
        if let Some(r) =
            super::stored_writes::set(self.0.entities_mut(), entity.to_u128(), p, value)
        {
            return r;
        }
        if let Some(r) = super::entity_gaps::set(self, entity.to_u128(), p, value) {
            return r.map_err(err);
        }
        if let Some(r) = super::mob_state_props::set(self, entity.to_u128(), p, value) {
            return r.map_err(err);
        }
        // Paper's setLastDamage keeps any value, Infinity and NaN included.
        let v = if p == prop::LAST_DAMAGE {
            any_number(value)?
        } else {
            number(value)?
        };
        if player_prop(p) {
            player_props::player_set(self, entity.to_u128(), p, v)
        } else {
            entity_props::entity_set(self, entity.to_u128(), p, v)
        }
        .map_err(err)
    }

    fn set_name(&mut self, entity: Uuid, name: Text<'_>) -> Result<()> {
        let name = (!name.as_str().is_empty()).then_some(name);
        entity_props::set_entity_name(self, entity.to_u128(), name).map_err(err)
    }

    fn mount(&mut self, entity: Uuid, vehicle: Uuid) -> Result<()> {
        entity_props::mount(self, entity.to_u128(), vehicle.to_u128()).map_err(err)
    }

    fn dismount(&mut self, entity: Uuid) -> Result<()> {
        entity_props::dismount(self, entity.to_u128()).map_err(err)
    }

    fn set_attribute_base(&mut self, entity: Uuid, attribute: Key, base: f64) -> Result<()> {
        let name = keys::require(attribute)?;
        entity_props::set_attribute_base(self.0.entities_mut(), entity.to_u128(), name, base)
            .map_err(err)
    }

    fn touch_attribute(&mut self, entity: Uuid, attribute: Key) -> Result<()> {
        let name = keys::require(attribute)?;
        entity_props::touch_attribute(self.0.entities_mut(), entity.to_u128(), name).map_err(err)
    }

    fn add_modifier(
        &mut self,
        entity: Uuid,
        attribute: Key,
        modifier: &AttributeModifier,
    ) -> Result<()> {
        let name = keys::require(attribute)?;
        let (id, change) = modifier_change(modifier)?;
        entity_props::attribute_modifier(
            self.0.entities_mut(),
            entity.to_u128(),
            name,
            &id,
            Some(change),
        )
        .map_err(err)
    }

    fn act(&mut self, entity: Uuid, spec: &ActionSpec) -> Result<Value> {
        // Records of plugins built before 2.11 end before `data`.
        if (spec.size as usize) < std::mem::offset_of!(ActionSpec, data) {
            return Err(Error::invalid("the action spec is too small"));
        }
        if let Some(r) = entity_objects::act(self, entity.to_u128(), spec) {
            return r.map_err(err);
        }
        if let Some(r) = super::combat_props::act(self, entity.to_u128(), spec) {
            return r.map_err(err);
        }
        if let Some(r) = super::mob_state_props::act(self, entity.to_u128(), spec) {
            return r.map_err(err);
        }
        if let Some(r) = super::mob_more_props::act(self, entity.to_u128(), spec) {
            return r.map_err(err);
        }
        if let Some(r) = super::entity_gap_acts::act(self, entity.to_u128(), spec) {
            return r.map_err(err);
        }
        if let Some(r) = super::projectile_acts::act(self, entity.to_u128(), spec) {
            return r.map_err(err);
        }
        if spec.action == hybrid_abi::entities::entity_action::COLLIDABLE_EXEMPT {
            return super::paper_props::exempt(self, entity.to_u128(), spec).map_err(err);
        }
        entity_actions::act(self, entity.to_u128(), spec).map_err(err)
    }

    fn damage(&mut self, entity: Uuid, amount: f32, source: &DamageSpec) -> Result<bool> {
        super::hurt_props::damage(self, entity.to_u128(), amount, source)
    }

    fn act_text(&mut self, entity: Uuid, spec: &ActionSpec) -> Result<String> {
        if (spec.size as usize) < std::mem::offset_of!(ActionSpec, data) {
            return Err(Error::invalid("the action spec is too small"));
        }
        if let Some(r) = super::mob_more_props::act_text(self, entity.to_u128(), spec) {
            return r.map_err(err);
        }
        super::combat_props::act_text(self, entity.to_u128(), spec)
            .unwrap_or(Err(hybrid_abi::status::INVALID_ARGUMENT))
            .map_err(err)
    }

    fn register_attribute(&mut self, entity: Uuid, attribute: Key) -> Result<bool> {
        let name = keys::require(attribute)?;
        entity_props::register_attribute(self, entity.to_u128(), name).map_err(err)?;
        Ok(true)
    }

    fn remove_modifier(&mut self, entity: Uuid, attribute: Key, id: &str) -> Result<()> {
        let name = keys::require(attribute)?;
        let id = persistent::key(id)?;
        entity_props::attribute_modifier(self.0.entities_mut(), entity.to_u128(), name, &id, None)
            .map_err(err)
    }

    fn add_effect(&mut self, entity: Uuid, effect: &EffectSpec) -> Result<()> {
        let instance = effect_instance(effect)?;
        let data = crate::game_data_of(self);
        let level = self.0.level_mut();
        let id = entity_ops::effect_target(
            &level.entities,
            data.as_deref(),
            entity.to_u128(),
            &instance,
        )
        .map_err(err)?;
        hybrid_game::effect::add_in_level(data.as_deref(), level, id, instance)
            .then_some(())
            .ok_or_else(|| err(hybrid_abi::status::ERROR))
    }

    fn remove_effect(&mut self, entity: Uuid, effect: Key) -> Result<()> {
        let entities = self.0.entities_mut();
        let id = player_props::any_entity(entities, entity.to_u128()).map_err(err)?;
        let effects = entities
            .effects_mut(id)
            .ok_or_else(|| err(hybrid_abi::status::INVALID_ARGUMENT))?;
        entity_ops::remove_effect(effects, opt_name(effect)?).map_err(err)
    }

    fn merge_nbt(&mut self, entity: Uuid, snbt: &str) -> Result<()> {
        let nbt = parse_snbt(snbt)?;
        entity_ops::merge_entity_nbt(self, entity.to_u128(), &nbt).map_err(err)
    }

    fn merge_nbt_bytes(&mut self, entity: Uuid, nbt: &[u8]) -> Result<()> {
        let nbt = super::items::read_nbt(nbt)?;
        entity_ops::merge_entity_nbt(self, entity.to_u128(), &nbt).map_err(err)
    }

    fn load_nbt_bytes(&mut self, entity: Uuid, nbt: &[u8]) -> Result<()> {
        let nbt = super::items::read_nbt(nbt)?;
        let (seeds, data) = (crate::seeds_of(&*self), crate::game_data_of(&*self));
        let entities = self.0.entities_mut();
        entity_ops::load_entity_nbt(&seeds, data.as_deref(), entities, entity.to_u128(), &nbt)
            .map_err(err)
    }

    fn set_data(&mut self, entity: Uuid, k: &str, value: &DataValue) -> Result<()> {
        set_data(self, entity, k, value)
    }

    fn remove_data(&mut self, entity: Uuid, k: &str) -> Result<()> {
        remove_data(self, entity, k)
    }
}

fn spawn_in_play(
    level: &mut hybrid_game::level::Level,
    kind: hybrid_data::entity::EntityTypeId,
    [x, y, z]: [f64; 3],
    nbt: &Compound,
) -> Result<u128> {
    let pos = hybrid_base::Vec3::new(x, y, z);
    if !level.is_loaded(hybrid_base::BlockPos::containing(x, y, z)) {
        return Err(Error::not_found("the spawn chunk is not loaded"));
    }
    hybrid_command_exec::execute::summon_in_level(level, kind, pos, nbt)
        .ok_or_else(|| Error::invalid("the spawn was refused"))
}

fn modifier_change(
    modifier: &AttributeModifier,
) -> Result<(String, (f64, hybrid_game::effect::Operation))> {
    use hybrid_abi::entities::attribute_op;
    use hybrid_game::effect::Operation;
    let operation = match modifier.operation {
        attribute_op::ADD_VALUE => Operation::AddValue,
        attribute_op::ADD_MULTIPLIED_BASE => Operation::AddMultipliedBase,
        attribute_op::ADD_MULTIPLIED_TOTAL => Operation::AddMultipliedTotal,
        _ => return Err(Error::invalid("the operation is invalid")),
    };
    if !modifier.amount.is_finite() {
        return Err(Error::invalid("the amount is invalid"));
    }
    // SAFETY: the plugin's string is valid for the call.
    let id = persistent::key(unsafe { str_of(modifier.id) }?)?;
    Ok((id, (modifier.amount, operation)))
}

impl EntitiesWrite for LevelView<'_> {
    fn remove(&mut self, entity: Uuid) -> Result<()> {
        if let Some((entities, id)) = self.waiting_item(entity) {
            entities.despawn_unspawned(id);
            return Ok(());
        }
        let level = self.world.level;
        let entities = self
            .lent_entities
            .as_deref_mut()
            .ok_or_else(Error::wrong_owner)?;
        entity_ops::remove_in_event(entities, level, entity.to_u128()).map_err(err)
    }

    fn set_name(&mut self, entity: Uuid, name: Text<'_>) -> Result<()> {
        let name = (!name.as_str().is_empty()).then_some(name);
        let (entities, id) = self.waiting_item(entity).ok_or_else(Error::wrong_owner)?;
        entity_props::set_name_of(entities, id, name).map_err(err)
    }

    fn set_velocity(&mut self, entity: Uuid, velocity: Vec3) -> Result<()> {
        let v = checked_velocity(velocity)?;
        entity_ops::set_entity_velocity(self.event_entities()?, entity.to_u128(), v).map_err(err)
    }

    fn set_attribute_base(&mut self, entity: Uuid, attribute: Key, base: f64) -> Result<()> {
        entity_props::write_lent_attribute(
            self,
            entity.to_u128(),
            keys::require(attribute)?,
            AttributeWrite::Base(base),
        )
    }

    fn remove_effect(&mut self, entity: Uuid, effect: Key) -> Result<()> {
        let uuid = entity.to_u128();
        let effects = if self.lent_play(uuid).is_some() {
            &mut self
                .acting_player(uuid)?
                .survival_mut()
                .ok_or_else(Error::wrong_owner)?
                .effects
        } else {
            let entities = self.event_entities()?;
            let id = player_props::any_entity(entities, uuid).map_err(err)?;
            entities
                .effects_mut(id)
                .ok_or_else(|| err(hybrid_abi::status::INVALID_ARGUMENT))?
        };
        entity_ops::remove_effect(effects, opt_name(effect)?).map_err(err)
    }

    fn touch_attribute(&mut self, entity: Uuid, attribute: Key) -> Result<()> {
        entity_props::write_lent_attribute(
            self,
            entity.to_u128(),
            keys::require(attribute)?,
            AttributeWrite::Touch,
        )
    }

    fn add_modifier(
        &mut self,
        entity: Uuid,
        attribute: Key,
        modifier: &AttributeModifier,
    ) -> Result<()> {
        let name = keys::require(attribute)?;
        let (id, change) = modifier_change(modifier)?;
        entity_props::write_lent_attribute(
            self,
            entity.to_u128(),
            name,
            AttributeWrite::Modifier(&id, Some(change)),
        )
    }

    fn remove_modifier(&mut self, entity: Uuid, attribute: Key, id: &str) -> Result<()> {
        let name = keys::require(attribute)?;
        let id = persistent::key(id)?;
        entity_props::write_lent_attribute(
            self,
            entity.to_u128(),
            name,
            AttributeWrite::Modifier(&id, None),
        )
    }

    fn spawn(&mut self, _world: WorldHandle, spec: &SpawnSpec) -> Result<Uuid> {
        use hybrid_data::entity::ids;
        let (kind, pos, nbt) = spawn_data(spec)?;
        let kind = match kind {
            names::entity_type::ITEM => ids::ITEM,
            names::entity_type::ARMOR_STAND => ids::ARMOR_STAND,
            _ => return Err(err(hybrid_abi::status::WRONG_OWNER)),
        };
        let level = self.event_level()?;
        spawn_in_play(level, kind, pos, &nbt).map(Uuid::from_u128)
    }

    fn drop_slot(
        &mut self,
        player: Uuid,
        slot: u32,
        expected: hybrid_abi::ItemStack,
        count: u32,
        spec: &SpawnSpec,
    ) -> Result<Uuid> {
        let (pos, nbt) = drop_data(spec)?;
        let stacks = self.stacks;
        let expected = stacks.get(expected)?;
        let (level, inventory) = self
            .play_mut()
            .filter(|play| {
                play.world()
                    .player
                    .is_some_and(|(uuid, _)| uuid == player.to_u128())
            })
            .and_then(|play| play.level_and_inventory())
            .ok_or_else(|| err(hybrid_abi::status::WRONG_OWNER))?;
        let slot = inventory
            .get_mut(slot as usize)
            .ok_or_else(|| Error::invalid("invalid player slot"))?;
        let drop = super::slot_moves::SlotDrop::prepare(slot.clone(), &expected, count, &nbt)?;
        let uuid = spawn_in_play(level, hybrid_data::entity::ids::ITEM, pos, &nbt)?;
        drop.commit(level, uuid, |_, source, rest| {
            if slot != source {
                return false;
            }
            *slot = rest;
            true
        })
        .map(Uuid::from_u128)
    }

    fn set(&mut self, entity: Uuid, p: u32, value: &Value) -> Result<()> {
        let uuid = entity.to_u128();
        if p == prop::PLAYER_SPECTATOR_TARGET {
            let entities = self.event_entities()?;
            return player_props::set_spectator_target(entities, uuid, value).map_err(err);
        }
        if super::paper_props::ours(p) {
            let entities = self.event_entities()?;
            let id = player_props::any_entity(entities, uuid).map_err(err)?;
            return super::paper_props::set_in(entities, id, p, number(value)?).map_err(err);
        }
        if p == prop::GLOWING {
            let on = player_props::whole(number(value)?, 0..=1).map_err(err)? == 1;
            let glowing = self.lent_attributes(uuid).map(|a| {
                a.survival
                    .effects
                    .has(hybrid_game::effect::MobEffect::GLOWING)
            });
            let entities = self.event_entities()?;
            let id = player_props::any_entity(entities, uuid).map_err(err)?;
            if let Some(effect) = glowing {
                return entity_props::set_lent_glowing(entities, id, on, effect).map_err(err);
            }
            return entity_props::set_glowing(entities, id, on).map_err(err);
        }
        // A mode change needs the whole world in entity callbacks. Its flight reset and
        // later plugin changes belong to one ordered stream, even with live player data.
        if matches!(
            p,
            prop::PLAYER_GAME_MODE | prop::PLAYER_MAY_FLY | prop::PLAYER_FLYING
        ) && self.behind.is_some_and(|behind| {
            use hybrid_plugin_host::api::write_behind::Aspect;
            [
                prop::PLAYER_GAME_MODE,
                prop::PLAYER_MAY_FLY,
                prop::PLAYER_FLYING,
            ]
            .into_iter()
            .any(|key| behind.changed(&Aspect::Prop(uuid, key)))
        }) {
            return Err(Error::wrong_owner());
        }
        if self.lent_play(uuid).is_none() {
            let entities = self.event_entities()?;
            let id = player_props::any_entity(entities, uuid).map_err(err)?;
            // The players are out of the level while one of them acts, and what needs the whole
            // world (a player's view distance, a piglin's dance) is not lent: such writes wait
            // for the world's next apply point.
            if entities.player_row(id).is_some() && entities.player(id).is_none() {
                return Err(Error::wrong_owner());
            }
            if entities.player_row(id).is_none()
                && matches!(p, prop::YAW | prop::PITCH | prop::HEAD_YAW | prop::BODY_YAW)
            {
                return super::npcs::set_rotation(entities, id, p, number(value)?).map_err(err);
            }
            // What only the entity store holds is written as outside events (`setMemory(..., null)`
            // of a mob a player clicks).
            if let Some(r) = super::stored_writes::set(entities, uuid, p, value) {
                return r;
            }
            if super::stored_writes::needs_world(p) {
                return Err(Error::wrong_owner());
            }
            let value = number(value)?;
            if entities.player(id).is_some() {
                // A player that is not acting (its quit event): what its own data holds is set
                // live and saved with it; the rest needs its whole world.
                if !player_props::live_player_key(p) {
                    return Err(Error::wrong_owner());
                }
                return player_props::set_live_player(entities, id, p, value).map_err(err);
            }
            if entities.mob(id).is_none() || (p == prop::HEALTH && value == 0.0) {
                return Err(Error::wrong_owner());
            }
            let on = matches!(p, prop::NO_AI | prop::SILENT | prop::PERSISTENT)
                && player_props::whole(value, 0..=1).map_err(err)? == 1;
            return entity_props::set_live_mob(entities, id, p, value, on).map_err(err);
        }
        if matches!(p, prop::PLAYER_MAY_FLY | prop::PLAYER_FLYING) {
            return player_props::set_acting_flight(self, uuid, p, number(value)?).map_err(err);
        }
        if p == prop::PLAYER_GAME_MODE {
            return player_props::set_acting_game_mode(self, uuid, number(value)?).map_err(err);
        }
        // The acting player's own numbers apply at once; the rest of its data is out of reach
        // while its packets are handled and waits for the world's next apply point.
        if !player_props::survival_key(p) {
            return Err(Error::wrong_owner());
        }
        let play = self.acting_player(uuid)?;
        let survival = play
            .survival_mut()
            .ok_or_else(|| err(hybrid_abi::status::WRONG_OWNER))?;
        if player_props::set_survival(survival, p, number(value)?).map_err(err)?
            && let Some(level) = play.level_mut()
            && let Some(id) = level.entities.player_by_uuid(uuid)
            && let Some(mut entity) = level.entities.store.get_mut(id)
        {
            entity.mark_data_dirty();
        }
        Ok(())
    }

    fn merge_nbt(&mut self, entity: Uuid, snbt: &str) -> Result<()> {
        self.merge_event_nbt(entity, &parse_snbt(snbt)?)
    }

    fn merge_nbt_bytes(&mut self, entity: Uuid, nbt: &[u8]) -> Result<()> {
        self.merge_event_nbt(entity, &super::items::read_nbt(nbt)?)
    }

    fn load_nbt_bytes(&mut self, entity: Uuid, nbt: &[u8]) -> Result<()> {
        let nbt = super::items::read_nbt(nbt)?;
        let (seeds, data) = (crate::seeds_of(&*self), crate::game_data_of(&*self));
        let entities = self.event_entities()?;
        entity_ops::load_entity_nbt(&seeds, data.as_deref(), entities, entity.to_u128(), &nbt)
            .map_err(err)
    }

    fn set_data(&mut self, entity: Uuid, k: &str, value: &DataValue) -> Result<()> {
        set_data(self, entity, k, value)
    }

    fn remove_data(&mut self, entity: Uuid, k: &str) -> Result<()> {
        remove_data(self, entity, k)
    }

    fn teleport(&mut self, entity: Uuid, to: &Location) -> Result<()> {
        self.teleport_with(entity, to, 0)
    }

    fn teleport_with(&mut self, entity: Uuid, to: &Location, flags: u32) -> Result<()> {
        let (relatives, keep_vehicle) = teleport_bits(flags)?;
        let pos = vec3(to.pos);
        if !valid_pos(pos)
            || !to.yaw.is_finite()
            || !to.pitch.is_finite()
            || !hybrid_command_exec::exec::in_spawnable_bounds(hybrid_base::Vec3::new(
                pos[0], pos[1], pos[2],
            ))
        {
            return Err(Error::invalid("the location is out of range"));
        }
        if to.world.index != self.id || to.world.generation != self.generation {
            return Err(Error::wrong_owner());
        }
        let uuid = entity.to_u128();
        if self.lent_play(uuid).is_none() {
            // A packet or peer callback has a live level. A step handover (damage)
            // must instead defer the complete teleport to the world owner.
            let live = self.peers.is_some() || self.play.is_some();
            let level = self.event_level()?;
            if live
                && let Some(id) = level.entities.store.by_uuid(uuid)
                && level.entities.mob(id).is_some()
                && !level.entities.unadded.contains(&id)
                // A rider may temporarily be out of the level: defer the whole stack.
                && level.entities.passengers_of(id).is_empty()
                && level.entities.vehicle_of(id).is_none()
            {
                return hybrid_command_exec::exec::teleport_entity(
                    level,
                    id,
                    hybrid_base::Vec3::new(pos[0], pos[1], pos[2]),
                    to.yaw,
                    to.pitch,
                    relatives,
                    keep_vehicle,
                )
                .then_some(())
                .ok_or_else(|| err(hybrid_abi::status::ERROR));
            }
            let id = level
                .entities
                .player_by_uuid(uuid)
                .ok_or_else(Error::wrong_owner)?;
            return hybrid_command_exec::exec::teleport_local_player(
                level,
                id,
                hybrid_base::Vec3::new(pos[0], pos[1], pos[2]),
                to.yaw,
                to.pitch,
                relatives,
                keep_vehicle,
            )
            .then_some(())
            .ok_or_else(|| err(hybrid_abi::status::ERROR));
        }
        // The acting player's own movement takes no flags: with some, the teleport waits. So
        // does one out of a vehicle in a menu's event, which has to leave it first.
        let rides = self.play.is_none()
            && ReadWorld::entities(self).is_ok_and(|entities| {
                let id = entities.player_by_uuid(uuid);
                id.is_some_and(|id| entities.vehicle_of(id).is_some())
            });
        if relatives != 0 || rides {
            return Err(Error::wrong_owner());
        }
        self.acting_player(uuid)?
            .teleport(hybrid_game::hooks::Place {
                world: None,
                pos,
                yaw: to.yaw,
                pitch: to.pitch,
            })
            .then_some(())
            .ok_or_else(|| err(hybrid_abi::status::ERROR))
    }

    fn add_effect(&mut self, entity: Uuid, effect: &EffectSpec) -> Result<()> {
        let instance = effect_instance(effect)?;
        let data = crate::game_data_of(self);
        let uuid = entity.to_u128();
        if self.lent_play(uuid).is_none() {
            let entities = self.event_entities()?;
            let id = entity_ops::effect_target(entities, data.as_deref(), uuid, &instance)
                .map_err(err)?;
            return hybrid_game::effect::add_queued_by_plugin(
                data.as_deref(),
                entities,
                id,
                instance,
            )
            .then_some(())
            .ok_or_else(|| err(hybrid_abi::status::ERROR));
        }
        if !hybrid_game::effect::can_be_affected(
            data.as_deref(),
            hybrid_data::entity::ids::PLAYER,
            instance.effect,
        ) {
            return Err(Error::invalid("the player cannot receive this effect"));
        }
        self.acting_player(uuid)?
            .add_effect(instance)
            .ok_or_else(Error::wrong_owner)?
            .then_some(())
            .ok_or_else(|| err(hybrid_abi::status::ERROR))
    }
}

#[test]
fn spawn_event_lends_persistent_data_only_for_the_new_entity() {
    use hybrid_game::entities::PERSISTENT_DATA;
    use hybrid_game::hooks::{Event, EventKind, GameHooks, HookWorld, codes::spawn_reason};

    struct Listener;
    impl GameHooks for Listener {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::EntitySpawn
        }

        fn event_spawn(&self, world: HookWorld<'_>, event: &mut Event, data: &mut Compound) {
            let stacks = crate::items::Stacks::default();
            let uuid = event.entity;
            let mut view = LevelView::new(world, 0, 0, &stacks).with_entity_data(uuid, data);
            assert!(
                view.owns(&hybrid_plugin_host::api::Subject::Entity(Uuid::from_u128(
                    uuid
                )))
            );
            assert_eq!(view.persistent_mut(1), Err(Error::wrong_owner()));
            let values = view.persistent_mut(uuid).expect("spawn data");
            assert_eq!(values.remove("test:old"), Some(Tag::Int(7)));
            values.insert("test:origin", Tag::Long(42));
            let expected = Compound::new().with("test:origin", Tag::Long(42));
            assert_eq!(view.persistent(uuid), Ok(Some(&expected)));
            let nbt = entity_ops::entity_nbt(&view, uuid).expect("live NBT");
            assert_eq!(nbt.get(PERSISTENT_DATA), Some(&Tag::Compound(expected)));
            event.cancelled = uuid == 3;
        }
    }

    let mut level = crate::test_level::flat_level();
    let pig = |uuid| {
        parse_snbt(&format!(
            r#"{{id:"{}",Pos:[0.5d,-59.0d,0.5d],BukkitValues:{{"test:old":7}}}}"#,
            names::entity_type::PIG
        ))
        .expect("pig")
        .with("UUID", Tag::uuid(uuid))
    };
    assert!(level.load_entity(pig(1)));
    level.set_hooks(std::sync::Arc::new(Listener));
    let reason = spawn_reason::NATURAL;
    let id = level.add_fresh_entity(pig(2), 0, reason).expect("spawn");
    let saved = level.save_entity(id).expect("saved pig");
    assert_eq!(
        saved.get(PERSISTENT_DATA),
        Some(&Tag::Compound(
            Compound::new().with("test:origin", Tag::Long(42))
        ))
    );
    assert!(level.load_entity(pig(3)));
    let cancelled = level.entities.store.by_uuid(3).expect("pending");
    assert!(!level.with_spawn_world(|ents, world, _| ents.spawned(world, cancelled, reason, 0)));
    assert!(level.entities.store.by_uuid(3).is_none());
    assert!(level.load_entity(pig(3)));
    let replacement = level.entities.store.by_uuid(3).expect("replacement");
    assert_eq!(
        level.entities.persistent_data(replacement),
        Some(&Compound::new().with("test:old", Tag::Int(7)))
    );
}

#[test]
fn quit_listeners_set_the_players_own_data_and_refuse_world_changes() {
    use hybrid_game::hooks::HookWorld;
    use hybrid_game::player::PlayerData;
    use hybrid_world::entity::Rotation;

    let mut level = crate::test_level::flat_level();
    let ids = std::sync::Arc::clone(level.network_ids_arc());
    let id = level.entities.spawn_player(
        &ids,
        1,
        hybrid_base::Vec3::ZERO,
        Rotation::default(),
        PlayerData::placeholder(),
    );
    let stacks = crate::items::Stacks::default();
    let player = Uuid::from_u128(1);
    {
        // AuthMe restores the walking speed in PlayerQuitEvent: saved with the player after it.
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.peers = Some(&mut level);
        let speed = super::entity_gaps::float(0.3);
        view.set(player, prop::PLAYER_WALK_SPEED, &speed)
            .expect("walk speed");
        let game_mode = super::entity_gaps::float(1.0);
        assert_eq!(
            view.set(player, prop::PLAYER_GAME_MODE, &game_mode),
            Err(Error::wrong_owner())
        );
    }
    let p = level.entities.player(id).expect("player");
    assert!((p.survival.abilities.walking_speed - 0.3).abs() < f32::EPSILON);
}

#[test]
fn plugin_teleports_a_player_to_an_unloaded_chunk() {
    use hybrid_game::player::PlayerData;

    let mut level = crate::test_level::flat_level();
    let ids = std::sync::Arc::clone(level.network_ids_arc());
    let id = level.entities.spawn_player(
        &ids,
        1,
        hybrid_base::Vec3::ZERO,
        hybrid_world::entity::Rotation::default(),
        PlayerData::placeholder(),
    );
    // Paper's `Player.teleport` succeeds there too; the chunks load around the player after it.
    let to = hybrid_base::Vec3::new(10_000.5, -60.0, 0.5);
    assert!(!level.is_loaded(hybrid_base::BlockPos::containing(to.x, to.y, to.z)));
    assert!(hybrid_command_exec::exec::teleport_local_player(
        &mut level, id, to, 0.0, 0.0, 0, false
    ));
    assert_eq!(level.entities.store.get(id).expect("player").pos(), to);
}

/// A copy's data keeps `finalizeSpawn` away (no second, random chicken of a jockey); a plain
/// spawn with only the UUID and rotation the layer adds is finalized as `/summon` is.
#[test]
fn only_a_spawn_without_data_is_finalized() {
    let parse = |s: &str| hybrid_nbt::snbt::parse_compound(s).expect("snbt");
    assert!(!carries_data(&Compound::new()));
    assert!(!carries_data(&parse(
        "{UUID:[I;1,2,3,4],Rotation:[90.0f,0.0f]}"
    )));
    assert!(carries_data(&parse(
        "{UUID:[I;1,2,3,4],IsBaby:0b,Health:20.0f}"
    )));
}

/// Inside another player's event (a `BlockBreakEvent`'s listener), `ArmorStand.setJumping` keeps
/// the flag as outside events.
#[test]
fn event_listeners_set_a_mob_flag_of_an_armor_stand() {
    use hybrid_game::hooks::HookWorld;

    let mut level = crate::test_level::flat_level();
    let stand = parse_snbt(&format!(
        r#"{{id:"{}",Pos:[0.5d,-59.0d,0.5d]}}"#,
        names::entity_type::ARMOR_STAND
    ))
    .expect("armor stand")
    .with("UUID", Tag::uuid(5));
    assert!(level.load_entity(stand));
    let stacks = crate::items::Stacks::default();
    {
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.peers = Some(&mut level);
        let on = super::entity_gaps::float(1.0);
        view.set(Uuid::from_u128(5), prop::JUMPING, &on)
            .expect("jumping");
    }
    let id = level.entities.store.by_uuid(5).expect("stand");
    assert!(level.entities.mob(id).expect("a mob").jumping);
}
