//! The name constants of the entries of every registry (`names.rs`), and the same names for
//! the plugin SDK (`hybrid-keys`, written by `cargo xtask keys`).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use serde_json::Value;

use super::{HEADER, const_name};
use crate::{Result, read_json};

/// Rust keywords a registry path segment could be: such a module gets a `_` appended.
const KEYWORDS: &[&str] = &[
    "as", "async", "await", "box", "break", "const", "continue", "crate", "dyn", "else", "enum",
    "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
    "mut", "pub", "ref", "return", "self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "yield",
];

/// The registries of a version and their entries: the static registries (`registries.json`) and
/// the built-in entries of the data-driven ones (`dynamic_entries.json`), by registry name.
#[derive(Debug)]
pub struct Names {
    pub registries: BTreeMap<String, Vec<String>>,
    /// The built-in tags by registry name (`tags.json`), without `#`.
    pub tags: BTreeMap<String, Vec<String>>,
}

impl Names {
    /// The names of the normalised data in `data`.
    pub fn read(data: &Path) -> Result<Names> {
        let mut registries = BTreeMap::new();
        let regs = read_json(&data.join("registries.json"))?;
        for (name, r) in regs.as_object().ok_or("registries.json")? {
            registries.insert(name.clone(), strings(&r["entries"]));
        }
        let dynamic = read_json(&data.join("dynamic_entries.json"))?;
        for (name, entries) in dynamic.as_object().ok_or("dynamic_entries.json")? {
            if registries.insert(name.clone(), strings(entries)).is_some() {
                return Err(format!("{name}: both a static and a data-driven registry"));
            }
        }
        let tags = read_json(&data.join("tags.json"))?
            .as_object()
            .ok_or("tags.json")?
            .iter()
            .map(|(registry, tags)| {
                let mut names: Vec<String> = tags
                    .as_object()
                    .map(|t| t.keys().cloned().collect())
                    .unwrap_or_default();
                names.sort_unstable();
                (registry.clone(), names)
            })
            .collect();
        Ok(Names { registries, tags })
    }
}

fn strings(v: &Value) -> Vec<String> {
    let mut s: Vec<String> = v
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                // Mob effects before 1.20.2 have an unnamed placeholder at id 0.
                .filter(|e| !e.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    s.sort_unstable();
    s.dedup();
    s
}

/// The module path of a registry (`minecraft:worldgen/biome` is `worldgen::biome`).
pub fn module_path(registry: &str) -> Vec<String> {
    registry
        .strip_prefix("minecraft:")
        .unwrap_or(registry)
        .split('/')
        .map(|segment| {
            let m = segment.replace(['.', '-'], "_");
            if KEYWORDS.contains(&m.as_str()) {
                m + "_"
            } else {
                m
            }
        })
        .collect()
}

/// One constant per name, named by [`const_name`]; an error if two names give the same constant.
pub fn constants<'a>(
    registry: &str,
    names: impl IntoIterator<Item = &'a String>,
) -> Result<Vec<(String, &'a str)>> {
    let mut seen = BTreeMap::new();
    let mut out = Vec::new();
    for name in names {
        let c = const_name(name);
        if let Some(other) = seen.insert(c.clone(), name.as_str()) {
            return Err(format!("{registry}: {other} and {name} both are {c}"));
        }
        out.push((c, name.as_str()));
    }
    Ok(out)
}

/// Writes nested modules (`worldgen::biome`): `body` writes the items of one registry.
pub fn nested(
    o: &mut String,
    registries: &BTreeMap<String, Vec<String>>,
    mut body: impl FnMut(&mut String, &str, &[String], &str) -> Result<()>,
) -> Result<()> {
    let mut open: Vec<String> = Vec::new();
    for (registry, entries) in registries {
        let path = module_path(registry);
        let common = open.iter().zip(&path).take_while(|(a, b)| a == b).count();
        let common = common.min(path.len() - 1);
        while open.len() > common {
            open.pop();
            let _ = writeln!(o, "{}}}", "    ".repeat(open.len()));
        }
        for (depth, segment) in path.iter().enumerate().skip(common) {
            let indent = "    ".repeat(depth);
            if registry == crate::normalize::STRUCTURE_TEMPLATES {
                let _ = writeln!(
                    o,
                    "{indent}/// The structure templates (`data/minecraft/structure/*.nbt`), not a registry.\n{indent}pub mod {segment} {{"
                );
            } else if depth + 1 == path.len() {
                let _ = writeln!(o, "{indent}/// `{registry}`.\n{indent}pub mod {segment} {{");
            } else {
                let _ = writeln!(
                    o,
                    "{indent}/// `minecraft:{segment}/...`.\n{indent}pub mod {segment} {{"
                );
            }
            open.push(segment.clone());
        }
        body(o, registry, entries, &"    ".repeat(path.len()))?;
        open.pop();
        let _ = writeln!(o, "{}}}", "    ".repeat(open.len()));
    }
    while open.pop().is_some() {
        let _ = writeln!(o, "{}}}", "    ".repeat(open.len()));
    }
    Ok(())
}

