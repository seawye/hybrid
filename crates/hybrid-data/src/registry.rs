//! Static (built-in) registries with their protocol ids.
//!
//! One `static` per registry, named after it (`BLOCK`, `ITEM`, `WORLDGEN_BIOME_SOURCE`, …), and
//! [`ALL`] with every registry sorted by name.

pub use crate::generated::registries::*;

/// A static registry: entry names in protocol id order.
#[derive(Debug)]
pub struct Registry {
    pub name: &'static str,
    /// Id of the registry itself in `minecraft:root`.
    pub protocol_id: u32,
    /// Default entry of a defaulted registry.
    pub default: Option<&'static str>,
    /// Entry names; the index is the protocol id.
    pub entries: &'static [&'static str],
    /// Entry ids sorted by name, for lookups.
    pub sorted: &'static [u16],
}

pub use crate::ident::{
    HolderSetRef, MINECRAFT, is_identifier, qualify, qualify_entry, split_identifier,
};

/// `entry` compared byte by byte with `namespace:path`, without joining them.
fn joined_cmp(entry: &[u8], namespace: &str, path: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let mut rest = entry;
    for part in [namespace.as_bytes(), b":", path.as_bytes()] {
        let (head, tail) = rest.split_at(part.len().min(rest.len()));
        match head.cmp(part) {
            Ordering::Equal => rest = tail,
            other => return other,
        }
    }
    if rest.is_empty() {
        Ordering::Equal
    } else {
        Ordering::Greater
    }
}

impl Registry {
    /// Protocol id of `name`, read as a Vanilla identifier (`Identifier.parse`): without a
    /// namespace (`stone`, `:stone`) it is `minecraft:stone`.
    pub fn id(&self, name: &str) -> Option<u16> {
        let (namespace, path) = split_identifier(name);
        let i = if namespace.len() + 1 + path.len() == name.len() {
            // Written with its namespace: compare the name as it is.
            self.sorted
                .binary_search_by(|&i| self.entries[usize::from(i)].cmp(name))
        } else {
            self.sorted.binary_search_by(|&i| {
                joined_cmp(self.entries[usize::from(i)].as_bytes(), namespace, path)
            })
        }
        .ok()?;
        Some(self.sorted[i])
    }

    /// Name of the entry with protocol id `id`.
    #[inline]
    pub fn name(&self, id: u16) -> Option<&'static str> {
        self.entries.get(usize::from(id)).copied()
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Looks a registry up by name, e.g. `minecraft:block`.
    pub fn by_name(name: &str) -> Option<&'static Registry> {
        ALL.binary_search_by(|r| r.name.cmp(name))
            .ok()
            .map(|i| ALL[i])
    }
}

#[cfg(test)]
mod tests {
    use super::qualify;

    /// `Identifier.parse`: no namespace or an empty one is `minecraft`.
    #[test]
    fn qualify_like_identifier_parse() {
        assert_eq!(qualify("stone"), "minecraft:stone");
        assert_eq!(qualify(":stone"), "minecraft:stone");
        assert_eq!(qualify("minecraft:stone"), "minecraft:stone");
        assert_eq!(qualify("pack:a/b"), "pack:a/b");
        assert!(matches!(qualify("pack:a"), std::borrow::Cow::Borrowed(_)));
    }

    /// A name without its namespace finds every entry like the full name.
    #[test]
    fn short_names_find_every_entry() {
        let registry = &super::ENTITY_TYPE;
        for (i, full) in registry.entries.iter().enumerate() {
            let short = full.strip_prefix("minecraft:").unwrap_or(full);
            let id = u16::try_from(i).ok();
            assert_eq!(registry.id(short), id, "{short}");
            assert_eq!(registry.id(&format!(":{short}")), id, "{short}");
            assert_eq!(registry.id(full), id, "{full}");
        }
        for missing in ["", "minecraft", "zzz", "aaa", "pig_", "minecraft:"] {
            assert_eq!(registry.id(missing), None, "{missing}");
        }
    }
}
