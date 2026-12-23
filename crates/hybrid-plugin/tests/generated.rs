//! The event views of the SDK (`src/event/records.rs`) are generated from the ABI's definition
//! of the events: one marker type per event kind, one view per record. This test fails when the
//! file is out of date; `HYBRID_BLESS=1 cargo test -p hybrid-plugin --test generated`
//! writes it.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use hybrid_abi::events::LAYOUT;

#[path = "generated/actions.rs"]
mod actions;
#[path = "generated/props.rs"]
mod props;
use hybrid_abi::layout::{FieldLayout, StructLayout};

const COPY: [&str; 16] = [
    "Uuid",
    "WorldHandle",
    "BlockPos",
    "Vec3",
    "Location",
    "Aabb",
    "BlockBox",
    "Key",
    "BlockState",
    "u32",
    "i32",
    "u64",
    "i64",
    "f32",
    "f64",
    "u8",
];

const PRIMITIVES: [&str; 7] = ["u32", "i32", "u64", "i64", "f32", "f64", "u8"];

const KEYWORDS: [&str; 8] = ["type", "move", "ref", "in", "loop", "match", "use", "fn"];

/// Documentation of the definition as SDK documentation: links into the ABI become code.
fn doc(out: &mut String, indent: &str, lines: &[&str]) {
    for line in lines {
        let mut text = String::new();
        let mut rest = *line;
        while let Some(start) = rest.find("[`") {
            text.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            let Some(end) = after.find("`]") else {
                text.push_str(&rest[start..]);
                rest = "";
                break;
            };
            text.push_str(&after[..=end]);
            rest = &after[end + 2..];
            if rest.starts_with('(')
                && let Some(close) = rest.find(')')
            {
                rest = &rest[close + 1..];
            }
        }
        text.push_str(rest);
        let text = text.trim_end();
        if text.is_empty() {
            let _ = writeln!(out, "{indent}///");
        } else {
            let _ = writeln!(out, "{indent}/// {text}");
        }
    }
}

fn camel(name: &str) -> String {
    name.split('_')
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |c| {
                c.to_ascii_uppercase().to_string() + &chars.as_str().to_ascii_lowercase()
            })
        })
        .collect()
}

fn ident(name: &str) -> String {
    if KEYWORDS.contains(&name) {
        format!("r#{name}")
    } else {
        name.to_owned()
    }
}

/// Whether a handler may change a field (its documentation says so).
fn changeable(f: &FieldLayout) -> bool {
    f.docs
        .iter()
        .any(|d| d.to_ascii_lowercase().contains("changeable"))
}

/// The type of a list element: a record of the events or a type of the ABI's root.
fn element_ty(ty: &str) -> String {
    if LAYOUT.structs.iter().any(|s| s.name == ty) {
        format!("abi::events::{ty}")
    } else {
        abi_ty(ty)
    }
}

fn abi_ty(ty: &str) -> String {
    if PRIMITIVES.contains(&ty) {
        ty.to_owned()
    } else {
        format!("abi::{ty}")
    }
}

