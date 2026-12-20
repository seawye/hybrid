//! Packets as NBT values (`hybrid.network` `decode`/`encode` of the plugin ABI): a compound
//! with one entry per field, named as in this crate's packet definitions. Names stay the same
//! across Minecraft versions; a renamed field keeps its old name as an alias.
//!
//! Forms: integers as the smallest NBT type that holds them (`u8` as a short), floats as float
//! or double, booleans as bytes, strings and identifiers as strings, UUIDs as int arrays,
//! positions as int arrays `[x, y, z]`, vectors as double lists, text components and NBT as
//! themselves, item stacks as Vanilla saves them (`{id, count, components}`), registry ids as
//! entry names, block states as `name[property=value,..]`. An optional field is left out when
//! absent. A field of a type without such a form is a byte array of its wire bytes
//! ([`Field`]). Reading accepts any NBT number for a number.
//!
//! Decoding a plugin's value never panics; the encoded body is checked by the packet's own
//! decoder before it is used.

use std::borrow::Cow;
use std::marker::PhantomData;

use hybrid_data::block::BlockState;
use hybrid_data::registry::Registry;
use hybrid_nbt::List;
pub use hybrid_nbt::{Compound, Tag};

use crate::codec::{Error, Reader, Result};
use crate::components_nbt::RegistryNames;
use crate::item::{ComponentPatch, ItemStack};
use crate::text::Component;
use crate::types::{
    BitSet, BlockPos, GlobalPos, Identifier, LpVec3, Nbt, RawBytes, RawNbt, Uuid, Vec3,
};

/// The context of a conversion: the names of the dynamic registries.
pub type Names<'a> = &'a dyn RegistryNames;

/// A type with an NBT value form.
pub trait PacketValue: Sized {
    /// The value.
    fn to_tag(&self, names: Names<'_>) -> Tag;
    /// Reads a value; an error for a wrong shape or a value out of range.
    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self>;
    /// Whether a field of this value is written (`false` for an absent option).
    fn present(&self) -> bool {
        true
    }
    /// The value of a missing field, if it may be missing.
    fn absent() -> Option<Self> {
        None
    }
    /// The form of a list of these values.
    fn list_to_tag(items: &[Self], names: Names<'_>) -> Tag {
        Tag::List(List(items.iter().map(|v| v.to_tag(names)).collect()))
    }
    /// Reads a list of these values.
    fn list_from_tag(tag: &Tag, names: Names<'_>) -> Result<Vec<Self>> {
        match tag {
            Tag::List(l) => l.0.iter().map(|t| Self::from_tag(t, names)).collect(),
            _ => Err(Error::Invalid("expected a list")),
        }
    }
}

/// A packet with an NBT value form, derived by `#[derive(Packet)]`.
pub trait PacketFields: Sized {
    /// The fields as a compound.
    fn to_value(&self, names: Names<'_>) -> Compound;
    /// The packet from a compound.
    fn from_value(value: &Compound, names: Names<'_>) -> Result<Self>;
    /// The fields kept as wire bytes (types without a value form).
    fn wire_fields() -> Vec<&'static str>;
}

/// Writes field `name` of `value` into `c` (nothing for an absent option).
pub fn put<T: PacketValue>(c: &mut Compound, name: &str, value: &T, names: Names<'_>) {
    if value.present() {
        c.insert(name, value.to_tag(names));
    }
}

/// Reads field `name` of `c`; `missing` is the error when it is not there.
pub fn get<T: PacketValue>(
    c: &Compound,
    name: &str,
    missing: &'static str,
    names: Names<'_>,
) -> Result<T> {
    match c.get(name) {
        Some(tag) => T::from_tag(tag, names),
        None => T::absent().ok_or(Error::Invalid(missing)),
    }
}

/// Picks a field's form in `#[derive(Packet)]`: [`Structured`] for a type with a
/// [`PacketValue`] form, else [`Wire`] (its wire bytes). Called as `(&&Field::<T>::new())`.
pub struct Field<T>(PhantomData<T>);

impl<T> Field<T> {
    /// The selector.
    pub const fn new() -> Self {
        Self(PhantomData)
    }
}

impl<T> Default for Field<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> std::fmt::Debug for Field<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Field")
    }
}

/// The value form of a field (preferred).
pub trait Structured<T> {
    /// Writes the field.
    fn put_field(
        &self,
        c: &mut Compound,
        name: &str,
        v: &T,
        names: Names<'_>,
        wire: impl FnOnce(&mut Vec<u8>),
    );
    /// Reads the field.
    fn get_field(
        &self,
        c: &Compound,
        name: &str,
        missing: &'static str,
        names: Names<'_>,
        wire: impl FnOnce(&mut Reader<'_>) -> Result<T>,
    ) -> Result<T>;
    /// Whether the field has a value form.
    fn structured(&self) -> bool;
}

impl<T: PacketValue> Structured<T> for &Field<T> {
    fn put_field(
        &self,
        c: &mut Compound,
        name: &str,
        v: &T,
        names: Names<'_>,
        _: impl FnOnce(&mut Vec<u8>),
    ) {
        put(c, name, v, names);
    }

