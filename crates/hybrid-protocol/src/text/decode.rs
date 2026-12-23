//! Decoding of components from NBT and JSON.

use super::{
    Arg, ClickEvent, Color, Component, Content, DEFAULT_ATLAS, HoverEvent, MAX_DEPTH, NbtSource,
    ObjectInfo, OpaqueNbt, Result, Style, TextError, bool_tag,
};
use crate::work::At;
use hybrid_data::names;
use hybrid_nbt::{Compound, List, Tag};
use serde_json::Value;
use std::borrow::Cow;

/// A read-only view of a decoded value (NBT tag or JSON value).
pub(super) trait Input: Sized {
    fn as_str(&self) -> Option<&str>;
    /// A number as `i64` (any integral or floating value, truncated like `Number.intValue`).
    fn as_i64(&self) -> Option<i64>;
    /// `getBooleanValue`: a boolean or a number.
    fn as_bool(&self) -> Option<bool>;
    /// List elements.
    fn as_list(&self) -> Option<Vec<Self>>;
    /// A field of a map.
    fn field(&self, name: &str) -> Option<Self>;
    fn is_map(&self) -> bool;
    /// A UUID: an int array of 4 or a UUID string (`UUIDUtil.LENIENT_CODEC`).
    fn as_uuid(&self) -> Option<u128>;
    /// The value as opaque NBT, borrowed where it is NBT already.
    fn tag(&self) -> Option<Cow<'_, Tag>>;
    /// The value as opaque NBT of its own.
    fn to_tag(&self) -> Option<Tag> {
        self.tag().map(Cow::into_owned)
    }
    /// A translation argument primitive, if this is one.
    fn as_primitive(&self) -> Option<Arg>;
}

#[derive(Clone, Copy)]
pub(super) struct NbtIn<'a>(pub(super) &'a Tag);

impl Input for NbtIn<'_> {
    fn as_str(&self) -> Option<&str> {
        self.0.as_str()
    }

    fn as_i64(&self) -> Option<i64> {
        match self.0 {
            Tag::Byte(v) => Some(i64::from(*v)),
            Tag::Short(v) => Some(i64::from(*v)),
            Tag::Int(v) => Some(i64::from(*v)),
            Tag::Long(v) => Some(*v),
            Tag::Float(v) => float_to_i64(f64::from(*v)),
            Tag::Double(v) => float_to_i64(*v),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        self.as_i64().map(|v| v & 0xFF != 0)
    }

    fn as_list(&self) -> Option<Vec<Self>> {
        match self.0 {
            Tag::List(l) => Some(l.0.iter().map(NbtIn).collect()),
            _ => None,
        }
    }

    fn field(&self, name: &str) -> Option<Self> {
        match self.0 {
            Tag::Compound(c) => c.get(name).map(NbtIn),
            _ => None,
        }
    }

    fn is_map(&self) -> bool {
        matches!(self.0, Tag::Compound(_))
    }

    fn as_uuid(&self) -> Option<u128> {
        match self.0 {
            Tag::IntArray(a) => hybrid_nbt::uuid::from_ints(a),
            Tag::List(l) => {
                let ints: Option<Vec<i32>> =
                    l.0.iter()
                        .map(|t| match t {
                            Tag::Int(v) => Some(*v),
                            _ => None,
                        })
                        .collect();
                hybrid_nbt::uuid::from_ints(&ints?)
            }
            Tag::String(s) => parse_uuid(s),
            _ => None,
        }
    }

    fn tag(&self) -> Option<Cow<'_, Tag>> {
        Some(Cow::Borrowed(self.0))
    }

    fn as_primitive(&self) -> Option<Arg> {
        Some(match self.0 {
            Tag::String(s) => Arg::String(s.clone()),
            Tag::Byte(v) => Arg::Byte(*v),
            Tag::Short(v) => Arg::Short(*v),
            Tag::Int(v) => Arg::Int(*v),
            Tag::Long(v) => Arg::Long(*v),
            Tag::Float(v) => Arg::Float(*v),
            Tag::Double(v) => Arg::Double(*v),
            _ => return None,
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct JsonIn<'a>(pub(super) &'a Value);

impl Input for JsonIn<'_> {
    fn as_str(&self) -> Option<&str> {
        self.0.as_str()
    }

    fn as_i64(&self) -> Option<i64> {
        self.0
            .as_i64()
            .or_else(|| self.0.as_f64().and_then(float_to_i64))
    }

    fn as_bool(&self) -> Option<bool> {
        self.0
            .as_bool()
            .or_else(|| self.as_i64().map(|v| v & 0xFF != 0))
    }

    fn as_list(&self) -> Option<Vec<Self>> {
        self.0.as_array().map(|a| a.iter().map(JsonIn).collect())
    }

    fn field(&self, name: &str) -> Option<Self> {
        self.0.get(name).map(JsonIn)
    }

    fn is_map(&self) -> bool {
        self.0.is_object()
    }

    fn as_uuid(&self) -> Option<u128> {
        match self.0 {
            Value::Array(a) => {
                let ints: Option<Vec<i32>> = a
                    .iter()
                    .map(|v| v.as_i64().and_then(|v| i32::try_from(v).ok()))
                    .collect();
                hybrid_nbt::uuid::from_ints(&ints?)
            }
            Value::String(s) => parse_uuid(s),
            _ => None,
        }
    }

    fn tag(&self) -> Option<Cow<'_, Tag>> {
        json_to_tag(self.0, 0).map(Cow::Owned)
    }

    fn as_primitive(&self) -> Option<Arg> {
        Some(match self.0 {
            Value::String(s) => Arg::String(s.clone()),
            Value::Bool(b) => Arg::Bool(*b),
            Value::Number(n) => match n.as_i64() {
                Some(v) => i32::try_from(v).map_or(Arg::Long(v), Arg::Int),
                None => Arg::Double(n.as_f64()?),
            },
            _ => return None,
        })
    }
}

