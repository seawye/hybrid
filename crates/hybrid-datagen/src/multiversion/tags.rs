//! The tag tables of one step: how the older version's tags the newer one lacks are recreated,
//! and which merged older entries a tag of the older version does not hold. Derived from the
//! built-in tags of both versions (`tags.json`, [`crate::keep::tags`]).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::{Facts, remap_by_name};

/// Registry → tag → members, as `tags.json` holds them.
pub(super) type Tags = BTreeMap<String, BTreeMap<String, Vec<String>>>;

/// Reads `tags.json`.
pub(super) fn parse(v: &serde_json::Value) -> crate::Result<Tags> {
    let mut out = Tags::new();
    for (registry, tags) in v.as_object().ok_or("tags.json: expected an object")? {
        let tags = tags
            .as_object()
            .ok_or_else(|| format!("tags.json: {registry}: expected an object"))?;
        let entry = out.entry(registry.clone()).or_default();
        for (tag, members) in tags {
            let members = members
                .as_array()
                .ok_or_else(|| format!("tags.json: {tag}: expected an array"))?
                .iter()
                .filter_map(|m| m.as_str().map(str::to_owned))
                .collect();
            entry.insert(tag.clone(), members);
        }
    }
    Ok(out)
}

/// The entries of `registry` in `f`: a static registry's, else the synchronised one's built in.
fn entries(f: &Facts, registry: &str) -> Vec<String> {
    let e = f.entries(registry);
    if !e.is_empty() {
        return e;
    }
    f.synchronized
        .as_ref()
        .and_then(|s| s[registry].as_array())
        .map(|a| {
            a.iter()
                .filter_map(|e| e.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Whether two tag names share a word (`bamboo_plantable_on`, `supports_bamboo`): equal
/// members alone also match unrelated tags (`tools`, `breaks_decorated_pots`).
fn related(a: &str, b: &str) -> bool {
    const GENERIC: &[&str] = &[
        "minecraft",
        "without",
        "with",
        "can",
        "may",
        "has",
        "the",
        "and",
    ];
    let words = |s: &str| -> Vec<String> {
        s.split([':', '_', '/'])
            .filter(|w| w.len() >= 3 && !GENERIC.contains(w))
            .map(str::to_owned)
            .collect()
    };
    let b = words(b);
    words(a).iter().any(|w| b.contains(w))
}

/// `members` restricted to `entries` (unrestricted if `entries` is empty), sorted.
fn within(members: &[String], entries: &[String]) -> Vec<String> {
    let mut v: Vec<String> = members
        .iter()
        .filter(|m| entries.is_empty() || entries.contains(m))
        .cloned()
        .collect();
    v.sort();
    v
}

/// Writes `OLD_TAGS` and `MERGE_EXCLUDED` of the step `old` ↔ `new`.
pub(super) fn tables(o: &mut String, old: &Facts, new: &Facts) {
    let empty = BTreeMap::new();
    o.push_str(
        "/// Tags of the older version that the newer one lacks (renamed or removed): the newer\n\
         /// tag with the same members, else the older version's built-in members.\n\
         pub static OLD_TAGS: &[crate::table::OldTag] = &[\n",
    );
    let mut excluded = String::new();
    for (registry, old_tags) in &old.tags {
        let is_static = !old.entries(registry).is_empty();
        let synchronized = old
            .synchronized
            .as_ref()
            .is_some_and(|s| s.get(registry).is_some());
        // The client gets tags of these registries only.
        if !is_static && !synchronized {
            continue;
        }
        let new_tags = new.tags.get(registry).unwrap_or(&empty);
        let (old_entries, new_entries) = (entries(old, registry), entries(new, registry));
        for (name, members) in old_tags {
            if new_tags.contains_key(name) {
                continue;
            }
            let wanted = within(members, &new_entries);
            // A renamed tag: the related newer tag of the same members, a new one first.
            let alias = (!wanted.is_empty())
                .then(|| {
                    let mut same: Vec<&String> = new_tags
                        .iter()
                        .filter(|(n, m)| related(name, n) && within(m, &old_entries) == wanted)
                        .map(|(n, _)| n)
                        .collect();
                    same.sort_by_key(|n| (old_tags.contains_key(*n), *n));
                    same.first().copied()
                })
                .flatten();
            let source = match alias {
                Some(n) => format!("Alias({n:?})"),
                None if is_static => {
                    let ids: Vec<String> = members
                        .iter()
                        .filter_map(|m| old_entries.iter().position(|e| e == m))
                        .map(|i| i.to_string())
                        .collect();
                    format!("Ids(&[{}])", ids.join(", "))
                }
                None => format!("Names(&{members:?})"),
            };
            let _ = writeln!(
                o,
                "    crate::table::OldTag {{ registry: {registry:?}, name: {name:?}, source: crate::table::OldTagSource::{source} }},"
            );
        }
        if is_static {
            merge_excluded(
                &mut excluded,
                registry,
                old_tags,
                new_tags,
                &old_entries,
                new,
            );
        }
    }
    o.push_str("];\n\n");
    let _ = writeln!(
        o,
        "/// Older entries merged into a newer one that a tag of the older version does not hold\n\
         /// (26.4's `water` is 26.3's `water` and `flowing_water`; `supports_lily_pad` held only\n\
         /// the source): (registry, tag, older ids).\n\
         pub static MERGE_EXCLUDED: &[(&str, &str, &[u16])] = &[\n{excluded}];\n"
    );
}

/// Lines of `MERGE_EXCLUDED` for one static registry.
fn merge_excluded(
    o: &mut String,
    registry: &str,
    old_tags: &BTreeMap<String, Vec<String>>,
    new_tags: &BTreeMap<String, Vec<String>>,
    old_entries: &[String],
    new: &Facts,
) {
    let new_entries = new.entries(registry);
    if new_entries.is_empty() {
        return;
    }
    let (to_old, to_new) = remap_by_name(old_entries, &new_entries, |_| None);
    // (newer name, older id) of older entries merged into a newer one.
    let merged: Vec<(&String, usize)> = to_new
        .iter()
        .enumerate()
        .filter_map(|(o, n)| {
            let n = (*n)?;
            (to_old.get(n).copied().flatten() != Some(o)).then_some((new_entries.get(n)?, o))
        })
        .collect();
    if merged.is_empty() {
        return;
    }
    for (name, members) in old_tags {
        let Some(new_members) = new_tags.get(name) else {
            continue;
        };
        let ids: Vec<String> = merged
            .iter()
            .filter(|(n, o)| {
                new_members.contains(n) && old_entries.get(*o).is_some_and(|e| !members.contains(e))
            })
            .map(|(_, o)| o.to_string())
            .collect();
        if !ids.is_empty() {
            let _ = writeln!(o, "    ({registry:?}, {name:?}, &[{}]),", ids.join(", "));
        }
    }
}
