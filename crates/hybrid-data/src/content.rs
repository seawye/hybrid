//! Per-world mod IDs extend a built-in registry without changing its wire IDs.
//! The extension is internal. A client needs a negotiated mapping before it can
//! receive mod content. Missing mods keep their slots across restarts.
use crate::registry::Registry;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Debug)]
pub struct ContentRegistry {
    base: &'static Registry,
    names: Vec<Arc<str>>,
    ids: BTreeMap<Arc<str>, u32>,
}

impl ContentRegistry {
    pub fn new(base: &'static Registry) -> Self {
        Self {
            base,
            names: Vec::new(),
            ids: BTreeMap::new(),
        }
    }

    pub fn base(&self) -> &'static Registry {
        self.base
    }

    pub fn extensions(&self) -> impl ExactSizeIterator<Item = &str> {
        self.names.iter().map(AsRef::as_ref)
    }

    pub fn id(&self, name: &str) -> Option<u32> {
        self.base
            .id(name)
            .map(u32::from)
            .or_else(|| self.ids.get(name).copied())
    }

    pub fn name(&self, id: u32) -> Option<&str> {
        let index = usize::try_from(id).ok()?;
        if let Some(name) = self.base.entries.get(index) {
            return Some(name);
        }
        self.names
            .get(index.checked_sub(self.base.len())?)
            .map(AsRef::as_ref)
    }

    /// Restore the original order, including entries of mods absent today.
    /// Duplicate names would silently shift every subsequent ID.
    pub fn restore<'a>(
        base: &'static Registry,
        names: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self, &'static str> {
        let mut result = Self::new(base);
        for name in names {
            validate(name)?;
            if result.id(name).is_some() {
                return Err("duplicate registry key");
            }
            result.append(name)?;
        }
        Ok(result)
    }

    /// Call once with all mod declarations after restoring saved names. Validate
    /// the entire batch before changing anything. Discovery order is irrelevant.
    pub fn register<'a>(
        &mut self,
        names: impl IntoIterator<Item = &'a str>,
    ) -> Result<(), &'static str> {
        let mut pending = BTreeSet::new();
        for name in names {
            validate(name)?;
            if !pending.insert(name) || self.base.id(name).is_some() {
                return Err("duplicate registry key");
            }
        }
        pending.retain(|name| !self.ids.contains_key(*name));
        self.next_id(pending.len())?;
        for name in pending {
            self.append(name)?;
        }
        Ok(())
    }

    fn next_id(&self, offset: usize) -> Result<u32, &'static str> {
        u32::try_from(
            self.base
                .len()
                .saturating_add(self.names.len())
                .saturating_add(offset),
        )
        .map_err(|_| "registry full")
    }

    fn append(&mut self, name: &str) -> Result<(), &'static str> {
        let id = self.next_id(0)?;
        let name: Arc<str> = Arc::from(name);
        self.ids.insert(Arc::clone(&name), id);
        self.names.push(name);
        Ok(())
    }
}

fn validate(name: &str) -> Result<(), &'static str> {
    let Some((namespace, path)) = name.split_once(':') else {
        return Err("missing mod namespace");
    };
    let valid =
        |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.');
    if namespace.is_empty()
        || namespace == crate::ident::MINECRAFT
        || path.is_empty()
        || !namespace.bytes().all(valid)
        || !path.bytes().all(|b| b == b'/' || valid(b))
    {
        return Err("invalid mod registry key");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::BLOCK;

    #[test]
    fn static_ids_and_saved_slots_never_move() {
        let mut r = ContentRegistry::new(&BLOCK);
        r.register(["z:rock", "a:ore"]).unwrap();
        let n = u32::try_from(BLOCK.len()).unwrap();
        assert_eq!(r.id("stone"), BLOCK.id("stone").map(u32::from));
        assert_eq!(r.name(n), Some("a:ore"));
        assert_eq!(r.id("z:rock"), Some(n + 1));
        assert!(r.register(["b:new", "Bad:key"]).is_err());
        assert_eq!(r.id("b:new"), None);
        assert!(r.register(["a:ore", "a:ore"]).is_err());
        assert!(ContentRegistry::restore(&BLOCK, ["a:ore", "a:ore"]).is_err());
        let mut next = ContentRegistry::restore(&BLOCK, r.extensions()).unwrap();
        next.register(["b:new", "a:ore"]).unwrap();
        assert_eq!(next.name(n + 1), Some("z:rock"));
        assert_eq!(next.id("b:new"), Some(n + 2));
    }
}
