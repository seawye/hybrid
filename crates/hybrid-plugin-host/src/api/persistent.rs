//! Persistent data of plugins (entities, items): keys and values ([`DataValue`]) as the
//! server stores them, an NBT tag per key.

use hybrid_abi::{Bytes, DataValue, data_limits, data_type as t};
use hybrid_nbt::Tag;

use super::{Error, Result};

/// A full key `namespace:path` of persistent data; without a namespace the id of `plugin`.
/// `None` when it is no valid resource location or too long.
pub fn qualified_key(plugin: &str, key: &str) -> Option<String> {
    let (namespace, path) = key.split_once(':').unwrap_or((plugin, key));
    let valid = |s: &str, slash: bool| {
        !s.is_empty()
            && s.bytes().all(|b| {
                b.is_ascii_lowercase()
                    || b.is_ascii_digit()
                    || matches!(b, b'_' | b'-' | b'.')
                    || (slash && b == b'/')
            })
    };
    let full = format!("{namespace}:{path}");
    (valid(namespace, false) && valid(path, true) && full.len() <= data_limits::MAX_KEY as usize)
        .then_some(full)
}

/// The full key of persistent data for the plugin whose owner-bound call runs: without a
/// namespace its id.
pub fn key(key: &str) -> Result<String> {
    let id = crate::context::calling_plugin().ok_or_else(Error::wrong_phase)?;
    let (_, plugin) = crate::Inner::resolve(id).ok_or_else(Error::wrong_phase)?;
    qualified_key(plugin.id(), key)
        .ok_or_else(|| Error::invalid(format!("{key:?} is no valid persistent data key")))
}

/// The tag of a value; refuses values over [`data_limits::MAX_VALUE`] and bytes that do not fit
/// the type.
pub fn to_tag(value: &DataValue) -> Result<Tag> {
    let bytes = if value.bytes.len == 0 {
        &[][..]
    } else if value.bytes.ptr.is_null() || value.bytes.len > data_limits::MAX_VALUE as usize {
        return Err(Error::invalid("the value is too long or null"));
    } else {
        // SAFETY: the plugin passes `len` readable bytes, valid for the call.
        unsafe { value.bytes.as_slice() }
    };
    tag(value.kind, bytes).ok_or_else(|| Error::invalid("the bytes do not fit the value's type"))
}

/// The tag of a value of type `kind` ([`t`]) from its bytes (lists and compounds as SNBT).
pub fn tag(kind: u32, bytes: &[u8]) -> Option<Tag> {
    fn array<const N: usize, T>(bytes: &[u8], f: fn([u8; N]) -> T) -> Option<Vec<T>> {
        let (chunks, rest) = bytes.as_chunks::<N>();
        rest.is_empty()
            .then(|| chunks.iter().map(|c| f(*c)).collect())
    }
    Some(match kind {
        t::BYTE => Tag::Byte(i8::from_le_bytes(bytes.try_into().ok()?)),
        t::SHORT => Tag::Short(i16::from_le_bytes(bytes.try_into().ok()?)),
        t::INT => Tag::Int(i32::from_le_bytes(bytes.try_into().ok()?)),
        t::LONG => Tag::Long(i64::from_le_bytes(bytes.try_into().ok()?)),
        t::FLOAT => Tag::Float(f32::from_le_bytes(bytes.try_into().ok()?)),
        t::DOUBLE => Tag::Double(f64::from_le_bytes(bytes.try_into().ok()?)),
        t::BYTE_ARRAY => Tag::ByteArray(array(bytes, i8::from_le_bytes)?),
        t::STRING => Tag::String(std::str::from_utf8(bytes).ok()?.to_owned()),
        t::INT_ARRAY => Tag::IntArray(array(bytes, i32::from_le_bytes)?),
        t::LONG_ARRAY => Tag::LongArray(array(bytes, i64::from_le_bytes)?),
        t::LIST | t::COMPOUND => {
            let tag = hybrid_nbt::snbt::parse(std::str::from_utf8(bytes).ok()?).ok()?;
            match (&tag, kind) {
                (Tag::List(_), t::LIST) | (Tag::Compound(_), t::COMPOUND) => tag,
                _ => return None,
            }
        }
        _ => return None,
    })
}

/// The type ([`t`]) and bytes of a tag (lists and compounds as SNBT).
pub fn bytes_of(tag: &Tag) -> (u32, Vec<u8>) {
    match tag {
        Tag::Byte(v) => (t::BYTE, v.to_le_bytes().to_vec()),
        Tag::Short(v) => (t::SHORT, v.to_le_bytes().to_vec()),
        Tag::Int(v) => (t::INT, v.to_le_bytes().to_vec()),
        Tag::Long(v) => (t::LONG, v.to_le_bytes().to_vec()),
        Tag::Float(v) => (t::FLOAT, v.to_le_bytes().to_vec()),
        Tag::Double(v) => (t::DOUBLE, v.to_le_bytes().to_vec()),
        Tag::ByteArray(v) => (
            t::BYTE_ARRAY,
            v.iter().flat_map(|b| b.to_le_bytes()).collect(),
        ),
        Tag::String(v) => (t::STRING, v.as_bytes().to_vec()),
        Tag::IntArray(v) => (
            t::INT_ARRAY,
            v.iter().flat_map(|b| b.to_le_bytes()).collect(),
        ),
        Tag::LongArray(v) => (
            t::LONG_ARRAY,
            v.iter().flat_map(|b| b.to_le_bytes()).collect(),
        ),
        Tag::List(_) | Tag::Compound(_) => (
            if matches!(tag, Tag::List(_)) {
                t::LIST
            } else {
                t::COMPOUND
            },
            hybrid_nbt::snbt::to_string(tag).into_bytes(),
        ),
    }
}

/// Hands a tag to `out` as a value.
pub fn deliver(tag: &Tag, out: &mut dyn FnMut(&DataValue)) {
    let (kind, bytes) = bytes_of(tag);
    out(&DataValue {
        kind,
        bytes: Bytes::new(&bytes),
    });
}
