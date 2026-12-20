//! The typed handles of the built-in tags (`tags.rs`).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::{HEADER, names};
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

/// The module of a registry's tags: the last segment of its path (`minecraft:worldgen/biome`
/// is `biome`).
fn module(registry: &str) -> String {
    names::module_path(registry).pop().unwrap_or_default()
}

/// The handle type of a registry's tags (`biome` is `BiomeTag`).
fn type_name(module: &str) -> String {
    let mut s: String = module
        .trim_end_matches('_')
        .split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        })
        .collect();
    s.push_str("Tag");
    s
}

/// The typed handles of the built-in tags of every registry with tags: one constant per tag,
/// numbered in name order, the names by number, and `for_each_registry!`, which
/// `hybrid_data::tags` calls to define the handle types.
pub(super) fn generate(tags: &BTreeMap<String, Vec<String>>) -> Result<String> {
    let mut o = String::from(HEADER);
    let mut registries = Vec::new();
    let mut modules = BTreeMap::new();
    for (registry, tags) in tags {
        let module = module(registry);
        if let Some(other) = modules.insert(module.clone(), registry) {
            return Err(format!(
                "{other} and {registry} both have tag module {module}"
            ));
        }
        let ty = type_name(&module);
        let mut names: Vec<String> = tags.clone();
        names.extend(
            CODE_ONLY_TAGS
                .iter()
                .filter(|(r, _)| *r == registry)
                .map(|(_, t)| (*t).to_owned()),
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
        for (i, (c, name)) in names::constants(registry, &names)?.into_iter().enumerate() {
            let _ = writeln!(
                o,
                "    /// `#{name}`.\n    pub const {c}: {ty} = {ty}({i});"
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
        registries.push(format!("        $m!({ty}, {module}, {registry:?});"));
    }
    let _ = writeln!(
        o,
        "\n/// Calls `$m!(Type, module, \"registry\")` for every registry with tags.\n\
         macro_rules! for_each_registry {{\n    ($m:ident) => {{\n{}\n    }};\n}}\n\
         pub(crate) use for_each_registry;",
        registries.join("\n")
    );
    Ok(o)
}
