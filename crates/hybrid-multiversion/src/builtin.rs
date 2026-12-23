//! The data of the client version's own registry entries, for a client that does not confirm its
//! core pack (bots, protocol libraries): as from a Vanilla server of its version, no entry may
//! come by name only.

use std::io::Read as _;

use crate::Result;
use crate::generated::network_data::{PROTOCOLS, REGISTRIES};
use crate::io;
use hybrid_protocol::Error;
use hybrid_protocol::codec::{Reader, write_str};

/// Rewrites the `registry_data` packet `body` (with id) of a client of `protocol` into `out`,
/// with the built-in data of the entries that come without. `false` if none does.
pub(crate) fn fill(protocol: i32, body: &[u8], out: &mut Vec<u8>) -> Result<bool> {
    let Some(bit) = PROTOCOLS.iter().position(|p| *p == protocol) else {
        return Ok(false);
    };
    let mut r = Reader::new(body);
    r.varint()?;
    let registry = r.string(io::MAX_STRING)?;
    let Some((_, size, packed)) = REGISTRIES.iter().find(|d| d.0 == registry) else {
        return Ok(false);
    };
    let n = io::len(&mut r, 1 << 16, 2)?;
    let head = body.len().saturating_sub(r.remaining());
    let mut entries = Vec::with_capacity(n);
    for _ in 0..n {
        let name = r.string(io::MAX_STRING)?;
        let mut data = Vec::new();
        if r.u8()? != 0 {
            io::nbt(&mut r, &mut data)?;
        }
        entries.push((name, data));
    }
    if entries.iter().all(|e| !e.1.is_empty()) {
        return Ok(false);
    }
    let mut records = Vec::with_capacity(*size);
    flate2::read::DeflateDecoder::new(*packed)
        .read_to_end(&mut records)
        .map_err(|_| Error::Invalid("built-in registry data"))?;
    let known = records_of(&records, bit)?;
    out.clear();
    out.extend_from_slice(body.get(..head).ok_or(Error::UnexpectedEnd)?);
    for (name, data) in &entries {
        write_str(out, name);
        let data = if data.is_empty() {
            known
                .binary_search_by_key(name, |k| k.0)
                .ok()
                .and_then(|i| known.get(i))
                .map_or(&[][..], |k| k.1)
        } else {
            data
        };
        out.push(u8::from(!data.is_empty()));
        out.extend_from_slice(data);
    }
    Ok(true)
}

/// The entries (name, data) of the version with mask bit `bit`, sorted by name.
fn records_of(records: &[u8], bit: usize) -> Result<Vec<(&str, &[u8])>> {
    let mut r = Reader::new(records);
    let mut known = Vec::new();
    while r.remaining() > 0 {
        let mask = r.i32()?;
        let len = usize::try_from(r.i32()?).map_err(|_| Error::UnexpectedEnd)?;
        let name = std::str::from_utf8(r.take(len)?).map_err(|_| Error::Invalid("entry name"))?;
        let len = usize::try_from(r.i32()?).map_err(|_| Error::UnexpectedEnd)?;
        let data = r.take(len)?;
        if mask
            .checked_shr(u32::try_from(bit).unwrap_or(u32::MAX))
            .is_some_and(|m| m & 1 == 1)
        {
            known.push((name, data));
        }
    }
    Ok(known)
}