/// `JsonOps` → `NbtOps` conversion of opaque data (bounded by [`MAX_DEPTH`]).
fn json_to_tag(v: &Value, depth: usize) -> Option<Tag> {
    if depth > MAX_DEPTH {
        return None;
    }
    let depth = depth.saturating_add(1);
    Some(match v {
        Value::Null => return None,
        Value::Bool(b) => bool_tag(*b),
        Value::Number(n) => match n.as_i64() {
            Some(v) => i32::try_from(v).map_or(Tag::Long(v), Tag::Int),
            None => Tag::Double(n.as_f64()?),
        },
        Value::String(s) => Tag::String(s.clone()),
        Value::Array(a) => Tag::List(List(
            a.iter()
                .map(|v| json_to_tag(v, depth))
                .collect::<Option<Vec<_>>>()?,
        )),
        // JSON object keys are unique already.
        Value::Object(m) => Tag::Compound(Compound::from_unique(
            m.iter()
                .map(|(k, v)| Some((k.clone(), json_to_tag(v, depth)?)))
                .collect::<Option<Vec<_>>>()?,
        )),
    })
}

fn float_to_i64(v: f64) -> Option<i64> {
    // Java's `(int)`/`(long)` truncation; out-of-range values are rejected.
    let t = v.trunc();
    (-9.2e18..=9.2e18)
        .contains(&t)
        .then(|| format!("{t:.0}").parse().ok())?
}

/// A UUID in the dashed form `UUID.fromString` accepts.
fn parse_uuid(s: &str) -> Option<u128> {
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 5 || parts.iter().any(|p| p.is_empty() || p.len() > 16) {
        return None;
    }
    let widths = [32u32, 16, 16, 16, 48];
    let mut v: u128 = 0;
    for (p, w) in parts.iter().zip(widths) {
        let n = u128::from(u64::from_str_radix(p, 16).ok()?);
        let max = (1u128 << w).wrapping_sub(1);
        v = (v << w) | (n & max);
    }
    Some(v)
}

