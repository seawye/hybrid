//! Value forms of play types: spawn info, movement paths, advancements and statistics, boss
//! bars, sounds, particles, attributes, waypoints and game rules.

use hybrid_data::names;
use hybrid_nbt::{Compound, List, Tag};

use super::{compound, get_or, kind, typed};
use crate::codec::{Error, Reader, Result, write_len, write_varint};
use crate::packets::play::clientbound::{
    AdvancementDisplay, AdvancementEntry, AdvancementProgress, BossBarColor, BossBarFlags,
    BossBarOverlay, BossEvent, BossEventOperation, ChunkBiomeData, ChunksBiomes, ClockUpdate,
    DamageEvent, DialogRef, GameRuleValues, LevelParticles, LookAtEntity, MinecartStep,
    MoveEntityPos, MoveEntityPosRot, Particle, PositionPath, Respawn, SetTime, SoundDirect,
    SpawnInfo, StatValue, StopSound, TagQuery, UpdateAttributes, VecDelta, Waypoint,
    WaypointOperation, WaypointTarget,
};
use crate::packets::play::serverbound::{
    GameRuleEntry, Input, SeenAdvancements, SetGameRule, SpectatorAction,
};
use crate::types::{Identifier, Nbt, Uuid, Vec3};
use crate::value::{
    Names, PacketValue, get, put, put_registry, registry_from_tag, registry_to_tag,
};

crate::value_struct!(SpawnInfo {
    dimension_type = names::registry::DIMENSION_TYPE,
    dimension,
    game_mode,
    previous_game_mode,
    is_flat,
    last_death_location,
    portal_cooldown,
    sea_level
});
crate::value_struct!(Input {
    forward,
    backward,
    left,
    right,
    jump,
    shift,
    sprint
});
crate::value_struct!(SeenAdvancements { action, tab });
crate::value_struct!(LookAtEntity { entity_id, anchor });
crate::value_struct!(MinecartStep {
    position,
    movement,
    y_rot,
    x_rot,
    weight
});
crate::value_struct!(AdvancementEntry {
    id,
    parent,
    display,
    requirements,
    sends_telemetry_event,
    x,
    y
});
crate::value_struct!(AdvancementDisplay {
    title,
    description,
    icon_item = names::registry::ITEM,
    icon_count,
    frame = "enum:task,challenge,goal",
    background,
    show_toast,
    hidden
});
crate::value_packet!(Respawn {
    spawn,
    data_to_keep
});
crate::value_packet!(DamageEvent {
    entity_id,
    source_type = names::registry::DAMAGE_TYPE,
    source_cause_id,
    source_direct_id,
    source_position
});
crate::value_packet!(StopSound { source, sound });
crate::value_packet!(SoundDirect {
    sound,
    fixed_range,
    source,
    x,
    y,
    z,
    volume,
    pitch,
    seed
});
crate::value_struct!(Particle {
    kind = names::registry::PARTICLE_TYPE,
    options
});
crate::value_packet!(LevelParticles {
    particle,
    override_limiter,
    always_show,
    x,
    y,
    z,
    x_dist,
    y_dist,
    z_dist,
    x_max_speed,
    y_max_speed,
    z_max_speed,
    count,
    randomization
});
crate::value_struct!(ClockUpdate {
    clock = names::registry::WORLD_CLOCK,
    total_ticks,
    partial_tick,
    rate
});
crate::value_packet!(SetTime { game_time, clocks });
crate::value_struct!(GameRuleEntry { rule, value });
crate::value_packet!(SetGameRule { entries });
crate::value_packet!(GameRuleValues { values });
crate::value_packet!(TagQuery {
    transaction_id,
    tag
});
crate::value_packet!(SpectatorAction { spectate_entity_id });
crate::value_struct!(ChunkBiomeData { x, z, buffer });
crate::value_packet!(ChunksBiomes { chunks });
crate::value_enum!(WaypointOperation {
    Track,
    Untrack,
    Update
});
crate::value_enum!(BossBarColor {
    Pink,
    Blue,
    Red,
    Green,
    Yellow,
    Purple,
    White
});
crate::value_enum!(BossBarOverlay {
    Progress,
    Notched6,
    Notched10,
    Notched12,
    Notched20
});
crate::value_struct!(BossBarFlags {
    darken_screen,
    play_music,
    create_fog
});

