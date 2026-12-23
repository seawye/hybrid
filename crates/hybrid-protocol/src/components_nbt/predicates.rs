//! Values that reach the server only as NBT inside component values and text, checked against
//! the persistent codecs the client decodes them with (Vanilla 26.3): the partial component
//! predicates of `can_break` / `can_place_on` (`DataComponentPredicate.CODEC`), the
//! `ItemPredicate` of `lock` and the component patch of a `show_item` hover event
//! (`DataComponentPatch.CODEC`). A value the client cannot decode would fail to decode on every
//! client that receives the item or text.
//!
//! Registry names are looked up like the client does (static registries in the generated
//! tables, dynamic ones and tags through [`Registries`]); unknown fields are ignored like
//! `RecordCodecBuilder` does.

use std::borrow::Cow;

use hybrid_data::names;
use hybrid_data::registry::{Registry, qualify};
use hybrid_nbt::{Compound, Tag};

use super::{
    RegistryNames, compound, elements, is_transient, snbt_or_compound, string, type_by_name,
};
use crate::codec::{Error, Result};
use crate::components::Registries;
use crate::work::{At, Work};

/// `DataComponentPredicate.CODEC`: predicate types (or component types for "any value") with
/// their predicate.
pub fn check_predicates(tag: &Tag, registries: &dyn Registries) -> Result<()> {
    Check::new(registries, At::start(&Work::stored())).predicates(tag)
}

/// One predicate of predicate type `name` (`DataComponentPredicate.Type.codec()`).
pub fn check_predicate(name: &str, tag: &Tag, registries: &dyn Registries) -> Result<()> {
    check_predicate_at(name, tag, registries, At::start(&Work::stored()))
}

/// [`check_predicate`] inside a value being decoded.
pub(crate) fn check_predicate_at(
    name: &str,
    tag: &Tag,
    registries: &dyn Registries,
    at: At<'_>,
) -> Result<()> {
    Check::new(registries, at).predicate(&qualify(name), tag)
}

/// `ItemPredicate.CODEC` (the `lock` component).
pub fn check_item_predicate(tag: &Tag, registries: &dyn Registries) -> Result<()> {
    check_item_predicate_at(tag, registries, At::start(&Work::stored()))
}

/// [`check_item_predicate`] inside a value being decoded.
pub(crate) fn check_item_predicate_at(
    tag: &Tag,
    registries: &dyn Registries,
    at: At<'_>,
) -> Result<()> {
    Check::new(registries, at).item(tag)
}

/// `DataComponentPatch.CODEC`: component values by persistent key, removals as `!key`.
pub fn check_patch(tag: &Tag, registries: &dyn Registries) -> Result<()> {
    check_patch_at(tag, registries, At::start(&Work::stored()))
}

/// [`check_patch`] inside a value being decoded.
pub(crate) fn check_patch_at(tag: &Tag, registries: &dyn Registries, at: At<'_>) -> Result<()> {
    Check::new(registries, at).patch(tag)
}

/// Name lookups for the conversion: only whether a name exists matters.
struct Lookup<'r>(&'r dyn Registries);

impl Registries for Lookup<'_> {
    fn size(&self, registry: &str) -> Option<usize> {
        self.0.size(registry)
    }

    fn has_tag(&self, registry: &str, tag: &str) -> bool {
        self.0.has_tag(registry, tag)
    }

    fn has_entry(&self, registry: &str, name: &str) -> bool {
        self.0.has_entry(registry, name)
    }
}

impl RegistryNames for Lookup<'_> {
    fn entry_name(&self, _: &str, _: usize) -> Option<Cow<'_, str>> {
        None
    }

    fn entry_id(&self, registry: &str, name: &str) -> Option<usize> {
        self.0.has_entry(registry, name).then_some(0)
    }
}

/// A check of one field value.
type FieldCheck<'f, 'r> = &'f dyn Fn(&mut Check<'r>, &Tag) -> Result<()>;

struct Check<'r> {
    lookup: Lookup<'r>,
    at: At<'r>,
}

/// `MinMaxBounds` element type.
#[derive(Clone, Copy)]
enum Bound {
    Int,
    Double,
}

impl<'r> Check<'r> {
    fn new(registries: &'r dyn Registries, at: At<'r>) -> Self {
        Self {
            lookup: Lookup(registries),
            at: At {
                check_only: true,
                ..at
            },
        }
    }

    fn nested(&mut self, f: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let outer = self.at;
        self.at = outer.deeper()?;
        let result = f(self);
        self.at = outer;
        result
    }