/// `hybrid_data::names`: one `&str` constant per entry of every registry, and the registry
/// names in `registry`.
pub(super) fn generate(names: &Names) -> Result<String> {
    let mut o = String::from(HEADER);
    nested(&mut o, &names.registries, |o, registry, entries, indent| {
        for (c, name) in constants(registry, entries)? {
            let _ = writeln!(
                o,
                "{indent}/// `{name}`.\n{indent}pub const {c}: &str = {name:?};"
            );
        }
        Ok(())
    })?;
    o.push_str("\n/// The registry names.\npub mod registry {\n");
    let all: Vec<String> = names
        .registries
        .keys()
        .filter(|r| *r != crate::normalize::STRUCTURE_TEMPLATES)
        .chain(names.tags.keys())
        .cloned()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    for (c, name) in constants("registry names", &all)? {
        let _ = writeln!(o, "    /// `{name}`.\n    pub const {c}: &str = {name:?};");
    }
    o.push_str("}\n");
    Ok(o)
}

/// The registries and tags of `names.txt` of `hybrid-keys`, with the version that removed a
/// name.
type KeysList = BTreeMap<String, BTreeMap<String, Option<String>>>;

/// `names.txt` of `hybrid-keys` (the plugin SDK's names) for the names of `version`: the
/// names of `old` (the file so far) that `version` no longer has stay, marked removed.
pub fn keys_file(names: &Names, version: &str, old: &str) -> Result<String> {
    let (mut entries, mut tags) = parse_keys(old);
    let current: Vec<(&String, &Vec<String>)> = names
        .registries
        .iter()
        .filter(|(r, _)| *r != crate::normalize::STRUCTURE_TEMPLATES)
        .collect();
    merge(&mut entries, current, version);
    merge(&mut tags, names.tags.iter().collect(), version);
    let mut o = format!(
        "# @generated by `cargo xtask keys` from the Vanilla data of Minecraft {version}. Do not edit.\n\
         # A line without indent is a registry, `#registry` its tags; below it are its names, a\n\
         # name with `removed <version>` is gone since that version (deprecated in the SDK).\n"
    );
    for (prefix, list) in [("", &entries), ("#", &tags)] {
        for (registry, names) in list {
            let all: Vec<String> = names.keys().cloned().collect();
            constants(registry, &all)?;
            let _ = writeln!(o, "{prefix}{registry}");
            for (name, removed) in names {
                match removed {
                    Some(v) => {
                        let _ = writeln!(o, "  {name} removed {v}");
                    }
                    None => {
                        let _ = writeln!(o, "  {name}");
                    }
                }
            }
        }
    }
    Ok(o)
}

fn merge(list: &mut KeysList, current: Vec<(&String, &Vec<String>)>, version: &str) {
    for names in list.values_mut() {
        for removed in names.values_mut() {
            removed.get_or_insert_with(|| version.to_owned());
        }
    }
    for (registry, names) in current {
        let known = list.entry(registry.clone()).or_default();
        for name in names {
            known.insert(name.clone(), None);
        }
    }
}

fn parse_keys(text: &str) -> (KeysList, KeysList) {
    let (mut entries, mut tags) = (KeysList::new(), KeysList::new());
    let mut current: Option<&mut BTreeMap<String, Option<String>>> = None;
    for line in text.lines() {
        if line.starts_with("# ") || line.trim().is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix("  ") {
            let (name, removed) = match name.split_once(" removed ") {
                Some((n, v)) => (n, Some(v.to_owned())),
                None => (name, None),
            };
            if let Some(names) = current.as_deref_mut() {
                names.insert(name.to_owned(), removed);
            }
        } else if let Some(registry) = line.strip_prefix('#') {
            current = Some(tags.entry(registry.to_owned()).or_default());
        } else {
            current = Some(entries.entry(line.to_owned()).or_default());
        }
    }
    (entries, tags)
}
