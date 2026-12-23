//! Translations every step needs in the same way, driven by the step's [`Tables`]: the
//! synchronised registries and tags of the configuration, sounds, statistics, the command tree.
#![allow(
    clippy::cast_possible_truncation,
    reason = "wire format conversion: values are clamped to the target type's range first"
)]

use crate::Result;
use crate::chunk::{self, Kind};
use crate::io;
use crate::step::V1_21_2;
use crate::table::{OldTag, OldTagSource, Remap, Tables, similar};
use hybrid_nbt::Tag;
use hybrid_protocol::Error;
use hybrid_protocol::codec::{Reader, write_str, write_varint};

/// A synchronised registry as the client knows it: newer index → older index.
#[derive(Debug)]
pub(crate) struct Dynamic {
    pub registry: String,
    pub to_old: Vec<i32>,
    /// Per newer entry: the older version lacks it and `to_old` holds a stand-in.
    pub fallback: Vec<bool>,
    pub old_len: usize,
    /// The older version's entries by older index.
    pub names: Vec<String>,
}

/// The synchronised registries one connection was sent (one step's view).
#[derive(Debug, Default)]
pub(crate) struct Registries {
    pub dynamic: Vec<Dynamic>,
    /// Registries whose data the older version does not synchronise, with their entry names.
    pub dropped: Vec<(String, Vec<String>)>,
    /// The stonecutter of a client before 1.21.2 (step 1.21.1 ↔ 1.21.2).
    pub cutter: crate::recipe::Cutter,
    /// What the steps below 1.20.5 keep.
    pub legacy: crate::legacy::Shared,
    /// The item tags (newer ids) of the step 1.21.1 ↔ 1.21.2: its old recipes list the items
    /// of the tags the displays name.
    pub item_tags: std::collections::HashMap<String, Vec<i32>>,
    /// The lowest block of each dimension type (newer ids) and of the client's current one
    /// (the overworld's until known): chunk packets only count sections from there.
    pub dimension_min_y: Vec<i32>,
    pub min_y: Option<i32>,
}

impl Registries {
    pub(crate) fn get(&self, registry: &str) -> Option<&Dynamic> {
        self.dynamic.iter().find(|d| d.registry == registry)
    }

    /// The entry names of a registry the older version does not synchronise.
    pub(crate) fn dropped(&self, registry: &str) -> Option<&[String]> {
        self.dropped
            .iter()
            .find(|d| d.0 == registry)
            .map(|d| d.1.as_slice())
    }

    /// The older index of a newer index of a synchronised registry (the same if the registry
    /// was not sent).
    pub(crate) fn older(&self, registry: &str, id: i32) -> Option<i32> {
        match self.get(registry) {
            Some(d) => d.to_old.get(usize::try_from(id).ok()?).copied(),
            None => Some(id),
        }
    }

    /// Paletted container sizes of biomes.
    pub(crate) fn biome_kind(&self) -> Kind {
        let (new, old) = self
            .get("minecraft:worldgen/biome")
            .map_or((64, 64), |d| (d.to_old.len(), d.old_len));
        Kind {
            entries: 64,
            max_indirect: 3,
            global_new: chunk::global_bits(new),
            global_old: chunk::global_bits(old),
        }
    }