    /// One component value in its persistent form (`DataComponentType.codec()`).
    fn component(&self, type_id: u16, tag: &Tag) -> Result<()> {
        super::Conv::new(&self.lookup, self.at.deeper()?)
            .checked(type_id, tag)
            .map(drop)
    }

    /// `DataComponentType.PERSISTENT_CODEC`: a registered, non-transient component type.
    fn persistent_type(key: &str) -> Result<u16> {
        type_by_name(key)
            .filter(|&t| !is_transient(t))
            .ok_or(Error::Invalid("component type"))
    }

    // ---- codecs ---------------------------------------------------------------------------

    /// `RegistryCodecs.holderSet`: `#tag` (an existing tag), one name or a list of names.
    fn holder_set(&self, registry: &str, tag: &Tag) -> Result<()> {
        let names = match tag {
            Tag::String(s) => {
                if let Some(t) = s.strip_prefix('#') {
                    return if valid_identifier(t) && self.lookup.has_tag(registry, &qualify(t)) {
                        Ok(())
                    } else {
                        Err(Error::Invalid("unknown tag"))
                    };
                }
                Cow::Borrowed(std::slice::from_ref(tag))
            }
            _ => elements(tag)?,
        };
        for name in names.iter() {
            let name = string(name)?;
            if !self.entry_exists(registry, name) {
                return Err(Error::Invalid("unknown registry entry name"));
            }
        }
        Ok(())
    }

    /// `Registry.byNameCodec` / `RegistryFixedCodec`: a registered entry.
    fn entry_exists(&self, registry: &str, name: &str) -> bool {
        if !valid_identifier(name) {
            return false;
        }
        let name = qualify(name);
        match Registry::by_name(registry) {
            Some(r) => r.id(&name).is_some(),
            None => self.lookup.has_entry(registry, &name),
        }
    }

    /// `MinMaxBounds`: a number, or `{min, max}` with `min <= max`.
    fn bounds(tag: &Tag, kind: Bound) -> Result<()> {
        let value = |t: &Tag| -> Result<f64> {
            let v = number(t)?;
            Ok(match kind {
                // `Codec.INT`: `Number.intValue()`.
                Bound::Int => f64::from(java_int(v)),
                Bound::Double => v,
            })
        };
        match tag {
            Tag::Compound(c) => {
                let min = c.get("min").map(value).transpose()?;
                let max = c.get("max").map(value).transpose()?;
                match (min, max) {
                    (Some(min), Some(max)) if min > max => Err(Error::Invalid("swapped bounds")),
                    _ => Ok(()),
                }
            }
            _ => value(tag).map(drop),
        }
    }

    /// `Codec.BOOL`: any number.
    fn boolean(tag: &Tag) -> Result<()> {
        number(tag).map(drop)
    }

    fn string(tag: &Tag) -> Result<()> {
        string(tag).map(drop)
    }

    fn identifier(tag: &Tag) -> Result<()> {
        if valid_identifier(string(tag)?) {
            Ok(())
        } else {
            Err(Error::Invalid("identifier"))
        }
    }

    fn one_of(tag: &Tag, names: &[&str]) -> Result<()> {
        if names.contains(&string(tag)?) {
            Ok(())
        } else {
            Err(Error::Invalid("enum name"))
        }
    }

    /// `ComponentSerialization.CODEC`.
    fn text(&self, tag: &Tag) -> Result<()> {
        crate::text::Component::from_nbt_at(tag, self.at)
            .map(drop)
            .map_err(|_| Error::Invalid("text component"))
    }

    /// Optional record fields: each present field must decode.
    fn fields(&mut self, c: &Compound, fields: &[(&str, FieldCheck<'_, 'r>)]) -> Result<()> {
        for (name, check) in fields {
            if let Some(v) = c.get(name) {
                check(self, v)?;
            }
        }
        Ok(())
    }

    /// `CollectionPredicate`: `{contains: [P], count: [{test: P, count}], size}`.
    fn collection(
        &mut self,
        tag: &Tag,
        element: &dyn Fn(&mut Self, &Tag) -> Result<()>,
    ) -> Result<()> {
        let c = compound(tag)?;
        if let Some(contains) = c.get("contains") {
            for e in elements(contains)?.iter() {
                self.at.work.charge(1)?;
                element(self, e)?;
            }
        }
        if let Some(counts) = c.get("count") {
            for entry in elements(counts)?.iter() {
                self.at.work.charge(1)?;
                let entry = compound(entry)?;
                element(
                    self,
                    entry.get("test").ok_or(Error::Invalid("missing test"))?,
                )?;
                Self::bounds(
                    entry.get("count").ok_or(Error::Invalid("missing count"))?,
                    Bound::Int,
                )?;
            }
        }
        if let Some(size) = c.get("size") {
            Self::bounds(size, Bound::Int)?;
        }
        Ok(())
    }