    fn get_field(
        &self,
        c: &Compound,
        name: &str,
        missing: &'static str,
        names: Names<'_>,
        _: impl FnOnce(&mut Reader<'_>) -> Result<T>,
    ) -> Result<T> {
        get(c, name, missing, names)
    }

    fn structured(&self) -> bool {
        true
    }
}

/// The wire form of a field: a byte array of its encoded bytes.
pub trait Wire<T> {
    /// Writes the field.
    fn put_field(
        &self,
        c: &mut Compound,
        name: &str,
        v: &T,
        names: Names<'_>,
        wire: impl FnOnce(&mut Vec<u8>),
    );
    /// Reads the field.
    fn get_field(
        &self,
        c: &Compound,
        name: &str,
        missing: &'static str,
        names: Names<'_>,
        wire: impl FnOnce(&mut Reader<'_>) -> Result<T>,
    ) -> Result<T>;
    /// Whether the field has a value form.
    fn structured(&self) -> bool;
}

impl<T> Wire<T> for Field<T> {
    fn put_field(
        &self,
        c: &mut Compound,
        name: &str,
        _: &T,
        _: Names<'_>,
        wire: impl FnOnce(&mut Vec<u8>),
    ) {
        let mut out = Vec::new();
        wire(&mut out);
        c.insert(name, bytes_tag(&out));
    }

