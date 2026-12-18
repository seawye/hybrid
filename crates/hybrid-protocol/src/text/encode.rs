//! Encoding of components to NBT and JSON.

use super::{
    Arg, ClickEvent, Component, Content, DEFAULT_ATLAS, HoverEvent, NbtSource, ObjectInfo, Style,
    java_double, java_float,
};
use hybrid_nbt::{Compound, List, Tag};
use serde_json::{Map, Number, Value};

pub(super) fn bool_tag(v: bool) -> Tag {
    Tag::Byte(i8::from(v))
}

fn opt_component_nbt(c: &mut Compound, name: &str, v: Option<&Component>) {
    if let Some(v) = v {
        c.insert(name, v.to_nbt());
    }
}

pub(super) fn content_to_nbt(content: &Content, c: &mut Compound) {
    match content {
        Content::Text(t) => c.insert("text", t.as_str()),
        Content::Translatable {
            key,
            fallback,
            args,
        } => {
            c.insert("translate", key.as_str());
            if let Some(f) = fallback {
                c.insert("fallback", f.as_str());
            }
            if !args.is_empty() {
                c.insert("with", List(args.iter().map(arg_to_nbt).collect()));
            }
        }
        Content::Score { name, objective } => {
            let inner = Compound::new()
                .with("name", name.as_str())
                .with("objective", objective.as_str())
                .in_java_hash_order();
            c.insert("score", inner);
        }
        Content::Selector { pattern, separator } => {
            c.insert("selector", pattern.as_str());
            opt_component_nbt(c, "separator", separator.as_deref());
        }
        Content::Keybind(k) => c.insert("keybind", k.as_str()),
        Content::Nbt {
            path,
            interpret,
            plain,
            separator,
            source,
        } => {
            c.insert("nbt", path.as_str());
            if *interpret {
                c.insert("interpret", bool_tag(true));
            }
            if *plain {
                c.insert("plain", bool_tag(true));
            }
            opt_component_nbt(c, "separator", separator.as_deref());
            match source {
                NbtSource::Entity(s) => c.insert("entity", s.as_str()),
                NbtSource::Block(s) => c.insert("block", s.as_str()),
                NbtSource::Storage(s) => c.insert("storage", s.as_str()),
            }
        }
        Content::Object { info, fallback } => {
            match info {
                ObjectInfo::Atlas { atlas, sprite } => {
                    if atlas != DEFAULT_ATLAS {
                        c.insert("atlas", atlas.as_str());
                    }
                    c.insert("sprite", sprite.as_str());
                }
                ObjectInfo::Player { player, hat } => {
                    c.insert("player", player.0.clone());
                    if !*hat {
                        c.insert("hat", bool_tag(false));
                    }
                }
            }
            opt_component_nbt(c, "fallback", fallback.as_deref());
        }
    }
}

fn arg_to_nbt(arg: &Arg) -> Tag {
    match arg {
        Arg::Component(c) => c.to_nbt(),
        Arg::String(s) => Tag::String(s.clone()),
        Arg::Byte(v) => Tag::Byte(*v),
        Arg::Short(v) => Tag::Short(*v),
        Arg::Int(v) => Tag::Int(*v),
        Arg::Long(v) => Tag::Long(*v),
        Arg::Float(v) => Tag::Float(*v),
        Arg::Double(v) => Tag::Double(*v),
        Arg::Bool(v) => bool_tag(*v),
    }
}

pub(super) fn style_to_nbt(s: &Style, c: &mut Compound) {
    if let Some(color) = s.color {
        c.insert("color", color.serialize());
    }
    if let Some(v) = s.shadow_color {
        c.insert("shadow_color", Tag::Int(v));
    }
    for (name, v) in [
        ("bold", s.bold),
        ("italic", s.italic),
        ("underlined", s.underlined),
        ("strikethrough", s.strikethrough),
        ("obfuscated", s.obfuscated),
    ] {
        if let Some(v) = v {
            c.insert(name, bool_tag(v));
        }
    }
    if let Some(e) = &s.click_event {
        c.insert("click_event", click_to_nbt(e));
    }
    if let Some(e) = &s.hover_event {
        c.insert("hover_event", hover_to_nbt(e));
    }
    if let Some(i) = &s.insertion {
        c.insert("insertion", i.as_str());
    }
    if let Some(f) = &s.font {
        c.insert("font", f.as_str());
    }
}

