//! The comparison of both runs of a version (see the parent module).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::{Leg, PacketList, string, varint};

/// A difference between the two runs of a version: `key` names it in the list of known
/// differences, `detail` shows it.
#[derive(Debug)]
pub(super) struct Difference {
    pub(super) key: String,
    pub(super) detail: String,
}

/// Every comparison of the runs `v` (Vanilla) and `s` (Hybrid).
pub(super) fn all(
    v: &Leg,
    s: &Leg,
    data: &PacketList,
    current: Option<&TagNames>,
) -> Vec<Difference> {
    let mut out = Vec::new();
    packet_kinds(v, s, &mut out);
    configuration_order(v, s, &mut out);
    registries(v, s, &mut out);
    tags(v, s, data, current, &mut out);
    string_lists(v, s, &mut out);
    steps(v, s, &mut out);
    logs(v, s, &mut out);
    out
}

/// Play packets about other entities and batched block changes. Whether and how often a
/// session gets them depends on the mobs that spawned (randomly, per server) and on the tick an
/// action lands in, so they are not compared.
const TIMING: &[&str] = &[
    "minecraft:add_entity",
    "minecraft:block_update",
    "minecraft:entity_event",
    "minecraft:entity_position_sync",
    "minecraft:move_entity_pos",
    "minecraft:move_entity_pos_rot",
    "minecraft:move_entity_rot",
    "minecraft:remove_entities",
    "minecraft:rotate_head",
    "minecraft:section_blocks_update",
    "minecraft:set_entity_data",
    "minecraft:set_entity_motion",
    "minecraft:set_equipment",
    "minecraft:take_item_entity",
    "minecraft:teleport_entity",
    "minecraft:update_attributes",
];