    fn get_field(
        &self,
        c: &Compound,
        name: &str,
        missing: &'static str,
        _: Names<'_>,
        wire: impl FnOnce(&mut Reader<'_>) -> Result<T>,
    ) -> Result<T> {
        let bytes = tag_bytes(c.get(name).ok_or(Error::Invalid(missing))?)?;
        let mut r = Reader::new(&bytes);
        let v = wire(&mut r)?;
        if r.remaining() == 0 {
            Ok(v)
        } else {
            Err(Error::Invalid("trailing bytes in a wire field"))
        }
    }

    fn structured(&self) -> bool {
        false
    }
}

/// The name of a Rust variant in the value form: `MainHand` → `main_hand`.
pub fn snake_name(variant: &str) -> String {
    let mut out = String::with_capacity(variant.len().saturating_add(4));
    for (i, ch) in variant.char_indices() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

/// The form of variant `id` of an enum with the variants `variants` (in wire order): its snake
/// case name, or the id when out of range.
pub fn variant_tag(variants: &[&str], id: i32) -> Tag {
    usize::try_from(id)
        .ok()
        .and_then(|i| variants.get(i))
        .map_or(Tag::Int(id), |v| Tag::String(snake_name(v)))
}

/// The index of a variant by its snake case name (or its wire id).
pub fn variant_of(tag: &Tag, variants: &[&str]) -> Option<usize> {
    match tag.as_str() {
        Some(name) => variants.iter().position(|v| snake_name(v) == name),
        None => int(tag)
            .ok()
            .and_then(|i| usize::try_from(i).ok())
            .filter(|&i| i < variants.len()),
    }
}

/// Implements [`PacketValue`] for a struct by its named fields, as a compound; `field = REG`
/// writes a registry id field by entry name ([`RegistryField`]).
#[macro_export]
#[doc(hidden)]
macro_rules! value_struct {
    (@put $c:ident, $v:expr, $f:ident, $names:ident) => {
        $crate::value::put(&mut $c, stringify!($f), &$v, $names)
    };
    (@put $c:ident, $v:expr, $f:ident, $names:ident, $reg:expr) => {
        $crate::value::RegistryField::put_reg(&$v, &mut $c, stringify!($f), $reg, $names)
    };
    (@get $c:ident, $f:ident, $names:ident) => {
        $crate::value::get($c, stringify!($f), concat!("missing field ", stringify!($f)), $names)?
    };
    (@get $c:ident, $f:ident, $names:ident, $reg:expr) => {
        $crate::value::RegistryField::get_reg($c, stringify!($f), $reg, concat!("missing field ", stringify!($f)), $names)?
    };
    ($ty:ty { $($f:ident $(= $reg:expr)?),* $(,)? }) => {
        impl $crate::value::PacketValue for $ty {
            fn to_tag(&self, names: $crate::value::Names<'_>) -> $crate::value::Tag {
                #[allow(unused_mut, reason = "a struct without fields writes none")]
                let mut c = $crate::value::Compound::new();
                $($crate::value_struct!(@put c, self.$f, $f, names $(, $reg)?);)*
                $crate::value::Tag::Compound(c)
            }

            #[allow(unused_variables, reason = "a struct without fields reads none")]
            fn from_tag(tag: &$crate::value::Tag, names: $crate::value::Names<'_>) -> $crate::codec::Result<Self> {
                let c = tag.as_compound().ok_or($crate::codec::Error::Invalid("expected a compound"))?;
                Ok(Self {
                    $($f: $crate::value_struct!(@get c, $f, names $(, $reg)?),)*
                })
            }
        }
    };
}

/// Implements [`PacketFields`] (and [`PacketValue`]) for a packet with hand-written codecs by
/// its named fields.
#[macro_export]
#[doc(hidden)]
macro_rules! value_packet {
    ($ty:ty { $($f:ident $(= $reg:expr)?),* $(,)? }) => {
        $crate::value_struct!($ty { $($f $(= $reg)?),* });

        impl $crate::value::PacketFields for $ty {
            fn to_value(&self, names: $crate::value::Names<'_>) -> $crate::value::Compound {
                match $crate::value::PacketValue::to_tag(self, names) {
                    $crate::value::Tag::Compound(c) => c,
                    _ => $crate::value::Compound::new(),
                }
            }

            fn from_value(c: &$crate::value::Compound, names: $crate::value::Names<'_>) -> $crate::codec::Result<Self> {
                $crate::value::PacketValue::from_tag(&$crate::value::Tag::Compound(c.clone()), names)
            }

            fn wire_fields() -> Vec<&'static str> {
                Vec::new()
            }
        }
    };
}

/// Implements [`PacketValue`] for a fieldless enum by its variant names (in wire order).
#[macro_export]
#[doc(hidden)]
macro_rules! value_enum {
    ($ty:ident { $($variant:ident),* $(,)? }) => {
        impl $crate::value::PacketValue for $ty {
            fn to_tag(&self, _: $crate::value::Names<'_>) -> $crate::value::Tag {
                const ALL: &[$ty] = &[$($ty::$variant),*];
                let id = ALL.iter().position(|v| v == self).and_then(|p| i32::try_from(p).ok()).unwrap_or(0);
                $crate::value::variant_tag(&[$(stringify!($variant)),*], id)
            }

            fn from_tag(tag: &$crate::value::Tag, _: $crate::value::Names<'_>) -> $crate::codec::Result<Self> {
                const ALL: &[$ty] = &[$($ty::$variant),*];
                $crate::value::variant_of(tag, &[$(stringify!($variant)),*])
                    .and_then(|i| ALL.get(i).copied())
                    .ok_or($crate::codec::Error::Invalid(stringify!($ty)))
            }
        }
    };
}

/// A byte array tag of `bytes`.
pub fn bytes_tag(bytes: &[u8]) -> Tag {
    Tag::ByteArray(bytes.iter().map(|b| b.cast_signed()).collect())
}

/// The bytes of a byte array (or a list of numbers in byte range).
pub fn tag_bytes(tag: &Tag) -> Result<Vec<u8>> {
    match tag {
        Tag::ByteArray(b) => Ok(b.iter().map(|v| v.cast_unsigned()).collect()),
        Tag::List(l) => {
            l.0.iter()
                .map(|t| {
                    let v = int(t)?;
                    u8::try_from(v)
                        .or_else(|_| i8::try_from(v).map(i8::cast_unsigned))
                        .map_err(|_| Error::Invalid("byte out of range"))
                })
                .collect()
        }
        _ => Err(Error::Invalid("expected a byte array")),
    }
}

/// Any NBT integer.
pub fn int(tag: &Tag) -> Result<i64> {
    match *tag {
        Tag::Byte(v) => Ok(i64::from(v)),
        Tag::Short(v) => Ok(i64::from(v)),
        Tag::Int(v) => Ok(i64::from(v)),
        Tag::Long(v) => Ok(v),
        _ => Err(Error::Invalid("expected an integer")),
    }
}

/// Any NBT number.
#[allow(
    clippy::cast_precision_loss,
    clippy::as_conversions,
    reason = "a long as a double, like Java's NumericTag.getAsDouble"
)]
pub fn number(tag: &Tag) -> Result<f64> {
    match *tag {
        Tag::Float(v) => Ok(f64::from(v)),
        Tag::Double(v) => Ok(v),
        _ => int(tag).map(|v| v as f64),
    }
}

macro_rules! int_value {
    ($($t:ty => $tag:ident($nbt:ty)),* $(,)?) => {$(
        impl PacketValue for $t {
            fn to_tag(&self, _: Names<'_>) -> Tag {
                Tag::$tag(<$nbt>::from(*self))
            }
            fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
                <$t>::try_from(int(tag)?).map_err(|_| Error::Invalid(concat!(stringify!($t), " out of range")))
            }
        }
    )*};
}

int_value!(i16 => Short(i16), u16 => Int(i32), u32 => Long(i64));

impl PacketValue for u8 {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        Tag::Short(i16::from(*self))
    }
    fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
        u8::try_from(int(tag)?).map_err(|_| Error::Invalid("u8 out of range"))
    }
    fn list_to_tag(items: &[Self], _: Names<'_>) -> Tag {
        bytes_tag(items)
    }
    fn list_from_tag(tag: &Tag, _: Names<'_>) -> Result<Vec<Self>> {
        tag_bytes(tag)
    }
}