/// `KeyDispatchCodec` writes the value's fields first, then the action.
fn click_to_nbt(e: &ClickEvent) -> Tag {
    let mut c = Compound::new();
    match e {
        ClickEvent::OpenUrl(v) => c.insert("url", v.as_str()),
        ClickEvent::OpenFile(v) => c.insert("path", v.as_str()),
        ClickEvent::RunCommand(v) | ClickEvent::SuggestCommand(v) => {
            c.insert("command", v.as_str());
        }
        ClickEvent::ShowDialog(d) => c.insert("dialog", d.0.clone()),
        ClickEvent::ChangePage(p) => c.insert("page", Tag::Int(*p)),
        ClickEvent::CopyToClipboard(v) => c.insert("value", v.as_str()),
        ClickEvent::Custom { id, payload } => {
            c.insert("id", id.as_str());
            if let Some(p) = payload {
                c.insert("payload", p.0.clone());
            }
        }
    }
    c.insert("action", e.action());
    Tag::Compound(c.in_java_hash_order())
}

fn hover_to_nbt(e: &HoverEvent) -> Tag {
    let mut c = Compound::new();
    match e {
        HoverEvent::ShowText(t) => c.insert("value", t.to_nbt()),
        HoverEvent::ShowItem {
            id,
            count,
            components,
        } => {
            c.insert("id", id.as_str());
            if *count != 1 {
                c.insert("count", Tag::Int(*count));
            }
            if let Some(p) = components {
                c.insert("components", p.0.clone());
            }
        }
        HoverEvent::ShowEntity { id, uuid, name } => {
            c.insert("id", id.as_str());
            c.insert("uuid", Tag::uuid(*uuid));
            if let Some(n) = name {
                c.insert("name", n.to_nbt());
            }
        }
    }
    c.insert("action", e.action());
    Tag::Compound(c.in_java_hash_order())
}

// ---------------------------------------------------------------------------------------------
// JSON encoding in codec order.

/// An ordered JSON tree (Gson keeps insertion order; `serde_json` maps here do not).
pub(super) enum Json {
    Scalar(Value),
    /// A float or double as Gson writes it (`Float.toString`, `Double.toString`).
    Decimal(String),
    Array(Vec<Json>),
    Object(Vec<(&'static str, Json)>),
    /// An object with owned keys (opaque NBT compounds).
    OwnedObject(Vec<(String, Json)>),
}

impl Json {
    fn str(s: &str) -> Self {
        Self::Scalar(Value::String(s.to_owned()))
    }

    pub(super) fn write(&self, out: &mut String) {
        match self {
            Self::Scalar(v) => out.push_str(&v.to_string()),
            Self::Decimal(v) => out.push_str(v),
            Self::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Self::Object(fields) => {
                out.push('{');
                for (i, (k, v)) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&Value::String((*k).to_owned()).to_string());
                    out.push(':');
                    v.write(out);
                }
                out.push('}');
            }
            Self::OwnedObject(fields) => {
                out.push('{');
                for (i, (k, v)) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&Value::String(k.clone()).to_string());
                    out.push(':');
                    v.write(out);
                }
                out.push('}');
            }
        }
    }
}

pub(super) fn json_value(j: &Json) -> Value {
    match j {
        Json::Scalar(v) => v.clone(),
        Json::Decimal(v) => serde_json::from_str(v).unwrap_or(Value::Null),
        Json::Array(items) => Value::Array(items.iter().map(json_value).collect()),
        Json::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(k, v)| ((*k).to_owned(), json_value(v)))
                .collect::<Map<String, Value>>(),
        ),
        Json::OwnedObject(fields) => Value::Object(
            fields
                .iter()
                .map(|(k, v)| (k.clone(), json_value(v)))
                .collect::<Map<String, Value>>(),
        ),
    }
}

