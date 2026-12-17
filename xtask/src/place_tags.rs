//! `cargo xtask place-tags`: rewrites the built-in block tag lists of
//! `crates/hybrid-game/src/block/place/tags.rs` from Vanilla's data pack.
//!
//! Each `Tag::new(<handle>, "<tag>", &[<block ids>])` there holds the tag's resolved block ids
//! (protocol ids of `minecraft:block`), which move whenever a version inserts blocks. The lists
//! are resolved from `data/minecraft/tags/block/*.json` of the server jar (nested `#tags`
//! included, optional entries of unknown blocks skipped) and the file is formatted afterwards.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::golden::{Key, vanilla_work};
use crate::{Result, read, read_json, write};

/// The file with the built-in lists, relative to the repository root.
pub const TAGS_RS: &str = "crates/hybrid-game/src/block/place/tags.rs";

/// `cargo xtask place-tags`: the lists for the pinned version.
pub fn run(root: &Path) -> Result<()> {
    let key = Key::current(root)?;
    let work = vanilla_work(root, &key)?;
    let jar = work
        .join("versions")
        .join(&key.minecraft)
        .join(format!("server-{}.jar", key.minecraft));
    let data = crate::cache::current(root)?;
    let changed = regen(root, &jar, &data.join("registries.json"))?;
    if changed.is_empty() {
        println!("place-tags: up to date");
    } else {
        println!("place-tags: rewrote {}", changed.join(", "));
    }
    Ok(())
}

/// Rewrites the lists in `<root>/TAGS_RS` from the block tags in `inner_jar` and the block ids
/// of `registries` (the data cache's `registries.json`); returns the tags whose list changed.
pub fn regen(root: &Path, inner_jar: &Path, registries: &Path) -> Result<Vec<String>> {
    let regs = read_json(registries)?;
    let blocks: BTreeMap<String, u16> = regs["minecraft:block"]["entries"]
        .as_array()
        .ok_or("registries.json: no minecraft:block entries")?
        .iter()
        .enumerate()
        .filter_map(|(i, n)| Some((n.as_str()?.to_owned(), u16::try_from(i).ok()?)))
        .collect();
    let files = block_tag_files(inner_jar)?;
    let path = root.join(TAGS_RS);
    let text = read(&path)?;
    let mut resolver = Resolver {
        files: &files,
        blocks: &blocks,
        done: BTreeMap::new(),
    };
    let mut out = String::with_capacity(text.len());
    let mut changed = Vec::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find("Tag::new(") {
        let (head, tail) = rest.split_at(start + "Tag::new(".len());
        out.push_str(head);
        let name = tail
            .split('"')
            .nth(1)
            .ok_or_else(|| format!("{TAGS_RS}: a Tag::new without a tag name"))?;
        let open = tail
            .find("&[")
            .ok_or_else(|| format!("{TAGS_RS}: {name}: no `&[`"))?
            + 2;
        let close = open
            + tail[open..]
                .find(']')
                .ok_or_else(|| format!("{TAGS_RS}: {name}: no `]`"))?;
        let ids = resolver.resolve(name)?;
        let new = ids
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        let old = tail[open..close]
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        if old != new {
            changed.push(name.to_owned());
        }
        out.push_str(&tail[..open]);
        out.push_str(&new);
        rest = &tail[close..];
    }
    out.push_str(rest);
    if !changed.is_empty() {
        write(&path, &out)?;
        crate::vanilla::run(
            Command::new("rustfmt")
                .args(["--edition", "2024"])
                .arg(&path),
        )?;
    }
    Ok(changed)
}

/// `minecraft:<tag>` → the parsed `data/minecraft/tags/block/<tag>.json` of the jar.
fn block_tag_files(inner_jar: &Path) -> Result<BTreeMap<String, Value>> {
    const DIR: &str = "data/minecraft/tags/block/";
    let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", inner_jar.display());
    let file = std::fs::File::open(inner_jar).map_err(|e| fail(&e))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| fail(&e))?;
    let names: Vec<String> = zip
        .file_names()
        .filter_map(std::result::Result::ok)
        .filter(|n| n.starts_with(DIR) && n.ends_with(".json"))
        .map(std::borrow::Cow::into_owned)
        .collect();
    let mut out = BTreeMap::new();
    for name in names {
        let mut text = String::new();
        zip.by_name(&name)
            .map_err(|e| fail(&e))?
            .read_to_string(&mut text)
            .map_err(|e| fail(&e))?;
        let json: Value = serde_json::from_str(&text).map_err(|e| format!("{name}: {e}"))?;
        let tag = &name[DIR.len()..name.len() - ".json".len()];
        out.insert(format!("minecraft:{tag}"), json);
    }
    Ok(out)
}

struct Resolver<'a> {
    files: &'a BTreeMap<String, Value>,
    blocks: &'a BTreeMap<String, u16>,
    done: BTreeMap<String, BTreeSet<u16>>,
}

impl Resolver<'_> {
    /// The block ids of a tag, nested tags included.
    fn resolve(&mut self, tag: &str) -> Result<BTreeSet<u16>> {
        if let Some(ids) = self.done.get(tag) {
            return Ok(ids.clone());
        }
        let file = self
            .files
            .get(tag)
            .ok_or_else(|| format!("block tag {tag} is not in the data pack"))?;
        let values = file["values"]
            .as_array()
            .ok_or_else(|| format!("block tag {tag}: no `values`"))?;
        let mut ids = BTreeSet::new();
        for v in values {
            let (id, required) = match v {
                Value::String(s) => (s.as_str(), true),
                _ => (
                    v["id"].as_str().unwrap_or_default(),
                    v["required"].as_bool().unwrap_or(true),
                ),
            };
            if let Some(nested) = id.strip_prefix('#') {
                ids.extend(self.resolve(nested)?);
            } else if let Some(&block) = self.blocks.get(id) {
                ids.insert(block);
            } else if required {
                return Err(format!("block tag {tag}: unknown block {id}"));
            }
        }
        self.done.insert(tag.to_owned(), ids.clone());
        Ok(ids)
    }
}