/// `Identifier.CODEC`: validates and adds the default namespace.
fn identifier(s: &str) -> Result<String> {
    let (ns, path) = hybrid_data::registry::split_identifier(s);
    let ns_ok = ns
        .chars()
        .all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_' | '-' | '.'));
    let path_ok = path
        .chars()
        .all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_' | '-' | '.' | '/'));
    if !ns_ok || !path_ok {
        return Err(TextError::new("invalid identifier"));
    }
    Ok(format!("{ns}:{path}"))
}

/// `ExtraCodecs.CHAT_STRING`: no `§`, no control characters, no DEL.
fn chat_string(s: &str) -> Result<String> {
    if s.chars().any(|c| c == '§' || c < ' ' || c == '\u{7f}') {
        return Err(TextError::new("illegal characters in command"));
    }
    Ok(s.to_owned())
}

fn req_str<I: Input>(v: &I, name: &str) -> Result<String> {
    v.field(name)
        .and_then(|f| f.as_str().map(str::to_owned))
        .ok_or(TextError::new("missing string field"))
}

/// `optionalFieldOf`: absent is fine, present but invalid is an error.
fn opt<I: Input, T>(v: &I, name: &str, f: impl FnOnce(&I) -> Option<T>) -> Result<Option<T>> {
    match v.field(name) {
        None => Ok(None),
        Some(x) => f(&x)
            .map(Some)
            .ok_or(TextError::new("invalid optional field")),
    }
}

#[inline(never)]
fn opt_component<I: Input>(v: &I, name: &str, at: At<'_>) -> Result<Option<Box<Component>>> {
    match v.field(name) {
        None => Ok(None),
        Some(x) => decode(&x, at).map(|c| Some(Box::new(c))),
    }
}

pub(super) fn decode<I: Input>(v: &I, at: At<'_>) -> Result<Component> {
    let mut out = Vec::with_capacity(1);
    decode_into(v, at, &mut out)?;
    out.pop().ok_or(TextError::new("not a component"))
}

/// Decodes one component and pushes it to `out`. Recursion goes through this small frame only
/// (values are built and moved in the non-inlined helpers below, also in debug builds), so
/// nesting up to [`MAX_DEPTH`] fits on a network thread's stack.
fn decode_into<I: Input>(v: &I, at: At<'_>, out: &mut Vec<Component>) -> Result<()> {
    let next = at
        .text_node()
        .ok_or(TextError::new("too deeply nested or too large"))?;
    if let Some(s) = v.as_str() {
        push_text(out, s);
        return Ok(());
    }
    if let Some(items) = v.as_list() {
        // `createFromList`: the first element with the others appended.
        let mut parts = Vec::with_capacity(items.len());
        for item in &items {
            decode_into(item, next, &mut parts)?;
        }
        return push_list(out, parts);
    }
    if !v.is_map() {
        return Err(TextError::new("not a component"));
    }
    let content = decode_content_boxed(v, next)?;
    let mut extra = Vec::new();
    if let Some(e) = v.field("extra") {
        let items = e.as_list().ok_or(TextError::new("extra is not a list"))?;
        if items.is_empty() {
            return Err(TextError::new("extra is empty"));
        }
        extra.reserve(items.len());
        for item in &items {
            decode_into(item, next, &mut extra)?;
        }
    }
    let style = decode_full_style(v, next)?;
    push_component(out, content, style, extra);
    Ok(())
}

#[inline(never)]
fn push_text(out: &mut Vec<Component>, s: &str) {
    out.push(Component::text(s));
}

#[inline(never)]
fn push_list(out: &mut Vec<Component>, parts: Vec<Component>) -> Result<()> {
    let mut parts = parts.into_iter();
    let mut first = parts.next().ok_or(TextError::new("empty component list"))?;
    first.extra.extend(parts);
    out.push(first);
    Ok(())
}

