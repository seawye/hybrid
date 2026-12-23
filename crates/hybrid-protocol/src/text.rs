//! Text components: Vanilla's full component model with all contents, styles, click and hover
//! events, and their NBT and JSON forms (`ComponentSerialization`).
//!
//! Components go on the wire as NBT in configuration and play, and as JSON in status and login
//! disconnects. The NBT form is byte-exact with Vanilla: compounds are written in the iteration
//! order of Java's `HashMap` (Vanilla's `CompoundTag`), the JSON form in codec field order
//! (Gson). Decoding is depth-limited (SEC-04). Text that comes from players is only ever wrapped
//! as a literal (SEC-09); nothing here interprets player input as rich text.

use hybrid_data::names;
use std::fmt;

use crate::codec::Encode;
use crate::work::{At, Work};
use hybrid_nbt::{Compound, List, Tag};
use serde_json::Value;

mod render;
pub mod style;

mod decode;
#[cfg(test)]
mod decode_tests;
mod encode;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use decode::*;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use encode::*;

/// Maximum nesting of components (siblings, arguments, hover texts, separators) when decoding
/// (SEC-04). Every component level takes two NBT levels, so Vanilla's NBT depth limit of 512
/// allows at most 256.
pub const MAX_DEPTH: usize = 256;

/// Why a component could not be decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextError(pub std::borrow::Cow<'static, str>);

impl TextError {
    /// An error with a fixed reason.
    pub const fn new(reason: &'static str) -> Self {
        Self(std::borrow::Cow::Borrowed(reason))
    }
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid text component: {}", self.0)
    }
}

impl std::error::Error for TextError {}

type Result<T> = std::result::Result<T, TextError>;

/// The sixteen named chat colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NamedColor {
    Black,
    DarkBlue,
    DarkGreen,
    DarkAqua,
    DarkRed,
    DarkPurple,
    Gold,
    Gray,
    DarkGray,
    Blue,
    Green,
    Aqua,
    Red,
    LightPurple,
    Yellow,
    White,
}

impl NamedColor {
    /// All named colours.
    pub const ALL: [NamedColor; 16] = [
        Self::Black,
        Self::DarkBlue,
        Self::DarkGreen,
        Self::DarkAqua,
        Self::DarkRed,
        Self::DarkPurple,
        Self::Gold,
        Self::Gray,
        Self::DarkGray,
        Self::Blue,
        Self::Green,
        Self::Aqua,
        Self::Red,
        Self::LightPurple,
        Self::Yellow,
        Self::White,
    ];

    /// The Vanilla name (`dark_blue`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Black => "black",
            Self::DarkBlue => "dark_blue",
            Self::DarkGreen => "dark_green",
            Self::DarkAqua => "dark_aqua",
            Self::DarkRed => "dark_red",
            Self::DarkPurple => "dark_purple",
            Self::Gold => "gold",
            Self::Gray => "gray",
            Self::DarkGray => "dark_gray",
            Self::Blue => "blue",
            Self::Green => "green",
            Self::Aqua => "aqua",
            Self::Red => "red",
            Self::LightPurple => "light_purple",
            Self::Yellow => "yellow",
            Self::White => "white",
        }
    }

    /// The legacy code after `§` (`0` to `f`).
    pub fn legacy_code(self) -> char {
        Self::ALL
            .iter()
            .position(|c| *c == self)
            .and_then(|i| u32::try_from(i).ok())
            .and_then(|i| char::from_digit(i, 16))
            .unwrap_or('f')
    }

    /// The colour of a Vanilla name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == name)
    }
}

/// A text colour (`TextColor`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Color {
    Named(NamedColor),
    /// `0xRRGGBB`.
    Rgb(u32),
}

impl Color {
    /// `TextColor.serialize`: the name, or `#RRGGBB`.
    pub fn serialize(self) -> String {
        match self {
            Self::Named(n) => n.name().to_owned(),
            Self::Rgb(v) => format!("#{:06X}", v & 0xFF_FFFF),
        }
    }

    /// `TextColor.parseColor`: a name or `#` with a hexadecimal value up to `0xFFFFFF`.
    pub fn parse(s: &str) -> Option<Self> {
        match s.strip_prefix('#') {
            Some(hex) => u32::from_str_radix(hex, 16)
                .ok()
                .filter(|v| *v <= 0xFF_FFFF)
                .map(Self::Rgb),
            None => NamedColor::from_name(s).map(Self::Named),
        }
    }
}

