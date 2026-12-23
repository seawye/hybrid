//! Hover events of texts for older clients. `show_item` and `show_entity` name an item with its
//! components or an entity type; a client that does not know a name or reads a component
//! differently refuses the whole text and disconnects. Texts are network NBT wherever a packet
//! has one, so the events are found by their key: one pass before the steps, for every packet.

use hybrid_nbt::{Budget, Compound, List, Tag, read};

use crate::Result;
use crate::legacy::V1_20_5;
use crate::step::{V1_21, V1_21_5, name_in, old_enchantments};

/// A compound entry `hover_event` in NBT: tag type, name length, name.
const KEY: &[u8] = b"\x0a\x00\x0bhover_event";

/// Copies `body` (a packet of the newest version) to `out` with the hover events a client of
/// `protocol` reads.
pub(crate) fn to_old(protocol: i32, body: &[u8], out: &mut Vec<u8>) -> Result<()> {
    let mut rest = body;
    while let Some(at) = memchr::memmem::find(rest, KEY) {
        let (before, event) = rest.split_at(at);
        out.extend_from_slice(before);
        // The key starts with the type of its value, like a network NBT value.
        let mut value = event.get(KEY.len()..).unwrap_or_default();
        let Some(tag) = read_compound(&mut value) else {
            // Something else that has these bytes.
            out.extend_from_slice(event.get(..KEY.len()).unwrap_or_default());
            rest = event.get(KEY.len()..).unwrap_or_default();
            continue;
        };
        rest = value;
        if let Some(event) = event_to_old(protocol, tag) {
            let mut written = Vec::new();
            hybrid_nbt::write::write_network_compound(&event, &mut written)?;
            out.extend_from_slice(KEY);
            out.extend_from_slice(written.get(1..).unwrap_or_default());
        }
    }
    out.extend_from_slice(rest);
    Ok(())
}

/// The entries of a compound, without a type in front.
fn read_compound(input: &mut &[u8]) -> Option<Compound> {
    let mut budget = Budget::new(read::NETWORK_QUOTA, read::MAX_DEPTH);
    let mut cursor = read::Cursor::new(input, &mut budget);
    let tag = cursor.read(hybrid_nbt::TagType::Compound).ok()?;
    *input = cursor.rest();
    match tag {
        Tag::Compound(c) => Some(c),
        _ => None,
    }
}

/// The hover events in a text and its children. The depth is bounded by the NBT reader's.
fn text_to_old(protocol: i32, tag: &mut Tag) {
    match tag {
        Tag::List(list) => list.0.iter_mut().for_each(|t| text_to_old(protocol, t)),
        Tag::Compound(c) => {
            for key in ["extra", "with", "separator"] {
                if let Some(child) = c.get_mut(key) {
                    text_to_old(protocol, child);
                }
            }
            if let Some(Tag::Compound(event)) = c.remove("hover_event")
                && let Some(event) = event_to_old(protocol, event)
            {
                c.insert("hover_event", event);
            }
        }
        _ => {}
    }
}

/// Removes the hover events of a text and its children (the older key too).
pub(crate) fn strip(tag: &mut Tag) {
    match tag {
        Tag::List(list) => list.0.iter_mut().for_each(strip),
        Tag::Compound(c) => {
            c.remove("hover_event");
            c.remove("hoverEvent");
            for key in ["extra", "with", "separator"] {
                if let Some(child) = c.get_mut(key) {
                    strip(child);
                }
            }
        }
        _ => {}
    }
}

/// A hover event with the names of `protocol`; `None` when it has no such item or entity type.
fn event_to_old(protocol: i32, mut event: Compound) -> Option<Compound> {
    let action = event.get("action").and_then(Tag::as_str)?;
    let (registry, text) = match action {
        "show_text" => ("", "value"),
        "show_item" => ("minecraft:item", ""),
        "show_entity" => ("minecraft:entity_type", "name"),
        _ => return Some(event),
    };
    if !registry.is_empty() {
        let name = event.get("id").and_then(Tag::as_str)?;
        let old = name_in(registry, protocol, name)?;
        if old != name {
            event.insert("id", old);
        }
    }
    if let Some(text) = event.get_mut(text) {
        text_to_old(protocol, text);
    }
    if let Some(Tag::Compound(components)) = event.remove("components") {
        let components = components_to_old(protocol, components);
        if !components.is_empty() {
            event.insert("components", components);
        }
    }
    Some(event)
}

/// The components of a shown item a client of `protocol` reads: those a tooltip is mostly about
/// and whose stored form is known for every version. The tooltip lacks the others.
fn components_to_old(protocol: i32, components: Compound) -> Compound {
    let mut out = Compound::new();
    if protocol < V1_20_5 {
        return out;
    }
    let text = |mut t: Tag| {
        text_to_old(protocol, &mut t);
        if protocol >= V1_21_5 {
            return t;
        }
        // JSON text until 1.21.5, which also renamed the events.
        crate::io::text_events_to_old(&mut t);
        Tag::String(crate::legacy::json_text(&t))
    };
    for (key, value) in components.into_entries() {
        let name = key.strip_prefix("minecraft:").unwrap_or(&key);
        let value = match (name, value) {
            ("custom_name" | "item_name", value) => text(value),
            ("lore", Tag::List(lines)) => Tag::List(List(lines.0.into_iter().map(text).collect())),
            ("enchantments" | "stored_enchantments", Tag::Compound(levels)) => {
                match enchantments(protocol, levels) {
                    Some(levels) => Tag::Compound(levels),
                    None => continue,
                }
            }
            (
                "damage" | "max_damage" | "unbreakable" | "rarity" | "enchantment_glint_override",
                value,
            ) => value,
            _ => continue,
        };
        out.insert(key, value);
    }
    out
}

/// The levels of the enchantments a client of `protocol` has built in, in its form.
fn enchantments(protocol: i32, levels: Compound) -> Option<Compound> {
    if protocol < V1_21 {
        return None;
    }
    let known = old_enchantments(protocol);
    let levels: Vec<_> = levels
        .into_entries()
        .filter(|(name, _)| known.contains(&name.as_str()))
        .collect();
    let levels = Compound::from_unique(levels);
    Some(if protocol >= V1_21_5 {
        levels
    } else {
        Compound::new().with("levels", levels)
    })
}