impl PacketValue for i8 {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        Tag::Byte(*self)
    }
    fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
        i8::try_from(int(tag)?).map_err(|_| Error::Invalid("i8 out of range"))
    }
    fn list_to_tag(items: &[Self], _: Names<'_>) -> Tag {
        Tag::ByteArray(items.to_vec())
    }
    fn list_from_tag(tag: &Tag, _: Names<'_>) -> Result<Vec<Self>> {
        tag_bytes(tag).map(|b| b.into_iter().map(u8::cast_signed).collect())
    }
}

impl PacketValue for i32 {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        Tag::Int(*self)
    }
    fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
        i32::try_from(int(tag)?).map_err(|_| Error::Invalid("i32 out of range"))
    }
    fn list_to_tag(items: &[Self], _: Names<'_>) -> Tag {
        Tag::IntArray(items.to_vec())
    }
    fn list_from_tag(tag: &Tag, names: Names<'_>) -> Result<Vec<Self>> {
        match tag {
            Tag::IntArray(v) => Ok(v.clone()),
            Tag::List(l) => l.0.iter().map(|t| Self::from_tag(t, names)).collect(),
            _ => Err(Error::Invalid("expected an int array")),
        }
    }
}

impl PacketValue for i64 {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        Tag::Long(*self)
    }
    fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
        int(tag)
    }
    fn list_to_tag(items: &[Self], _: Names<'_>) -> Tag {
        Tag::LongArray(items.to_vec())
    }
    fn list_from_tag(tag: &Tag, names: Names<'_>) -> Result<Vec<Self>> {
        match tag {
            Tag::LongArray(v) => Ok(v.clone()),
            Tag::List(l) => l.0.iter().map(|t| Self::from_tag(t, names)).collect(),
            _ => Err(Error::Invalid("expected a long array")),
        }
    }
}

impl PacketValue for bool {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        Tag::Byte(i8::from(*self))
    }
    fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
        int(tag).map(|v| v != 0)
    }
}

impl PacketValue for f32 {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        Tag::Float(*self)
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::as_conversions,
        reason = "Java's (float) cast of a double"
    )]
    fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
        number(tag).map(|v| v as f32)
    }
}

impl PacketValue for f64 {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        Tag::Double(*self)
    }
    fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
        number(tag)
    }
}

impl PacketValue for String {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        Tag::String(self.clone())
    }
    fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
        tag.as_str()
            .map(str::to_owned)
            .ok_or(Error::Invalid("expected a string"))
    }
}

impl PacketValue for Identifier {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        Tag::String(self.as_str().to_owned())
    }
    fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
        Identifier::new(
            tag.as_str()
                .ok_or(Error::Invalid("expected an identifier"))?,
        )
    }
}

impl PacketValue for Uuid {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        Tag::uuid(self.0)
    }
    fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
        if let Some(s) = tag.as_str() {
            return Uuid::parse(s).ok_or(Error::Invalid("expected a UUID"));
        }
        tag.as_uuid()
            .map(Uuid)
            .ok_or(Error::Invalid("expected a UUID"))
    }
}

impl<T: PacketValue> PacketValue for Option<T> {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        self.as_ref()
            .map_or_else(|| Tag::Compound(Compound::new()), |v| v.to_tag(names))
    }
    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        T::from_tag(tag, names).map(Some)
    }
    fn present(&self) -> bool {
        self.is_some()
    }
    fn absent() -> Option<Self> {
        Some(None)
    }
}

impl<T: PacketValue> PacketValue for Box<T> {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        (**self).to_tag(names)
    }
    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        T::from_tag(tag, names).map(Box::new)
    }
}

impl<T: PacketValue> PacketValue for Vec<T> {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        T::list_to_tag(self, names)
    }
    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        T::list_from_tag(tag, names)
    }
}

impl<T: PacketValue, const N: usize> PacketValue for [T; N] {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        T::list_to_tag(self, names)
    }
    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        <[T; N]>::try_from(T::list_from_tag(tag, names)?)
            .map_err(|_| Error::Invalid("wrong list length"))
    }
}