/// An NBT value the component model carries without interpreting it (dialogs, item
/// components, profiles, custom payloads). Equality compares floats bit by bit.
#[derive(Debug, Clone)]
pub struct OpaqueNbt(pub Tag);

impl PartialEq for OpaqueNbt {
    fn eq(&self, other: &Self) -> bool {
        tag_eq(&self.0, &other.0)
    }
}

impl Eq for OpaqueNbt {}

fn tag_eq(a: &Tag, b: &Tag) -> bool {
    match (a, b) {
        (Tag::Float(x), Tag::Float(y)) => x.to_bits() == y.to_bits(),
        (Tag::Double(x), Tag::Double(y)) => x.to_bits() == y.to_bits(),
        (Tag::List(x), Tag::List(y)) => {
            x.0.len() == y.0.len() && x.0.iter().zip(&y.0).all(|(a, b)| tag_eq(a, b))
        }
        (Tag::Compound(x), Tag::Compound(y)) => {
            x.len() == y.len()
                && x.iter()
                    .zip(y.iter())
                    .all(|((ka, va), (kb, vb))| ka == kb && tag_eq(va, vb))
        }
        _ => a == b,
    }
}

/// What a click on the text does (`ClickEvent`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClickEvent {
    /// Opens an `http`/`https` URL.
    OpenUrl(String),
    /// Opens a local file (client-side only; never sent by servers).
    OpenFile(String),
    /// Runs a command or sends a chat message.
    RunCommand(String),
    /// Puts text into the chat input.
    SuggestCommand(String),
    /// Shows a dialog: its registry id (string) or an inline dialog.
    ShowDialog(OpaqueNbt),
    /// Turns a book page.
    ChangePage(i32),
    /// Copies text to the clipboard.
    CopyToClipboard(String),
    /// Sends a custom action back to the server.
    Custom {
        id: String,
        payload: Option<OpaqueNbt>,
    },
}

impl ClickEvent {
    /// The action name.
    pub const fn action(&self) -> &'static str {
        match self {
            Self::OpenUrl(_) => "open_url",
            Self::OpenFile(_) => "open_file",
            Self::RunCommand(_) => "run_command",
            Self::SuggestCommand(_) => "suggest_command",
            Self::ShowDialog(_) => "show_dialog",
            Self::ChangePage(_) => "change_page",
            Self::CopyToClipboard(_) => "copy_to_clipboard",
            Self::Custom { .. } => "custom",
        }
    }
}

/// What hovering over the text shows (`HoverEvent`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoverEvent {
    /// A text.
    ShowText(Component),
    /// An item tooltip.
    ShowItem {
        /// Item id.
        id: String,
        /// Count (1..=99).
        count: i32,
        /// Data component patch.
        components: Option<OpaqueNbt>,
    },
    /// An entity tooltip.
    ShowEntity {
        /// Entity type id.
        id: String,
        /// Entity UUID.
        uuid: u128,
        /// Display name.
        name: Option<Component>,
    },
}

impl HoverEvent {
    /// The action name.
    pub const fn action(&self) -> &'static str {
        match self {
            Self::ShowText(_) => "show_text",
            Self::ShowItem { .. } => "show_item",
            Self::ShowEntity { .. } => "show_entity",
        }
    }
}

/// Style attributes; `None` inherits from the parent.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Style {
    pub color: Option<Color>,
    /// ARGB shadow colour.
    pub shadow_color: Option<i32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underlined: Option<bool>,
    pub strikethrough: Option<bool>,
    pub obfuscated: Option<bool>,
    pub click_event: Option<ClickEvent>,
    pub hover_event: Option<Box<HoverEvent>>,
    pub insertion: Option<String>,
    /// Font id.
    pub font: Option<String>,
}

impl Style {
    /// Whether no attribute is set (`Style.isEmpty`).
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The NBT form (`Style.Serializer.CODEC`): a compound with the style fields.
    pub fn to_nbt(&self) -> Tag {
        let mut c = Compound::new();
        style_to_nbt(self, &mut c);
        Tag::Compound(c.in_java_hash_order())
    }