    /// Newer biome id → older biome id.
    pub(crate) fn biome_map(&self) -> impl Fn(i32) -> i32 + '_ {
        let d = self.get("minecraft:worldgen/biome");
        move |id| match d {
            Some(d) => usize::try_from(id)
                .ok()
                .and_then(|i| d.to_old.get(i))
                .copied()
                .unwrap_or(0),
            None => id,
        }
    }

    /// `registry_data`: registries the older version does not synchronise are dropped; entries
    /// it does not have built in are left out unless they come with data it can read
    /// ([`crate::entry`]). Later ids follow.
    pub(crate) fn registry_data(
        &mut self,
        t: &Tables,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
    ) -> Result<bool> {
        let registry = r.string(io::MAX_STRING)?.to_owned();
        let n = io::len(r, 1 << 16, 2)?;
        let known = t.synchronized.iter().find(|(n, _)| *n == registry);
        let dimensions = registry == "minecraft:dimension_type";
        if dimensions {
            self.dimension_min_y.clear();
        }
        let mut entries = Vec::new();
        let mut names = Vec::with_capacity(n);
        let mut kept = Vec::with_capacity(n);
        for _ in 0..n {
            let name = r.string(io::MAX_STRING)?.to_owned();
            let start = r.rest();
            let has_data = r.u8()? != 0;
            // The data in the older format where it changed; `None` where the older version
            // cannot read it (then by name if it has the entry built in).
            let mut data = Some(None);
            let mut min_y = None;
            if has_data && known.is_some() {
                if let Some(mut tag) = crate::legacy::read_tag(r)? {
                    if let Tag::Compound(c) = &tag
                        && let Some(Tag::Int(y)) = c.get("min_y")
                    {
                        min_y = Some(*y);
                    }
                    let before = tag.clone();
                    data = crate::entry::to_old(t, &registry, &mut tag)
                        .then(|| (tag != before).then_some(tag));
                }
            } else if has_data {
                let mut skip = Vec::new();
                io::nbt(r, &mut skip)?;
            }
            if dimensions {
                // Built in: the Vanilla heights.
                let vanilla = match name.as_str() {
                    "minecraft:the_nether" | "minecraft:the_end" => 0,
                    _ => -64,
                };
                self.dimension_min_y.push(min_y.unwrap_or(vanilla));
            }
            let len = start.len().saturating_sub(r.remaining());
            let built_in = known.is_some_and(|(_, k)| k.binary_search(&name.as_str()).is_ok());
            let keep = known.is_some() && (has_data && data.is_some() || built_in);
            if keep {
                write_str(&mut entries, &name);
                match data {
                    Some(None) => {
                        entries.extend_from_slice(start.get(..len).ok_or(Error::UnexpectedEnd)?);
                    }
                    Some(Some(tag)) => {
                        entries.push(1);
                        hybrid_nbt::write::write_network(&tag, &mut entries)?;
                    }
                    None => entries.push(0),
                }
            }
            kept.push(keep);
            names.push(name);
        }
        if known.is_none() {
            self.dropped.retain(|d| d.0 != registry);
            self.dropped.push((registry, names));
            return Ok(false);
        }
        let kept_names: Vec<&str> = names
            .iter()
            .zip(&kept)
            .filter(|(_, k)| **k)
            .map(|(n, _)| n.as_str())
            .collect();
        let mut to_old = Vec::with_capacity(n);
        let fallback = kept.iter().map(|k| !k).collect();
        let mut next = 0i32;
        for (name, keep) in names.iter().zip(&kept) {
            if *keep {
                to_old.push(next);
                next = next.saturating_add(1);
            } else {
                let fallback = similar(name, kept_names.iter().copied())
                    .and_then(|s| kept_names.iter().position(|k| *k == s))
                    .and_then(|i| i32::try_from(i).ok())
                    .unwrap_or(0);
                to_old.push(fallback);
            }
        }
        write_str(out, &registry);
        io::write_len(out, kept_names.len());
        out.extend_from_slice(&entries);
        let old_len = kept_names.len();
        let names = kept_names.iter().map(|n| (*n).to_owned()).collect();
        self.dynamic.retain(|d| d.registry != registry);
        self.dynamic.push(Dynamic {
            registry,
            to_old,
            fallback,
            old_len,
            names,
        });
        Ok(true)
    }

    /// `update_tags`: ids follow the older registries; registries it lacks are left out. Keeps
    /// the item tags in the step 1.21.1 ↔ 1.21.2 ([`Registries::item_tags`]).
    pub(crate) fn update_tags(
        &mut self,
        t: &Tables,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
    ) -> Result<()> {
        let items = self.tags(t, r, out)?;
        if t.protocol < V1_21_2 && t.next_protocol >= V1_21_2 {
            self.item_tags = items;
        }
        Ok(())
    }

    /// `update_tags` (see [`Registries::update_tags`]); returns the item tags with the newer
    /// ids where the step keeps them.
    pub(crate) fn tags(
        &self,
        t: &Tables,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
    ) -> Result<std::collections::HashMap<String, Vec<i32>>> {
        let n = io::len(r, 1024, 2)?;
        let keep_items = t.protocol < V1_21_2 && t.next_protocol >= V1_21_2;
        let mut item_tags = std::collections::HashMap::new();
        let mut body = Vec::new();
        let mut kept = 0usize;
        // Registries the packet held (and the client knows).
        let mut seen = Vec::new();
        for _ in 0..n {
            let registry = r.string(io::MAX_STRING)?.to_owned();
            let remap = (t.remap)(&registry);
            let dynamic = self.get(&registry);
            // A registry the newer version synchronises and the older one has built in: by name.
            let by_name = self.dropped(&registry).zip(
                t.old_static_synchronized
                    .iter()
                    .find(|(n, _)| *n == registry)
                    .map(|(_, e)| *e),
            );
            // A client fails on tags of registries it does not know.
            let known = by_name.is_some()
                || self.dropped(&registry).is_none()
                    && (t.static_registries.contains(&registry.as_str())
                        || t.synchronized.iter().any(|(n, _)| *n == registry));
            let tags = io::len(r, 1 << 16, 2)?;
            // A tag of a newer entry also holds the older entries merged into it.
            let merged: Vec<(i32, i32)> = remap.map(|m| m.merged().collect()).unwrap_or_default();
            // Tags of the older version the newer one lacks, and which of them came anyway.
            let old_tags: Vec<&OldTag> = t
                .old_tags
                .iter()
                .filter(|o| o.registry == registry)
                .collect();
            let mut present = vec![false; old_tags.len()];
            let mut aliased: Vec<(&str, Vec<i32>)> = Vec::new();
            let mut list = Vec::new();
            for _ in 0..tags {
                let name = r.string(io::MAX_STRING)?;
                write_str(&mut list, name);
                if let Some(i) = old_tags.iter().position(|o| o.name == name)
                    && let Some(p) = present.get_mut(i)
                {
                    *p = true;
                }
                let excluded = t
                    .merge_excluded
                    .iter()
                    .find(|(r, n, _)| *r == registry && *n == name)
                    .map_or(&[][..], |e| e.2);
                let ids = io::len(r, 1 << 20, 1)?;
                let mut mapped = Vec::with_capacity(ids);
                let mut newer = Vec::new();
                for _ in 0..ids {
                    let id = r.varint()?;
                    if keep_items && registry == "minecraft:item" {
                        newer.push(id);
                    }
                    let old = match (by_name, remap, dynamic) {
                        (Some((names, old)), ..) => usize::try_from(id)
                            .ok()
                            .and_then(|i| names.get(i))
                            .and_then(|n| old.iter().position(|o| o == n))
                            .and_then(|i| i32::try_from(i).ok()),
                        (None, Some(m), _) => m.older(id),
                        (None, None, Some(d)) => usize::try_from(id)
                            .ok()
                            .and_then(|i| d.to_old.get(i).copied()),
                        (None, None, None) => Some(id),
                    };
                    // Entries the older version lacks leave the tag (fallbacks would add
                    // unrelated entries to it).
                    if let Some(old) = old
                        && (by_name.is_some() || !is_fallback(remap, dynamic, id))
                    {
                        mapped.push(old);
                        mapped.extend(
                            merged
                                .iter()
                                .filter(|(n, o)| {
                                    *n == id && !excluded.iter().any(|&e| i32::from(e) == *o)
                                })
                                .map(|(_, o)| *o),
                        );
                    }
                }
                if keep_items && registry == "minecraft:item" {
                    item_tags.insert(name.to_owned(), newer);
                }
                io::write_len(&mut list, mapped.len());
                for &id in &mapped {
                    write_varint(&mut list, id);
                }
                for o in old_tags
                    .iter()
                    .filter(|o| matches!(o.source, OldTagSource::Alias(a) if a == name))
                {
                    aliased.push((o.name, mapped.clone()));
                }
            }
            let missing = old_tags.iter().zip(&present).filter(|(_, p)| !**p);
            let added = write_old_tags(missing.map(|(o, _)| *o), &aliased, dynamic, &mut list);
            if known {
                write_str(&mut body, &registry);
                io::write_len(&mut body, tags.saturating_add(added));
                body.extend_from_slice(&list);
                kept = kept.saturating_add(1);
                seen.push(registry);
            }
        }
        // Registries whose tags the newer version dropped entirely (`cat_variant`'s spawn tags
        // before 1.21.5) but the older client knows.
        for (i, o) in t.old_tags.iter().enumerate() {
            let first = t.old_tags.iter().position(|p| p.registry == o.registry) == Some(i);
            if !first
                || seen.iter().any(|r| r == o.registry)
                || !(t.static_registries.contains(&o.registry) || self.get(o.registry).is_some())
            {
                continue;
            }
            let mut list = Vec::new();
            let added = write_old_tags(
                t.old_tags.iter().filter(|p| p.registry == o.registry),
                &[],
                self.get(o.registry),
                &mut list,
            );
            write_str(&mut body, o.registry);
            io::write_len(&mut body, added);
            body.extend_from_slice(&list);
            kept = kept.saturating_add(1);
        }
        io::write_len(out, kept);
        out.extend_from_slice(&body);
        Ok(item_tags)
    }
}