impl PacketValue for BlockPos {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        Tag::IntArray(vec![self.x, self.y, self.z])
    }
    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        if let Some(c) = tag.as_compound() {
            return Ok(BlockPos::new(
                get(c, "x", "missing field x", names)?,
                get(c, "y", "missing field y", names)?,
                get(c, "z", "missing field z", names)?,
            ));
        }
        let [x, y, z] = <[i32; 3]>::from_tag(tag, names)?;
        Ok(BlockPos::new(x, y, z))
    }
}

impl PacketValue for Vec3 {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        Tag::List(List(vec![
            Tag::Double(self.x),
            Tag::Double(self.y),
            Tag::Double(self.z),
        ]))
    }
    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let [x, y, z] = <[f64; 3]>::from_tag(tag, names)?;
        Ok(Vec3::new(x, y, z))
    }
}

impl PacketValue for LpVec3 {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        self.0.to_tag(names)
    }
    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        Vec3::from_tag(tag, names).map(LpVec3)
    }
}

impl PacketValue for GlobalPos {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        Tag::Compound(
            Compound::new()
                .with("dimension", self.dimension.to_tag(names))
                .with("pos", self.pos.to_tag(names)),
        )
    }
    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = tag
            .as_compound()
            .ok_or(Error::Invalid("expected a compound"))?;
        Ok(GlobalPos {
            dimension: get(c, "dimension", "missing field dimension", names)?,
            pos: get(c, "pos", "missing field pos", names)?,
        })
    }
}

impl PacketValue for RawBytes {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        bytes_tag(&self.0)
    }
    fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
        tag_bytes(tag).map(RawBytes)
    }
}

impl PacketValue for BitSet {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        bytes_tag(&self.0)
    }
    fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
        tag_bytes(tag).map(BitSet)
    }
}

impl PacketValue for Nbt {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        self.0
            .clone()
            .unwrap_or_else(|| Tag::Compound(Compound::new()))
    }
    fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
        Ok(Nbt(Some(tag.clone())))
    }
}

impl PacketValue for RawNbt {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        let mut input = self.0.as_slice();
        let mut budget = hybrid_nbt::Budget::new(
            hybrid_nbt::read::NETWORK_QUOTA,
            hybrid_nbt::read::MAX_DEPTH,
        );
        hybrid_nbt::read::read_network(&mut input, &mut budget)
            .ok()
            .flatten()
            .unwrap_or_else(|| Tag::Compound(Compound::new()))
    }
    fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
        let mut out = Vec::new();
        hybrid_nbt::write::write_network(tag, &mut out)?;
        Ok(RawNbt(out))
    }
}

impl PacketValue for Component {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        self.to_nbt()
    }
    fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
        Component::try_from_nbt(tag).map_err(|_| Error::Invalid("expected a text component"))
    }
}

impl PacketValue for crate::text::JsonComponent {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        self.0.to_tag(names)
    }
    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        Component::from_tag(tag, names).map(crate::text::JsonComponent)
    }
}

impl PacketValue for crate::types::VarIntList {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        self.0.to_tag(names)
    }
    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        Vec::from_tag(tag, names).map(crate::types::VarIntList)
    }
}

impl PacketValue for crate::types::Property {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let mut c = Compound::new();
        put(&mut c, "name", &self.name, names);
        put(&mut c, "value", &self.value, names);
        put(&mut c, "signature", &self.signature, names);
        Tag::Compound(c)
    }
    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = tag
            .as_compound()
            .ok_or(Error::Invalid("expected a compound"))?;
        Ok(crate::types::Property {
            name: get(c, "name", "missing field name", names)?,
            value: get(c, "value", "missing field value", names)?,
            signature: get(c, "signature", "missing field signature", names)?,
        })
    }
}

impl PacketValue for crate::types::GameProfile {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let mut c = Compound::new();
        put(&mut c, "id", &self.id, names);
        put(&mut c, "name", &self.name, names);
        put(&mut c, "properties", &self.properties, names);
        Tag::Compound(c)
    }
    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = tag
            .as_compound()
            .ok_or(Error::Invalid("expected a compound"))?;
        Ok(crate::types::GameProfile {
            id: get(c, "id", "missing field id", names)?,
            name: get(c, "name", "missing field name", names)?,
            properties: get(c, "properties", "missing field properties", names)?,
        })
    }
}

// ---- item stacks ----------------------------------------------------------------------------

