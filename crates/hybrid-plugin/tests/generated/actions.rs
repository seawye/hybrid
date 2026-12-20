//! The event kinds of the gameplay actions (`src/event/action.rs`): one marker per constant of
//! `gameplay_action`, on the event kind whose documentation names the action (its own kind
//! for the frequent ones), else `GAMEPLAY_ACTION`; its handlers get only that action.

use std::fmt::Write as _;

use hybrid_abi::events::LAYOUT;

use super::{camel, finish};

const GROUP: &str = "gameplay_action::";

/// The documentation of a constant, its lines without the leading space.
fn doc(out: &mut String, lines: &[&str]) {
    let lines: Vec<&str> = lines
        .iter()
        .map(|l| l.strip_prefix(' ').unwrap_or(l))
        .collect();
    super::doc(out, "", &lines);
}

/// The value of an action.
fn value(name: &str) -> Option<i64> {
    LAYOUT
        .consts
        .iter()
        .find(|c| c.name.strip_prefix(GROUP) == Some(name))
        .map(|c| c.value)
}

/// The actions an event kind's documentation names: `gameplay_action::A`, also `[A](..) to
/// ... B` for every action between them.
fn named_actions(docs: &str) -> Vec<String> {
    let mut found: Vec<(usize, String)> = Vec::new();
    let mut at = 0;
    while let Some(i) = docs[at..].find(GROUP) {
        let start = at + i + GROUP.len();
        let name: String = docs[start..]
            .chars()
            .take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_')
            .collect();
        at = start + name.len();
        if !name.is_empty() && found.last().is_none_or(|(_, last)| *last != name) {
            found.push((start, name));
        }
    }
    let mut out = Vec::new();
    for (i, (pos, name)) in found.iter().enumerate() {
        out.push(name.clone());
        let Some((next_pos, next)) = found.get(i + 1) else {
            continue;
        };
        if docs[*pos..*next_pos].contains(") to ") {
            let (Some(low), Some(high)) = (value(name), value(next)) else {
                continue;
            };
            for c in LAYOUT.consts {
                if let Some(between) = c.name.strip_prefix(GROUP)
                    && c.value > low
                    && c.value < high
                {
                    out.push(between.to_owned());
                }
            }
        }
    }
    out
}

/// The event kind of an action.
fn kind_of(action: &str) -> &'static str {
    LAYOUT
        .consts
        .iter()
        .filter_map(|c| Some((c.name.strip_prefix("event::")?, c.docs.join(" "))))
        .find(|(name, docs)| {
            *name != "GAMEPLAY_ACTION" && named_actions(docs).iter().any(|a| a == action)
        })
        .map_or("GAMEPLAY_ACTION", |(name, _)| name)
}

/// The generated file `src/event/action.rs`.
pub fn render() -> String {
    let mut out = String::from(
        "//! Generated from the ABI's definition of the gameplay actions by `tests/generated.rs`: do not edit.\n\n\
         //! One event kind per gameplay action ([`gameplay_action`]) of an [`ActionEvent`]:\n\
         //! `load.on::<event::action::HangingPlace>()` handles only that action. Each says which\n\
         //! fields of the record it fills.\n\n\
         #![allow(clippy::doc_markdown, reason = \"the documentation is the definition's\")]\n\n\
         use hybrid_abi::events::{event, gameplay_action};\n\n\
         use super::{ActionEvent, EventKind};\n\n",
    );
    for c in LAYOUT.consts {
        let Some(name) = c.name.strip_prefix(GROUP) else {
            continue;
        };
        let marker = camel(name);
        let kind = kind_of(name);
        doc(&mut out, c.docs);
        let _ = writeln!(out, "///\n/// Kind: `{kind}`.");
        let _ = writeln!(
            out,
            "#[derive(Debug)]\npub enum {marker} {{}}\n\n\
             impl EventKind for {marker} {{\n    \
             const KIND: u32 = event::{kind};\n    \
             type Event<'a> = ActionEvent<'a>;\n\n    \
             fn accepts(event: &ActionEvent<'_>) -> bool {{\n        \
             event.action() == gameplay_action::{name}\n    }}\n}}\n"
        );
    }
    finish(out)
}
