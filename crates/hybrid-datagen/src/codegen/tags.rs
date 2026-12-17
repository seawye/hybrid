//! The typed handles of the built-in tags (`tags.rs`).

use std::fmt::Write as _;

use serde_json::Value;

use super::{HEADER, const_name};
use crate::Result;

/// Tags Vanilla's code names (`BlockTags`, ...) that its data pack does not define: empty
/// unless a data pack adds them.
const CODE_ONLY_TAGS: &[(&str, &str)] = &[
    (
        "minecraft:block",
        "minecraft:consumable_does_not_teleport_to",
    ),
    ("minecraft:block", "minecraft:drop_down"),
];

/// The typed handles of the built-in tags of the registries code tests: one constant per tag,
/// numbered in name order, and the names by number.
pub(super) fn generate(t: &Value) -> Result<String> {
    let mut o = String::from(HEADER);
    for (registry, module, ty) in [
        ("minecraft:item", "item", "ItemTag"),
        ("minecraft:block", "block", "BlockTag"),
        ("minecraft:entity_type", "entity_type", "EntityTypeTag"),
    ] {
        let tags = t[registry]
            .as_object()
            .ok_or_else(|| format!("tags.json: no {registry} tags"))?;
        let mut names: Vec<&str> = tags.keys().map(String::as_str).collect();
        names.extend(
            CODE_ONLY_TAGS
                .iter()
                .filter(|(r, _)| *r == registry)
                .map(|(_, t)| *t),
        );
        names.sort_unstable();
        names.dedup();
        if names.len() > usize::from(u16::MAX) {
            return Err(format!("{registry}: too many tags for a u16 index"));
        }
        let _ = writeln!(
            o,
            "\n/// The built-in `{registry}` tags.\npub mod {module} {{\n    use crate::tags::{ty};"
        );
        for (i, name) in names.iter().enumerate() {
            let _ = writeln!(
                o,
                "    /// `#{name}`.\n    pub const {}: {ty} = {ty}({i});",
                const_name(name)
            );
        }
        let _ = writeln!(
            o,
            "    /// The tag names by number (sorted).\n    pub static NAMES: [&str; {}] = [",
            names.len()
        );
        for n in &names {
            let _ = writeln!(o, "        {n:?},");
        }
        o.push_str("    ];\n}\n");
    }
    Ok(o)
}