impl PacketValue for ItemStack {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let mut c = Compound::new();
        if self.is_empty() {
            c.insert("id", hybrid_data::names::item::AIR);
            c.insert("count", Tag::Int(0));
            return Tag::Compound(c);
        }
        let id = hybrid_data::registry::ITEM
            .name(self.item)
            .unwrap_or(hybrid_data::names::item::AIR);
        c.insert("id", id);
        c.insert("count", Tag::Int(self.count));
        if let Some(patch) = self.patch() {
            let (components, wire) = patch_to_nbt(patch, names);
            if !components.is_empty() {
                c.insert("components", components);
            }
            if !wire.is_empty() {
                c.insert("wire_components", wire);
            }
        }
        Tag::Compound(c)
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = tag
            .as_compound()
            .ok_or(Error::Invalid("expected an item stack"))?;
        let id = c
            .get("id")
            .and_then(Tag::as_str)
            .ok_or(Error::Invalid("item stack without id"))?;
        let count = match c.get("count") {
            Some(t) => i32::from_tag(t, names)?,
            None => 1,
        };
        let item = hybrid_data::registry::ITEM
            .id(id)
            .ok_or(Error::Invalid("unknown item"))?;
        if item == 0 || count <= 0 {
            return Ok(ItemStack::EMPTY);
        }
        let mut stack = ItemStack::new(item, count);
        if let Some(components) = c.get("components").and_then(Tag::as_compound) {
            for (name, value) in components.iter() {
                if let Some(removed) = name.strip_prefix('!') {
                    let t = crate::components_nbt::type_by_name(removed)
                        .ok_or(Error::Invalid("unknown component type"))?;
                    stack.remove_component(t);
                } else {
                    let t = crate::components_nbt::type_by_name(name)
                        .ok_or(Error::Invalid("unknown component type"))?;
                    stack.set_component(t, crate::components_nbt::from_nbt(t, value, names)?);
                }
            }
        }
        if let Some(wire) = c.get("wire_components").and_then(Tag::as_compound) {
            for (name, value) in wire.iter() {
                let t = crate::components_nbt::type_by_name(name)
                    .ok_or(Error::Invalid("unknown component type"))?;
                let bytes = tag_bytes(value)?;
                crate::components::validate(t, &bytes, names)?;
                stack.set_component(t, bytes.into_boxed_slice());
            }
        }
        Ok(stack)
    }
}

/// The NBT form of a component patch, and the values without one as wire bytes.
fn patch_to_nbt(patch: &ComponentPatch, names: Names<'_>) -> (Compound, Compound) {
    let (mut c, wire) = components_to_nbt(patch.added.iter().map(|(t, v)| (*t, &**v)), names);
    for t in &patch.removed {
        if let Some(name) = crate::components_nbt::type_name(*t) {
            c.insert(format!("!{name}"), Compound::new());
        }
    }
    (c, wire)
}

/// Component values (type id, wire value) by type name: their NBT form, and the values without
/// one as wire bytes.
pub fn components_to_nbt<'a>(
    values: impl Iterator<Item = (u16, &'a [u8])>,
    names: Names<'_>,
) -> (Compound, Compound) {
    let mut c = Compound::new();
    let mut wire = Compound::new();
    for (t, value) in values {
        let Some(name) = crate::components_nbt::type_name(t) else {
            continue;
        };
        match crate::components_nbt::to_nbt(t, value, names) {
            Ok(tag) => c.insert(name, tag),
            Err(_) => wire.insert(name, bytes_tag(value)),
        }
    }
    (c, wire)
}

/// Component values from their forms of [`components_to_nbt`], validated.
pub fn components_from_nbt(
    components: Option<&Compound>,
    wire: Option<&Compound>,
    names: Names<'_>,
) -> Result<Vec<(u16, Box<[u8]>)>> {
    let mut out = Vec::new();
    for (name, value) in components.into_iter().flat_map(Compound::iter) {
        let t = crate::components_nbt::type_by_name(name)
            .ok_or(Error::Invalid("unknown component type"))?;
        out.push((t, crate::components_nbt::from_nbt(t, value, names)?));
    }
    for (name, value) in wire.into_iter().flat_map(Compound::iter) {
        let t = crate::components_nbt::type_by_name(name)
            .ok_or(Error::Invalid("unknown component type"))?;
        let bytes = tag_bytes(value)?;
        crate::components::validate(t, &bytes, names)?;
        out.push((t, bytes.into_boxed_slice()));
    }
    Ok(out)
}

// ---- registries and block states ------------------------------------------------------------

/// The form of id `id` of registry `registry`: the entry's name, or the id itself when the
/// registry has no such entry.
pub fn registry_to_tag(registry: &str, id: i64, names: Names<'_>) -> Tag {
    let name = usize::try_from(id)
        .ok()
        .and_then(|i| -> Option<Cow<'_, str>> {
            match Registry::by_name(registry) {
                Some(r) => r.name(u16::try_from(i).ok()?).map(Cow::Borrowed),
                None => names
                    .entry_name(registry, i)
                    .map(|n| Cow::Owned(n.into_owned())),
            }
        });
    match name {
        Some(n) => Tag::String(n.into_owned()),
        None => i32::try_from(id).map_or(Tag::Long(id), Tag::Int),
    }
}