#[allow(
    clippy::boxed_local,
    reason = "the boxes keep the content and style out of `decode_into`'s frame"
)]
#[inline(never)]
fn push_component(
    out: &mut Vec<Component>,
    content: Box<Content>,
    style: Box<Style>,
    extra: Vec<Component>,
) {
    out.push(Component {
        content: *content,
        style: *style,
        extra,
    });
}

#[inline(never)]
fn decode_content_boxed<I: Input>(v: &I, at: At<'_>) -> Result<Box<Content>> {
    decode_content(v, at).map(Box::new)
}

/// The style with its hover event (which nests components).
#[inline(never)]
fn decode_full_style<I: Input>(v: &I, at: At<'_>) -> Result<Box<Style>> {
    let mut style = Box::new(decode_style(v, at)?);
    if let Some(e) = v.field("hover_event") {
        style.hover_event = Some(decode_hover(&e, at)?);
    }
    Ok(style)
}

/// Content types in `ComponentSerialization.bootstrap` order (the order of the fuzzy match).
const CONTENT_TYPES: [&str; 7] = [
    "text",
    "translatable",
    "keybind",
    "score",
    "selector",
    "nbt",
    "object",
];

#[inline(never)]
fn decode_content<I: Input>(v: &I, at: At<'_>) -> Result<Content> {
    if let Some(t) = v.field("type") {
        let name = t.as_str().ok_or(TextError::new("type is not a string"))?;
        if !CONTENT_TYPES.contains(&name) {
            return Err(TextError::new("unknown content type"));
        }
        return decode_content_of(v, name, at, &mut false);
    }
    // `selector` and `nbt` share the `separator` field: an invalid one is decoded only once, so
    // the cost of a decode stays linear in the size of the input.
    let mut separator_failed = false;
    CONTENT_TYPES
        .iter()
        .find_map(|name| decode_content_of(v, name, at, &mut separator_failed).ok())
        .ok_or(TextError::new("no content"))
}

/// Translatable content (the deepest nesting path) gets its own small frame.
#[inline(never)]
fn decode_content_of<I: Input>(
    v: &I,
    kind: &str,
    at: At<'_>,
    separator_failed: &mut bool,
) -> Result<Content> {
    match kind {
        "translatable" => decode_translatable(v, at),
        _ => decode_other_content(v, kind, at, separator_failed),
    }
}

#[inline(never)]
fn decode_translatable<I: Input>(v: &I, at: At<'_>) -> Result<Content> {
    let key = req_str(v, "translate")?;
    // `lenientOptionalFieldOf`: invalid counts as absent.
    let fallback = v
        .field("fallback")
        .and_then(|f| f.as_str().map(str::to_owned));
    let args = decode_args(v, at)?;
    Ok(Content::Translatable {
        key,
        fallback,
        args,
    })
}

#[inline(never)]
fn decode_other_content<I: Input>(
    v: &I,
    kind: &str,
    at: At<'_>,
    separator_failed: &mut bool,
) -> Result<Content> {
    Ok(match kind {
        "text" => Content::Text(req_str(v, "text")?),
        "keybind" => Content::Keybind(req_str(v, "keybind")?),
        "score" => {
            let s = v.field("score").ok_or(TextError::new("missing score"))?;
            Content::Score {
                name: req_str(&s, "name")?,
                objective: req_str(&s, "objective")?,
            }
        }
        "selector" => Content::Selector {
            pattern: Some(req_str(v, "selector")?)
                .filter(|p| crate::item::selector_parses(p))
                .ok_or(TextError::new("invalid selector"))?,
            separator: opt_component(v, "separator", at).inspect_err(|_| {
                *separator_failed = true;
            })?,
        },
        "nbt" => {
            let lenient_bool = |name| v.field(name).and_then(|f| f.as_bool()).unwrap_or(false);
            let interpret = lenient_bool("interpret");
            let plain = lenient_bool("plain");
            if interpret && plain {
                return Err(TextError::new("interpret and plain are both on"));
            }
            Content::Nbt {
                path: req_str(v, "nbt")?,
                interpret,
                plain,
                // `lenientOptionalFieldOf`: invalid counts as absent.
                separator: if *separator_failed {
                    None
                } else {
                    opt_component(v, "separator", at).unwrap_or(None)
                },
                source: decode_nbt_source(v)?,
            }
        }
        "object" => Content::Object {
            info: decode_object(v, at)?,
            fallback: opt_component(v, "fallback", at)?,
        },
        _ => return Err(TextError::new("unknown content type")),
    })
}