/// Writes the older version's tags `old` the packet lacked: an alias with what the packet held
/// under the newer name (`aliased`), else the built-in members. Returns how many.
fn write_old_tags<'a>(
    old: impl Iterator<Item = &'a OldTag>,
    aliased: &[(&str, Vec<i32>)],
    dynamic: Option<&Dynamic>,
    list: &mut Vec<u8>,
) -> usize {
    let mut added = 0usize;
    for o in old {
        let ids: Vec<i32> = match o.source {
            OldTagSource::Alias(_) => aliased
                .iter()
                .find(|(n, _)| *n == o.name)
                .map(|(_, ids)| ids.clone())
                .unwrap_or_default(),
            OldTagSource::Ids(ids) => ids.iter().map(|&i| i32::from(i)).collect(),
            OldTagSource::Names(names) => dynamic
                .map(|d| {
                    names
                        .iter()
                        .filter_map(|n| d.names.iter().position(|k| k == n))
                        .filter_map(|i| i32::try_from(i).ok())
                        .collect()
                })
                .unwrap_or_default(),
        };
        write_str(list, o.name);
        io::write_len(list, ids.len());
        for id in ids {
            write_varint(list, id);
        }
        added = added.saturating_add(1);
    }
    added
}

/// Whether `id` (newer) only maps to a fallback in the older version.
pub(crate) fn is_fallback(remap: Option<&Remap>, dynamic: Option<&Dynamic>, id: i32) -> bool {
    match (remap, dynamic) {
        (Some(m), _) => m
            .older(id)
            .and_then(|old| m.newer(old))
            .is_none_or(|back| back != id),
        (None, Some(d)) => usize::try_from(id)
            .ok()
            .and_then(|i| d.fallback.get(i).copied())
            .unwrap_or(true),
        (None, None) => false,
    }
}