/// The id of a registry entry by name (an id is taken as it is).
pub fn registry_from_tag(registry: &str, tag: &Tag, names: Names<'_>) -> Result<i64> {
    let Some(name) = tag.as_str() else {
        return int(tag);
    };
    let name = hybrid_data::registry::qualify(name);
    let id = match Registry::by_name(registry) {
        Some(r) => r.id(&name).map(usize::from),
        None => names.entry_id(registry, &name),
    };
    id.and_then(|i| i64::try_from(i).ok())
        .ok_or(Error::Invalid("unknown registry entry"))
}

/// The registry id field of a packet (`#[field(registry = "...")]`).
pub trait RegistryId: Copy {
    /// As a number.
    fn to_i64(self) -> i64;
    /// From a number.
    fn from_i64(v: i64) -> Result<Self>;
}

macro_rules! registry_id {
    ($($t:ty),*) => {$(
        impl RegistryId for $t {
            fn to_i64(self) -> i64 {
                i64::from(self)
            }
            fn from_i64(v: i64) -> Result<Self> {
                <$t>::try_from(v).map_err(|_| Error::Invalid("registry id out of range"))
            }
        }
    )*};
}

registry_id!(i32, u16, u8);

/// A registry id field, a list of them or an optional one, written by entry name.
pub trait RegistryField: Sized {
    /// Writes field `name` (nothing for an absent option).
    fn put_reg(&self, c: &mut Compound, name: &str, registry: &str, names: Names<'_>);
    /// Reads field `name`.
    fn get_reg(
        c: &Compound,
        name: &str,
        registry: &str,
        missing: &'static str,
        names: Names<'_>,
    ) -> Result<Self>;
}

impl<T: RegistryId> RegistryField for T {
    fn put_reg(&self, c: &mut Compound, name: &str, registry: &str, names: Names<'_>) {
        put_registry(c, name, registry, *self, names);
    }
    fn get_reg(
        c: &Compound,
        name: &str,
        registry: &str,
        missing: &'static str,
        names: Names<'_>,
    ) -> Result<Self> {
        get_registry(c, name, registry, missing, names)
    }
}

impl<T: RegistryId> RegistryField for Option<T> {
    fn put_reg(&self, c: &mut Compound, name: &str, registry: &str, names: Names<'_>) {
        if let Some(v) = self {
            put_registry(c, name, registry, *v, names);
        }
    }
    fn get_reg(
        c: &Compound,
        name: &str,
        registry: &str,
        missing: &'static str,
        names: Names<'_>,
    ) -> Result<Self> {
        if c.get(name).is_none() {
            return Ok(None);
        }
        get_registry(c, name, registry, missing, names).map(Some)
    }
}

impl<T: RegistryId> RegistryField for Vec<T> {
    fn put_reg(&self, c: &mut Compound, name: &str, registry: &str, names: Names<'_>) {
        let tags = self
            .iter()
            .map(|v| registry_tag(registry, v.to_i64(), names));
        c.insert(name, Tag::List(List(tags.collect())));
    }
    fn get_reg(
        c: &Compound,
        name: &str,
        registry: &str,
        missing: &'static str,
        names: Names<'_>,
    ) -> Result<Self> {
        let Some(Tag::List(list)) = c.get(name) else {
            return Err(Error::Invalid(missing));
        };
        list.0
            .iter()
            .map(|t| T::from_i64(registry_id(registry, t, names)?))
            .collect()
    }
}

/// The variant names of a pseudo registry `enum:a,b,c` (an enum by its names in id order).
fn enum_variants(registry: &str) -> Option<std::str::Split<'_, char>> {
    registry.strip_prefix("enum:").map(|list| list.split(','))
}

/// The form of an id of `registry` (or of [`BLOCK_STATE`], or of an `enum:a,b,c` list).
pub fn registry_tag(registry: &str, id: i64, names: Names<'_>) -> Tag {
    if let Some(mut variants) = enum_variants(registry) {
        let name = usize::try_from(id).ok().and_then(|i| variants.nth(i));
        return name.map_or_else(
            || i32::try_from(id).map_or(Tag::Long(id), Tag::Int),
            |n| Tag::String(n.to_owned()),
        );
    }
    if registry == BLOCK_STATE {
        block_state_tag(id)
    } else {
        registry_to_tag(registry, id, names)
    }
}

/// The id of `registry` (or of [`BLOCK_STATE`], or of an `enum:a,b,c` list) in `tag`.
pub fn registry_id(registry: &str, tag: &Tag, names: Names<'_>) -> Result<i64> {
    if let Some(mut variants) = enum_variants(registry) {
        let Some(name) = tag.as_str() else {
            return int(tag);
        };
        return variants
            .position(|v| v == name)
            .and_then(|i| i64::try_from(i).ok())
            .ok_or(Error::Invalid("unknown variant name"));
    }
    if registry == BLOCK_STATE {
        block_state_id(tag)
    } else {
        registry_from_tag(registry, tag, names)
    }
}

