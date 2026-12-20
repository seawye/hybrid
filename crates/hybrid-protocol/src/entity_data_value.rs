//! The value form ([`crate::value`]) of entity data items (`set_entity_data`): a list of
//! compounds `{index, type, value}`, where `type` names the serializer
//! (`EntityDataSerializers`: `byte`, `int`, `component`, `item_stack`, `pose`, …) and `value`
//! has the form of that type. An absent optional value is left out. The items after one whose
//! serializer has no value form here are kept as wire bytes in a last compound `{rest}`.

use hybrid_nbt::{Compound, List, Tag};

use crate::codec::{
    Decode, DecodeLimited, Encode, Error, Reader, Result, write_varint, write_varlong,
};
use crate::item::ItemStack;
use crate::text::Component;
use crate::types::{BlockPos, GlobalPos, RawBytes, Uuid};
use crate::value::{
    Names, PacketValue, block_state_id, block_state_tag, bytes_tag, get, registry_from_tag,
    registry_to_tag, tag_bytes, variant_of, variant_tag,
};

/// Serializer names in id order (`EntityDataSerializers` registration order).
const SERIALIZERS: &[&str] = &[
    "byte",
    "int",
    "long",
    "float",
    "string",
    "component",
    "optional_component",
    "item_stack",
    "boolean",
    "rotations",
    "block_pos",
    "optional_block_pos",
    "direction",
    "optional_living_entity_reference",
    "block_state",
    "optional_block_state",
    "particle",
    "particles",
    "villager_data",
    "optional_unsigned_int",
    "pose",
    "cat_variant",
    "cat_sound_variant",
    "cow_variant",
    "cow_sound_variant",
    "wolf_variant",
    "wolf_sound_variant",
    "frog_variant",
    "pig_variant",
    "pig_sound_variant",
    "chicken_variant",
    "chicken_sound_variant",
    "zombie_nautilus_variant",
    "optional_global_pos",
    "painting_variant",
    "sniffer_state",
    "armadillo_state",
    "copper_golem_state",
    "weathering_copper_state",
    "vector3",
    "quaternion",
    "resolvable_profile",
    "humanoid_arm",
    "dye_color",
];

const DIRECTIONS: &[&str] = &["Down", "Up", "North", "South", "West", "East"];
const POSES: &[&str] = &[
    "Standing",
    "FallFlying",
    "Sleeping",
    "Swimming",
    "SpinAttack",
    "Crouching",
    "LongJumping",
    "Dying",
    "Croaking",
    "UsingTongue",
    "Sitting",
    "Roaring",
    "Sniffing",
    "Emerging",
    "Digging",
    "Sliding",
    "Shooting",
    "Inhaling",
];
const ARMS: &[&str] = &["Left", "Right"];
const DYE_COLORS: &[&str] = &[
    "White",
    "Orange",
    "Magenta",
    "LightBlue",
    "Yellow",
    "Lime",
    "Pink",
    "Gray",
    "LightGray",
    "Cyan",
    "Purple",
    "Blue",
    "Brown",
    "Green",
    "Red",
    "Black",
];
const SNIFFER_STATES: &[&str] = &[
    "Idling",
    "FeelingHappy",
    "Scenting",
    "Sniffing",
    "Searching",
    "Digging",
    "Rising",
];
const ARMADILLO_STATES: &[&str] = &["Idle", "Rolling", "Scared", "Unrolling"];
const COPPER_GOLEM_STATES: &[&str] = &[
    "Idle",
    "GettingItem",
    "GettingNoItem",
    "DroppingItem",
    "DroppingNoItem",
];
const WEATHERING_COPPER_STATES: &[&str] = &["Unaffected", "Exposed", "Weathered", "Oxidized"];

/// Most items of one packet (an index is a byte, 0xff ends the list).
const MAX_ITEMS: usize = 255;
const STRING_MAX: usize = 32767;
const COMPONENT_MAX: usize = 2_097_152;