/// The registry of a statistic's value by its type (`StatType.getRegistry`).
fn stat_registry(stat_type: i32) -> &'static str {
    let name = u16::try_from(stat_type)
        .ok()
        .and_then(|id| hybrid_data::registry::STAT_TYPE.name(id));
    match name {
        Some(names::stat_type::MINED) => names::registry::BLOCK,
        Some(names::stat_type::KILLED | names::stat_type::KILLED_BY) => {
            names::registry::ENTITY_TYPE
        }
        Some(names::stat_type::CUSTOM) => names::registry::CUSTOM_STAT,
        _ => names::registry::ITEM,
    }
}

/// `{stat_type, value, count}` with the value named in the stat type's registry.
impl PacketValue for StatValue {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let mut c = Compound::new();
        put_registry(
            &mut c,
            "stat_type",
            names::registry::STAT_TYPE,
            self.stat_type,
            names,
        );
        let registry = stat_registry(self.stat_type);
        c.insert(
            "value",
            registry_to_tag(registry, i64::from(self.value_id), names),
        );
        put(&mut c, "count", &self.count, names);
        Tag::Compound(c)
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        let stat_type = crate::value::get_registry(
            c,
            "stat_type",
            names::registry::STAT_TYPE,
            "missing field stat_type",
            names,
        )?;
        let value = c
            .get("value")
            .ok_or(Error::Invalid("missing field value"))?;
        let value_id = registry_from_tag(stat_registry(stat_type), value, names)?;
        Ok(Self {
            stat_type,
            value_id: i32::try_from(value_id).map_err(|_| Error::Invalid("statistic id"))?,
            count: get(c, "count", "missing field count", names)?,
        })
    }
}

/// `{id, criteria: [{name, obtained}]}`, `obtained` (epoch milliseconds) left out while not
/// obtained.
impl PacketValue for AdvancementProgress {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let criteria = self.criteria.iter().map(|(name, obtained)| {
            let mut c = Compound::new().with("name", name.as_str());
            put(&mut c, "obtained", obtained, names);
            Tag::Compound(c)
        });
        Tag::Compound(
            Compound::new()
                .with("id", self.id.to_tag(names))
                .with("criteria", List(criteria.collect())),
        )
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        let Some(Tag::List(list)) = c.get("criteria") else {
            return Err(Error::Invalid("missing field criteria"));
        };
        let criteria = list
            .0
            .iter()
            .map(|t| {
                let e = compound(t)?;
                Ok((
                    get(e, "name", "missing field name", names)?,
                    get(e, "obtained", "", names)?,
                ))
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            id: get(c, "id", "missing field id", names)?,
            criteria,
        })
    }
}

/// `{type: linear, position}` or `{type: stepped, steps: [{position, ticks}],
/// start_immediately}`.
impl PacketValue for PositionPath {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let step = |p: &Vec3, t: i32| {
            Tag::Compound(
                Compound::new()
                    .with("position", p.to_tag(names))
                    .with("ticks", Tag::Int(t)),
            )
        };
        let (steps, start) = match self {
            Self::Linear(p) => {
                return Tag::Compound(typed("linear").with("position", p.to_tag(names)));
            }
            Self::Stepped(steps, start) => {
                (steps.iter().map(|(p, t)| step(p, *t)).collect(), start)
            }
            Self::OneStep(p, t, start) => (vec![step(p, *t)], start),
        };
        Tag::Compound(
            typed("stepped")
                .with("steps", List(steps))
                .with("start_immediately", Tag::Byte(i8::from(*start))),
        )
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        match kind(c)? {
            "linear" => Ok(Self::Linear(get(
                c,
                "position",
                "missing field position",
                names,
            )?)),
            "stepped" => {
                let steps = steps(c, |e| {
                    Ok((
                        get(e, "position", "missing field position", names)?,
                        get(e, "ticks", "missing field ticks", names)?,
                    ))
                })?;
                Ok(Self::Stepped(
                    steps,
                    get_or(c, "start_immediately", false, names)?,
                ))
            }
            _ => Err(Error::Invalid("position path type")),
        }
    }
}

