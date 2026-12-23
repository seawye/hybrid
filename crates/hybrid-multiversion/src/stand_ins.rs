//! Stand-in blocks chosen by the server owner ([`FILE`]): which block clients of an older version
//! see in place of a server block their version lacks, over the built-in stand-ins.
//!
//! An entry names a server block and its stand-in, for every older version or for one
//! (`[versions."1.21.4".blocks]`, which wins over the general entry of the same block). Each
//! state of the block shows as the stand-in's state with the same property values where the
//! stand-in has a property of that name (or the name the entry maps it to) and the value, else
//! the stand-in's default. Entries apply only to versions that lack the block and know the
//! stand-in; everything else is skipped with one warning per entry.
//!
//! The overrides go into a copy of the block state table of the step 26.4 → 26.3 (the first
//! that maps block states), one per distinct set of overrides, shared by the connections of the
//! versions it serves: translating costs the same as with the built-in table. Without entries
//! nothing is copied.

use std::fmt::Write as _;
use std::sync::{Arc, PoisonError, RwLock};

use hybrid_data::block::{BLOCK_COUNT, BlockId, BlockState};

use crate::generated as g;
use crate::{SUPPORTED, Version};

/// The file of the server owner's stand-in blocks, next to `hybrid.toml`.
pub const FILE: &str = "multiversion-blocks.toml";

const BLOCK: &str = "minecraft:block";

/// The stand-in blocks in effect, shared by the server's connections: [`Self::load`] replaces
/// them (at the start and on a reload), new connections take the current ones.
#[derive(Debug, Clone, Default)]
pub struct StandIns(Arc<RwLock<Arc<Overrides>>>);

impl StandIns {
    /// Reads the file's text and uses its entries from now on; returns one warning per entry
    /// that was skipped (and for a file that is no valid TOML, which keeps none).
    pub fn load(&self, text: &str) -> Vec<String> {
        let mut warnings = Vec::new();
        let entries = parse(text, &mut warnings);
        let overrides = build(&entries, &mut warnings);
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(overrides);
        warnings
    }