/// The kinds: constant name, record, documentation.
fn kinds() -> Vec<(&'static str, String, &'static [&'static str])> {
    LAYOUT
        .consts
        .iter()
        .filter_map(|c| {
            let name = c.name.strip_prefix("event::")?;
            let docs = c.docs.join(" ");
            let start = docs.find("events::")? + "events::".len();
            let record: String = docs[start..]
                .chars()
                .take_while(char::is_ascii_alphanumeric)
                .collect();
            (name != "FIRST_CUSTOM").then_some((name, record, c.docs))
        })
        .collect()
}

#[allow(
    clippy::panic,
    reason = "a test: a field type without a view must fail it"
)]
fn field(out: &mut String, f: &FieldLayout) {
    let name = ident(f.name);
    let ty = f.ty.replace(' ', "");
    if f.name == "header" {
        return;
    }
    if let Some(base) = f.name.strip_suffix("_out") {
        let (what, body) = match ty.as_str() {
            "*constTextOut" => (
                "text: &crate::Text",
                format!("self.lent.set_text(self.raw.{name}, text);"),
            ),
            "*constItemsOut" => (
                "items: &[abi::ItemStack]",
                format!("self.lent.set_items(self.raw.{name}, items);"),
            ),
            _ => return,
        };
        doc(out, "    ", f.docs);
        let _ = writeln!(
            out,
            "    pub fn set_{base}(&mut self, {what}) {{\n        {body}\n    }}\n"
        );
        return;
    }
    doc(out, "    ", f.docs);
    match ty.as_str() {
        t if COPY.contains(&t) => {
            let t = abi_ty(t);
            let _ = writeln!(
                out,
                "    pub fn {name}(&self) -> {t} {{\n        self.raw.{name}\n    }}\n"
            );
            if changeable(f) {
                let _ = writeln!(out, "    /// Changes `{}`.", f.name);
                let _ = writeln!(
                    out,
                    "    pub fn set_{}(&mut self, value: {t}) {{\n        self.raw.{name} = value;\n    }}\n",
                    f.name
                );
            }
        }
        "Bool" => {
            let _ = writeln!(
                out,
                "    pub fn {name}(&self) -> bool {{\n        self.raw.{name} != 0\n    }}\n"
            );
            if changeable(f) {
                let _ = writeln!(out, "    /// Changes `{}`.", f.name);
                let _ = writeln!(
                    out,
                    "    pub fn set_{}(&mut self, value: bool) {{\n        self.raw.{name} = abi::Bool::from(value);\n    }}\n",
                    f.name
                );
            }
        }
        "Str" => {
            let _ = writeln!(
                out,
                "    pub fn {name}(&self) -> &'a str {{\n        self.lent.str(self.raw.{name})\n    }}\n"
            );
        }
        "Bytes" => {
            let _ = writeln!(
                out,
                "    pub fn {name}(&self) -> &'a [u8] {{\n        self.lent.bytes(self.raw.{name})\n    }}\n"
            );
        }
        "ItemStack" => {
            let _ = writeln!(
                out,
                "    pub fn {name}(&self) -> crate::event::ItemRef<'a> {{\n        crate::event::ItemRef::new(self.raw.{name})\n    }}\n"
            );
        }
        "Items<ItemStack>" => {
            let _ = writeln!(
                out,
                "    pub fn {name}(&self) -> Vec<crate::event::ItemRef<'a>> {{\n        self.lent.items(self.raw.{name}).iter().map(|&h| crate::event::ItemRef::new(h)).collect()\n    }}\n"
            );
        }
        "Items<Str>" => {
            let _ = writeln!(
                out,
                "    pub fn {name}(&self) -> Vec<&'a str> {{\n        self.lent.strs(self.raw.{name})\n    }}\n"
            );
        }
        t if t.starts_with("Items<") => {
            let inner = element_ty(&t["Items<".len()..t.len() - 1]);
            let _ = writeln!(
                out,
                "    pub fn {name}(&self) -> &'a [{inner}] {{\n        self.lent.items(self.raw.{name})\n    }}\n"
            );
        }
        t if t.starts_with("ItemsMut<") => {
            let inner = element_ty(&t["ItemsMut<".len()..t.len() - 1]);
            let _ = writeln!(
                out,
                "    pub fn {name}(&mut self) -> &mut [{inner}] {{\n        self.lent.items_mut(self.raw.{name})\n    }}\n"
            );
        }
        other => panic!("no view for field {} of type {other}", f.name),
    }
}

/// Whether a field reads or writes through the record's pointers: its view keeps the
/// record's `Lent` proof for it.
fn borrows(f: &FieldLayout) -> bool {
    let ty = f.ty.replace(' ', "");
    matches!(
        ty.as_str(),
        "Str" | "Bytes" | "*constTextOut" | "*constItemsOut"
    ) || ty.starts_with("Items<")
        || ty.starts_with("ItemsMut<")
}

