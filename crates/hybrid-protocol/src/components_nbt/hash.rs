//! Component hashes as the client sends them for its predicted stacks (`HashedPatchMap`):
//! `TypedDataComponent.encodeValue` of the persistent codec with `HashOps.CRC32C_INSTANCE` and
//! registry context, as an int.
//!
//! `HashOps` hashes every value on its own: a primitive is a type byte and its little-endian
//! bytes, a list the hashes of its elements in order, a map the hashes of its entries sorted by
//! key hash (unsigned) and value hash. The persistent form is walked from the NBT form of
//! [`super::to_nbt`] with the component's [`S`] schema, which restores what `NbtOps` loses:
//! booleans (bytes in NBT), lists of numbers (arrays in NBT) and text components, which are
//! hashed in the canonical form `ComponentSerialization.CODEC` writes after decoding.

use std::borrow::Cow;

use hybrid_nbt::{Compound, Tag};

use super::{F, M, RegistryNames, S, elements, schema, to_nbt, type_name};
use crate::codec::{Error, Result};
use hybrid_data::registry::qualify;

const TAG_MAP_START: u8 = 2;
const TAG_MAP_END: u8 = 3;
const TAG_LIST_START: u8 = 4;
const TAG_LIST_END: u8 = 5;
const TAG_BYTE: u8 = 6;
const TAG_SHORT: u8 = 7;
const TAG_INT: u8 = 8;
const TAG_LONG: u8 = 9;
const TAG_FLOAT: u8 = 10;
const TAG_DOUBLE: u8 = 11;
const TAG_STRING: u8 = 12;
const TAG_BOOLEAN: u8 = 13;
const TAG_BYTE_ARRAY_START: u8 = 14;
const TAG_BYTE_ARRAY_END: u8 = 15;
const TAG_INT_ARRAY_START: u8 = 16;
const TAG_INT_ARRAY_END: u8 = 17;
const TAG_LONG_ARRAY_START: u8 = 18;
const TAG_LONG_ARRAY_END: u8 = 19;

/// The hash of a component value in its wire form, as the client computes it for the same
/// value. Fails for transient types and values without a persistent form.
pub fn hash(type_id: u16, wire: &[u8], names: &dyn RegistryNames) -> Result<i32> {
    let tag = to_nbt(type_id, wire, names)?;
    let name = type_name(type_id).ok_or(Error::Invalid("component type"))?;
    Ok(i32::from_ne_bytes(component(name, &tag).to_ne_bytes()))
}

// ---- CRC32C ---------------------------------------------------------------------------------

/// CRC-32C (Castagnoli, reflected polynomial `0x82F63B78`) by byte.
const CRC_TABLE: [u32; 256] = crc_table();

#[allow(
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    reason = "runs at compile time only, indices below 256"
)]
const fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                (c >> 1) ^ 0x82F6_3B78
            } else {
                c >> 1
            };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

/// Guava's `Hashing.crc32c()` hasher.
struct Hasher(u32);

impl Hasher {
    fn new() -> Self {
        Self(!0)
    }

    fn put(&mut self, bytes: &[u8]) {
        for &b in bytes {
            let [low, ..] = (self.0 ^ u32::from(b)).to_le_bytes();
            let entry = CRC_TABLE.get(usize::from(low)).copied().unwrap_or_default();
            self.0 = entry ^ (self.0 >> 8);
        }
    }

    fn byte(&mut self, b: u8) -> &mut Self {
        self.put(&[b]);
        self
    }

    /// `putBytes(hash.asBytes())`.
    fn hash(&mut self, h: u32) -> &mut Self {
        self.put(&h.to_le_bytes());
        self
    }

    fn finish(&self) -> u32 {
        !self.0
    }
}

fn of(tag: u8, payload: &[u8]) -> u32 {
    let mut h = Hasher::new();
    h.byte(tag).put(payload);
    h.finish()
}

// ---- HashOps --------------------------------------------------------------------------------

fn byte(v: i8) -> u32 {
    of(TAG_BYTE, &v.to_le_bytes())
}

fn short(v: i16) -> u32 {
    of(TAG_SHORT, &v.to_le_bytes())
}

fn int(v: i32) -> u32 {
    of(TAG_INT, &v.to_le_bytes())
}

fn long(v: i64) -> u32 {
    of(TAG_LONG, &v.to_le_bytes())
}

fn float(v: f32) -> u32 {
    of(TAG_FLOAT, &v.to_bits().to_le_bytes())
}

fn double(v: f64) -> u32 {
    of(TAG_DOUBLE, &v.to_bits().to_le_bytes())
}

fn boolean(v: bool) -> u32 {
    of(TAG_BOOLEAN, &[u8::from(v)])
}