    // ---- predicates -----------------------------------------------------------------------

    fn predicates(&mut self, tag: &Tag) -> Result<()> {
        let c = compound(tag)?;
        for (key, value) in c.iter() {
            if !valid_identifier(key) {
                return Err(Error::Invalid("predicate type"));
            }
            let key = qualify(key);
            if Registry::by_name(names::registry::DATA_COMPONENT_PREDICATE_TYPE)
                .is_some_and(|r| r.id(&key).is_some())
            {
                self.predicate(&key, value)?;
            } else {
                // `AnyValueType`: any registered component type with a unit map codec.
                type_by_name(&key).ok_or(Error::Invalid("predicate type"))?;
                compound(value)?;
            }
        }
        Ok(())
    }

    fn predicate(&mut self, name: &str, tag: &Tag) -> Result<()> {
        self.at.work.charge(1)?;
        let short = name.strip_prefix("minecraft:").unwrap_or(name);
        let ints = |_: &mut Self, t: &Tag| Self::bounds(t, Bound::Int);
        match short {
            "damage" => self.fields(compound(tag)?, &[("durability", &ints), ("damage", &ints)]),
            "enchantments" | "stored_enchantments" => {
                for e in elements(tag)?.iter() {
                    self.fields(
                        compound(e)?,
                        &[
                            ("enchantments", &|s: &mut Self, t: &Tag| {
                                s.holder_set(names::registry::ENCHANTMENT, t)
                            }),
                            ("levels", &ints),
                        ],
                    )?;
                }
                Ok(())
            }
            "potion_contents" => self.fields(
                compound(tag)?,
                &[
                    ("potions", &|s: &mut Self, t: &Tag| {
                        s.holder_set(names::registry::POTION, t)
                    }),
                    ("effects", &|s: &mut Self, t: &Tag| {
                        s.collection(t, &|s: &mut Self, t: &Tag| s.mob_effects(t))
                    }),
                ],
            ),
            "custom_data" => snbt_or_compound(tag).map(drop),
            "container" | "bundle_contents" => self.fields(
                compound(tag)?,
                &[("items", &|s: &mut Self, t: &Tag| {
                    s.collection(t, &|s: &mut Self, t: &Tag| s.nested(|s| s.item(t)))
                })],
            ),
            "firework_explosion" => self.firework_explosion(tag),
            "fireworks" => self.fields(
                compound(tag)?,
                &[
                    ("explosions", &|s: &mut Self, t: &Tag| {
                        s.collection(t, &|s: &mut Self, t: &Tag| s.firework_explosion(t))
                    }),
                    ("flight_duration", &ints),
                ],
            ),
            "writable_book_content" => self.fields(
                compound(tag)?,
                &[("pages", &|s: &mut Self, t: &Tag| {
                    s.collection(t, &|_: &mut Self, t: &Tag| Self::string(t))
                })],
            ),
            "written_book_content" => self.fields(
                compound(tag)?,
                &[
                    ("pages", &|s: &mut Self, t: &Tag| {
                        s.collection(t, &|s: &mut Self, t: &Tag| s.text(t))
                    }),
                    ("author", &|_: &mut Self, t: &Tag| Self::string(t)),
                    ("title", &|_: &mut Self, t: &Tag| Self::string(t)),
                    ("generation", &ints),
                    ("resolved", &|_: &mut Self, t: &Tag| Self::boolean(t)),
                ],
            ),
            "attribute_modifiers" => self.fields(
                compound(tag)?,
                &[("modifiers", &|s: &mut Self, t: &Tag| {
                    s.collection(t, &|s: &mut Self, t: &Tag| s.attribute_modifier(t))
                })],
            ),
            "trim" => self.fields(
                compound(tag)?,
                &[
                    ("material", &|s: &mut Self, t: &Tag| {
                        s.holder_set(names::registry::TRIM_MATERIAL, t)
                    }),
                    ("pattern", &|s: &mut Self, t: &Tag| {
                        s.holder_set(names::registry::TRIM_PATTERN, t)
                    }),
                ],
            ),
            "jukebox_playable" => self.fields(
                compound(tag)?,
                &[("song", &|s: &mut Self, t: &Tag| {
                    s.holder_set(names::registry::JUKEBOX_SONG, t)
                })],
            ),
            "villager/variant" => self.holder_set(names::registry::VILLAGER_TYPE, tag),
            _ => Err(Error::Invalid("predicate type")),
        }
    }