/// The packs of a `select_known_packs`: namespace, id, version.
pub(crate) fn packs<'a>(r: &mut Reader<'a>) -> Result<Vec<(&'a str, &'a str, &'a str)>> {
    let n = io::len(r, 64, 3)?;
    (0..n)
        .map(|_| {
            Ok((
                r.string(io::MAX_STRING)?,
                r.string(io::MAX_STRING)?,
                r.string(io::MAX_STRING)?,
            ))
        })
        .collect()
}

/// `select_known_packs`: `minecraft:core` of a release of protocol `from` becomes the core
/// pack of every release of protocol `to` (a client answers with the one it is; releases of one
/// protocol share their data).
pub(crate) fn known_packs(r: &mut Reader<'_>, out: &mut Vec<u8>, from: i32, to: i32) -> Result<()> {
    let mut body = Vec::new();
    let mut count = 0usize;
    let mut core_done = false;
    for (namespace, id, version) in packs(r)? {
        let core =
            namespace == "minecraft" && id == "core" && crate::names(from).contains(&version);
        if !core {
            write_str(&mut body, namespace);
            write_str(&mut body, id);
            write_str(&mut body, version);
            count = count.saturating_add(1);
            continue;
        }
        if core_done {
            continue;
        }
        core_done = true;
        for name in crate::names(to) {
            write_str(&mut body, namespace);
            write_str(&mut body, id);
            write_str(&mut body, name);
            count = count.saturating_add(1);
        }
    }
    io::write_len(out, count);
    out.extend_from_slice(&body);
    Ok(())
}

/// Serverbound `container_click` since 1.21.5. Hashes describe persistent values, so
/// only the item and component type ids change, even across a wire codec change.
pub(crate) fn hashed_click(
    t: &Tables,
    r: &mut Reader<'_>,
    out: &mut Vec<u8>,
    component: impl Fn(i32) -> Option<i32>,
) -> Result<()> {
    io::varint(r, out)?;
    io::varint(r, out)?;
    io::bytes(r, out, 3)?;
    io::varint(r, out)?;
    let changed = io::len(r, 128, 3)?;
    io::write_len(out, changed);
    // Changed slots each have an index. The final stack is the cursor.
    for i in 0..=changed {
        if i < changed {
            io::bytes(r, out, 2)?;
        }
        if !io::boolean(r, out)? {
            continue;
        }
        // An unmappable prediction must fail comparison with any real stack.
        write_varint(out, t.newer("minecraft:item", r.varint()?).unwrap_or(-1));
        io::varint(r, out)?;
        let added = io::len(r, 256, 5)?;
        io::write_len(out, added);
        for _ in 0..added {
            write_varint(out, component(r.varint()?).unwrap_or(-1));
            io::bytes(r, out, 4)?;
        }
        let removed = io::len(r, 256, 1)?;
        io::write_len(out, removed);
        for _ in 0..removed {
            write_varint(out, component(r.varint()?).unwrap_or(-1));
        }
    }
    Ok(())
}

