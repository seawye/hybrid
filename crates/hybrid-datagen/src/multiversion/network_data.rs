//! The network data of the older versions' built-in registry entries, for clients that do not
//! confirm their core pack. Most entries are the same in many versions, so each distinct one is
//! stored once with the versions that have it, compressed per registry.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;

use serde_json::Value;

use super::{Facts, HEADER};
use crate::Result;

/// The generated module: the protocols by bit, then per registry its size and deflated records:
/// versions (`u32`, bit = index of the protocol), name and data, both with a `u32` length.
pub(super) fn table(kept: &[Facts]) -> Result<String> {
    let versions: Vec<(&Facts, &Value)> = kept
        .iter()
        .filter_map(|f| f.network_data.as_ref().map(|d| (f, d)))
        .collect();
    let protocols: Vec<i64> = versions.iter().map(|(f, _)| f.protocol).collect();
    // Registry → (entry, data as hex) → versions. Sorted, so similar entries lie side by side.
    let mut registries: BTreeMap<&str, BTreeMap<(&str, &str), u32>> = BTreeMap::new();
    for (i, (f, data)) in versions.iter().enumerate() {
        let bit = u32::try_from(i)
            .ok()
            .and_then(|i| 1u32.checked_shl(i))
            .ok_or("more than 32 kept versions")?;
        for (registry, entries) in data.as_object().ok_or("network_data.json: no object")? {
            let known = registries.entry(registry).or_default();
            for (name, hex) in entries.as_object().into_iter().flatten() {
                let hex = hex
                    .as_str()
                    .ok_or_else(|| format!("{}: {registry} {name}: no data", f.id))?;
                *known.entry((name, hex)).or_default() |= bit;
            }
        }
    }
    let mut o = String::from(HEADER);
    let _ = writeln!(
        o,
        "/// The versions by bit of a record's version mask.\n\
         pub static PROTOCOLS: &[i32] = &{protocols:?};\n\n\
         /// Registry, size of the records, the deflated records.\n\
         pub static REGISTRIES: &[(&str, usize, &[u8])] = &["
    );
    for (registry, entries) in &registries {
        let mut records = Vec::new();
        for ((name, hex), mask) in entries {
            records.extend_from_slice(&mask.to_be_bytes());
            for part in [name.as_bytes(), &bytes(hex)?] {
                let len = u32::try_from(part.len()).map_err(|_| "entry too long")?;
                records.extend_from_slice(&len.to_be_bytes());
                records.extend_from_slice(part);
            }
        }
        let mut deflate =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        let packed = deflate
            .write_all(&records)
            .and_then(|()| deflate.finish())
            .map_err(|e| format!("{registry}: {e}"))?;
        let _ = writeln!(o, "    ({registry:?}, {}, &{packed:?}),", records.len());
    }
    o.push_str("];\n");
    Ok(o)
}

/// The bytes of a hex string.
fn bytes(hex: &str) -> Result<Vec<u8>> {
    hex.as_bytes()
        .chunks(2)
        .map(|pair| {
            std::str::from_utf8(pair)
                .ok()
                .and_then(|p| u8::from_str_radix(p, 16).ok())
                .ok_or_else(|| "network_data.json: not hex".to_owned())
        })
        .collect()
}
