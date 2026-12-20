//! Turns `names.txt` (written by `cargo xtask keys`) into the constants (`OUT_DIR/keys.rs`).
//!
//! `names.txt`: a line without indent names a registry (`minecraft:block`) or, with `#`, its
//! tags (`#minecraft:block`); the indented lines below are its names, a name with
//! ` removed <version>` is no longer in that version.

use std::collections::BTreeMap;
use std::fmt::Write as _;

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "box", "break", "const", "continue", "crate", "dyn", "else", "enum",
    "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
    "mut", "pub", "ref", "return", "self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "yield",
];

/// One registry's names: the name and the version that removed it.
type Names = Vec<(String, Option<String>)>;

fn main() {
    println!("cargo::rerun-if-changed=names.txt");
    let text = std::fs::read_to_string("names.txt").unwrap_or_default();
    let mut entries: BTreeMap<String, Names> = BTreeMap::new();
    let mut tags: BTreeMap<String, Names> = BTreeMap::new();
    let mut current: Option<&mut Names> = None;
    for line in text.lines() {
        if line.starts_with("# ") || line.trim().is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix("  ") {
            let (name, removed) = match name.split_once(" removed ") {
                Some((n, v)) => (n, Some(v.to_owned())),
                None => (name, None),
            };
            if let Some(list) = current.as_deref_mut() {
                list.push((name.to_owned(), removed));
            }
        } else if let Some(registry) = line.strip_prefix('#') {
            current = Some(tags.entry(registry.to_owned()).or_default());
        } else {
            current = Some(entries.entry(line.to_owned()).or_default());
        }
    }
    let mut o = String::new();
    o.push_str(
        "/// The registries, as the type parameter of [`Name`](crate::Name).\npub mod registry {\n",
    );
    for registry in entries
        .keys()
        .chain(tags.keys())
        .collect::<std::collections::BTreeSet<_>>()
    {
        let _ = writeln!(
            o,
            "    /// `{registry}`.\n    #[derive(Debug)]\n    pub enum {} {{}}",
            type_name(registry)
        );
    }
    o.push_str("}\n");
    modules(&mut o, &entries, "", "Name<R>", "use crate::Name;");
    o.push_str("/// The built-in tags of the registries (`tag::block::LOGS`).\npub mod tag {\n");
    modules(
        &mut o,
        &tags,
        "    ",
        "Name<Tag<R>>",
        "use crate::{Name, Tag};",
    );
    o.push_str("}\n");
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap_or_default()).join("keys.rs");
    if let Err(e) = std::fs::write(&out, o) {
        println!("cargo::error={}: {e}", out.display());
    }
}

/// One nested module per registry (`worldgen::biome`) with a constant per name.
fn modules(o: &mut String, registries: &BTreeMap<String, Names>, base: &str, ty: &str, uses: &str) {
    let mut open: Vec<String> = Vec::new();
    for (registry, names) in registries.iter().filter(|(_, names)| !names.is_empty()) {
        let path = module_path(registry);
        let common = open
            .iter()
            .zip(&path)
            .take_while(|(a, b)| a == b)
            .count()
            .min(path.len() - 1);
        while open.len() > common {
            open.pop();
            let _ = writeln!(o, "{base}{}}}", "    ".repeat(open.len()));
        }
        for (depth, segment) in path.iter().enumerate().skip(common) {
            let indent = format!("{base}{}", "    ".repeat(depth));
            let doc = if depth + 1 == path.len() {
                format!("`{registry}`")
            } else {
                format!("`minecraft:{segment}/...`")
            };
            let _ = writeln!(o, "{indent}/// {doc}.\n{indent}pub mod {segment} {{");
            open.push(segment.clone());
        }
        let indent = format!("{base}{}", "    ".repeat(path.len()));
        let _ = writeln!(
            o,
            "{indent}{uses}\n{indent}use crate::registry::{} as R;",
            type_name(registry)
        );
        for (name, removed) in names {
            if let Some(version) = removed {
                let _ = writeln!(
                    o,
                    "{indent}#[deprecated(note = \"not in Minecraft {version}: resolving it fails\")]"
                );
            }
            let _ = writeln!(
                o,
                "{indent}/// `{name}`.\n{indent}pub const {}: {ty} = Name::new({name:?});",
                const_name(name)
            );
        }
        open.pop();
        let _ = writeln!(o, "{base}{}}}", "    ".repeat(open.len()));
    }
    while open.pop().is_some() {
        let _ = writeln!(o, "{base}{}}}", "    ".repeat(open.len()));
    }
}

fn module_path(registry: &str) -> Vec<String> {
    registry
        .strip_prefix("minecraft:")
        .unwrap_or(registry)
        .split('/')
        .map(|s| {
            let m = s.replace(['.', '-'], "_");
            if KEYWORDS.contains(&m.as_str()) {
                m + "_"
            } else {
                m
            }
        })
        .collect()
}

/// `minecraft:worldgen/biome` is `WorldgenBiome`.
fn type_name(registry: &str) -> String {
    registry
        .strip_prefix("minecraft:")
        .unwrap_or(registry)
        .split(['/', '_', '.', '-'])
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        })
        .collect()
}

/// `minecraft:entity.horse.ambient` is `ENTITY_HORSE_AMBIENT` (as `hybrid_data::names`).
fn const_name(name: &str) -> String {
    let path = name.strip_prefix("minecraft:").unwrap_or(name);
    let mut s: String = path
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        s.insert(0, '_');
    }
    s
}