/// `putInt(length)` and `putUnencodedChars`: the UTF-16 code units, little-endian.
fn string(s: &str) -> u32 {
    let mut h = Hasher::new();
    let units = s.encode_utf16().count();
    h.byte(TAG_STRING)
        .put(&u32::try_from(units).unwrap_or(u32::MAX).to_le_bytes());
    for unit in s.encode_utf16() {
        h.put(&unit.to_le_bytes());
    }
    h.finish()
}

fn list(items: impl IntoIterator<Item = u32>) -> u32 {
    let mut h = Hasher::new();
    h.byte(TAG_LIST_START);
    for item in items {
        h.hash(item);
    }
    h.byte(TAG_LIST_END).finish()
}

/// Entries sorted by key hash, then value hash (`HashCode.padToLong`: unsigned).
fn map(mut entries: Vec<(u32, u32)>) -> u32 {
    entries.sort_unstable();
    let mut h = Hasher::new();
    h.byte(TAG_MAP_START);
    for (k, v) in entries {
        h.hash(k).hash(v);
    }
    h.byte(TAG_MAP_END).finish()
}

fn byte_list(values: &[i8]) -> u32 {
    let mut h = Hasher::new();
    h.byte(TAG_BYTE_ARRAY_START);
    for v in values {
        h.put(&v.to_le_bytes());
    }
    h.byte(TAG_BYTE_ARRAY_END).finish()
}

fn int_list(values: &[i32]) -> u32 {
    let mut h = Hasher::new();
    h.byte(TAG_INT_ARRAY_START);
    for v in values {
        h.put(&v.to_le_bytes());
    }
    h.byte(TAG_INT_ARRAY_END).finish()
}

fn long_list(values: &[i64]) -> u32 {
    let mut h = Hasher::new();
    h.byte(TAG_LONG_ARRAY_START);
    for v in values {
        h.put(&v.to_le_bytes());
    }
    h.byte(TAG_LONG_ARRAY_END).finish()
}

/// `NbtOps.convertTo(HashOps, tag)`: a tag as it is.
fn generic(tag: &Tag) -> u32 {
    match tag {
        Tag::Byte(v) => byte(*v),
        Tag::Short(v) => short(*v),
        Tag::Int(v) => int(*v),
        Tag::Long(v) => long(*v),
        Tag::Float(v) => float(*v),
        Tag::Double(v) => double(*v),
        Tag::ByteArray(v) => byte_list(v),
        Tag::String(v) => string(v),
        Tag::List(l) => list(l.0.iter().map(generic)),
        Tag::Compound(c) => map(c.iter().map(|(k, v)| (string(k), generic(v))).collect()),
        Tag::IntArray(v) => int_list(v),
        Tag::LongArray(v) => long_list(v),
    }
}

/// A compound with each value hashed by `value(key, tag)`; `None` drops the entry.
fn compound(c: &Compound, mut value: impl FnMut(&str, &Tag) -> Option<u32>) -> u32 {
    map(c
        .iter()
        .filter_map(|(k, v)| Some((string(k), value(k, v)?)))
        .collect())
}

/// `Codec.BOOL` from NBT (`Number.byteValue() != 0`).
fn bool_value(tag: &Tag) -> Option<bool> {
    tag.as_i64().map(|v| v.to_le_bytes().first() != Some(&0))
}

fn bool_or_generic(tag: &Tag) -> u32 {
    bool_value(tag).map_or_else(|| generic(tag), boolean)
}

/// The elements of a list-like tag, if it is one.
fn items(tag: &Tag) -> Option<Cow<'_, [Tag]>> {
    match tag {
        Tag::List(_) | Tag::ByteArray(_) | Tag::IntArray(_) | Tag::LongArray(_) => {
            elements(tag).ok()
        }
        _ => None,
    }
}

// ---- persistent shapes ----------------------------------------------------------------------

/// One component value (persistent key and NBT form).
fn component(name: &str, tag: &Tag) -> u32 {
    let name = qualify(name);
    let short = name.strip_prefix("minecraft:").unwrap_or(&name);
    match short {
        // Codecs over plain NBT shapes (no stream codec, no text).
        "map_decorations"
        | "debug_stick_state"
        | "recipes"
        | "container_loot"
        | "lock"
        | "intangible_projectile"
        | "custom_data"
        | "bucket_entity_data" => generic(tag),
        // `PotionContents` keeps its effects without their hidden effects.
        "potion_contents" => match tag {
            Tag::Compound(c) => compound(c, |k, v| {
                Some(match (k, items(v)) {
                    ("custom_effects", Some(effects)) => list(effects.iter().map(|e| match e {
                        Tag::Compound(e) => effect(e, false),
                        _ => generic(e),
                    })),
                    _ => generic(v),
                })
            }),
            _ => generic(tag),
        },
        _ => schema(short).map_or_else(|| generic(tag), |s| typed(s, tag)),
    }
}