    /// Decodes a style from NBT (`Style.Serializer.CODEC`): a compound with the style fields.
    pub fn try_from_nbt(tag: &Tag) -> Result<Self> {
        let v = NbtIn(tag);
        if !v.is_map() {
            return Err(TextError::new("not a map"));
        }
        let work = Work::stored();
        let at = At {
            text: 1,
            ..At::start(&work)
        };
        let mut style = decode_style(&v, at)?;
        if let Some(e) = v.field("hover_event") {
            style.hover_event = Some(decode_hover(&e, at)?);
        }
        Ok(style)
    }
}

/// `Double.toString` / `Float.toString`: plain decimals in `[1e-3, 1e7)`, otherwise Java's
/// scientific form (`1.0E7`).
fn java_decimal(abs: f64, plain: String, scientific: &str) -> String {
    if plain == "NaN" {
        return plain;
    }
    if plain.ends_with("inf") {
        return plain.replace("inf", "Infinity");
    }
    if abs == 0.0 || (1.0e-3..1.0e7).contains(&abs) {
        return plain;
    }
    match scientific.split_once('e') {
        Some((mantissa, exponent)) if mantissa.contains('.') => format!("{mantissa}E{exponent}"),
        Some((mantissa, exponent)) => format!("{mantissa}.0E{exponent}"),
        None => plain,
    }
}

/// `Double.toString`.
pub fn java_double(v: f64) -> String {
    java_decimal(v.abs(), format!("{v:?}"), &format!("{v:e}"))
}

/// `Float.toString`.
pub fn java_float(v: f32) -> String {
    java_decimal(f64::from(v).abs(), format!("{v:?}"), &format!("{v:e}"))
}

/// An argument of a translatable component: a component or a primitive (`Number`, `Boolean`,
/// `String`). Equality compares floats bit by bit.
#[derive(Debug, Clone)]
pub enum Arg {
    Component(Box<Component>),
    String(String),
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Bool(bool),
}

impl PartialEq for Arg {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Component(a), Self::Component(b)) => a == b,
            (Self::String(a), Self::String(b)) => a == b,
            (Self::Byte(a), Self::Byte(b)) => a == b,
            (Self::Short(a), Self::Short(b)) => a == b,
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Long(a), Self::Long(b)) => a == b,
            (Self::Float(a), Self::Float(b)) => a.to_bits() == b.to_bits(),
            (Self::Double(a), Self::Double(b)) => a.to_bits() == b.to_bits(),
            (Self::Bool(a), Self::Bool(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Arg {}

impl From<Component> for Arg {
    fn from(c: Component) -> Self {
        Self::Component(Box::new(c))
    }
}

impl From<&str> for Arg {
    fn from(s: &str) -> Self {
        Self::String(s.to_owned())
    }
}

impl From<String> for Arg {
    fn from(s: String) -> Self {
        Self::String(s)
    }
}

impl From<i32> for Arg {
    fn from(v: i32) -> Self {
        Self::Int(v)
    }
}

impl From<i64> for Arg {
    fn from(v: i64) -> Self {
        Self::Long(v)
    }
}

impl From<f32> for Arg {
    fn from(v: f32) -> Self {
        Self::Float(v)
    }
}

impl From<f64> for Arg {
    fn from(v: f64) -> Self {
        Self::Double(v)
    }
}

impl From<bool> for Arg {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}

/// Where an `nbt` component reads its data from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NbtSource {
    /// An entity selector.
    Entity(String),
    /// Block coordinates.
    Block(String),
    /// A command storage id.
    Storage(String),
}

/// What an `object` component shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectInfo {
    /// A sprite of an atlas (`atlas` defaults to `minecraft:blocks`).
    Atlas { atlas: String, sprite: String },
    /// A player head; `player` is the profile (name or partial profile).
    Player { player: OpaqueNbt, hat: bool },
}

/// The default atlas of atlas objects.
const DEFAULT_ATLAS: &str = names::jukebox_song::BLOCKS;

/// What a component shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// Literal text.
    Text(String),
    /// A translation key with arguments, resolved by the client.
    Translatable {
        key: String,
        fallback: Option<String>,
        args: Vec<Arg>,
    },
    /// A scoreboard score of a name or selector.
    Score { name: String, objective: String },
    /// The names of the entities an entity selector finds.
    Selector {
        pattern: String,
        separator: Option<Box<Component>>,
    },
    /// A key binding, resolved by the client.
    Keybind(String),
    /// NBT data of an entity, block or storage.
    Nbt {
        path: String,
        interpret: bool,
        plain: bool,
        separator: Option<Box<Component>>,
        source: NbtSource,
    },
    /// A sprite or player head.
    Object {
        info: ObjectInfo,
        fallback: Option<Box<Component>>,
    },
}