/// The `steps` list of a stepped path.
fn steps<T>(c: &Compound, step: impl Fn(&Compound) -> Result<T>) -> Result<Vec<T>> {
    let Some(Tag::List(list)) = c.get("steps") else {
        return Err(Error::Invalid("missing field steps"));
    };
    list.0.iter().map(|t| step(compound(t)?)).collect()
}

/// `{type: linear, delta: [x, y, z]}` (1/4096 blocks) or `{type: stepped, steps: [{ticks,
/// delta}], start_immediately}`.
impl PacketValue for VecDelta {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let step = |t: i32, d: &[i16; 3]| {
            Tag::Compound(
                Compound::new()
                    .with("ticks", Tag::Int(t))
                    .with("delta", d.to_tag(names)),
            )
        };
        let (steps, start) = match self {
            Self::Linear(d) => {
                return Tag::Compound(typed("linear").with("delta", d.to_tag(names)));
            }
            Self::Stepped(steps, start) => {
                (steps.iter().map(|(t, d)| step(*t, d)).collect(), start)
            }
            Self::OneStep(t, d, start) => (vec![step(*t, d)], start),
        };
        Tag::Compound(
            typed("stepped")
                .with("steps", List(steps))
                .with("start_immediately", Tag::Byte(i8::from(*start))),
        )
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        match kind(c)? {
            "linear" => Ok(Self::Linear(get(c, "delta", "missing field delta", names)?)),
            "stepped" => {
                let steps = steps(c, |e| {
                    Ok((
                        get(e, "ticks", "missing field ticks", names)?,
                        get(e, "delta", "missing field delta", names)?,
                    ))
                })?;
                Ok(Self::Stepped(
                    steps,
                    get_or(c, "start_immediately", false, names)?,
                ))
            }
            _ => Err(Error::Invalid("delta type")),
        }
    }
}

crate::value_packet!(MoveEntityPos {
    entity_id,
    delta,
    on_ground
});
crate::value_packet!(MoveEntityPosRot {
    entity_id,
    delta,
    y_rot,
    x_rot,
    on_ground
});

/// `{type: add, name, progress, color, overlay, flags}`, `{type: remove}`,
/// `{type: update_progress, progress}`, `{type: update_name, name}`,
/// `{type: update_style, color, overlay}` or `{type: update_properties, flags}`.
impl PacketValue for BossEventOperation {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        Tag::Compound(match self {
            Self::Add {
                name,
                progress,
                color,
                overlay,
                flags,
            } => typed("add")
                .with("name", name.to_tag(names))
                .with("progress", Tag::Float(*progress))
                .with("color", color.to_tag(names))
                .with("overlay", overlay.to_tag(names))
                .with("flags", flags.to_tag(names)),
            Self::Remove => typed("remove"),
            Self::UpdateProgress(p) => typed("update_progress").with("progress", Tag::Float(*p)),
            Self::UpdateName(name) => typed("update_name").with("name", name.to_tag(names)),
            Self::UpdateStyle { color, overlay } => typed("update_style")
                .with("color", color.to_tag(names))
                .with("overlay", overlay.to_tag(names)),
            Self::UpdateProperties(flags) => {
                typed("update_properties").with("flags", flags.to_tag(names))
            }
        })
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        let field = |name: &'static str, missing: &'static str| (name, missing);
        let (name, progress, color, overlay, flags) = (
            field("name", "missing field name"),
            field("progress", "missing field progress"),
            field("color", "missing field color"),
            field("overlay", "missing field overlay"),
            field("flags", "missing field flags"),
        );
        Ok(match kind(c)? {
            "add" => Self::Add {
                name: get(c, name.0, name.1, names)?,
                progress: get(c, progress.0, progress.1, names)?,
                color: get(c, color.0, color.1, names)?,
                overlay: get(c, overlay.0, overlay.1, names)?,
                flags: get(c, flags.0, flags.1, names)?,
            },
            "remove" => Self::Remove,
            "update_progress" => Self::UpdateProgress(get(c, progress.0, progress.1, names)?),
            "update_name" => Self::UpdateName(get(c, name.0, name.1, names)?),
            "update_style" => Self::UpdateStyle {
                color: get(c, color.0, color.1, names)?,
                overlay: get(c, overlay.0, overlay.1, names)?,
            },
            "update_properties" => Self::UpdateProperties(get(c, flags.0, flags.1, names)?),
            _ => return Err(Error::Invalid("boss event operation")),
        })
    }
}