fn enum_names(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "direction" => DIRECTIONS,
        "pose" => POSES,
        "humanoid_arm" => ARMS,
        "dye_color" => DYE_COLORS,
        "sniffer_state" => SNIFFER_STATES,
        "armadillo_state" => ARMADILLO_STATES,
        "copper_golem_state" => COPPER_GOLEM_STATES,
        "weathering_copper_state" => WEATHERING_COPPER_STATES,
        _ => return None,
    })
}

/// The registry of a variant serializer; empty for one whose registry has no name here (its
/// ids stay numbers).
fn variant_registry(kind: &str) -> Option<&'static str> {
    use hybrid_data::names::registry as r;
    Some(match kind {
        "cat_variant" => r::CAT_VARIANT,
        "cat_sound_variant" => r::CAT_SOUND_VARIANT,
        "cow_variant" => r::COW_VARIANT,
        "cow_sound_variant" => r::COW_SOUND_VARIANT,
        "wolf_variant" => r::WOLF_VARIANT,
        "wolf_sound_variant" => r::WOLF_SOUND_VARIANT,
        "frog_variant" => r::FROG_VARIANT,
        "pig_variant" => r::PIG_VARIANT,
        "pig_sound_variant" => r::PIG_SOUND_VARIANT,
        "chicken_variant" => r::CHICKEN_VARIANT,
        "chicken_sound_variant" => r::CHICKEN_SOUND_VARIANT,
        "zombie_nautilus_variant" => "",
        _ => return None,
    })
}

fn floats<const N: usize>(r: &mut Reader<'_>) -> Result<Tag> {
    let mut v = Vec::with_capacity(N);
    for _ in 0..N {
        v.push(Tag::Float(r.f32()?));
    }
    Ok(Tag::List(List(v)))
}

/// The value of one item, `None` for an absent optional; `Err` with [`Error::Invalid`] for a
/// serializer without a value form.
fn read_value(kind: &str, r: &mut Reader<'_>, names: Names<'_>) -> Result<Option<Tag>> {
    let some = |t: Tag| Ok(Some(t));
    match kind {
        "byte" => some(Tag::Byte(r.i8()?)),
        "int" => some(Tag::Int(r.varint()?)),
        "long" => some(Tag::Long(r.varlong()?)),
        "float" => some(Tag::Float(r.f32()?)),
        "string" => some(Tag::String(r.string(STRING_MAX)?.to_owned())),
        "component" => some(Component::decode_limited(r, COMPONENT_MAX)?.to_nbt()),
        "optional_component" => {
            Ok(Option::<Component>::decode_limited(r, COMPONENT_MAX)?.map(|c| c.to_nbt()))
        }
        "item_stack" => some(ItemStack::decode_plain(r)?.to_tag(names)),
        "boolean" => some(Tag::Byte(i8::from(bool::decode(r)?))),
        "rotations" | "vector3" => floats::<3>(r).map(Some),
        "quaternion" => floats::<4>(r).map(Some),
        "block_pos" => some(BlockPos::decode(r)?.to_tag(names)),
        "optional_block_pos" => Ok(Option::<BlockPos>::decode(r)?.map(|p| p.to_tag(names))),
        "optional_living_entity_reference" => {
            Ok(Option::<Uuid>::decode(r)?.map(|u| u.to_tag(names)))
        }
        "block_state" => some(block_state_tag(i64::from(r.varint()?))),
        "optional_block_state" => match r.varint()? {
            0 => Ok(None),
            id => some(block_state_tag(i64::from(id))),
        },
        "optional_unsigned_int" => match r.varint()? {
            0 => Ok(None),
            v => some(Tag::Int(v.wrapping_sub(1))),
        },
        "villager_data" => some(Tag::IntArray(vec![r.varint()?, r.varint()?, r.varint()?])),
        "optional_global_pos" => Ok(Option::<GlobalPos>::decode(r)?.map(|p| p.to_tag(names))),
        "painting_variant" => match r.varint()? {
            0 => Err(Error::Invalid("inline painting variant")),
            id => some(registry_to_tag(
                hybrid_data::names::registry::PAINTING_VARIANT,
                i64::from(id.wrapping_sub(1)),
                names,
            )),
        },
        "resolvable_profile" => {
            let t = profile_type()?;
            let len = crate::components::value_len(t, r.rest())?;
            let wire = r.take(len)?;
            crate::components_nbt::to_nbt(t, wire, names).map(Some)
        }
        _ => {
            if let Some(variants) = enum_names(kind) {
                return some(variant_tag(variants, r.varint()?));
            }
            if let Some(registry) = variant_registry(kind) {
                let id = i64::from(r.varint()?);
                return some(if registry.is_empty() {
                    Tag::Long(id)
                } else {
                    registry_to_tag(registry, id, names)
                });
            }
            Err(Error::Invalid(
                "entity data serializer without a value form",
            ))
        }
    }
}