/// A text component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    pub content: Content,
    pub style: Style,
    pub extra: Vec<Component>,
}

impl Component {
    /// A component with the given contents and no style.
    pub fn new(content: Content) -> Self {
        Self {
            content,
            style: Style::default(),
            extra: Vec::new(),
        }
    }

    /// A literal text component. This is the only way player-supplied text enters a component.
    pub fn text(s: impl Into<String>) -> Self {
        Self::new(Content::Text(s.into()))
    }

    /// An empty literal (`Component.empty()`).
    pub fn empty() -> Self {
        Self::text("")
    }

    /// A translatable component with component arguments.
    pub fn translatable(key: impl Into<String>, args: Vec<Component>) -> Self {
        Self::translatable_args(key, args.into_iter().map(Arg::from).collect())
    }

    /// A translatable component with any arguments.
    pub fn translatable_args(key: impl Into<String>, args: Vec<Arg>) -> Self {
        Self::new(Content::Translatable {
            key: key.into(),
            fallback: None,
            args,
        })
    }

    /// A key binding component.
    pub fn keybind(name: impl Into<String>) -> Self {
        Self::new(Content::Keybind(name.into()))
    }

    /// A score component.
    pub fn score(name: impl Into<String>, objective: impl Into<String>) -> Self {
        Self::new(Content::Score {
            name: name.into(),
            objective: objective.into(),
        })
    }

    /// A selector component.
    pub fn selector(pattern: impl Into<String>, separator: Option<Component>) -> Self {
        Self::new(Content::Selector {
            pattern: pattern.into(),
            separator: separator.map(Box::new),
        })
    }

    /// Sets the fallback of a translatable component; no effect on other contents.
    #[must_use]
    pub fn fallback(mut self, text: impl Into<String>) -> Self {
        if let Content::Translatable { fallback, .. } = &mut self.content {
            *fallback = Some(text.into());
        }
        self
    }

    /// Replaces the style.
    #[must_use]
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Sets the colour.
    #[must_use]
    pub fn color(mut self, color: Color) -> Self {
        self.style.color = Some(color);
        self
    }

    /// Sets the ARGB shadow colour.
    #[must_use]
    pub fn shadow_color(mut self, argb: i32) -> Self {
        self.style.shadow_color = Some(argb);
        self
    }

    /// Sets bold.
    #[must_use]
    pub fn bold(mut self, on: bool) -> Self {
        self.style.bold = Some(on);
        self
    }

    /// Sets italic.
    #[must_use]
    pub fn italic(mut self, on: bool) -> Self {
        self.style.italic = Some(on);
        self
    }

    /// Sets underlined.
    #[must_use]
    pub fn underlined(mut self, on: bool) -> Self {
        self.style.underlined = Some(on);
        self
    }

    /// Sets strikethrough.
    #[must_use]
    pub fn strikethrough(mut self, on: bool) -> Self {
        self.style.strikethrough = Some(on);
        self
    }

    /// Sets obfuscated.
    #[must_use]
    pub fn obfuscated(mut self, on: bool) -> Self {
        self.style.obfuscated = Some(on);
        self
    }

    /// Sets the click event.
    #[must_use]
    pub fn click(mut self, event: ClickEvent) -> Self {
        self.style.click_event = Some(event);
        self
    }

    /// Sets the hover event.
    #[must_use]
    pub fn hover(mut self, event: HoverEvent) -> Self {
        self.style.hover_event = Some(Box::new(event));
        self
    }

    /// Sets the insertion (shift-click text).
    #[must_use]
    pub fn insertion(mut self, text: impl Into<String>) -> Self {
        self.style.insertion = Some(text.into());
        self
    }

    /// Sets the font.
    #[must_use]
    pub fn font(mut self, font: impl Into<String>) -> Self {
        self.style.font = Some(font.into());
        self
    }

    /// Appends a child.
    #[must_use]
    pub fn append(mut self, child: Component) -> Self {
        self.extra.push(child);
        self
    }

    /// `tryCollapseToString`: plain literal text without style and siblings.
    fn collapsed(&self) -> Option<&str> {
        match &self.content {
            Content::Text(t) if self.style.is_empty() && self.extra.is_empty() => Some(t),
            _ => None,
        }
    }