crate::value_packet!(BossEvent { id, operation });

/// `{type: empty}`, `{type: position, x, y, z}`, `{type: chunk, x, z}` or
/// `{type: azimuth, angle}`.
impl PacketValue for WaypointTarget {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        Tag::Compound(match *self {
            Self::Empty => typed("empty"),
            Self::Position { x, y, z } => typed("position")
                .with("x", Tag::Int(x))
                .with("y", Tag::Int(y))
                .with("z", Tag::Int(z)),
            Self::Chunk { x, z } => typed("chunk").with("x", Tag::Int(x)).with("z", Tag::Int(z)),
            Self::Azimuth(angle) => typed("azimuth").with("angle", Tag::Float(angle)),
        })
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        let int = |name: &str| get::<i32>(c, name, "missing coordinate", names);
        Ok(match kind(c)? {
            "empty" => Self::Empty,
            "position" => Self::Position {
                x: int("x")?,
                y: int("y")?,
                z: int("z")?,
            },
            "chunk" => Self::Chunk {
                x: int("x")?,
                z: int("z")?,
            },
            "azimuth" => Self::Azimuth(get(c, "angle", "missing field angle", names)?),
            _ => return Err(Error::Invalid("waypoint target type")),
        })
    }
}

/// `waypoint`: the id is `uuid` (an entity) or `name` (a named waypoint).
impl crate::value::PacketFields for Waypoint {
    fn to_value(&self, names: Names<'_>) -> Compound {
        let mut c = Compound::new();
        put(&mut c, "operation", &self.operation, names);
        match &self.id {
            Ok(uuid) => put(&mut c, "uuid", uuid, names),
            Err(name) => put(&mut c, "name", name, names),
        }
        put(&mut c, "style", &self.style, names);
        put(&mut c, "color", &self.color, names);
        put(&mut c, "target", &self.target, names);
        c
    }

    fn from_value(c: &Compound, names: Names<'_>) -> Result<Self> {
        let id = match c.get("uuid") {
            Some(t) => Ok(Uuid::from_tag(t, names)?),
            None => Err(get(c, "name", "missing field uuid or name", names)?),
        };
        Ok(Self {
            operation: get(c, "operation", "missing field operation", names)?,
            id,
            style: get(c, "style", "missing field style", names)?,
            color: get(c, "color", "", names)?,
            target: get(c, "target", "missing field target", names)?,
        })
    }

    fn wire_fields() -> Vec<&'static str> {
        Vec::new()
    }
}

/// One attribute of `update_attributes`.
struct AttributeValue {
    attribute: i32,
    base: f64,
    modifiers: Vec<(Identifier, f64, i32)>,
}

/// The parsed body of `update_attributes`: the entity and its attributes.
fn parse_attributes(body: &[u8]) -> Result<(i32, Vec<AttributeValue>)> {
    let mut r = Reader::new(body);
    let entity = r.varint()?;
    let n = r.len_prefix("attributes", 1024, 10)?;
    let mut list = Vec::with_capacity(n);
    for _ in 0..n {
        let attribute = r.varint()?;
        let base = r.f64()?;
        let m = r.len_prefix("attribute modifiers", 1024, 10)?;
        let mut modifiers = Vec::with_capacity(m);
        for _ in 0..m {
            let id = Identifier::new(r.string(32767)?)?;
            modifiers.push((id, r.f64()?, r.varint()?));
        }
        list.push(AttributeValue {
            attribute,
            base,
            modifiers,
        });
    }
    if r.remaining() != 0 {
        return Err(Error::Invalid("trailing bytes"));
    }
    Ok((entity, list))
}