#[inline(never)]
fn decode_nbt_source<I: Input>(v: &I) -> Result<NbtSource> {
    let kinds = ["entity", "block", "storage"];
    let of = |kind: &str| -> Result<NbtSource> {
        Ok(match kind {
            "entity" => NbtSource::Entity(req_str(v, "entity")?),
            "block" => NbtSource::Block(req_str(v, "block")?),
            "storage" => NbtSource::Storage(identifier(&req_str(v, "storage")?)?),
            _ => return Err(TextError::new("unknown nbt source")),
        })
    };
    match v.field("source") {
        Some(s) => of(s.as_str().ok_or(TextError::new("source is not a string"))?),
        None => kinds
            .iter()
            .find_map(|k| of(k).ok())
            .ok_or(TextError::new("no nbt source")),
    }
}

#[inline(never)]
fn decode_object<I: Input>(v: &I, at: At<'_>) -> Result<ObjectInfo> {
    let of = |kind: &str| -> Result<ObjectInfo> {
        Ok(match kind {
            "atlas" => ObjectInfo::Atlas {
                atlas: match opt(v, "atlas", |a| a.as_str().map(str::to_owned))? {
                    Some(a) => identifier(&a)?,
                    None => DEFAULT_ATLAS.to_owned(),
                },
                sprite: identifier(&req_str(v, "sprite")?)?,
            },
            "player" => ObjectInfo::Player {
                player: decode_profile(v, at)?,
                hat: opt(v, "hat", Input::as_bool)?.unwrap_or(true),
            },
            _ => return Err(TextError::new("unknown object type")),
        })
    };
    match v.field("object") {
        Some(t) => of(t.as_str().ok_or(TextError::new("object is not a string"))?),
        None => ["atlas", "player"]
            .iter()
            .find_map(|k| of(k).ok())
            .ok_or(TextError::new("no object")),
    }
}

/// The profile of a player's head (`ResolvableProfile.CODEC`, as in the `profile` component).
#[inline(never)]
fn decode_profile<I: Input>(v: &I, at: At<'_>) -> Result<OpaqueNbt> {
    let player = v
        .field("player")
        .and_then(|p| p.to_tag())
        .ok_or(TextError::new("missing player"))?;
    let component = Tag::Compound(
        hybrid_nbt::Compound::new().with(names::data_component_type::PROFILE, player.clone()),
    );
    crate::components_nbt::check_patch_at(&component, &crate::item::InstalledRegistries, at)
        .map_err(|_| TextError::new("invalid player"))?;
    Ok(OpaqueNbt(player))
}

/// The dialog of a click event (`Dialog.CODEC`): the name of one, which has to exist once the
/// server is loaded, or a dialog of a known type with a title.
#[inline(never)]
fn decode_dialog<I: Input>(v: &I, at: At<'_>) -> Result<OpaqueNbt> {
    let dialog = v.field("dialog").ok_or(TextError::new("missing dialog"))?;
    if let Some(name) = dialog.as_str() {
        let name = identifier(name)?;
        if crate::item::registries_installed()
            && !crate::components::Registries::has_entry(
                &crate::item::InstalledRegistries,
                names::registry::DIALOG,
                &name,
            )
        {
            return Err(TextError::new("unknown dialog"));
        }
    } else {
        let kind = identifier(&req_str(&dialog, "type")?)?;
        let types = hybrid_data::registry::Registry::by_name(names::registry::DIALOG_TYPE);
        if types.is_none_or(|types| types.id(&kind).is_none()) {
            return Err(TextError::new("unknown dialog type"));
        }
        let title = dialog
            .field("title")
            .ok_or(TextError::new("dialog without a title"))?;
        decode_into(&title, at, &mut Vec::with_capacity(1))?;
    }
    dialog
        .to_tag()
        .map(OpaqueNbt)
        .ok_or(TextError::new("missing dialog"))
}