/// Packet kinds that only one side sent: per state, and in play over the whole session (the
/// steps are timed by sleeps, so a packet can fall into the next step on one side). In play
/// also a kind one side sent at least four times as often (and ten times or more),
/// except the [`TIMING`] kinds.
fn packet_kinds(v: &Leg, s: &Leg, out: &mut Vec<Difference>) {
    type Kinds = BTreeMap<&'static str, BTreeMap<String, BTreeMap<String, usize>>>;
    let kinds = |l: &Leg| {
        let mut m = Kinds::new();
        for p in &l.seen {
            *m.entry(p.state)
                .or_default()
                .entry(p.name.clone())
                .or_default()
                .entry(p.step.clone())
                .or_default() += 1;
        }
        m
    };
    let steps = |by_step: &BTreeMap<String, usize>| {
        by_step
            .iter()
            .map(|(step, n)| format!("{step} {n}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let (kv, ks) = (kinds(v), kinds(s));
    let states: BTreeSet<&&str> = kv.keys().chain(ks.keys()).collect();
    let empty = BTreeMap::new();
    for state in states {
        let a = kv.get(*state).unwrap_or(&empty);
        let b = ks.get(*state).unwrap_or(&empty);
        let timing = |name: &str| *state == "play" && TIMING.contains(&name);
        for (name, by_step) in a {
            if !b.contains_key(name) && !timing(name) {
                out.push(Difference {
                    key: format!("{state}: missing {name}"),
                    detail: format!(
                        "Vanilla sent it, Hybrid never (per step: {})",
                        steps(by_step)
                    ),
                });
            }
        }
        for (name, by_step) in b {
            if timing(name) {
                continue;
            }
            let Some(theirs) = a.get(name) else {
                out.push(Difference {
                    key: format!("{state}: extra {name}"),
                    detail: format!(
                        "Hybrid sent it, Vanilla never (per step: {})",
                        steps(by_step)
                    ),
                });
                continue;
            };
            let (n, m) = (
                theirs.values().sum::<usize>(),
                by_step.values().sum::<usize>(),
            );
            if *state == "play" && n.max(m) >= 10 && n.max(m) >= n.min(m).saturating_mul(4) {
                out.push(Difference {
                    key: format!("play: count {name}"),
                    detail: format!(
                        "Vanilla {n} ({}), Hybrid {m} ({})",
                        steps(theirs),
                        steps(by_step)
                    ),
                });
            }
        }
    }
}

/// The kinds of the configuration phase in order (repeats folded).
fn configuration_kinds(l: &Leg) -> Vec<&str> {
    let mut names: Vec<&str> = Vec::new();
    for p in l.seen.iter().filter(|p| p.state == "configuration") {
        if names.last() != Some(&p.name.as_str()) {
            names.push(&p.name);
        }
    }
    names
}

/// The order of the kinds in the configuration phase (repeats folded).
fn configuration_order(v: &Leg, s: &Leg, out: &mut Vec<Difference>) {
    let (a, b) = (configuration_kinds(v), configuration_kinds(s));
    let common = |x: &[&str], y: &[&str]| -> Vec<String> {
        x.iter()
            .filter(|n| y.contains(n))
            .map(|n| (*n).to_owned())
            .collect()
    };
    let (ca, cb) = (common(&a, &b), common(&b, &a));
    if ca != cb {
        out.push(Difference {
            key: "configuration: order".to_owned(),
            detail: format!("Vanilla: {}\nHybrid: {}", ca.join(", "), cb.join(", ")),
        });
    }
}

/// Bodies of the packets named `name` (all of them, in order).
fn bodies<'l>(l: &'l Leg, name: &str) -> impl Iterator<Item = &'l [u8]> {
    l.seen
        .iter()
        .filter(move |p| p.name == name)
        .filter_map(|p| p.body.as_deref())
}

/// Registry entries: per registry its entries in id order, with their data where sent.
/// The data is canonical text (see [`canonical`]), so compound key order does not count.
type Registries = BTreeMap<String, Vec<(String, Option<String>)>>;

/// SNBT-like text of a tag with every compound's keys sorted and numbers without their type:
/// the game's codecs read every numeric tag as any number, so `0.1f` and `0.1d` are the same.
fn canonical(t: &hybrid_nbt::Tag) -> String {
    use hybrid_nbt::Tag;
    match t {
        Tag::Byte(v) => v.to_string(),
        Tag::Short(v) => v.to_string(),
        Tag::Int(v) => v.to_string(),
        Tag::Long(v) => v.to_string(),
        Tag::Float(v) => v.to_string(),
        Tag::Double(v) => v.to_string(),
        Tag::String(v) => format!("{v:?}"),
        Tag::ByteArray(v) => format!("[B;{v:?}]"),
        Tag::IntArray(v) => format!("[I;{v:?}]"),
        Tag::LongArray(v) => format!("[L;{v:?}]"),
        Tag::List(l) => format!(
            "[{}]",
            l.0.iter().map(canonical).collect::<Vec<_>>().join(",")
        ),
        Tag::Compound(c) => {
            let mut fields: Vec<String> = c
                .iter()
                .map(|(k, v)| format!("{k}:{}", canonical(v)))
                .collect();
            fields.sort();
            format!("{{{}}}", fields.join(","))
        }
    }
}

fn read_registries(l: &Leg) -> Registries {
    let mut out = Registries::new();
    for body in bodies(l, "minecraft:registry_data") {
        let mut r = body;
        let mut budget = hybrid_nbt::Budget::new(1 << 26, 512);
        // 1.20.5 and later: one registry per packet. 1.20.2 to 1.20.4: one compound of all.
        if let Some(registry) = string(&mut r).filter(|s| s.contains(':')) {
            let Some(n) = varint(&mut r) else { continue };
            let mut entries = Vec::new();
            for _ in 0..n {
                let Some(name) = string(&mut r) else { break };
                let Some((&has, rest)) = r.split_first() else {
                    break;
                };
                r = rest;
                let data = if has == 0 {
                    None
                } else {
                    hybrid_nbt::read::read_network(&mut r, &mut budget)
                        .ok()
                        .flatten()
                        .map(|t| canonical(&t))
                };
                entries.push((name, data));
            }
            out.insert(registry, entries);
        } else {
            let mut r = body;
            if let Ok(Some(hybrid_nbt::Tag::Compound(all))) =
                hybrid_nbt::read::read_network(&mut r, &mut budget)
            {
                legacy_registries(&all, &mut out);
            }
        }
    }
    out
}

/// The registries of 1.20.2 to 1.20.4: `{<registry>: {type, value: [{name, id, element}]}}`.
fn legacy_registries(all: &hybrid_nbt::Compound, out: &mut Registries) {
    for (registry, value) in all.iter() {
        let hybrid_nbt::Tag::Compound(reg) = value else {
            continue;
        };
        let Some(hybrid_nbt::Tag::List(list)) = reg.get("value") else {
            continue;
        };
        let mut entries = Vec::new();
        for entry in &list.0 {
            let hybrid_nbt::Tag::Compound(e) = entry else {
                continue;
            };
            if let (Some(hybrid_nbt::Tag::String(name)), Some(hybrid_nbt::Tag::Int(id))) =
                (e.get("name"), e.get("id"))
            {
                entries.push((*id, name.clone(), e.get("element").map(canonical)));
            }
        }
        entries.sort_by_key(|e| e.0);
        out.insert(
            registry.to_owned(),
            entries.into_iter().map(|(_, n, d)| (n, d)).collect(),
        );
    }
}

fn registries(v: &Leg, s: &Leg, out: &mut Vec<Difference>) {
    let by_name = |r: Registries| -> BTreeMap<String, BTreeMap<String, Option<String>>> {
        r.into_iter()
            .map(|(k, entries)| (k, entries.into_iter().collect()))
            .collect()
    };
    let (a, b) = (by_name(read_registries(v)), by_name(read_registries(s)));
    let names: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    let empty = BTreeMap::new();
    for registry in names {
        let ea = a.get(registry).unwrap_or(&empty);
        let eb = b.get(registry).unwrap_or(&empty);
        let missing: Vec<&String> = ea.keys().filter(|k| !eb.contains_key(*k)).collect();
        let extra: Vec<&String> = eb.keys().filter(|k| !ea.contains_key(*k)).collect();
        if !missing.is_empty() || !extra.is_empty() {
            out.push(Difference {
                key: format!("configuration: registry {registry} entries"),
                detail: format!(
                    "only Vanilla: {}\nonly Hybrid: {}",
                    sample(&missing),
                    sample(&extra)
                ),
            });
        }
        let data: Vec<&String> = ea
            .iter()
            .filter(|(k, d)| eb.get(*k).is_some_and(|e| e != *d))
            .map(|(k, _)| k)
            .collect();
        if let Some(first) = data.first() {
            let show = |d: Option<&Option<String>>| {
                let text = d.and_then(Option::as_deref).unwrap_or("not sent");
                text.chars().take(400).collect::<String>()
            };
            out.push(Difference {
                key: format!("configuration: registry {registry} data"),
                detail: format!(
                    "entries whose data differs (or is sent by one side only): {}\n\
                     {first} on Vanilla: {}\n{first} on Hybrid: {}",
                    sample(&data),
                    show(ea.get(*first)),
                    show(eb.get(*first))
                ),
            });
        }
    }
}

/// Up to eight names and the count of the rest.
fn sample<T: std::fmt::Display>(items: &[T]) -> String {
    if items.is_empty() {
        return "none".to_owned();
    }
    let mut s = items
        .iter()
        .take(8)
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    if items.len() > 8 {
        let _ = write!(s, " and {} more", items.len() - 8);
    }
    s
}

/// Tags: registry → tag → member names (ids of static registries named by the version's
/// data, of synchronised registries by the order the run sent them in, else `#<id>`).
pub(super) type TagNames = BTreeMap<String, BTreeMap<String, BTreeSet<String>>>;

pub(super) fn read_tags(l: &Leg, data: &PacketList) -> TagNames {
    let order = read_registries(l);
    let name = |registry: &str, id: i32| -> String {
        if data.ids.contains_key(registry) {
            return data.entry(registry, id);
        }
        usize::try_from(id)
            .ok()
            .and_then(|i| order.get(registry)?.get(i))
            .map_or_else(|| format!("#{id}"), |(n, _)| n.clone())
    };
    let mut out = TagNames::new();
    for body in bodies(l, "minecraft:update_tags") {
        let mut r = body;
        let Some(registries) = varint(&mut r) else {
            continue;
        };
        for _ in 0..registries {
            let Some(registry) = string(&mut r) else {
                break;
            };
            let Some(n) = varint(&mut r) else { break };
            let mut tags = BTreeMap::new();
            for _ in 0..n {
                let Some(tag) = string(&mut r) else { break };
                let Some(count) = varint(&mut r) else { break };
                let members = (0..count)
                    .filter_map(|_| varint(&mut r))
                    .map(|id| name(&registry, id))
                    .collect();
                tags.insert(tag, members);
            }
            out.insert(registry, tags);
        }
    }
    out
}

/// Tag differences. With `current` (what Vanilla of the server's own version sent) they are
/// split by cause: a tag or member the older Vanilla has and the current Vanilla has too, but
/// the translation lost, is a translation bug; one the current version removed or added is
/// the server's version showing through.
fn tags(
    v: &Leg,
    s: &Leg,
    data: &PacketList,
    current: Option<&TagNames>,
    out: &mut Vec<Difference>,
) {
    let (a, b) = (read_tags(v, data), read_tags(s, data));
    let names: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    let empty = BTreeMap::new();
    for registry in names {
        let ta = a.get(registry).unwrap_or(&empty);
        let tb = b.get(registry).unwrap_or(&empty);
        let now = current.map(|c| c.get(registry).unwrap_or(&empty));
        let mut found: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for tag in ta.keys().filter(|k| !tb.contains_key(*k)) {
            let kind = match now {
                None => "tags only Vanilla sent",
                Some(n) if n.contains_key(tag) => "tags lost by the translation",
                Some(_) => "tags the current version removed or renamed",
            };
            found.entry(kind).or_default().push(tag.clone());
        }
        for tag in tb.keys().filter(|k| !ta.contains_key(*k)) {
            let kind = match now {
                Some(n) if !n.contains_key(tag) => "tags the current version lacks",
                _ => "tags only Hybrid sent",
            };
            found.entry(kind).or_default().push(tag.clone());
        }
        for (tag, va) in ta {
            let Some(sb) = tb.get(tag) else { continue };
            let in_now = |m: &String| now.and_then(|n| n.get(tag)).is_some_and(|t| t.contains(m));
            for m in va.difference(sb) {
                let kind = match now {
                    None => "members only Vanilla sent",
                    Some(_) if in_now(m) => "members lost by the translation",
                    Some(_) => "members the current version removed",
                };
                found.entry(kind).or_default().push(format!("{tag} {m}"));
            }
            for m in sb.difference(va) {
                let kind = match now {
                    None => "members only Hybrid sent",
                    Some(_) if in_now(m) => "members the current version added",
                    Some(_) => "members the current version lacks",
                };
                found.entry(kind).or_default().push(format!("{tag} {m}"));
            }
        }
        for (kind, items) in found {
            out.push(Difference {
                key: format!("tags {registry}: {kind}"),
                detail: sample(&items),
            });
        }
    }
}

/// Feature flags and known packs: the strings of their bodies.
fn string_lists(v: &Leg, s: &Leg, out: &mut Vec<Difference>) {
    for (name, key) in [
        (
            "minecraft:update_enabled_features",
            "configuration: feature flags",
        ),
        ("minecraft:select_known_packs", "configuration: known packs"),
    ] {
        let read = |l: &Leg| {
            bodies(l, name)
                .map(|b| {
                    let mut r = b;
                    let n = varint(&mut r).unwrap_or(0);
                    (0..n.saturating_mul(if name.ends_with("packs") { 3 } else { 1 }))
                        .map_while(|_| string(&mut r))
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect::<Vec<_>>()
        };
        let (a, b) = (read(v), read(s));
        if a != b {
            out.push(Difference {
                key: key.to_owned(),
                detail: format!("Vanilla: {a:?}\nHybrid: {b:?}"),
            });
        }
    }
}

/// Steps that passed against Vanilla and failed against Hybrid.
fn steps(v: &Leg, s: &Leg, out: &mut Vec<Difference>) {
    for (step, r) in &s.result.steps {
        let vanilla_ok = v.result.steps.iter().any(|(n, x)| n == step && x.is_ok());
        if let Err(e) = r
            && vanilla_ok
        {
            out.push(Difference {
                key: format!("step {step} fails"),
                detail: e.clone(),
            });
        }
    }
}

/// A log line without time, thread, numbers and the client's name, for matching.
fn normalize(line: &str) -> String {
    let text = line.rsplit_once("]: ").map_or(line, |(_, t)| t).trim();
    let mut s = String::with_capacity(text.len());
    let mut last_digit = false;
    for c in text.chars() {
        if c.is_ascii_digit() {
            if !last_digit {
                s.push('#');
            }
            last_digit = true;
        } else {
            s.push(c);
            last_digit = false;
        }
    }
    s
}

/// Client warnings and errors only the Hybrid run has, and what the layer dropped.
fn logs(v: &Leg, s: &Leg, out: &mut Vec<Difference>) {
    let lines = |l: &Leg| -> BTreeSet<String> {
        l.result
            .client_warnings
            .iter()
            .chain(&l.result.client_errors)
            .map(|x| normalize(x))
            .collect()
    };
    let (a, b) = (lines(v), lines(s));
    for line in b.difference(&a) {
        out.push(Difference {
            key: format!("client log: {line}"),
            detail: "only against Hybrid".to_owned(),
        });
    }
    let dropped: BTreeSet<String> = s
        .result
        .server_lines
        .iter()
        .filter(|l| l.contains("multiversion:"))
        .map(|l| normalize(l))
        .collect();
    for line in dropped {
        out.push(Difference {
            key: format!("layer: {line}"),
            detail: "the multi-version layer logged it for this version".to_owned(),
        });
    }
}
