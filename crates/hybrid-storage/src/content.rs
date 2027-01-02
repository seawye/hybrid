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