/// The `with` list. Each argument is `TranslatableContents.ARG_CODEC`: a primitive, or a
/// component that collapses to a string when it is plain text.
#[inline(never)]
fn decode_args<I: Input>(v: &I, at: At<'_>) -> Result<Vec<Arg>> {
    let Some(w) = v.field("with") else {
        return Ok(Vec::new());
    };
    let items = w.as_list().ok_or(TextError::new("with is not a list"))?;
    let mut args = Vec::with_capacity(items.len());
    let mut parts = Vec::with_capacity(1);
    for item in &items {
        if push_primitive_arg(&mut args, item) {
            continue;
        }
        decode_into(item, at, &mut parts)?;
        push_component_arg(&mut args, &mut parts);
    }
    Ok(args)
}

#[inline(never)]
fn push_primitive_arg<I: Input>(args: &mut Vec<Arg>, item: &I) -> bool {
    match item.as_primitive() {
        Some(p) => {
            args.push(p);
            true
        }
        None => false,
    }
}

#[inline(never)]
fn push_component_arg(args: &mut Vec<Arg>, parts: &mut Vec<Component>) {
    if let Some(c) = parts.pop() {
        args.push(match c.collapsed() {
            Some(t) => Arg::String(t.to_owned()),
            None => Arg::from(c),
        });
    }
}

/// `TextColor.parseColor`'s error.
#[cold]
fn invalid_color(color: &str) -> TextError {
    TextError(Cow::Owned(match color.strip_prefix('#') {
        Some(hex) if i32::from_str_radix(hex, 16).is_ok() => {
            format!("Color value out of range: {color}")
        }
        Some(_) => format!("Invalid color value: {color}"),
        None => format!("Invalid color name: {color}"),
    }))
}

/// `ExtraCodecs.ARGB_COLOR_CODEC`'s alternative form: `[r, g, b, a]` channels from 0 to 1
/// (`ARGB.colorFromFloat`).
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "`Number.floatValue()` and `ARGB.as8BitChannel` (`Mth.floor(v * 255)`, low 8 bits) like Java's casts"
)]
pub(crate) fn argb_from_floats(tag: &Tag) -> Option<i32> {
    let float = |t: &Tag| -> Option<f32> {
        Some(match *t {
            Tag::Float(v) => v,
            Tag::Double(v) => v as f32,
            _ => t.as_i64()? as f32,
        })
    };
    let floats: Vec<f32> = match tag {
        Tag::List(l) => l.0.iter().map(float).collect::<Option<_>>()?,
        Tag::ByteArray(a) => a.iter().map(|v| f32::from(*v)).collect(),
        Tag::IntArray(a) => a.iter().map(|v| *v as f32).collect(),
        Tag::LongArray(a) => a.iter().map(|v| *v as f32).collect(),
        _ => return None,
    };
    let [r, g, b, a] = floats.as_slice() else {
        return None;
    };
    let channel = |v: f32| (v * 255.0).floor() as i32 as u8;
    Some(i32::from_be_bytes([
        channel(*a),
        channel(*r),
        channel(*g),
        channel(*b),
    ]))
}