/// A finite float in Java's form; others are `null` like `serde_json` writes them.
fn json_decimal(text: String, finite: bool) -> Json {
    if finite {
        Json::Decimal(text)
    } else {
        Json::Scalar(Value::Null)
    }
}

/// `NbtOps` → `JsonOps` conversion of opaque data.
fn tag_to_json(tag: &Tag) -> Json {
    let num = |n: Number| Json::Scalar(Value::Number(n));
    match tag {
        Tag::Byte(v) => num(Number::from(*v)),
        Tag::Short(v) => num(Number::from(*v)),
        Tag::Int(v) => num(Number::from(*v)),
        Tag::Long(v) => num(Number::from(*v)),
        Tag::Float(v) => json_decimal(java_float(*v), v.is_finite()),
        Tag::Double(v) => json_decimal(java_double(*v), v.is_finite()),
        Tag::String(s) => Json::str(s),
        Tag::ByteArray(a) => Json::Array(a.iter().map(|v| num(Number::from(*v))).collect()),
        Tag::IntArray(a) => Json::Array(a.iter().map(|v| num(Number::from(*v))).collect()),
        Tag::LongArray(a) => Json::Array(a.iter().map(|v| num(Number::from(*v))).collect()),
        Tag::List(l) => Json::Array(l.0.iter().map(tag_to_json).collect()),
        Tag::Compound(c) => Json::OwnedObject(
            c.iter()
                .map(|(k, v)| (k.to_owned(), tag_to_json(v)))
                .collect(),
        ),
    }
}