fn profile_type() -> Result<u16> {
    crate::components_nbt::type_by_name(hybrid_data::names::data_component_type::PROFILE)
        .ok_or(Error::Invalid("profile component"))
}

fn write_floats(tag: &Tag, n: usize, out: &mut Vec<u8>, names: Names<'_>) -> Result<()> {
    let v = Vec::<f32>::from_tag(tag, names)?;
    if v.len() != n {
        return Err(Error::Invalid("wrong number of floats"));
    }
    for f in &v {
        f.encode(out);
    }
    Ok(())
}

fn varint_of(tag: &Tag, names: Names<'_>) -> Result<i32> {
    i32::from_tag(tag, names)
}

/// Writes one item's value; `tag` is `None` for an absent optional.
fn write_value(kind: &str, tag: Option<&Tag>, out: &mut Vec<u8>, names: Names<'_>) -> Result<()> {
    let need = || tag.ok_or(Error::Invalid("entity data item without value"));
    match kind {
        "byte" => i8::from_tag(need()?, names)?.encode(out),
        "int" => write_varint(out, varint_of(need()?, names)?),
        "long" => write_varlong(out, i64::from_tag(need()?, names)?),
        "float" => f32::from_tag(need()?, names)?.encode(out),
        "string" => String::from_tag(need()?, names)?.encode(out),
        "component" => Component::from_tag(need()?, names)?.encode(out),
        "optional_component" => tag
            .map(|t| Component::from_tag(t, names))
            .transpose()?
            .encode(out),
        "item_stack" => ItemStack::from_tag(need()?, names)?.encode(out),
        "boolean" => bool::from_tag(need()?, names)?.encode(out),
        "rotations" | "vector3" => write_floats(need()?, 3, out, names)?,
        "quaternion" => write_floats(need()?, 4, out, names)?,
        "block_pos" => BlockPos::from_tag(need()?, names)?.encode(out),
        "optional_block_pos" => tag
            .map(|t| BlockPos::from_tag(t, names))
            .transpose()?
            .encode(out),
        "optional_living_entity_reference" => tag
            .map(|t| Uuid::from_tag(t, names))
            .transpose()?
            .encode(out),
        "block_state" => write_varint(out, state_of(need()?)?),
        "optional_block_state" => write_varint(out, tag.map(state_of).transpose()?.unwrap_or(0)),
        "optional_unsigned_int" => {
            let v = tag.map(|t| varint_of(t, names)).transpose()?;
            write_varint(out, v.map_or(0, |v| v.wrapping_add(1)));
        }
        "villager_data" => {
            let v = <[i32; 3]>::from_tag(need()?, names)?;
            for i in v {
                write_varint(out, i);
            }
        }
        "optional_global_pos" => tag
            .map(|t| GlobalPos::from_tag(t, names))
            .transpose()?
            .encode(out),
        "painting_variant" => {
            let id = registry_from_tag(
                hybrid_data::names::registry::PAINTING_VARIANT,
                need()?,
                names,
            )?;
            write_varint(
                out,
                i32::try_from(id)
                    .map_err(|_| Error::Invalid("painting variant"))?
                    .wrapping_add(1),
            );
        }
        "resolvable_profile" => {
            let t = profile_type()?;
            out.extend_from_slice(&crate::components_nbt::from_nbt(t, need()?, names)?);
        }
        _ => {
            if let Some(variants) = enum_names(kind) {
                let i = variant_of(need()?, variants)
                    .and_then(|i| i32::try_from(i).ok())
                    .ok_or(Error::Invalid("entity data enum value"))?;
                write_varint(out, i);
            } else if let Some(registry) = variant_registry(kind) {
                let id = if registry.is_empty() {
                    crate::value::int(need()?)?
                } else {
                    registry_from_tag(registry, need()?, names)?
                };
                write_varint(
                    out,
                    i32::try_from(id).map_err(|_| Error::Invalid("variant id"))?,
                );
            } else {
                return Err(Error::Invalid(
                    "entity data serializer without a value form",
                ));
            }
        }
    }
    Ok(())
}