    /// The NBT form, byte-exact with Vanilla.
    pub fn to_nbt(&self) -> Tag {
        if let Some(t) = self.collapsed() {
            return Tag::String(t.to_owned());
        }
        let mut c = Compound::new();
        content_to_nbt(&self.content, &mut c);
        if !self.extra.is_empty() {
            c.insert("extra", List(self.extra.iter().map(Self::to_nbt).collect()));
        }
        style_to_nbt(&self.style, &mut c);
        Tag::Compound(c.in_java_hash_order())
    }

    /// The JSON form (a `serde_json` value; its maps are not ordered).
    pub fn to_json(&self) -> Value {
        json_value(&self.to_json_tree())
    }

    /// The JSON text in Vanilla's field order.
    pub fn to_json_string(&self) -> String {
        let mut out = String::new();
        self.to_json_tree().write(&mut out);
        out
    }

    /// Plain text of literal parts, for logs.
    pub fn plain(&self) -> String {
        let mut out = String::new();
        self.collect_plain(&mut out);
        out
    }

    fn collect_plain(&self, out: &mut String) {
        match &self.content {
            Content::Text(t) => out.push_str(t),
            Content::Translatable { key, .. } => out.push_str(key),
            Content::Keybind(k) => out.push_str(k),
            Content::Selector { pattern, .. } => out.push_str(pattern),
            Content::Score { .. } | Content::Nbt { .. } | Content::Object { .. } => {}
        }
        for e in &self.extra {
            e.collect_plain(out);
        }
    }

    /// Decodes a component from NBT (`ComponentSerialization.CODEC`).
    pub fn try_from_nbt(tag: &Tag) -> Result<Self> {
        Self::from_nbt_at(tag, At::start(&Work::stored()))
    }

    /// Decodes a component from JSON.
    pub fn try_from_json(v: &Value) -> Result<Self> {
        decode(&JsonIn(v), At::start(&Work::stored()))
    }

    /// [`Self::try_from_nbt`] of a text inside a value being decoded.
    pub(crate) fn from_nbt_at(tag: &Tag, at: At<'_>) -> Result<Self> {
        decode(&NbtIn(tag), at)
    }

    /// Best-effort reading of a component from NBT: invalid input becomes its SNBT as text.
    pub fn from_nbt(tag: &Tag) -> Self {
        Self::try_from_nbt(tag).unwrap_or_else(|_| Self::text(hybrid_nbt::snbt::to_string(tag)))
    }

    /// Best-effort reading of a component from JSON: invalid input becomes its JSON as text.
    pub fn from_json(v: &Value) -> Self {
        Self::try_from_json(v).unwrap_or_else(|_| Self::text(v.to_string()))
    }
}

impl From<&str> for Component {
    fn from(s: &str) -> Self {
        Self::text(s)
    }
}

// ---------------------------------------------------------------------------------------------
// NBT encoding. Fields are inserted in codec order, then compounds are sorted like a HashMap.

/// Wire form of a component in configuration and play: network NBT.
impl Encode for Component {
    fn encode(&self, out: &mut Vec<u8>) {
        crate::types::Nbt(Some(self.to_nbt())).encode(out);
    }
}

/// A component written as a JSON string (status, login disconnect).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonComponent(pub Component);

impl Encode for JsonComponent {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.to_json_string().encode(out);
    }
}

/// Components from the network are read with the given NBT quota; an invalid component is an
/// error.
impl crate::codec::DecodeLimited for Component {
    fn decode_limited(r: &mut crate::codec::Reader<'_>, max: usize) -> crate::codec::Result<Self> {
        let nbt = crate::types::Nbt::decode_limited(r, max)?;
        match nbt.0.as_ref() {
            Some(tag) => {
                Self::try_from_nbt(tag).map_err(|_| crate::codec::Error::Invalid("text component"))
            }
            None => Err(crate::codec::Error::Invalid("empty text component")),
        }
    }
}

/// JSON components are read as a string of at most `max` characters.
impl crate::codec::DecodeLimited for JsonComponent {
    fn decode_limited(r: &mut crate::codec::Reader<'_>, max: usize) -> crate::codec::Result<Self> {
        let s = r.string(max)?;
        let v: serde_json::Value =
            serde_json::from_str(s).map_err(|_| crate::codec::Error::Invalid("JSON component"))?;
        Component::try_from_json(&v)
            .map(Self)
            .map_err(|_| crate::codec::Error::Invalid("JSON component"))
    }
}