impl Component {
    pub(super) fn to_json_tree(&self) -> Json {
        if let Some(t) = self.collapsed() {
            return Json::str(t);
        }
        let mut f: Vec<(&'static str, Json)> = Vec::new();
        content_to_json(&self.content, &mut f);
        if !self.extra.is_empty() {
            f.push((
                "extra",
                Json::Array(self.extra.iter().map(Self::to_json_tree).collect()),
            ));
        }
        style_to_json(&self.style, &mut f);
        Json::Object(f)
    }
}

fn content_to_json(content: &Content, f: &mut Vec<(&'static str, Json)>) {
    let opt = |f: &mut Vec<(&'static str, Json)>, name, v: &Option<Box<Component>>| {
        if let Some(v) = v {
            f.push((name, v.to_json_tree()));
        }
    };
    match content {
        Content::Text(t) => f.push(("text", Json::str(t))),
        Content::Translatable {
            key,
            fallback,
            args,
        } => {
            f.push(("translate", Json::str(key)));
            if let Some(fb) = fallback {
                f.push(("fallback", Json::str(fb)));
            }
            if !args.is_empty() {
                f.push(("with", Json::Array(args.iter().map(arg_to_json).collect())));
            }
        }
        Content::Score { name, objective } => f.push((
            "score",
            Json::Object(vec![
                ("name", Json::str(name)),
                ("objective", Json::str(objective)),
            ]),
        )),
        Content::Selector { pattern, separator } => {
            f.push(("selector", Json::str(pattern)));
            opt(f, "separator", separator);
        }
        Content::Keybind(k) => f.push(("keybind", Json::str(k))),
        Content::Nbt {
            path,
            interpret,
            plain,
            separator,
            source,
        } => {
            f.push(("nbt", Json::str(path)));
            if *interpret {
                f.push(("interpret", Json::Scalar(Value::Bool(true))));
            }
            if *plain {
                f.push(("plain", Json::Scalar(Value::Bool(true))));
            }
            opt(f, "separator", separator);
            match source {
                NbtSource::Entity(s) => f.push(("entity", Json::str(s))),
                NbtSource::Block(s) => f.push(("block", Json::str(s))),
                NbtSource::Storage(s) => f.push(("storage", Json::str(s))),
            }
        }
        Content::Object { info, fallback } => {
            match info {
                ObjectInfo::Atlas { atlas, sprite } => {
                    if atlas != DEFAULT_ATLAS {
                        f.push(("atlas", Json::str(atlas)));
                    }
                    f.push(("sprite", Json::str(sprite)));
                }
                ObjectInfo::Player { player, hat } => {
                    f.push(("player", tag_to_json(&player.0)));
                    if !*hat {
                        f.push(("hat", Json::Scalar(Value::Bool(false))));
                    }
                }
            }
            opt(f, "fallback", fallback);
        }
    }
}

fn arg_to_json(arg: &Arg) -> Json {
    let num = |n: Number| Json::Scalar(Value::Number(n));
    match arg {
        Arg::Component(c) => c.to_json_tree(),
        Arg::String(s) => Json::str(s),
        Arg::Byte(v) => num(Number::from(*v)),
        Arg::Short(v) => num(Number::from(*v)),
        Arg::Int(v) => num(Number::from(*v)),
        Arg::Long(v) => num(Number::from(*v)),
        Arg::Float(v) => json_decimal(java_float(*v), v.is_finite()),
        Arg::Double(v) => json_decimal(java_double(*v), v.is_finite()),
        Arg::Bool(v) => Json::Scalar(Value::Bool(*v)),
    }
}

fn style_to_json(s: &Style, f: &mut Vec<(&'static str, Json)>) {
    if let Some(color) = s.color {
        f.push(("color", Json::str(&color.serialize())));
    }
    if let Some(v) = s.shadow_color {
        f.push(("shadow_color", Json::Scalar(Value::Number(Number::from(v)))));
    }
    for (name, v) in [
        ("bold", s.bold),
        ("italic", s.italic),
        ("underlined", s.underlined),
        ("strikethrough", s.strikethrough),
        ("obfuscated", s.obfuscated),
    ] {
        if let Some(v) = v {
            f.push((name, Json::Scalar(Value::Bool(v))));
        }
    }
    if let Some(e) = &s.click_event {
        let mut c: Vec<(&'static str, Json)> = Vec::new();
        match e {
            ClickEvent::OpenUrl(v) => c.push(("url", Json::str(v))),
            ClickEvent::OpenFile(v) => c.push(("path", Json::str(v))),
            ClickEvent::RunCommand(v) | ClickEvent::SuggestCommand(v) => {
                c.push(("command", Json::str(v)));
            }
            ClickEvent::ShowDialog(d) => c.push(("dialog", tag_to_json(&d.0))),
            ClickEvent::ChangePage(p) => {
                c.push(("page", Json::Scalar(Value::Number(Number::from(*p)))));
            }
            ClickEvent::CopyToClipboard(v) => c.push(("value", Json::str(v))),
            ClickEvent::Custom { id, payload } => {
                c.push(("id", Json::str(id)));
                if let Some(p) = payload {
                    c.push(("payload", tag_to_json(&p.0)));
                }
            }
        }
        c.push(("action", Json::str(e.action())));
        f.push(("click_event", Json::Object(c)));
    }
    if let Some(e) = &s.hover_event {
        let mut c: Vec<(&'static str, Json)> = Vec::new();
        match e.as_ref() {
            HoverEvent::ShowText(t) => c.push(("value", t.to_json_tree())),
            HoverEvent::ShowItem {
                id,
                count,
                components,
            } => {
                c.push(("id", Json::str(id)));
                if *count != 1 {
                    c.push(("count", Json::Scalar(Value::Number(Number::from(*count)))));
                }
                if let Some(p) = components {
                    c.push(("components", tag_to_json(&p.0)));
                }
            }
            HoverEvent::ShowEntity { id, uuid, name } => {
                c.push(("id", Json::str(id)));
                let ints = hybrid_nbt::snbt::uuid_to_ints(*uuid);
                c.push((
                    "uuid",
                    Json::Array(
                        ints.iter()
                            .map(|v| Json::Scalar(Value::Number(Number::from(*v))))
                            .collect(),
                    ),
                ));
                if let Some(n) = name {
                    c.push(("name", n.to_json_tree()));
                }
            }
        }
        c.push(("action", Json::str(e.action())));
        f.push(("hover_event", Json::Object(c)));
    }
    if let Some(i) = &s.insertion {
        f.push(("insertion", Json::str(i)));
    }
    if let Some(font) = &s.font {
        f.push(("font", Json::str(font)));
    }
}

// ---------------------------------------------------------------------------------------------
// Decoding: one decoder over NBT and JSON input through a small view trait.