fn state_of(tag: &Tag) -> Result<i32> {
    i32::try_from(block_state_id(tag)?).map_err(|_| Error::Invalid("block state"))
}

/// The value form of the items of `set_entity_data`.
pub fn to_tag(items: &RawBytes, names: Names<'_>) -> Tag {
    let mut list = Vec::new();
    let mut r = Reader::new(&items.0);
    for _ in 0..=MAX_ITEMS {
        let start = r.rest();
        let Ok(index) = r.u8() else {
            break;
        };
        if index == 0xff {
            return Tag::List(List(list));
        }
        let item = r.varint().ok().and_then(|kind| {
            let name = usize::try_from(kind)
                .ok()
                .and_then(|k| SERIALIZERS.get(k))?;
            let value = read_value(name, &mut r, names).ok()?;
            let mut c = Compound::new()
                .with("index", Tag::Byte(index.cast_signed()))
                .with("type", *name);
            if let Some(v) = value {
                c.insert("value", v);
            }
            Some(c)
        });
        let Some(c) = item else {
            list.push(Tag::Compound(
                Compound::new().with("rest", bytes_tag(start)),
            ));
            return Tag::List(List(list));
        };
        list.push(Tag::Compound(c));
    }
    list.push(Tag::Compound(
        Compound::new().with("rest", bytes_tag(r.rest())),
    ));
    Tag::List(List(list))
}

/// The items of `set_entity_data` from their value form (ending with `0xff`).
pub fn from_tag(tag: &Tag, names: Names<'_>) -> Result<RawBytes> {
    let Tag::List(list) = tag else {
        return Err(Error::Invalid("entity data items are no list"));
    };
    if list.0.len() > MAX_ITEMS {
        return Err(Error::Invalid("too many entity data items"));
    }
    let mut out = Vec::new();
    for item in &list.0 {
        let c = item
            .as_compound()
            .ok_or(Error::Invalid("entity data item is no compound"))?;
        if let Some(rest) = c.get("rest") {
            out.extend_from_slice(&tag_bytes(rest)?);
            return Ok(RawBytes(out));
        }
        let index: u8 = get(c, "index", "missing field index", names).or_else(|_| {
            get::<i8>(c, "index", "missing field index", names).map(i8::cast_unsigned)
        })?;
        if index == 0xff {
            return Err(Error::Invalid("entity data index 255"));
        }
        let kind = c
            .get("type")
            .and_then(Tag::as_str)
            .ok_or(Error::Invalid("entity data item without type"))?;
        let id = SERIALIZERS
            .iter()
            .position(|s| *s == kind)
            .and_then(|i| i32::try_from(i).ok())
            .ok_or(Error::Invalid("unknown entity data serializer"))?;
        out.push(index);
        write_varint(&mut out, id);
        write_value(kind, c.get("value"), &mut out, names)?;
    }
    out.push(0xff);
    Ok(RawBytes(out))
}
