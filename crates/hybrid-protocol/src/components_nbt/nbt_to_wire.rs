//! Conversion of component values from NBT to the wire.

use super::{
    Conv, F, M, PROPERTY, S, SKIN_PATCH, STACK_SIZES, compound, double, elements, float, int, long,
    rgb, schema, snbt_or_compound, string, type_by_name, type_name, uuid, write_bool, write_tag,
};
use crate::codec::{Error, Result, write_len, write_str, write_varint};
use hybrid_base::BlockPos;
use hybrid_data::names;
use hybrid_data::registry::{HolderSetRef, qualify};
use hybrid_nbt::{Compound, List, Tag};
use std::borrow::Cow;
use uuid::uuid_from_tag;

impl Conv<'_> {
    pub(super) fn value_to_wire(
        &mut self,
        type_id: u16,
        tag: &Tag,
        out: &mut Vec<u8>,
    ) -> Result<()> {
        let name = type_name(type_id)
            .and_then(|n| n.strip_prefix("minecraft:"))
            .ok_or(Error::Invalid("component type"))?;
        let s = schema(name).ok_or(Error::Invalid("transient component type"))?;
        self.wire(s, tag, out)
    }

    fn wire(&mut self, s: S, tag: &Tag, out: &mut Vec<u8>) -> Result<()> {
        self.at.work.charge(1)?;
        match s {
            S::Unit => {
                compound(tag)?;
            }
            S::VarInt => write_varint(out, int(tag)?),
            S::StackSize => {
                let size = int(tag)?;
                if self.strict && !STACK_SIZES.contains(&size) {
                    return Err(Error::Invalid("max stack size"));
                }
                write_varint(out, size.clamp(*STACK_SIZES.start(), *STACK_SIZES.end()));
            }
            S::Int => out.extend_from_slice(&int(tag)?.to_be_bytes()),
            S::Rgb => out.extend_from_slice(&rgb(tag)?.to_be_bytes()),
            S::Float => out.extend_from_slice(&float(tag)?.to_be_bytes()),
            S::Double => out.extend_from_slice(&double(tag)?.to_be_bytes()),
            S::Bool => write_bool(out, long(tag)? != 0),
            S::UByte => write_varint(out, i32::from(long(tag)?.to_le_bytes()[0])),
            S::Str => write_str(out, string(tag)?),
            S::Id => write_str(out, &qualify(string(tag)?)),
            S::Tag => write_tag(tag, out)?,
            S::Text => self.text_to_wire(tag, out)?,
            S::Compound => {
                compound(tag)?;
                write_tag(tag, out)?;
            }
            S::CustomData => write_tag(&Tag::Compound(snbt_or_compound(tag)?), out)?,
            S::Uuid => out.extend_from_slice(&uuid_from_tag(tag)?.to_be_bytes()),
            S::BlockPos => {
                let Tag::IntArray(a) = tag else {
                    return Err(Error::Invalid("expected block position"));
                };
                let [x, y, z] = <[i32; 3]>::try_from(a.as_slice())
                    .map_err(|_| Error::Invalid("block position length"))?;
                out.extend_from_slice(&BlockPos::new(x, y, z).as_long().to_be_bytes());
            }
            S::Enum(names) => {
                let name = string(tag)?;
                let id = names
                    .iter()
                    .position(|n| *n == name)
                    .ok_or(Error::Invalid("enum name"))?;
                write_varint(out, i32::try_from(id).map_err(|_| Error::Invalid("enum"))?);
            }
            S::Sparse(names) => {
                let name = string(tag)?;
                let id = names
                    .iter()
                    .find(|(_, n)| *n == name)
                    .map(|(i, _)| *i)
                    .ok_or(Error::Invalid("enum name"))?;
                write_varint(out, id);
            }
            S::Reg(registry) => self.write_entry_id(registry, string(tag)?, out)?,
            S::Holder(registry, direct) => self.holder_to_wire(registry, direct, tag, out)?,
            S::HolderSet(registry) => self.holder_set_to_wire(registry, tag, out)?,
            S::List(e) | S::Fixed(_, e) => self.list_to_wire(s, e, tag, out)?,
            S::Compact(e) => self.compact_to_wire(e, tag, out)?,
            S::Map(k, v) => {
                let c = compound(tag)?;
                write_len(out, c.len());
                for (key, value) in c.iter() {
                    self.wire(*k, &Tag::String(key.to_owned()), out)?;
                    self.wire(*v, value, out)?;
                }
            }
            S::Record(fields) => self.fields_to_wire(fields, compound(tag)?, out)?,
            S::OrBare(field, fields) => match tag {
                Tag::Compound(c) => self.fields_to_wire(fields, c, out)?,
                bare => {
                    let mut c = Compound::new();
                    c.insert(field, bare.clone());
                    self.fields_to_wire(fields, &c, out)?;
                }
            },
            S::Either(left, right) => {
                let mut buf = Vec::new();
                if self.wire(*left, tag, &mut buf).is_ok() {
                    write_bool(out, true);
                    out.extend_from_slice(&buf);
                } else {
                    write_bool(out, false);
                    self.wire(*right, tag, out)?;
                }
            }
            S::Dispatch(registry, cases) => self.dispatch_to_wire(registry, cases, tag, out)?,
            S::Filterable(e) => match tag {
                Tag::Compound(c) if c.get("raw").is_some() => {
                    self.wire(*e, c.get("raw").ok_or(Error::Invalid("raw"))?, out)?;
                    match c.get("filtered") {
                        Some(filtered) => {
                            write_bool(out, true);
                            self.wire(*e, filtered, out)?;
                        }
                        None => write_bool(out, false),
                    }
                }
                bare => {
                    self.wire(*e, bare, out)?;
                    write_bool(out, false);
                }
            },
            S::Template => {
                self.nested(|c| c.template_to_wire(tag, out))?;
            }
            S::Typed(registry) => {
                let c = &snbt_or_compound(tag)?;
                let ty = string(c.get("id").ok_or(Error::Invalid("missing id"))?)?;
                self.write_entry_id(registry, ty, out)?;
                let mut data = c.clone();
                data.remove("id");
                write_tag(&Tag::Compound(data), out)?;
            }
            S::Profile => self.profile_to_wire(tag, out)?,
            S::Effect => self.effect_to_wire(tag, out)?,
            S::Exact => self.exact_to_wire(tag, out)?,
            S::Predicates => self.predicates_to_wire(tag, out)?,
            S::Container => self.container_to_wire(tag, out)?,
            S::NbtPredicate => match tag {
                Tag::String(s) => {
                    let c = hybrid_nbt::snbt::parse_compound(s)
                        .map_err(|_| Error::Invalid("nbt predicate"))?;
                    write_tag(&Tag::Compound(c), out)?;
                }
                Tag::Compound(_) => write_tag(tag, out)?,
                _ => return Err(Error::Invalid("nbt predicate")),
            },
        }
        Ok(())
    }

    /// [`S::Text`]: Vanilla holds the decoded component and writes it back in its own form. A
    /// value that is only checked needs no form of the text, just any valid one.
    #[inline(never)]
    fn text_to_wire(&self, tag: &Tag, out: &mut Vec<u8>) -> Result<()> {
        let text = crate::text::Component::from_nbt_at(tag, self.at)
            .map_err(|_| Error::Invalid("text component"))?;
        if self.at.check_only {
            write_tag(&Tag::String(String::new()), out)
        } else {
            write_tag(&text.to_nbt(), out)
        }
    }

    /// [`S::Holder`]: the id + 1 of a name, or 0 and the inline value.
    #[inline]
    fn holder_to_wire(
        &mut self,
        registry: &'static str,
        direct: Option<&'static S>,
        tag: &Tag,
        out: &mut Vec<u8>,
    ) -> Result<()> {
        if let Tag::String(name) = tag {
            let id = self.entry_id(registry, name)?;
            let id = i32::try_from(id)
                .ok()
                .and_then(|id| id.checked_add(1))
                .ok_or(Error::Invalid("registry id"))?;
            write_varint(out, id);
        } else {
            let direct = direct.ok_or(Error::Invalid("inline holder not allowed"))?;
            write_varint(out, 0);
            self.wire(*direct, tag, out)?;
        }
        Ok(())
    }

    /// [`S::HolderSet`]: 0 and a `#tag`, or the count + 1 and the ids.
    #[inline]
    fn holder_set_to_wire(
        &mut self,
        registry: &'static str,
        tag: &Tag,
        out: &mut Vec<u8>,
    ) -> Result<()> {
        if let Tag::String(s) = tag
            && let HolderSetRef::Tag(tag_id) = HolderSetRef::parse(s)
        {
            write_varint(out, 0);
            write_str(out, &tag_id);
            return Ok(());
        }
        let items = match tag {
            Tag::String(_) => Cow::Borrowed(std::slice::from_ref(tag)),
            _ => elements(tag)?,
        };
        let n = items
            .len()
            .checked_add(1)
            .and_then(|n| i32::try_from(n).ok())
            .ok_or(Error::Invalid("holder set size"))?;
        write_varint(out, n);
        for item in items.iter() {
            self.write_entry_id(registry, string(item)?, out)?;
        }
        Ok(())
    }

    /// [`S::List`] and [`S::Fixed`]: the elements (with their count for a list).
    #[inline]
    fn list_to_wire(&mut self, s: S, e: &'static S, tag: &Tag, out: &mut Vec<u8>) -> Result<()> {
        let items = elements(tag)?;
        if let S::Fixed(n, _) = s {
            if items.len() != n {
                return Err(Error::Invalid("fixed list length"));
            }
        } else {
            write_len(out, items.len());
        }
        for item in items.iter() {
            self.wire(*e, item, out)?;
        }
        Ok(())
    }

    /// [`S::Compact`]: one element alone or a list.
    #[inline]
    fn compact_to_wire(&mut self, e: &'static S, tag: &Tag, out: &mut Vec<u8>) -> Result<()> {
        let items = match tag {
            Tag::List(_) | Tag::ByteArray(_) | Tag::IntArray(_) | Tag::LongArray(_) => {
                elements(tag)?
            }
            _ => Cow::Borrowed(std::slice::from_ref(tag)),
        };
        write_len(out, items.len());
        for item in items.iter() {
            self.wire(*e, item, out)?;
        }
        Ok(())
    }

    /// [`S::Dispatch`]: the type and its fields.
    #[inline]
    fn dispatch_to_wire(
        &mut self,
        registry: Option<&'static str>,
        cases: &'static [(&'static str, &'static [F])],
        tag: &Tag,
        out: &mut Vec<u8>,
    ) -> Result<()> {
        let c = compound(tag)?;
        let ty = string(c.get("type").ok_or(Error::Invalid("missing type"))?)?;
        let ty = match registry {
            Some(_) => qualify(ty).into_owned(),
            None => ty.to_owned(),
        };
        let index = cases
            .iter()
            .position(|(n, _)| *n == ty)
            .ok_or(Error::Invalid("dispatch type"))?;
        let (_, fields) = cases.get(index).ok_or(Error::Invalid("dispatch type"))?;
        match registry {
            Some(registry) => self.write_entry_id(registry, &ty, out)?,
            None => write_len(out, index),
        }
        self.fields_to_wire(fields, c, out)?;
        Ok(())
    }

    /// [`S::Exact`]: typed component values.
    #[inline]
    fn exact_to_wire(&mut self, tag: &Tag, out: &mut Vec<u8>) -> Result<()> {
        let c = compound(tag)?;
        write_len(out, c.len());
        self.nested(|conv| {
            for (key, value) in c.iter() {
                let t = type_by_name(key).ok_or(Error::Invalid("component type"))?;
                write_varint(out, i32::from(t));
                conv.value_to_wire(t, value, out)?;
            }
            Ok(())
        })
    }

    /// [`S::Predicates`]: predicate types or component types with an NBT value.
    #[inline]
    fn predicates_to_wire(&mut self, tag: &Tag, out: &mut Vec<u8>) -> Result<()> {
        let c = compound(tag)?;
        write_len(out, c.len());
        for (key, value) in c.iter() {
            let key = qualify(key);
            if let Ok(id) = self.entry_id(names::registry::DATA_COMPONENT_PREDICATE_TYPE, &key) {
                write_bool(out, true);
                write_len(out, id);
                write_tag(value, out)?;
            } else {
                let t = type_by_name(&key).ok_or(Error::Invalid("component type"))?;
                write_bool(out, false);
                write_varint(out, i32::from(t));
                compound(value)?;
                write_tag(value, out)?;
            }
        }
        Ok(())
    }

    /// [`S::Container`]: optional templates by slot.
    #[inline]
    fn container_to_wire(&mut self, tag: &Tag, out: &mut Vec<u8>) -> Result<()> {
        let mut slots: Vec<Option<&Tag>> = Vec::new();
        let entries = elements(tag)?;
        for entry in entries.iter() {
            let c = compound(entry)?;
            let slot = usize::try_from(int(c.get("slot").ok_or(Error::Invalid("slot"))?)?)
                .ok()
                .filter(|s| *s < 256)
                .ok_or(Error::Invalid("slot"))?;
            let item = c.get("item").ok_or(Error::Invalid("missing item"))?;
            if slots.len() <= slot {
                slots.resize(slot.saturating_add(1), None);
            }
            if let Some(target) = slots.get_mut(slot) {
                *target = Some(item);
            }
        }
        write_len(out, slots.len());
        for slot in slots {
            match slot {
                Some(item) => {
                    write_bool(out, true);
                    self.wire(S::Template, item, out)?;
                }
                None => write_bool(out, false),
            }
        }
        Ok(())
    }

    fn fields_to_wire(&mut self, fields: &[F], c: &Compound, out: &mut Vec<u8>) -> Result<()> {
        for f in fields {
            match f.m {
                M::Req => {
                    let value = c.get(f.name).ok_or(Error::Invalid("missing field"))?;
                    self.wire(f.s, value, out)?;
                }
                M::Opt => match c.get(f.name) {
                    Some(value) => {
                        write_bool(out, true);
                        self.wire(f.s, value, out)?;
                    }
                    None => write_bool(out, false),
                },
                M::Def(d) | M::Always(d) => match c.get(f.name) {
                    Some(value) => self.wire(f.s, value, out)?,
                    None => self.wire(f.s, &d.tag(), out)?,
                },
                M::Inline => {
                    if let S::Record(inner) = f.s {
                        self.fields_to_wire(inner, c, out)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn template_to_wire(&mut self, tag: &Tag, out: &mut Vec<u8>) -> Result<()> {
        let (item, count, components) = match tag {
            Tag::String(item) => (item.as_str(), 1, None),
            Tag::Compound(c) => (
                string(c.get("id").ok_or(Error::Invalid("missing item id"))?)?,
                c.get("count").map(int).transpose()?.unwrap_or(1),
                c.get("components").map(compound).transpose()?,
            ),
            _ => return Err(Error::Invalid("item stack template")),
        };
        self.write_entry_id(names::registry::ITEM, item, out)?;
        write_varint(out, count);
        self.patch_to_wire(components, out)
    }

    /// A persistent component map as a trusted wire patch (sorted by type id).
    fn patch_to_wire(&mut self, components: Option<&Compound>, out: &mut Vec<u8>) -> Result<()> {
        let mut added: Vec<(u16, Vec<u8>)> = Vec::new();
        let mut removed: Vec<u16> = Vec::new();
        for (key, value) in components.into_iter().flat_map(Compound::iter) {
            if let Some(name) = key.strip_prefix('!') {
                let t = type_by_name(name).ok_or(Error::Invalid("component type"))?;
                removed.push(t);
            } else {
                let t = type_by_name(key).ok_or(Error::Invalid("component type"))?;
                let mut value_bytes = Vec::new();
                self.value_to_wire(t, value, &mut value_bytes)?;
                added.push((t, value_bytes));
            }
        }
        added.sort_by_key(|(t, _)| *t);
        removed.sort_unstable();
        write_len(out, added.len());
        write_len(out, removed.len());
        for (t, value) in added {
            write_varint(out, i32::from(t));
            out.extend_from_slice(&value);
        }
        for t in removed {
            write_varint(out, i32::from(t));
        }
        Ok(())
    }

    fn profile_to_wire(&mut self, tag: &Tag, out: &mut Vec<u8>) -> Result<()> {
        let owned;
        let c = match tag {
            Tag::String(name) => {
                let mut c = Compound::new();
                c.insert("name", name.clone());
                owned = c;
                &owned
            }
            _ => compound(tag)?,
        };
        let name = c.get("name").map(string).transpose()?;
        let id = c.get("id").map(uuid_from_tag).transpose()?;
        match (id, name) {
            (Some(id), Some(name)) => {
                write_bool(out, true);
                out.extend_from_slice(&id.to_be_bytes());
                write_str(out, name);
            }
            (id, name) => {
                write_bool(out, false);
                match name {
                    Some(name) => {
                        write_bool(out, true);
                        write_str(out, name);
                    }
                    None => write_bool(out, false),
                }
                match id {
                    Some(id) => {
                        write_bool(out, true);
                        out.extend_from_slice(&id.to_be_bytes());
                    }
                    None => write_bool(out, false),
                }
            }
        }
        match c.get("properties") {
            // The map form: name → values without signatures.
            Some(Tag::Compound(map)) => {
                let mut list = Vec::new();
                for (name, values) in map.iter() {
                    for value in elements(values)?.iter() {
                        let mut p = Compound::new();
                        p.insert("name", name);
                        p.insert("value", value.clone());
                        list.push(Tag::Compound(p));
                    }
                }
                self.wire(S::List(&PROPERTY), &Tag::List(List(list)), out)?;
            }
            Some(list) => self.wire(S::List(&PROPERTY), list, out)?,
            None => write_len(out, 0),
        }
        self.fields_to_wire(SKIN_PATCH, c, out)
    }

    fn effect_to_wire(&mut self, tag: &Tag, out: &mut Vec<u8>) -> Result<()> {
        let c = compound(tag)?;
        let id = string(c.get("id").ok_or(Error::Invalid("missing effect id"))?)?;
        self.write_entry_id(names::registry::MOB_EFFECT, id, out)?;
        let mut details = c;
        for _ in 0..=crate::components::MAX_HIDDEN_EFFECTS {
            let amplifier = details.get("amplifier").map(long).transpose()?.unwrap_or(0);
            write_varint(out, i32::from(amplifier.to_le_bytes()[0]));
            write_varint(
                out,
                details.get("duration").map(int).transpose()?.unwrap_or(0),
            );
            let flag = |name: &str, default: bool| -> Result<bool> {
                Ok(details
                    .get(name)
                    .map(long)
                    .transpose()?
                    .map_or(default, |v| v != 0))
            };
            let particles = flag("show_particles", true)?;
            write_bool(out, flag("ambient", false)?);
            write_bool(out, particles);
            write_bool(out, flag("show_icon", particles)?);
            if let Some(hidden) = details.get("hidden_effect") {
                write_bool(out, true);
                details = compound(hidden)?;
            } else {
                write_bool(out, false);
                return Ok(());
            }
        }
        Err(Error::Invalid("hidden mob effects nested too deeply"))
    }
}