    /// Back to the built-in stand-ins only (the file is gone).
    pub fn clear(&self) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = Arc::default();
    }

    fn current(&self) -> Arc<Overrides> {
        Arc::clone(&self.0.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// The block state table of the step 26.4 → 26.3 for clients of `protocol`, if overrides
    /// apply to them.
    pub(crate) fn blocks(&self, protocol: i32) -> Option<Arc<[u16]>> {
        self.current()
            .tables
            .iter()
            .find(|(p, _)| *p == protocol)
            .map(|(_, t)| Arc::clone(t))
    }

    /// The overrides in effect: server block, stand-in and the versions (data ids, newest
    /// first) whose clients see it.
    pub fn overridden(&self) -> Vec<(&'static str, &'static str, Vec<&'static str>)> {
        let mut out: Vec<(&'static str, &'static str, Vec<&'static str>)> = Vec::new();
        for &(protocol, source, target) in &self.current().applied {
            let Some(version) = SUPPORTED.iter().find(|v| v.protocol == protocol) else {
                continue;
            };
            let (source, target) = (source.name(), target.name());
            match out
                .iter_mut()
                .find(|(s, t, _)| *s == source && *t == target)
            {
                Some(entry) => entry.2.push(version.id),
                None => out.push((source, target, vec![version.id])),
            }
        }
        out
    }

    /// Every server block clients of `version` lack, with the block they see instead (`None`:
    /// nothing fits) and whether it is the server owner's choice.
    pub fn shown(&self, version: &Version) -> Vec<(&'static str, Option<&'static str>, bool)> {
        let overrides = self.current();
        (0..BLOCK_COUNT)
            .filter_map(|i| u16::try_from(i).ok().map(BlockId))
            .filter(|&b| !knows(version, b))
            .map(|b| {
                let chosen = overrides
                    .applied
                    .iter()
                    .find(|(p, s, _)| *p == version.protocol && *s == b);
                match chosen {
                    Some(&(_, _, target)) => (b.name(), Some(target.name()), true),
                    None => (b.name(), built_in(version, b).map(BlockId::name), false),
                }
            })
            .collect()
    }
}

/// The overrides of one reading of the file.
#[derive(Debug, Default)]
struct Overrides {
    /// Per client protocol the block state table of the step 26.4 → 26.3 with its overrides;
    /// versions with none use the built-in table.
    tables: Vec<(i32, Arc<[u16]>)>,
    /// What applies: (client protocol, server block, stand-in).
    applied: Vec<(i32, BlockId, BlockId)>,
}

/// One valid entry of the file.
#[derive(Debug)]
struct Entry {
    source: BlockId,
    target: BlockId,
    /// Source property → stand-in property, where the entry names one.
    properties: Vec<(String, String)>,
    /// The version the entry is limited to, and the name it was given.
    only: Option<(&'static Version, String)>,
}

impl Entry {
    /// The entry as the file names it, for warnings.
    fn label(&self) -> String {
        match &self.only {
            Some((_, name)) => format!("{} (versions.\"{name}\")", self.source.name()),
            None => self.source.name().to_owned(),
        }
    }
}

/// The valid entries of the file; a warning for each invalid one.
fn parse(text: &str, warnings: &mut Vec<String>) -> Vec<Entry> {
    let table: toml::Table = match text.parse() {
        Ok(t) => t,
        Err(e) => {
            warnings.push(format!(
                "{FILE} is no valid TOML, only the built-in stand-ins apply: {}",
                e.to_string().trim()
            ));
            return Vec::new();
        }
    };
    let mut out = Vec::new();
    for (key, value) in &table {
        match (key.as_str(), value) {
            ("blocks", toml::Value::Table(blocks)) => {
                entries(blocks, None, &mut out, warnings);
            }
            ("versions", toml::Value::Table(versions)) => {
                for (name, value) in versions {
                    version_entries(name, value, &mut out, warnings);
                }
            }
            _ => warnings.push(format!(
                "{FILE}: `{key}` is ignored; entries go into [blocks] or \
                 [versions.\"<version>\".blocks]"
            )),
        }
    }
    out
}

/// The entries of `[versions."<name>"]`.
fn version_entries(
    name: &str,
    value: &toml::Value,
    out: &mut Vec<Entry>,
    warnings: &mut Vec<String>,
) {
    let Some(version) = SUPPORTED.iter().find(|v| v.names.contains(&name)) else {
        let names: Vec<_> = SUPPORTED.iter().flat_map(|v| v.names.iter()).collect();
        let mut list = String::new();
        for (i, n) in names.iter().enumerate() {
            let _ = write!(list, "{}{n}", if i == 0 { "" } else { ", " });
        }
        warnings.push(format!(
            "{FILE}: versions.\"{name}\" is ignored, no supported version; supported: {list}"
        ));
        return;
    };
    let Some(table) = value.as_table() else {
        warnings.push(format!(
            "{FILE}: versions.\"{name}\" is ignored, it must be a table with `blocks`"
        ));
        return;
    };
    for (key, value) in table {
        match (key.as_str(), value) {
            ("blocks", toml::Value::Table(blocks)) => {
                entries(blocks, Some((version, name)), out, warnings);
            }
            _ => warnings.push(format!(
                "{FILE}: versions.\"{name}\".{key} is ignored; entries go into \
                 [versions.\"{name}\".blocks]"
            )),
        }
    }
}

/// The entries of one `blocks` table.
fn entries(
    blocks: &toml::Table,
    only: Option<(&'static Version, &str)>,
    out: &mut Vec<Entry>,
    warnings: &mut Vec<String>,
) {
    for (source, value) in blocks {
        match entry(source, value) {
            Ok((source, target, properties)) => out.push(Entry {
                source,
                target,
                properties,
                only: only.map(|(v, n)| (v, n.to_owned())),
            }),
            Err(e) => {
                let at = only.map_or(String::new(), |(_, n)| format!(" (versions.\"{n}\")"));
                warnings.push(format!("{FILE}: {source}{at} is skipped: {e}"));
            }
        }
    }
}

type Parsed = (BlockId, BlockId, Vec<(String, String)>);

/// One entry: `"<block>" = "<stand-in>"` or `"<block>" = { block = "<stand-in>", properties =
/// { <property> = "<stand-in property>" } }`.
fn entry(source: &str, value: &toml::Value) -> Result<Parsed, String> {
    let (target, mapping) = match value {
        toml::Value::String(target) => (target.as_str(), None),
        toml::Value::Table(t) => {
            let target = t
                .get("block")
                .and_then(toml::Value::as_str)
                .ok_or("a table entry needs `block = \"<stand-in>\"`")?;
            if let Some(key) = t
                .keys()
                .find(|k| !matches!(k.as_str(), "block" | "properties"))
            {
                return Err(format!(
                    "unknown key `{key}` (only `block` and `properties`)"
                ));
            }
            (target, t.get("properties"))
        }
        _ => return Err("the stand-in must be a block name or a table".into()),
    };
    let block = |name: &str| {
        BlockId::by_name(&hybrid_data::ident::qualify(name))
            .ok_or_else(|| format!("the server knows no block `{name}`"))
    };
    let (source, target) = (block(source)?, block(target)?);
    let mut properties = Vec::new();
    if let Some(mapping) = mapping {
        let mapping = mapping
            .as_table()
            .ok_or("`properties` must be a table like { thickness = \"thickness\" }")?;
        for (from, to) in mapping {
            let to = to
                .as_str()
                .ok_or_else(|| format!("property `{from}` must map to a property name"))?;
            if !has_property(source, from) {
                return Err(format!("{} has no property `{from}`", source.name()));
            }
            if !has_property(target, to) {
                return Err(format!("{} has no property `{to}`", target.name()));
            }
            properties.push((from.clone(), to.to_owned()));
        }
    }
    Ok((source, target, properties))
}

fn has_property(block: BlockId, name: &str) -> bool {
    block.default_state().properties().any(|(n, _)| n == name)
}

/// The overrides per version; warnings for entries that fit no version they name.
fn build(entries: &[Entry], warnings: &mut Vec<String>) -> Overrides {
    let base = g::v26_3::BLOCK_STATE.to_old;
    let mut overrides = Overrides::default();
    // Per entry: the versions that know its block, and those that lack its stand-in.
    let mut known = vec![Vec::new(); entries.len()];
    let mut unknown_target = vec![Vec::new(); entries.len()];
    // The versions whose clients pass the step 26.4 → 26.3; 26.4 has every block of the server.
    for version in SUPPORTED
        .iter()
        .filter(|v| v.protocol <= g::v26_3::PROTOCOL)
    {
        let mut chosen = Vec::new();
        for (i, e) in entries.iter().enumerate() {
            let general = match &e.only {
                Some((v, _)) if v.protocol != version.protocol => continue,
                Some(_) => false,
                None => true,
            };
            let limited = |x: &Entry| {
                x.source == e.source && x.only.as_ref().is_some_and(|(v, _)| v == &version)
            };
            if general && entries.iter().any(limited) {
                continue;
            }
            let list = if knows(version, e.source) {
                known.get_mut(i)
            } else if !knows(version, e.target) {
                unknown_target.get_mut(i)
            } else {
                None
            };
            if let Some(list) = list {
                list.push(version.id);
            } else if !chosen.iter().any(|&c: &&Entry| c.source == e.source) {
                chosen.push(e);
            }
        }
        if chosen.is_empty() {
            continue;
        }
        let mut table = base.to_vec();
        for e in &chosen {
            apply(e, base, &mut table);
            overrides
                .applied
                .push((version.protocol, e.source, e.target));
        }
        let shared = overrides.tables.iter().find(|(_, t)| **t == *table);
        let table = shared.map_or_else(|| Arc::from(table), |(_, t)| Arc::clone(t));
        overrides.tables.push((version.protocol, table));
    }
    for (i, e) in entries.iter().enumerate() {
        let applied = overrides.applied.iter().any(|&(p, s, t)| {
            s == e.source && t == e.target && e.only.as_ref().is_none_or(|(v, _)| v.protocol == p)
        });
        let lacking = unknown_target.get(i).filter(|u| !u.is_empty());
        if let Some(versions) = lacking {
            warnings.push(format!(
                "{FILE}: {} is skipped for {}: those clients lack {} too and keep the built-in \
                 stand-in",
                e.label(),
                versions.join(", "),
                e.target.name()
            ));
        } else if !applied {
            let why = match &e.only {
                Some((v, _)) if v.protocol > g::v26_3::PROTOCOL => {
                    format!("{} clients have every block of the server", v.id)
                }
                Some((v, _)) if known.get(i).is_some_and(|k| !k.is_empty()) => {
                    format!("{} clients have this block", v.id)
                }
                _ if known.get(i).is_some_and(|k| !k.is_empty()) => {
                    "every older version has this block".to_owned()
                }
                _ => "another entry of the same block applies".to_owned(),
            };
            warnings.push(format!("{FILE}: {} is skipped: {why}", e.label()));
        }
    }
    overrides
}

/// Points each state of the entry's block at the stand-in's state with the same property
/// values (where the stand-in has them).
fn apply(e: &Entry, base: &[u16], table: &mut [u16]) {
    let info = e.source.info();
    let end = info.first_state.saturating_add(info.state_count);
    for state in info.first_state..end {
        let mut target = e.target.default_state();
        for (name, value) in BlockState(state).properties() {
            let name = e
                .properties
                .iter()
                .find(|(from, _)| from == name)
                .map_or(name, |(_, to)| to.as_str());
            if let Some(next) = target.with_by_name(name, value) {
                target = next;
            }
        }
        if let (Some(slot), Some(&old)) = (
            table.get_mut(usize::from(state)),
            base.get(usize::from(target.0)),
        ) {
            *slot = old;
        }
    }
}

/// Whether clients of `version` have the server block `block` (under its own or an older
/// name), not a stand-in.
fn knows(version: &Version, block: BlockId) -> bool {
    built_in(version, block) == Some(block)
}

/// The server block clients of `version` see for `block`: itself where they have it, else its
/// built-in stand-in.
fn built_in(version: &Version, block: BlockId) -> Option<BlockId> {
    let steps = || {
        [&g::v26_4::TABLES, &g::v26_3::TABLES, &g::v26_2::TABLES]
            .into_iter()
            .chain(crate::STEPS.iter().rev().copied())
            .chain(crate::LEGACY_STEPS.iter().rev().copied())
            .filter(|t| t.protocol >= version.protocol)
    };
    let mut id = i32::from(block.0);
    for t in steps() {
        id = t.older(BLOCK, id)?;
    }
    let mut steps: Vec<_> = steps().collect();
    steps.reverse();
    for t in steps {
        id = t.newer(BLOCK, id)?;
    }
    u16::try_from(id).ok().map(BlockId)
}
