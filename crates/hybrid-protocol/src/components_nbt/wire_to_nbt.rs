//! Conversion of component values from the wire to NBT.

use super::{
    Conv, D, F, M, MAX_ELEMENTS, PROPERTY, S, SKIN_PATCH, component_type, is_transient, list_len,
    make_list, read_tag, same, schema, type_name,
};
use crate::codec::{Error, Reader, Result};
use crate::types::MAX_STRING;
use hybrid_base::BlockPos;
use hybrid_data::names;
use hybrid_nbt::{Compound, List, Tag};

impl Conv<'_> {
    pub(super) fn value_to_nbt(&mut self, type_id: u16, r: &mut Reader<'_>) -> Result<Tag> {
        let name = type_name(type_id)
            .and_then(|n| n.strip_prefix("minecraft:"))
            .ok_or(Error::Invalid("component type"))?;
        let s = schema(name).ok_or(Error::Invalid("transient component type"))?;
        self.nbt(s, r)
    }

    fn nbt(&mut self, s: S, r: &mut Reader<'_>) -> Result<Tag> {
        Ok(match s {
            S::Unit => Tag::Compound(Compound::new()),
            S::VarInt => Tag::Int(r.varint()?),
            S::Int | S::Rgb => Tag::Int(r.i32()?),
            S::Float => Tag::Float(r.f32()?),
            S::Double => Tag::Double(r.f64()?),
            S::Bool => Tag::Byte(i8::from(r.u8()? != 0)),
            S::UByte => {
                let v = u8::try_from(r.varint()?).map_err(|_| Error::Invalid("unsigned byte"))?;
                Tag::Byte(i8::from_ne_bytes([v]))
            }
            S::Str | S::Id => Tag::String(r.string(MAX_STRING)?.to_owned()),
            S::Tag | S::Text => read_tag(r)?,
            S::Compound | S::CustomData => match read_tag(r)? {
                tag @ Tag::Compound(_) => tag,
                _ => return Err(Error::Invalid("expected compound tag")),
            },
            S::Uuid => Tag::uuid(r.u128()?),
            S::BlockPos => {
                let pos = BlockPos::from_long(r.i64()?);
                Tag::IntArray(vec![pos.x, pos.y, pos.z])
            }
            S::Enum(names) => {
                let id = usize::try_from(r.varint()?).map_err(|_| Error::Invalid("enum id"))?;
                Tag::String((*names.get(id).ok_or(Error::Invalid("enum id"))?).to_owned())
            }
            S::Sparse(names) => {
                let id = r.varint()?;
                let name = names
                    .iter()
                    .find(|(i, _)| *i == id)
                    .map(|(_, n)| *n)
                    .ok_or(Error::Invalid("enum id"))?;
                Tag::String(name.to_owned())
            }
            S::Reg(registry) => Tag::String(self.entry_name(registry, Self::read_entry_id(r)?)?),
            S::Holder(registry, direct) => {
                let id = Self::read_entry_id(r)?;
                if let Some(id) = id.checked_sub(1) {
                    Tag::String(self.entry_name(registry, id)?)
                } else {
                    let direct = direct.ok_or(Error::Invalid("inline holder not storable"))?;
                    self.nbt(*direct, r)?
                }
            }
            S::HolderSet(registry) => self.holder_set_to_nbt(registry, r)?,
            S::List(e) => {
                let n = list_len(r)?;
                let mut items = Vec::with_capacity(n);
                for _ in 0..n {
                    items.push(self.nbt(*e, r)?);
                }
                make_list(items)
            }
            S::Compact(e) => {
                let n = list_len(r)?;
                let mut items = Vec::with_capacity(n);
                for _ in 0..n {
                    items.push(self.nbt(*e, r)?);
                }
                match <[Tag; 1]>::try_from(items) {
                    Ok([one]) => one,
                    Err(items) => make_list(items),
                }
            }
            S::Fixed(n, e) => {
                let mut items = Vec::with_capacity(n);
                for _ in 0..n {
                    items.push(self.nbt(*e, r)?);
                }
                make_list(items)
            }
            S::Map(k, v) => self.map_to_nbt(k, v, r)?,
            S::Record(fields) | S::OrBare(_, fields) => {
                let mut c = Compound::new();
                self.fields_to_nbt(fields, r, &mut c)?;
                Tag::Compound(c)
            }
            S::Either(left, right) => {
                if r.u8()? != 0 {
                    self.nbt(*left, r)?
                } else {
                    self.nbt(*right, r)?
                }
            }
            S::Dispatch(registry, cases) => self.dispatch_to_nbt(registry, cases, r)?,
            S::Filterable(e) => {
                let mut c = Compound::new();
                c.insert("raw", self.nbt(*e, r)?);
                if r.u8()? != 0 {
                    c.insert("filtered", self.nbt(*e, r)?);
                }
                Tag::Compound(c)
            }
            S::Template => {
                self.deeper()?;
                let result = self.template_to_nbt(r);
                self.shallower();
                result?
            }
            S::Typed(registry) => {
                let name = self.entry_name(registry, Self::read_entry_id(r)?)?;
                let Tag::Compound(mut c) = read_tag(r)? else {
                    return Err(Error::Invalid("expected compound tag"));
                };
                c.remove("id");
                c.insert("id", name);
                Tag::Compound(c)
            }
            S::Profile => self.profile_to_nbt(r)?,
            S::Effect => self.effect_to_nbt(r)?,
            S::Exact => self.exact_to_nbt(r)?,
            S::Predicates => self.predicates_to_nbt(r)?,
            S::Container => self.container_to_nbt(r)?,
            S::NbtPredicate => match read_tag(r)? {
                tag @ Tag::Compound(_) => Tag::String(hybrid_nbt::snbt::to_string(&tag)),
                _ => return Err(Error::Invalid("expected compound tag")),
            },
        })
    }

    /// [`S::HolderSet`]: a `#tag`, one name or a list of names.
    #[inline]
    fn holder_set_to_nbt(&mut self, registry: &'static str, r: &mut Reader<'_>) -> Result<Tag> {
        let n = Self::read_entry_id(r)?;
        Ok(match n.checked_sub(1) {
            None => Tag::String(format!("#{}", r.string(MAX_STRING)?)),
            Some(count) => {
                if count > MAX_ELEMENTS || count > r.remaining() {
                    return Err(Error::Invalid("holder set size"));
                }
                let mut items = Vec::with_capacity(count);
                for _ in 0..count {
                    let id = Self::read_entry_id(r)?;
                    items.push(Tag::String(self.entry_name(registry, id)?));
                }
                match <[Tag; 1]>::try_from(items) {
                    Ok([one]) => one,
                    Err(items) => Tag::List(List(items)),
                }
            }
        })
    }

    /// [`S::Map`]: a compound by key.
    #[inline]
    fn map_to_nbt(&mut self, k: &'static S, v: &'static S, r: &mut Reader<'_>) -> Result<Tag> {
        let n = list_len(r)?;
        let mut c = Compound::with_capacity(n);
        for _ in 0..n {
            let Tag::String(key) = self.nbt(*k, r)? else {
                return Err(Error::Invalid("map key"));
            };
            let value = self.nbt(*v, r)?;
            c.insert(key, value);
        }
        Ok(Tag::Compound(c))
    }

    /// [`S::Dispatch`]: a compound with `type` and its fields.
    #[inline]
    fn dispatch_to_nbt(
        &mut self,
        registry: Option<&'static str>,
        cases: &'static [(&'static str, &'static [F])],
        r: &mut Reader<'_>,
    ) -> Result<Tag> {
        let id = Self::read_entry_id(r)?;
        let (name, fields) = if let Some(registry) = registry {
            let name = self.entry_name(registry, id)?;
            let fields = cases
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, f)| *f)
                .ok_or(Error::Invalid("dispatch type"))?;
            (name, fields)
        } else {
            let (name, fields) = cases.get(id).ok_or(Error::Invalid("dispatch type"))?;
            ((*name).to_owned(), *fields)
        };
        let mut c = Compound::new();
        c.insert("type", name);
        self.fields_to_nbt(fields, r, &mut c)?;
        Ok(Tag::Compound(c))
    }

    /// [`S::Exact`]: a compound by component type.
    #[inline]
    fn exact_to_nbt(&mut self, r: &mut Reader<'_>) -> Result<Tag> {
        let n = list_len(r)?;
        let mut c = Compound::with_capacity(n);
        self.deeper()?;
        let result = (|| -> Result<()> {
            for _ in 0..n {
                let t = component_type(r)?;
                let value = self.value_to_nbt(t, r)?;
                if !is_transient(t) {
                    let name = type_name(t).ok_or(Error::Invalid("component type"))?;
                    c.insert(name, value);
                }
            }
            Ok(())
        })();
        self.shallower();
        result?;
        Ok(Tag::Compound(c))
    }

    /// [`S::Predicates`]: a compound by predicate or component type.
    #[inline]
    fn predicates_to_nbt(&mut self, r: &mut Reader<'_>) -> Result<Tag> {
        let n = list_len(r)?;
        let mut c = Compound::with_capacity(n);
        for _ in 0..n {
            let predicate = r.u8()? != 0;
            let id = Self::read_entry_id(r)?;
            let name = if predicate {
                self.entry_name(names::registry::DATA_COMPONENT_PREDICATE_TYPE, id)?
            } else {
                let t = u16::try_from(id).map_err(|_| Error::Invalid("component type"))?;
                type_name(t)
                    .ok_or(Error::Invalid("component type"))?
                    .to_owned()
            };
            c.insert(name, read_tag(r)?);
        }
        Ok(Tag::Compound(c))
    }

    /// [`S::Container`]: `[{slot, item}]`.
    #[inline]
    fn container_to_nbt(&mut self, r: &mut Reader<'_>) -> Result<Tag> {
        let n = r.len_prefix("container slots", 256, 1)?;
        let mut items = Vec::new();
        for slot in 0..n {
            if r.u8()? != 0 {
                let mut c = Compound::new();
                c.insert(
                    "slot",
                    i32::try_from(slot).map_err(|_| Error::Invalid("slot"))?,
                );
                c.insert("item", self.nbt(S::Template, r)?);
                items.push(Tag::Compound(c));
            }
        }
        Ok(Tag::List(List(items)))
    }

    fn fields_to_nbt(&mut self, fields: &[F], r: &mut Reader<'_>, c: &mut Compound) -> Result<()> {
        for f in fields {
            match f.m {
                M::Req | M::Always(_) => {
                    let value = self.nbt(f.s, r)?;
                    c.insert(f.name, value);
                }
                M::Opt => {
                    if r.u8()? != 0 {
                        let value = self.nbt(f.s, r)?;
                        c.insert(f.name, value);
                    }
                }
                M::Def(d) => {
                    let value = self.nbt(f.s, r)?;
                    if !same(&value, &d.tag()) {
                        c.insert(f.name, value);
                    }
                }
                M::Inline => {
                    if let S::Record(inner) = f.s {
                        self.fields_to_nbt(inner, r, c)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn template_to_nbt(&mut self, r: &mut Reader<'_>) -> Result<Tag> {
        let item = self.entry_name(names::registry::ITEM, Self::read_entry_id(r)?)?;
        let count = r.varint()?;
        let mut c = Compound::new();
        c.insert("id", item);
        if count != 1 {
            c.insert("count", count);
        }
        let components = self.patch_to_nbt(r)?;
        if !components.is_empty() {
            c.insert("components", components);
        }
        Ok(Tag::Compound(c))
    }

    /// `DataComponentPatch` in its trusted wire form.
    fn patch_to_nbt(&mut self, r: &mut Reader<'_>) -> Result<Compound> {
        let added = r.len_prefix("added components", crate::components::TYPE_COUNT, 1)?;
        let removed = r.len_prefix("removed components", crate::components::TYPE_COUNT, 1)?;
        let mut c = Compound::new();
        for _ in 0..added {
            let t = component_type(r)?;
            let value = self.value_to_nbt(t, r)?;
            if !is_transient(t) {
                c.insert(type_name(t).ok_or(Error::Invalid("component type"))?, value);
            }
        }
        for _ in 0..removed {
            let t = component_type(r)?;
            if !is_transient(t) {
                let name = type_name(t).ok_or(Error::Invalid("component type"))?;
                c.insert(format!("!{name}"), Compound::new());
            }
        }
        Ok(c)
    }

    fn profile_to_nbt(&mut self, r: &mut Reader<'_>) -> Result<Tag> {
        let mut c = Compound::new();
        if r.u8()? != 0 {
            c.insert("id", self.nbt(S::Uuid, r)?);
            c.insert("name", r.string(MAX_STRING)?);
        } else {
            if r.u8()? != 0 {
                c.insert("name", r.string(MAX_STRING)?);
            }
            if r.u8()? != 0 {
                c.insert("id", self.nbt(S::Uuid, r)?);
            }
        }
        let properties = self.nbt(S::List(&PROPERTY), r)?;
        if !same(&properties, &D::EmptyList.tag()) {
            c.insert("properties", properties);
        }
        self.fields_to_nbt(SKIN_PATCH, r, &mut c)?;
        Ok(Tag::Compound(c))
    }

    fn effect_to_nbt(&mut self, r: &mut Reader<'_>) -> Result<Tag> {
        let id = self.entry_name(names::registry::MOB_EFFECT, Self::read_entry_id(r)?)?;
        let mut chain = Vec::new();
        loop {
            if chain.len() > crate::components::MAX_HIDDEN_EFFECTS {
                return Err(Error::Invalid("hidden mob effects nested too deeply"));
            }
            let amplifier = r.varint()?;
            let duration = r.varint()?;
            let ambient = r.u8()? != 0;
            let particles = r.u8()? != 0;
            let icon = r.u8()? != 0;
            let mut c = Compound::new();
            if amplifier != 0 {
                let v = u8::try_from(amplifier).map_err(|_| Error::Invalid("amplifier"))?;
                c.insert("amplifier", i8::from_ne_bytes([v]));
            }
            if duration != 0 {
                c.insert("duration", duration);
            }
            if ambient {
                c.insert("ambient", true);
            }
            if !particles {
                c.insert("show_particles", false);
            }
            c.insert("show_icon", icon);
            chain.push(c);
            if r.u8()? == 0 {
                break;
            }
        }
        let mut hidden: Option<Compound> = None;
        while let Some(mut c) = chain.pop() {
            if let Some(h) = hidden.take() {
                c.insert("hidden_effect", h);
            }
            hidden = Some(c);
        }
        let mut out = Compound::new();
        out.insert("id", id);
        for (k, v) in hidden.unwrap_or_default().iter() {
            out.insert(k, v.clone());
        }
        Ok(Tag::Compound(out))
    }

    // ---- NBT → wire ---------------------------------------------------------------------
}