fn record(out: &mut String, s: &StructLayout, kinds: &[String]) {
    let lent = s.fields.iter().any(borrows);
    doc(out, "", s.docs);
    let _ = writeln!(out, "///\n/// The record of {}.", kinds.join(", "));
    let _ = writeln!(
        out,
        "#[derive(Debug)]\npub struct {0}<'a> {{\n    raw: &'a mut abi::events::{0},\n{1}}}\n",
        s.name,
        if lent {
            "    lent: crate::event::Lent,\n"
        } else {
            ""
        }
    );
    let _ = writeln!(
        out,
        "impl<'a> Event<'a> for {0}<'a> {{\n    type Raw = abi::events::{0};\n",
        s.name
    );
    let _ = writeln!(
        out,
        "    fn wrap(raw: &'a mut abi::events::{}, {}: crate::event::Lent) -> Self {{\n        Self {{ {} }}\n    }}\n",
        s.name,
        if lent { "lent" } else { "_lent" },
        if lent { "raw, lent" } else { "raw" }
    );
    let _ = writeln!(
        out,
        "    fn header(&self) -> &abi::EventHeader {{\n        &self.raw.header\n    }}\n"
    );
    let _ = writeln!(
        out,
        "    fn header_mut(&mut self) -> &mut abi::EventHeader {{\n        &mut self.raw.header\n    }}\n}}\n"
    );
    let _ = writeln!(out, "impl<'a> {}<'a> {{", s.name);
    let _ = writeln!(
        out,
        "    /// The record as the ABI passes it.\n    pub fn raw(&self) -> &abi::events::{} {{\n        self.raw\n    }}\n",
        s.name
    );
    for f in s.fields {
        field(out, f);
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    let _ = writeln!(out, "}}\n");
}

/// The file of the records of an event area (the kind's high byte). Large areas are split so no
/// file grows past the line limit: the later player events (from `PLAYER_CUSTOM_CLICK` on, and
/// those after the voice events, from `TAB_COMPLETE` on), the
/// block mechanics (from `NOTE_PLAY` on) and reactions (from `BLOCK_PHYSICS` on), the containers (from `PREPARE_RESULT` on), the
/// gameplay events (from `ENTITY_EXHAUSTION` on), the vehicle events and the areas after the
/// world's (server, operator tools, voice) have their own.
fn area_file(kind: i64) -> &'static str {
    match kind >> 8 {
        1 if kind >= 0x138 => "player_later",
        1 if kind >= 0x122 => "player_actions",
        1 => "player",
        2 if kind >= 0x214 => "gameplay",
        2 | 3 => "entity",
        4 => "vehicle",
        5 if kind >= 0x51A => "block_reactions",
        5 if kind >= 0x512 => "block_mechanics",
        5 => "block",
        6 if kind >= 0x60E => "containers",
        6 => "inventory",
        7 => "world",
        _ => "server",
    }
}

const HEADER: &str = "//! Generated from the ABI's definition of the events by `tests/generated.rs`: do not edit.\n\n";