/// `SoundEvent` holder: newer registry ids become older ids, or the event by name.
pub(crate) fn sound(t: &Tables, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    let id = r.varint()?;
    if id == 0 {
        write_varint(out, 0);
        io::string(r, out)?;
        if io::boolean(r, out)? {
            io::bytes(r, out, 4)?;
        }
        return Ok(());
    }
    let new = id.saturating_sub(1);
    if let Some(old) = t.older("minecraft:sound_event", new) {
        write_varint(out, old.saturating_add(1));
    } else {
        let name = t
            .sound_added
            .iter()
            .find(|(i, _)| i32::from(*i) == new)
            .map_or("minecraft:intentionally_empty", |(_, n)| *n);
        write_varint(out, 0);
        write_str(out, name);
        out.push(0);
    }
    Ok(())
}

/// `award_stats`: (stat type, value id, amount); values of changed registries are rewritten,
/// stats the older version lacks are left out.
pub(crate) fn award_stats(t: &Tables, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    let n = io::len(r, 1 << 16, 3)?;
    let mut body = Vec::new();
    let mut kept = 0usize;
    for _ in 0..n {
        let kind = r.varint()?;
        let value = r.varint()?;
        let amount = r.varint()?;
        let registry = match t
            .new_stat_types
            .get(usize::try_from(kind).unwrap_or(usize::MAX))
        {
            Some(&"minecraft:custom") => "minecraft:custom_stat",
            Some(&"minecraft:mined") => "minecraft:block",
            Some(&"minecraft:killed" | &"minecraft:killed_by") => "minecraft:entity_type",
            Some(_) => "minecraft:item",
            None => return Err(Error::Invalid("stat type")),
        };
        let old = match (t.remap)(registry) {
            Some(m) if !is_fallback(Some(m), None, value) => m.older(value),
            Some(_) => None,
            None => Some(value),
        };
        if let Some(old) = old {
            write_varint(&mut body, kind);
            write_varint(&mut body, old);
            write_varint(&mut body, amount);
            kept = kept.saturating_add(1);
        }
    }
    io::write_len(out, kept);
    out.extend_from_slice(&body);
    Ok(())
}

/// `commands`: argument parser ids follow the older registry; a parser the older version lacks
/// becomes a greedy string (the client still completes the literal parts of the tree), and so
/// does a parser that looks up a registry the older client does not have (`minecraft:timeline`
/// fails the whole tree of a 1.20.1 client). Flags
/// the older version does not know are cleared (`restricted`, 1.21.6).
pub(crate) fn commands(t: &Tables, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    const TYPE_MASK: u8 = 3;
    const ARGUMENT: u8 = 2;
    const LITERAL: u8 = 1;
    const REDIRECT: u8 = 8;
    const CUSTOM_SUGGESTIONS: u8 = 0x10;
    const RESTRICTED: u8 = 0x20;
    let n = io::len(r, 1 << 20, 2)?;
    io::write_len(out, n);
    for _ in 0..n {
        let flags = r.u8()?;
        out.push(if t.protocol < crate::step::V1_21_6 {
            flags & !RESTRICTED
        } else {
            flags
        });
        let children = io::len(r, 1 << 20, 1)?;
        io::write_len(out, children);
        for _ in 0..children {
            io::varint(r, out)?;
        }
        if flags & REDIRECT != 0 {
            io::varint(r, out)?;
        }
        match flags & TYPE_MASK {
            LITERAL => io::string(r, out)?,
            ARGUMENT => {
                io::string(r, out)?;
                let id = r.varint()?;
                let name = usize::try_from(id)
                    .ok()
                    .and_then(|i| t.new_command_argument_types.get(i))
                    .copied()
                    .ok_or(Error::Invalid("argument type"))?;
                let mut props = Vec::new();
                parser_properties(name, r, &mut props)?;
                let known = looked_up_registry(name, &props).is_none_or(|registry| {
                    t.static_registries.contains(&registry)
                        || t.synchronized.iter().any(|(n, _)| *n == registry)
                });
                if let Some(old) = t
                    .older("minecraft:command_argument_type", id)
                    .filter(|_| known)
                {
                    write_varint(out, old);
                    out.extend_from_slice(&props);
                } else {
                    write_varint(out, t.old_string_parser);
                    write_varint(out, 2);
                }
                if flags & CUSTOM_SUGGESTIONS != 0 {
                    io::string(r, out)?;
                }
            }
            _ => {}
        }
    }
    io::varint(r, out)?;
    Ok(())
}