/// `AttributeModifier.Operation` in id order.
const OPERATIONS: &str = "enum:add_value,add_multiplied_base,add_multiplied_total";

/// `update_attributes`: `{entity_id, attributes: [{attribute, base, modifiers: [{id, amount,
/// operation}]}]}`.
impl crate::value::PacketFields for UpdateAttributes {
    fn to_value(&self, names: Names<'_>) -> Compound {
        let Ok((entity, list)) = parse_attributes(&self.body) else {
            return Compound::new().with("body", crate::value::bytes_tag(&self.body));
        };
        let attributes = list.iter().map(|a| {
            let modifiers = a.modifiers.iter().map(|(id, amount, op)| {
                let mut m = Compound::new()
                    .with("id", id.to_tag(names))
                    .with("amount", Tag::Double(*amount));
                put_registry(&mut m, "operation", OPERATIONS, *op, names);
                Tag::Compound(m)
            });
            let mut c = Compound::new();
            put_registry(
                &mut c,
                "attribute",
                names::registry::ATTRIBUTE,
                a.attribute,
                names,
            );
            c.insert("base", Tag::Double(a.base));
            c.insert("modifiers", List(modifiers.collect()));
            Tag::Compound(c)
        });
        Compound::new()
            .with("entity_id", Tag::Int(entity))
            .with("attributes", List(attributes.collect()))
    }

    fn from_value(c: &Compound, names: Names<'_>) -> Result<Self> {
        if let Some(body) = c.get("body") {
            return Ok(Self {
                body: crate::value::tag_bytes(body)?,
            });
        }
        let mut out = Vec::new();
        write_varint(
            &mut out,
            get(c, "entity_id", "missing field entity_id", names)?,
        );
        let Some(Tag::List(list)) = c.get("attributes") else {
            return Err(Error::Invalid("missing field attributes"));
        };
        write_len(&mut out, list.0.len());
        for a in &list.0 {
            let a = compound(a)?;
            let attribute: i32 = crate::value::get_registry(
                a,
                "attribute",
                names::registry::ATTRIBUTE,
                "missing field attribute",
                names,
            )?;
            write_varint(&mut out, attribute);
            let base: f64 = get(a, "base", "missing field base", names)?;
            out.extend_from_slice(&base.to_be_bytes());
            let modifiers = match a.get("modifiers") {
                Some(Tag::List(l)) => l.0.as_slice(),
                _ => &[],
            };
            write_len(&mut out, modifiers.len());
            for m in modifiers {
                let m = compound(m)?;
                let id: Identifier = get(m, "id", "missing field id", names)?;
                crate::codec::Encode::encode(&id, &mut out);
                let amount: f64 = get(m, "amount", "missing field amount", names)?;
                out.extend_from_slice(&amount.to_be_bytes());
                let op: i32 = crate::value::get_registry(
                    m,
                    "operation",
                    OPERATIONS,
                    "missing field operation",
                    names,
                )?;
                write_varint(&mut out, op);
            }
        }
        parse_attributes(&out)?;
        Ok(Self { body: out })
    }

    fn wire_fields() -> Vec<&'static str> {
        Vec::new()
    }
}

/// A registered dialog by name (or id), an inline dialog as its compound.
impl PacketValue for DialogRef {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        match self {
            Self::Registered(id) => registry_to_tag(names::registry::DIALOG, i64::from(*id), names),
            Self::Direct(nbt) => nbt.to_tag(names),
        }
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        if let Tag::Compound(_) = tag {
            return Nbt::from_tag(tag, names).map(Self::Direct);
        }
        let id = registry_from_tag(names::registry::DIALOG, tag, names)?;
        i32::try_from(id)
            .map(Self::Registered)
            .map_err(|_| Error::Invalid("dialog id"))
    }
}