/// A language table (`Language`, the server's `en_us`): one text block with the entries
/// sorted by key, about half the memory of a map of strings.
#[derive(Debug, Default)]
pub struct Language {
    text: Box<str>,
    /// Per entry: where its key starts in `text`, where its value starts (the key's end) and
    /// where the value ends.
    entries: Box<[(u32, u32, u32)]>,
}

impl Language {
    /// The table of a language file (a JSON object of keys and texts); a key given twice keeps
    /// its last text.
    pub fn from_json(json: &str) -> std::result::Result<Self, serde_json::Error> {
        let map: std::collections::BTreeMap<String, String> = serde_json::from_str(json)?;
        Ok(map.into_iter().collect())
    }

    /// The table of a language file with Vanilla's `deprecated.json` applied
    /// (`DeprecatedTranslationsInfo.applyToMap`): the `removed` keys are dropped, then the text
    /// of each `renamed` key moves to its new key; a missing old key drops the new one too.
    pub fn from_json_with_deprecated(
        json: &str,
        deprecated: &str,
    ) -> std::result::Result<Self, serde_json::Error> {
        let mut map: std::collections::BTreeMap<String, String> = serde_json::from_str(json)?;
        let deprecated: serde_json::Value = serde_json::from_str(deprecated)?;
        let removed = deprecated
            .get("removed")
            .and_then(serde_json::Value::as_array);
        for key in removed.into_iter().flatten().filter_map(|k| k.as_str()) {
            map.remove(key);
        }
        let renamed = deprecated
            .get("renamed")
            .and_then(serde_json::Value::as_object);
        for (from, to) in renamed.into_iter().flatten() {
            let Some(to) = to.as_str() else { continue };
            match map.remove(from) {
                Some(text) => {
                    map.insert(to.to_owned(), text);
                }
                None => {
                    map.remove(to);
                }
            }
        }
        Ok(map.into_iter().collect())
    }

    /// The text of `key`.
    pub fn get(&self, key: &str) -> Option<&str> {
        let i = self
            .entries
            .binary_search_by(|&(k, v, _)| self.slice(k, v).cmp(key))
            .ok()?;
        let &(_, v, end) = self.entries.get(i)?;
        Some(self.slice(v, end))
    }

    fn slice(&self, from: u32, to: u32) -> &str {
        let at = |i: u32| usize::try_from(i).unwrap_or(usize::MAX);
        self.text.get(at(from)..at(to)).unwrap_or_default()
    }

    /// The number of keys.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the table has no key.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl FromIterator<(String, String)> for Language {
    fn from_iter<I: IntoIterator<Item = (String, String)>>(iter: I) -> Self {
        let map: std::collections::BTreeMap<String, String> = iter.into_iter().collect();
        let len = map.iter().map(|(k, v)| k.len().saturating_add(v.len()));
        let mut text = String::with_capacity(len.fold(0, usize::saturating_add));
        let mut entries = Vec::with_capacity(map.len());
        for (key, value) in map {
            let at = |text: &String| u32::try_from(text.len()).unwrap_or(u32::MAX);
            let start = at(&text);
            text.push_str(&key);
            let middle = at(&text);
            text.push_str(&value);
            entries.push((start, middle, at(&text)));
        }
        Self {
            text: text.into_boxed_str(),
            entries: entries.into_boxed_slice(),
        }
    }
}

#[cfg(test)]
mod language_tests {
    use super::Language;

    #[test]
    fn deprecated_renames_and_removals_apply_like_vanilla() {
        let en_us = r#"{
            "commands.setworldspawn.success": "Set the world spawn point to %s, %s, %s [%s]",
            "commands.setworldspawn.success.new": "Set the world spawn point to %s, %s, %s [%s, %s] in %s",
            "gone": "x",
            "kept": "y"
        }"#;
        let deprecated = r#"{
            "removed": ["gone"],
            "renamed": {
                "commands.setworldspawn.success.new": "commands.setworldspawn.success",
                "missing.old": "kept"
            }
        }"#;
        let language = Language::from_json_with_deprecated(en_us, deprecated).expect("valid");
        assert_eq!(
            language.get("commands.setworldspawn.success"),
            Some("Set the world spawn point to %s, %s, %s [%s, %s] in %s")
        );
        assert_eq!(language.get("commands.setworldspawn.success.new"), None);
        assert_eq!(language.get("gone"), None);
        assert_eq!(language.get("kept"), None);
        assert_eq!(language.len(), 1);
    }
}