/// The registry a `resource` or `resource_or_tag` parser looks up in the client's registries
/// while the tree is read (copied properties: the registry name as a string).
fn looked_up_registry<'a>(name: &str, props: &'a [u8]) -> Option<&'a str> {
    if !matches!(name, "minecraft:resource" | "minecraft:resource_or_tag") {
        return None;
    }
    let mut r = Reader::new(props);
    let len = usize::try_from(r.varint().ok()?).ok()?;
    std::str::from_utf8(r.rest().get(..len)?).ok()
}

/// Copies the properties of an argument parser (`ArgumentTypeInfos`, the same since 1.20.5).
fn parser_properties(name: &str, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    let bounds = |r: &mut Reader<'_>, out: &mut Vec<u8>, size: usize| -> Result<()> {
        let f = r.u8()?;
        out.push(f);
        let n = usize::from(f & 1).saturating_add(usize::from((f >> 1) & 1));
        io::bytes(r, out, size.saturating_mul(n))
    };
    match name {
        "brigadier:float" | "brigadier:integer" => bounds(r, out, 4)?,
        "brigadier:double" | "brigadier:long" => bounds(r, out, 8)?,
        "brigadier:string" => {
            io::varint(r, out)?;
        }
        "minecraft:entity" | "minecraft:score_holder" => io::bytes(r, out, 1)?,
        "minecraft:time" => io::bytes(r, out, 4)?,
        "minecraft:resource_or_tag"
        | "minecraft:resource_or_tag_key"
        | "minecraft:resource"
        | "minecraft:resource_key"
        | "minecraft:resource_selector" => io::string(r, out)?,
        _ => {}
    }
    Ok(())
}

/// Copies an `LpVec3`: 1 byte for zero, else 6 bytes and a VarInt scale extension when bit 2
/// is set.
pub(crate) fn lp_vec3(r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    let lowest = r.u8()?;
    out.push(lowest);
    if lowest == 0 {
        return Ok(());
    }
    io::bytes(r, out, 5)?;
    if lowest & 4 != 0 {
        io::varint(r, out)?;
    }
    Ok(())
}

/// Reads an `LpVec3` (1.21.9): three 15-bit components scaled by a common factor.
pub(crate) fn read_lp_vec3(r: &mut Reader<'_>) -> Result<[f64; 3]> {
    let b0 = r.u8()?;
    if b0 == 0 {
        return Ok([0.0; 3]);
    }
    let b1 = r.u8()?;
    let rest = u32::from_ne_bytes(r.i32()?.to_ne_bytes());
    let packed = (u64::from(rest) << 16) | (u64::from(b1) << 8) | u64::from(b0);
    let mut scale = u64::from(b0 & 3);
    if b0 & 4 != 0 {
        let ext = u64::from(u32::from_ne_bytes(r.varint()?.to_ne_bytes()));
        scale |= ext << 2;
    }
    let unpack = |v: u64| -> f64 {
        let q = f64::from(u16::try_from(v & 0x7fff).unwrap_or(0)).min(32766.0);
        q * 2.0 / 32766.0 - 1.0
    };
    let s = f64::from(u32::try_from(scale).unwrap_or(u32::MAX));
    Ok([
        unpack(packed >> 3) * s,
        unpack(packed >> 18) * s,
        unpack(packed >> 33) * s,
    ])
}

/// Writes a velocity as the three shorts of 1/8000 blocks per tick used before 1.21.9.
pub(crate) fn write_velocity_shorts(out: &mut Vec<u8>, v: [f64; 3]) {
    for c in v {
        let s = (c.clamp(-3.9, 3.9) * 8000.0).round();
        // In range after the clamp.
        let s = s.clamp(f64::from(i16::MIN), f64::from(i16::MAX));
        #[allow(clippy::as_conversions, reason = "clamped to the i16 range first")]
        out.extend_from_slice(&(s as i16).to_be_bytes());
    }
}