#[inline(never)]
pub(super) fn decode_style<I: Input>(v: &I, at: At<'_>) -> Result<Style> {
    let color = match opt(v, "color", |c| c.as_str().map(str::to_owned))? {
        Some(c) => Some(Color::parse(&c).ok_or_else(|| invalid_color(&c))?),
        None => None,
    };
    let int = |x: &I| x.as_i64().and_then(|v| i32::try_from(v).ok());
    Ok(Style {
        color,
        shadow_color: opt(v, "shadow_color", |x| {
            int(x).or_else(|| argb_from_floats(&x.to_tag()?))
        })?,
        bold: opt(v, "bold", Input::as_bool)?,
        italic: opt(v, "italic", Input::as_bool)?,
        underlined: opt(v, "underlined", Input::as_bool)?,
        strikethrough: opt(v, "strikethrough", Input::as_bool)?,
        obfuscated: opt(v, "obfuscated", Input::as_bool)?,
        click_event: match v.field("click_event") {
            Some(e) => Some(decode_click(&e, at)?),
            None => None,
        },
        // Decoded by the caller, outside this large frame.
        hover_event: None,
        insertion: opt(v, "insertion", |c| c.as_str().map(str::to_owned))?,
        font: match opt(v, "font", |c| c.as_str().map(str::to_owned))? {
            Some(f) => Some(identifier(&f)?),
            None => None,
        },
    })
}

#[inline(never)]
fn decode_click<I: Input>(v: &I, at: At<'_>) -> Result<ClickEvent> {
    let action = req_str(v, "action")?;
    Ok(match action.as_str() {
        "open_url" => {
            let url = req_str(v, "url")?;
            let lower = url.to_ascii_lowercase();
            if !lower.starts_with("http://") && !lower.starts_with("https://") {
                return Err(TextError::new("unsupported URL scheme"));
            }
            if !is_uri(&url) {
                return Err(TextError::new("invalid URL"));
            }
            ClickEvent::OpenUrl(url)
        }
        // `open_file` is not allowed from servers (`filterForSerialization`).
        "run_command" => ClickEvent::RunCommand(chat_string(&req_str(v, "command")?)?),
        "suggest_command" => ClickEvent::SuggestCommand(chat_string(&req_str(v, "command")?)?),
        "show_dialog" => ClickEvent::ShowDialog(decode_dialog(v, at)?),
        "change_page" => ClickEvent::ChangePage(
            v.field("page")
                .and_then(|p| p.as_i64())
                .and_then(|p| i32::try_from(p).ok())
                .filter(|p| *p >= 1)
                .ok_or(TextError::new("invalid page"))?,
        ),
        "copy_to_clipboard" => ClickEvent::CopyToClipboard(req_str(v, "value")?),
        "custom" => ClickEvent::Custom {
            id: identifier(&req_str(v, "id")?)?,
            payload: opt(v, "payload", Input::to_tag)?.map(OpaqueNbt),
        },
        _ => return Err(TextError::new("unknown click action")),
    })
}