    /// `MobEffectsPredicate`: effects by name with an instance predicate.
    fn mob_effects(&mut self, tag: &Tag) -> Result<()> {
        let ints = |_: &mut Self, t: &Tag| Self::bounds(t, Bound::Int);
        let flag = |_: &mut Self, t: &Tag| Self::boolean(t);
        for (effect, details) in compound(tag)?.iter() {
            if !self.entry_exists(names::registry::MOB_EFFECT, effect) {
                return Err(Error::Invalid("unknown mob effect"));
            }
            self.fields(
                compound(details)?,
                &[
                    ("amplifier", &ints),
                    ("duration", &ints),
                    ("ambient", &flag),
                    ("visible", &flag),
                ],
            )?;
        }
        Ok(())
    }

    /// `FireworkExplosionPredicate.FireworkPredicate`.
    fn firework_explosion(&mut self, tag: &Tag) -> Result<()> {
        let flag = |_: &mut Self, t: &Tag| Self::boolean(t);
        self.fields(
            compound(tag)?,
            &[
                ("shape", &|_: &mut Self, t: &Tag| {
                    Self::one_of(t, &super::SHAPES)
                }),
                ("has_twinkle", &flag),
                ("has_trail", &flag),
            ],
        )
    }

    /// `AttributeModifiersPredicate.EntryPredicate`.
    fn attribute_modifier(&mut self, tag: &Tag) -> Result<()> {
        self.fields(
            compound(tag)?,
            &[
                ("attribute", &|s: &mut Self, t: &Tag| {
                    s.holder_set(names::registry::ATTRIBUTE, t)
                }),
                ("id", &|_: &mut Self, t: &Tag| Self::identifier(t)),
                ("amount", &|_: &mut Self, t: &Tag| {
                    Self::bounds(t, Bound::Double)
                }),
                ("operation", &|_: &mut Self, t: &Tag| {
                    Self::one_of(t, &super::OPERATIONS)
                }),
                ("slot", &|_: &mut Self, t: &Tag| {
                    Self::one_of(t, &super::SLOT_GROUPS)
                }),
            ],
        )
    }

    /// `ItemPredicate`: items, count and the component matchers.
    fn item(&mut self, tag: &Tag) -> Result<()> {
        let c = compound(tag)?;
        if let Some(items) = c.get("items") {
            self.holder_set(names::registry::ITEM, items)?;
        }
        if let Some(count) = c.get("count") {
            Self::bounds(count, Bound::Int)?;
        }
        if let Some(components) = c.get("components") {
            // `DataComponentExactPredicate.CODEC`: persistent values by type.
            for (key, value) in compound(components)?.iter() {
                let t = Self::persistent_type(key)?;
                self.component(t, value)?;
            }
        }
        if let Some(predicates) = c.get("predicates") {
            self.nested(|s| s.predicates(predicates))?;
        }
        Ok(())
    }

    fn patch(&mut self, tag: &Tag) -> Result<()> {
        for (key, value) in compound(tag)?.iter() {
            if let Some(removed) = key.strip_prefix('!') {
                Self::persistent_type(removed)?;
                compound(value)?;
            } else {
                let t = Self::persistent_type(key)?;
                self.component(t, value)?;
            }
        }
        Ok(())
    }
}

/// Any numeric tag (`NbtOps.getNumberValue`).
#[allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "Java's `Number.doubleValue()`"
)]
fn number(tag: &Tag) -> Result<f64> {
    Ok(match *tag {
        Tag::Byte(v) => f64::from(v),
        Tag::Short(v) => f64::from(v),
        Tag::Int(v) => f64::from(v),
        Tag::Long(v) => v as f64,
        Tag::Float(v) => f64::from(v),
        Tag::Double(v) => v,
        _ => return Err(Error::Invalid("expected number")),
    })
}

/// `Number.intValue()` of a double: truncation, saturating, NaN as 0.
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "Java's `(int)` cast of a double saturates like Rust's"
)]
fn java_int(v: f64) -> i32 {
    v as i32
}

/// `Identifier.read`: lower-case namespace and path characters, namespace optional.
fn valid_identifier(s: &str) -> bool {
    let (namespace, path) = hybrid_data::registry::split_identifier(s);
    namespace
        .bytes()
        .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-'))
        && path
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'/'))
}
