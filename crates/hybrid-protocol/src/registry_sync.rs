//! Hybrid-only configuration extension. This does not implement Fabric registry
//! sync or authorize sending modded play packets. Both peers need the same
//! built-in tables. The request identifies the base by name and entry count.
//! The reply echoes that header then lists extension names in numeric ID order.

use crate::codec::{write_len, write_str};
use crate::packets::configuration::{clientbound, serverbound};
use crate::types::{Identifier, RawBytes};
use crate::{Error, Reader, Result};
use hybrid_data::content::ContentRegistry;
use hybrid_data::registry::Registry;

pub const CHANNEL: &str = "hybrid:registry_sync_v1";
const MAX_BYTES: usize = 1_048_576;
const MAX_ENTRIES: usize = 65_536;
const MAX_KEY: usize = 1024;

pub fn request(base: &Registry) -> Result<serverbound::CustomPayload> {
    let mut bytes = Vec::new();
    write_str(&mut bytes, base.name);
    write_len(&mut bytes, base.len());
    Ok(serverbound::CustomPayload {
        channel: Identifier::new(CHANNEL)?,
        data: RawBytes(bytes),
    })
}

pub fn response(registry: &ContentRegistry) -> Result<clientbound::CustomPayload> {
    let header = request(registry.base())?;
    let mut bytes = header.data.0;
    let names = registry.extensions();
    if names.len() > MAX_ENTRIES {
        return Err(Error::Invalid("too many registry extensions"));
    }
    write_len(&mut bytes, names.len());
    for name in names {
        if name.len() > MAX_KEY {
            return Err(Error::Invalid("registry key too long"));
        }
        write_str(&mut bytes, name);
        if bytes.len() > MAX_BYTES {
            return Err(Error::Invalid("registry payload too large"));
        }
    }
    Ok(clientbound::CustomPayload {
        channel: header.channel,
        data: RawBytes(bytes),
    })
}

pub fn decode(
    base: &'static Registry,
    packet: &clientbound::CustomPayload,
) -> Result<ContentRegistry> {
    if packet.channel.as_str() != CHANNEL || packet.data.0.len() > MAX_BYTES {
        return Err(Error::Invalid("registry payload"));
    }
    let header = request(base)?;
    let body = packet
        .data
        .0
        .strip_prefix(header.data.0.as_slice())
        .ok_or(Error::Invalid("registry base mismatch"))?;
    let mut reader = Reader::new(body);
    let count = reader.len_prefix("registry extensions", MAX_ENTRIES, 4)?;
    let mut names = Vec::with_capacity(count);
    for _ in 0..count {
        names.push(reader.string(MAX_KEY)?);
    }
    if reader.remaining() != 0 {
        return Err(Error::Invalid("trailing registry bytes"));
    }
    ContentRegistry::restore(base, names).map_err(Error::Invalid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_data::registry::{BLOCK, ITEM};

    #[test]
    fn client_preserves_saved_order_and_checks_base() {
        let registry = ContentRegistry::restore(&BLOCK, ["z:missing", "a:ore"]).unwrap();
        let mut packet = response(&registry).unwrap();
        let restored = decode(&BLOCK, &packet).unwrap();
        assert_eq!(restored.id("a:ore"), registry.id("a:ore"));
        assert_eq!(restored.id("stone"), registry.id("stone"));
        assert!(decode(&ITEM, &packet).is_err());
        packet.data.0.push(0);
        assert!(decode(&BLOCK, &packet).is_err());
    }

    #[test]
    fn client_rejects_duplicate_and_truncated_entries() {
        let mut packet = response(&ContentRegistry::new(&BLOCK)).unwrap();
        packet.data.0.pop();
        write_len(&mut packet.data.0, 2);
        write_str(&mut packet.data.0, "a:ore");
        assert!(decode(&BLOCK, &packet).is_err());
        write_str(&mut packet.data.0, "a:ore");
        assert!(decode(&BLOCK, &packet).is_err());
    }
}