/// A `DataComponentPatch` map: component values by key, removals (`!key`) as empty maps.
fn patch(tag: &Tag) -> u32 {
    match tag {
        Tag::Compound(c) => compound(c, |k, v| {
            Some(if k.starts_with('!') {
                generic(v)
            } else {
                component(k, v)
            })
        }),
        _ => generic(tag),
    }
}

/// The field of a record by persistent name, also in inlined map codecs.
fn field(fields: &'static [F], name: &str) -> Option<&'static F> {
    for f in fields {
        if let (M::Inline, S::Record(inner)) = (f.m, f.s) {
            if let Some(found) = field(inner, name) {
                return Some(found);
            }
        } else if f.name == name {
            return Some(f);
        }
    }
    None
}

fn record(fields: &'static [F], c: &Compound) -> u32 {
    compound(c, |k, v| {
        Some(field(fields, k).map_or_else(|| generic(v), |f| typed(f.s, v)))
    })
}

fn typed(s: S, tag: &Tag) -> u32 {
    match (s, tag) {
        (S::Bool, _) => bool_or_generic(tag),
        (S::Tag | S::Text, _) => text(tag),
        (S::List(e) | S::Fixed(_, e) | S::Compact(e), _) => match items(tag) {
            Some(items) => list(items.iter().map(|t| typed(*e, t))),
            None if matches!(s, S::Compact(_)) => typed(*e, tag),
            None => generic(tag),
        },
        (S::Map(_, v), Tag::Compound(c)) => compound(c, |_, t| Some(typed(*v, t))),
        (S::Record(fields) | S::OrBare(_, fields), Tag::Compound(c)) => record(fields, c),
        (S::OrBare(name, fields), _) => match field(fields, name) {
            Some(f) => typed(f.s, tag),
            None => generic(tag),
        },
        (S::Holder(_, Some(direct)), Tag::Compound(_)) => typed(*direct, tag),
        (S::Dispatch(_, cases), Tag::Compound(c)) => {
            let fields = c
                .get("type")
                .and_then(Tag::as_str)
                .and_then(|t| cases.iter().find(|(n, _)| *n == t || qualify(t) == *n))
                .map_or(&[][..], |(_, f)| *f);
            compound(c, |k, v| {
                Some(match field(fields, k) {
                    Some(f) if k != "type" => typed(f.s, v),
                    _ => generic(v),
                })
            })
        }
        (S::Filterable(e), Tag::Compound(c)) if c.get("raw").is_some() => compound(c, |k, v| {
            Some(match k {
                "raw" | "filtered" => typed(*e, v),
                _ => generic(v),
            })
        }),
        (S::Filterable(e), _) => typed(*e, tag),
        (S::Template, Tag::Compound(c)) => template(c),
        (S::Effect, Tag::Compound(c)) => effect(c, true),
        (S::Exact, Tag::Compound(c)) => compound(c, |k, v| Some(component(k, v))),
        (S::Container, _) => match items(tag) {
            Some(slots) => list(slots.iter().map(|slot| match slot {
                Tag::Compound(c) => compound(c, |k, v| {
                    Some(match (k, v) {
                        ("item", Tag::Compound(item)) => template(item),
                        _ => generic(v),
                    })
                }),
                _ => generic(slot),
            })),
            None => generic(tag),
        },
        _ => generic(tag),
    }
}

/// `ItemStackTemplate` / `ItemStack`: `{id, count, components}`.
fn template(c: &Compound) -> u32 {
    compound(c, |k, v| {
        Some(match k {
            "components" => patch(v),
            _ => generic(v),
        })
    })
}

/// `MobEffectInstance`, with or without its hidden effects.
fn effect(c: &Compound, hidden: bool) -> u32 {
    compound(c, |k, v| match (k, v) {
        ("ambient" | "show_particles" | "show_icon", _) => Some(bool_or_generic(v)),
        ("hidden_effect", Tag::Compound(inner)) => hidden.then(|| effect(inner, true)),
        _ => Some(generic(v)),
    })
}

// ---- text components ------------------------------------------------------------------------

/// A text component as `ComponentSerialization.CODEC` writes it after decoding: plain text
/// without style and siblings as a string, a list as its first element with the others
/// appended, `type` dropped, booleans and colours in their codec form.
fn text(tag: &Tag) -> u32 {
    match tag {
        Tag::String(s) => string(s),
        Tag::Compound(c) => text_compound(c, &[]),
        _ => match items(tag) {
            Some(items) => match items.split_first() {
                Some((first, rest)) => text_with(first, &rest.iter().collect::<Vec<_>>()),
                None => generic(tag),
            },
            None => generic(tag),
        },
    }
}

/// `first` with `rest` appended as siblings (`ComponentSerialization.createFromList`).
fn text_with(first: &Tag, rest: &[&Tag]) -> u32 {
    if rest.is_empty() {
        return text(first);
    }
    match first {
        Tag::Compound(c) => text_compound(c, rest),
        Tag::String(s) => map(vec![
            (string("text"), string(s)),
            (string("extra"), list(rest.iter().map(|t| text(t)))),
        ]),
        _ => match items(first) {
            Some(inner) => match inner.split_first() {
                Some((head, tail)) => {
                    let all: Vec<&Tag> = tail.iter().chain(rest.iter().copied()).collect();
                    text_with(head, &all)
                }
                None => generic(first),
            },
            None => generic(first),
        },
    }
}

fn text_compound(c: &Compound, appended: &[&Tag]) -> u32 {
    let mut entries = Vec::with_capacity(c.len());
    let mut plain = true;
    for (k, v) in c.iter() {
        let h = match k {
            "type" | "extra" => continue,
            // `optionalFieldOf` with a default: omitted when equal.
            "interpret" if bool_value(v) == Some(false) => continue,
            "hat" if bool_value(v) == Some(true) => continue,
            "bold" | "italic" | "underlined" | "strikethrough" | "obfuscated" | "interpret"
            | "hat" => bool_or_generic(v),
            "color" => color(v),
            "shadow_color" => argb(v),
            "hover_event" => hover(v),
            "separator" => text(v),
            "with" => match items(v) {
                Some(args) if args.is_empty() => continue,
                Some(args) => list(args.iter().map(translation_arg)),
                None => generic(v),
            },
            _ => generic(v),
        };
        plain &= k == "text";
        entries.push((string(k), h));
    }
    let siblings = c.get("extra").and_then(items).unwrap_or_default();
    if !siblings.is_empty() || !appended.is_empty() {
        plain = false;
        entries.push((
            string("extra"),
            list(siblings.iter().chain(appended.iter().copied()).map(text)),
        ));
    }
    if plain
        && entries.len() == 1
        && let Some(Tag::String(s)) = c.get("text")
    {
        return string(s);
    }
    map(entries)
}

/// `TranslatableContents.ARG_CODEC`: a primitive as it is, else a component.
fn translation_arg(tag: &Tag) -> u32 {
    match tag {
        Tag::Compound(_) | Tag::List(_) => text(tag),
        _ => generic(tag),
    }
}

/// `TextColor.CODEC`: a name stays, `#rrggbb` is written as `#RRGGBB`.
fn color(tag: &Tag) -> u32 {
    match tag {
        Tag::String(s) => match s.strip_prefix('#').map(|hex| i32::from_str_radix(hex, 16)) {
            Some(Ok(v)) => string(&format!("#{v:06X}")),
            _ => string(s),
        },
        _ => generic(tag),
    }
}

/// `ExtraCodecs.ARGB_COLOR_CODEC`: an int, or `[r, g, b, a]` floats written as an int.
fn argb(tag: &Tag) -> u32 {
    match tag {
        Tag::Int(_) => generic(tag),
        _ => crate::text::argb_from_floats(tag).map_or_else(|| generic(tag), int),
    }
}

/// `HoverEvent.CODEC`.
fn hover(tag: &Tag) -> u32 {
    let Tag::Compound(c) = tag else {
        return generic(tag);
    };
    let action = c.get("action").and_then(Tag::as_str).unwrap_or_default();
    compound(c, |k, v| {
        Some(match (action, k) {
            ("show_text", "value") | ("show_entity", "name") => text(v),
            ("show_item", "components") => patch(v),
            ("show_entity", "uuid") => match super::uuid::uuid_from_tag(v) {
                Ok(id) => int_list(&hybrid_nbt::snbt::uuid_to_ints(id)),
                Err(_) => generic(v),
            },
            _ => generic(v),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32c_check_value() {
        let mut h = Hasher::new();
        h.put(b"123456789");
        assert_eq!(h.finish(), 0xE306_9283);
    }

    #[test]
    fn primitives_match_hash_ops() {
        // `createBoolean(true)`, `emptyMap()`, `emptyList()` are hashes of fixed payloads.
        assert_eq!(boolean(true), of(13, &[1]));
        assert_eq!(map(Vec::new()), of(2, &[3]));
        assert_eq!(list([]), of(4, &[5]));
    }
}