/// The generated files: their path below `src/event/` and their text.
#[allow(
    clippy::panic,
    reason = "a test: a kind without its record must fail it"
)]
fn render() -> Vec<(String, String)> {
    let kinds = kinds();
    let mut files = Vec::new();
    let value = |name: &str| {
        LAYOUT
            .consts
            .iter()
            .find(|c| c.name == format!("event::{name}"))
            .map_or(0, |c| c.value)
    };
    // The markers in two files (at most 1500 lines each): the player and entity areas, then
    // the vehicle, block, inventory and world areas.
    for (file, low) in [("kinds.rs", true), ("kinds_world.rs", false)] {
        let mut out = String::from(HEADER);
        out.push_str("#![allow(clippy::doc_markdown, reason = \"the documentation is the definition's\")]\n#![allow(clippy::wildcard_imports, reason = \"every record of the events\")]\n\nuse hybrid_abi as abi;\n\nuse super::EventKind;\nuse super::records::*;\n\n");
        for (name, record, docs) in kinds
            .iter()
            .filter(|(name, _, _)| (value(name) >> 8 <= 3) == low)
        {
            doc(&mut out, "", docs);
            let marker = camel(name);
            let _ = writeln!(out, "#[derive(Debug)]\npub enum {marker} {{}}\n");
            let _ = writeln!(
                out,
                "impl EventKind for {marker} {{\n    const KIND: u32 = abi::events::event::{name};\n    type Event<'a> = {record}<'a>;\n}}\n"
            );
        }
        files.push((file.to_owned(), finish(out)));
    }
    let mut by_file: Vec<(&str, Vec<String>)> = [
        "player",
        "player_actions",
        "player_later",
        "entity",
        "gameplay",
        "vehicle",
        "block",
        "block_mechanics",
        "block_reactions",
        "inventory",
        "containers",
        "world",
        "server",
    ]
    .iter()
    .map(|f| (*f, Vec::new()))
    .collect();
    let mut seen = BTreeSet::new();
    for (name, record, _) in &kinds {
        if seen.insert(record.clone()) {
            let file = area_file(value(name));
            if let Some((_, records)) = by_file.iter_mut().find(|(f, _)| *f == file) {
                records.push(record.clone());
            }
        }
    }
    if let Some((_, records)) = by_file.iter_mut().find(|(f, _)| *f == "world") {
        records.push("CustomEvent".to_owned());
    }
    let mut module = String::from(HEADER);
    module.push_str("//! The views of the event records, by area.\n\n");
    for (file, records) in &by_file {
        let _ = writeln!(module, "mod {file};");
        let mut out = String::from(HEADER);
        out.push_str("#![allow(clippy::doc_markdown, reason = \"the documentation is the definition's\")]\n#![allow(clippy::elidable_lifetime_names, reason = \"generated uniformly for records with and without borrowed fields\")]\n\nuse hybrid_abi as abi;\n\nuse crate::event::Event;\n\n");
        for name in records {
            let s = LAYOUT
                .structs
                .iter()
                .find(|s| s.name == name)
                .unwrap_or_else(|| panic!("no record {name}"));
            let mut of: Vec<String> = kinds
                .iter()
                .filter(|(_, r, _)| r == name)
                .map(|(k, _, _)| format!("[`{}`](super::super::{})", camel(k), camel(k)))
                .collect();
            if of.is_empty() {
                of.push("plugin events ([`Custom`](super::super::Custom))".to_owned());
            }
            record(&mut out, s, &of);
        }
        files.push((format!("records/{file}.rs"), finish(out)));
    }
    module.push('\n');
    for (file, _) in &by_file {
        let _ = writeln!(module, "pub use {file}::*;");
    }
    files.push(("records/mod.rs".to_owned(), finish(module)));
    files
}

fn finish(mut out: String) -> String {
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

#[test]
fn event_views_are_current() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/event");
    let bless = std::env::var_os("HYBRID_BLESS").is_some();
    for (path, text) in render() {
        let path = dir.join(path);
        if bless {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            continue;
        }
        let current = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            current == text,
            "{} is out of date: HYBRID_BLESS=1 cargo test -p hybrid-plugin --test generated",
            path.display()
        );
    }
}

#[test]
fn action_kinds_are_current() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/event/action.rs");
    let text = actions::render();
    if std::env::var_os("HYBRID_BLESS").is_some() {
        std::fs::write(&path, text).unwrap();
        return;
    }
    let current = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        current == text,
        "{} is out of date: HYBRID_BLESS=1 cargo test -p hybrid-plugin --test generated",
        path.display()
    );
}

#[test]
fn prop_views_are_current() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/props");
    let bless = std::env::var_os("HYBRID_BLESS").is_some();
    for (path, text) in props::render() {
        let path = dir.join(path);
        if bless {
            std::fs::write(&path, text).unwrap();
            continue;
        }
        let current = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            current == text,
            "{} is out of date: HYBRID_BLESS=1 cargo test -p hybrid-plugin --test generated",
            path.display()
        );
    }
}