/// Writes registry id field `name`.
pub fn put_registry<T: RegistryId>(
    c: &mut Compound,
    name: &str,
    registry: &str,
    v: T,
    names: Names<'_>,
) {
    c.insert(name, registry_tag(registry, v.to_i64(), names));
}

/// Reads registry id field `name`.
pub fn get_registry<T: RegistryId>(
    c: &Compound,
    name: &str,
    registry: &str,
    missing: &'static str,
    names: Names<'_>,
) -> Result<T> {
    let tag = c.get(name).ok_or(Error::Invalid(missing))?;
    T::from_i64(registry_id(registry, tag, names)?)
}

/// The pseudo registry of block states in `#[field(registry = ..)]`.
pub const BLOCK_STATE: &str = "block_state";

/// A block state as `minecraft:oak_stairs[facing=east,half=bottom,..]` (Vanilla's
/// `BlockStateParser` form); an unknown id stays a number.
pub fn block_state_tag(id: i64) -> Tag {
    let state = u16::try_from(id)
        .ok()
        .map(BlockState)
        .filter(|s| s.is_valid());
    let Some(state) = state else {
        return i32::try_from(id).map_or(Tag::Long(id), Tag::Int);
    };
    let mut s = state.block().name().to_owned();
    let mut first = true;
    for (k, v) in state.properties() {
        s.push(if first { '[' } else { ',' });
        first = false;
        s.push_str(k);
        s.push('=');
        s.push_str(v);
    }
    if !first {
        s.push(']');
    }
    Tag::String(s)
}

/// The id of a block state in the form of [`block_state_tag`]; properties not given keep the
/// block's default.
pub fn block_state_id(tag: &Tag) -> Result<i64> {
    let Some(s) = tag.as_str() else {
        return int(tag);
    };
    let (name, props) = match s.split_once('[') {
        Some((n, rest)) => (
            n,
            rest.strip_suffix(']')
                .ok_or(Error::Invalid("block state"))?,
        ),
        None => (s, ""),
    };
    let block =
        hybrid_data::block::BlockId::by_name(name).ok_or(Error::Invalid("unknown block"))?;
    let mut state = block.default_state();
    for prop in props.split(',').filter(|p| !p.is_empty()) {
        let (k, v) = prop
            .split_once('=')
            .ok_or(Error::Invalid("block state property"))?;
        state = state
            .with_by_name(k.trim(), v.trim())
            .ok_or(Error::Invalid("unknown block state property"))?;
    }
    Ok(i64::from(state.0))
}

/// The value of a newtype packet: the compound of its one field `f0` itself.
pub fn flatten_newtype(mut c: Compound) -> Compound {
    match c.remove("f0") {
        Some(Tag::Compound(inner)) => inner,
        Some(other) => c.with("f0", other),
        None => c,
    }
}

/// The fields of a newtype packet from its value ([`flatten_newtype`]).
pub fn wrap_newtype(c: &Compound) -> Cow<'_, Compound> {
    if c.get("f0").is_some() {
        Cow::Borrowed(c)
    } else {
        Cow::Owned(Compound::new().with("f0", Tag::Compound(c.clone())))
    }
}

// ---- packets by id ----------------------------------------------------------------------------

/// A packet as its value form: decodes `body` (`id` + fields) of a packet of `state` and
/// `direction` and writes the fields. [`Error::UnknownPacket`] for a packet without a value
/// form.
pub fn decode_body(
    state: crate::State,
    direction: crate::Direction,
    body: &[u8],
    names: Names<'_>,
) -> Result<Compound> {
    let mut r = Reader::new(body);
    let id = r.varint()?;
    crate::packets::values::decode(state, direction, id, &mut r, names)
}

/// A packet body (`id` + fields) from its value form, checked by the packet's decoder.
pub fn encode_body(
    state: crate::State,
    direction: crate::Direction,
    id: i32,
    value: &Compound,
    names: Names<'_>,
) -> Result<Vec<u8>> {
    crate::packets::values::encode(state, direction, id, value, names)
}

/// Decodes one packet type from `r` into its value form.
pub fn decode_as<P: crate::Packet + PacketFields>(
    r: &mut Reader<'_>,
    names: Names<'_>,
) -> Result<Compound> {
    let p = P::decode(r)?;
    r.finish(P::ID)?;
    Ok(p.to_value(names))
}

/// Encodes one packet type from its value form and checks the body with its decoder.
pub fn encode_as<P: crate::Packet + PacketFields>(
    value: &Compound,
    names: Names<'_>,
) -> Result<Vec<u8>> {
    let p = P::from_value(value, names)?;
    let body = crate::frame::encode_body(&p);
    let mut r = Reader::new(&body);
    r.varint()?;
    P::decode(&mut r)?;
    r.finish(P::ID)?;
    Ok(body)
}
