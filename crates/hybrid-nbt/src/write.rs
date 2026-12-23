//! Binary NBT writer.

use crate::{Compound, Error, List, Result, Tag, TagType, mutf8};

/// Writes a network NBT value: type byte and payload, no root name.
pub fn write_network(tag: &Tag, out: &mut Vec<u8>) -> Result<()> {
    out.push(tag.tag_type().id());
    write_payload(tag, out)
}

/// Writes a network compound (the common case for packets).
pub fn write_network_compound(c: &Compound, out: &mut Vec<u8>) -> Result<()> {
    out.push(TagType::Compound.id());
    compound::<false>(c, out)
}

/// Writes a compound in the network form as a part of a stored record (a block entity, an
/// entity). Like in a file ([`write_named`]), a string that does not fit is written empty.
pub fn write_stored_compound(c: &Compound, out: &mut Vec<u8>) -> Result<()> {
    out.push(TagType::Compound.id());
    compound::<true>(c, out)
}

/// Writes a file root: type byte, root name and compound payload. A string of more than 65535
/// bytes is written empty, as Vanilla does in files (`NbtIo.StringFallbackDataOutput`): one
/// value never keeps the whole file from being saved.
pub fn write_named(name: &str, c: &Compound, out: &mut Vec<u8>) -> Result<()> {
    out.push(TagType::Compound.id());
    string::<true>(name, out)?;
    compound::<true>(c, out)
}

/// The bytes [`write_named`] writes for the payload of `tag`, without writing them.
pub fn stored_len(tag: &Tag) -> usize {
    match tag {
        Tag::Byte(_) => 1,
        Tag::Short(_) => 2,
        Tag::Int(_) | Tag::Float(_) => 4,
        Tag::Long(_) | Tag::Double(_) => 8,
        Tag::ByteArray(v) => v.len().saturating_add(4),
        Tag::IntArray(v) => v.len().saturating_mul(4).saturating_add(4),
        Tag::LongArray(v) => v.len().saturating_mul(8).saturating_add(4),
        Tag::String(s) => stored_string_len(s),
        // At most a wrapper (type, empty name, end) around each element.
        Tag::List(l) => {
            l.0.iter()
                .map(|t| stored_len(t).saturating_add(4))
                .fold(5, usize::saturating_add)
        }
        Tag::Compound(c) => stored_compound_len(c),
    }
}

/// [`stored_len`] of a compound.
pub fn stored_compound_len(c: &Compound) -> usize {
    c.iter()
        .map(|(name, value)| {
            stored_string_len(name)
                .saturating_add(stored_len(value))
                .saturating_add(1)
        })
        .fold(1, usize::saturating_add)
}

fn stored_string_len(s: &str) -> usize {
    let len = mutf8::encoded_len(s);
    2_usize.saturating_add(if len > usize::from(u16::MAX) { 0 } else { len })
}

/// Writes a Java `writeUTF` string.
pub fn write_string(s: &str, out: &mut Vec<u8>) -> Result<()> {
    string::<false>(s, out)
}

/// `EMPTY`: a string that does not fit is written empty instead of being an error.
fn string<const EMPTY: bool>(s: &str, out: &mut Vec<u8>) -> Result<()> {
    let bytes = mutf8::encode(s);
    let Ok(len) = u16::try_from(bytes.len()) else {
        if EMPTY {
            out.extend_from_slice(&[0, 0]);
            return Ok(());
        }
        return Err(Error::StringTooLong);
    };
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&bytes);
    Ok(())
}

fn write_len(n: usize, out: &mut Vec<u8>) -> Result<()> {
    let n = i32::try_from(n).map_err(|_| Error::InvalidLength)?;
    out.extend_from_slice(&n.to_be_bytes());
    Ok(())
}

/// Writes the payload of `tag` without its type byte.
pub fn write_payload(tag: &Tag, out: &mut Vec<u8>) -> Result<()> {
    payload::<false>(tag, out)
}

fn payload<const EMPTY: bool>(tag: &Tag, out: &mut Vec<u8>) -> Result<()> {
    match tag {
        Tag::Byte(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Short(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Float(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Double(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::ByteArray(v) => {
            write_len(v.len(), out)?;
            out.extend(v.iter().map(|b| b.to_be_bytes()[0]));
        }
        Tag::IntArray(v) => {
            write_len(v.len(), out)?;
            for x in v {
                out.extend_from_slice(&x.to_be_bytes());
            }
        }
        Tag::LongArray(v) => {
            write_len(v.len(), out)?;
            for x in v {
                out.extend_from_slice(&x.to_be_bytes());
            }
        }
        Tag::String(s) => string::<EMPTY>(s, out)?,
        Tag::List(l) => list::<EMPTY>(l, out)?,
        Tag::Compound(c) => compound::<EMPTY>(c, out)?,
    }
    Ok(())
}

fn list<const EMPTY: bool>(l: &List, out: &mut Vec<u8>) -> Result<()> {
    let ty = l.element_type();
    out.push(ty.id());
    write_len(l.0.len(), out)?;
    for item in &l.0 {
        match item {
            // Like Vanilla: in a compound list, elements that are not plain compounds are
            // wrapped as {"": value} so that mixed lists and wrapper-shaped compounds round-trip.
            Tag::Compound(c) if ty != TagType::Compound || c.as_list_wrapper().is_none() => {
                compound::<EMPTY>(c, out)?;
            }
            _ if ty == TagType::Compound => {
                out.push(item.tag_type().id());
                string::<EMPTY>("", out)?;
                payload::<EMPTY>(item, out)?;
                out.push(TagType::End.id());
            }
            _ => payload::<EMPTY>(item, out)?,
        }
    }
    Ok(())
}

fn compound<const EMPTY: bool>(c: &Compound, out: &mut Vec<u8>) -> Result<()> {
    for (name, value) in c.iter() {
        out.push(value.tag_type().id());
        string::<EMPTY>(name, out)?;
        payload::<EMPTY>(value, out)?;
    }
    out.push(TagType::End.id());
    Ok(())
}
