//! World-local content assignments. Persist names, never mod load order.
//! Only worlds using content extensions need these files. An unknown format
//! or a changed Vanilla prefix needs an explicit migration before a write.
use crate::files;
use hybrid_data::content::ContentRegistry;
use hybrid_data::registry::Registry;
use hybrid_nbt::{Compound, List, Tag};
use std::io;
use std::path::{Path, PathBuf};

fn path(world: &Path, base: &Registry) -> PathBuf {
    // Registry ordinals can change across game versions. Escape separators
    // so a registry name always denotes one file on Windows and Unix.
    let name = base
        .name
        .replace('%', "%25")
        .replace(':', "%3a")
        .replace('/', "%2f")
        .replace('\\', "%5c");
    world
        .join("data/hybrid/content")
        .join(format!("{name}.dat"))
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Restore before enumerating mods so absent entries remain reserved.
pub fn load(world: &Path, base: &'static Registry) -> io::Result<ContentRegistry> {
    let Some(root) = files::read_gzip_nbt(&path(world, base))? else {
        return Ok(ContentRegistry::new(base));
    };
    if root.get("Format") != Some(&Tag::Int(1))
        || root.get("DataVersion") != Some(&Tag::Int(hybrid_data::version::DATA_VERSION))
        || root.get("Registry").and_then(Tag::as_str) != Some(base.name)
        || root.get("VanillaSize")
            != Some(&Tag::Int(
                i32::try_from(base.len()).map_err(io::Error::other)?,
            ))
    {
        return Err(invalid("content registry needs migration"));
    }
    let Some(Tag::List(entries)) = root.get("Entries") else {
        return Err(invalid("missing registry entries"));
    };
    let names = entries
        .0
        .iter()
        .map(Tag::as_str)
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| invalid("expected content names"))?;
    ContentRegistry::restore(base, names).map_err(invalid)
}

/// Save on the world owner before writing chunks that use these IDs. Reject
/// stale snapshots and reordered assignments even if the caller skipped load.
pub fn save(world: &Path, registry: &ContentRegistry) -> io::Result<()> {
    let base = registry.base();
    let saved = load(world, base)?;
    if !saved
        .extensions()
        .eq(registry.extensions().take(saved.extensions().len()))
    {
        return Err(invalid("cannot reassign saved content IDs"));
    }
    if saved.extensions().len() == registry.extensions().len() {
        return Ok(());
    }
    let names = registry
        .extensions()
        .map(|s| Tag::String(s.to_owned()))
        .collect();
    let root = Compound::new()
        .with("Format", 1_i32)
        .with("DataVersion", hybrid_data::version::DATA_VERSION)
        .with("Registry", base.name)
        .with(
            "VanillaSize",
            i32::try_from(base.len()).map_err(io::Error::other)?,
        )
        .with("Entries", List(names));
    files::write_gzip_nbt(&path(world, base), &root, true)
}

/// Immutable mappings shared by the region codecs of a dimension.
/// Each extension currently represents one state. Block IDs and state IDs
/// have different Vanilla prefixes, but identical extension ordinals.
#[derive(Debug)]
pub struct WorldContent {
    blocks: ContentRegistry,
    entities: ContentRegistry,
}

use hybrid_chunk::slots::WorldInfo;
use hybrid_data::{
    block::STATE_COUNT,
    registry::{BLOCK, ENTITY_TYPE},
};

impl Default for WorldContent {
    fn default() -> Self {
        Self {
            blocks: ContentRegistry::new(&BLOCK),
            entities: ContentRegistry::new(&ENTITY_TYPE),
        }
    }
}

impl WorldContent {
    pub fn load(world: &Path) -> io::Result<Self> {
        let result = Self {
            blocks: load(world, &BLOCK)?,
            entities: load(world, &ENTITY_TYPE)?,
        };
        if result.state_count()
            > 1 << hybrid_chunk::facts::ceil_log2(
                u32::try_from(STATE_COUNT).map_err(io::Error::other)?,
            )
        {
            return Err(invalid("block extensions exceed direct palette width"));
        }
        Ok(result)
    }

    pub(crate) fn for_dimension(info: &WorldInfo) -> io::Result<std::sync::Arc<Self>> {
        let suffix = crate::dimension_dir(Path::new(""), &info.dimension);
        let mut root = info.dir.as_path();
        if root.ends_with(&suffix) {
            for _ in suffix.components() {
                root = root
                    .parent()
                    .ok_or_else(|| invalid("invalid dimension directory"))?;
            }
        }
        Self::load(root).map(std::sync::Arc::new)
    }

    pub(crate) fn state_count(&self) -> u32 {
        u32::try_from(STATE_COUNT.saturating_add(self.blocks.extensions().len()))
            .unwrap_or(u32::MAX)
    }

    pub fn extension_state(&self, name: &str) -> Option<u16> {
        let offset = usize::try_from(self.blocks.id(name)?)
            .ok()?
            .checked_sub(BLOCK.len())?;
        u16::try_from(STATE_COUNT.checked_add(offset)?).ok()
    }

    pub(crate) fn extension_name(&self, state: u16) -> Option<&str> {
        let offset = usize::from(state).checked_sub(STATE_COUNT)?;
        self.blocks.name(u32::try_from(BLOCK.len() + offset).ok()?)
    }

    /// Resolve a stored entity without rewriting its payload or discarding unknown tags.
    pub fn entity_kind(&self, entity: &Compound) -> Option<u32> {
        self.entities.id(entity.get("id")?.as_str()?)
    }

    pub fn entity_nbt(&self, kind: u32, mut entity: Compound) -> io::Result<std::sync::Arc<[u8]>> {
        entity.insert(
            "id",
            self.entities
                .name(kind)
                .ok_or_else(|| invalid("unknown entity ID"))?,
        );
        let mut bytes = Vec::new();
        hybrid_nbt::write::write_network_compound(&entity, &mut bytes)
            .map_err(|_| invalid("invalid entity data"))?;
        Ok(bytes.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_data::registry::ITEM;

    #[test]
    fn reopen_preserves_missing_mod_and_rejects_reassignment() {
        let dir = std::env::temp_dir().join(format!("hybrid-content-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut entries = load(&dir, &ITEM).unwrap();
        entries.register(["example:tool"]).unwrap();
        save(&dir, &entries).unwrap();
        let mut next = load(&dir, &ITEM).unwrap();
        next.register(["another:gem"]).unwrap();
        save(&dir, &next).unwrap();
        assert!(save(&dir, &entries).is_err());
        let check = load(&dir, &ITEM).unwrap();
        assert_eq!(check.id("example:tool"), entries.id("example:tool"));
        assert_eq!(
            check.extensions().collect::<Vec<_>>(),
            ["example:tool", "another:gem"]
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