/// Whether `java.net.URI` parses `url` (an `http`/`https` URL whose scheme was checked): only
/// legal characters, `%` escapes with two hex digits, brackets only in the authority, at most one
/// fragment and a non-empty rest after `//`.
fn is_uri(url: &str) -> bool {
    let Some((_, rest)) = url.split_once("://") else {
        return false;
    };
    if rest.is_empty() {
        return false;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let mut fragments = 0usize;
    let mut chars = rest.char_indices();
    while let Some((i, c)) = chars.next() {
        let ok = match c {
            // Unreserved and reserved characters.
            'a'..='z'
            | 'A'..='Z'
            | '0'..='9'
            | '-'
            | '_'
            | '.'
            | '!'
            | '~'
            | '*'
            | '\''
            | '('
            | ')'
            | ';'
            | '/'
            | '?'
            | ':'
            | '@'
            | '&'
            | '='
            | '+'
            | '$'
            | ',' => true,
            '[' | ']' => i < authority_end,
            '#' => {
                fragments = fragments.saturating_add(1);
                fragments == 1
            }
            '%' => {
                let hex = |c: Option<(usize, char)>| c.is_some_and(|(_, c)| c.is_ascii_hexdigit());
                hex(chars.next()) && hex(chars.next())
            }
            // `other`: non-ASCII characters that are neither controls nor spaces.
            c => !c.is_ascii() && !c.is_control() && !c.is_whitespace(),
        };
        if !ok {
            return false;
        }
    }
    true
}

#[inline(never)]
pub(super) fn decode_hover<I: Input>(v: &I, at: At<'_>) -> Result<Box<HoverEvent>> {
    let action = req_str(v, "action")?;
    let mut parts = Vec::with_capacity(1);
    match action.as_str() {
        "show_text" => {
            let value = v.field("value").ok_or(TextError::new("missing value"))?;
            decode_into(&value, at, &mut parts)?;
            show_text(parts)
        }
        "show_entity" => {
            let tooltip = decode_entity_tooltip(v)?;
            if let Some(name) = v.field("name") {
                decode_into(&name, at, &mut parts)?;
            }
            Ok(show_entity(tooltip, parts))
        }
        "show_item" => decode_item_tooltip(v, at),
        _ => Err(TextError::new("unknown hover action")),
    }
}

#[inline(never)]
fn show_text(mut parts: Vec<Component>) -> Result<Box<HoverEvent>> {
    let text = parts.pop().ok_or(TextError::new("missing value"))?;
    Ok(Box::new(HoverEvent::ShowText(text)))
}

#[inline(never)]
fn show_entity((id, uuid): (String, u128), mut parts: Vec<Component>) -> Box<HoverEvent> {
    Box::new(HoverEvent::ShowEntity {
        id,
        uuid,
        name: parts.pop(),
    })
}

#[inline(never)]
fn decode_entity_tooltip<I: Input>(v: &I) -> Result<(String, u128)> {
    let id = identifier(&req_str(v, "id")?)?;
    if hybrid_data::entity::EntityTypeId::by_name(&id).is_none() {
        return Err(TextError::new("unknown entity type"));
    }
    Ok((
        id,
        v.field("uuid")
            .and_then(|u| u.as_uuid())
            .ok_or(TextError::new("invalid uuid"))?,
    ))
}

#[inline(never)]
fn decode_item_tooltip<I: Input>(v: &I, at: At<'_>) -> Result<Box<HoverEvent>> {
    let id = identifier(&req_str(v, "id")?)?;
    // `Item.CODEC`: a registered item other than air.
    if id == names::item::AIR || hybrid_data::item::ItemId::by_name(&id).is_none() {
        return Err(TextError::new("unknown item"));
    }
    Ok(Box::new(HoverEvent::ShowItem {
        id,
        count: match opt(v, "count", Input::as_i64)? {
            Some(c) => i32::try_from(c)
                .ok()
                .filter(|c| (1..=99).contains(c))
                .ok_or(TextError::new("invalid count"))?,
            None => 1,
        },
        components: decode_item_components(v, at)?,
    }))
}

/// The component patch of an item tooltip (`DataComponentPatch.CODEC`), checked against the
/// registries once the server has them.
#[inline(never)]
fn decode_item_components<I: Input>(v: &I, at: At<'_>) -> Result<Option<OpaqueNbt>> {
    let Some(field) = v.field("components") else {
        return Ok(None);
    };
    let tag = field
        .tag()
        .ok_or(TextError::new("invalid optional field"))?;
    if matches!(&*tag, Tag::Compound(c) if c.is_empty()) {
        return Ok(None);
    }
    if crate::item::registries_installed() {
        crate::components_nbt::check_patch_at(&tag, &crate::item::InstalledRegistries, at)
            .map_err(|_| TextError::new("invalid item components"))?;
    }
    Ok((!at.check_only).then(|| OpaqueNbt(tag.into_owned())))
}

// ---------------------------------------------------------------------------------------------
// Wire forms.
